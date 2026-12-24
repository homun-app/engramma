// SPDX-License-Identifier: Apache-2.0
import type { components } from './api/schema';

class Indexing {
  data = $state<components['schemas']['IndexingOut'] | null>(null);
  unavailable = $state(false);
  model = $derived(this.data?.model ?? null);
  missing = $derived(this.data?.cells.reduce((sum,c)=>sum+c.missing,0) ?? 0);
  failed = $derived(this.unavailable || !!this.data?.cells.some(c=>c.failed));
  partial = $derived(this.failed || this.missing>0);
  open?: () => void;
  refresh?: () => void;
}
export const indexing = new Indexing();
