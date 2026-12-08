<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The page of a section that is not built yet: its name, and a line
     that says so. Every section of the registry points here until its own
     component arrives — the component reads which section it is from the
     router, as every page will. -->

<script lang="ts">
  import { t } from '../i18n';
  import { router } from '../router.svelte';

  const section = $derived(router.current?.section);
</script>

{#if section}
  <h1>{t(`nav.${section.id}`)}</h1>
  <p>{t('placeholder.body', { name: t(`nav.${section.id}`) })}</p>
{/if}
