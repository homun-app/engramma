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
      an alert goes with the focus inside it, the title of the page takes
      it. The alert of the list stands in the column, under a branch of
      the page's, where it cannot say it is going (`Failed.svelte`): the
      page asks the document for its column itself, before the DOM
      updates, whenever the column is about to leave (`columnStands`).
      The page is handed the query of its address and reads nothing else of
      the bar. Every request carries the signal of this page (`Requests`),
      and the requests before are aborted when the address changes: a late
      answer never lands on a view that moved.
      Every name from the memory carries `dir="auto"`. -->

<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  // the component under another name: `Map` here would shadow the map of the language, and the page builds one
  import MemoryMap from '../components/Map.svelte';
  import NoteGraph from '../components/NoteGraph.svelte';
  import NoteCard from '../components/NoteCard.svelte';
  import { indexing } from '../indexing.svelte';
  import SearchBox from '../components/SearchBox.svelte';
  import Timeline from '../components/Timeline.svelte';
  import Failed from '../components/Failed.svelte';
  import { api } from '../api/client';
  import { cellPath, defaultDocsCell } from '../api/cell';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { lang, t, tCount, typeGroup, typeName } from '../i18n';
  import { address, documentAddress, noteAddress } from '../lib/address';
  import { citeChip, groupPassageHits, stripRelations, type HitOut } from '../lib/documents';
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
  import { allNotes, PAGE } from '../lib/allnotes';
  import { fromGraph, noteGraph, type GraphPoint } from '../lib/notegraph';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { Typing } from '../lib/typing';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];
  type Island = { kind: 'tag' | 'type'; key: string };

  /** How many hits, how many notes of an island, the map holds. */
  import Orbit from '../components/six/Orbit.svelte';
  import { notePoint, type Point } from '../lib/scene';
  let fullMap = $state(false);
  function headerLink(hit?: HitOut) {
    return hit?.note.type==='document'?documentAddress(hit.note.id,{cell:hit.cell}):undefined;
  }
  const LIMIT = 40;
  /** How far a walk goes at most: the server's cap. */
  const FARTHEST = 3;
  const DAY = 86_400_000;
  const CITE_SEP = ' · ';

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
  /** Every note, for the view from far — read quietly: while it is not there, or when it fails, the islands are drawn. */
  let every = $state<Out['NoteOut'][] | null>(null);
  /** How many notes the view from far draws at most. */
  const EVERY = 600;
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
  /** The title of the page: it takes the focus when an alert of a failed read goes with the focus inside it, and when the column of the list leaves with it. */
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
  const response = $derived(answer !== null && answer.q === text ? answer.out : null);
  let expanded = $state(false);
  const primary = $derived(response?.hits.filter(hit => !hit.secondary) ?? []);
  const hiddenCount = $derived((response?.hits.length ?? 0) - primary.length);
  const found = $derived(response && !expanded && hiddenCount ? { ...response, hits: primary } : response);
  const walked = $derived(walk !== null && walk.entity === focus ? walk.out : null);
  const told = $derived(story !== null && story.entity === focus ? story.out : null);
  const listedNotes = $derived(
    page !== null && opened !== null && page.island === islandId(opened.kind, opened.key) ? page.out : null,
  );
  /** The notes the page knows about the entity, by id: a note of the walk that is among them is named by its note. */
  const named = $derived(new Map((told?.notes ?? []).map((note) => [note.id, note])));

  /** Memory note hits (passages stay out of the memory map and render grouped by document). */
  const noteHits = $derived(found ? found.hits.filter((hit) => hit.kind !== 'passage') : []);
  /** Document passage hits grouped by parent document. */
  const passageGroups = $derived(way === 'question' && found ? groupPassageHits(found.hits) : []);

  /** What the map draws, built from the answers — at the day viewed. */
  const graph = $derived.by<Graph | null>(() => {
    if (way === 'focus' && walked) return neighborsGraph(walked, named, now);
    if (way === 'question' && found) return searchGraph({ ...found, hits: noteHits }, now);
    if (way === 'island' && opened && listedNotes) return notesGraph(opened, listedNotes, now);
    return null;
  });
  /**
   * What the living map draws, the way Obsidian draws a vault: every note
   * from far; the hits of a question with their tags; an island's notes
   * around it; the walk around an entity. Null: the map of the islands.
   */
  const sky = $derived.by(() => {
    if (way === 'islands') return every && every.length > 0 ? noteGraph(every, { now }) : null;
    if (way === 'island' && opened && listedNotes) {
      const around = opened.kind === 'tag' ? { centre: opened.key } : { hub: { id: islandId('type', opened.key), name: typeGroup(opened.key) } };
      return noteGraph(listedNotes.notes, { now, ...around });
    }
    if (way === 'question' && found) return noteHits.length > 0 ? noteGraph(noteHits.map((hit) => hit.note), { now }) : null;
    return graph && fromGraph(graph);
  });

  /**
   * The note lit in both places at once: a card under the pointer lights
   * its point, a point under the pointer lights its card — and brings it
   * into view in the column, when the map was where it came from.
   */
  let pointed = $state<{ id: string; from: 'map' | 'list' } | null>(null);
  /** The cards of the list, by note: the map brings the one it lights into view. */
  let cardsOf = $state<HTMLUListElement>();
  $effect(() => {
    if (pointed?.from !== 'map') return;
    const id = pointed.id;
    const card = [...(cardsOf?.children ?? [])].find((item) => (item as HTMLElement).dataset.note === id);
    // jsdom, where the tests run, has no scrolling
    card?.scrollIntoView?.({ block: 'nearest' });
  });

  /** A point of the living map opened: a note its page, a tag its island, an entity a focus. */
  function openPoint(point: GraphPoint): void {
    if (point.kind === 'note') openNote(point.id);
    else if (point.kind === 'tag') router.go(address('/search', { island: islandId('tag', point.tag!) }));
    else focusOn(point.id);
  }

  /** The notes beside the map: the ones it lights. */
  const notes = $derived.by<Out['NoteOut'][]>(() => {
    if (way === 'focus') return told?.notes ?? [];
    if (way === 'question') return noteHits.map((hit) => hit.note);
    return listedNotes?.notes ?? [];
  });
  /** How near each note is to the question: the score of its hit, in the question's way alone. */
  const notePoints = $derived(notes.map((note,i)=>{
    const point=notePoint(note);
    return {...point,href:headerLink(noteHits[i])??point.href};
  }));
  const passagesFirst = $derived(found?.hits[0]?.kind==='passage');
  const passagePoints = $derived(passageGroups.flatMap(group=>group.hits.map((hit):Point=>({
      label:group.documentTitle, href:passageHref(hit), kind:t('nav.document')+' · '+(hit.cell ?? defaultDocsCell()),
      icon:'documents',reason:citeChip(hit).location || undefined
    }))));
  const orbitPoints = $derived(passagesFirst?[...passagePoints,...notePoints]:[...notePoints,...passagePoints]);
  const layered = $derived(way==='question' && orbitPoints.length>0);
  const scores = $derived(new Map(way === 'question' ? noteHits.map((hit) => [hit.note.id, hit.score] as const) : []));
  /** Whether the map has something to draw. */
  const drawn = $derived(way === 'islands' ? islands !== null : (graph?.nodes.length ?? 0) > 0);
  /**
   * Whether nothing is said to answer nothing under a map that is drawn:
   * once the view was answered — and, in the focus way, once the notes
   * about the entity were answered too, well or ill. Between the walk's
   * answer and theirs the list is only not there yet.
   */
  const settled = $derived(way !== 'focus' || told !== null || list.failed !== null);
  /** Whether the list stands beside the map: when there are notes or passages to read, or why they could not be. Never an empty column. */
  const listed = $derived(notes.length > 0 || passageGroups.length > 0 || list.failed !== null);
  /**
   * Whether the column of the list stands in the document: the map's
   * alert is not taking the place of the stage, and the list stands. The
   * template draws the column by it, and the effect below asks the
   * document by it — ONE spelling, so that a guard added tomorrow is
   * known to both.
   */
  const columnStands = $derived(map.failed === null && listed);
  /** True when a search question returned only document passages (no memory notes). */
  const passagesOnly = $derived(
    way === 'question' && found !== null && noteHits.length === 0 && passageGroups.length > 0,
  );
  /**
   * The name of the island opened, as the page says it: a tag as the
   * person wrote it; a type in the words of the page — `typeGroup`, as
   * the map names its island (the rule is `i18n`'s). The address keeps
   * the key: the server is asked by it.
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

  /** Every note, from far: secondary, and quiet. */
  async function seeEvery(): Promise<void> {
    const signal = requests.begin('every').signal;
    try {
      const all = await allNotes((cursor) => api.get(withQuery(cellPath(paths.notes), { limit: PAGE, cursor }), { signal }), EVERY);
      if (!signal.aborted) every = all;
    } catch {
      // quiet: the islands stay
    }
  }

  /** The islands of the memory, from far. */
  function seeIslands(): Promise<void> {
    void seeEvery();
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
    indexing.refresh?.();
    return load(
      requests.begin('question'),
      (signal) =>
        api.get(withQuery(cellPath(paths.search), { q: question, at: day?.toISOString(), limit: LIMIT }), {
          signal,
        }),
      (out) => {
        expanded = false;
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
        map.fail,
      ),
      load(
        requests.begin('story'),
        (signal) => api.get(withQuery(cellPath(paths.timeline), { entity }), { signal }),
        (out) => {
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
        page = { island: id, out };
        list.land();
        map.land();
      },
      (why) => {
        page = { island: id, out: { notes: [], next_cursor: null } };
        list.fail(why);
        map.land();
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
    if (question !== undefined) {
      // Re-read this question when coverage changes, never on a stable poll.
      void indexing.missing;
      void indexing.model;
      void indexing.failed;
      return ask(question, day);
    }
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

  // before the DOM updates: the column is about to leave — with a branch of the page's, its alert
  // inside it — and the focus may be inside it. An alert taken with a branch of the page's is gone
  // before its own effect runs and says nothing (`Failed.svelte`): so the page asks the document
  // for its COLUMN, in an effect created before every block of the template. Untracked: where the
  // focus goes is no dependency of the question
  $effect.pre(() => {
    if (!columnStands && column?.contains(document.activeElement)) untrack(() => title?.focus());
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

  function passageHref(hit: HitOut): string {
    const docId = hit.cite?.document_id ?? hit.note.id;
    const cellParam =
      hit.cell && hit.cell !== defaultDocsCell()
        ? hit.cell
        : undefined;
    return documentAddress(docId, {
      page: hit.cite?.page ?? undefined,
      passage: hit.note.id,
      cell: cellParam,
    });
  }

  function formatScore(score: number): string {
    return new Intl.NumberFormat(lang.current, {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    }).format(score);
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

 {#snippet reason(hit: HitOut | undefined)}
  {#if hit?.signals?.length}
    <p class="why-match">
      <strong>{t('why.inline')}</strong>
      {hit.signals.map(signal => signal==='text'?t('six.matchText'):signal==='vector'?t('six.matchVector'):signal==='graph'?t('six.matchGraph'):null).filter(Boolean).join(' · ')}
      {#if hit.weak}<span>{t('six.matchWeak')}</span>{/if}
    </p>
  {/if}
{/snippet}

{#snippet passages()}
          {#if passageGroups.length > 0}
            <section class="passage-groups" aria-label={t('search.passages.heading')}>
              <h3 class="groups-heading">{t('search.passages.heading')}</h3>
              {#each passageGroups as group (group.key)}
                {@const groupLabel = tCount(group.hits.length, 'search.passages.from', { document: group.documentTitle })}
                <details class="doc-group" open>
                  <summary dir="auto" title={group.documentTitle}>
                    <span class="doc-group-title">{groupLabel}</span>
                  </summary>
                  <ul class="doc-passages">
                    {#each group.hits as hit (hit.note.id)}
                      {@const chip = citeChip(hit)}
                      <li class="passage-hit">
                        <div class="passage-hit-head">
                          <b class="rank">{(passagesFirst?0:notes.length)+passageGroups.flatMap(g=>g.hits).indexOf(hit)+1}</b>
                          <a
                            class="citation"
                            href={passageHref(hit)}
                            onclick={navigate}
                            title={chip.full}
                            aria-label={t('search.passages.open', { citation: chip.full })}
                            dir="auto"
                          ><span class="cite-doc">{chip.title}</span>{#if chip.location}<span class="cite-sep" aria-hidden="true">{CITE_SEP}</span><span class="cite-loc">{chip.location}</span>{/if}{#if chip.section}<span class="cite-sep" aria-hidden="true">{CITE_SEP}</span><span class="cite-sec">{chip.section}</span>{/if}</a>
                          <span class="passage-score" title={t('search.score')}>{formatScore(hit.score)}</span>
                        </div>
                        <p class="passage-excerpt" dir="auto">{stripRelations(hit.note.body)}</p>
                        {@render reason(hit)}
                      </li>
                    {/each}
                  </ul>
                </details>
              {/each}
            </section>
          {/if}
{/snippet}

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
  {#if way === 'question' && hiddenCount && map.failed === null}
    <button class="button-quiet" aria-expanded={expanded} onclick={() => expanded = !expanded}>
      {expanded ? t('search.hideRelated') : t('search.showRelated', { n: hiddenCount })}
    </button>
  {/if}
  {#if layered && !passagesOnly}
    <button class="button-quiet" aria-pressed={fullMap} onclick={()=>fullMap=!fullMap}>{fullMap?t('six.levels'):t('six.map')}</button>
  {/if}
</nav>

{#if way === 'question' && indexing.partial}
  <div class="partial"><b>{t('index.incomplete')}</b>
    <button onclick={()=>indexing.open?.()}>{indexing.failed?t('index.check'):tCount(indexing.missing,'index.see')} →</button>
  </div>
{/if}
<Failed title={t('search.failed.title')} message={map.failed} again={map.again} onGone={() => title?.focus()} />

<!-- the map's alert takes the place of the stage -->
{#if map.failed === null}
  <div class="stage" class:solo={!columnStands} class:passages-only={passagesOnly} class:ranked={layered} class:layered={layered && !fullMap}>
    {#if columnStands}
      <aside class="list" aria-label={listName} bind:this={column}>
        <h2>
          {#if way === 'island' && opened}
            {t(opened.kind === 'tag' ? 'search.inTag' : 'search.inType')}
            <span dir="auto">{opened.kind === 'tag' ? opened.key : typeName(opened.key)}</span>
          {:else if way === 'focus' && focus !== undefined}
            {t('search.notes')} <span dir="auto">{entityName(focus)}</span>
          {:else}
            {layered?t('six.found',{n:orbitPoints.length}):t('search.answer')}
          {/if}
        </h2>
        <!-- in its column, under a branch of the page's: taken with the column, the alert is gone before its effect runs and says nothing (`Failed.svelte`) — so the page keeps the rule for its column, and asks the document before the DOM updates (`columnStands`) -->
        <Failed title={t('search.list.failed')} message={list.failed} again={list.again} onGone={() => title?.focus()} />
        {#if list.failed === null}
          {#if passagesFirst}{@render passages()}{/if}
          {#if notes.length > 0}
            <ul aria-label={listName} bind:this={cardsOf}>
              {#each notes as note,i (note.id)}
                <!-- the pointer and the focus on a card light its point on the map: for the eye — the card says all it says -->
                <li
                  data-note={note.id}
                  class:lit={pointed?.id === note.id}
                  onpointerenter={() => (pointed = { id: note.id, from: 'list' })}
                  onpointerleave={() => (pointed = null)}
                  onfocusin={() => (pointed = { id: note.id, from: 'list' })}
                  onfocusout={() => (pointed = null)}
                >
                  {#if layered}<b class="rank">{(passagesFirst?passagePoints.length:0)+i+1}</b>{/if}
                  <NoteCard {note} {now} href={headerLink(noteHits[i])} score={scores.get(note.id)} />
                  {@render reason(noteHits[i])}
                </li>
              {/each}
            </ul>
          {/if}
          {#if !passagesFirst}{@render passages()}{/if}
        {/if}
      </aside>
    {/if}
    {#if layered && !fullMap}
      <div class="orbit-box">
        <Orbit label={text ?? ''} kind={t('six.query')} points={orbitPoints} ranked/>
      </div>
    {/if}
    {#if !passagesOnly}
      <div class="canvas" class:secondary={layered && !fullMap}>
        {#if drawn && sky && sky.points.length > 0}
          <div class="living">
            <NoteGraph
              graph={sky}
              onOpen={openPoint}
              lit={pointed?.from === 'list' ? pointed.id : null}
              onHover={(id) => (pointed = id === null ? null : { id, from: 'map' })}
              weights={scores}
            />
          </div>
        {:else if drawn}
          <MemoryMap
            mode={way === 'islands' ? 'islands' : 'focus'}
            {islands}
            {graph}
            onOpen={openNote}
            onFocus={focusOn}
          />
        {:else if map.answered && passageGroups.length === 0}
          <p class="nothing">{way === 'question' && indexing.partial ? t('index.partial') : way === 'question' && hiddenCount ? t('search.uncertain') : t('search.nothing')}</p>
        {/if}
        {#if drawn && map.answered && way !== 'islands' && notes.length === 0 && passageGroups.length === 0 && list.failed === null && settled}
          <p class="nothing under">{t('search.nothing')}</p>
        {/if}
        {#if way === 'question'}
          <Timeline {at} onChange={travel} {from} />
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .partial{display:flex;flex-wrap:wrap;align-items:center;justify-content:center;gap:4px 14px;background:var(--panel);padding:9px 14px;color:var(--warn);font-size:13px}
  .partial button{cursor:pointer;background:transparent;border:0;color:var(--link);font:inherit;font-weight:600}
  .why-match{grid-column:2/-1;color:var(--muted);font-size:12px;margin:6px;line-height:1.55}
  .why-match strong{color:var(--ink)}
  .why-match span{display:block;color:var(--warn)}


  .rank{display:inline-grid;place-items:center;min-width:24px;height:24px;border-radius:20px;background:var(--accent-soft);color:var(--link);margin-right:6px}
  .stage.layered{grid-template-columns:minmax(0,45.5fr) minmax(0,54.5fr);border-radius:0;border:none}
  .stage.ranked .list{background:var(--surface);padding:18px 3vw;max-height:calc(100dvh - var(--bar) - var(--trail) - 54px);box-sizing:border-box}
  .stage.ranked .list li[data-note]{display:grid;grid-template-columns:30px minmax(0,1fr);align-items:start;border-bottom:1px solid var(--line);padding:12px 0}
  .stage.layered .canvas.secondary{grid-column:1/-1;min-height:0}
  .secondary :global(.living),.secondary :global(.nothing){display:none}
  .stage.layered .orbit-box{position:relative;top:auto;height:calc(100dvh - var(--bar) - var(--trail) - 54px)}
  @media(max-width:940px){.stage.layered{grid-template-columns:1fr}.stage.layered .orbit-box{grid-row:1;height:42dvh}.stage.ranked .list{max-height:none}}

  /* the way taken: the crumbs of the focuses, and how far the walk goes */
  .stage.layered .list .passage-hit{background:var(--surface);border-radius:14px}
  .way {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding: 6px 3vw;
    border-bottom: 1px solid var(--line);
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
  /* one surface: the sky of the map, and the list beside it parted by a hairline */
  .stage {
    display: grid;
    grid-template-columns: minmax(300px, 1fr) minmax(0, 1.1fr);
    align-items: stretch;
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg);
    overflow: hidden;
  }
  .stage.solo {
    grid-template-columns: 1fr;
  }
  .stage.passages-only {
    grid-template-columns: 1fr;
  }
  .stage.passages-only .list {
    border-right: 0;
    max-height: none;
  }
  /* with no list beside it, the map keeps the width it has with one: in
     the whole width of the page the same islands were drawn twice the
     size, their names 26 pixels high — the eye saw it */
  .stage.solo {
    margin-inline:auto;
    width: 100%;
    max-width: 860px;
  }
  @media (max-width: 820px) {
    .stage {
      grid-template-columns: 1fr;
    }
    .list {
      border-right: 0;
      border-bottom: 1px solid var(--line);
    }
  }
  /* the map in the middle of its sky, the line of time at its foot */
  /* the living map: the room the column leaves it, and a height of its own — a canvas has none */
  .living {
    flex: 1;
    display: flex;
    min-height: 460px;
  }
  .canvas {
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    min-height: 420px;
    background: radial-gradient(ellipse 75% 65% at 50% 45%, var(--accent-soft), var(--wash) 75%);
  }
  /* the margins of a column take what is left: the map stands in the middle of the sky */
  .canvas > :global(.mapbox) {
    margin: auto 0;
    padding: 16px 0;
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
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 14px 10px;
    max-height: 720px;
    overflow-y: auto;
  }
  .list h2 {
    margin: 0;
    padding: 0 12px 6px;
    font-size: 13px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .list ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  /* the card whose point the pointer is on, on the map: the same light as under the pointer here, and a bar of the accent */
  .list li.lit {
    border-radius: var(--radius);
    background: var(--hover);
    box-shadow: inset 2px 0 0 var(--blue);
  }
  .passage-groups {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px 4px 0;
  }
  .groups-heading {
    margin: 4px 8px 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  .doc-group {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .doc-group summary {
    display: flex;
    align-items: flex-start;
    gap: 6px;
    padding: 8px 10px;
    font-size: 13px;
    font-weight: 600;
    color: var(--ink);
    background: var(--panel);
    cursor: pointer;
    list-style: none;
  }
  .doc-group summary::-webkit-details-marker {
    display: none;
  }
  .doc-group summary::before {
    content: '▸';
    flex: none;
    color: var(--muted);
    transition: transform 120ms ease;
  }
  .doc-group[open] summary::before {
    transform: rotate(90deg);
  }
  .doc-group-title {
    min-width: 0;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .doc-group summary:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }
  .doc-passages {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    display: flex;
    flex-direction: column;
  }
  .passage-hit {
    padding: 8px 10px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .passage-hit-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }
  .citation {
    display: inline-flex;
    align-items: center;
    min-width: 0;
    max-width: 100%;
    height: 24px;
    box-sizing: border-box;
    padding: 0 9px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--blue) 45%, var(--line));
    background: var(--accent-soft);
    color: var(--link);
    font-size: 12px;
    font-weight: 500;
    line-height: 1;
    text-decoration: none;
    white-space: nowrap;
    overflow: hidden;
  }
  .cite-doc {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cite-sep {
    flex: 0 0 auto;
    white-space: pre;
  }
  .cite-loc {
    flex: 0 0 auto;
    white-space: nowrap;
  }
  .cite-sec {
    flex: 0 1000 auto;
    min-width: 0;
    max-width: 36ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .citation:hover {
    border-color: var(--blue);
    text-decoration: underline;
  }
  .citation:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
  }
  .passage-score {
    flex: none;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .passage-excerpt {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
    line-height: 1.45;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
</style>
