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
      A decision goes through one helper, `Decisions`, that the Queue will
      reuse: the keyboard and the shortcuts are the Queue's.
      The page is handed where it is: its section names the ids of the
      page, and nothing else of it is needed. -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Map from '../components/Map.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { apiPath, paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { address } from '../lib/address';
  import { Decisions, type Decision } from '../lib/decide.svelte';
  import { islandOf, noteName, TAG_ISLANDS } from '../lib/graph';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import type { Section } from '../sections';
  import { session } from '../session.svelte';

  type Out = components['schemas'];

  let { section }: { section: Section } = $props();
  /** The id of the page's search box, named after its section: two pages never share one. */
  const question = $derived(`${section.id}-question`);

  /** What the server has to serve for the two counts of a section: the registry gives these capabilities to Assistants and to Devices. */
  const ASSISTANTS_SERVED = 'grants';
  const DEVICES_SERVED = 'devices';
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
  /** How many assistants are connected; null until the server said. */
  let assistants = $state<number | null>(null);
  /** How many devices the memory reaches; null until the server said. */
  let devices = $state<number | null>(null);
  /** Why the memory could not be read: the server's words, in English. */
  let failed = $state<string | null>(null);
  /** What the person wrote in the big search. */
  let text = $state('');

  /** A secondary call that fails says nothing: its part is taken away, never the page. */
  const quiet = (): void => undefined;

  /** The decisions of the page: after each — taken, or refused — the proposals are read again. */
  const decisions = new Decisions(() => void readProposals());

  function readOverview(): Promise<void> {
    const since = new Date(Date.now() - WEEK).toISOString().slice(0, 10);
    return load(
      requests.ask('overview'),
      (signal) => api.get(withQuery(cellPath(paths.overview), { since }), { signal }),
      (answer) => {
        overview = answer;
      },
      (why) => {
        failed = why;
      },
    );
  }

  function readIslands(): Promise<void> {
    return load(
      requests.ask('islands'),
      (signal) => api.get(withQuery(cellPath(paths.islands), { limit: TAG_ISLANDS }), { signal }),
      (answer) => {
        islands = answer;
      },
      (why) => {
        failed = why;
      },
    );
  }

  function readProposals(): Promise<void> {
    return load(
      requests.ask('proposals'),
      (signal) => api.get(cellPath(paths.proposals), { signal }),
      (answer) => {
        proposals = answer.proposals;
      },
      (why) => {
        failed = why;
      },
    );
  }

  function readUpdate(): Promise<void> {
    return load(
      requests.ask('update'),
      (signal) => api.get(apiPath(paths.updates), { signal, unreachable: false }),
      (answer) => {
        update = answer;
      },
      quiet,
    );
  }

  /** The two counts behind a section: asked for only when the server serves it. */
  function readCounts(): void {
    const served = session.capabilities?.sections ?? [];
    if (served.includes(ASSISTANTS_SERVED)) {
      void load(
        requests.ask('assistants'),
        (signal) => api.get(apiPath(paths.assistants), { signal, unreachable: false }),
        (answer) => {
          assistants = answer.clients.filter((client) => client.connected).length;
        },
        quiet,
      );
    }
    if (served.includes(DEVICES_SERVED)) {
      void load(
        requests.ask('devices'),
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
  /** What waits, counted. */
  const waiting = $derived(
    proposals.length === 0 ? t('home.proposals.none') : tCount(proposals.length, 'home.proposals'),
  );
  /** The version to move to, when there is one. */
  const latest = $derived(update?.state === 'outdated' ? update.latest : null);

  /** The big search: the question goes to the Search, as a step in the history. */
  function search(event: SubmitEvent): void {
    event.preventDefault();
    const asked = text.trim();
    router.go(asked ? address('/search', { q: asked }) : '/search');
  }

  function openNote(id: string): void {
    router.go(`/notes/${encodeURIComponent(id)}`);
  }

  /**
   * An island of the hero is a way in: a tag opens the Search focused on
   * it — the tag is an entity the walk can start from; a type is no
   * entity, and opens the Search, where its notes are a click away.
   */
  function enter(entity: string): void {
    const island = islandOf(entity);
    if (island?.kind === 'tag') {
      router.go(address('/search', { focus: island.key, depth: '1' }));
    } else {
      router.go('/search');
    }
  }

  function decide(id: string, decision: Decision): void {
    void decisions.take(id, decision, requests.ask(`decision:${id}`).signal);
  }
</script>

<h1>{t('home.title')}</h1>

{#if failed}
  <p class="failed" role="alert">
    {t('home.failed.title')} <span lang="en">{failed}</span>
  </p>
{/if}

<section class="hero">
  {#if empty}
    <div class="empty">
      <h2>{t('home.empty.title')}</h2>
      <p>{t('home.empty.body')}</p>
      <p><code>engramma connect</code></p>
    </div>
  {:else}
    <div class="canvas">
      <Map mode="islands" {islands} onOpen={openNote} onFocus={enter} />
    </div>
  {/if}
  <form class="ask" role="search" onsubmit={search}>
    <label class="sr-only" for={question}>{t('search.label')}</label>
    <input
      id={question}
      type="search"
      bind:value={text}
      placeholder={t('search.placeholder')}
      autocomplete="off"
    />
    <button type="submit" class="button">{t('search.go')}</button>
  </form>
</section>

<div class="row">
  <section class="panel" aria-labelledby="waiting-title">
    <h2 id="waiting-title">{waiting}</h2>
    {#if proposals.length > 0}
      <ul class="proposals" aria-label={t('home.proposals.label')}>
        {#each proposals.slice(0, SHOWN) as proposal, at (proposal.id)}
          <li>
            <p class="name">{noteName(proposal.note)}</p>
            <p class="meta">
              <span class="who">{proposal.proposer}</span>
              {#if proposal.mode === 'supersede'}<span class="what">{t('home.proposal.correction')}</span>{/if}
            </p>
            {#if proposal.target_text}
              <p class="was">{t('home.proposal.was', { text: proposal.target_text })}</p>
            {/if}
            {#if proposal.review_error}
              <p class="review">
                {t('home.proposal.reviewFailed')} <span lang="en">{proposal.review_error}</span>
              </p>
            {/if}
            {#if decisions.refused[proposal.id]}
              <!-- the server's words, as they are: English, whatever the language of the page -->
              <p class="refused" role="alert">
                <span lang="en">{decisions.refused[proposal.id]}</span>
              </p>
            {/if}
            {#if at < FIRST}
              <div class="acts">
                <button
                  type="button"
                  class="button"
                  disabled={decisions.isBusy(proposal.id)}
                  aria-busy={decisions.isBusy(proposal.id)}
                  onclick={() => decide(proposal.id, 'accept')}>{t('proposal.accept')}</button
                >
                <button
                  type="button"
                  class="button-quiet"
                  disabled={decisions.isBusy(proposal.id)}
                  aria-busy={decisions.isBusy(proposal.id)}
                  onclick={() => decide(proposal.id, 'reject')}>{t('proposal.reject')}</button
                >
              </div>
            {/if}
          </li>
        {/each}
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

<style>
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

  /* the hero: the map over the wash of the brand, the big search under it */
  .hero {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px 14px 16px;
    border-radius: 14px;
    background: var(--wash);
    border: 1px solid var(--line);
  }
  .canvas {
    width: 100%;
    max-width: 560px;
    margin: 0 auto;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 28px 12px;
    text-align: center;
  }
  .empty h2 {
    margin: 0;
    font-size: 16px;
  }
  .empty p {
    margin: 0;
    max-width: 48ch;
    color: var(--muted);
  }
  .empty code {
    padding: 7px 14px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    color: var(--ink);
    font-size: 14px;
  }
  .ask {
    display: flex;
    gap: 8px;
    width: 100%;
    max-width: 560px;
    margin: 0 auto;
    box-sizing: border-box;
  }
  .ask input {
    flex: 1;
    min-width: 0;
    box-sizing: border-box;
    padding: 9px 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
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

  .row {
    display: grid;
    grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr);
    gap: 12px;
    align-items: start;
  }
  @media (max-width: 760px) {
    .row {
      grid-template-columns: 1fr;
    }
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .panel h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
  }

  .proposals {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .proposals li {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .proposals li + li {
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .name {
    margin: 0;
    font-weight: 650;
    overflow-wrap: anywhere;
  }
  .meta,
  .was,
  .review {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .what::before {
    content: '·';
    margin: 0 6px;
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
    margin-top: 4px;
  }
  .all {
    align-self: flex-start;
    color: var(--link);
    font-size: 12.5px;
  }

  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chips li {
    padding: 4px 10px;
    border-radius: 14px;
    background: var(--paper-light);
    border: 1px solid var(--line);
    font-size: 12.5px;
  }
  .update {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--paper-light);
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
