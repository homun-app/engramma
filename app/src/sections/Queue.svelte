<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Queue: everything that waits for a decision, each a row of
      `QueueList` — the component of two senses — that the page builds from
      the answer, in the list the page names. Every decision goes through
      the one helper (`Decisions`): the buttons of a row hand themselves to
      it, and so do the shortcuts. While a decision is in flight its row
      waits; a refusal is the server's message beside the row, the buttons
      come back, and the list is read again — after a refusal as after a
      decision. How many wait is told to the rail (`waiting`): its orange
      dot reads it.
      The shortcuts are the page's, and the page names them. `j` and `k`
      move the current item, `a` accepts it — with the text as the person
      has it, when that text is open —, `r` rejects it, `e` opens its text,
      Enter opens its note. They are silent while a field has the focus (a
      letter typed is a letter), under any modifier, and when a key is held
      down. Enter belongs to whatever has the focus and acts on something —
      a button, a link, a field: there it is the browser's own. The current
      item is marked on its row (`aria-current`), said by a status, and
      brought into view as it moves; it is always inside the list, and when
      a decided row leaves, the one that took its place is current. And
      the focus stays in the list: a row that held it and left with its
      decision gives it, once the queue is read again, to the row that took
      its place — else to the last of them —, and to the heading of the
      list when no row is left.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`): a first one shows the alert alone; the one
      that follows a decision leaves the rows under it, and the place. The
      alert says when it goes with the focus inside it, and the place is
      kept then too: the row that keeps it, else the title of the page.
      An empty queue says so, and names no key: there is nothing to act
      on.
      Under the title stand the tabs of the Decisions
      (`components/DecisionsTabs.svelte`): this page is the first of the
      two — «To decide» —, and the registry of what was decided is the
      second. The page is handed where it is — its section says which tab
      is in view —, and reads nothing else of the frame. -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import DecisionsTabs from '../components/DecisionsTabs.svelte';
  import Failed from '../components/Failed.svelte';
  import QueueList from '../components/QueueList.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { noteAddress } from '../lib/address';
  import { Decisions, type Decision } from '../lib/decide.svelte';
  import { DECIDE_AND_EDIT, queueItems, queueName, type QueueItem, type QueuePayload } from '../lib/queue';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { session } from '../session.svelte';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';
  import { waiting } from '../waiting.svelte';

  type Out = components['schemas'];

  /** The page is handed where it is: its section says which tab of the Decisions is in view, and nothing else of it is needed. */
  let { section }: { section: PageProps['section'] } = $props();

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let proposals = $state<Out['ProposalOut'][]>([]);
  /** The read of the queue: whether it failed and why, whether an answer is held, and the way out (`lib/read.svelte.ts`). */
  const read = new Read(() => void readProposals());
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it, and no row is waited for. */
  let title = $state<HTMLHeadingElement>();
  /** Where the shortcuts are: the item they act on. The first, until the person moves. */
  let current = $state(0);
  /** The list the page names: its rows are the component's. */
  let list = $state<HTMLUListElement>();
  /** The heading of the list — how many wait, or that nothing does —: it takes the focus when a decision leaves no row to take it. */
  let heading = $state<HTMLHeadingElement>();
  /** How many times the queue was read: a row that left is looked for only after the reading that follows its decision. */
  let readings = $state(0);
  /** The row that held the focus when its decision was taken, if it did — and after which reading to look for it. */
  let held = $state<{ item: string; at: number; after: number } | null>(null);
  /** The component's ways, for the shortcuts: what its buttons do. */
  let rows = $state<ReturnType<typeof QueueList>>();

  /** The decisions of the page: after each — taken, or refused — the queue is read again. */
  const decisions = new Decisions(() => void readProposals());

  function readProposals(): Promise<void> {
    return load(
      requests.begin('proposals'),
      (signal) => api.get(cellPath(paths.proposals), { signal }),
      (answer) => {
        proposals = answer.proposals;
        read.land();
        readings += 1;
        // and the rail's dot knows how many wait
        waiting.queue = answer.proposals.length;
      },
      read.fail,
    );
  }

  onMount(() => void readProposals());

  const items = $derived(queueItems(proposals));
  /** The helper's state, in the component's terms. */
  const busy = $derived(new Set(decisions.busy));
  const errors = $derived(new Map(Object.entries(decisions.refused)));
  /** The current item, held inside the list: one that shrank never leaves the shortcuts past its end. */
  const at = $derived(Math.max(0, Math.min(current, items.length - 1)));
  /** Where the shortcuts are, said: «Item 2 of 3». */
  const position = $derived(items.length > 0 ? tCount(at + 1, 'queue.position', { total: items.length }) : '');

  /** The rows as what can take the focus: the children of the list, one per item. */
  function focusable(): HTMLCollectionOf<HTMLElement> | undefined {
    return list?.children as HTMLCollectionOf<HTMLElement> | undefined;
  }

  // the current item is marked where a reader looks for it — on its row —, and brought into view. The rows are the
  // component's: the page's word is that one attribute, which the component's style tells apart
  $effect(() => {
    const stood = at;
    const count = items.length;
    for (const [index, row] of Array.from(list?.children ?? []).entries()) {
      if (index !== stood || count === 0) {
        row.removeAttribute('aria-current');
      } else {
        row.setAttribute('aria-current', 'true');
        // jsdom, where the tests run, has no scrolling
        row.scrollIntoView?.({ block: 'nearest' });
      }
    }
  });

  /**
   * A button of a row, or a key: the one helper takes the decision, with
   * the page's signal. A row whose write is in flight is left alone here,
   * before anything is begun: to begin its request again is to abort the
   * write on the road, and its answer would be nobody's. (The helper
   * refuses a second decision all the same.)
   */
  function act(item: QueueItem, decision: Decision, payload?: QueuePayload): void {
    if (decisions.isBusy(item.id)) return;
    // a row that holds the focus gives it back when its decision takes it away — once the queue has been read again
    held = list?.contains(document.activeElement)
      ? { item: item.id, at: items.indexOf(item), after: readings }
      : null;
    void decisions.take(item.id, decision, { ...payload, signal: requests.begin(`decision:${item.id}`).signal });
  }

  /**
   * The alert of a failed read is going with the focus inside it — on
   * «Try again» —: the place is kept, as after a good re-read. Nothing is
   * waited for: the title of the page takes the focus. The row that held
   * it when its decision was taken is still there — its decision was
   * refused —: the focus goes back to it. It left: the effect below
   * carries the focus to the row that took its place.
   */
  function keepThePlace(): void {
    const waited = held;
    if (waited === null) {
      title?.focus();
    } else if (items.some((item) => item.id === waited.item)) {
      focusable()?.[waited.at]?.focus();
    }
  }

  // a row that held the focus and left with its decision: the focus stays in the list — on the row that took its place, else on the last of them, else on the heading
  $effect(() => {
    if (held === null || readings <= held.after) return;
    const left = held;
    held = null;
    if (items.some((item) => item.id === left.item)) return;
    const shown = focusable();
    (shown?.[left.at] ?? shown?.[shown.length - 1] ?? heading)?.focus();
  });

  /** The sign of who asks: the two letters of its name — `mcp:claude-code` is «CC». */
  function initials(who: string): string {
    const name = who.includes(':') ? who.slice(who.indexOf(':') + 1) : who;
    const words = name.split(/[-_\s.]+/).filter(Boolean);
    const letters = words.length > 1 ? words[0]![0]! + words[1]![0]! : name.slice(0, 2);
    return letters.toUpperCase();
  }

  /** The colour of who asks, one of six, by its name: the same assistant the same colour. */
  function hueOf(who: string): number {
    let hash = 2166136261;
    for (const unit of who.toLowerCase()) hash = Math.imul(hash ^ unit.codePointAt(0)!, 16777619);
    return (Math.abs(hash) % 6) + 1;
  }

  /** What has the focus makes the shortcuts silent: a field takes its letters. */
  const FIELDS = 'input, textarea, select, [contenteditable]:not([contenteditable="false"])';
  /** What Enter already acts on: there it is the browser's own, and never the page's. */
  const ACTS = 'a, button, input, textarea, select, summary, [role="button"], [role="link"]';

  function keys(event: KeyboardEvent): void {
    // a modifier makes a key the browser's or the system's; a key held down repeats, and one press is one act
    if (event.defaultPrevented || event.isComposing || event.repeat) return;
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
    const focus = event.target instanceof HTMLElement ? event.target : null;
    if (focus?.closest(FIELDS)) return;

    if (event.key === 'j' || event.key === 'k') {
      if (items.length === 0) return;
      current = at + (event.key === 'j' ? 1 : -1);
      event.preventDefault();
      return;
    }
    const item = items[at];
    if (item === undefined) return;
    if (event.key === 'a') {
      rows?.accept(item);
      event.preventDefault();
    } else if (event.key === 'r') {
      act(item, 'reject');
      event.preventDefault();
    } else if (event.key === 'e') {
      rows?.edit(item);
      event.preventDefault();
    } else if (event.key === 'Enter' && !focus?.closest(ACTS)) {
      event.preventDefault();
      router.go(noteAddress(item.id));
    }
  }
</script>

<h1 tabindex="-1" bind:this={title}>{t(router.query.tab==='overview'?'six.todo':'queue.title')}</h1>
{#if router.query.tab==='overview' && session.capabilities}
  {@const cap=session.capabilities}
  <div class="summary">
    {#if cap.sections.includes('settings')}
      <a href="/settings?tab=health" onclick={navigate}>{t('six.cells')} <b>{1+(cap.sections.includes('documents')?cap.documents_cells.length:0)} · {t('six.models')} →</b></a>
    {/if}
    {#if cap.sections.includes('grants')}
      <a href="/assistants" onclick={navigate}>{t('nav.assistants')} <b>{t('six.who')} →</b></a>
      <a href="/grants" onclick={navigate}>{t('nav.grants')} <b>{waiting.asks==null?t('six.view'):tCount(waiting.asks,'grants.asks.count')} →</b></a>
    {/if}
  </div>
{/if}

<DecisionsTabs {section} />

<Failed title={t('queue.failed.title')} message={read.failed} again={read.again} onGone={keepThePlace} />
{#if read.answered}
  <div class="said">
    <!-- the heading of the list: how many wait — or that nothing does. It takes the focus when a decision leaves no row to take it -->
    <h2 class="count" tabindex="-1" bind:this={heading}>
      {items.length > 0 ? tCount(items.length, 'queue.count') : t('queue.empty.title')}
    </h2>
    {#if items.length > 0}<span class="keys">{t('queue.keys')}</span>{/if}
  </div>
  {#if items.length > 0}
    <div class="sheet">
      <!-- the inbox: every proposal a line — who asks and what — and the one chosen read whole beside it. Choosing one is what j and k do -->
      <nav class="index" aria-label={t('queue.index')}>
        {#each items as item, index (item.id)}
          <button type="button" class="pick" aria-current={index === at ? 'true' : undefined} onclick={() => (current = index)}>
            <span class="avatar" data-hue={hueOf(item.who)} aria-hidden="true">{initials(item.who)}</span>
            <span class="what" dir="auto">{queueName(item)}</span>
            <span class="who" dir="auto">{item.who}{item.correction ? ` · ${t('queue.correction')}` : ''}</span>
          </button>
        {/each}
      </nav>
      <ul class="rows" aria-label={t('queue.list')} bind:this={list}>
        <QueueList bind:this={rows} {items} actions={DECIDE_AND_EDIT} {busy} {errors} onAction={act} />
      </ul>
    </div>
    <p class="sr-only" role="status" aria-atomic="true">{position}</p>
  {:else}
    <div class="empty">
      <p>{t('queue.empty.body')}</p>
    </div>
  {/if}
{/if}

<svelte:window onkeydown={keys} />

<style>
  .summary{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,190px),1fr));gap:12px}
  .summary a{padding:18px;border:1px solid var(--line);border-radius:16px;background:var(--surface);display:grid;gap:8px;color:var(--muted);text-decoration:none}
  .summary a:hover{border-color:var(--link)}
  .summary b{font-weight:600;color:var(--link)}
  /* how many wait, and the keys that act on them */
  .said {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 14px;
  }
  .count {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }
  .keys {
    color: var(--muted);
    font-size: 12.5px;
  }
  /* the inbox: the index on the left, the proposal chosen read whole on the right */
  .sheet {
    display: grid;
    grid-template-columns: 340px minmax(0, 1fr);
    min-height: 480px;
    border-radius: var(--radius-lg);
    background: var(--bg);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .index {
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--line);
    background: var(--panel);
  }
  .pick {
    display: grid;
    grid-template-columns: 24px minmax(0, 1fr);
    gap: 1px 10px;
    padding: 11px 16px;
    border: 0;
    border-bottom: 1px solid var(--line);
    background: transparent;
    color: var(--ink);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .pick:hover {
    background: var(--hover);
  }
  .pick[aria-current='true'] {
    background: var(--hover);
    box-shadow: inset 2px 0 0 var(--blue);
  }
  .pick:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }
  .avatar {
    grid-row: 1 / span 2;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--hue-1);
    color: var(--on-blue);
    font-size: 10px;
    font-weight: 600;
  }
  .avatar[data-hue='2'] {
    background: var(--hue-2);
  }
  .avatar[data-hue='3'] {
    background: var(--hue-3);
  }
  .avatar[data-hue='4'] {
    background: var(--hue-4);
  }
  .avatar[data-hue='5'] {
    background: var(--hue-5);
  }
  .avatar[data-hue='6'] {
    background: var(--hue-6);
  }
  .what {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who {
    color: var(--muted);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* wide, the proposal chosen is the only one the right side shows — read whole, at the size of a page;
     the index holds the others, a click away. Narrow, the index goes and the rows are a list again */
  @media (min-width: 901px) {
    .rows > :global(li:not([aria-current='true'])) {
      display: none;
    }
    .rows > :global(li[aria-current='true']) {
      padding: 26px 34px;
      background: transparent;
      box-shadow: none;
      border-top: 0;
      gap: 8px;
      font-size: 14px;
    }
    .rows > :global(li[aria-current='true'] .name) {
      font-size: 20px;
      letter-spacing: -0.015em;
    }
  }
  @media (max-width: 900px) {
    .sheet {
      grid-template-columns: 1fr;
    }
    .index {
      display: none;
    }
  }
</style>
