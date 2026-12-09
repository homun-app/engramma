<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The frame of every screen, from the mockup «Costellazione»: a narrow
     rail of signs — the mark of the brand on top, the way home, then one
     entry per section the server serves, in its group, the orange dot
     where something waits — and the page under a bar that names the
     connection. An entry carries its name to the pointer (a label that
     shows on hover and on focus) and to a reader (its accessible name)
     — and the label closes at the click: the entry survives the
     navigation, and a label that stayed would cover the text of the page
     that came.
     An entry is in view — `aria-current="page"`, and the blue of the
     brand — when the page shown is its own, or a page within its
     section: a note is of Notes. The orange dot sits on the entry of the
     Queue when proposals wait, on the entry of the Grants when a request
     waits, on the entry of Updates when a version is out — and says
     nothing itself: the entry's NAME
     says what waits («Queue, 3 proposals wait», «Grants, 1 request
      waits», «Updates, a version is out») — the pages that read them
     tell it (`waiting`), the rail only listens. The title of the tab names
     the page — and, when a page has something open (`opened`: a note),
     that first, cut where it is long: «Gaia lives in Milan · Note».
     While the session loads only the skeleton is drawn; when it has
     expired the way in takes the place of everything; when the server
     does not answer, that page does; an address that is
     no page says so, with the way back — the shared block `.empty` of
     `theme.css`, flush with the page under its own title.
     The page is handed where it is — its section, the parameters of its
     route, the query of its address — and every link is `navigate`'s,
     from the router: a step in the history, never a reload. The first
     thing of the page is the way to skip the rail, and the title of the
     tab names the page.
     No style is written from here: the CSP of `serve` allows none — a
     class, or a variable of the theme. -->

<script lang="ts">
  import Badge from './components/Badge.svelte';
  import Expired from './components/Expired.svelte';
  import Icon from './components/Icon.svelte';
  import Mark from './components/Mark.svelte';
  import Unreachable from './components/Unreachable.svelte';
  import { t, tCount } from './i18n';
  import { shortName } from './lib/graph';
  import { navigate, router, type Route } from './router.svelte';
  import { groupsOf, inTheMenu, inView, visibleSections, type Section } from './sections';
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

  /** The page of the route: in the template a capital letter is a component. */
  const Page = $derived(route?.section.component);

  /** How many proposals wait, for the dot on the entry of the Queue: none until a page read them, and none shown then. */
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

  /** Whether something waits on an entry: the orange dot sits on it. */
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

  /** The main of the frame: bound once it is in the document. */
  let main: HTMLElement | undefined = $state();

  /**
   * The entry whose label a click dismissed: it stays off until the
   * pointer comes back or the focus leaves it.
   */
  let quiet = $state<string | null>(null);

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

{#if session.state === 'expired'}
  <Expired />
{:else if session.state === 'unreachable'}
  <Unreachable />
{:else}
  <div class="app">
    <a class="skip sr-only" href="#main">{t('app.skip')}</a>
    <nav class="side" aria-label={t('nav.label')}>
      <a class="brand" href="/" aria-label={t('app.name')} onclick={navigate}><Mark /></a>
      {#if session.state === 'loading'}
        <div class="ghost" aria-hidden="true"></div>
        <div class="ghost" aria-hidden="true"></div>
        <div class="ghost" aria-hidden="true"></div>
      {:else}
        {#each menu as { group, entries } (group)}
          <ul class="group" aria-label={t(`nav.group.${group}`)}>
            {#each entries as section (section.id)}
              <li>
                <a
                  class="ico"
                  class:on={inView(route?.section ?? null, section)}
                  class:quiet={quiet === section.id}
                  href={section.route}
                  data-name={t(`nav.${section.id}`)}
                  aria-label={called(section)}
                  aria-current={inView(route?.section ?? null, section) ? 'page' : undefined}
                  onclick={(event) => {
                    quiet = section.id;
                    navigate(event);
                  }}
                  onpointerleave={() => (quiet = null)}
                  onblur={() => (quiet = null)}
                >
                  <Icon name={section.icon} />
                  {#if waits(section)}
                    <Badge />
                  {/if}
                </a>
              </li>
            {/each}
          </ul>
        {/each}
      {/if}
    </nav>

    <main class="main" id="main" tabindex="-1" bind:this={main}>
      <header class="top">
        {#if session.capabilities}
          <span class="conn" title={t('connection.thisDevice')}>
            <span class="dot" aria-hidden="true"></span>{session.capabilities.connection.label}
          </span>
        {:else}
          <span class="conn ghost" aria-hidden="true"></span>
        {/if}
      </header>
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
    grid-template-columns: 64px 1fr;
    min-height: 100vh;
    background: var(--bg);
    color: var(--ink);
  }

  /* the rail: in front of the page, so the name of an entry is never
     covered; nothing scrolls in it — a scroll would clip that name */
  .side {
    position: sticky;
    top: 0;
    z-index: 1;
    box-sizing: border-box;
    height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 14px 0;
    background: var(--side-bg);
  }
  .brand {
    display: block;
    margin-bottom: 8px;
    line-height: 0;
    border-radius: 7px;
  }
  .brand:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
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
    border-radius: 8px;
    background: var(--surface);
    color: var(--link);
    border: 1px solid var(--line);
  }
  .group {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }
  .group + .group {
    margin-top: 6px;
    padding-top: 14px;
    border-top: 1px solid var(--side-line);
  }
  .ico {
    position: relative;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    color: var(--side-fg);
    text-decoration: none;
  }
  .ico:hover {
    background: var(--side-hover);
    color: var(--side-bright);
  }
  .ico.on {
    background: var(--blue);
    color: var(--on-blue);
  }
  .ico:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
  }
  /* the name at the pointer — and to the keyboard: a label out of the rail,
     out of the way of readers (hidden, the entry is named already) */
  .ico::after {
    content: attr(data-name);
    position: absolute;
    left: calc(100% + 10px);
    top: 50%;
    translate: 0 -50%;
    padding: 4px 8px;
    border-radius: 6px;
    background: var(--ink);
    color: var(--bg);
    font-size: 11.5px;
    white-space: nowrap;
    visibility: hidden;
    opacity: 0;
    transition: opacity 0.12s;
    /* the label is no target: the hover ends as soon as the pointer
       leaves the icon — never when it reaches the label */
    pointer-events: none;
  }
  .ico:hover::after,
  .ico:focus-visible::after {
    visibility: visible;
    opacity: 1;
  }
  /* a click closed it: it stays closed until the pointer comes back or
     the focus leaves the entry */
  .ico.quiet::after {
    visibility: hidden;
    opacity: 0;
  }

  /* the page, under the bar of the connection */
  .main {
    min-width: 0;
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .top {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    min-height: 26px;
  }
  .conn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    padding: 4px 10px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ink);
  }

  /* the skeleton */
  .ghost {
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: var(--side-line);
  }
  .conn.ghost {
    width: 110px;
    height: 24px;
    border-radius: 20px;
    background: var(--line);
  }
  .skeleton {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ghost.line {
    width: 180px;
    height: 22px;
    border-radius: 7px;
    background: var(--line);
  }
  .ghost.sheet {
    height: 240px;
    border-radius: 14px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
</style>
