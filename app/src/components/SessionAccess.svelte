<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import type { components } from '../api/schema';
  import { t, momentInWords, type Key } from '../i18n';
  type Out = components['schemas'];
  let { agent, checked }: { agent: Out['AgentAccess']; checked: number } = $props();

  const active = $derived(agent.saved.filter(s => s.state === 'current' || s.state === 'implicit'));
  const shared = $derived(active.length > 1);
  const mismatch = $derived(active.length > 0 && agent.sessions.some(s => !s.matches_saved));
  const limitations = $derived(agent.sessions.some(s => s.wildcard_create || s.available.some(c =>
    c.limits.some(l => ['off','unknown','spent','blocked','noDirect','noSource','noProposals'].includes(l)))));
  const warnings = $derived([
    ...(shared ? [t('access.shared')] : []),
    ...(mismatch ? [t('access.changed')] : []),
    ...(agent.saved.some(s => s.state === 'obsolete') ? [t('access.obsolete')] : []),
    ...(agent.saved.some(s => s.state === 'other') ? [t('access.other')] : []),
    ...(agent.unverified ? [t('access.invalid')] : []),
    ...(!agent.saved.length || agent.saved.some(s => s.state === 'unknown') ? [t('access.missing')] : []),
    ...(!agent.sessions.length ? [t('access.absent')] : []),
    ...(limitations ? [t('access.limited')] : [])
  ]);
  const labels:Record<string, Key> = {
    noProposals:'access.noProposals', noDirect:'access.noDirect', noSource:'access.noSource',
    read:'profile.read', propose:'profile.propose', write:'profile.write', delete:'profile.delete',
    readonce:'profile.readonce', add:'access.add', update:'access.update', trash:'access.trash',
    importdocs:'access.importdocs', doconce:'access.doconce', importpdf:'access.importpdf', pdfonce:'access.pdfonce', createcell:'profile.createcell',
    proposeonce:'access.proposeonce', addonce:'access.addonce', updateonce:'access.updateonce',
    spent:'access.spent', off:'access.off', auto:'access.auto', confirm:'access.confirm',
    blocked:'access.blocked', unknown:'access.unknown', current:'access.current',
    implicit:'access.implicit', other:'access.other', obsolete:'access.obsolete'
  };
  function word(code:string) {
    return Object.hasOwn(labels,code) ? t(labels[code]!) : t('access.unknown');
  }
  function settings(s:Out['LaunchSettings']) {
    return [t('profile.scope')+' · '+s.cells.join(', ')+(s.follow_grants ? ' '+t('access.follows') : ''), s.direct ? t('access.direct') :
      s.source ? t('access.source')+' · '+s.source :
      s.follow_grants ? t('access.proposes') :
      s.write.length ? t('profile.propose')+' · '+s.write.join(', ') : t('access.only')].join(' — ');
  }
  function rights(c:Out['CellAccess']) {
    const limits = c.limits.map(l => l === 'propose' ? t('access.queue') : word(l));
    const actions = c.actions.map(word);
    if (!actions.length && !c.limits.includes('unknown')) actions.push(t('profile.deny'));
    return [...actions,...limits].join(' · ');
  }
  const anomaly = $derived(shared || mismatch || limitations || agent.unverified ||
    agent.saved.some(s => s.state !== 'current' && s.state !== 'implicit') ||
    (!agent.saved.length && agent.sessions.length > 0));
  const first = $derived(agent.sessions[0]);
</script>

<div class="inspection">
  {#if warnings.length}
    <p class:warn={anomaly}>{warnings.join(' · ')}</p>
  {:else if first}
    <p>{t('access.same')} · {agent.sessions.length === 1 && first.available.length === 1 && !first.create.length
      ? first.available[0]!.cell + ' · ' + rights(first.available[0]!)
      : t('access.count', { n: agent.sessions.length })}</p>
  {/if}
  {#key warnings.join()}
    <details open={anomaly}>
      <summary>{t('access.compare')}</summary>
      <div class="grid">
        <div>
          <div class="head">{t('access.saved')}</div>
          {#each agent.saved as saved, index (index)}
            <p><b>{saved.client}</b> · {word(saved.state)}<br/>{settings(saved.settings)}</p>
          {:else}
            {t('access.unknown')}
          {/each}
        </div>
        <div>
          <div class="head">{t('access.used')}</div>
          {#each agent.sessions as session, i (session.instance)}
            <p><b>{t('access.session')} {i+1}</b> · {momentInWords(new Date(session.started*1000).toISOString())}<br/>{settings(session.settings)}</p>
          {:else}
            {t('access.unknown')}
          {/each}
        </div>
        <div>
          <div class="head">{t('access.available')} · {momentInWords(new Date(checked).toISOString())}</div>
          {#each agent.sessions as session, i (session.instance)}
            <p><b>{t('access.session')} {i+1}</b>
              {#each session.available as c (c.cell)}
                <br/>{c.cell} · {rights(c)}
              {/each}
              {#if session.create.length}<br/>{t('profile.createcell')} · {session.create.join(', ')}{/if}
              {#if session.wildcard_create}<br/>{t('access.wildcard')}{/if}
            </p>
          {:else}
            {t('access.unknown')}
          {/each}
        </div>
      </div>
      {#if shared}<p>{t('access.scope')}</p>{/if}
      {#if mismatch}<p>{t('access.restart')}</p>{/if}
      <p class="head">{t('access.origin')}</p>
      {#if agent.sessions.length}
        <details>
          <summary>{t('access.registry')}</summary>
          {#each agent.sessions as session, i (session.instance)}
            <p>{t('access.session')} {i+1} · stdio · Engramma {session.version} · <code>{session.instance}</code></p>
            {#each session.available as c (c.cell)}
              <p>{c.cell} · {c.registry.map(word).join(', ') || (c.limits.includes('unknown') ? t('access.unknown') : t('profile.deny'))}</p>
            {/each}
          {/each}
          <p class="head">{t('access.conditions')}</p>
        </details>
      {/if}
    </details>
  {/key}
</div>

<style>
  .inspection { width:100%; overflow-wrap:anywhere; }
  .grid { display:grid; grid-template-columns:1fr 1fr 1.15fr; gap:12px; margin:10px 0; padding:12px 0; border-block:1px solid var(--line); }
  .grid > div { min-width:0 }
  .grid > div+div { border-left:1px solid var(--line); padding-left:12px }
  .warn { color:var(--warn); font-weight:600 }
  .head, code { color:var(--muted); font-size:12.5px }
  p { margin:4px 0 8px }
  summary { color:var(--link); cursor:pointer; font-weight:500 }
  @media(max-width:950px) {
    .grid { grid-template-columns:1fr; gap:6px }
    .grid > div+div { border:none; padding:0 }
  }
</style>
