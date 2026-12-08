<!-- SPDX-License-Identifier: Apache-2.0 -->

<!-- The page of a section that is not built yet: its name, and a line
     that says so. Every section of the registry points here until its own
     component arrives. Like every page, it is handed where it is — the
     frame gives it its section — and imports neither the router nor the
     registry to know that. -->

<script lang="ts">
  import { t } from '../i18n';
  import type { Section } from '../sections';

  let { section }: { section: Section } = $props();
</script>

<h1>{t(`nav.${section.id}`)}</h1>
<p>{t('placeholder.body', { name: t(`nav.${section.id}`) })}</p>
