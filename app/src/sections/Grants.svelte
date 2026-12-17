<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Permessi — the Grants: three parts from one answer (`GET /grants`,
      the view of `grants list` and of `grants tools`). THE PRESET, in a
      word — translated, the two the CLI names. THE REQUESTS THAT WAIT:
      who asks, on which cell, for which actions, until when, and why —
      each with Approve and Deny. THE CONCESSIONS: who holds what, whether
      it stands, the tracts the restrictions cut it into — each with
      Restrict and Revoke. THE TOOLS: read-only.
      Revoking costs less than conceding: ONE CLICK — the request goes at
      the first click, with the note typed on the row, when there is one.
      Conceding asks twice: the first click shows what it grants — the
      actions, the cell, the expiry —, and the act goes only from the
      confirmation. Restrict is a small form on the row: the actions the
      concession KEEPS — chosen among what it holds, so the page can never
      ask wider; the server would refuse it, with its words beside the
      row —, an expiry, a note. Deny is one click.
      BOTH QUESTIONS ARE NAMED, as the restore's and the cancellation's
      are: a reader put on the way that grants hears what it grants —
      the approval asks in a group named by what it grants, the
      restriction in a form named by what it asks. ESCAPE LEAVES EITHER
      QUESTION — nothing goes, and the focus goes back to the way in —,
      and is heard where the focus can stand inside it: on either way of
      the approval, on every box, on the date and on either way of the
      restriction, as the restore's hears it on either way. Never on the
      question itself: it is no interactive element.
      Every act goes through the one shape of a write (`lib/write.ts`),
      signed by THE DEVICE — never `user@app`: the page does not say
      they are the person's, from the app. One act at a time on a row: its
      ways wait, disabled, until the reading that follows has landed —
      between the two, a click would send a second act. After an act the
      view is read again, a status that was in the page BEFORE it speaks
      says what the server did, and the focus has a target that stays:
      the heading of the part when the row leaves, else the row.
      How many requests wait is told to the rail (`waiting.asks`): its
      orange dot reads it.
      The words of the registry — a subject, a cell, an action — are the
      server's: they are text, `dir="auto"`. What the page translates —
      the word of a preset, the word an act answers — is looked up among
      the page's own words with `Object.hasOwn`, never among what an
      object inherits.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`): the alert alone, and what was held stays
      under it after an act. Every request carries the signal of this page
      (`Requests`). -->

<script lang="ts">
  import { holderOf, subjectInBrief, titled } from '../lib/holder';
  import { onDestroy, onMount, tick } from 'svelte';
  import SessionAccess from '../components/SessionAccess.svelte';
  import PermissionProfile from '../components/PermissionProfile.svelte';
  import { nextReview, quarter, scheduleReview } from '../lib/permissionReview';
  import Failed from '../components/Failed.svelte';
  import { api } from '../api/client';
  import { apiPath, paths, type Body } from '../api/paths';
  import type { components } from '../api/schema';
  import { momentInWords, t, tCount, type Key } from '../i18n';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { write } from '../lib/write';
  import type { PageProps } from '../sections';
  import { waiting } from '../waiting.svelte';

  type Out = components['schemas'];

  /** The page is handed where it is: its section names it, and nothing else of it is needed. */
  let { section }: { section: PageProps['section'] } = $props();

  /** The four acts of the page: on a concession, revoke and restrict; on a request, approve and deny. */
  type Act = 'revoke' | 'restrict' | 'approve' | 'deny';

  /** The body of an act that carries a note alone (`{ note? }`), and of a restriction. */
  type Note = Body<'post', typeof paths.revoke>;
  type Restriction = Body<'post', typeof paths.restrict>;

  /** What the server says an act did, in the page's words: looked up among these, never among what an object inherits. */
  const DONE: Record<string, Key> = {
    restricted: 'grants.done.restricted',
    revoked: 'grants.done.revoked',
    granted: 'grants.done.granted',
    denied: 'grants.done.denied',
  };

  /** The two presets the CLI names, in a word and in a sentence. */
  const PRESET: Record<string, { name: Key; said: Key }> = {
    libero: { name: 'grants.preset.libero', said: 'grants.preset.libero.said' },
    gestisci: { name: 'grants.preset.gestisci', said: 'grants.preset.gestisci.said' },
  };

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let view = $state<Out['GrantsView'] | null>(null);
  /** The read of the view: whether it failed and why, whether an answer is held, and the way out (`lib/read.svelte.ts`). */
  const read = new Read(() => void readView());
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();

  function readView(): Promise<void> {
    return load(
      requests.begin('view'),
      (signal) => api.get(apiPath(paths.grants), { signal }),
      (answer) => {
        view = answer;
        read.land();
        // and the rail's dot knows how many requests wait
        waiting.asks = answer.queue.length;
      },
      read.fail,
    );
  }

  let reminders = $state(false);
  onMount(() => {
    reminders = nextReview() !== null;
    void readView();
  });

  /** The preset in words, when the page knows it; one it does not is shown as it came. */
  const preset = $derived(view !== null && Object.hasOwn(PRESET, view.preset) ? PRESET[view.preset]! : null);

  // ----- the acts

  /** The rows whose act is in flight: their ways wait. */
  let busy = $state<string[]>([]);
  /** The refusal of an act, by row: said beside it — and its question stays, with what was chosen. */
  let refused = $state<Readonly<Record<string, string>>>({});
  /** The request whose approval is asked, if any. */
  let confirming = $state<string | null>(null);
  /** The concession whose restriction is asked, if any. */
  let restricting = $state<string | null>(null);
  /** The note of each row, as the person typed it: optional, and sent with the act. */
  let notes = $state<Record<string, string | undefined>>({});
  /** The actions each concession keeps in its restriction, and its expiry. */
  let keeps = $state<Record<string, string[]>>({});
  let untils = $state<Record<string, string | undefined>>({});
  /** What the server did of the last act: said by a status that is in the page before it has anything to say. */
  let done = $state<string | null>(null);
  const word = $derived(done !== null && Object.hasOwn(DONE, done) ? DONE[done]! : null);

  /**
   * The two lists and the headings of their parts — state, though nothing
   * is drawn from them: a `bind:this` into a plain object is tracked by
   * nothing, and Svelte warns of it on every render. The rows take the
   * focus when their form closes; the headings, when the last row leaves.
   */
  let asksList = $state<HTMLUListElement>();
  let grantsList = $state<HTMLUListElement>();
  let asksTitle = $state<HTMLHeadingElement>();
  let grantsTitle = $state<HTMLHeadingElement>();
  const rows = $state<Record<string, HTMLLIElement | undefined>>({});
  /** The ways that open a question — the focus goes back to them when it is left —, the way that grants, and the form of a restriction. */
  const approves = $state<Record<string, HTMLButtonElement | undefined>>({});
  const restricts = $state<Record<string, HTMLButtonElement | undefined>>({});
  const grantWays = $state<Record<string, HTMLButtonElement | undefined>>({});
  const forms = $state<Record<string, HTMLFormElement | undefined>>({});

  /** The address of an act: a path of the document, its `{id}` the row's. */
  const addressOf = (act: Act, id: string) =>
    act === 'revoke'
      ? apiPath(paths.revoke, { id })
      : act === 'restrict'
        ? apiPath(paths.restrict, { id })
        : act === 'approve'
          ? apiPath(paths.approve, { id })
          : apiPath(paths.deny, { id });

  /** The body of an act that carries a note alone: an object, always — the route takes an object, and nothing else. */
  function noted(id: string): Note {
    const note = notes[id]?.trim();
    return note ? { note } : {};
  }

  /**
   * The body of the restriction of a concession — or nothing, when it
   * changes nothing: no expiry, and either no action or all of them
   * (what it holds already). The way is closed then, and the form's own
   * submission sends nothing: an expiry alone, or fewer actions, is a
   * restriction. What it keeps goes always; an expiry and the note go
   * when there is one.
   */
  function restrictionOf(grant: Out['GrantOut']): Restriction | null {
    const kept = keeps[grant.id] ?? [];
    const until = untils[grant.id] ?? '';
    if (until === '' && (kept.length === 0 || kept.length === grant.actions.length)) return null;
    const note = notes[grant.id]?.trim();
    return { actions: kept, ...(until ? { until } : {}), ...(note ? { note } : {}) };
  }

  /** A record without a key. */
  function without<T>(of: Record<string, T>, id: string): Record<string, T> {
    return Object.fromEntries(Object.entries(of).filter(([key]) => key !== id));
  }

  /** The focus fell with an element that left: nothing holds it now. */
  function fallen(): boolean {
    const focus = document.activeElement;
    return focus === null || focus === document.body || !focus.isConnected;
  }

  /**
   * Write an act on a row, with the page's signal. A row whose act is in
   * flight is left alone: to begin its request again is to abort the act
   * on the road. A refusal is said beside the row, and its question
   * stays; after either the view is read again — a refusal says it moved
   * under the page —, and the ways wait until that reading has landed.
   * What the server did is said by the status, and the place is kept:
   * the heading of the part when the row leaves with its act, else the
   * row. A page that stopped waiting is told nothing.
   */
  async function act(id: string, kind: Act, body: Note | Restriction): Promise<void> {
    if (busy.includes(id)) return;
    const request = requests.begin(`act:${id}`);
    busy = [...busy, id];
    refused = without(refused, id);
    // what holds the focus inside the lists, if anything
    const focus = document.activeElement;
    const pressed = focus instanceof HTMLElement && [asksList, grantsList].some((list) => list?.contains(focus)) ? focus : null;
    const onAsk = kind === 'approve' || kind === 'deny';
    let outcome: Out['ActOut'] | null = null;
    try {
      const written = await write(request, 'POST', addressOf(kind, id), body);
      // null: the page went, or this act is nobody's now — nothing is shown, nothing is read again
      if (written === null) return;
      if (written.ok) outcome = written.answer;
      else refused = { ...refused, [id]: written.message };
    } catch (error) {
      // what the client throws that is not its one shape is a mistake of the app: thrown back, and the ways come back
      if (!request.signal.aborted) busy = busy.filter((row) => row !== id);
      throw error;
    } finally {
      // the page went: this row's act is nobody's now
      if (request.signal.aborted) busy = busy.filter((row) => row !== id);
    }
    await readView();
    // the page went while the view was being read again
    if (request.signal.aborted) return;
    busy = busy.filter((row) => row !== id);
    if (outcome === null) return;
    done = outcome.done;
    if (confirming === id) confirming = null;
    if (restricting === id) restricting = null;
    notes = without(notes, id);
    await tick();
    if (pressed !== null && !pressed.isConnected && fallen()) {
      (rows[id] ?? (onAsk ? asksTitle : grantsTitle))?.focus();
    }
  }

  /** Ask to approve a request: what it grants is shown, and nothing goes. The focus goes to the way that confirms. */
  async function askToApprove(id: string): Promise<void> {
    if (busy.includes(id)) return;
    confirming = id;
    await tick();
    grantWays[id]?.focus();
  }

  /** Leave a request waiting: nothing is sent, and the focus goes back to the way that asked. While the act is in flight the question stays: its ways wait. */
  async function keep(id: string): Promise<void> {
    if (confirming !== id || busy.includes(id)) return;
    confirming = null;
    await tick();
    approves[id]?.focus();
  }

  /** Open the restriction of a concession: what it holds now is what is kept, and nothing is sent. */
  async function askToRestrict(grant: Out['GrantOut']): Promise<void> {
    if (busy.includes(grant.id)) return;
    restricting = grant.id;
    keeps = { ...keeps, [grant.id]: [...grant.actions] };
    untils = { ...untils, [grant.id]: '' };
    await tick();
    // the first box of what it keeps — or the expiry, when it holds no action any more
    forms[grant.id]?.querySelector('input')?.focus();
  }

  /** Leave a concession as it stands: nothing is sent, and the focus goes back to the way that asked. While the act is in flight the question stays: its ways wait. */
  async function leave(grant: Out['GrantOut']): Promise<void> {
    if (restricting !== grant.id || busy.includes(grant.id)) return;
    restricting = null;
    await tick();
    restricts[grant.id]?.focus();
  }

  /**
   * Escape leaves a question — as the restore's does: nothing goes, and
   * the focus goes back to the way that asked. The key is heard on what
   * can hold the focus inside the question — its ways, its boxes, its
   * date —, so it leaves from wherever the focus stands in it. A key
   * that is composing another is no Escape.
   */
  function escape(event: KeyboardEvent, back: () => Promise<void>): void {
    if (event.key !== 'Escape' || event.isComposing) return;
    event.preventDefault();
    void back();
  }

  /** Confirm the restriction of a concession — its way, or Enter in one of its fields: nothing goes, when it changes nothing. */
  function restrictIt(event: SubmitEvent, grant: Out['GrantOut']): void {
    event.preventDefault();
    const body = restrictionOf(grant);
    if (body !== null) void act(grant.id, 'restrict', body);
  }

  /** The cells a tract covers, in words: every cell, one, or every cell but these. */
  function cellsOf(cells: Out['TractCells']): string {
    if (typeof cells === 'string') return cells === '*' ? t('grants.tract.cells.every') : cells;
    return t('grants.tract.cells.except', { cells: cells.except.join(', ') });
  }

  /** When a concession is in force until, in words; `for ever` when it never ends. */
  function untilInWords(until: string | null | undefined): string {
    return until ? t('grants.until', { when: momentInWords(until) }) : t('grants.forever');
  }
  function profileOf(grants: Out['GrantOut'][]): string {
    if (!grants.length) return t('profile.deny');
    const names = new Set(grants.map(g => /^b12 (consultation|collaborative|autonomous) (base|except) /.exec(g.note)?.[1]));
    const [base] = names;
    if (names.size !== 1 || !base) return t('access.custom');
    const name = t(`access.${base as 'consultation' | 'collaborative' | 'autonomous'}`);
    return grants.some(g => g.note.includes(' except ')) ? name + ' · ' + t('access.exceptions') : name;
  }
</script>

<h1 tabindex="-1" bind:this={title}>{t(`nav.${section.id}`)}</h1>

<!-- in the page before it has anything to say: a reader hears its text change, never its arrival -->
<p class="done" role="status">
  {#if word !== null}{t(word)}{:else if done !== null}<span lang="en" dir="auto">{done}</span>{/if}
</p>

<Failed title={t('grants.failed.title')} message={read.failed} again={read.again} onGone={() => title?.focus()} />

{#if read.shown && view}
  <label><input type="checkbox" checked={reminders} onchange={(e) => reminders = scheduleReview(e.currentTarget.checked ? quarter : null) !== null} /> {t('profile.reminders')}</label>
  <p class="preset">
    {t('grants.preset')}
    {#if preset !== null}<b>{t(preset.name)}</b>{:else}<span lang="en" dir="auto">{view.preset}</span>{/if}
  </p>
  {#if preset !== null}
    <p class="muted">{t(preset.said)}</p>
  {/if}

  <!-- the requests that wait -->
  <section class="part" aria-labelledby="grants-asks">
    <!-- it takes the focus when a request leaves with its act -->
    <h2 id="grants-asks" tabindex="-1" bind:this={asksTitle}>
      {view.queue.length > 0 ? tCount(view.queue.length, 'grants.asks.count') : t('grants.asks.empty')}
    </h2>
    {#if view.queue.length > 0}
      <ul class="rows" aria-labelledby="grants-asks" bind:this={asksList}>
        {#each view.queue as ask (ask.id)}
          {@const held = busy.includes(ask.id)}
          {@const holder = holderOf(ask.subject, view.tools)}
          <li class="row" tabindex="-1" bind:this={rows[ask.id]} aria-busy={held}>
            <p class="who">
              <span class="sr-only">{t('grants.ask.who')}</span>
              <b dir="auto">{holder.kind === 'everyone' ? t('grants.holder.everyone') : holder.name}</b>
              {#if holder.kind === 'everyone' || holder.name !== ask.subject}
                <code class="subject" dir="auto" title={ask.subject}>{subjectInBrief(ask.subject)}</code>
              {/if}
            </p>
            <dl class="facts">
              <div>
                <dt>{t('grants.ask.cell')}</dt>
                <dd dir="auto">{ask.cell}</dd>
              </div>
              <div>
                <dt>{t('grants.ask.actions')}</dt>
                <dd class="actions">
                  {#each ask.actions as action, at (at)}
                    <!-- the registry's words, as they are -->
                    <span class="chip" lang="en" dir="auto">{action}</span>
                  {/each}
                </dd>
              </div>
              <div>
                <dt>{t('grants.ask.until')}</dt>
                <dd>
                  {#if ask.until}<time datetime={ask.until}>{momentInWords(ask.until)}</time>{:else}{t('grants.forever')}{/if}
                </dd>
              </div>
              <div>
                <dt>{t('grants.ask.at')}</dt>
                <dd><time datetime={ask.at}>{momentInWords(ask.at)}</time></dd>
              </div>
            </dl>
            {#if ask.note}
              <p class="why"><span class="label">{t('why.inline')}</span> <span dir="auto">{ask.note}</span></p>
            {/if}
            {#if Object.hasOwn(refused, ask.id)}
              <!-- the server's words, as they are: English, whatever the language of the page -->
              <p class="refused" role="alert" lang="en">{refused[ask.id]}</p>
            {/if}
            <!-- the note is optional, and typed before the act: revoke, deny, approve and restrict all carry it -->
            <div class="note field">
              <label class="sr-only" for="grants-note-{ask.id}">{t('grants.note')}</label>
              <input
                id="grants-note-{ask.id}"
                type="text"
                bind:value={notes[ask.id]}
                placeholder={t('grants.note')}
                autocomplete="off"
                disabled={held}
              />
            </div>
            {#if confirming === ask.id}
              <!-- the question of an approval: a group NAMED by what it grants. Escape, on either way, leaves it — as the restore's does -->
              {@const leaving = (event: KeyboardEvent): void => escape(event, () => keep(ask.id))}
              <div class="ask" role="group" aria-labelledby="grants-approve-{ask.id}">
                <!-- what it grants, before anything goes: the actions, the cell, the expiry -->
                <p class="asking" id="grants-approve-{ask.id}">
                  {t('grants.approve.asking', {
                    who: ask.subject,
                    actions: ask.actions.join(', '),
                    cell: ask.cell,
                    until: untilInWords(ask.until),
                  })}
                </p>
                <div class="acts">
                  <button
                    type="button"
                    class="button"
                    bind:this={grantWays[ask.id]}
                    disabled={held}
                    aria-busy={held}
                    onkeydown={leaving}
                    onclick={() => void act(ask.id, 'approve', noted(ask.id))}>{t('grants.approve.grant')}</button
                  >
                  <button type="button" class="button-quiet" disabled={held} onkeydown={leaving} onclick={() => void keep(ask.id)}>
                    {t('grants.approve.keep')}
                  </button>
                </div>
              </div>
            {:else}
              <div class="acts">
                <button
                  type="button"
                  class="button"
                  bind:this={approves[ask.id]}
                  disabled={held}
                  aria-busy={held}
                  onclick={() => void askToApprove(ask.id)}>{t('grants.approve')}</button
                >
                <button type="button" class="button-quiet" disabled={held} aria-busy={held} onclick={() => void act(ask.id, 'deny', noted(ask.id))}>
                  {t('grants.deny')}
                </button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <!-- Local identities before the individual grants -->
  <section class="part" aria-labelledby="grants-tools">
    <h2 id="grants-tools">{t('grants.tools.list')}</h2>
    {#if view.tools.length > 0}
      {#if view.tools.some(tool => tool.actor && tool.source !== 'oauth')}
        <div class="acts">
          <button type="button" class="button-quiet" onclick={() => void readView()} disabled={busy.length > 0}>{t('access.refresh')}</button>
          <span class="muted">{view.access && !read.failed ? t('access.checked', { when: momentInWords(new Date(view.access.checked).toISOString()) }) : t('access.unavailable')}</span>
        </div>
        {#if view.access?.incomplete}<p class="muted">{t('access.incomplete')}</p>{/if}
      {/if}
      <ul class="rows" aria-labelledby="grants-tools">
        {#each view.tools as tool (tool.id)}
          {@const agent = view.access?.agents.find(a => a.tool === tool.id)}
          {@const grants = view.grants.filter(g => g.subject === tool.id && g.in_force)}
          {@const profile = profileOf(grants)}
          <li class="row">
            <p class="who">
              <span class="sr-only">{t('grants.tool.label')}</span>
              <b dir="auto">{titled(tool.label) || tool.label}</b>
              <code class="subject" dir="auto" title={tool.id}>{view.tools.some(other => other.id !== tool.id && subjectInBrief(other.id) === subjectInBrief(tool.id)) ? tool.id : subjectInBrief(tool.id)}</code>
              {#if agent}<span class="muted">{profile}</span>{/if}
            </p>
            <details>
              <summary>{t('access.identity')}</summary>
              <code dir="auto">{tool.id}</code>
              <dl class="facts">
              <div>
                <dt>{t('grants.tool.actor')}</dt>
                <dd>
                  {#if tool.actor}<code dir="auto">{tool.actor}</code>{:else}{t('grants.tool.unbound')}{/if}
                </dd>
              </div>
              <div>
                <dt>{t('grants.tool.source')}</dt>
                <dd><span lang="en" dir="auto">{tool.source}</span></dd>
              </div>
              </dl>
            </details>
            {#if agent && view.access && !read.failed}
              <SessionAccess {agent} checked={view.access.checked} />
            {/if}
            {#if tool.actor && tool.source !== 'oauth'}
              <div class="acts">
                <PermissionProfile {tool} refresh={readView} />
                {#if grants[0]}
                  <button type="button" class="button-quiet" onclick={() => rows[grants[0]!.id]?.focus()}>{t('access.revoke')}</button>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if read.answered}
      <div class="empty">
        <p>{t('grants.tools.empty')}</p>
      </div>
    {/if}
  </section>

  <!-- the concessions -->
  <section class="part" aria-labelledby="grants-concessions">
    <h2 id="grants-concessions" tabindex="-1" bind:this={grantsTitle}>{t('grants.concessions.list')}</h2>
    {#if view.grants.length > 0}
      <ul class="rows" aria-labelledby="grants-concessions" bind:this={grantsList}>
        {#each view.grants as grant (grant.id)}
          {@const held = busy.includes(grant.id)}
          {@const holder = holderOf(grant.subject, view.tools)}
          <li class="row" tabindex="-1" bind:this={rows[grant.id]} aria-busy={held}>
            <p class="who">
              <span class="sr-only">{t('grants.grant.subject')}</span>
              <b dir="auto">{holder.kind === 'everyone' ? t('grants.holder.everyone') : holder.name}</b>
              {#if holder.kind === 'everyone' || holder.name !== grant.subject}
                <code class="subject" dir="auto" title={grant.subject}>{subjectInBrief(grant.subject)}</code>
              {/if}
            </p>
            <dl class="facts">
              <div>
                <dt>{t('grants.grant.actor')}</dt>
                <dd>
                  {#if grant.actor}<code dir="auto">{grant.actor}</code>{:else}{t('grants.grant.actor.none')}{/if}
                </dd>
              </div>
              <div>
                <dt>{t('grants.grant.cell')}</dt>
                <dd>
                  {#if grant.cell}<span dir="auto">{grant.cell}</span>{:else}{t('grants.grant.cell.every')}{/if}
                </dd>
              </div>
              <div>
                <dt>{t('grants.grant.stands')}</dt>
                <dd>{grant.in_force ? t('grants.grant.inForce') : t('grants.grant.notInForce')}</dd>
              </div>
              <div>
                <dt>{t('grants.grant.actions')}</dt>
                <dd class="actions">
                  {#each grant.actions as action, at (at)}
                    <span class="chip" lang="en" dir="auto">{action}</span>
                  {/each}
                  {#if grant.actions.length === 0}{t('grants.grant.actions.none')}{/if}
                </dd>
              </div>
            </dl>
            {#if grant.note}
              <p class="why"><span class="label">{t('why.inline')}</span> <span dir="auto">{grant.note}</span></p>
            {/if}
            {#if grant.tracts.length > 0}
              <p class="label tracts">{t('grants.grant.tracts')}</p>
              <ol class="tracts">
                {#each grant.tracts as tract, at (at)}
                  <li>
                    <time datetime={tract.from}>{momentInWords(tract.from)}</time> –
                    {#if tract.until}<time datetime={tract.until}>{momentInWords(tract.until)}</time>{:else}{t('grants.forever')}{/if}:
                    {t('grants.tract.said', {
                      actions: tract.actions.length > 0 ? tract.actions.join(', ') : t('grants.tract.actions.none'),
                      cells: cellsOf(tract.cells),
                    })}
                  </li>
                {/each}
              </ol>
            {/if}
            {#if Object.hasOwn(refused, grant.id)}
              <p class="refused" role="alert" lang="en">{refused[grant.id]}</p>
            {/if}
            {#if restricting === grant.id}
              <!-- the question of a restriction: a form NAMED by what it asks. Escape, on every box, on the date and on either way, leaves it -->
              {@const leaving = (event: KeyboardEvent): void => escape(event, () => leave(grant))}
              <form
                class="restrict"
                aria-labelledby="grants-restrict-{grant.id}"
                bind:this={forms[grant.id]}
                onsubmit={(event) => restrictIt(event, grant)}
              >
                <p class="asking" id="grants-restrict-{grant.id}">{t('grants.restrict.asking')}</p>
                <!-- only what the concession holds is offered: the page can never ask wider -->
                <div class="keeps">
                  {#each grant.actions as action, at (at)}
                    <label class="keep">
                      <input type="checkbox" bind:group={keeps[grant.id]} value={action} onkeydown={leaving} />
                      <span lang="en" dir="auto">{action}</span>
                    </label>
                  {/each}
                </div>
                <div class="until field">
                  <label for="grants-until-{grant.id}">{t('grants.restrict.until')}</label>
                  <input id="grants-until-{grant.id}" type="date" bind:value={untils[grant.id]} onkeydown={leaving} />
                </div>
                <!-- the note goes with the restriction too -->
                <div class="note field">
                  <label class="sr-only" for="grants-note-{grant.id}">{t('grants.note')}</label>
                  <input
                    id="grants-note-{grant.id}"
                    type="text"
                    bind:value={notes[grant.id]}
                    placeholder={t('grants.note')}
                    autocomplete="off"
                    disabled={held}
                    onkeydown={leaving}
                  />
                </div>
                <div class="acts">
                  <!-- the way is closed while the restriction changes nothing -->
                  <button
                    type="submit"
                    class="button"
                    disabled={held || restrictionOf(grant) === null}
                    aria-busy={held}
                    onkeydown={leaving}>{t('grants.restrict.confirm')}</button
                  >
                  <button type="button" class="button-quiet" disabled={held} onkeydown={leaving} onclick={() => void leave(grant)}>
                    {t('grants.restrict.keep')}
                  </button>
                </div>
              </form>
            {:else}
              <!-- the note of an act and its two ways, on one line: the note goes with whichever is pressed -->
              <div class="acts with-note">
                <div class="note field">
                  <label class="sr-only" for="grants-note-{grant.id}">{t('grants.note')}</label>
                  <input
                    id="grants-note-{grant.id}"
                    type="text"
                    bind:value={notes[grant.id]}
                    placeholder={t('grants.note')}
                    autocomplete="off"
                    disabled={held}
                  />
                </div>
                <button
                  type="button"
                  class="button-quiet"
                  bind:this={restricts[grant.id]}
                  disabled={held}
                  aria-busy={held}
                  onclick={() => void askToRestrict(grant)}>{t('grants.restrict')}</button
                >
                <button
                  type="button"
                  class="button-quiet"
                  disabled={held}
                  aria-busy={held}
                  onclick={() => void act(grant.id, 'revoke', noted(grant.id))}>{t('grants.revoke')}</button
                >
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if read.answered}
      <div class="empty">
        <p>{t('grants.concessions.empty')}</p>
      </div>
    {/if}
  </section>


{/if}

<style>
  details { max-width:100%; overflow-wrap:anywhere; }
  summary { cursor:pointer; color:var(--link); }
  .row:focus { outline:2px solid var(--blue); scroll-margin:60px; }
  /* the preset, in a word — and what it means */
  .preset {
    margin: 0;
    font-size: 13.5px;
  }
  .muted {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  /* what the server did of an act: a line that speaks, and is nothing before */
  .done {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .part {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 12px;
  }
  .part h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .row {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 14px 16px;
    border-radius: var(--radius-lg);
    background: var(--surface);
    border: 1px solid var(--line);
    min-width: 0;
  }
  /* who holds it: the name, and the subject of the registry beside it, small */
  .who {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
    font-size: 14px;
    overflow-wrap: anywhere;
  }
  .who b {
    font-weight: 600;
  }
  .who .subject {
    padding: 0;
    background: none;
    color: var(--muted);
    font-size: 11.5px;
  }
  .label {
    color: var(--muted);
    font-size: 12.5px;
  }
  .facts {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 28px;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    max-width: 100%;
  }
  .facts dt {
    color: var(--muted);
    font-size: 11.5px;
  }
  .facts dd {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .why {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  /* the tracts a restriction cut the concession into: from when until when, with what, on which cells */
  .tracts {
    margin: 0;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: 100%;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  /* the name of the tracts sits flush, its list under it */
  p.tracts {
    padding-left: 0;
    margin-bottom: -6px;
  }
  .refused {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  /* the optional note of a row, before its ways: no wider than its words */
  .with-note {
    align-items: center;
    width: 100%;
  }
  .note input {
    width: 240px;
    max-width: 100%;
  }
  /* a question on the row — what an approval grants, what a restriction keeps —, and its ways */
  .ask,
  .restrict {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    width: 100%;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--paper-light);
  }
  .asking {
    margin: 0;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  /* the actions a concession keeps: one box each, checked — it keeps all until the person takes one away */
  .keeps {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
  }
  .keep {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }
  /* the expiry of a restriction: a day's box, no wider than a date */
  .until input {
    width: 170px;
  }
</style>
