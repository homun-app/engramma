<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Updates: three things. WHAT IS INSTALLED — its version, and its
      changelog, the file of the repository that the binary bakes in: read
      through the reader of Markdown (`lib/markdown.ts`), and drawn as a
      document of its own, in English — under the title of the part, its
      levels below it (`Markdown` takes `level`): the page has one `h1`,
      its own. WHAT IS OUT, when a version is: its
      number, the command to copy, and — when the move changes the sync
      rules — the warning that every device updates together. The notes of
      the release are shown AS THEY ARE: they came from the network, so
      they are text — never Markdown, never HTML; a `**bold**` and an
      `<i>` are seen as the characters they are. WHY NOTHING IS OUT, when
      nothing is: the check is off, or nothing was learned — the server's
      words, in English —, or the version is the latest — the page's.
      Whether a version is out is told to the rail (`waiting.update`): its
      orange dot is on Updates when one is. The Home reads the same answer
      and feeds the same store.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`): the alert alone, and when it goes with the
      focus inside it, the title of the page takes it. Every request
      carries the signal of this page (`Requests`). -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Failed from '../components/Failed.svelte';
  import Markdown from '../components/Markdown.svelte';
  import { changesOf } from '../lib/changelog';
  import { api } from '../api/client';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, type Key } from '../i18n';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import type { PageProps } from '../sections';
  import { waiting } from '../waiting.svelte';

  type Out = components['schemas'];

  /** The page is handed where it is: its section names it, and nothing else of it is needed. */
  let { section }: { section: PageProps['section'] } = $props();

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let update = $state<Out['UpdatesOut'] | null>(null);
  /** The read of the updates: whether it failed and why, whether an answer is held, and the way out (`lib/read.svelte.ts`). */
  const read = new Read(() => void readUpdates());
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();

  function readUpdates(): Promise<void> {
    return load(
      requests.begin('updates'),
      (signal) => api.get(apiPath(paths.updates), { signal }),
      (answer) => {
        update = answer;
        read.land();
        // and the rail's dot knows whether a version is out
        waiting.update = answer.state === 'outdated';
      },
      read.fail,
    );
  }

  onMount(() => void readUpdates());

  /** The version to move to, when there is one. */
  const latest = $derived(update?.state === 'outdated' ? update.latest : null);
  /** Why nothing is out, in the page's words: the state's — looked up among the page's own, never among what an object inherits. */
  const WHY: Record<string, Key> = { off: 'updates.off', failed: 'updates.failed', current: 'updates.current' };
  const why = $derived.by(() => {
    if (update === null || latest !== null) return null;
    return Object.hasOwn(WHY, update.state) ? WHY[update.state]! : null;
  });
</script>

<h1 tabindex="-1" bind:this={title}>{t(`nav.${section.id}`)}</h1>

<Failed title={t('updates.failed.title')} message={read.failed} again={read.again} onGone={() => title?.focus()} />

{#if read.shown && update}
  <section class="part" aria-labelledby="updates-installed">
    <h2 id="updates-installed">{t('updates.installed')}</h2>
    <p class="version"><b dir="auto">{update.installed.version}</b></p>
    <!-- the changelog is a document of its own: the file of the repository, in English by the rule of the project.
         Named by the page — the document's title says what it is, no heading of the page's repeats it —, and drawn
         UNDER the title of this part: its `#` is a third level, so the page keeps its one `h1` -->
    <article class="changelog" aria-label={t('updates.changelog')} lang="en">
      <Markdown source={changesOf(update.installed.changelog, update.installed.version)} level={3} />
    </article>
  </section>

  {#if latest}
    <section class="part" aria-labelledby="updates-latest">
      <h2 id="updates-latest">{t('updates.latest')}</h2>
      <p class="version">{t('updates.available', { version: latest.version })}</p>
      {#if latest.sync_rules_changed}
        <p class="warning">{t('updates.syncRules')}</p>
      {/if}
      <h3>{t('updates.notes')}</h3>
      {#if latest.notes}
        <!-- the notes came from the network: text, as they are — a paragraph that keeps its lines and wraps anywhere -->
        <div class="notes" dir="auto">{latest.notes}</div>
      {:else}
        <p>{t('updates.noNotes')}</p>
      {/if}
      <p class="command">{t('updates.command')} <code>{update.command}</code></p>
    </section>
  {:else if why !== null}
    <section class="part" aria-labelledby="updates-why">
      <h2 id="updates-why">{t('updates.why')}</h2>
      <p>{t(why, { version: update.installed.version })}</p>
      {#if update.reason}
        <!-- the server's words, as they are: English, whatever the language of the page -->
        <p class="reason" lang="en" dir="auto">{update.reason}</p>
      {/if}
    </section>
  {/if}
{/if}

<style>
  .part {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
    padding: 16px 18px;
    border-radius: var(--radius-lg);
    background: var(--surface);
    border: 1px solid var(--line);
    min-width: 0;
  }
  .part h2 {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }
  .part h3 {
    margin: 6px 0 0;
    font-size: 12.5px;
    font-weight: 650;
  }
  .version {
    margin: -6px 0 0;
    font-size: 18px;
    overflow-wrap: anywhere;
  }
  /* what changed in the version installed: no wider than a line reads well, no taller than a screen — the block scrolls on its own, never the page */
  .changelog {
    box-sizing: border-box;
    width: 100%;
    max-width: 760px;
    min-width: 0;
    max-height: 460px;
    overflow-y: auto;
    padding: 12px 14px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    background: var(--panel);
    font-size: 13px;
    line-height: 1.55;
  }
  /* the move changes the sync rules: what waits is orange, and the words are the page's */
  .warning {
    margin: 4px 0 0;
    padding: 8px 10px;
    border-radius: 8px;
    border-left: 3px solid var(--waiting);
    color: var(--ink);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  /* the notes of the release: the text of the network — kept as it is, in a box of the mockup's light */
  .notes {
    box-sizing: border-box;
    max-width: 100%;
    min-width: 0;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--paper-light);
    font-size: 13px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .reason {
    margin: 0;
    color: var(--muted);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .command {
    margin: 4px 0 0;
    font-size: 13px;
  }
  .command code {
    padding: 2px 8px;
    border-radius: 7px;
    background: var(--paper-light);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
