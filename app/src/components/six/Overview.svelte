<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { api } from '../../api/client';
  import { apiPath, paths } from '../../api/paths';
  import { t, tCount } from '../../i18n';
  import { navigate } from '../../router.svelte';
  import { session } from '../../session.svelte';
  import { waiting } from '../../waiting.svelte';
  import { assistantRow } from '../../lib/assistantAccess';

  const cap = $derived(session.capabilities);
  let models = $state<number | null>();
  let linked = $state<number | null>();
  let issues = $state<string[]>([]);
  let failed = $state(false);
  $effect(() => {
    const controller = new AbortController();
    const options = {signal: controller.signal, unreachable: false};
    if (cap?.sections.includes('settings')) {
      void api.get(apiPath(paths.models), options).then(out => {
        models = out.models.filter(m => m.downloaded).length;
      }).catch(() => models = null);
    }
    if (cap?.sections.includes('grants')) {
      const clients = api.get(apiPath(paths.assistants), options);
      const grants = api.get(apiPath(paths.grants), options);
      void clients.then(out => {
        linked = out.clients.filter(c => c.connected && c.root === 'served').length;
      }).catch(() => linked = null);
      void grants.then(out => {
        if (!controller.signal.aborted) waiting.asks = out.queue.length;
      }).catch(() => failed = true);
      void Promise.all([clients, grants]).then(([out, view]) => {
        issues = out.clients.filter(c => ['problem','settings','restart','pending'].includes(assistantRow(c,view).state)).map(c => c.name);
      }).catch(() => failed = true);
    }
    return () => controller.abort();
  });
</script>

<p>{t('six.todoIntro')}</p>
<div class="summary">
  {#if cap?.sections.includes('settings')}
    <a href="/settings?tab=health" onclick={navigate}>{t('six.cells')}
      <b>{t('six.exposed',{n:1+(cap.sections.includes('documents')?cap.documents_cells.length:0)})}</b></a>
    <a href="/settings?tab=health" onclick={navigate}>{t('nav.search')}
      <b>{models===undefined?'…':models===null?t('six.unexpected'):t('six.available',{n:models})}</b></a>
  {/if}
  {#if cap?.sections.includes('grants')}
    <a href="/assistants" onclick={navigate}>{t('nav.assistants')}
      <b>{linked===undefined?'…':linked===null?t('six.unexpected'):t('six.linked',{n:linked})}</b></a>
  {/if}
</div>
{#if issues.length}
  <h2>{t('six.check')}</h2>
  {#each issues as name,i (i)}
    <a href="/assistants" onclick={navigate}><strong>{name}</strong>{t('six.who')} →</a>
  {/each}
{/if}
{#if cap?.sections.includes('grants')}
  <a href="/grants" onclick={navigate}><strong>{t('nav.grants')}</strong>
    {failed?t('six.unexpected'):waiting.asks==null?'…':tCount(waiting.asks,'grants.asks.count')} →</a>
{/if}
<style>
  p{margin:-8px 0 2px;color:var(--muted);font-size:15px}
  .summary{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,185px),1fr));gap:10px}
  a{padding:14px 16px;border:1px solid var(--line);border-radius:16px;background:var(--surface);display:flex;flex-wrap:wrap;justify-content:space-between;gap:6px;color:var(--link);text-decoration:none}
  .summary a{display:grid;color:var(--muted);font-size:13px}
  strong{color:var(--ink)}
  a:hover{border-color:var(--link)}
  b{font-weight:550;font-size:14px}
  b:before{content:'';display:inline-block;width:7px;height:7px;background:var(--blue);border-radius:50%;margin-right:7px}
  h2{margin:8px 0 0;text-transform:uppercase;letter-spacing:.1em;color:var(--muted);font-size:12px}
</style>
