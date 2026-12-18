<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../i18n';
  import { remaining, type Copy } from '../lib/folderVersions';
  let {copy}: {copy: Copy} = $props();
  const names = $derived(remaining(copy));
</script>
<strong class:live={names.length > 0}>{t(names.length ? 'folders.updatable' : 'folders.retained')}</strong>
<small>{names.length ? t('folders.from', {names: names.join(', ')}) : t('folders.stopped')}</small>
<style>
  .live {color:var(--link)}
  small {display:block;color:var(--muted);font-size:12px;margin-top:3px}
</style>
