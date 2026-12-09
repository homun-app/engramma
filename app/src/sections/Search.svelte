<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Search: one page, four ways, and the address decides which.
      `/search` alone is the islands — the memory from far.
      `/search?island=<tag:<key> | type:<key>>` is an island opened: the
      island at the centre with its notes around it — asked by its tag or
      its type — and the same notes beside. It is in the address, so Back
      closes it, and the islands of the Home open here.
      `/search?q=…&at=…` is the question and the time: the hits on the map
      with the tags they share, the same notes beside, and the line of time
      under the map. The day viewed is in the address too: the line writes
      it in place, Back from another question returns to it, and it is the
      day the engine is asked at and the day a note is judged faded at. An
      empty or a blank question is no question: the box goes back to the
      whole memory, and no empty text is ever asked. The box has the pause
      of every text filter (`Typing`): a letter typed replaces the address
      in place, Enter pushes a step.
      `/search?focus=…&depth=…` is the focus and its neighbours: the entity
      at the centre, a band a depth, «+N» for what a depth left out, the
      notes about the entity beside; the way taken is on top, as crumbs.
      A click on a node is a new entry in the history, so Back returns to
      the focus before; the crumbs follow, cut where the address returns.
      Beside the map there is the list of the notes it lights, whenever it
      lights any — never an empty column: the map helps to understand, the
      list to read. While a new answer is on its way, the view before
      stays: the line of time does not empty the page at every step, and
      in the focus way «Nothing answers.» waits for the walk AND the notes
      about the entity — it is not said between the two.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`) — the map's alone, or the list's alone under
      a map that was drawn. Every read follows a change of the address:
      what was shown before answered another address, and is dropped. When
      an alert goes with the focus it held, the title of the page takes it
      — and when an ANSWER takes the list's column away with its alert, the
      page asks the document first (`columnLeaves`): the alert inside it
      is gone with the column before its own effect runs. A change of the
      address that takes the column away with it is not told (the
      template says so, at the alert).
      The page is handed the query of its address and reads nothing else of
      the bar. Every request carries the signal of this page (`Requests`),
      and the requests before are aborted when the address changes: a late
      answer never lands on a view that moved.
      Every name from the memory carries `dir="auto"`. -->

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  // the component under another name: `Map` here would shadow the map of the language, and the page builds one
  import MemoryMap from '../components/Map.svelte';
  import NoteCard from '../components/NoteCard.svelte';
  import SearchBox from '../components/SearchBox.svelte';
  import Timeline from '../components/Timeline.svelte';
  import Failed from '../components/Failed.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount, typeGroup, typeName } from '../i18n';
  import { address, noteAddress } from '../lib/address';
  import {
    entityName,
    islandId,
    islandOf,
    neighborsGraph,
    notesGraph,
    searchGraph,
    TAG_ISLANDS,
    type Graph,
  } from '../lib/graph';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { Typing } from '../lib/typing';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];
  type Island = { kind: 'tag' | 'type'; key: string };

  /** How many hits, how many notes of an island, the map holds. */
  const LIMIT = 40;
  /** How far a walk goes at most: the server's cap. */
  const FARTHEST = 3;
  const DAY = 86_400_000;

  let { query }: { query: PageProps['query'] } = $props();

  /** The question of the address, trimmed to decide: an empty or a blank text is no question. Given to the engine as it was written. */
  const text = $derived(query.q !== undefined && query.q.trim() !== '' ? query.q : undefined);
  /** The focus of the address, and how many steps out: one when absent or no number, never more than three. */
  const focus = $derived(query.focus);
  const depth = $derived(Math.min(FARTHEST, Math.max(1, Math.floor(Number(query.depth)) || 1)));
  /** An island opened, by its id in the address: an id that names no island opens none. */
  const opened = $derived(query.island === undefined ? null : islandOf(query.island));
  const way = $derived(focus !== undefined ? 'focus' : text !== undefined ? 'question' : opened ? 'island' : 'islands');

  /** The day viewed: the instant the address names, when it is one; `null` is the present. */
  const at = $derived(atOf(query.at));
  /** The day the engine is asked at, and the day a note is judged faded at: the day viewed, or today. */
  const now = $derived(at?.getTime() ?? Date.now());
  /** Where the line of time begins: a year back — or the day viewed, when it is further back. */
  const from = $derived(at === null ? undefined : new Date(Math.min(Date.now() - 365 * DAY, at.getTime())));

  const requests = new Requests();

  /** What was answered, each with what it was asked — shown while that is what the page asks: the same question at another day keeps its answer until the new one lands. */
  let islands = $state<Out['IslandsOut'] | null>(null);
  let answer = $state<{ q: string; out: Out['SearchOut'] } | null>(null);
  let walk = $state<{ entity: string; out: Out['NeighborsOut'] } | null>(null);
  let story = $state<{ entity: string; out: Out['TimelineOut'] } | null>(null);
  let page = $state<{ island: string; out: Out['NotesOut'] } | null>(null);
  /**
   * The read of the map — its alert takes the place of the stage — and
   * the read of the list beside it, which fails alone under a map that was
   * drawn: two alerts, each failing alone, and «Try again» reads the
   * address again for either (`lib/read.svelte.ts`). The map is the view:
   * its `answered` says the view was answered once, well or ill — until
   * then nothing is said to answer nothing —, and the notes of an island
   * answer it too, since they are what its map draws.
   */
  const map = new Read(() => void readAddress());
  const list = new Read(() => void readAddress());
  /** The focuses walked, the last the one in view: the crumbs. */
  let chain = $state<string[]>([]);
  /** The title of the page: it takes the focus when an alert of a failed read goes while it held it. */
  let title = $state<HTMLHeadingElement>();
  /** The column of the list beside the map, while it is in the document. */
  let column = $state<HTMLElement>();
  /** The box's pause: while the person types, the address is written in place a moment after the last letter — a box left empty or blank is no question, back to the whole memory. Enter is a step in the history. */
  const typing = new Typing(
    (written) =>
      router.go(
        written.trim() ? address('/search', { q: written, at: at?.toISOString() }) : '/search',
        { replace: true },
      ),
    (question) => router.go(question ? address('/search', { q: question, at: at?.toISOString() }) : '/search'),
  );

  /** The answers that are the page's, by what they were asked. */
  const found = $derived(answer !== null && answer.q === text ? answer.out : null);
  const walked = $derived(walk !== null && walk.entity === focus ? walk.out : null);
  const told = $derived(story !== null && story.entity === focus ? story.out : null);
  const listedNotes = $derived(
    page !== null && opened !== null && page.island === islandId(opened.kind, opened.key) ? page.out : null,
  );
  /** The notes the page knows about the entity, by id: a note of the walk that is among them is named by its note. */
  const named = $derived(new Map((told?.notes ?? []).map((note) => [note.id, note])));

  /** What the map draws, built from the answers — at the day viewed. */
  const graph = $derived.by<Graph | null>(() => {
    if (way === 'focus' && walked) return neighborsGraph(walked, named, now);
    if (way === 'question' && found) return searchGraph(found, now);
    if (way === 'island' && opened && listedNotes) return notesGraph(opened, listedNotes, now);
    return null;
  });
  /** The notes beside the map: the ones it lights. */
  const notes = $derived.by<Out['NoteOut'][]>(() => {
    if (way === 'focus') return told?.notes ?? [];
    if (way === 'question') return found?.hits.map((hit) => hit.note) ?? [];
    return listedNotes?.notes ?? [];
  });
  /** Whether the map has something to draw. */
  const drawn = $derived(way === 'islands' ? islands !== null : (graph?.nodes.length ?? 0) > 0);
  /**
   * Whether nothing is said to answer nothing under a map that is drawn:
   * once the view was answered — and, in the focus way, once the notes
   * about the entity were answered too, well or ill. Between the walk's
   * answer and theirs the list is only not there yet.
   */
  const settled = $derived(way !== 'focus' || told !== null || list.failed !== null);
  /** Whether the list stands beside the map: when there are notes to read, or why they could not be. Never an empty column. */
  const listed = $derived(notes.length > 0 || list.failed !== null);
  /**
   * The name of the island opened, as the page says it: a tag as the
   * person wrote it; a type in the words of the page — the plural, as
   * the map names its island: an island is a group, whatever it holds.
   * The address keeps the key: the server is asked by it.
   */
  const islandName = $derived(opened === null ? '' : opened.kind === 'tag' ? opened.key : typeGroup(opened.key));
  /** How the list is named for a reader: what it holds, and of what — said once, with a space. */
  const listName = $derived.by(() => {
    if (way === 'island' && opened) return `${t(opened.kind === 'tag' ? 'search.inTag' : 'search.inType')} ${opened.kind === 'tag' ? opened.key : typeName(opened.key)}`;
    if (way === 'focus' && focus !== undefined) return `${t('search.notes')} ${entityName(focus)}`;
    return t('search.answer');
  });

  /** The instant an address names, or null when it names none. */
  function atOf(value: string | undefined): Date | null {
    if (value === undefined) return null;
    const at = new Date(value);
    return Number.isNaN(at.getTime()) ? null : at;
  }

  /**
   * The column of the list is about to leave WITH its alert — a retried
   * read of the list that lands with no notes, or the map's read failing
   * and its alert taking the place of the stage — and the focus may be on
   * that alert. The alert cannot say it: an alert taken with a branch of
   * the PAGE's is gone before its effect runs (`Failed.svelte`), and
   * Svelte gives «before the DOM updates» to an alert's own block alone.
   * So the PAGE asks the document here, BEFORE the state changes and the
   * column goes with its nodes: the focus inside it goes to the title, as
   * it does when an alert says the page itself.
   */
  function columnLeaves(): void {
    if (column?.contains(document.activeElement)) title?.focus();
  }

  /** The islands of the memory, from far. */
  function seeIslands(): Promise<void> {
    return load(
      requests.begin('islands'),
      (signal) => api.get(withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), { signal }),
      (out) => {
        islands = out;
        map.land();
      },
      map.fail,
    );
  }

  function ask(question: string, day: Date | null): Promise<void> {
    return load(
      requests.begin('question'),
      (signal) =>
        api.get(withQuery(cellPath(paths.search), { q: question, at: day?.toISOString(), limit: LIMIT }), {
          signal,
        }),
      (out) => {
        answer = { q: question, out };
        map.land();
      },
      map.fail,
    );
  }

  /** The walk around the entity, and the notes about it: the list may fail alone. */
  function lookAround(entity: string, steps: number): Promise<void> {
    return Promise.all([
      load(
        requests.begin('walk'),
        (signal) => api.get(withQuery(cellPath(paths.neighbors), { entity, depth: steps }), { signal }),
        (out) => {
          walk = { entity, out };
          map.land();
        },
        // the map's alert takes the place of the stage, and the column with it
        (why) => {
          columnLeaves();
          map.fail(why);
        },
      ),
      load(
        requests.begin('story'),
        (signal) => api.get(withQuery(cellPath(paths.timeline), { entity }), { signal }),
        (out) => {
          // the notes about the entity are none: the column leaves with its alert
          if (out.notes.length === 0) columnLeaves();
          story = { entity, out };
          list.land();
        },
        list.fail,
      ),
    ]).then(() => undefined);
  }

  /**
   * An island opened in place: its notes, by its tag or by its type. If
   * they cannot be read, the island stays alone and the list says why —
   * the view is answered all the same: its map is drawn.
   */
  function open(island: Island): Promise<void> {
    const id = islandId(island.kind, island.key);
    return load(
      requests.begin('island'),
      (signal) =>
        api.get(
          withQuery(cellPath(paths.notes), {
            tag: island.kind === 'tag' ? island.key : undefined,
            type: island.kind === 'type' ? island.key : undefined,
            limit: LIMIT,
          }),
          { signal },
        ),
      (out) => {
        // the island holds no note: the column leaves with its alert
        if (out.notes.length === 0) columnLeaves();
        page = { island: id, out };
        list.land();
        map.land();
      },
      (why) => {
        page = { island: id, out: { notes: [], next_cursor: null } };
        list.fail(why);
        map.answered = true;
      },
    );
  }

  /**
   * Read what the address asks: the same reads, at the same addresses,
   * that «Try again» asks again.
   */
  function readAddress(): Promise<void> {
    const entity = focus;
    const steps = depth;
    const question = text;
    const day = at;
    const island = opened;
    if (entity !== undefined) return lookAround(entity, steps);
    if (question !== undefined) return ask(question, day);
    if (island) return open(island);
    return seeIslands();
  }

  // the address decides what is asked; when it changes, the requests before are aborted, and what was shown before —
  // it answered another address — is dropped, with what was said of a failure
  $effect(() => {
    map.begin();
    list.begin();
    void readAddress();
    return () => requests.abort();
  });

  // the crumbs: a focus already on the way cuts it where it stands — the person went Back, or chose a crumb; a new one is appended
  $effect(() => {
    const entity = focus;
    const walkedBefore = untrack(() => chain);
    if (entity === undefined) {
      if (walkedBefore.length > 0) chain = [];
      return;
    }
    const stood = walkedBefore.indexOf(entity);
    // already the last of the way: nothing to do
    if (stood !== -1 && stood === walkedBefore.length - 1) return;
    chain = stood === -1 ? [...walkedBefore, entity] : walkedBefore.slice(0, stood + 1);
  });

  function openNote(id: string): void {
    router.go(noteAddress(id));
  }

  /**
   * A node of the map was asked for. From the islands an island opens — a
   * step in the history, so Back closes it; a focus stays where it is (the
   * centre of it is no button, and nothing else names it); anything else is
   * a focus — a new entry, so Back returns to the view before. A type is no
   * entity: nobody walks from it.
   */
  function focusOn(entity: string): void {
    const island = islandOf(entity);
    if (way === 'islands' && island) {
      router.go(address('/search', { island: entity }));
      return;
    }
    if (entity === focus || island?.kind === 'type') return;
    router.go(address('/search', { focus: island?.key ?? entity, depth: '1' }));
  }

  /** The same focus seen wider: the entry is written in place — the way taken does not grow. */
  function widen(steps: number): void {
    if (focus !== undefined) {
      router.go(address('/search', { focus, depth: String(steps) }), { replace: true });
    }
  }

  /** The line of time moved: the question is asked again at that day, and the address says which. */
  function travel(when: Date | null): void {
    if (text === undefined) return;
    router.go(address('/search', { q: text, at: when?.toISOString() }), { replace: true });
  }

  onDestroy(() => typing.stop());
</script>

<h1 tabindex="-1" bind:this={title}>{t('search.title')}</h1>

<SearchBox value={query.q ?? ''} onType={(text) => typing.type(text)} onAsk={(question) => typing.enter(question)} />

<nav class="way" aria-label={t('search.crumbs.label')}>
  <ol class="crumbs">
    {#if way === 'focus'}
      <li><a href="/search" onclick={navigate}>{t('search.crumbs.all')}</a></li>
      {#each chain as entity, stood (entity)}
        <li>
          {#if stood < chain.length - 1}
            <a href={address('/search', { focus: entity, depth: String(depth) })} onclick={navigate} dir="auto">{entityName(entity)}</a>
          {:else}
            <b aria-current="page" dir="auto">{entityName(entity)}</b>
          {/if}
        </li>
      {/each}
    {:else if way === 'island'}
      <li><a href="/search" onclick={navigate}>{t('search.crumbs.all')}</a></li>
      <li><b aria-current="page" dir="auto">{islandName}</b></li>
    {:else if way === 'question'}
      <li><a href="/search" onclick={navigate}>{t('search.crumbs.all')}</a></li>
      <li><b aria-current="page" dir="auto">{text}</b></li>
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

<Failed title={t('search.failed.title')} message={map.failed} again={map.again} onGone={() => title?.focus()} />

<!-- the map's alert takes the place of the stage -->
{#if map.failed === null}
  <div class="stage" class:solo={!listed}>
    <div class="canvas">
      {#if drawn}
        <MemoryMap
          mode={way === 'islands' ? 'islands' : 'focus'}
          {islands}
          {graph}
          onOpen={openNote}
          onFocus={focusOn}
        />
      {:else if map.answered}
        <p class="nothing">{t('search.nothing')}</p>
      {/if}
      {#if drawn && map.answered && way !== 'islands' && notes.length === 0 && list.failed === null && settled}
        <p class="nothing under">{t('search.nothing')}</p>
      {/if}
      {#if way === 'question'}
        <Timeline {at} onChange={travel} {from} />
      {/if}
    </div>
    {#if listed}
      <aside class="list" aria-label={listName} bind:this={column}>
        <h2>
          {#if way === 'island' && opened}
            {t(opened.kind === 'tag' ? 'search.inTag' : 'search.inType')}
            <span dir="auto">{opened.kind === 'tag' ? opened.key : typeName(opened.key)}</span>
          {:else if way === 'focus' && focus !== undefined}
            {t('search.notes')} <span dir="auto">{entityName(focus)}</span>
          {:else}
            {t('search.answer')}
          {/if}
        </h2>
        <!-- in its column, which is the page's: when the column goes with it, the alert says nothing — an alert taken with a branch of the page's is gone before its effect runs (`Failed.svelte`) —, so at the two landings that take the column away the page asks the document first (`columnLeaves`); a change of the address that takes it away is not told -->
        <Failed title={t('search.list.failed')} message={list.failed} again={list.again} onGone={() => title?.focus()} />
        {#if list.failed === null}
          <ul aria-label={listName}>
            {#each notes as note (note.id)}
              <li><NoteCard {note} {now} /></li>
            {/each}
          </ul>
        {/if}
      </aside>
    {/if}
  </div>
{/if}

<style>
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

  /* the map, and the list beside it when there are notes to read */
  .stage {
    display: grid;
    grid-template-columns: minmax(0, 1.55fr) minmax(240px, 1fr);
    gap: 12px;
    align-items: start;
  }
  .stage.solo {
    grid-template-columns: 1fr;
  }
  /* with no list beside it, the map keeps the width it has with one: in
     the whole width of the page the same islands were drawn twice the
     size, their names 26 pixels high — the eye saw it */
  .stage.solo .canvas {
    width: 100%;
    max-width: 720px;
    margin: 0 auto;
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
  .nothing {
    margin: 0;
    padding: 12px;
    color: var(--muted);
  }
  .canvas .nothing {
    padding: 40px 16px;
    text-align: center;
  }
  /* under a map that shows an entity nobody says anything about */
  .canvas .nothing.under {
    padding: 0 16px 16px;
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
