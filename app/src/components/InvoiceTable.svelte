<!-- SPDX-License-Identifier: Apache-2.0 -->
<script lang="ts">
  import { t } from '../i18n';
  import { gridSpans } from '../lib/invoice';
  let { rows, merge = false, editing = false, initials = [], headers = 1, change }: {
    rows: string[][];
    merge?: boolean;
    editing?: boolean;
    initials?: string[];
    headers?: number;
    change?: (row: number, col: number, value: string) => void;
  } = $props();
  const spans = $derived(merge ? gridSpans(rows, headers) : null);
</script>

{#snippet cell(value: string, r: number, c: number)}
  {#if editing}
    <input class:uncertain={r >= headers && c === 0 && initials.includes(value)} aria-label={t('documents.invoiceCell', { row: r + 1, col: c + 1 })} {value}
      oninput={(e) => change?.(r, c, e.currentTarget.value)} />
  {:else}
    {value}
  {/if}
{/snippet}

<div class="table-scroll">
  <table>
    <thead>
      {#each rows.slice(0, headers) as row, r (r)}
        <tr>
          {#each row as value, c (c)}
            {@const span = spans?.[r]?.[c]}
            {#if !span || (span.rowspan && span.colspan)}
              <th rowspan={span?.rowspan} colspan={span?.colspan} scope="col">{@render cell(value, r, c)}</th>
            {/if}
          {/each}
        </tr>
      {/each}
    </thead>
    <tbody>
      {#each rows.slice(headers) as row, r (r)}
        <tr>
          {#each row as value, c (c)}
            {@const span = spans?.[r + headers]?.[c]}
            {#if !span || (span.rowspan && span.colspan)}
              <td rowspan={span?.rowspan} colspan={span?.colspan} class:number={/\d/.test(value) && !/[a-z]{4}/i.test(value)}>{@render cell(value, r + headers, c)}</td>
            {/if}
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .table-scroll { overflow-x: auto; max-width: 100%; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; text-align: left; }
  th, td { padding: 8px; border-bottom: 1px solid var(--line); min-width: 5ch; }
  th { background: var(--hover); font-weight: 600; }
  td.number { font-variant-numeric: tabular-nums; text-align: right; white-space: nowrap; }
  input.uncertain { border-color: var(--warn); background: color-mix(in srgb, var(--warn) 10%, transparent); }
  input { width: 100%; min-width: 8ch; font: inherit; color: inherit; text-align: inherit; }
  :first-child > input { min-width: 15ch; }
</style>
