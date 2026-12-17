<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../i18n';
  import { checkInitials, emptyFirstRow } from '../lib/invoice';
  import InvoiceTable from './InvoiceTable.svelte';
  let { rows = $bindable(), headers = $bindable(), disabled = false, allowDrop = true, change }: {
    rows: string[][];
    headers: number;
    disabled?: boolean;
    allowDrop?: boolean;
    change: (row: number, col: number, value: string) => void;
  } = $props();
  const initials = $derived(checkInitials(rows, headers));
</script>

{#if initials.length}
  <p role="status" style="color: var(--warn)">{t('documents.ocr.initials', { labels: initials.join(', ') })}</p>
{/if}

{#if allowDrop && emptyFirstRow(rows)}
  <button type="button" class="button-quiet" {disabled} onclick={() => {
    rows = rows.slice(1);
    headers = Math.min(headers, rows.length - 1);
  }}>{t('documents.ocr.dropBlank')}</button>
{/if}
<InvoiceTable {rows} {headers} editing={!disabled} {change} {initials} />
<details>
  <summary>{t('documents.ocr.headers')} · {headers}</summary>
  <label>{t('documents.ocr.headers')}
    <select bind:value={headers} {disabled}>
      {#each rows.keys() as n (n)}<option value={n}>{n}</option>{/each}
    </select>
  </label>
</details>
{#if rows.some(row => row.includes('←') || row.includes('↑'))}
  <p>{t('documents.ocr.spans')}</p>
  <details>
    <summary>{t('documents.ocr.previewGrid')}</summary>
    <InvoiceTable {rows} {headers} merge />
  </details>
{/if}
