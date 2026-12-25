<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Notes: the memory as a list, with the filters of the design — the
      tag (chosen among the tags the memory has), the type (among those it
      holds), who wrote a note, and a period, two days.
      The filters live in the address
      (`/notes?tag=…&type=…&actor=…&since=…&until=…`), and only the router
      writes it: a filter chosen is written in place — Back leaves the
      Notes, it does not walk through every filter —, and the page reads
      what the address says: an address that says it all shows its filters
      and asks its notes. A filter left empty is never asked.
      Who wrote it is chosen, as the tag and the type are — nobody types
      `mcp:claude-code`: a select, «Written by» — «Anyone», then the
      assistants connected, read where the page of Assistants reads them
      (`GET …/assistants`), each by its name and worth its identity — the
      `source` of the notes it proposed, which is what the server compares
      `actor` with —, and then the person: «You», whose notes carry `user`,
      and «You, from the terminal», `cli`. A writer the address names that
      the select does not offer is a choice all the same, named as it
      came: an old link keeps its filter.
      The notes come a page at a time: «Load more» asks the page after from
      the cursor the server gave — the last id of the page before — with
      the same filters, and the notes before stay. A note the page after
      brings back — one the memory moved past the cursor between two
      pages — is left out: a note is listed once, and the page keys its
      rows by the id. Another address starts the list again; while its
      answer is on its way, the list before stays: the page does not empty
      at every filter.
      The tags, the types and the assistants are secondary calls: when
      they fail, the filters stay, with nothing to choose among — and the
      writer's select with «Anyone», «You» and «You, from the terminal»:
      the person is no call's to read. A read that fails says so
      with the server's words, and offers to try again (`Read`,
      `Failed`): the notes of the address before are dropped — they
      answered another question —, and when the alert goes with the focus
      inside it, the title of the page takes it. A next page that fails says
      it beside its way; an empty memory and an empty answer each say so.
      A row is the way to its note.
      The page is handed where it is — the query of its address —, and
      reads nothing else of the bar. Every request carries the signal of
      this page (`Requests`), and a newer one supersedes the older. -->

<script lang="ts">
  import Orbit from '../components/six/Orbit.svelte';
  import { notePoint } from '../lib/scene';
  import { session } from '../session.svelte';
  import { onDestroy, onMount } from 'svelte';
  import Failed from '../components/Failed.svelte';
  import NoteCard from '../components/NoteCard.svelte';
  import { api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { apiPath, paths, withQuery } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, typeName, type Key } from '../i18n';
  import SearchBox from '../components/SearchBox.svelte';
  import { address } from '../lib/address';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import { navigate, router } from '../router.svelte';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];

  /** An assistant to choose among: its name, and the identity it signs with — the `source` of a note it proposed. */
  interface Writer {
    name: string;
    identity: string;
  }

  /**
   * The assistants a note is filtered by: those connected, each once —
   * two clients can carry one identity —, in the order the server lists
   * them. One found and not connected, and one with an entry of before
   * the identities, has no identity to ask for, and chooses nothing.
   */
  function writers(clients: Out['StatusRow'][]): Writer[] {
    const chosen: Writer[] = [];
    for (const { name, identity, connected } of clients) {
      if (!connected || !identity || chosen.some((one) => one.identity === identity)) continue;
      chosen.push({ name, identity });
    }
    return chosen;
  }

  /**
   * The person, among the writers — after the assistants: the two words
   * the engine gives a KIND of author (`SOURCES`, in `i18n`), each with
   * the word of the page. A note a person wrote carries one as its
   * `source` — `--source user` at the CLI, a person at a keyboard;
   * `--source cli`, the terminal —, and the server compares `actor` with
   * that: these are values it answers.
   * Not `user@app` and `user@cli`: those are who DECIDES — the actors of
   * the registry, the hand the person signs with —, and no note carries
   * either. The identity of an assistant is `mcp:<label>`: never one of
   * these two words.
   */
  const YOU: readonly { source: string; word: Key }[] = [
    { source: 'user', word: 'notes.actor.you' },
    { source: 'cli', word: 'notes.actor.you.terminal' },
  ];

  let { query }: { query: PageProps['query'] } = $props();

  /** The filters as the address wrote them: the fields show exactly this. */
  const filters = $derived({
    tag: query.tag ?? '',
    type: query.type ?? '',
    actor: query.actor ?? '',
    since: query.since ?? '',
    until: query.until ?? '',
  });
  /** A filter as it is asked: a blank is none, and is not asked. A chosen one — the tag, the type, a day — is taken as the address says it (the server refuses a day that is no day, and its words are shown); the writer alone is trimmed, an address being able to carry spaces around it. */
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
  /** The read of the address: whether it failed and why, whether an answer is held, and the way out (`lib/read.svelte.ts`). */
  const read = new Read(() => void readPage());

  let notes = $state<Out['NoteOut'][]>([]);
  /** The cursor of the page after: the last id of the page before; `null` on the last page. */
  let next = $state<string | null>(null);
  /** Why the page after could not be read: the server's words, in English — said beside its own way, which is pressed again. */
  let unlisted = $state<string | null>(null);
  /** Whether the page after is on its way. */
  let loading = $state(false);
  /** The tags to choose among, the types the memory holds, and the assistants connected: secondary calls, that fail alone. */
  let tags = $state<string[]>([]);
  let types = $state<string[]>([]);
  let assistants = $state<Writer[]>([]);
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();

  /** The day viewed: today — this page looks at no other. */
  const now = Date.now();

  /** A tag the address names is a choice all the same, until the memory lists it. */
  const tagChoices = $derived(askedFor.tag !== undefined && !tags.includes(askedFor.tag) ? [...tags, askedFor.tag] : tags);
  const typeChoices = $derived(
    askedFor.type !== undefined && !types.includes(askedFor.type) ? [...types, askedFor.type] : types,
  );
  /** Every value the select of the writer offers: the assistants connected, and the person. */
  const offered = $derived([...assistants.map((one) => one.identity), ...YOU.map((one) => one.source)]);
  /** A writer the address names that the select does not offer is a choice all the same — named as it came. */
  const unnamed = $derived(askedFor.actor !== undefined && !offered.includes(askedFor.actor) ? askedFor.actor : null);

  /** The notes the page asks for: the filters, and the page after `cursor` when there is one. */
  function asked(cursor?: string) {
    return withQuery(cellPath(paths.notes), {
      tag: askedFor.tag,
      type: askedFor.type,
      actor: askedFor.actor,
      since: askedFor.since,
      until: askedFor.until,
      cursor,
    });
  }

  /** The first page: it takes the place of whatever was shown. */
  function readPage(): Promise<void> {
    return load(
      requests.begin('page'),
      (signal) => api.get(asked(), { signal }),
      (answer) => {
        notes = answer.notes;
        next = answer.next_cursor ?? null;
        read.land();
      },
      read.fail,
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

  /** A filter as the address keeps it: as the address wrote it when it says something, not at all when it is blank. */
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

  /** The form of the filters is never sent: every filter in it is chosen, and a choice moves the page at once. */
  function notSent(event: SubmitEvent): void {
    event.preventDefault();
  }

  // the address decides what is asked: the filters are read in `asked()`, inside this effect, and are what it tracks.
  // When they change, the list starts again and a page after on its way is aborted; the notes before answered
  // another address — the read begins again, and they are dropped, under an alert too
  $effect(() => {
    requests.abort('more');
    loading = false;
    unlisted = null;
    read.begin();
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
    void load(
      requests.begin('assistants'),
      (signal) => api.get(apiPath(paths.assistants), { signal, unreachable: false }),
      (answer) => {
        assistants = writers(answer.clients);
      },
      quiet,
    );
  });

  onDestroy(() => {
    requests.abort();
  });
</script>

<div class="six-split collection">
  <div class="shelf">
<h1 tabindex="-1" bind:this={title}>{t('nav.notes')}</h1>

<SearchBox onAsk={(question) => router.go(question ? address('/search', { q: question }) : '/search')} />

<form class="filters" aria-label={t('notes.filters')} onsubmit={notSent}>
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
      <!-- the value is the key as the memory spells it; the word shown is the page's -->
      {#each typeChoices as type (type)}
        <option value={type} dir="auto">{typeName(type)}</option>
      {/each}
    </select>
  </div>
  <div class="field">
    <label for="notes-actor">{t('notes.actor')}</label>
    <select id="notes-actor" value={askedFor.actor ?? ''} onchange={(event) => set({ actor: event.currentTarget.value })}>
      <option value="">{t('notes.actor.any')}</option>
      <!-- the value is the identity a note carries as its source; the word shown is the assistant's name -->
      {#each assistants as assistant (assistant.identity)}
        <option value={assistant.identity} dir="auto">{assistant.name}</option>
      {/each}
      <!-- then the person: the value is the word the engine gives a kind of author, which a note carries as its source -->
      {#each YOU as one (one.source)}
        <option value={one.source}>{t(one.word)}</option>
      {/each}
      {#if unnamed !== null}
        <!-- a writer the address names that nobody offers: named as it came, after the others -->
        <option value={unnamed} dir="auto">{unnamed}</option>
      {/if}
    </select>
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

<Failed title={t('notes.failed.title')} message={read.failed} again={read.again} onGone={() => title?.focus()} />

<!-- under an alert nothing else is drawn: the notes held answered another address -->
{#if read.failed === null && notes.length > 0}
  <!-- the notes before stay while a new answer is on its way: the list says it is busy, and is no list at all until something is in it -->
  <ul class="notes" aria-label={t('notes.list')} aria-busy={!read.answered}>
    {#each notes as note (note.id)}
      <li><NoteCard {note} {now} /></li>
    {/each}
  </ul>
  {#if next !== null && read.answered}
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
{:else if read.failed === null && read.answered}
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

  </div>
  <div class="orbit-box">
    <Orbit label={session.capabilities?.cell ?? t('nav.notes')} kind={t('six.active')} points={read.failed?[]:notes.map(notePoint)}/>
  </div>
</div>

<style>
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
</style>
