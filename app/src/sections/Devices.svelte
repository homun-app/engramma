<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Devices: the devices of the root — each with the short id of itself
      and of its transport, the first eight characters, as the engine
      names them —, and the sync of the served cell when the cell is
      shared: the six figures the server gives, each under its words, and
      what follows from them in a sentence — what is caught up, and what
      waits. A cell that is not shared says so.
      Nothing is born of the read: a root without a device list answers no
      device, and the page says how one starts, with the command of the
      CLI — `engramma devices init` makes the key of the device and the
      first of the list.
      What the API does not give, the page does not invent: no last
      session, no service running — the sync says what reached every
      device, and that is all.
      The names come from the machines: they are text, and `dir="auto"`.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`): the alert alone, and when it goes with the
      focus inside it, the title of the page takes it. Every request
      carries the signal of this page (`Requests`). -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import Failed from '../components/Failed.svelte';
  import { api } from '../api/client';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t, tCount } from '../i18n';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];

  /** The page is handed where it is: its section names it, and nothing else of it is needed. */
  let { section }: { section: PageProps['section'] } = $props();

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let answer = $state<Out['DevicesOut'] | null>(null);
  /** The read of the devices: whether it failed and why, whether an answer is held, and the way out (`lib/read.svelte.ts`). */
  const read = new Read(() => void readDevices());
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();

  function readDevices(): Promise<void> {
    return load(
      requests.begin('devices'),
      (signal) => api.get(apiPath(paths.devices), { signal }),
      (held) => {
        answer = held;
        read.land();
      },
      read.fail,
    );
  }

  onMount(() => void readDevices());

  /**
   * What the figures of the sync come to, in a sentence: nothing left to
   * reach a device, and the memory is caught up; else each count that is
   * not zero, in its own words.
   */
  const stands = $derived.by(() => {
    const sync = answer?.sync;
    if (!sync) return '';
    const waiting: string[] = [];
    if (sync.pending > 0) waiting.push(tCount(sync.pending, 'devices.sync.pending'));
    if (sync.unsent > 0) waiting.push(tCount(sync.unsent, 'devices.sync.unsent'));
    if (sync.waiting > 0) waiting.push(tCount(sync.waiting, 'devices.sync.waiting'));
    return waiting.length === 0 ? t('devices.sync.caughtUp') : waiting.join(' ');
  });
</script>

<h1 tabindex="-1" bind:this={title}>{t(`nav.${section.id}`)}</h1>

<Failed title={t('devices.failed.title')} message={read.failed} again={read.again} onGone={() => title?.focus()} />

{#if read.shown && answer}
  {#if answer.devices.length > 0}
    <ul class="devices" aria-label={t('devices.list')}>
      {#each answer.devices as device, at (at)}
        <li>
          <p class="name"><b dir="auto">{device.name}</b></p>
          <dl class="facts">
            <div>
              <dt>{t('devices.device')}</dt>
              <dd><code dir="auto">{device.device}</code></dd>
            </div>
            <div>
              <dt>{t('devices.transport')}</dt>
              <dd><code dir="auto">{device.transport}</code></dd>
            </div>
          </dl>
        </li>
      {/each}
    </ul>
  {:else if read.answered}
    <!-- until the first answer, nothing is said to be empty: a root without a device list answers no device -->
    <div class="empty">
      <h2>{t('devices.empty.title')}</h2>
      <p>{t('devices.empty.body')}</p>
      <p><code>engramma devices init</code></p>
    </div>
  {/if}

  {#if answer.sync}
    <section class="sync" aria-labelledby="devices-sync">
      <h2 id="devices-sync">{t('devices.sync.title', { cell: answer.sync.cell })}</h2>
      <dl class="facts">
        <div>
          <dt>{t('devices.sync.head')}</dt>
          <dd dir="auto">{answer.sync.head}</dd>
        </div>
        <div>
          <dt>{t('devices.sync.frontier')}</dt>
          <dd dir="auto">{answer.sync.frontier}</dd>
        </div>
        <div>
          <dt>{t('devices.sync.pending')}</dt>
          <dd dir="auto">{answer.sync.pending}</dd>
        </div>
        <div>
          <dt>{t('devices.sync.epoch')}</dt>
          <dd dir="auto">{answer.sync.epoch}</dd>
        </div>
        <div>
          <dt>{t('devices.sync.unsent')}</dt>
          <dd dir="auto">{answer.sync.unsent}</dd>
        </div>
        <div>
          <dt>{t('devices.sync.waiting')}</dt>
          <dd dir="auto">{answer.sync.waiting}</dd>
        </div>
      </dl>
      <p class="stands">{stands}</p>
    </section>
  {:else if read.answered}
    <p class="stands">{t('devices.sync.notShared')}</p>
  {/if}
{/if}

<style>
  .devices {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 8px;
  }
  .devices li {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    min-width: 0;
  }
  .name {
    margin: 0;
    font-size: 13.5px;
    overflow-wrap: anywhere;
  }
  .facts {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 18px;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    max-width: 100%;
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
  .sync {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .sync h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
  }
  /* what the figures come to: the sentence a person reads first */
  .stands {
    margin: 0;
    font-size: 13px;
    overflow-wrap: anywhere;
  }
</style>
