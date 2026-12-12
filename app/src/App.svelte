<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The frame of every screen: a side panel — the mark and the word of
     the brand on top, the way home, then one entry per section the
     server serves, named in words: the main entries — Home, Search,
     Decisions, Memory — stand under the mark with no heading of their
     own, and the other groups under the heading of theirs — and the
     page beside it. Where proposals or requests wait, their count
     stands after the name; where a version is out, a dot. The count and
     the dot say nothing themselves: the entry's NAME says what waits
     («Decisions, 3 proposals wait») — the pages that read them tell it
     (`waiting`), the side only listens. At the foot, the device the page
     speaks to, named for what it is: its name on the network — a
     person's name, often — only at the pointer; above it, the way to the
     docs — the page of homun.app about the section in view, in the
     language in use (`lib/docs`), opened in a tab of its own.
     An entry is in view — `aria-current="page"` — when the page shown is
     its own, or a page within its section: a note is of the Memory — the
     Notes —, and the Decisions — the registry of what was decided — are of
     the entry of the Decisions, whose own page is the Queue. The entry of
     the Search says its key (⌘K, or Ctrl+K off a Mac): the way there from
     anywhere, the box in the focus — for the eye in a key cap a reader
     does not hear, for a reader in `aria-keyshortcuts`. There is no other
     box to jump from: the entry is the way. The title of the tab names the
     page — and, when a page has something open (`opened`: a note), that
     first, cut where it is long.
     While the session loads only the skeleton is drawn; when it has
     expired the way in takes the place of everything; when the server
     does not answer, that page does; an address that is no page says
     so, with the way back — the shared block `.empty` of `theme.css`.
     Every link is `navigate`'s, from the router: a step in the history,
     never a reload. The first thing of the page is the way to skip the
     side. No style is written from here: the CSP of `serve` allows none
     — a class, or a variable of the theme. -->

<script lang="ts">
  import Badge from './components/Badge.svelte';
  import Expired from './components/Expired.svelte';
  import Icon from './components/Icon.svelte';
  import Mark from './components/Mark.svelte';
  import Unreachable from './components/Unreachable.svelte';
  import { lang, t, tCount } from './i18n';
  import { docsAddress } from './lib/docs';
  import { shortName } from './lib/graph';
  import { tick } from 'svelte';
  import { navigate, router, type Route } from './router.svelte';
  import { groupsOf, hasHeading, inTheMenu, inView, visibleSections, type Section } from './sections';
  import { opened } from './opened.svelte';
  import { session } from './session.svelte';
  import { waiting } from './waiting.svelte';

  /**
   * The rail, group by group, in the order of the registry: only what
   * the server serves.
   */
  const menu = $derived.by(() => {
    const shown = visibleSections(session.capabilities).filter(inTheMenu);
    return groupsOf(shown).map((group) => ({
      group,
      entries: shown.filter((section) => section.group === group),
    }));
  });

  const route = $derived(router.current);

  /** The page of the docs that explains the section in view, in the language in use: the overview where no section is. */
  const docs = $derived(docsAddress(route?.section.id ?? null, lang.current));
  /** The name of the section in view, for the name of the way to its docs: the brand where no section is. */
  const docsOf = $derived(route ? t(`nav.${route.section.id}`) : t('app.name'));

  /** The page of the route: in the template a capital letter is a component. */
  const Page = $derived(route?.section.component);

  /** How many proposals wait, for the count on the entry of the Decisions — whose own page is the Queue: none until a page read them, and none shown then. */
  const queueWaits = $derived(waiting.queue !== null && waiting.queue > 0 ? waiting.queue : null);
  /** How many requests wait, for the dot on the entry of the Grants: none until a page read them. */
  const asksWaits = $derived(waiting.asks !== null && waiting.asks > 0 ? waiting.asks : null);
  /** Whether a version is out, for the dot on the entry of Updates: not known until a page read the updates. */
  const updateOut = $derived(waiting.update === true);

  /**
   * What a reader hears for an entry: its name — and, where something
   * waits, what. The dot is hidden from a reader; the count could live
   * only in the entry's name.
   */
  function called(section: Section): string {
    const name = t(`nav.${section.id}`);
    if (section.id === 'queue' && queueWaits !== null) {
      return t('nav.queue.waiting', { name, count: tCount(queueWaits, 'queue.count') });
    }
    if (section.id === 'grants' && asksWaits !== null) {
      return t('nav.grants.waiting', { name, count: tCount(asksWaits, 'grants.asks.count') });
    }
    if (section.id === 'updates' && updateOut) return t('nav.updates.waiting', { name });
    return name;
  }

  /** How many wait on an entry, written beside its name — hidden from a reader, whose name of the entry says it already. */
  function countOf(section: Section): number | null {
    if (section.id === 'queue') return queueWaits;
    if (section.id === 'grants') return asksWaits;
    return null;
  }

  /** Whether something waits on an entry with no count: the dot sits on it. */
  function waits(section: Section): boolean {
    if (section.id === 'queue') return queueWaits !== null;
    if (section.id === 'grants') return asksWaits !== null;
    return section.id === 'updates' && updateOut;
  }

  /** How the page is named in the title of the tab: its section — and, when the page has something open, that first, cut where it is long. */
  function titleOf(page: Route): string {
    const section = t(`nav.${page.section.id}`);
    return opened.name === null ? section : t('app.title.withName', { name: shortName(opened.name), section });
  }

  /** On a Mac the key is Command; elsewhere Control. */
  const mac = /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);
  /** The key of the search, as a reader is told it (`aria-keyshortcuts`) and as the eye reads it on the entry. */
  const shortcut = mac ? 'Meta+K' : 'Control+K';
  const keys = mac ? '⌘K' : 'Ctrl K';

  /** To the search, its box in the focus, from ⌘K / Ctrl+K anywhere: the way every tool of its kind has it. */
  async function toSearch(): Promise<void> {
    if (router.path !== '/search') router.go('/search');
    await tick();
    document.querySelector<HTMLInputElement>('#main input[type="search"]')?.focus();
  }

  /** ⌘K — Ctrl+K off a Mac —: the search, from anywhere. */
  function jumped(event: KeyboardEvent): void {
    if (event.defaultPrevented || event.altKey || event.shiftKey) return;
    if (!(mac ? event.metaKey : event.ctrlKey) || event.key.toLowerCase() !== 'k') return;
    event.preventDefault();
    void toSearch();
  }

  /** The main of the frame: bound once it is in the document. */
  let main: HTMLElement | undefined = $state();

  // whether the screen of a server that does not answer took the frame's
  // place — no rune: nothing is drawn from it
  let replaced = false;

  /**
   * Back from that screen, the frame is new: whatever had the focus went
   * with it — the button the person pressed, first of all — and the main
   * takes the focus, as it does from the way to skip the rail. The load
   * in between shows the skeleton: the return is through `loading`.
   */
  $effect(() => {
    if (session.state === 'unreachable') replaced = true;
    if (session.state === 'ready' && replaced) {
      replaced = false;
      main?.focus();
    }
  });

  /** The title of the tab names the page that is shown — and what it has open —, in the language in use. */
  $effect(() => {
    const shown =
      session.state === 'expired'
        ? t('expired.title')
        : session.state === 'unreachable'
          ? t('unreachable.title')
          : route
            ? titleOf(route)
            : t('notFound.title');
    document.title = t('app.title', { section: shown });
  });
</script>

<svelte:window onkeydown={jumped} />

{#if session.state === 'expired'}
  <Expired />
{:else if session.state === 'unreachable'}
  <Unreachable />
{:else}
  <div class="app">
    <a class="skip sr-only" href="#main">{t('app.skip')}</a>
    <nav class="side" aria-label={t('nav.label')}>
      <a class="brand" href="/" aria-label={t('app.name')} onclick={navigate}>
        <Mark />
        <span class="word" aria-hidden="true">Engramma</span>
      </a>
      {#if session.state === 'loading'}
        <div class="ghost" aria-hidden="true"></div>
        <div class="ghost" aria-hidden="true"></div>
        <div class="ghost" aria-hidden="true"></div>
      {:else}
        {#each menu as { group, entries } (group)}
          {#if hasHeading(group)}
            <p class="heading" aria-hidden="true">{t(`nav.group.${group}`)}</p>
          {/if}
          <!-- a group with no heading — the main entries — stands a breath lower under the mark; every list is named for a reader -->
          <ul class="group" class:lead={!hasHeading(group)} aria-label={t(`nav.group.${group}`)}>
            {#each entries as section (section.id)}
              <li>
                <a
                  class="entry"
                  class:on={inView(route?.section ?? null, section)}
                  href={section.route}
                  aria-label={called(section)}
                  aria-current={inView(route?.section ?? null, section) ? 'page' : undefined}
                  aria-keyshortcuts={section.id === 'search' ? shortcut : undefined}
                  onclick={navigate}
                >
                  <Icon name={section.icon} />
                  <span class="name">{t(`nav.${section.id}`)}</span>
                  {#if section.id === 'search'}
                    <!-- the key of the search, for the eye alone: a reader has it from the attribute -->
                    <kbd aria-hidden="true">{keys}</kbd>
                  {:else if countOf(section) !== null}
                    <span class="count" aria-hidden="true">{countOf(section)}</span>
                  {:else if waits(section)}
                    <Badge />
                  {/if}
                </a>
              </li>
            {/each}
          </ul>
        {/each}
      {/if}
      <div class="foot">
        <!-- the way to the docs: the page of homun.app about the section in view, in another tab, closed to this one -->
        {#if session.state !== 'loading'}
          <a class="docs" href={docs} target="_blank" rel="noopener noreferrer" aria-label={t('nav.docs.label', { section: docsOf })}>
            {t('nav.docs')}<span class="out" aria-hidden="true">↗</span>
          </a>
        {/if}
        {#if session.capabilities}
          <span class="conn" title={session.capabilities.connection.label}>
            <span class="dot" aria-hidden="true"></span>{t('connection.thisDevice')}
          </span>
        {:else}
          <span class="conn ghost" aria-hidden="true"></span>
        {/if}
      </div>
    </nav>

    <main class="main" id="main" tabindex="-1" bind:this={main}>
      {#if session.state === 'loading'}
        <p class="sr-only" role="status">{t('app.loading')}</p>
        <div class="skeleton" aria-hidden="true">
          <div class="ghost line"></div>
          <div class="ghost sheet"></div>
        </div>
      {:else if route}
        <Page section={route.section} params={route.params} query={route.query} />
      {:else}
        <section class="empty flush">
          <h1>{t('notFound.title')}</h1>
          <p>{t('notFound.body', { path: router.path })}</p>
          <a href="/" onclick={navigate}>{t('notFound.home')}</a>
        </section>
      {/if}
    </main>
  </div>
{/if}

<style>
  .app {
    display: grid;
    grid-template-columns: 224px 1fr;
    min-height: 100vh;
    background: var(--bg);
    color: var(--ink);
  }

  /* the side: a panel of the theme a step off the page, its entries
     named in words, in their groups; nothing scrolls in it but itself */
  .side {
    position: sticky;
    top: 0;
    box-sizing: border-box;
    height: 100vh;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    padding: 10px 8px;
    background: var(--side-bg);
    border-right: 1px solid var(--line);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-bottom: 14px;
    padding: 6px 8px;
    border-radius: var(--radius);
    color: var(--ink);
    text-decoration: none;
  }
  .word {
    font-weight: 600;
    font-size: 14px;
    letter-spacing: -0.01em;
  }
  .brand:focus-visible,
  .entry:focus-visible,
  .docs:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }
  /* the first thing of the page: out of sight until the keyboard reaches it */
  .skip:focus {
    position: fixed;
    top: 12px;
    left: 12px;
    z-index: 2;
    width: auto;
    height: auto;
    margin: 0;
    padding: 8px 12px;
    overflow: visible;
    clip-path: none;
    white-space: normal;
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--link);
    border: 1px solid var(--line);
  }
  .heading {
    margin: 0;
    padding: 4px 10px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 500;
  }
  .group {
    list-style: none;
    margin: 0 0 14px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  /* the main entries stand under the mark with no heading between them: a breath more, where the heading was */
  .group.lead {
    margin-top: 6px;
  }
  .entry {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 30px;
    padding: 0 10px;
    border-radius: var(--radius);
    color: var(--side-fg);
    text-decoration: none;
    font-weight: 500;
  }
  .entry:hover {
    background: var(--side-hover);
    color: var(--side-bright);
  }
  .entry.on {
    background: var(--hover);
    color: var(--ink);
  }
  .entry.on :global(svg) {
    color: var(--blue);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    color: var(--link);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  /* the foot: the way to the docs, then the device the page speaks to —
     named for what it is, its name on the network only at the pointer */
  .foot {
    margin-top: auto;
    padding: 10px 10px 4px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .docs {
    color: var(--muted);
    font-size: 12px;
    text-decoration: none;
    border-radius: var(--radius);
  }
  .out {
    margin-left: 4px;
  }
  .docs:hover {
    color: var(--ink);
    text-decoration: underline;
  }
  .conn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 12px;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #4cb782;
    box-shadow: 0 0 0 3px color-mix(in srgb, #4cb782 22%, transparent);
  }

  /* the page: its title is the bar on top of it — a line of 44, a hairline under it, held there as the page scrolls */
  .main {
    min-width: 0;
    box-sizing: border-box;
    padding: 0 32px 40px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    outline: none;
  }

  .main > :global(h1:first-child) {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    height: 44px;
    margin: 0 -32px 4px;
    padding: 0 32px;
    border-bottom: 1px solid var(--line);
    background: var(--bg);
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: 0;
  }
  .skeleton {
    padding-top: 22px;
  }

  /* the skeleton */
  .ghost {
    height: 30px;
    margin: 2px 0;
    border-radius: var(--radius);
    background: var(--hover);
  }
  .conn.ghost {
    width: 110px;
    height: 14px;
  }
  .skeleton {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ghost.line {
    width: 180px;
    height: 22px;
  }
  .ghost.sheet {
    height: 240px;
    border-radius: var(--radius-lg);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  /* narrow: the side keeps its signs, its words go */
  @media (max-width: 760px) {
    .app {
      grid-template-columns: 56px 1fr;
    }
    .word,
    .heading,
    .name,
    .count,
    .foot {
      display: none;
    }
    .entry,
    .brand {
      justify-content: center;
      padding: 0;
    }
    .main {
      padding: 0 16px 24px;
    }
    .main > :global(h1:first-child) {
      margin: 0 -16px 4px;
      padding: 0 16px;
    }
    /* the key of the search goes with the words: the entry keeps its sign */
    .entry kbd {
      display: none;
    }
  }
</style>
