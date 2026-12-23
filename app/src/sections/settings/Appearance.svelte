<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The Appearance: the language and the theme, each chosen among the
      system's and its own. The LANGUAGE is the store of the i18n
      (`i18n/lang.svelte.ts`): what is kept says whether it was chosen,
      and «system» follows it again and forgets the choice — the document
      says the language in use already. The THEME is the store of the
      frame (`theme.svelte.ts`): the choice is worn at once as
      `data-theme` on <html>, and kept in `localStorage`; «system» takes
      the attribute away, and the stylesheet reads the system's
      preference. Nothing is read from the server, and nothing is written:
      the part is there whatever the server serves. A part of Impostazioni
      (`sections/Settings.svelte`). -->

<script lang="ts">
  import { followSystem, keptLang, setLang, t } from '../../i18n';
  import { graph, reduceGraph } from '../../lib/still.svelte';
  import { setTheme, theme } from '../../theme.svelte';

  /** What is chosen for the language: the system's, or one kept — read when the part comes, and written by each choice. */
  let chosen = $state<string>(keptLang() ?? 'system');

  /** Choose the language: a language is set and kept; the system is followed again, and the choice kept is forgotten. */
  function language(value: string): void {
    const kept = value === 'en' || value === 'it' ? value : null;
    if (kept === null) followSystem();
    else setLang(kept);
    chosen = kept ?? 'system';
  }

  /** Choose the theme: a word the select did not give is the system's. */
  function wear(value: string): void {
    setTheme(value === 'light' || value === 'dark' ? value : 'system');
  }
</script>

<div class="choices">
  {#each ['theme','language'] as key (key)}
    <div class="setting">
      <strong>{t(key==='theme'?'settings.theme':'settings.language')}</strong>
      <div class="segment" role="group" aria-label={t(key==='theme'?'settings.theme':'settings.language')}>
        {#if key==='theme'}
          {#each ['system','light','dark'] as value (value)}
            <button aria-pressed={theme.current===value} onclick={()=>wear(value)}>{t(value==='system'?'settings.theme.system':value==='light'?'settings.theme.light':'settings.theme.dark')}</button>
          {/each}
        {:else}
          {#each ['system','it','en'] as value (value)}
            <button aria-pressed={chosen===value} onclick={()=>language(value)}>{t(value==='system'?'settings.language.system':value==='it'?'settings.language.it':'settings.language.en')}</button>
          {/each}
        {/if}
      </div>
    </div>
  {/each}

  <div class="motion">
    <strong>{t('six.motion')}</strong>
    <div class="segment" role="group" aria-label={t('six.motion')}>
      <button aria-pressed={!graph.reduced} onclick={()=>reduceGraph(false)}>{t('settings.theme.system')}</button>
      <button aria-pressed={graph.reduced} onclick={()=>reduceGraph(true)}>{t('six.reduce')}</button>
    </div>
  </div>
  <div class="field compact">
    <label for="settings-language">{t('settings.language')}</label>
    <select id="settings-language" value={chosen} onchange={(event) => language(event.currentTarget.value)}>
      <option value="system">{t('settings.language.system')}</option>
      <option value="en">{t('settings.language.en')}</option>
      <option value="it">{t('settings.language.it')}</option>
    </select>
  </div>
  <div class="field compact">
    <label for="settings-theme">{t('settings.theme')}</label>
    <select id="settings-theme" value={theme.current} onchange={(event) => wear(event.currentTarget.value)}>
      <option value="system">{t('settings.theme.system')}</option>
      <option value="light">{t('settings.theme.light')}</option>
      <option value="dark">{t('settings.theme.dark')}</option>
    </select>
  </div>
</div>

<style>
  .motion{border-top:1px solid var(--line)}
  .motion,.setting{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;padding:12px 0}
  .setting+.setting{border-top:1px solid var(--line)}
  .compact{display:none}
  @media(max-width:480px){.setting{display:none}.compact{display:grid;gap:6px;margin:10px 0}}
</style>
