<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- Assistants: what `connect --status` reads, in the groups a person
      recognises at a glance — connected to THIS memory (`connected`, and
      the entry points at the root the server serves), connected to
      another memory (the entry points elsewhere), found and not connected
      —, each row with its state, the identity it signs with, where its
      entry is, what it carries apart (an entry of before the identities,
      a binary that is gone, an entry that hides it, a file that cannot be
      read), and the command to copy. A row that holds an entry the server
      cannot root — something else sits under the name — is connected to
      no memory this server can name: it stays with the other memories,
      never among the found.
      Launch repairs require separate review from registry changes. Only the owner
      can update existing launch arguments. Keep the read-only diagnostics independent
      when no local launch inspection is available.
      A client nobody found is not listed by the server: nothing to show.
      A computer with no assistant says how to start.
      Every name, every path and every word of a client comes from the
      machine: it is text, and `dir="auto"`.
      A read the server fails says so with its words, and offers to try
      again (`Read`, `Failed`): the alert alone — there is nothing to
      hold —, and when it goes with the focus inside it, the title of the
      page takes it. Every request carries the signal of this page
      (`Requests`). -->

<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import AssistantBoard from '../components/AssistantBoard.svelte';
  import { waiting } from '../waiting.svelte';
  import Failed from '../components/Failed.svelte';
  import { api } from '../api/client';
  import { apiPath, paths } from '../api/paths';
  import { homeShort } from '../lib/home';
  import type { components } from '../api/schema';
  import { t, type Key } from '../i18n';
  import { Read } from '../lib/read.svelte';
  import { Requests, load } from '../lib/requests';
  import type { PageProps } from '../sections';

  type Out = components['schemas'];

  /** The page is handed where it is: its section names it, and nothing else of it is needed. */
  let { section }: { section: PageProps['section'] } = $props();

  /** The groups of the page, each named by its words. */
  type Group = 'served' | 'another' | 'found';
  const GROUP: Record<Group, Key> = {
    served: 'assistants.served',
    another: 'assistants.another',
    found: 'assistants.found',
  };

  /**
   * The group of a client. An entry is of THIS memory when the server
   * says its root is the one it serves; any other entry — one pointing at
   * another root, or one the server cannot root at all — speaks to
   * another memory. A client with no entry was found, and is not
   * connected.
   */
  function groupOf(client: Out['StatusRow']): Group {
    if (!client.connected) return 'found';
    return client.root === 'served' ? 'served' : 'another';
  }

  /** The state of a row, in words: what the group says, or what the row carries — a file that cannot be read, an entry nobody can root. */
  function stateOf(client: Out['StatusRow'], group: Group): Key {
    if (group === 'found') return client.error ? 'assistants.unreadable' : 'assistants.none';
    if (group === 'another' && client.root !== 'another') return 'assistants.noRoot';
    return GROUP[group];
  }

  const requests = new Requests();
  onDestroy(() => requests.abort());

  let clients = $state<Out['StatusRow'][]>([]);
  /** The read of the clients: whether it failed and why, whether an answer is held, and the way out (`lib/read.svelte.ts`). */
  const read = new Read(() => void readClients());
  /** The title of the page: it takes the focus when the alert of a failed read goes with the focus inside it. */
  let title = $state<HTMLHeadingElement>();

  let view = $state<Out['GrantsView']>();
  let unavailable = $state(false);
  function readClients(): Promise<void> {
    return load(
      requests.begin('clients'),
      async (signal) => {
        const answer = await api.get(apiPath(paths.assistants), { signal });
        if (!answer.clients.length) return { ...answer, grants: undefined };
        const grants = await api.get(apiPath(paths.grants), { signal }).catch(() => undefined);
        return { ...answer, grants };
      },
      (answer) => {
        clients = answer.clients;
        view = answer.grants;
        unavailable = !!clients.length && !view;
        if (view) waiting.asks = view.queue.length;
        read.land();
      },
      (message) => { view = undefined; read.fail(message); },
    );
  }

  onMount(() => void readClients());

  /** The groups that have a client, in the order of the page: a group with nobody in it is not drawn. */
  const groups = $derived.by(() => {
    const by: Record<Group, Out['StatusRow'][]> = { served: [], another: [], found: [] };
    for (const client of clients) by[groupOf(client)].push(client);
    return (['served', 'another', 'found'] as const)
      .map((id) => ({ id, clients: by[id] }))
      .filter((group) => group.clients.length > 0);
  });
</script>

<h1 tabindex="-1" bind:this={title}>{view?.access?t('six.who'):t(`nav.${section.id}`)}</h1>

<Failed title={t('assistants.failed.title')} message={read.failed} again={read.again} onGone={() => title?.focus()} />

{#if read.shown}
  {#if view?.access}
    <AssistantBoard {clients} {view} refresh={readClients} />
    <details>
      <summary>{t('batch.details')}</summary>
      {@render diagnostics()}
    </details>
  {:else}
    {#if unavailable}<p role="alert">{t('batch.failed')}</p>{/if}
    <p class="intro">{t('assistants.intro')}</p>
    {@render diagnostics()}
  {/if}
{/if}

{#snippet diagnostics()}
  {#if clients.length > 0}
    {#each groups as group (group.id)}
      <section class="group" aria-labelledby="assistants-{group.id}">
        <h2 id="assistants-{group.id}">{t(GROUP[group.id])}</h2>
        <ul>
          {#each group.clients as client (client.id)}
            <li class="client">
              <p class="name"><b dir="auto">{client.name}</b> <span class="id" lang="en">{client.id}</span></p>
              <dl class="facts">
                <div>
                  <dt>{t('assistants.state')}</dt>
                  <dd>{t(stateOf(client, group.id))}</dd>
                </div>
                {#if client.connected}
                  <div>
                    <dt>{t('assistants.identity')}</dt>
                    <dd>
                      {#if client.identity}<code dir="auto">{client.identity}</code>{:else}{t('assistants.identity.none')}{/if}
                    </dd>
                  </div>
                  {#if client.file}
                    <!-- where the entry is: in the server's words, in English — and the file itself -->
                    <div>
                      <dt>{t('assistants.where')}</dt>
                      <dd><span lang="en" dir="auto">{homeShort(client.how)}</span> <code dir="auto">{homeShort(client.file)}</code></dd>
                    </div>
                  {/if}
                {/if}
              </dl>
              {#if client.anonymous}
                <p class="apart">{t('assistants.anonymous')}</p>
              {/if}
              {#if client.binary_exists === false}
                <p class="apart">{t('assistants.binaryGone')} <code>engramma connect</code></p>
              {/if}
              {#if client.also_in.length > 0}
                <p class="apart">{t('assistants.hidden')}</p>
                <ul class="hidden">
                  {#each client.also_in as where, at (at)}
                    <li><code dir="auto">{homeShort(where)}</code></li>
                  {/each}
                </ul>
              {/if}
              {#if client.error}
                <!-- why the file cannot be read: the server's words, as they are -->
                <p class="apart" lang="en" dir="auto">{homeShort(client.error)}</p>
              {/if}
              <!-- the command to copy: the client's own to disconnect it, the one to connect them all otherwise -->
              <p class="command">
                <span class="label">{t(client.connected ? 'assistants.disconnect' : 'assistants.connect')}</span>
                <code>engramma {client.connected ? `disconnect ${client.id}` : `connect --client ${client.id}`}</code>
              </p>
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {:else if read.answered}
    <!-- until the first answer, nothing is said to be empty -->
    <div class="empty">
      <h2>{t('assistants.empty.title')}</h2>
      <p>{t('assistants.empty.body')}</p>
      <p><code>engramma connect</code></p>
    </div>
  {/if}
{/snippet}

<style>
  summary { cursor:pointer; color:var(--link); }
  .intro {
    margin: 0;
    max-width: 72ch;
    color: var(--muted);
    font-size: 13px;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .group h2 {
    margin: 0;
    font-size: 14px;
    font-weight: 650;
  }
  .group ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .client {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 5px;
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
  /* the id is the CLI's: on the server's side, and quieter */
  .id {
    margin-left: 6px;
    color: var(--muted);
    font-size: 12px;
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
  /* what a row carries apart: a line apart, under the facts — a border of what waits says "look here" */
  .apart {
    margin: 0;
    padding-left: 8px;
    border-left: 3px solid var(--waiting);
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  .hidden {
    list-style: none;
    margin: 0;
    padding-left: 11px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: 100%;
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
  /* the command to copy: the page's words, then the command in code */
  .command {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 8px;
    font-size: 13px;
  }
  .command .label {
    color: var(--muted);
    font-size: 12.5px;
  }
  .command code {
    padding: 2px 8px;
    border-radius: 7px;
    background: var(--paper-light);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
