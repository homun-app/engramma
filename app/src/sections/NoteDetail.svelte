<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The page of a note, handed its id. The note as text — its name, and
      its text as it was written and whole: this is the page where ten
      thousand characters have their place —, and what it is: its type, how
      sure it is, who wrote it, when it was born and when it changed, from
      when it holds and until when. A note whose `valid_to` is behind today
      is faded — by colour, never by light — and says since when it no
      longer holds; a day is whole, as the engine holds it. A note in
      quarantine, or deleted, says its status: the API opens it by id all
      the same.
      The note that corrected it is a link, when there is one
      (`superseded_by`: a living note only), and so is each note it
      corrected (`supersedes`): named by the eight characters of its id,
      for the answer carries no name.
      The story: the versions before the one the note has, the oldest
      first, each with «Restore this version». One click asks first — the
      text the note has now becomes a version of the story —, and the way
      out is the focus's; the confirmation sends
      `POST …/notes/{id}/restore { version }`, the person's act, and then
      the page is loaded again — and once it has landed, says what came
      back and keeps the place:
      a status that was in the page before it had anything to say — a
      reader hears its text change, never its arrival —, and the focus on
      the story's heading, which the loading kept. A refusal is the
      server's message beside the version, and the way comes back.
      A note that is not there — purged, or never there — is a state, not
      an empty page: the server's words, and the way to the notes.
      Another note at the same page is read again: the id decides. The
      name of the note is told to the frame (`opened`): the title of the
      tab carries it.
      The text of a note is hostile: it enters as text, never as markup.
      Every name from the memory carries `dir="auto"`.
      Every request carries the signal of this page (`Requests`). -->

<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { ApiError, api } from '../api/client';
  import { cellPath } from '../api/cell';
  import { paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { dayInWords, momentInWords, t, type Key } from '../i18n';
  import { noteAddress } from '../lib/address';
  import { isPast, noLongerHoldsFrom, noteName, shortId } from '../lib/graph';
  import { Requests } from '../lib/requests';
  import { navigate } from '../router.svelte';
  import type { PageProps } from '../sections';
  import { opened } from '../opened.svelte';

  type Out = components['schemas'];

  /** What a status other than `active` is called; one the page does not know is shown as the engine spells it. */
  const STATUS: Record<string, Key> = {
    superseded: 'note.status.superseded',
    quarantined: 'note.status.quarantined',
    deleted: 'note.status.deleted',
  };

  let { params }: { params: PageProps['params'] } = $props();

  /** The id of the note, as the route names it. */
  const id = $derived(params.id ?? '');

  const requests = new Requests();

  let detail = $state<Out['NoteDetailOut'] | null>(null);
  /** Why the note could not be read: the server's words, in English — and, when it is not there (404), apart. */
  let failed = $state<string | null>(null);
  let missing = $state<string | null>(null);
  /** The version whose restore is asked about, if any. */
  let asking = $state<number | null>(null);
  /** Whether a restore is being written. */
  let restoring = $state(false);
  /** The refusal of a restore: said beside its version. */
  let refused = $state<{ version: number; message: string } | null>(null);
  /** The version that came back, when one did: said. */
  let restored = $state<number | null>(null);

  /**
   * The way to restore of each version — state, though nothing is drawn
   * from it: a `bind:this` into a plain object is tracked by nothing, and
   * Svelte warns of it on every render. The focus goes back to the one
   * that asked. And the way out of a question, which takes it first.
   */
  const ways = $state<Record<number, HTMLButtonElement | undefined>>({});
  let wayOut = $state<HTMLButtonElement>();
  /** The heading of the story: it stays through a loading, and takes the focus after a restore. */
  let story = $state<HTMLHeadingElement>();

  /** The day the note is judged at: today — this page looks at no other. */
  const now = Date.now();

  const note = $derived(detail?.note ?? null);
  /** From when it no longer holds, when that is behind today; else null. */
  const ended = $derived(note !== null && isPast(note.valid_to, now) ? noLongerHoldsFrom(note.valid_to) : null);
  /** What the note says of itself, when it is not simply in force. */
  /** The words of a status — looked up among the page's own, never among what every object inherits: the word came from the network. */
  const status = $derived(
    note !== null && note.status !== 'active' && Object.hasOwn(STATUS, note.status) ? STATUS[note.status]! : null,
  );

  /** Read the note: its story, and the note that corrected it. A 404 is a state of its own — there is no such note —; anything else is a read that failed. */
  async function read(): Promise<void> {
    const request = requests.begin('note');
    failed = null;
    missing = null;
    try {
      const answer = await api.get(cellPath(paths.note, { id }), { signal: request.signal });
      if (!request.signal.aborted) {
        detail = answer;
        // and the tab carries the note's name
        opened.name = noteName(answer.note);
      }
    } catch (error) {
      if (request.signal.aborted) return;
      if (!(error instanceof ApiError)) throw error;
      if (error.status === 404) missing = error.message;
      else failed = error.message;
    }
  }

  /** Ask whether to bring a version back: the focus goes to the way out first. */
  async function ask(version: number): Promise<void> {
    asking = version;
    refused = null;
    await tick();
    wayOut?.focus();
  }

  /** Leave a version as it is: nothing is sent, and the focus goes back to the way that asked. */
  async function keep(version: number): Promise<void> {
    asking = null;
    await tick();
    ways[version]?.focus();
  }

  function escape(version: number, event: KeyboardEvent): void {
    if (event.key !== 'Escape' || event.isComposing) return;
    event.preventDefault();
    void keep(version);
  }

  /** Bring a version back: the person's act. A refusal is said beside the version; a success loads the page again. */
  async function restore(version: number): Promise<void> {
    const request = requests.begin('restore');
    restoring = true;
    refused = null;
    try {
      await api.send('POST', cellPath(paths.restore, { id }), { version }, { signal: request.signal });
    } catch (error) {
      if (request.signal.aborted) return;
      if (!(error instanceof ApiError)) throw error;
      refused = { version, message: error.message };
    } finally {
      if (!request.signal.aborted) restoring = false;
    }
    if (request.signal.aborted) return;
    await keep(version);
    if (refused !== null) return;
    await read();
    // said once the page has landed: over the story before it would speak of a version the page does not show yet
    restored = version;
    // the place is kept: the question and its ways went with the answer; the story's heading stayed, and takes the focus
    await tick();
    story?.focus();
  }

  // the id decides what is read: another note at the same page starts again
  $effect(() => {
    void id;
    asking = null;
    restoring = false;
    refused = null;
    restored = null;
    opened.name = null;
    void read();
    return () => requests.abort();
  });

  onDestroy(() => {
    requests.abort();
    opened.name = null;
  });
</script>

<h1>{t('nav.note')}</h1>

{#if missing}
  <section class="missing">
    <h2>{t('note.missing.title')}</h2>
    <p>{t('note.missing.body')} <span lang="en">{missing}</span></p>
    <a href="/notes" onclick={navigate}>{t('note.all')}</a>
  </section>
{:else if failed}
  <p class="failed" role="alert">{t('note.failed.title')} <span lang="en">{failed}</span></p>
{:else if note && detail}
  <article class="note" class:faded={ended !== null}>
    <h2 class="name" dir="auto">{noteName(note)}</h2>
    <p class="text" dir="auto">{note.body}</p>
    {#if status}
      <p class="status">{t(status)}</p>
    {:else if note.status !== 'active'}
      <!-- a status this page does not know: the engine's word, as it is -->
      <p class="status" lang="en" dir="auto">{note.status}</p>
    {/if}
    {#if ended !== null}
      <p class="ended">{t('note.noLongerValid', { date: dayInWords(new Date(ended).toISOString()) })}</p>
    {/if}

    <dl class="facts">
      <div>
        <dt>{t('note.type')}</dt>
        <dd class="type" dir="auto">{note.type}</dd>
      </div>
      <div>
        <dt>{t('note.confidence')}</dt>
        <dd class="confidence" lang="en" dir="auto">{note.confidence}</dd>
      </div>
      <div>
        <dt>{t('note.source')}</dt>
        <dd class="source" dir="auto">{note.source}</dd>
      </div>
      {#if note.valid_from}
        <div>
          <dt>{t('note.validFrom')}</dt>
          <dd>{momentInWords(note.valid_from)}</dd>
        </div>
      {/if}
      {#if note.valid_to}
        <div>
          <dt>{t('note.validUntil')}</dt>
          <dd>{momentInWords(note.valid_to)}</dd>
        </div>
      {/if}
      <div>
        <dt>{t('note.born')}</dt>
        <dd><time datetime={note.created_at}>{momentInWords(note.created_at)}</time></dd>
      </div>
      <div>
        <dt>{t('note.changed')}</dt>
        <dd><time datetime={note.updated_at}>{momentInWords(note.updated_at)}</time></dd>
      </div>
    </dl>

    {#if note.tags.length > 0}
      <ul class="tags">
        {#each note.tags as tag, at (at)}
          <li dir="auto">{tag}</li>
        {/each}
      </ul>
    {/if}

    {#if detail.superseded_by}
      <p class="links">
        {t('note.supersededBy')}
        <a href={noteAddress(detail.superseded_by)} onclick={navigate}>{shortId(detail.superseded_by)}</a>
      </p>
    {/if}
    {#if note.supersedes.length > 0}
      <p class="links">
        {t('note.supersedes')}
        {#each note.supersedes as corrected, at (at)}
          {#if at > 0}<span class="sep">, </span>{/if}
          <a href={noteAddress(corrected)} onclick={navigate}>{shortId(corrected)}</a>
        {/each}
      </p>
    {/if}

    {#if detail.history.length > 0}
      <section class="story" aria-labelledby="note-story">
        <!-- the heading takes the focus after a restore: it stays through the loading that follows one -->
        <h2 id="note-story" tabindex="-1" bind:this={story}>{t('note.story')}</h2>
        <!-- in the page before it has anything to say: a reader hears its text change, never its arrival -->
        <p class="restored" role="status">{restored !== null ? t('note.restore.done', { n: restored }) : ''}</p>
        <ol class="versions">
          {#each detail.history as version (version.version)}
            <li class="version">
              <h3>{t('note.version', { n: version.version })}</h3>
              {#if version.note.title}
                <p class="title cut" dir="auto">{version.note.title}</p>
              {/if}
              <p class="text cut" dir="auto">{version.note.body}</p>
              {#if asking === version.version}
                <!-- Escape, on either way, leaves the version as it is -->
                <div
                  class="ask"
                  role="group"
                  aria-labelledby="note-ask-{version.version}"
                  aria-describedby="note-ask-about-{version.version}"
                >
                  <p class="asking" id="note-ask-{version.version}">{t('note.restore.asking', { n: version.version })}</p>
                  <p class="about" id="note-ask-about-{version.version}">{t('note.restore.body')}</p>
                  <div class="acts">
                    <button
                      type="button"
                      class="button"
                      disabled={restoring}
                      aria-busy={restoring}
                      onkeydown={(event) => escape(version.version, event)}
                      onclick={() => void restore(version.version)}>{t('note.restore.ok')}</button
                    >
                    <button
                      type="button"
                      class="button-quiet"
                      bind:this={wayOut}
                      onkeydown={(event) => escape(version.version, event)}
                      onclick={() => void keep(version.version)}
                    >
                      {t('action.cancel')}
                    </button>
                  </div>
                </div>
              {:else}
                <button
                  type="button"
                  class="button-quiet"
                  bind:this={ways[version.version]}
                  disabled={restoring}
                  onclick={() => void ask(version.version)}>{t('note.restore.ask')}</button
                >
              {/if}
              {#if refused !== null && refused.version === version.version}
                <!-- the server's words, as they are: English, whatever the language of the page -->
                <p class="refused" role="alert" lang="en">{refused.message}</p>
              {/if}
            </li>
          {/each}
        </ol>
      </section>
    {/if}
  </article>
{/if}

<style>
  .note {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 14px 16px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  /* what no longer holds: faded by colour, not by light — a text under an opacity loses the contrast it was given.
     The name keeps `--ink`, the facts theirs: `--muted` does not pass on `--paper-light`. The body is 5.07:1 in
     light and 7.80:1 in dark */
  .note.faded {
    border: 1px dashed var(--line);
  }
  .note.faded .text {
    color: var(--muted);
  }

  .name {
    margin: 0;
    font-size: 16px;
    font-weight: 650;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  /* the text as it was written: its lines are its own — and whole: nothing of it is cut on this page */
  .text {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 13.5px;
  }
  /* cut on the page after a few lines — the class does it, the text stays whole */
  .cut {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 5;
    line-clamp: 5;
    overflow: hidden;
  }
  .title.cut {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .status,
  .ended {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    color: var(--muted);
    font-size: 12.5px;
  }

  .facts {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 6px 18px;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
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

  .tags {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tags li {
    margin: 0;
    max-width: 100%;
    box-sizing: border-box;
    padding: 2px 9px;
    border-radius: 12px;
    background: var(--paper-light);
    color: var(--ink);
    font-size: 11.5px;
    overflow-wrap: anywhere;
  }

  /* a link in text is `--link`: the blue of the brand is a fill */
  .links,
  .story {
    font-size: 13px;
  }
  .links {
    margin: 0;
  }
  .note a {
    color: var(--link);
  }

  .story {
    margin-top: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .story h2 {
    margin: 0 0 2px;
    font-size: 14px;
    font-weight: 650;
  }
  .restored {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }
  .versions {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .version {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 8px 10px;
    border-radius: 10px;
    background: var(--paper-light);
  }
  .version h3 {
    margin: 0;
    font-size: 12px;
    font-weight: 650;
    color: var(--muted);
  }
  .version .title {
    margin: 0;
    font-weight: 650;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .version .text {
    font-size: 13px;
  }
  /* the question and its ways: on the paper one tone off, the question is on the page's surface */
  .ask {
    display: flex;
    flex-direction: column;
    gap: 6px;
    box-sizing: border-box;
    width: 100%;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .ask p {
    margin: 0;
    font-size: 13px;
  }
  .ask .about {
    color: var(--muted);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }
  .refused {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    font-size: 12.5px;
    overflow-wrap: anywhere;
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

  /* a note that is not there: a state, with the way back */
  .missing {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 28px 12px;
  }
  .missing h2 {
    margin: 0;
    font-size: 16px;
  }
  .missing p {
    margin: 0;
    max-width: 64ch;
    color: var(--muted);
  }
  .missing span {
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .missing a {
    color: var(--link);
  }
</style>
