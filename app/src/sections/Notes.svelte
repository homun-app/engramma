<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Notes: the memory as a list, with the filters of the design — the
      tag (chosen among the tags the memory has), the type (among those it
      holds), the assistant that wrote a note, and a period, two days.
      The filters live in the address
      (`/notes?tag=…&type=…&actor=…&since=…&until=…`), and only the router
      writes it: a filter chosen or typed is written in place — Back leaves
      the Notes, it does not walk through every filter —, and the page
      reads what the address says: an address that says it all shows its
      filters and asks its notes. A filter left empty is never asked. The
      assistant is asked a moment after the last letter, as the Search's
      box is; Enter asks at once.
      The notes come a page at a time: «Load more» asks the page after from
      the cursor the server gave — the last id of the page before — with
      the same filters, and the notes before stay. A note the page after
      brings back — one the memory moved past the cursor between two
      pages — is left out: a note is listed once, and the page keys its
      rows by the id. Another address starts the list again; while its
      answer is on its way, the list before stays: the page does not empty
      at every filter.
      The tags and the types are secondary calls: when they fail, the
      filters stay, with nothing to choose among. A read that fails says so
      with the server's words, as a next page that fails says it beside its
      way; an empty memory and an empty answer each say so. A row is the
      way to its note.
      The page is handed the query of its address and reads nothing else of
      the bar. Every request carries the signal of this page (`Requests`),
      and a newer one supersedes the older. -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import NoteCard from '../components/NoteCard.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { address } from '../lib/address';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];

  /** How long after the last letter the assistant filter moves: the history is not flooded, the list does not flicker. */
  const TYPING_MS = 250;

  let { query }: { query: PageProps['query'] } = $props();

  /** The filters as the address wrote them: the fields show exactly this — a space typed stays in the field. */
  const filters = $derived({
    tag: query.tag ?? '',
    type: query.type ?? '',
    actor: query.actor ?? '',
    since: query.since ?? '',
    until: query.until ?? '',
  });
  /** A filter as it is asked: a blank is none, and is not asked. A text one is trimmed; a chosen one — the tag, the type — is taken as the address says it, and so are the days: the server refuses a day that is no day, and its words are shown. */
  const askedFor = $derived({
    tag: filters.tag || undefined,
    type: filters.type || undefined,
    actor: filters.actor.trim() || undefined,
    since: filters.since || undefined,
    until: filters.until || undefined,
  });
  /** Whether any filter is set: an empty answer then is not an empty memory. */
  const filtered = $derived(
    askedFor.tag !== undefined ||
      askedFor.type !== undefined ||
      askedFor.actor !== undefined ||
      askedFor.since !== undefined ||
      askedFor.until !== undefined,
  );

  const requests = new Requests();

  let notes = $state<Out['NoteOut'][]>([]);
  /** The cursor of the page after: the last id of the page before; `null` on the last page. */
  let next = $state<string | null>(null);
  /** Why the notes could not be read; why the page after could not: the server's words, in English. */
  let failed = $state<string | null>(null);
  let unlisted = $state<string | null>(null);
  /** Whether the server answered once: until then, nothing is said to be empty. */
  let read = $state(false);
  /** Whether the page after is on its way. */
  let loading = $state(false);
  /** The tags to choose among, and the types the memory holds: secondary calls, that fail alone. */
  let tags = $state<string[]>([]);
  let types = $state<string[]>([]);
  /** The assistant filter's timer, while the person types. */
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** The day viewed: today — this page looks at no other. */
  const now = Date.now();

  /** A tag the address names is a choice all the same, until the memory lists it. */
  const tagChoices = $derived(askedFor.tag !== undefined && !tags.includes(askedFor.tag) ? [...tags, askedFor.tag] : tags);
  const typeChoices = $derived(
    askedFor.type !== undefined && !types.includes(askedFor.type) ? [...types, askedFor.type] : types,
  );

  /** The notes the page asks for: the filters, and the page after `cursor` when there is one. */
  function asked(cursor?: string) {
    return withQuery(cellPath(paths.notes), { ...askedFor, cursor });
  }

  /** The first page: it takes the place of whatever was shown. */
  function readPage(): Promise<void> {
    return load(
      requests.begin('page'),
      (signal) => api.get(asked(), { signal }),
      (answer) => {
        notes = answer.notes;
        next = answer.next_cursor ?? null;
        read = true;
      },
      (why) => {
        failed = why;
        read = true;
      },
    );
  }

  /** The page after, asked from the cursor: its notes follow the ones shown — but a note already shown is left out, listed once. A failure is said beside the way, which comes back. */
  function readMore(): Promise<void> {
    if (next === null || loading) return Promise.resolve();
    const cursor = next;
    const request = requests.begin('more');
    unlisted = null;
    loading = true;
    return load(
      request,
      (signal) => api.get(asked(cursor), { signal }),
      (answer) => {
        // the server's cursor is the id: a note it brings back is one the memory moved — it is not listed twice
        notes = [...notes, ...answer.notes.filter((note) => !notes.some((shown) => shown.id === note.id))];
        next = answer.next_cursor ?? null;
      },
      (why) => {
        unlisted = why;
      },
    ).finally(() => {
      if (!request.signal.aborted) loading = false;
    });
  }

  /** A text filter as the address keeps it: as it was written when it says something, not at all when it is blank. */
  const kept = (value: string): string | undefined => (value.trim() ? value : undefined);

  /** Write the filters in the address, in place: the page then reads them. */
  function set(change: Partial<{ tag: string; type: string; actor: string; since: string; until: string }>): void {
    const all = { ...filters, ...change };
    router.go(
      address('/notes', {
        tag: kept(all.tag),
        type: kept(all.type),
        actor: kept(all.actor),
        since: all.since || undefined,
        until: all.until || undefined,
      }),
      { replace: true },
    );
  }

  /** While the person types the assistant, the address is written in place, a moment after the last letter. */
  function typing(written: string): void {
    clearTimeout(timer);
    timer = setTimeout(() => set({ actor: written }), TYPING_MS);
  }

  /** Left, or entered: asked at once. */
  function written(value: string): void {
    clearTimeout(timer);
    set({ actor: value });
  }

  /** Enter in the filters: the assistant as it stands, now. */
  function enter(event: SubmitEvent & { currentTarget: HTMLFormElement }): void {
    event.preventDefault();
    const field = event.currentTarget.elements.namedItem('actor');
    if (field instanceof HTMLInputElement) written(field.value);
  }

  // the address decides what is asked: the filters are read in `asked()`, inside this effect, and are what it tracks.
  // When they change, the list starts again and a page after on its way is aborted
  $effect(() => {
    requests.abort('more');
    loading = false;
    failed = null;
    unlisted = null;
    read = false;
    void readPage();
  });

  /** A secondary call that fails says nothing: its part is taken away, never the page. */
  const quiet = (): void => undefined;

  onMount(() => {
    void load(
      requests.begin('tags'),
      (signal) => api.get(cellPath(paths.tags), { signal }),
      (answer) => {
        tags = answer.tags.map((tag) => tag.name);
      },
      quiet,
    );
    void load(
      requests.begin('types'),
      (signal) => api.get(cellPath(paths.overview), { signal }),
      (answer) => {
        types = Object.keys(answer.notes_by_type);
      },
      quiet,
    );
  });

  onDestroy(() => {
    clearTimeout(timer);
    requests.abort();
  });
</script>

<h1>{t('nav.notes')}</h1>

<form class="filters" aria-label={t('notes.filters')} onsubmit={enter}>
  <div class="field">
    <label for="notes-tag">{t('notes.tag')}</label>
    <select id="notes-tag" value={filters.tag} onchange={(event) => set({ tag: event.currentTarget.value })}>
      <option value="">{t('notes.tag.any')}</option>
      {#each tagChoices as tag (tag)}
        <option value={tag} dir="auto">{tag}</option>
      {/each}
    </select>
  </div>
  <div class="field">
    <label for="notes-type">{t('notes.type')}</label>
    <select id="notes-type" value={filters.type} onchange={(event) => set({ type: event.currentTarget.value })}>
      <option value="">{t('notes.type.any')}</option>
      {#each typeChoices as type (type)}
        <option value={type} dir="auto">{type}</option>
      {/each}
    </select>
  </div>
  <div class="field">
    <label for="notes-actor">{t('notes.actor')}</label>
    <input
      id="notes-actor"
      name="actor"
      type="search"
      value={filters.actor}
      placeholder={t('notes.actor.placeholder')}
      autocomplete="off"
      oninput={(event) => typing(event.currentTarget.value)}
      onchange={(event) => written(event.currentTarget.value)}
    />
  </div>
  <div class="field">
    <label for="notes-since">{t('filter.since')}</label>
    <input
      id="notes-since"
      type="date"
      value={filters.since}
      max={filters.until || undefined}
      onchange={(event) => set({ since: event.currentTarget.value })}
    />
  </div>
  <div class="field">
    <label for="notes-until">{t('filter.until')}</label>
    <input
      id="notes-until"
      type="date"
      value={filters.until}
      min={filters.since || undefined}
      onchange={(event) => set({ until: event.currentTarget.value })}
    />
  </div>
</form>

{#if failed}
  <p class="failed" role="alert">{t('notes.failed.title')} <span lang="en">{failed}</span></p>
{:else if notes.length > 0}
  <!-- the notes before stay while a new answer is on its way: the list says it is busy, and is no list at all until something is in it -->
  <ul class="notes" aria-label={t('notes.list')} aria-busy={!read}>
    {#each notes as note (note.id)}
      <li><NoteCard {note} {now} /></li>
    {/each}
  </ul>
  {#if next !== null && read}
    <div class="more">
      <button type="button" class="button-quiet" disabled={loading} aria-busy={loading} onclick={() => void readMore()}>
        {t('notes.more')}
      </button>
      {#if unlisted}
        <!-- the server's words, as they are: English, whatever the language of the page -->
        <p class="unlisted" role="alert">{t('notes.more.failed')} <span lang="en">{unlisted}</span></p>
      {/if}
    </div>
  {/if}
{:else if read}
  <!-- until the first answer, nothing is said to be empty -->
  <div class="empty">
    {#if filtered}
      <h2>{t('notes.nothing.title')}</h2>
      <p><a href="/notes" onclick={navigate}>{t('filter.clear')}</a></p>
    {:else}
      <h2>{t('notes.empty.title')}</h2>
      <p>{t('notes.empty.body')}</p>
    {/if}
  </div>
{/if}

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
  .field select,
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
  .field select {
    max-width: 220px;
  }
  .field input[type='search'] {
    width: 220px;
  }
  .field input::placeholder {
    color: var(--muted);
  }
  .field select:focus-visible,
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
  .failed span,
  .unlisted span {
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  .notes {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .more {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .unlisted {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    color: var(--muted);
    font-size: 12.5px;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 28px 12px;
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
