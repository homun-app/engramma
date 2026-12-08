// SPDX-License-Identifier: Apache-2.0

// The pause of a text filter, under a fake clock: a key typed applies
// once, after the last one; Enter applies at once and forgets the pause;
// and a page that goes leaves nothing running.

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { TYPING_MS, Typing } from './typing';

describe('the pause of a text filter', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('a key typed applies once, after the last one', async () => {
    const after = vi.fn();
    const typing = new Typing(after);

    typing.type('t');
    await vi.advanceTimersByTimeAsync(TYPING_MS / 2);
    // the first pause was half way: the second key starts it again
    typing.type('te');
    await vi.advanceTimersByTimeAsync(TYPING_MS / 2);
    expect(after).not.toHaveBeenCalled();
    typing.type('tea');
    await vi.advanceTimersByTimeAsync(TYPING_MS - 1);
    expect(after).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    expect(after).toHaveBeenCalledTimes(1);
    expect(after).toHaveBeenCalledWith('tea');
    // once only: nothing is left to run
    await vi.advanceTimersByTimeAsync(TYPING_MS * 2);
    expect(after).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount()).toBe(0);
  });

  it('Enter applies at once, and forgets the pause', async () => {
    const after = vi.fn();
    const enter = vi.fn();
    const typing = new Typing(after, enter);

    typing.type('te');
    typing.enter('tea');
    expect(enter).toHaveBeenCalledTimes(1);
    expect(enter).toHaveBeenCalledWith('tea');
    expect(vi.getTimerCount()).toBe(0);

    // the pause of the keys typed never applies
    await vi.advanceTimersByTimeAsync(TYPING_MS + 1);
    expect(after).not.toHaveBeenCalled();
    expect(enter).toHaveBeenCalledTimes(1);
  });

  it('one callback serves both where the page makes no difference', async () => {
    const go = vi.fn();
    const typing = new Typing(go);

    typing.enter('tea');
    typing.type('tea');
    await vi.advanceTimersByTimeAsync(TYPING_MS);

    expect(go.mock.calls).toEqual([['tea'], ['tea']]);
  });

  it('a page that goes leaves nothing running', async () => {
    const after = vi.fn();
    const enter = vi.fn();
    const typing = new Typing(after, enter);

    typing.enter('tea');
    typing.type('tea');
    expect(vi.getTimerCount()).toBe(1);

    typing.stop();
    expect(vi.getTimerCount()).toBe(0);
    await vi.advanceTimersByTimeAsync(TYPING_MS * 3);
    expect(after).not.toHaveBeenCalled();
    // and a pause asked for afterwards is not this page's: nothing runs, and nothing broke
    typing.stop();
    expect(vi.getTimerCount()).toBe(0);
  });
});
