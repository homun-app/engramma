<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The story of a note (memory note or document passage): the versions before
     the one it has now, oldest first, each with «Restore this version».
     Shared between `NoteDetail` and `DocumentViewer` so version filtering,
     two-step confirmation, Escape handling, focus restoration, error alerts,
     and `POST /api/v1/cells/{cell}/notes/{id}/restore` live in one place. -->

<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import type { TypedPath } from '../api/paths';
  import { paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { momentInWords, t } from '../i18n';
  import { stripRelations } from '../lib/documents';
  import { Requests } from '../lib/requests';
  import { write } from '../lib/write';

  type Out = components['schemas'];

  let {
    detail,
    restorePath,
    reload,
    resetKey,
    headingLevel = 2,
    headingId = 'note-story',
    stripPassageRelations = false,
  }: {
    detail: Out['NoteDetailOut'];
    restorePath: TypedPath<typeof paths.restore>;
    reload: () => Promise<void>;
    resetKey: string;
    headingLevel?: 2 | 4;
    headingId?: string;
    stripPassageRelations?: boolean;
  } = $props();

  const requests = new Requests();

  /** Whether a note holds now: living, and nobody corrected it. */
  function holds(of: Out['NoteDetailOut']): boolean {
    return of.note.status === 'active' && !of.note.valid_to && !of.superseded_by;
  }

  /** Whether two texts of a note say the same: title, body and tags. */
  function sameWords(a: Out['NoteOut'], b: Out['NoteOut']): boolean {
    return a.body === b.body && (a.title ?? '') === (b.title ?? '') && a.tags.join('\u0000') === b.tags.join('\u0000');
  }

  /**
   * The versions worth bringing back. A proposal accepted leaves a version
   * with the very words the note has — the note as it waited in the queue
   * —, and on a note that holds, «restore» on it would only put it back in
   * quarantine: it is not shown, and a note with only that has no story to
   * tell. On a note corrected or ended, the same words are what brings it
   * back to life, and the version stays.
   */
  const past = $derived(
    detail.history.filter((version) => !(holds(detail) && sameWords(version.note, detail.note))),
  );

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

  function versionBody(note: Out['NoteOut']): string {
    return stripPassageRelations ? stripRelations(note.body) : note.body;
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

  /** Bring a version back: the person's act. A refusal is said beside the version; a success reloads. */
  async function restore(version: number): Promise<void> {
    const request = requests.begin('restore');
    restoring = true;
    refused = null;
    try {
      const written = await write(request, 'POST', restorePath, { version });
      // null: the page went, or another note took its place — nothing is shown, and nothing is read again
      if (written === null) return;
      if (!written.ok) refused = { version, message: written.message };
    } finally {
      if (!request.signal.aborted) restoring = false;
    }
    await keep(version);
    if (refused !== null) return;
    await reload();
    // said once the reading has ended — over the story before it would speak of a version the page does not show yet.
    restored = version;
    // the place is kept: the question and its ways went with the answer; the story's heading stayed, and takes the focus
    await tick();
    story?.focus();
  }

  $effect(() => {
    void resetKey;
    asking = null;
    restoring = false;
    refused = null;
    restored = null;
    return () => requests.abort();
  });

  onDestroy(() => {
    requests.abort();
  });
</script>

{#if past.length > 0}
  <section class="story" aria-labelledby={headingId}>
    <!-- the heading takes the focus after a restore: it stays through the loading that follows one -->
    {#if headingLevel === 4}
      <h4 id={headingId} class="story-heading" tabindex="-1" bind:this={story}>{t('note.story')}</h4>
    {:else}
      <h2 id={headingId} class="story-heading" tabindex="-1" bind:this={story}>{t('note.story')}</h2>
    {/if}
    <!-- in the page before it has anything to say: a reader hears its text change, never its arrival -->
    <p class="restored" role="status">{restored !== null ? t('note.restore.done', { n: restored }) : ''}</p>
    <ol class="versions">
      {#each past as version (version.version)}
        <li class="version">
          <div class="version-head">
            {#if headingLevel === 4}
              <h5 class="version-heading">{t('note.version', { n: version.version })}</h5>
            {:else}
              <h3 class="version-heading">{t('note.version', { n: version.version })}</h3>
            {/if}
            <time class="version-when" datetime={version.note.updated_at}>
              {momentInWords(version.note.updated_at)}
            </time>
          </div>
          {#if version.note.title}
            <p class="title cut" dir="auto">{version.note.title}</p>
          {/if}
          <p class="text cut" dir="auto">{versionBody(version.note)}</p>
          {#if asking === version.version}
            <!-- Escape, on either way, leaves the version as it is -->
            <div
              class="ask"
              role="group"
              aria-labelledby="{headingId}-ask-{version.version}"
              aria-describedby="{headingId}-ask-about-{version.version}"
            >
              <p class="asking" id="{headingId}-ask-{version.version}">{t('note.restore.asking', { n: version.version })}</p>
              <p class="about" id="{headingId}-ask-about-{version.version}">{t('note.restore.body')}</p>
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

<style>
  .story {
    margin-top: 6px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    font-size: 13px;
  }
  .story-heading {
    margin: 0 0 2px;
    font-size: 14px;
    font-weight: 650;
  }
  .story-heading:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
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
  .version-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  .version-heading {
    margin: 0;
    font-size: 12px;
    font-weight: 650;
    color: var(--muted);
  }
  .version-when {
    font-size: 11.5px;
    color: var(--muted);
  }
  .version .title {
    margin: 0;
    font-weight: 650;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .text {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 13px;
  }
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
  /* the ways — the one block a question holds — stand a little lower than its words */
  .ask > div {
    margin-top: 2px;
  }
  .refused {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
