<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import Indexing from './components/six/Indexing.svelte';
  import Badge from './components/Badge.svelte';
  import Expired from './components/Expired.svelte';
  import Icon from './components/Icon.svelte';
  import Add from './components/six/Add.svelte';
  import SearchBox from './components/SearchBox.svelte';
  import { address } from './lib/address';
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
  const id = $derived(route?.section.id);
  const management = $derived(!!id && ['queue','decisions','settings','assistants','grants','devices','updates'].includes(id));
  const health = $derived(id==='settings' && router.query.tab==='health');
  const current = $derived(id==='decisions'?'queue':id==='grants'?'assistants':id==='devices'||id==='updates'?'settings':id);


  let directory = $state<HTMLDetailsElement>();
  let memoryPath = '/';
  let lastQuery = $state('');
  $effect(() => {
    const currentPath = router.path + router.search;
    if (directory) directory.open = false;
    if (id && !management) memoryPath = currentPath;
    if (id==='search' || id==='home') lastQuery = router.query.q ?? '';
  });
  $effect(() => {
    void router.path;
    void router.query.tab;
    if (document.scrollingElement) document.scrollingElement.scrollTop = 0;
  });
  function toggleMenu(){
    if (management) {
      router.go(memoryPath);
      return;
    }
    const first = menu.flatMap(group => group.entries).find(item =>
      ['queue','assistants','settings','devices','updates'].includes(item.id));
    if (first) router.go(first.id==='queue'?'/queue?tab=overview':first.id==='settings'?'/settings?tab=preferences':first.route);
    else if (directory) directory.open = true;
  }
  function away(e:PointerEvent) {
    if (directory?.open && e.target instanceof Node && !directory.contains(e.target)) directory.open=false;
  }
  function search(question:string) {router.go(question ? address('/search',{q:question}) : '/search');}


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
    if (document.querySelector('dialog[open]')) return;
    if (event.key === 'Escape' && directory?.open) {
      directory.open=false;
      directory.querySelector('summary')?.focus();
      return;
    }
    if(event.key==='/' && !event.metaKey && !event.ctrlKey && !event.altKey && !(event.target instanceof Element && event.target.closest('input,textarea,select,[contenteditable]'))) {
      event.preventDefault();
      document.querySelector<HTMLInputElement>('.ask input')?.focus(); return;
    }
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

<svelte:window onkeydown={jumped} onpointerdown={away} />

{#if session.state === 'expired'}
  <Expired />
{:else if session.state === 'unreachable'}
  <Unreachable />
{:else}
  <div class="app" class:management>
    <a class="skip sr-only" href="#main">{t('app.skip')}</a>
    <header class="topbar">
      <a class="brand" href="/" aria-label={t('app.name')} onclick={navigate}>
        <span class="lockup" aria-hidden="true"></span>
      </a>
      {#if session.state === 'ready'}
        {#if id !== 'search' && id !== 'home' && id !== 'notes' && session.capabilities?.sections.includes('memory')}
          <SearchBox value={lastQuery} onAsk={search}/>
        {/if}
        <div class="tools">
          <Add/>
          <button class="manage" aria-pressed={management} aria-controls="sections" aria-label={t('six.manage')} onclick={toggleMenu}>
            <Icon name="settings" size="sm"/><span>{t('six.manage')}</span>
            {#if queueWaits || asksWaits}<b>{(queueWaits??0)+(asksWaits??0)}</b>{/if}
          </button>
        </div>
      {/if}
    </header>
    <details class="directory" bind:this={directory}>
      <summary aria-label={t('six.library')} title={t('six.library')}>•••</summary>
      <nav aria-label={t('nav.label')}>
      <a class="brand" href="/" onclick={navigate} aria-label={t('app.name')}><span class="lockup"></span></a>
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
                  onclick={(e)=>{if(directory) directory.open=false;navigate(e);}}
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
    </details>
    {#if route && session.state === 'ready'}
      <div class="trail">
        {#if id !== 'home'}<button aria-label={t('six.back')} onclick={()=>{if (history.state?.engramma) history.back(); else router.go('/');}}>←</button>{/if}
        <span>{t('six.you')}</span>
        {#if management}
          <a href={session.capabilities?.sections.includes('memory')?'/queue?tab=overview':route.section.route} onclick={navigate}>{t('six.manage')}</a>
          {#if id==='devices'||id==='updates'||id==='grants'||id==='decisions'}<span>›</span><strong>{docsOf}</strong>{/if}
        {:else}
        {#if lastQuery && (id==='note'||id==='document')}
          <a class="from-search" href={address('/search',{q:lastQuery})} onclick={navigate}>{t('nav.search')} «{lastQuery}»</a>
        {:else}
          <a href="/" onclick={navigate}>{t('six.home')}</a>
        {/if}
        {#if id !== 'home'}<span>›</span><strong>{id==='search' && router.query.q ? docsOf+' «'+router.query.q+'»' : opened.name || docsOf}</strong>{/if}
        {/if}
        {#if id==='home'||id==='search'}<Indexing />{/if}
        {#if id === 'home'}<small>{t('six.graphHint')}</small>{:else if id === 'search' && route.query.q}<small>{t('six.searchHint')}</small>{/if}
      </div>
    {/if}
    <div class="side" id="sections">
      {#if session.state === 'ready'}
        <div class="shortcuts">

          {#each menu.flatMap(m=>m.entries) as item (item.id)}
            {#if item.id === 'queue' || item.id === 'assistants' || item.id === 'settings'}
              {#if item.id === 'settings'}
                <button class:on={health} aria-current={health?'page':undefined} onclick={()=>router.go('/settings?tab=health')}> {t('six.health')}<small>{t('six.healthHint')}</small></button>
              {/if}
              <button class:on={current===item.id && !health} aria-current={current===item.id && !health?'page':undefined} onclick={()=>router.go(item.route+(item.id==='settings'?'?tab=preferences':item.id==='queue'?'?tab=overview':''))}>
                {t(item.id==='queue'?'six.todo':item.id==='assistants'?'six.who':'six.preferences')}
                {#if item.id==='queue' && queueWaits}<b>{queueWaits}</b>{/if}
                {#if item.id==='assistants' && asksWaits}<b>{asksWaits}</b>{/if}
                <small>{t(item.id==='queue'?'six.todoHint':item.id==='assistants'?'six.whoHint':'six.preferencesHint')}</small>
              </button>
            {/if}
          {/each}
        </div>
      {/if}
    </div>

    <main class="main" class:wide={id==='home'||id==='search'||id==='note'||id==='notes'||id==='documents'} id="main" tabindex="-1" bind:this={main}>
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
    --bar: 74px; --trail: 42px;
    min-height: 100vh;
    background: var(--bg);
    color: var(--ink);
  }

  .side{display:none}
  .directory{position:absolute;right:16px;top:calc(var(--bar) + 5px);z-index:10}
  .directory summary{cursor:pointer;list-style:none;padding:4px 10px;border-radius:20px;letter-spacing:2px;color:var(--muted)}
  .directory summary:hover,.directory[open] summary{background:var(--accent-soft)}
  .directory nav{position:absolute;right:0;top:100%;width:min(380px,92vw);max-height:calc(95dvh - var(--bar) - var(--trail));overflow:auto;background:var(--surface);border:1px solid var(--line);border-radius:18px;padding:14px;box-shadow:0 12px 40px #13244524;box-sizing:border-box}
  .directory .brand{display:none}
  .directory summary::-webkit-details-marker{display:none}
  .directory .group{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:4px}
  .directory .foot{margin-top:12px}
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    margin-bottom: 0;
    padding: 6px 8px;
    border-radius: var(--radius);
    color: var(--ink);
    text-decoration: none;
  }
  .trail strong {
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

  .topbar,.tools,.manage,.trail {display:flex;align-items:center;gap:12px}
  .topbar{height:var(--bar);padding:0 20px;position:sticky;top:0;z-index:11;background:var(--surface);border-bottom:1px solid var(--line);box-sizing:border-box;justify-content:space-between}
  .lockup{display:block;width:clamp(112px,14vw,176px);aspect-ratio:1908/298;background:url('/engramma-lockup-light.svg') center/contain no-repeat}
  :global(html[data-theme=dark]) .lockup{background-image:url('/engramma-lockup-dark.svg')}
  @media(prefers-color-scheme:dark){:global(html:not([data-theme=light])) .lockup{background-image:url('/engramma-lockup-dark.svg')}}
  .manage,.trail button{background:transparent;color:var(--muted);font:inherit;border:0;cursor:pointer;gap:6px;padding:8px;font-weight:600}
  .manage b{background:#664ada;color:white;border-radius:20px;padding:0 6px}
  .manage:hover,.manage[aria-pressed=true]{background:var(--accent-soft);border-radius:18px}

  .trail{height:var(--trail);background:var(--surface);border-bottom:1px solid var(--line);padding:0 24px;color:var(--muted);font-size:13px;gap:9px;box-sizing:border-box}
  .trail a{border-radius:14px;padding:3px 10px;text-decoration:none;background:var(--accent-soft);font-weight:600;color:var(--link)}
  .trail small{margin-left:auto;font-size:12px}
  .trail:has(:global(.indicator)) small{display:none}
  @media(max-width:720px){.trail:has(:global(.indicator))>span,.trail:has(:global(.indicator))>strong{display:none}}
  .main{display:flex;flex-direction:column;gap:16px;box-sizing:border-box;max-width:1180px;padding:30px 4vw;margin:auto;min-width:0;outline:none}
  .main.wide{max-width:none;padding:0;gap:0}
  .main :global(h1){margin:0;font-size:27px;font-weight:650;letter-spacing:-.7px}
  .wide > :global(h1){position:absolute;clip-path:inset(50%);width:1px;height:1px;overflow:hidden}
  .trail{padding-right:70px}
  .trail .from-search{max-width:28vw;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .trail strong{min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .trail a,.trail span{flex-shrink:0}
  .management{background:var(--panel)}
  .management .side{display:block}
  .shortcuts{display:grid;gap:4px}
  .shortcuts button{font:inherit;text-align:left;background:transparent;color:inherit;border:none;border-radius:16px;padding:10px 12px;cursor:pointer;font-weight:650}
  .shortcuts small{display:block;font-size:12.5px;font-weight:450;color:var(--muted);margin-top:2px}
  .shortcuts b{float:right;background:#6747ce;color:white;border-radius:16px;padding:1px 6px}
  .shortcuts button:hover,.shortcuts button.on{background:var(--accent-soft)}
  .management .manage{background:var(--ink);color:var(--surface);border-radius:22px;padding-inline:14px}
  .management .main{width:min(100%,806px);padding:32px 20px;gap:18px}
  .management .main :global(h1){font-size:clamp(24px,2.25vw,32px);line-height:1.16;letter-spacing:-.04em}
  @media(min-width:1000px){
    .management .side{position:fixed;left:max(20px,50% - 514px);top:calc(var(--bar) + var(--trail) + 32px);width:230px}
    .management .main{margin-left:max(262px,50% - 272px);width:min(806px,100% - 262px)}
  }
  @media(max-width:999px){
    .shortcuts{grid-template-columns:repeat(2,minmax(0,1fr));max-width:766px;margin:12px auto 0;padding:0 12px}
    .shortcuts button{padding:9px;font-size:13px}
    .management .main{padding:20px 14px}
  }
  @media(max-width:560px){.shortcuts small{display:none}}
  @media(max-width:980px){.manage span,.trail small{display:none}.topbar{padding:0 8px}.tools{gap:4px}}
  @media(max-width:720px){.app{--bar:108px;--trail:36px}.topbar{align-items:flex-start;padding-top:8px}.trail{padding:0 60px 0 10px}.lockup{width:132px}}
</style>
