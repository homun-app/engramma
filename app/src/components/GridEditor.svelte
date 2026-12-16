<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../i18n';
  import { emptyFirstRow } from '../lib/invoice';
  import InvoiceTable from './InvoiceTable.svelte';
  let { rows = $bindable(), headers = $bindable(), disabled = false, change }: {
    rows: string[][];
    headers: number;
    disabled?: boolean;
    change: (row: number, col: number, value: string) => void;
  } = $props();
</script>

{#if emptyFirstRow(rows)}
  <button type="button" class="button-quiet" {disabled} onclick={() => {
    rows = rows.slice(1);
    headers = Math.min(headers, rows.length - 1);
  }}>{t('documents.ocr.dropBlank')}</button>
{/if}
<label>{t('documents.ocr.headers')}
  <select bind:value={headers} {disabled}>
    {#each rows.keys() as n (n)}<option value={n}>{n}</option>{/each}
  </select>
</label>
<p>{t('documents.ocr.spans')}</p>
<InvoiceTable {rows} {headers} editing={!disabled} {change} />
{#if rows.some(row => row.includes('←') || row.includes('↑'))}
  <details>
    <summary>{t('documents.ocr.previewGrid')}</summary>
    <InvoiceTable {rows} {headers} merge />
  </details>
{/if}
