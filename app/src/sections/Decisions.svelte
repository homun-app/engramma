<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Decisions: the registry of what was decided — who decided, when, what
      and why, and whether it still stands —, with the filters of the
      address (`/decisions?actor=…&since=…&until=…`), written in place as
      the Notes' are, and read by the page as the address says them. The
      ids in a row are the notes': links to them, named by the last eight
      characters — told apart even born together.
      One cancellation: «Cancel this decision» asks its reason first — the
      server takes the reason as a key of its body and asks nothing of
      what it says, so the page asks: a blank one is none —, then sends
      `POST …/decisions/{op}/revert { reason }`, the person's act. A
      refusal is the server's message beside the decision: the question
      stays, with the reason typed — as a text stays in the Queue —, and
      its way comes back. After either the registry is read again — and
      the way waits until that reading has landed: between the two, a click
      would send a second revert; after a cancellation the place is kept: a status that was in the page before
      it had anything to say tells what the server did, and the row — it
      stays, cancelled — takes the focus. While one cancellation is written
      its own way waits; the ways of the other decisions stay open, and the
      end of the first closes no question but its own.
      The bulk cancellation is a part of its own (`decisions/Bulk.svelte`,
      where its file says how): a form, and a preview first — the confirm
      is not in the page before the preview answered —; when a run for real
      ends well, the registry is read again.
      The text of a reason is hostile: it enters as text, never as markup.
      Every name from the memory carries `dir="auto"`.
      Every request carries the signal of this page (`Requests`). -->

<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { ApiError, api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { momentInWords, t, type Key } from '../i18n';
  import { address, noteAddress } from '../lib/address';
  import { shortId } from '../lib/graph';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import Bulk from './decisions/Bulk.svelte';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];

  /** How long after the last letter the actor filter moves: the history is not flooded, the list does not flicker. */
  const TYPING_MS = 250;
  /** What the registry says of a decision, in the page's words; one it does not say is shown as the registry spells it. */
  const DECISION: Record<string, Key> = { accept: 'decisions.accepted', reject: 'decisions.rejected' };

  /** The words of a decision — looked up among the page's own, never among what every object inherits: the word came from the network. */
  function wordOf(decision: string): Key | null {
    return Object.hasOwn(DECISION, decision) ? DECISION[decision]! : null;
  }

  let { query }: { query: PageProps['query'] } = $props();

  /** The filters as the address wrote them: the fields show exactly this — a space typed stays in the field. */
  const filters = $derived({ actor: query.actor ?? '', since: query.since ?? '', until: query.until ?? '' });
  /** A filter as it is asked: trimmed; a blank is none, and is not asked. The days are sent as the address wrote them: the server refuses one that is no day, and its words are shown. */
  const askedFor = $derived({ actor: filters.actor.trim() || undefined, since: filters.since || undefined, until: filters.until || undefined });
  /** Whether any filter is set: an empty registry then is an empty answer. */
  const filtered = $derived(askedFor.actor !== undefined || askedFor.since !== undefined || askedFor.until !== undefined);

  const requests = new Requests();

  let decisions = $state<Out['DecisionOut'][]>([]);
  /** Why the registry could not be read: the server's words, in English. */
  let failed = $state<string | null>(null);
  /** Whether the server answered once: until then, nothing is said to be empty. */
  let read = $state(false);
  /** The actor filter's timer, while the person types. */
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** The registry the page asks for, with the filters of the address. */
  function asked() {
    return withQuery(cellPath(paths.decisions), askedFor);
  }

  function readRegistry(): Promise<void> {
    return load(
      requests.begin('registry'),
      (signal) => api.get(asked(), { signal }),
      (answer) => {
        decisions = answer.decisions;
        read = true;
      },
      (why) => {
        failed = why;
        read = true;
      },
    );
  }

  /** Write the filters in the address, in place: the page then reads them. */
  function set(change: Partial<{ actor: string; since: string; until: string }>): void {
    const all = { ...filters, ...change };
    router.go(
      address('/decisions', {
        // as it was written when it says something, not at all when it is blank
        actor: all.actor.trim() ? all.actor : undefined,
        since: all.since || undefined,
        until: all.until || undefined,
      }),
      { replace: true },
    );
  }

  /** While the person types the actor, the address is written in place, a moment after the last letter. */
  function typing(written: string): void {
    clearTimeout(timer);
    timer = setTimeout(() => set({ actor: written }), TYPING_MS);
  }

  /** Left, or entered: asked at once. */
  function written(value: string): void {
    clearTimeout(timer);
    set({ actor: value });
  }

  /** Enter in the filters: the actor as it stands, now. */
  function enter(event: SubmitEvent & { currentTarget: HTMLFormElement }): void {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('actor');
    if (field instanceof HTMLInputElement) written(field.value);
  }

  // the address decides what is asked: the filters are read in `asked()`, inside this effect, and are what it tracks.
  // What was said of a cancellation before is not said over another registry
  $effect(() => {
    failed = null;
    read = false;
    done = null;
    void readRegistry();
  });

  // ----- one cancellation

  /** The decision whose reason is asked, if any; the reason as the person wrote it. */
  let asking = $state<string | null>(null);
  let reason = $state('');
  /** The decision whose cancellation is being written, if any: its own way waits, and no other. */
  let cancelling = $state<string | null>(null);
  /** The refusal of a cancellation, by decision: said beside it — and the question stays, with its reason. */
  let refused = $state<{ op: string; message: string } | null>(null);
  /** What the server did of the last cancellation, when it did one: said by a status that is in the page before it has anything to say. */
  let done = $state<Out['RevertedOut'] | null>(null);
  /**
   * The way to cancel of each decision, and its row — state, though
   * nothing is drawn from them: a `bind:this` into a plain object is
   * tracked by nothing, and Svelte warns of it on every render. The focus
   * goes from the one that asked to the other after the cancellation.
   */
  const ways = $state<Record<string, HTMLButtonElement | undefined>>({});
  const rows = $state<Record<string, HTMLElement | undefined>>({});
  let field = $state<HTMLInputElement>();

  /** Ask the reason of a decision's cancellation: the focus goes to the field. */
  async function ask(op: string): Promise<void> {
    asking = op;
    reason = '';
    refused = null;
    await tick();
    field?.focus();
  }

  /** Leave a decision as it stands: nothing is sent, and the focus goes back to the way that asked. Only the question of that decision: another opened meanwhile is not this one's to close. */
  async function keep(op: string): Promise<void> {
    if (asking !== op) return;
    asking = null;
    await tick();
    ways[op]?.focus();
  }

  /**
   * Cancel one decision, with its reason: the person's act. A refusal is
   * said beside the decision, and the question stays with its reason; a
   * success is told by the status, and the place is kept: the question of
   * this decision closes — another's stays —, and its row, which the
   * re-read keeps, takes the focus. After either the registry is read
   * again: a refusal says it moved under the page. The way waits until
   * that reading has landed — between the two, the question is still open,
   * and a click on its way would send a second revert.
   */
  async function cancel(op: string): Promise<void> {
    if (cancelling === op) return;
    const request = requests.begin(`revert:${op}`);
    cancelling = op;
    refused = null;
    let outcome: Out['RevertedOut'] | null = null;
    try {
      outcome = await api.send('POST', cellPath(paths.revertOne, { op }), { reason: reason.trim() }, {
        signal: request.signal,
      });
    } catch (error) {
      if (request.signal.aborted) return;
      // what the client throws that is not its one shape is a mistake of the app: thrown back, and the way comes back
      if (!(error instanceof ApiError)) {
        if (cancelling === op) cancelling = null;
        throw error;
      }
      refused = { op, message: error.message };
    } finally {
      // the page went: its question is nobody's now
      if (request.signal.aborted && cancelling === op) cancelling = null;
    }
    if (request.signal.aborted) return;
    await readRegistry();
    if (cancelling === op) cancelling = null;
    if (outcome === null) return;
    done = outcome;
    if (asking === op) {
      asking = null;
      await tick();
      rows[op]?.focus();
    }
  }

  /** Enter in the question, or its way: the cancellation, with the reason as it stands — if it is one, and none is in flight. */
  function cancelIt(event: SubmitEvent, op: string): void {
    event.preventDefault();
    if (reason.trim() && cancelling !== op) void cancel(op);
  }

  onDestroy(() => {
    clearTimeout(timer);
    requests.abort();
  });
</script>

<h1>{t('nav.decisions')}</h1>

<form class="filters" aria-label={t('decisions.filters')} onsubmit={enter}>
  <div class="field">
    <label for="decisions-actor">{t('decisions.actor')}</label>
    <input
      id="decisions-actor"
      name="actor"
      type="search"
      value={filters.actor}
      placeholder={t('decisions.actor.placeholder')}
      autocomplete="off"
      oninput={(event) => typing(event.currentTarget.value)}
      onchange={(event) => written(event.currentTarget.value)}
    />
  </div>
  <div class="field">
    <label for="decisions-since">{t('filter.since')}</label>
    <input
      id="decisions-since"
      type="date"
      value={filters.since}
      max={filters.until || undefined}
      onchange={(event) => set({ since: event.currentTarget.value })}
    />
  </div>
  <div class="field">
    <label for="decisions-until">{t('filter.until')}</label>
    <input
      id="decisions-until"
      type="date"
      value={filters.until}
      min={filters.since || undefined}
      onchange={(event) => set({ until: event.currentTarget.value })}
    />
  </div>
</form>

<!-- in the page before it has anything to say: a reader hears its text change, never its arrival -->
<p class="done" role="status">
  {done === null ? '' : t(done.outcome === 'purged' ? 'decisions.cancel.done.purged' : 'decisions.cancel.done.reverted')}
</p>

{#if failed}
  <p class="failed" role="alert">{t('decisions.failed.title')} <span lang="en">{failed}</span></p>
{:else if decisions.length > 0}
  <!-- the rows before stay while a new answer is on its way: the list says it is busy, and is no list at all until something is in it -->
  <ul class="decisions" aria-label={t('decisions.list')} aria-busy={!read}>
    {#each decisions as decision (decision.op_id)}
      {@const word = wordOf(decision.decision)}
      <li
        class="decision"
        class:cancelled={decision.state === 'reverted'}
        tabindex="-1"
        bind:this={rows[decision.op_id]}
      >
        <p class="what">
          <b>
            {#if word}{t(word)}
            {:else}<span lang="en" dir="auto">{decision.decision}</span>{/if}
          </b>
          <span class="label">{t('decisions.proposal')}</span>
          <a href={noteAddress(decision.proposal)} onclick={navigate}>{shortId(decision.proposal)}</a>
          {#if decision.target}
            <span class="label">{t('decisions.target')}</span>
            <a href={noteAddress(decision.target)} onclick={navigate}>{shortId(decision.target)}</a>
          {/if}
        </p>
        <dl class="facts">
          <div>
            <dt>{t('decisions.actor')}</dt>
            <dd class="actor" dir="auto">{decision.actor}</dd>
          </div>
          <div>
            <dt>{t('decisions.when')}</dt>
            <dd><time datetime={decision.decided_at}>{momentInWords(decision.decided_at)}</time></dd>
          </div>
          {#if decision.reason}
            <div>
              <dt>{t('why')}</dt>
              <dd class="reason" dir="auto">{decision.reason}</dd>
            </div>
          {/if}
        </dl>
        {#if decision.state === 'reverted'}
          <p class="state">{t('decisions.cancelled')}</p>
        {:else if asking === decision.op_id}
          <form class="ask" aria-labelledby="decision-ask" onsubmit={(event) => cancelIt(event, decision.op_id)}>
            <p class="asking" id="decision-ask">{t('decisions.cancel.asking')}</p>
            <label class="sr-only" for="decision-reason">{t('decisions.cancel.reason')}</label>
            <input
              id="decision-reason"
              bind:this={field}
              bind:value={reason}
              type="text"
              autocomplete="off"
              onkeydown={(event) => {
                if (event.key === 'Escape' && !event.isComposing) {
                  event.preventDefault();
                  void keep(decision.op_id);
                }
              }}
            />
            <div class="acts">
              <button
                type="submit"
                class="button"
                disabled={!reason.trim() || cancelling === decision.op_id}
                aria-busy={cancelling === decision.op_id}>{t('decisions.cancel.ok')}</button
              >
              <button
                type="button"
                class="button-quiet"
                disabled={cancelling === decision.op_id}
                onclick={() => void keep(decision.op_id)}
              >
                {t('decisions.cancel.keep')}
              </button>
            </div>
          </form>
        {:else}
          <button
            type="button"
            class="button-quiet"
            bind:this={ways[decision.op_id]}
            onclick={() => void ask(decision.op_id)}>{t('decisions.cancel')}</button
          >
        {/if}
        {#if refused !== null && refused.op === decision.op_id}
          <!-- the server's words, as they are: English, whatever the language of the page -->
          <p class="refused" role="alert" lang="en">{refused.message}</p>
        {/if}
      </li>
    {/each}
  </ul>
{:else if read}
  <div class="empty">
    {#if filtered}
      <h2>{t('decisions.nothing.title')}</h2>
      <p><a href="/decisions" onclick={navigate}>{t('filter.clear')}</a></p>
    {:else}
      <h2>{t('decisions.empty.title')}</h2>
      <p>{t('decisions.empty.body')}</p>
    {/if}
  </div>
{/if}

<!-- the bulk cancellation: a part of this page, in its own file -->
<Bulk onDone={() => void readRegistry()} />

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px 14px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .field label {
    color: var(--muted);
    font-size: 12px;
  }
  .field input {
    box-sizing: border-box;
    min-width: 0;
    padding: 7px 10px;
    border-radius: 9px;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .field input[type='search'] {
    width: 220px;
  }
  .field input::placeholder {
    color: var(--muted);
  }
  .field input:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
  }

  .failed {
    margin: 0;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--muted);
  }
  .failed span {
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  /* the registry: a decision a row */
  .decisions {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .decision {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  /* a decision cancelled: its border dashed, as a fact that no longer holds */
  .decision.cancelled {
    border: 1px dashed var(--line);
  }
  .what {
    margin: 0;
    font-size: 13.5px;
    overflow-wrap: anywhere;
  }
  .facts {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 18px;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    gap: 1px;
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
  .state {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--line);
    color: var(--muted);
    font-size: 12.5px;
  }
  /* a link in text is `--link`: the blue of the brand is a fill */
  .what a {
    color: var(--link);
  }
  /* what the server did of a cancellation: a line that speaks, and is nothing before */
  .done {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  /* the question of a reason, and its ways */
  .ask {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    width: 100%;
  }
  .ask p {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .ask input {
    box-sizing: border-box;
    width: 100%;
    max-width: 420px;
    padding: 7px 10px;
    border-radius: 9px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .ask input:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
  }
  .refused {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 20px 12px;
  }
  .empty h2 {
    margin: 0;
    font-size: 16px;
  }
  .empty p {
    margin: 0;
    color: var(--muted);
  }
  /* a link in text is `--link`: the blue of the brand is a fill */
  .empty a {
    color: var(--link);
  }
</style>
