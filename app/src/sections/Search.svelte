<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Search: one page, three ways, and the address decides which.
      `/search` alone is the islands — the memory from far, a click on an
      island opening it in place, its notes around it and beside it.
      `/search?q=…` is the question and the time: the hits on the map with
      their tags, the same notes beside, and the line of time under the
      map, which asks the question again at a day.
      `/search?focus=…&depth=…` is the focus and its neighbours: the entity
      at the centre, a ring a depth, «+N» for what a depth left out, the
      notes about the entity beside; the way taken is on top, as crumbs.
      A click on a node is a new entry in the history, so Back returns to
      the focus before; the crumbs follow, cut where the address returns.
      Beside the map there is always the list of the notes it lights: the
      map helps to understand, the list to read.
      The page is handed the query of its address and reads nothing else of
      the bar. Every request carries the signal of this page (`Requests`),
      and the requests before are aborted when the address changes: a late
      answer never lands on a view that moved. -->

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import Map from '../components/Map.svelte';
  import NoteCard from '../components/NoteCard.svelte';
  import Timeline from '../components/Timeline.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { address } from '../lib/address';
  import {
    entityName,
    islandOf,
    neighborsGraph,
    notesGraph,
    searchGraph,
    TAG_ISLANDS,
    type Graph,
  } from '../lib/graph';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];
  type Island = { kind: 'tag' | 'type'; key: string };

  /** How many hits, how many notes of an island, the map holds. */
  const LIMIT = 40;
  /** How far a walk goes at most: the server's cap. */
  const FARTHEST = 3;
  /** How long after the last letter the box moves: the history is not flooded, the list does not flicker. */
  const TYPING_MS = 250;

  let { query }: { query: PageProps['query'] } = $props();

  /** The focus of the address, and how many steps out: one when absent or no number, never more than three. */
  const focus = $derived(query.focus);
  const depth = $derived(Math.min(FARTHEST, Math.max(1, Math.floor(Number(query.depth)) || 1)));
  const way = $derived(focus !== undefined ? 'focus' : query.q !== undefined ? 'question' : 'islands');

  const requests = new Requests();

  let islands = $state<Out['IslandsOut'] | null>(null);
  /** What the map draws, built from the answer. */
  let graph = $state<Graph | null>(null);
  /** The notes beside the map: the ones it lights. */
  let notes = $state<Out['NoteOut'][]>([]);
  /** Why the map could not be drawn; why the list could not be read: the server's words, in English. */
  let failed = $state<string | null>(null);
  let unlisted = $state<string | null>(null);
  /** An island opened in place, in the way of the islands. */
  let opened = $state<Island | null>(null);
  /** The focuses walked, the last the one in view: the crumbs. */
  let chain = $state<string[]>([]);
  /**
   * Where in time a question was asked, and which question: another
   * question starts at the present, with no state to reset.
   */
  let journey = $state<{ q: string; at: Date | null } | null>(null);
  /** Where in time this question is asked: `null` is the present. */
  const at = $derived(journey !== null && journey.q === query.q ? journey.at : null);
  /** Whether the view was read once: until then, nothing is said to answer nothing. */
  let read = $state(false);
  /** The box's timer, while the person types. */
  let timer: ReturnType<typeof setTimeout> | undefined;

  function seeIslands(): Promise<void> {
    return load(
      requests.ask('islands'),
      (signal) => api.get(withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), { signal }),
      (answer) => {
        islands = answer;
        read = true;
      },
      (why) => {
        failed = why;
      },
    );
  }

  function ask(text: string, when: Date | null): Promise<void> {
    return load(
      requests.ask('question'),
      (signal) =>
        api.get(withQuery(cellPath(paths.search), { q: text, at: when?.toISOString(), limit: LIMIT }), {
          signal,
        }),
      (answer) => {
        graph = searchGraph(answer);
        notes = answer.hits.map((hit) => hit.note);
        read = true;
      },
      (why) => {
        failed = why;
      },
    );
  }

  /** The walk around the entity, and the notes about it: the list may fail alone. */
  function lookAround(entity: string, steps: number): Promise<void> {
    return Promise.all([
      load(
        requests.ask('walk'),
        (signal) => api.get(withQuery(cellPath(paths.neighbors), { entity, depth: steps }), { signal }),
        (answer) => {
          graph = neighborsGraph(answer);
          read = true;
        },
        (why) => {
          failed = why;
        },
      ),
      load(
        requests.ask('story'),
        (signal) => api.get(withQuery(cellPath(paths.timeline), { entity }), { signal }),
        (answer) => {
          notes = answer.notes;
        },
        (why) => {
          unlisted = why;
        },
      ),
    ]).then(() => undefined);
  }

  /** An island opened in place: its notes, by its tag or by its type. If they cannot be read, the island stays alone and the list says why. */
  function open(island: Island): Promise<void> {
    opened = island;
    read = false;
    const by = island.kind === 'tag' ? { tag: island.key } : { type: island.key };
    return load(
      requests.ask('island'),
      (signal) => api.get(withQuery(cellPath(paths.notes), { ...by, limit: LIMIT }), { signal }),
      (page) => {
        graph = notesGraph(island, page);
        notes = page.notes;
        read = true;
      },
      (why) => {
        graph = notesGraph(island, { notes: [], next_cursor: null });
        notes = [];
        read = true;
        unlisted = why;
      },
    );
  }

  /** Back from an island to the whole memory: in place — the address never moved. The island's own request ends. */
  function close(): void {
    requests.abort('island');
    opened = null;
    graph = null;
    notes = [];
  }

  // the address — and the day — decide what is asked; when they change, the requests before are aborted
  $effect(() => {
    const entity = focus;
    const steps = depth;
    const text = query.q;
    const when = at;
    failed = null;
    unlisted = null;
    notes = [];
    graph = null;
    read = false;
    if (entity !== undefined) void lookAround(entity, steps);
    else if (text !== undefined) void ask(text, when);
    else void seeIslands();
    return () => requests.abort();
  });

  // an island stays opened only while the way of the islands holds
  $effect(() => {
    void way;
    void focus;
    if (untrack(() => opened) !== null) close();
  });

  // the crumbs: a focus already on the way cuts it where it stands — the person went Back, or chose a crumb; a new one is appended
  $effect(() => {
    const entity = focus;
    const walked = untrack(() => chain);
    if (entity === undefined) {
      if (walked.length > 0) chain = [];
      return;
    }
    const stood = walked.indexOf(entity);
    // already the last of the way: nothing to do
    if (stood !== -1 && stood === walked.length - 1) return;
    chain = stood === -1 ? [...walked, entity] : walked.slice(0, stood + 1);
  });

  /** Whether the map has something to draw. */
  const drawn = $derived(
    way === 'islands' && opened === null ? islands !== null : (graph?.nodes.length ?? 0) > 0,
  );
  /** Whether the list stands beside the map: it does in every way but the islands from far. */
  const listed = $derived(read && (way !== 'islands' || opened !== null));
  const title = $derived(
    opened
      ? t('search.inIsland', { name: opened.key })
      : focus !== undefined
        ? t('search.notes', { name: entityName(focus) })
        : t('search.answer'),
  );

  function openNote(id: string): void {
    router.go(`/notes/${encodeURIComponent(id)}`);
  }

  /**
   * A node of the map was asked for. In the islands an island opens in
   * place; anything else is a focus — a new entry in the history, so Back
   * returns to the view before.
   */
  function focusOn(entity: string): void {
    const island = islandOf(entity);
    if (way === 'islands' && island) {
      void open(island);
      return;
    }
    router.go(address('/search', { focus: island?.key ?? entity, depth: '1' }));
  }

  /** The same focus seen wider: the entry is written in place — the way taken does not grow. */
  function widen(steps: number): void {
    if (focus !== undefined) {
      router.go(address('/search', { focus, depth: String(steps) }), { replace: true });
    }
  }

  /** The line of time moved: the question is asked again at that day. */
  function travel(when: Date | null): void {
    journey = { q: query.q ?? '', at: when };
  }

  /** While the person types, the address is written in place, a moment after the last letter. */
  function typing(event: Event & { currentTarget: HTMLInputElement }): void {
    const text = event.currentTarget.value;
    clearTimeout(timer);
    timer = setTimeout(() => router.go(address('/search', { q: text }), { replace: true }), TYPING_MS);
  }

  /** Enter is a step in the history. */
  function enter(event: SubmitEvent & { currentTarget: HTMLFormElement }): void {
    event.preventDefault();
    clearTimeout(timer);
    const asked = event.currentTarget.elements.namedItem('q');
    const text = asked instanceof HTMLInputElement ? asked.value.trim() : '';
    router.go(text ? address('/search', { q: text }) : '/search');
  }

  onDestroy(() => clearTimeout(timer));
</script>

<h1>{t('search.title')}</h1>

<form class="ask" role="search" onsubmit={enter}>
  <label class="sr-only" for="search-question">{t('search.label')}</label>
  <input
    id="search-question"
    name="q"
    type="search"
    value={query.q ?? ''}
    placeholder={t('search.placeholder')}
    autocomplete="off"
    oninput={typing}
  />
  <button type="submit" class="button">{t('search.go')}</button>
</form>

<nav class="way" aria-label={t('search.crumbs.label')}>
  <ol class="crumbs">
    {#if way === 'focus'}
      <li><a href="/search" onclick={navigate}>{t('search.crumbs.all')}</a></li>
      {#each chain as entity, stood (entity)}
        <li>
          {#if stood < chain.length - 1}
            <a href={address('/search', { focus: entity, depth: String(depth) })} onclick={navigate}>{entityName(entity)}</a>
          {:else}
            <b aria-current="page">{entityName(entity)}</b>
          {/if}
        </li>
      {/each}
    {:else if opened}
      <!-- the way back from an island is no address — the bar already says `/search`: it is a word to press -->
      <li>
        <button type="button" class="button-quiet" onclick={close}>{t('search.crumbs.all')}</button>
      </li>
      <li><b aria-current="page">{opened.key}</b></li>
    {:else}
      <li><b>{t('search.crumbs.all')}</b></li>
    {/if}
  </ol>
  {#if way === 'focus'}
    <div class="depth" role="group" aria-labelledby="depth-label">
      <span id="depth-label">{t('search.depth.label')}</span>
      {#each [1, 2, 3] as steps (steps)}
        <button
          type="button"
          class={steps === depth ? 'button' : 'button-quiet'}
          aria-pressed={steps === depth}
          onclick={() => widen(steps)}>{tCount(steps, 'search.depth')}</button
        >
      {/each}
    </div>
  {/if}
</nav>

{#if failed}
  <p class="failed" role="alert">{t('search.failed.title')} <span lang="en">{failed}</span></p>
{:else}
  <div class="stage" class:solo={!listed}>
    <div class="canvas">
      {#if drawn}
        <Map
          mode={way === 'islands' && opened === null ? 'islands' : 'focus'}
          {islands}
          {graph}
          onOpen={openNote}
          onFocus={focusOn}
        />
      {:else if read}
        <p class="nothing">{t('search.nothing')}</p>
      {/if}
      {#if way === 'question'}
        <Timeline {at} onChange={travel} />
      {/if}
    </div>
    {#if listed}
      <aside class="list" aria-labelledby="list-title">
        <h2 id="list-title">{title}</h2>
        {#if unlisted}
          <!-- the server's words, as they are: English, whatever the language of the page -->
          <p class="unlisted">{t('search.list.failed')} <span lang="en">{unlisted}</span></p>
        {:else if notes.length === 0}
          {#if drawn}<p class="nothing">{t('search.nothing')}</p>{/if}
        {:else}
          <ul aria-labelledby="list-title">
            {#each notes as note (note.id)}
              <li><NoteCard {note} /></li>
            {/each}
          </ul>
        {/if}
      </aside>
    {/if}
  </div>
{/if}

<style>
  .ask {
    display: flex;
    gap: 8px;
  }
  .ask input {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    padding: 9px 14px;
    border-radius: 10px;
    border: 1px solid var(--blue);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
  }
  .ask input::placeholder {
    color: var(--muted);
  }
  .ask input:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
  }

  /* the way taken: the crumbs of the focuses, and how far the walk goes */
  .way {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 8px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .crumbs {
    flex: 1;
    min-width: 0;
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 0;
    color: var(--muted);
    font-size: 13px;
  }
  .crumbs li {
    display: inline-flex;
    align-items: center;
    min-width: 0;
    max-width: 100%;
    overflow-wrap: anywhere;
  }
  .crumbs li + li::before {
    content: '›';
    margin: 0 7px;
  }
  .crumbs a {
    color: var(--link);
    text-decoration: none;
  }
  .crumbs a:hover {
    text-decoration: underline;
  }
  .crumbs b {
    color: var(--ink);
    font-weight: 600;
  }
  .depth {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--muted);
    font-size: 12.5px;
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

  /* the map, and always the list beside it */
  .stage {
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) minmax(240px, 1fr);
    gap: 12px;
    align-items: start;
  }
  .stage.solo {
    grid-template-columns: 1fr;
  }
  @media (max-width: 820px) {
    .stage {
      grid-template-columns: 1fr;
    }
  }
  .canvas {
    min-width: 0;
    border-radius: 12px;
    background: var(--wash);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .canvas .nothing {
    padding: 40px 16px;
    text-align: center;
  }
  .nothing,
  .unlisted {
    margin: 0;
    padding: 12px;
    color: var(--muted);
  }
  .unlisted span {
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .list {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .list h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
    overflow-wrap: anywhere;
  }
  .list ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
</style>
