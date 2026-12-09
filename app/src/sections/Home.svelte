<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Home, from the mockup «Costellazione»: the big search on top, over
      the islands of the memory — of what it is made; then what waits, the
      proposals, with Accept and Reject on the first two; and «In brief»,
      the numbers, with the card of an update when there is one.
      A memory that is empty shows no empty map: it says how to start.
      The calls that are secondary — the update, the assistants, the
      devices — fail alone: their part goes, the page stays; the assistants
      and the devices are asked for only when the server serves their
      sections. Every request carries the signal of this page (`Requests`):
      none outlives it, and a late answer never lands.
      A decision goes through one helper, `Decisions`: the keyboard and the
      shortcuts are the Queue's. The rows are `QueueList`'s — the component
      of two senses, which knows nothing of a proposal: the page builds
      them from the answer, names the list around them, and hands the page's
      own helper to their buttons. How many wait is told to the rail
      (`waiting`): its orange dot reads it — on the Queue; and whether a
      version is out, on Updates, from the update the page reads. After a
      decision the page says what was done, and how many wait — by a status
      that is in the page before it has anything to say, once the list is
      read again —, and the focus goes to the heading of the panel when the
      row that held it left.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`): the three primary reads share one alert —
      each fails alone, and the first of them is said —, and what the page
      holds stays under it. When the alert goes with the focus inside it,
      the title of the page takes it.
      The page is handed where it is: its section names the id of the page's
      search box, and nothing else of it is needed. The one thing it reads
      back is the registry, inside a function and never while it loads: the
      capability of a section is the registry's to say, not a string of
      this page's. -->

<script lang="ts" module>
  import type { Decision } from '../lib/decide.svelte';
  import type { Key } from '../i18n';

  /**
   * What the status says of a decision once the server took it — the
   * three, each in its own word: an edit is never announced «Rejected.».
   * A table over every decision, so that the day the Home can edit, a word
   * missing is a compile error.
   */
  export const DONE: Record<Decision, Key> = {
    accept: 'home.decision.accepted',
    reject: 'home.decision.rejected',
    edit: 'home.decision.edited',
  };
</script>

<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  // the component under another name: `Map` here would shadow the map of the language, and the page builds one
  import MemoryMap from '../components/Map.svelte';
  import Failed from '../components/Failed.svelte';
  import QueueList from '../components/QueueList.svelte';
  import SearchBox from '../components/SearchBox.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { apiPath, paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { address, noteAddress } from '../lib/address';
  import { Decisions } from '../lib/decide.svelte';
  import { islandOf, TAG_ISLANDS } from '../lib/graph';
  import { DECIDE, queueItems, type QueueItem, type QueuePayload } from '../lib/queue';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import { sections, type Section } from '../sections';
  import { session } from '../session.svelte';
  import { waiting } from '../waiting.svelte';

  type Out = components['schemas'];

  let { section }: { section: Section } = $props();
  /** The id of the page's search box, named after its section: two pages never share one. */
  const boxId = $derived(`${section.id}-question`);

  /** How many proposals are decided from here; the others wait in the Queue. */
  const FIRST = 2;
  /** How many the Home lists at most — a long queue is the Queue's page, a step away. */
  const SHOWN = 8;
  /** The notes of the week: those born in the last seven days. */
  const WEEK = 7 * 86_400_000;

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let overview = $state<Out['OverviewOut'] | null>(null);
  let islands = $state<Out['IslandsOut'] | null>(null);
  let proposals = $state<Out['ProposalOut'][]>([]);
  let update = $state<Out['UpdatesOut'] | null>(null);
  /** How many assistants are connected to this memory; null until the server said. */
  let assistants = $state<number | null>(null);
  /** How many devices the memory reaches; null until the server said. */
  let devices = $state<number | null>(null);
  /** The three primary reads: each fails alone, and one alert says the first of them — in the order of the page. «Try again» asks each of them again (`lib/read.svelte.ts`). */
  const reads = {
    overview: new Read(() => void readOverview()),
    islands: new Read(() => void readIslands()),
    proposals: new Read(() => void readProposals()),
  };
  /** What the one alert says: the words of the first read that failed, or nothing. */
  const failed = $derived(reads.overview.failed ?? reads.islands.failed ?? reads.proposals.failed);
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();
  /** A secondary call that fails says nothing: its part is taken away, never the page. */
  const quiet = (): void => undefined;

  /** The decisions of the page: after each — taken, or refused — the proposals are read again. The page keeps that reading, to wait for it before it speaks. */
  let reread: Promise<void> = Promise.resolve();
  const decisions = new Decisions(() => {
    reread = readProposals();
  });

  function readOverview(): Promise<void> {
    const since = new Date(Date.now() - WEEK).toISOString().slice(0, 10);
    return load(
      requests.begin('overview'),
      (signal) => api.get(withQuery(cellPath(paths.overview), { since }), { signal }),
      (answer) => {
        overview = answer;
        reads.overview.land();
      },
      reads.overview.fail,
    );
  }

  function readIslands(): Promise<void> {
    return load(
      requests.begin('islands'),
      (signal) => api.get(withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), { signal }),
      (answer) => {
        islands = answer;
        reads.islands.land();
      },
      reads.islands.fail,
    );
  }

  function readProposals(): Promise<void> {
    return load(
      requests.begin('proposals'),
      (signal) => api.get(cellPath(paths.proposals), { signal }),
      (answer) => {
        proposals = answer.proposals;
        reads.proposals.land();
        // and the rail's dot knows how many wait
        waiting.queue = answer.proposals.length;
      },
      reads.proposals.fail,
    );
  }

  /** «Try again»: the three primary reads are asked again — the same addresses. An alert goes when its read lands, and the focus inside it goes to the title of the page; a read that fails again keeps it there. */
  function again(): void {
    for (const read of Object.values(reads)) read.again();
  }

  function readUpdate(): Promise<void> {
    return load(
      requests.begin('update'),
      (signal) => api.get(apiPath(paths.updates), { signal, unreachable: false }),
      (answer) => {
        update = answer;
        // and the rail's dot knows whether a version is out
        waiting.update = answer.state === 'outdated';
      },
      quiet,
    );
  }

  /** The two counts behind a section: asked for only when the server serves it — and what it serves for a section, the registry says. */
  function readCounts(): void {
    const served = session.capabilities?.sections ?? [];
    const serves = (id: 'assistants' | 'devices'): boolean =>
      served.includes(sections.find((section) => section.id === id)?.capability ?? '');
    if (serves('assistants')) {
      void load(
        requests.begin('assistants'),
        (signal) => api.get(apiPath(paths.assistants), { signal, unreachable: false }),
        (answer) => {
          // connected to THIS memory: an entry is of it when the root it
          // points at is the one the server serves — the entries of a
          // computer can all point at another root
          assistants = answer.clients.filter((client) => client.connected && client.root === 'served').length;
        },
        quiet,
      );
    }
    if (serves('devices')) {
      void load(
        requests.begin('devices'),
        (signal) => api.get(apiPath(paths.devices), { signal, unreachable: false }),
        (answer) => {
          devices = answer.devices.length;
        },
        quiet,
      );
    }
  }

  onMount(() => {
    void readOverview();
    void readIslands();
    void readProposals();
    void readUpdate();
    readCounts();
  });

  /** A memory with no living note: nothing to draw. */
  const empty = $derived(overview?.notes_total === 0);
  /** What waits, counted — the words of the heading. */
  const waitingSaid = $derived(
    proposals.length === 0 ? t('home.proposals.none') : tCount(proposals.length, 'home.proposals'),
  );
  /** The version to move to, when there is one. */
  const latest = $derived(update?.state === 'outdated' ? update.latest : null);

  /** The big search: the question goes to the Search, as a step in the history. */
  function search(question: string): void {
    router.go(question ? address('/search', { q: question }) : '/search');
  }

  function openNote(id: string): void {
    router.go(noteAddress(id));
  }

  /**
   * An island of the hero is a way in: it opens in the Search — in the
   * address, so Back comes back to the Home — and its nodes are its notes,
   * by its tag or by its type, as the plan says.
   */
  function enter(entity: string): void {
    if (islandOf(entity)) router.go(address('/search', { island: entity }));
  }

  /** The rows of what waits, as the component shows them. */
  const items = $derived(queueItems(proposals));
  /** The helper's state, in the component's terms. */
  const busy = $derived(new Set(decisions.busy));
  const errors = $derived(new Map(Object.entries(decisions.refused)));
  /** The list of what waits, and the heading of its panel: the heading takes the focus when the row that held it leaves with its decision. */
  let list = $state<HTMLUListElement>();
  let waitingTitle = $state<HTMLHeadingElement>();
  /** What the server did of the last decision, once the reading that followed has ended: said by a status that is in the page before it has anything to say. `counted`: whether the server said how many wait — a reading that failed leaves the count of before, which is not said. */
  let done = $state<{ decision: Decision; counted: boolean } | null>(null);
  /** What the status says: what was done, and how many wait when the server said it. */
  const told = $derived.by(() => {
    if (done === null) return '';
    const what = t(DONE[done.decision]);
    return done.counted ? t('home.decision.counted', { what, count: waitingSaid }) : what;
  });

  /** The focus fell with an element that left: nothing holds it now. */
  function fallen(): boolean {
    const focus = document.activeElement;
    return focus === null || focus === document.body || !focus.isConnected;
  }

  /**
   * A button of a row: the page's own helper takes the decision, with the
   * page's signal. A row whose write is in flight is left alone — to
   * begin its request again is to abort the write on the road. The page
   * waits for the reading that follows the decision, then says what was
   * done (`said`).
   */
  function act(item: QueueItem, decision: Decision, payload?: QueuePayload): void {
    if (decisions.isBusy(item.id)) return;
    const signal = requests.begin(`decision:${item.id}`).signal;
    // what holds the focus inside the list, if anything: when its row leaves with its decision, the heading of the panel takes the focus
    const pressed = list?.contains(document.activeElement) ? document.activeElement : null;
    void decisions
      .take(item.id, decision, { ...payload, signal })
      // the helper has begun the reading that follows: it is waited for, so what is said is never the count of before
      .then(() => reread)
      .then(() => tick())
      .then(() => said(item, decision, signal, pressed));
  }

  /**
   * The reading that followed a decision has ended: what the server did
   * is said by the status — and how many wait, when the server said it —,
   * and the focus goes to the heading of the panel when the row that held
   * it left. A refusal says nothing here: the alert beside the row does.
   * Nor does a page that stopped waiting.
   */
  function said(item: QueueItem, decision: Decision, signal: AbortSignal, pressed: Element | null): void {
    if (signal.aborted || Object.hasOwn(decisions.refused, item.id)) return;
    done = { decision, counted: reads.proposals.failed === null };
    if (pressed !== null && !pressed.isConnected && fallen()) waitingTitle?.focus();
  }
</script>

<h1 tabindex="-1" bind:this={title}>{t('home.title')}</h1>

<Failed title={t('home.failed.title')} message={failed} {again} onGone={() => title?.focus()} />

<div class="home">
  <section class="hero">
    {#if empty}
      <div class="empty center">
        <h2>{t('home.empty.title')}</h2>
        <p>{t('home.empty.body')}</p>
        <p><code>engramma connect</code></p>
      </div>
    {:else}
      <div class="canvas">
        <MemoryMap mode="islands" {islands} onOpen={openNote} onFocus={enter} />
      </div>
    {/if}
    <SearchBox id={boxId} onAsk={search} />
  </section>

  <div class="aside">
    <section class="panel" aria-labelledby="waiting-title">
      <!-- it takes the focus when a decision takes away the row that held it -->
      <h2 id="waiting-title" tabindex="-1" bind:this={waitingTitle}>{waitingSaid}</h2>
      <!-- in the page before it has anything to say: a reader hears its text change, never its arrival -->
      <p class="sr-only" role="status">{told}</p>
      {#if proposals.length > 0}
        <!-- the list is the page's, and its name; the rows are the component's: the first two can be decided from here -->
        <ul class="proposals" aria-label={t('queue.list')} bind:this={list}>
          <QueueList items={items.slice(0, FIRST)} actions={DECIDE} {busy} {errors} onAction={act} />
          <QueueList items={items.slice(FIRST, SHOWN)} actions={[]} {busy} {errors} onAction={act} />
        </ul>
        <a class="all" href="/queue" onclick={navigate}>{t('home.proposals.all')}</a>
      {/if}
    </section>

    <section class="panel" aria-labelledby="brief-title">
      <h2 id="brief-title">{t('home.brief')}</h2>
      {#if overview}
        <ul class="chips">
          <li>{tCount(overview.notes_total, 'home.brief.notes')}</li>
          {#if assistants !== null}<li>{tCount(assistants, 'home.brief.assistants')}</li>{/if}
          {#if devices !== null}<li>{tCount(devices, 'home.brief.devices')}</li>{/if}
          <li>{tCount(overview.notes_since, 'home.brief.week')}</li>
        </ul>
      {/if}
      {#if latest}
        <p class="update">
          <b>{t('home.update.available', { version: latest.version })}</b>
          <a href="/updates" onclick={navigate}>{t('home.update.notes')}</a>
        </p>
      {/if}
    </section>
  </div>
</div>

<style>
  /* the Home is one surface in two parts: the sky of the memory — the
     map, the big search over its foot — and beside it what waits and the
     numbers, parted by hairlines, never boxed one by one */
  .home {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--panel);
    overflow: hidden;
  }
  @media (max-width: 1000px) {
    .home {
      grid-template-columns: 1fr;
    }
    .aside {
      border-left: 0;
      border-top: 1px solid var(--line);
    }
  }
  /* the sky: the wash, lit in its middle by the accent; the map fills it
     up to the width the Search gives it — the same graph has the same
     size on the two pages */
  .hero {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 14px;
    min-height: 420px;
    padding: 18px 22px 20px;
    background: radial-gradient(ellipse 70% 60% at 50% 42%, var(--accent-soft), var(--wash) 72%);
  }
  .canvas {
    width: 100%;
    max-width: 760px;
    margin: 0 auto;
  }
  .aside {
    display: flex;
    flex-direction: column;
    border-left: 1px solid var(--line);
    background: var(--bg);
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 16px 18px;
  }
  .panel + .panel {
    border-top: 1px solid var(--line);
  }
  .panel h2 {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
  }

  /* the list is the page's: what a row shows and how it waits is the
     component's (`QueueList`) */
  .proposals {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .all {
    align-self: flex-start;
    color: var(--link);
    font-size: 12.5px;
    text-decoration: none;
  }
  .all:hover {
    text-decoration: underline;
  }

  /* the numbers: one per line, the figure first, as the eye scans them */
  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .chips li {
    padding: 7px 0;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .chips li + li {
    border-top: 1px solid var(--line);
  }
  .update {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .update b,
  .update a {
    color: var(--link);
  }
  .update a {
    font-size: 12.5px;
  }
</style>
