<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The bulk cancellation of Decisions: a form — who decided, whose
      proposals, from when, until when —, and a preview comes first, as the
      server asks: `dry_run` is a required key, so that nobody runs it by a
      body that forgot to say so.
      The first click asks what WOULD happen (`POST …/decisions/revert`,
      `dry_run: true`: nothing moves) and shows it: how many decisions it
      would cancel, the ones a later operation stands in the way of — each
      NAMED, as the server named it: which decision stays, and why —, the
      purged. Only then is the confirm in the page — never before the
      preview answered, and only from an answer that says itself a
      preview —, and a form that changed takes it away: its preview was of
      something else. The second click runs it for real: the cancellations
      are signed `user@bulk-revert`, as the page says, and the report
      follows — and the page above reads the registry again (`onDone`).
      The count is the status a reader hears: ONE line, always under the
      form, empty until the preview or the report gives it its text — a
      reader hears a status change, never its arrival —, and a line alone:
      the ways are outside it, so their waiting re-announces nothing. After
      a run for real the confirm that held the focus goes with the preview:
      the heading of the bulk stays, and takes the focus.
      With no filter the way is closed: every decision is no selection, and
      the server would say so; when it refuses all the same, its words are
      shown.
      A part of the page of Decisions, which grew past one file: the
      registry and one cancellation stayed in `Decisions.svelte`. Both
      write through the one shape of a write (`lib/write.ts`); what a
      refusal of the bulk looks like stayed here — words alone in the
      alert, for the form stays and its way is pressed again. -->

<script lang="ts">
  import { onDestroy } from 'svelte';
  import { cellPath } from '../../api/cell';
  import { paths } from '../../api/paths';
  import type { components } from '../../api/schema';
  import { t, tCount } from '../../i18n';
  import { Requests } from '../../lib/requests';
  import { write } from '../../lib/write';

  type Out = components['schemas'];

  interface Props {
    /** A run for real ended well: the registry moved — the page reads it again. */
    onDone: () => void;
  }

  let { onDone }: Props = $props();

  const requests = new Requests();

  /** The form of the bulk, as the person fills it. */
  let by = $state('');
  let proposedBy = $state('');
  let from = $state('');
  let until = $state('');
  /** The filter the server takes: a blank is none. */
  const bulk = $derived({
    by: by.trim() || undefined,
    proposed_by: proposedBy.trim() || undefined,
    since: from || undefined,
    until: until || undefined,
  });
  /** Every decision is no selection: with no filter, the way is closed. */
  const noFilter = $derived(
    bulk.by === undefined && bulk.proposed_by === undefined && bulk.since === undefined && bulk.until === undefined,
  );
  /** What the server says WOULD happen: the only thing that puts the confirm in the page. */
  let preview = $state<Out['RevertReportOut'] | null>(null);
  /** What a run for real did. */
  let report = $state<Out['RevertReportOut'] | null>(null);
  /** What is on its way: a preview, a run, or nothing. */
  let writing = $state<'preview' | 'run' | null>(null);
  /** Why the bulk could not run: the server's words, in English. */
  let failedMany = $state<string | null>(null);
  /** What the status says: how many the preview WOULD cancel, or the run did — nothing before, and nothing once the form changed. */
  let told = $state<{ would: boolean; count: number } | null>(null);
  const said = $derived(
    told === null ? '' : tCount(told.count, told.would ? 'decisions.bulk.would' : 'decisions.bulk.done'),
  );
  /** The heading of the bulk: it stays through everything here, and takes the focus after a run. */
  let heading = $state<HTMLHeadingElement>();

  /** The form changed: what was previewed was of something else, and what it said is no longer true. */
  function changed(): void {
    preview = null;
    report = null;
    failedMany = null;
    told = null;
  }

  /** Write the bulk — `POST …/decisions/revert`, with `dry_run`: the preview moves nothing. */
  async function revertMany(dryRun: boolean): Promise<void> {
    const request = requests.begin('bulk');
    writing = dryRun ? 'preview' : 'run';
    failedMany = null;
    try {
      const written = await write(request, 'POST', cellPath(paths.revertMany), { ...bulk, dry_run: dryRun });
      // null: the page went, or a newer write superseded this one — nothing is shown, nothing is read again
      if (written === null) return;
      if (!written.ok) {
        failedMany = written.message;
      } else if (dryRun && written.answer.dry_run) {
        // the confirm comes only from an answer that says itself a preview: the server's own word that nothing moved
        preview = written.answer;
        report = null;
        told = { would: true, count: written.answer.reverted };
      } else if (!dryRun) {
        report = written.answer;
        preview = null;
        told = { would: false, count: written.answer.reverted };
      }
    } finally {
      if (!request.signal.aborted) writing = null;
    }
    if (report === null) return;
    // a run for real ended well: the page reads the registry again
    onDone();
    // and the place is kept: the confirm that was pressed went with the preview — the heading stayed
    heading?.focus();
  }

  /** The first click: the preview — when the form says a selection. */
  function seeMany(event: SubmitEvent): void {
    event.preventDefault();
    if (!noFilter) void revertMany(true);
  }

  onDestroy(() => requests.abort());
</script>

<section class="bulk" aria-labelledby="decisions-bulk">
  <h2 id="decisions-bulk" tabindex="-1" bind:this={heading}>{t('decisions.bulk.title')}</h2>
  <form aria-labelledby="decisions-bulk" onsubmit={seeMany}>
    <div class="field">
      <label for="decisions-by">{t('decisions.bulk.by')}</label>
      <input
        id="decisions-by"
        bind:value={by}
        type="text"
        placeholder={t('decisions.bulk.by.placeholder')}
        autocomplete="off"
        oninput={changed}
      />
    </div>
    <div class="field">
      <label for="decisions-proposed">{t('decisions.bulk.proposedBy')}</label>
      <input id="decisions-proposed" bind:value={proposedBy} type="text" autocomplete="off" oninput={changed} />
    </div>
    <div class="field">
      <label for="decisions-from">{t('decisions.bulk.from')}</label>
      <input id="decisions-from" bind:value={from} type="date" max={until || undefined} oninput={changed} onchange={changed} />
    </div>
    <div class="field">
      <label for="decisions-bulk-until">{t('decisions.bulk.until')}</label>
      <input id="decisions-bulk-until" bind:value={until} type="date" min={from || undefined} oninput={changed} onchange={changed} />
    </div>
    <button type="submit" class="button" disabled={noFilter || writing !== null} aria-busy={writing === 'preview'}>
      {t('decisions.bulk.preview')}
    </button>
  </form>

  <!-- in the page before it has anything to say: a reader hears its text change, never its arrival. A line alone: the ways are outside it, so their waiting re-announces nothing -->
  <p class="count" role="status">{said}</p>

  {#if failedMany}
    <p class="failed" role="alert">{t('decisions.bulk.failed')} <span lang="en">{failedMany}</span></p>
  {/if}

  {#if preview}
    <div class="report">
      {#if preview.conflicts.length > 0}
        <p>{tCount(preview.conflicts.length, 'decisions.bulk.conflicts')}</p>
        <ul class="conflicts" lang="en">
          {#each preview.conflicts as conflict, at (at)}
            <li dir="auto">{conflict}</li>
          {/each}
        </ul>
      {/if}
      {#if preview.purged > 0}
        <p>{tCount(preview.purged, 'decisions.bulk.purged')}</p>
      {/if}
      {#if preview.reverted > 0}
        <p class="signed">{t('decisions.bulk.signed')}</p>
        <div class="acts">
          <button type="button" class="button" disabled={writing !== null} aria-busy={writing === 'run'} onclick={() => void revertMany(false)}>
            {t('decisions.bulk.confirm')}
          </button>
          <button type="button" class="button-quiet" disabled={writing !== null} onclick={() => (preview = null)}>
            {t('decisions.bulk.dismiss')}
          </button>
        </div>
      {/if}
    </div>
  {/if}

  {#if report}
    <div class="report">
      {#if report.purged > 0}
        <p>{tCount(report.purged, 'decisions.bulk.purged')}</p>
      {/if}
      {#if report.conflicts.length > 0}
        <p>{tCount(report.conflicts.length, 'decisions.bulk.conflicts')}</p>
        <ul class="conflicts" lang="en">
          {#each report.conflicts as conflict, at (at)}
            <li dir="auto">{conflict}</li>
          {/each}
        </ul>
      {/if}
      <p class="signed">{t('decisions.bulk.signed')}</p>
    </div>
  {/if}
</section>

<style>
  /* many at once */
  .bulk {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .bulk h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
  }
  .bulk form {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px 14px;
  }
  .report {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 4px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--paper-light);
  }
  /* what the status says — nothing, before: an empty line takes no room */
  .count {
    margin: 0;
    font-size: 13px;
    font-weight: 650;
  }
  .report p {
    margin: 0;
    font-size: 13px;
  }
  /* the conflicts, each named by the server: which decision stays, and why */
  .conflicts {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: 100%;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .report .signed {
    color: var(--muted);
    font-size: 12.5px;
  }
</style>
