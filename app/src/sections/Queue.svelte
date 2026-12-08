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
      again (`Failed`): a first one shows the alert alone; the one that
      follows a decision leaves the rows under it, and the place. An empty
      queue says so, and names no key: there is nothing to act on. -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Failed, { holdsTheFocus } from '../components/Failed.svelte';
  import QueueList from '../components/QueueList.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { noteAddress } from '../lib/address';
  import { Decisions, type Decision } from '../lib/decide.svelte';
  import { DECIDE_AND_EDIT, queueItems, type QueueItem, type QueuePayload } from '../lib/queue';
  import { Requests, load } from '../lib/requests';
  import { router } from '../router.svelte';
  import type { PageProps } from '../sections';
  import { waiting } from '../waiting.svelte';

  type Out = components['schemas'];

  /** The page is handed where it is: its section names it, and nothing else of it is needed. */
  let { section }: { section: PageProps['section'] } = $props();

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let proposals = $state<Out['ProposalOut'][]>([]);
  /** Why the queue could not be read: the server's words, in English. */
  let failed = $state<string | null>(null);
  /** Whether the server answered once — well: until then, nothing is said to be empty, and a read that fails shows the alert alone. After an answer, the rows stay under the alert of a read that fails. */
  let read = $state(false);
  /** The title of the page: it takes the focus when the alert of a failed read goes while it held it, and no row is waited for. */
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
        // the alert goes with this answer: a focus it holds would fall to the body with it
        const again = holdsTheFocus();
        const waited = held;
        proposals = answer.proposals;
        read = true;
        failed = null;
        readings += 1;
        // and the rail's dot knows how many wait
        waiting.queue = answer.proposals.length;
        if (!again) return;
        if (waited === null) {
          // nothing is waited for: the title of the page takes the focus
          title?.focus();
        } else if (items.some((item) => item.id === waited.item)) {
          // the row that held it did not leave — its decision was refused: the focus goes back to it. (Had it left, the effect below would carry it to the row that took its place.)
          (list?.children[waited.at] as HTMLElement | undefined)?.focus();
        }
      },
      (why) => {
        failed = why;
      },
    );
  }

  /** «Try again»: the queue is read again — the same address. The alert goes when the answer lands, and the focus it held goes on: to the row that keeps the place, else to the title of the page. */
  function again(): void {
    void readProposals();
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

  // a row that held the focus and left with its decision: the focus stays in the list — on the row that took its place, else on the last of them, else on the heading
  $effect(() => {
    if (held === null || readings <= held.after) return;
    const left = held;
    held = null;
    if (items.some((item) => item.id === left.item)) return;
    // the rows are the children of the list, and each can take the focus
    const shown = list?.children as HTMLCollectionOf<HTMLElement> | undefined;
    (shown?.[left.at] ?? shown?.[shown.length - 1] ?? heading)?.focus();
  });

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

<h1 tabindex="-1" bind:this={title}>{t(`nav.${section.id}`)}</h1>

{#if failed}
  <Failed title={t('queue.failed.title')} message={failed} {again} />
{/if}
{#if read}
  <div class="said">
    <!-- the heading of the list: how many wait — or that nothing does. It takes the focus when a decision leaves no row to take it -->
    <h2 class="count" tabindex="-1" bind:this={heading}>
      {items.length > 0 ? tCount(items.length, 'queue.count') : t('queue.empty.title')}
    </h2>
    {#if items.length > 0}<span class="keys">{t('queue.keys')}</span>{/if}
  </div>
  {#if items.length > 0}
    <div class="sheet">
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
    font-size: 14px;
    font-weight: 650;
  }
  .keys {
    color: var(--muted);
    font-size: 12.5px;
  }
  .sheet {
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .rows {
    list-style: none;
    margin: 0;
    padding: 2px 6px;
  }
</style>
