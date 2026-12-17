// SPDX-License-Identifier: Apache-2.0
// Local UI preference only. No subject, permission, content or query is stored.
const key = 'engramma.permissionReview.v1';
export const quarter = 90 * 86_400_000;

export function nextReview(): number | null {
  try {
    const stored = localStorage.getItem(key);
    if (stored === 'off') return null;
    if (stored !== null && Number.isFinite(Number(stored))) return Number(stored);
    return scheduleReview(quarter);
  } catch {
    return null;
  }
}

export function scheduleReview(delay: number | null): number | null {
  const next = delay === null ? null : Date.now() + delay;
  try {
    localStorage.setItem(key, next === null ? 'off' : String(next));
  } catch {
    return null;
  }
  return next;
}
