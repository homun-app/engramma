<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The tabs of the Decisions: their two pages — the queue of what waits,
      and the registry of what was decided —
      as one segmented control, the same on both. Every tab is a LINK: the
      two are two addresses, two steps of the history (`navigate`), never
      the tab of a reader — `role="tab"` is a panel of the page one is
      on, that its arrows move. The tab of the page in view is said by
      `aria-current="page"`, as the rail says the entry of a section: the
      rail has ONE entry for the two (`within`, in the registry), so this
      is where the person tells them apart and passes from one to the
      other. A reader hears the group by its name, and each tab by the
      name of its page. The component is handed where the page is — its
      section — and reads nothing else: a page is one of the two, or is
      within one. The look is the theme's (`.tabs`, in `theme.css`): the
      CSP of `serve` allows no style written from a page. -->

<script lang="ts">
  import { t, type Key } from '../i18n';
  import { navigate } from '../router.svelte';
  import type { PageProps } from '../sections';

  /** The two pages, in the order of the control: the section each is, its address, and the name of its page — its `h1` too. */
  const TABS = [
    { id: 'queue', route: '/queue', name: 'queue.title' },
    { id: 'decisions', route: '/decisions', name: 'nav.decisions' },
  ] as const satisfies readonly { id: string; route: string; name: Key }[];

  let { section }: { section: PageProps['section'] } = $props();

  /**
   * The tab in view: the page shown, when it is one of the two; else the
   * one a page within them is of. (The rail's entry is another thing:
   * the registry is within the entry of the Decisions there — the Queue
   * is that entry's own page.)
   */
  const inView = $derived(TABS.some((tab) => tab.id === section.id) ? section.id : section.within);
</script>

<nav class="tabs" aria-label={t('decisions.tabs')}>
  <ul>
    {#each TABS as tab (tab.id)}
      <li>
        <a href={tab.route} aria-current={inView === tab.id ? 'page' : undefined} onclick={navigate}
          >{t(tab.name)}</a
        >
      </li>
    {/each}
  </ul>
</nav>
