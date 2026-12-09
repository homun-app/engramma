<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Reviewers of the root, READ-ONLY: those `reviewers.yaml`
      configures — whether the file is there, and each reviewer by its
      name and its kind, with a sentence on what each kind is. The API
      gives a name and a kind alone, and never the rest of a definition —
      no command, no argument, no address, no key (a command may hold the
      key of a service): so the page shows exactly that, and guesses
      nothing from a name. A reviewer called «demo» is not told to be one:
      the day the API says of a reviewer that it is a demo, the page will
      say it. A kind the page does not know is shown as it came, and gets
      no sentence. A file the engine cannot read is a failed read of the
      page — the alert, in `Settings.svelte`, which reads the reviewers
      and hands them here. The names come from the file of the person:
      they are text. -->

<script lang="ts">
  import type { components } from '../../api/schema';
  import { t, type Key } from '../../i18n';

  type Out = components['schemas'];

  interface Props {
    /** Whether the server serves this part: it is read, and drawn, only then. */
    served: boolean;
    /** The reviewers of the root — null until an answer is held. */
    reviewers: Out['ReviewersOut'] | null;
    /** Whether a good answer is held: the part is drawn then, and stays under an alert. */
    answered: boolean;
  }

  let { served, reviewers, answered }: Props = $props();

  /** What each kind of reviewer is, in a sentence — looked up among the page's own words, never among what an object inherits. */
  const KIND: Record<string, Key> = {
    command: 'settings.reviewers.command',
    openai: 'settings.reviewers.openai',
  };
  const said = (kind: string): Key | null => (Object.hasOwn(KIND, kind) ? KIND[kind]! : null);
</script>

{#if !served}
  <p class="muted">{t('settings.notServed')}</p>
{:else if answered && reviewers}
  <p class="muted">{t('settings.reviewers.readOnly')}</p>
  {#if !reviewers.file}
    <p>{t('settings.reviewers.noFile')}</p>
  {:else if reviewers.reviewers.length === 0}
    <p>{t('settings.reviewers.none')}</p>
  {:else}
    <ul class="reviewers">
      {#each reviewers.reviewers as reviewer (reviewer.name)}
        {@const kind = said(reviewer.kind)}
        <li>
          <p class="who">
            <b dir="auto">{reviewer.name}</b>
            <!-- the kind is the server's word: on its own side, in English -->
            <span class="kind" lang="en" dir="auto">{reviewer.kind}</span>
          </p>
          {#if kind !== null}
            <p class="said">{t(kind)}</p>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .reviewers {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .who {
    margin: 0;
    font-size: 13.5px;
    overflow-wrap: anywhere;
  }
  .kind {
    margin-left: 8px;
    color: var(--muted);
    font-size: 12.5px;
  }
  /* what a kind is: a sentence under the name, quieter */
  .said {
    margin: 1px 0 0;
    color: var(--muted);
    font-size: 12.5px;
    overflow-wrap: anywhere;
  }
</style>
