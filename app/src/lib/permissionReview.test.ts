// SPDX-License-Identifier: Apache-2.0
import { afterEach, expect, it, vi } from 'vitest';
import { nextReview, quarter, scheduleReview } from './permissionReview';

afterEach(() => {
  vi.useRealTimers();
  localStorage.clear();
});

it('schedules a single local reminder, with snooze and opt-out', () => {
  vi.useFakeTimers();
  const start = Date.now();
  expect(nextReview()).toBe(start + quarter);
  vi.setSystemTime(start + quarter + 1);
  expect(nextReview()).toBeLessThan(Date.now());
  scheduleReview(1000);
  expect(nextReview()).toBe(Date.now() + 1000);
  scheduleReview(null);
  expect(nextReview()).toBeNull();
});
