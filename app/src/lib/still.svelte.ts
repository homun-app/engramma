// SPDX-License-Identifier: Apache-2.0
const key = 'engramma.graph.reduced';
function kept() {
  try {
    return localStorage.getItem(key) === '1';
  } catch {
    return false;
  }
}
export const graph = $state({ reduced: kept() });
export function reduceGraph(reduced: boolean) {
  graph.reduced = reduced;
  try {
    if (reduced) localStorage.setItem(key, '1');
    else localStorage.removeItem(key);
  } catch {
    // The preference still applies for this page.
  }
}
