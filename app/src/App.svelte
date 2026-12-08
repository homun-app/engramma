<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The frame of every screen, from the mockup «Costellazione»: a narrow
     rail of signs — the mark of the brand on top, then one entry per
     section the server serves, in its group, the orange dot where
     something waits — and the page under a bar that names the
     connection. An entry carries its name to the pointer (a label that
     shows on hover and on focus) and to a reader (its accessible name).
     While the session loads only the skeleton is drawn; when it has
     expired the way in takes the place of everything; an address that is
     no page says so, with the way back. No style is written from here:
     the CSP of `serve` allows none — a class, or a variable of the
     theme. -->

<script lang="ts">
  import Badge from './components/Badge.svelte';
  import Expired from './components/Expired.svelte';
  import Icon from './components/Icon.svelte';
  import Mark from './components/Mark.svelte';
  import { t } from './i18n';
  import { router } from './router.svelte';
  import { groupsOf, inTheMenu, visibleSections } from './sections';
  import { session } from './session.svelte';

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

  /**
   * A link inside the app is a step in the history, no reload — unless
   * the pointer asks for a tab of its own.
   */
  function follow(event: MouseEvent): void {
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) {
      return;
    }
    event.preventDefault();
    const link = event.currentTarget;
    if (link instanceof HTMLAnchorElement) router.go(link.getAttribute('href') ?? '/');
  }
</script>

{#if session.state === 'expired'}
  <Expired />
{:else}
  <div class="app">
    <nav class="side" aria-label={t('nav.label')}>
      <div class="brand"><Mark /></div>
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
                  class:on={route?.section === section}
                  href={section.route}
                  data-name={t(`nav.${section.id}`)}
                  aria-label={t(`nav.${section.id}`)}
                  aria-current={route?.section === section ? 'page' : undefined}
                  onclick={follow}
                >
                  <Icon name={section.icon} />
                  {#if section.badge}<Badge label={t(section.badge)} />{/if}
                </a>
              </li>
            {/each}
          </ul>
        {/each}
      {/if}
    </nav>

    <main class="main">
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
        <p class="status" role="status">{t('app.loading')}</p>
        <div class="skeleton" aria-hidden="true">
          <div class="ghost line"></div>
          <div class="ghost sheet"></div>
        </div>
      {:else if Page}
        <Page />
      {:else}
        <section class="missing">
          <h1>{t('notFound.title')}</h1>
          <p>{t('notFound.body', { path: router.path })}</p>
          <a href="/" onclick={follow}>{t('notFound.home')}</a>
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
    margin-bottom: 8px;
    line-height: 0;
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
  }
  .ico:hover::after,
  .ico:focus-visible::after {
    visibility: visible;
    opacity: 1;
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

  /* read, not seen: the page is busy */
  .status {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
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

  /* an address that is no page */
  .missing {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
  }
  .missing p {
    margin: 0;
    color: var(--muted);
  }
  .missing a {
    color: var(--blue);
  }
</style>
