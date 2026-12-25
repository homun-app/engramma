<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Policy of the cell: a form on its six fields — `write` (who may
      propose, and how far the machine may go), the reviewer of the
      automatic path, the minimum confidence of the reviewer, the types
      the automatic path may accept, what an automatic correction may
      close, and the breaker —, read with `GET …/policy` and saved with
      `PUT …/policy`, under THE cell. It is the person's act, signed
      `user@app`: said on the form. A part of Impostazioni
      (`sections/Settings.svelte`), which reads the policy and hands it
      here.
      SAVE SENDS ONLY THE FIELDS THAT CHANGED (`lib/policy.ts`): the route
      answers 400 to a body with nothing in it, and a field nobody touched
      would be written again all the same — an operation of the cell for
      nothing. A FIELD LEFT EMPTY IS `null`: it takes the field away, back
      to the default — said on the form. The way is closed while nothing
      changed, while the form holds something the server would refuse, and
      while the write is in flight.
      THE TWO NUMBER FIELDS ARE TEXT, with the keyboard of a decimal and
      of digits (`inputmode`): a number input of the browser refuses in
      ITS words — a bubble in the language of the browser — and reads what
      it cannot read as an empty field. The page reads the text as the
      engine would (`confidenceOf`, `autoPerHourOf`: a comma is the dot),
      refuses in its own words beside the field — which says it is
      invalid, and names the words —, and writes the reading as the
      language in use writes a number (`numberInWords`).
      After a save the page reads the policy again (`onSaved`), and the
      form shows what the ENGINE reads now — all six fields, the defaults
      included —, never the document the PUT answers, which holds the
      written fields alone: an empty field would read as taken away. The
      server's warnings are shown under the form by a status that is in
      the page before it speaks; a refusal stays under it, an alert in the
      engine's words, and the form stays with what was typed. A reading
      that comes for another reason — «Try again» after another part
      failed — leaves a form that holds edits alone; the one that follows
      a save of ours takes its values.
      After a save the way that held the focus closes — nothing is left to
      save —: the heading of the part takes the focus.
      The types are named through `typeName`, the singular: the type of
      one note, which a box chooses. The write is the one shape of a write
      (`lib/write.ts`). -->

<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { cellPath } from '../../api/cell';
  import { paths } from '../../api/paths';
  import type { components } from '../../api/schema';
  import { numberInWords, t, typeName, TYPES, type Key } from '../../i18n';
  import { autoPerHourOf, bodyOf, confidenceOf, formOf, SUPERSEDES, WRITES, type Form, type ToSend } from '../../lib/policy';
  import { Requests } from '../../lib/requests';
  import { write } from '../../lib/write';

  type Out = components['schemas'];

  interface Props {
    /** Whether the server serves this part: it is read, and drawn, only then. */
    served: boolean;
    /** The policy as the engine reads it — null until an answer is held. */
    policy: Out['PolicyShowOut'] | null;
    /** Whether a good answer is held: the form is drawn then, and stays under an alert. */
    answered: boolean;
    /** A save ended — well, or refused: the page reads the policy again. */
    onSaved: () => Promise<void>;
    /** The heading of the part: it takes the focus after a save. */
    heading: HTMLHeadingElement | undefined;
  }

  let { served, policy, answered, onSaved, heading }: Props = $props();

  /** The words of the two fields that are a choice, in the language in use. */
  const WRITE: Record<(typeof WRITES)[number], Key> = {
    off: 'settings.policy.write.off',
    propose: 'settings.policy.write.propose',
    confirm: 'settings.policy.write.confirm',
    auto: 'settings.policy.write.auto',
  };
  const SUPERSEDE: Record<(typeof SUPERSEDES)[number], Key> = {
    none: 'settings.policy.allowSupersede.none',
    inferred: 'settings.policy.allowSupersede.inferred',
    any: 'settings.policy.allowSupersede.any',
  };

  const requests = new Requests();
  onDestroy(() => requests.abort());

  /** The form, as the person has it: filled from the reading, and edited. */
  let form = $state<Form>(formOf(undefined));
  /** The reading the form shows — null until the first lands: what Save is compared with. */
  let shown = $state<Out['PolicyDoc'] | null>(null);
  /** The types to choose among: the seven the app knows, and any the reading holds that it does not — offered as it came, to be taken away knowingly. */
  const kinds = $derived.by(() => {
    const held = policy?.policy.kinds ?? [];
    return [...TYPES, ...held.filter((kind) => !(TYPES as readonly string[]).includes(kind))];
  });
  /** What Save has to send, against the reading the form shows. */
  const toSend = $derived<ToSend>(shown === null ? { body: {}, invalid: false } : bodyOf(form, shown));
  const changed = $derived(Object.keys(toSend.body).length > 0);
  /** What the two number fields hold, as Save reads them: `undefined` says a field holds something the way refuses — said beside it, in the page's words. */
  const confidence = $derived(confidenceOf(form.min_confidence));
  const autoPerHour = $derived(autoPerHourOf(form.max_auto_per_hour));

  /**
   * A reading landed: the form takes its values — unless it holds edits
   * the person has not saved, which a reading asked for another reason
   * («Try again» after another part failed) must not take away. After a
   * save of ours it takes them all the same: the form shows what the
   * engine reads now. The reading and the LANGUAGE are its dependencies —
   * the figures are the language's —: the form and what it shows are no
   * dependencies of their own filling.
   */
  let afterSave = false;
  $effect(() => {
    const read = policy;
    if (read === null) return;
    if (!untrack(() => shown === null || afterSave || !changed)) return;
    afterSave = false;
    shown = read.policy;
    form = formOf(read.policy, numberInWords);
  });

  /** Whether the write is in flight — and the reading that follows it is awaited. */
  let writing = $state(false);
  /** Why the server refused the policy: its words, in English. */
  let refusal = $state<string | null>(null);
  /** What the server said of a save: the page's word that it is saved, and the server's warnings. */
  let saved = $state(false);
  let warnings = $state<string[]>([]);

  /** Save: the fields that changed, the person's act. */
  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (policy === null || writing || !changed || toSend.invalid) return;
    const request = requests.begin('save');
    writing = true;
    refusal = null;
    saved = false;
    warnings = [];
    let answer: Out['PolicyPutOut'] | null = null;
    try {
      const written = await write(request, 'PUT', cellPath(paths.policy), toSend.body);
      // null: the part went, or this save is nobody's now — nothing is shown, nothing is read again
      if (written === null) return;
      if (written.ok) answer = written.answer;
      else refusal = written.message;
    } catch (error) {
      // what the client throws that is not its one shape is a mistake of the app: thrown back, and the way comes back
      if (!request.signal.aborted) writing = false;
      throw error;
    } finally {
      // the part went: this save is nobody's now
      if (request.signal.aborted) writing = false;
    }
    // the policy is read again — after a refusal too: the server may have moved under the page
    afterSave = answer !== null;
    await onSaved();
    // the part went while the policy was being read again
    if (request.signal.aborted) return;
    writing = false;
    if (answer === null) return;
    saved = true;
    warnings = answer.warnings;
    // the way that had the focus closed — nothing is left to save: the heading stays, and takes the focus
    await tick();
    heading?.focus();
  }
</script>

{#if !served}
  <p class="muted">{t('settings.notServed')}</p>
{:else if answered && policy}
  <p class="muted">{t('settings.policy.signed')}</p>
  {#if !policy.set}
    <p class="muted">{t('settings.policy.defaults')}</p>
  {/if}
  <form class="policy" aria-labelledby="settings-policy" onsubmit={save}>
    <div class="field">
      <label for="settings-write">{t('settings.policy.write')}</label>
      <select id="settings-write" bind:value={form.write} disabled={writing}>
        {#each WRITES as write (write)}
          <option value={write}>{t(WRITE[write])}</option>
        {/each}
      </select>
    </div>
    <details class="advanced" open={form.write==='auto' || changed}>
      <summary>{t('six.rules')}</summary>
      <div class="options">
    <div class="field">
      <label for="settings-reviewer">{t('settings.policy.reviewer')}</label>
      <input
        id="settings-reviewer"
        type="text"
        bind:value={form.reviewer}
        placeholder={t('settings.policy.reviewer.placeholder')}
        autocomplete="off"
        disabled={writing}
      />
    </div>
    <div class="field">
      <label for="settings-confidence">{t('settings.policy.minConfidence')}</label>
      <!-- a number typed as a person writes it — text, the keyboard of a decimal: read by the page, never sanitized by the browser's number input -->
      <input
        id="settings-confidence"
        type="text"
        inputmode="decimal"
        bind:value={form.min_confidence}
        disabled={writing}
        aria-invalid={confidence === undefined}
        aria-describedby={confidence === undefined ? 'settings-confidence-wrong' : undefined}
      />
      {#if confidence === undefined}
        <!-- refused in the page's own words, beside the field: the bubble of the browser never stands between the person and them -->
        <p class="refused" id="settings-confidence-wrong" role="alert">{t('settings.policy.minConfidence.wrong')}</p>
      {/if}
    </div>
    <fieldset class="kinds" disabled={writing}>
      <legend>{t('settings.policy.kinds')}</legend>
      <!-- the value is the key as the server spells it; the name shown is the page's -->
      {#each kinds as kind (kind)}
        <label class="kind">
          <input type="checkbox" bind:group={form.kinds} value={kind} />
          <span dir="auto">{typeName(kind)}</span>
        </label>
      {/each}
      <p class="hint">{t('settings.policy.kinds.every')}</p>
    </fieldset>
    <div class="field">
      <label for="settings-supersede">{t('settings.policy.allowSupersede')}</label>
      <select id="settings-supersede" bind:value={form.allow_supersede} disabled={writing}>
        {#each SUPERSEDES as supersede (supersede)}
          <option value={supersede}>{t(SUPERSEDE[supersede])}</option>
        {/each}
      </select>
    </div>
    <div class="field">
      <label for="settings-max-auto">{t('settings.policy.maxAutoPerHour')}</label>
      <input
        id="settings-max-auto"
        type="text"
        inputmode="numeric"
        bind:value={form.max_auto_per_hour}
        disabled={writing}
        aria-invalid={autoPerHour === undefined}
        aria-describedby={autoPerHour === undefined ? 'settings-max-auto-wrong' : undefined}
      />
      {#if autoPerHour === undefined}
        <p class="refused" id="settings-max-auto-wrong" role="alert">{t('settings.policy.maxAutoPerHour.wrong')}</p>
      {/if}
    </div>
    <p class="hint">{t('settings.policy.empty')}</p>
      </div>
    </details>
    <button type="submit" class="button" disabled={!changed || toSend.invalid || writing} aria-busy={writing}>
      {t('settings.policy.save')}
    </button>
  </form>

  <!-- in the page before it has anything to say: a reader hears its text change, never its arrival. The server's warnings, as they are: English, on their own side -->
  <p class="told" role="status">{#if saved}{t('settings.policy.saved')}{/if}{#each warnings as warning, at (at)}<span lang="en" dir="auto">{warning}</span>{/each}</p>

  {#if refusal !== null}
    <p class="failed" role="alert">{t('settings.policy.refused')} <span lang="en">{refusal}</span></p>
  {/if}
{/if}

<style>
  .advanced{width:100%;border-top:1px solid var(--line);padding-top:12px}
  .advanced summary{cursor:pointer;font-weight:550;color:var(--link)}
  .options{display:flex;flex-wrap:wrap;gap:14px;padding-top:14px}
  .policy {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 10px 14px;
    width: 100%;
  }
  /* the types the automatic path may accept: a box each, under their legend */
  .kinds {
    margin: 0;
    padding: 8px 10px 9px;
    border-radius: 9px;
    border: 1px solid var(--line);
    min-width: 0;
  }
  .kinds legend {
    padding: 0 4px;
    color: var(--muted);
    font-size: 12px;
  }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin: 1px 12px 1px 0;
    font-size: 13px;
  }
  /* the last hint spans the form: it is the form's own, not a field's */
  .options > .hint {
    flex-basis: 100%;
  }
  /* what the server said of a save: a line that speaks, and is nothing before */
  .told {
    margin: 0;
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .told span {
    display: block;
    color: var(--ink);
  }
  /* the page's words under a number field it refuses: the orange bar of what waits, the ink for the words */
  .refused {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
