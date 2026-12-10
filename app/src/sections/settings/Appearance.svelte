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
  <div class="field">
    <label for="settings-language">{t('settings.language')}</label>
    <select id="settings-language" value={chosen} onchange={(event) => language(event.currentTarget.value)}>
      <option value="system">{t('settings.language.system')}</option>
      <option value="en">{t('settings.language.en')}</option>
      <option value="it">{t('settings.language.it')}</option>
    </select>
  </div>
  <div class="field">
    <label for="settings-theme">{t('settings.theme')}</label>
    <select id="settings-theme" value={theme.current} onchange={(event) => wear(event.currentTarget.value)}>
      <option value="system">{t('settings.theme.system')}</option>
      <option value="light">{t('settings.theme.light')}</option>
      <option value="dark">{t('settings.theme.dark')}</option>
    </select>
  </div>
</div>

<style>
  /* the two choices side by side */
  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 14px;
  }
</style>
