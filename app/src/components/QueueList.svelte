<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The rows of a queue — for two senses, and knowing neither. It is handed
      items and the actions each may take, and shows what an item carries:
      its name — the way to its note —, its text as it was written, who asks
      and why, how sure it is (the confidence in the words of the page,
      `confidenceName`: a word the app does not know is the engine's, in
      English on its own side), what it is (the type of its note, in the
      words of the page: `typeName`), the text it would replace when it
      corrects a thing, and the words of an automatic review that did not
      decide — the engine's, in English on their own side (that line is
      `undecided`: `.failed` is the alert of a read that failed, every
      page's in `theme.css`, and no row wears it). Nothing in it says
      «proposal»: a row is what the page built.
      The list around the rows is the page's too — it wraps these `<li>` in
      the `<ul>` it names, and it is the page that marks the row a reader
      should look at (`aria-current`: the shortcuts are the page's); the row
      so marked is told apart here, by the wash of the brand and its blue.
      A button of `actions` hands itself on; the one whose id is `edit`
      opens the text instead, and the text confirmed there is handed on
      with it. While `busy` holds an item its buttons wait — disabled,
      `aria-busy`, their names unchanged — and the text stays open until its
      write ends well: after a refusal it is kept, with the person's words
      in it, and the server's message beside it, as an alert in English.
      The way to confirm is closed while the text is blank, and so is
      `accept` on an open text: beside the text, the page's key that
      accepts with it is named. A name too long to hear is cut for a
      reader — the link's name —, and kept whole for the eye.
      A row can take the focus (`tabindex="-1"`: never a stop of the
      keyboard) — a page keeps it there when a decision takes a row away.
      The elements the focus goes to are held in records that are state:
      a `bind:this` into a plain object is tracked by nothing, and Svelte
      says so on every render.
      The text of a note is hostile: it enters as text, never as markup.
      Every name from the memory carries `dir="auto"`, and a long one is cut
      by a class: the whole of it stays. -->

<script lang="ts" module>
  /** How many text fields were opened, and the id of the next: a field is named once in the page, whoever opened it. */
  let opened = 0;
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { noteAddress } from '../lib/address';
  import { NAME_AT_MOST, shortName } from '../lib/graph';
  import { queueName, type QueueAction, type QueueItem, type QueuePayload } from '../lib/queue';
  import { confidenceName, CONFIDENCES, t, typeName } from '../i18n';
  import { navigate } from '../router.svelte';

  interface Props {
    items: QueueItem[];
    /** What each row offers, in their order. None: the row is read, not acted on. */
    actions: QueueAction[];
    /** The items whose write is in flight: their buttons wait. */
    busy: ReadonlySet<string>;
    /** The refusal of the server, by item: said beside it. */
    errors: ReadonlyMap<string, string>;
    /** A button was pressed, or a text confirmed — then `payload` carries it. */
    onAction: (item: QueueItem, action: QueueAction['id'], payload?: QueuePayload) => void;
  }

  let { items, actions, busy, errors, onAction }: Props = $props();

  /** The item whose text is open, if any; the text as the person has it; and the id of its field. */
  let editing = $state<string | null>(null);
  let draft = $state('');
  let fieldId = $state('');
  /** The text as it stands says nothing: the server takes no edit without one, so no way confirms it. */
  const blank = $derived(draft.trim() === '');

  /** The name a reader hears when the name is long: its first characters, and the mark of the rest. A name that fits is read as it is: nothing is said over it. */
  function heard(item: QueueItem): string | undefined {
    const name = queueName(item);
    return name.length > NAME_AT_MOST ? shortName(name) : undefined;
  }

  /**
   * The text field of the item being edited, and the way to edit of each
   * item: the focus goes from one to the other. They are state, though
   * nothing is drawn from them: a `bind:this` into a plain object is
   * tracked by nothing, and Svelte warns of it on every render.
   */
  const fields = $state<Record<string, HTMLTextAreaElement | undefined>>({});
  const pressed = $state<Record<string, HTMLButtonElement | undefined>>({});

  /** The key of a button of an item, in `pressed`. */
  const keyOf = (item: QueueItem, action: string): string => `${item.id} ${action}`;

  /** Open the text of an item — the whole of it, and the focus in it. Open already: the focus goes back to it, and the person's words stay. */
  function open(item: QueueItem): void {
    if (editing !== item.id) {
      opened += 1;
      fieldId = `queue-text-${opened}`;
      editing = item.id;
      draft = item.text;
    }
    void tick().then(() => fields[item.id]?.focus());
  }

  /** Close the text of an item, sending nothing — and the focus goes back to its way to edit. */
  function close(item: QueueItem): void {
    editing = null;
    void tick().then(() => pressed[keyOf(item, 'edit')]?.focus());
  }

  function act(item: QueueItem, action: QueueAction): void {
    if (busy.has(item.id)) return;
    if (action.id === 'edit') {
      open(item);
    } else {
      onAction(item, action.id);
    }
  }

  /** The text confirmed — by its way, or by the page's key: handed on with the edit, never without a text. */
  function confirm(item: QueueItem): void {
    if (!busy.has(item.id) && !blank) onAction(item, 'edit', { text: draft });
  }

  function escape(item: QueueItem, event: KeyboardEvent): void {
    if (event.key !== 'Escape' || event.isComposing) return;
    event.preventDefault();
    close(item);
  }

  // the text stays open while its write is in flight, and after a refusal; it closes by itself when the write ends well
  let wasInFlight = false;
  $effect(() => {
    const id = editing;
    if (id === null) {
      wasInFlight = false;
      return;
    }
    const inFlight = busy.has(id);
    if (wasInFlight && !inFlight && !errors.has(id)) editing = null;
    wasInFlight = inFlight;
  });

  /** Open the text of an item, as its own way to edit does. */
  export function edit(item: QueueItem): void {
    if (actions.some((action) => action.id === 'edit')) open(item);
  }

  /** Accept the item — with the text as the person has it now, when that text is open. */
  export function accept(item: QueueItem): void {
    if (editing === item.id) confirm(item);
    else if (!busy.has(item.id)) onAction(item, 'accept');
  }

</script>

{#each items as item (item.id)}
  {@const held = busy.has(item.id)}
  {@const refused = errors.get(item.id)}
  <li class="row" tabindex="-1">
    <p class="name">
      <a class="cut" href={noteAddress(item.id)} dir="auto" aria-label={heard(item)} onclick={navigate}>
        {queueName(item)}
      </a>
    </p>
    <p class="text cut" dir="auto">{item.text}</p>
    <p class="meta">
      <span class="who" dir="auto">{item.who}</span>
      {#if item.correction}<span class="what">{t('queue.correction')}</span>{/if}
      <!-- what it is: the type of its note, in the words of the page -->
      {#if item.kind}<span class="kind chip" dir="auto">{typeName(item.kind)}</span>{/if}
    </p>
    {#if item.why}
      <p class="why"><span class="label">{t('why.inline')}</span> <span class="reason" dir="auto">{item.why}</span></p>
    {/if}
    {#if item.confidence}
      <!-- how sure, in the words of the page. A word the app knows is the page's own: no language is said over it; one it does not know is the engine's, in English -->
      <p class="confidence">
        <span class="label">{t('queue.confidence.label')}</span>
        <span class="sure" lang={CONFIDENCES.includes(item.confidence) ? undefined : 'en'} dir="auto">{confidenceName(item.confidence)}</span>
      </p>
    {/if}
    {#if item.correction && item.before}
      <!-- what it would replace: the memory's text, on its own side -->
      <p class="was"><span class="label">{t('queue.before')}</span> <span class="before cut" dir="auto">{item.before}</span></p>
    {/if}
    {#if item.reviewError}
      <!-- the engine's words, as they are: English, whatever the language of the page -->
      <p class="undecided">
        <span class="label">{t('queue.reviewFailed')}</span>
        <span class="review cut" lang="en" dir="auto">{item.reviewError}</span>
      </p>
    {/if}
    {#if refused}
      <!-- the server's words, as they are: English, whatever the language of the page -->
      <p class="refused" role="alert" lang="en">{refused}</p>
    {/if}
    {#if editing === item.id}
      <div class="edit">
        <label class="sr-only" for={fieldId}>{t('queue.edit.label')}</label>
        <textarea
          id={fieldId}
          bind:this={fields[item.id]}
          bind:value={draft}
          dir="auto"
          rows="6"
          onkeydown={(event) => escape(item, event)}
        ></textarea>
        <!-- the page's key accepts WITH the text that stands: said here, beside it -->
        <p class="hint">{t('queue.edit.hint')}</p>
        <div class="acts">
          <!-- the server takes no edit without a text: the way is closed while there is none -->
          <button
            type="button"
            class="button"
            disabled={held || blank}
            aria-busy={held}
            onclick={() => confirm(item)}>{t('queue.edit.confirm')}</button
          >
          <button type="button" class="button-quiet" disabled={held} onclick={() => close(item)}>
            {t('action.cancel')}
          </button>
        </div>
      </div>
    {:else if actions.length > 0}
      <div class="acts">
        {#each actions as action (action.id)}
          <button
            type="button"
            class={action.tone === 'ok' ? 'button' : 'button-quiet'}
            disabled={held}
            aria-busy={held}
            bind:this={pressed[keyOf(item, action.id)]}
            onclick={() => act(item, action)}>{t(action.label)}</button
          >
        {/each}
      </div>
    {/if}
  </li>
{/each}

<style>
  .row {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
  }
  /* one row after another, a hairline between — across the lists a page groups them in */
  .row:not(:first-child) {
    border-top: 1px solid var(--line);
  }
  /* the row a reader should look at — marked by the page, `aria-current`
     (the shortcuts are the page's, so the attribute is not in this
     template: `:global` keeps the selector from being pruned as unused):
     the soft wash of the accent, and a bar of it. `--muted` on it stays
     past 4.5:1 in both themes */
  .row:global([aria-current='true']) {
    background: var(--accent-soft);
    box-shadow: inset 2px 0 0 var(--blue);
  }
  .name {
    margin: 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .name a {
    color: var(--ink);
    text-decoration: none;
  }
  .name a:hover {
    color: var(--link);
  }
  .name a:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
    border-radius: 3px;
  }

  /* the text as it was written: its lines are its own */
  .text {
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
  /* a name is a line or two: the same class, fewer lines */
  .name a.cut {
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  /* what a correction would replace is a note's body, and the engine's reason can be long: three lines */
  .before.cut,
  .review.cut {
    -webkit-line-clamp: 3;
    line-clamp: 3;
  }

  .meta,
  .why,
  .confidence,
  .was,
  .undecided,
  .refused {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .what::before {
    content: '·';
    margin-right: 6px;
  }
  /* the memory's text on its own side, under the label that says what it is — and the words of a review that did not decide */
  .was,
  .undecided {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 6px 10px;
    border-radius: var(--radius);
    background: var(--panel);
    border-left: 2px solid var(--line);
  }
  .refused {
    padding-left: 8px;
    border-left: 2px solid var(--warn);
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
  /* the ways of a row stand lower — and so does the text opened, that holds its ways: said by what contains them, the row and the text. (The row of ways itself is the global `.acts`.) */
  .row > div,
  .edit > div {
    margin-top: 4px;
  }
  .edit {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .edit textarea {
    box-sizing: border-box;
    width: 100%;
    padding: 8px 10px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    resize: vertical;
  }
  .edit textarea:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 1px;
  }
</style>
