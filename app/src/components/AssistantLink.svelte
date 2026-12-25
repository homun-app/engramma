<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { apiPath, paths } from '../api/paths';
  import type { components } from '../api/schema';
  import { t } from '../i18n';
  import { write } from '../lib/write';

  type Out = components['schemas'];
  let { client, cancel, done }: {
    client: Out['StatusRow'];
    cancel: () => void;
    done: (backup: string) => Promise<void>;
  } = $props();
  const controller = new AbortController();
  onDestroy(() => controller.abort());
  let preview = $state<Out['LinkResult']>();
  let busy = $state(false);
  let error = $state('');
  let dialog: HTMLDialogElement;
  async function send(review: string | null) {
    if (busy) return;
    busy = true;
    try {
      const result = await write(controller, 'POST', apiPath(paths.linkClient), {
        client: client.id, disconnect: client.connected, review,
      });
      if (!result) return;
      if (!result.ok) error = t(review ? 'six.linkFailure' : 'six.linkUnsupported');
      else if (result.answer.applied) await done(result.answer.backup ?? '');
      else preview = result.answer;
    } catch { error = t('six.linkFailure'); }
    finally { busy = false; }
  }
  onMount(() => {
    if (dialog.showModal) dialog.showModal();
    else dialog.open = true;
    void send(null);
  });
</script>

<dialog bind:this={dialog} aria-labelledby="link-title" oncancel={(e)=>{e.preventDefault();if(!busy)cancel();}}>
  <h2 id="link-title">{t(client.connected ? 'six.unlink' : 'six.link')} · {client.name}</h2>
  {#if error}
    <p role="alert">{error}</p>
  {:else if preview}
    <p>{t(client.connected ? 'six.unlinkInfo' : 'six.linkInfo')}</p>
    <strong>{t('repair.cells')} · {client.connected ? preview.affected.join(', ') || '—' : preview.cell}</strong>
  {/if}
  <footer>
    <button class="button-quiet" disabled={busy} onclick={cancel}>{t('profile.cancel')}</button>
    {#if preview && !error}
      <button class="button" disabled={busy} onclick={()=>send(preview!.review)}>{t(client.connected ? 'six.unlinkConfirm' : 'six.linkConfirm')}</button>
    {/if}
  </footer>
</dialog>
<style>
  dialog { width:min(28rem,90vw);border:0;border-radius:20px;padding:1.6rem;color:inherit;background:var(--surface,Canvas);overflow-wrap:anywhere; }
  dialog::backdrop {background:#12171f66}
  footer {display:flex;flex-wrap:wrap;justify-content:flex-end;gap:.6rem;margin-top:1.6rem}
</style>
