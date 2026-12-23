<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The card of a note, as text: its name — the title, else the first
      line of the body —, its body as it was written, its tags and its
      type — in the words of the page (`typeName`: the seven the app
      knows are translated, a type it does not know is printed as it
      came, as text). The text of a note is hostile: it enters as text,
      never as markup — no element is born from `<img src=x onerror=…>`, from
      `{{x}}`, from a sentence written from right to left — and a body or a
      title of ten thousand characters is cut by a class on the page, not
      trimmed away: the whole of it is the detail page's.
      A note whose `valid_to` is behind the day viewed is faded — by
      colour, never by light: a text under an opacity loses the contrast
      it was given — and says since when it no longer holds. A day is
      whole: the engine holds a note to the end of the last day it names,
      so one that names the 8th of December still holds on that day, and
      the sentence says «since the 9th». Both, the fade and the date, come
      from the one function that holds the calendar (`noLongerHoldsFrom`).
      `now` is the day viewed: today, unless the page looks at another.
      Every name from the memory carries `dir="auto"`: a name written from
      right to left starts its own punctuation on its own side. The name
      is the way to the note, through `navigate`. -->

<script lang="ts">
  import { t, dayInWords, lang, typeName } from '../i18n';
  import type { components } from '../api/schema';
  import { noteAddress } from '../lib/address';
  import { isPast, noLongerHoldsFrom, noteName } from '../lib/graph';
  import { navigate } from '../router.svelte';

  type NoteOut = components['schemas']['NoteOut'];

  interface Props {
    note: NoteOut;
    href?: string | undefined;
    /** The day viewed, in milliseconds: today unless the page looks at another. */
    now?: number;
    /** How near the note is to a question, from 0 to 1: said beside its title, when there was a question. */
    score?: number | undefined;
  }

  let { note, href, now = Date.now(), score }: Props = $props();
  /** The score in the figures of the language in use, two decimals. */
  const scored = $derived(
    score === undefined ? null : new Intl.NumberFormat(lang.current, { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(score),
  );

  const name = $derived(noteName(note));
  /** From when it no longer holds, when that is behind the day viewed; else null. */
  const ended = $derived(isPast(note.valid_to, now) ? noLongerHoldsFrom(note.valid_to) : null);
</script>

<article class="card" class:faded={ended !== null}>
  <div class="head">
    <h3 class="cut">
      <a href={href ?? noteAddress(note.id)} dir="auto" onclick={navigate}>{name}</a>
    </h3>
    {#if scored !== null}
      <span class="score" title={t('search.score')}>{scored}</span>
    {/if}
  </div>
  {#if note.body}
    <p class="body cut" dir="auto">{note.body}</p>
  {/if}
  {#if ended !== null}
    <p class="ended">
      {t('note.noLongerValid', { date: dayInWords(new Date(ended).toISOString()) })}
    </p>
  {/if}
  {#if note.tags.length > 0}
    <ul class="tags">
      {#each note.tags as tag, at (at)}
        <li class="chip" dir="auto">{tag}</li>
      {/each}
    </ul>
  {/if}
  <p class="type chip" dir="auto">{typeName(note.type)}</p>
</article>

<style>
  /* a row of a list, not a box: the hairline under it parts it from the next */
  .card {
    display: flex;
    flex-direction: column;
    gap: 5px;
    box-sizing: border-box;
    padding: 12px 12px 13px;
    border-radius: var(--radius);
    border-bottom: 1px solid var(--line);
  }
  .card:hover {
    background: var(--hover);
  }
  /* what no longer holds: faded by colour, not by light — a text under an
     opacity loses the contrast it was given. The title stays a link, the
     chips their ink: `--muted` does not pass on `--paper-light`. The body
     is 5.07:1 in light and 7.80:1 in dark, the title 5.71:1 and 7.19:1 */
  .card.faded {
    border-bottom-style: dashed;
  }
  .card.faded .body {
    color: var(--muted);
  }

  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .score {
    flex: none;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  h3 {
    margin: 0;
    font-size: 13.5px;
    font-weight: 600;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  h3 a {
    color: var(--ink);
    text-decoration: none;
  }
  .card.faded h3 a {
    color: var(--muted);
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
    color: var(--muted);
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
  /* a title is a line or two: the same class, fewer lines */
  h3.cut {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .ended {
    margin: 0;
    color: var(--warn);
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
  /* a tag and the type are chips — the global `.chip`; the type stands alone, on its own line, and says the page's word */
  .type {
    align-self: flex-start;
  }
</style>
