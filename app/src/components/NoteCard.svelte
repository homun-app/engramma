<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The card of a note, as text: its name — the title, else the first
      line of the body —, its body as it was written, its tags and its
      type. The text of a note is hostile: it enters as text, never as
      markup — no element is born from `<img src=x onerror=…>`, from
      `{{x}}`, from a sentence written from right to left — and a body of
      ten thousand characters is cut by a class on the page, not trimmed
      away: the whole of it is the detail page's. A note whose `valid_to`
      is past is faded, and says since when it no longer holds. The name
      is the way to the note, through `navigate`. -->

<script lang="ts">
  import { t, dayInWords } from '../i18n';
  import type { components } from '../api/schema';
  import { isPast, noteName } from '../lib/graph';
  import { navigate } from '../router.svelte';

  type NoteOut = components['schemas']['NoteOut'];

  let { note }: { note: NoteOut } = $props();

  const name = $derived(noteName(note));
  /** Until when it held, when that is past; else null. */
  const until = $derived(isPast(note.valid_to) ? (note.valid_to ?? null) : null);
</script>

<article class="card" class:faded={until !== null}>
  <h3>
    <a href={`/notes/${encodeURIComponent(note.id)}`} onclick={navigate}>{name}</a>
  </h3>
  {#if note.body}
    <p class="body cut">{note.body}</p>
  {/if}
  {#if until !== null}
    <p class="ended">{t('note.noLongerValid', { date: dayInWords(until) })}</p>
  {/if}
  {#if note.tags.length > 0}
    <ul class="tags">
      {#each note.tags as tag, at (at)}
        <li>{tag}</li>
      {/each}
    </ul>
  {/if}
  <p class="type">{note.type}</p>
</article>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    box-sizing: border-box;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  /* what no longer holds: there to be seen — and read, at a lower light */
  .card.faded {
    opacity: 0.62;
  }

  h3 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 650;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  h3 a {
    color: var(--link);
    text-decoration: none;
  }
  h3 a:hover {
    text-decoration: underline;
  }
  h3 a:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
    border-radius: 3px;
  }

  /* the body as it was written: its lines are its own */
  .body {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 13px;
  }
  /* and cut on the page after a few lines — the class does it, the text stays whole */
  .cut {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 5;
    line-clamp: 5;
    overflow: hidden;
  }

  .ended {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
  }

  .tags {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .tags li,
  .type {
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
  .type {
    align-self: flex-start;
  }
</style>
