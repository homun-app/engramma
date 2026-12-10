// SPDX-License-Identifier: Apache-2.0

// The lifecycle of a page's read, with no page, no request and no
// document: what the six pages stopped spelling each its own way. The
// three cases of the frame are its state — a first read that fails shows
// the alert alone; a re-read after a write that fails keeps what was
// held; a read that follows a change of the address drops it — and
// «Try again» is its one act.

import { describe, expect, it, vi } from 'vitest';
import { Read } from './read.svelte';

/** A read whose reads are counted: nothing asks them but «Try again». */
function counted(): { read: Read; asks: ReturnType<typeof vi.fn> } {
  const asks = vi.fn();
  return { read: new Read(asks), asks };
}

const WHY = 'the engine could not read the queue';

describe('the lifecycle of a read', () => {
  it('a read begins with nothing said: no failure, no answer — and the page is not hidden, for there is no alert', () => {
    const { read } = counted();

    expect(read.failed).toBeNull();
    expect(read.answered).toBe(false);
    expect(read.shown).toBe(true);
  });

  it('a first read that fails shows the alert alone: there is nothing to hold', () => {
    const { read } = counted();

    read.fail(WHY);

    expect(read.failed).toBe(WHY);
    expect(read.answered).toBe(false);
    expect(read.shown).toBe(false);
  });

  it('an answer lands: the alert goes with it, and the answer is held', () => {
    const { read } = counted();
    read.fail(WHY);

    read.land();

    expect(read.failed).toBeNull();
    expect(read.answered).toBe(true);
    expect(read.shown).toBe(true);
  });

  it('a re-read after a write that fails keeps what was held: the rows stay under the alert', () => {
    const { read } = counted();
    read.land();

    read.fail(WHY);

    expect(read.failed).toBe(WHY);
    expect(read.answered).toBe(true);
    expect(read.shown).toBe(true);
  });

  it('a read that follows a change of the address drops what was held, and what was said of a failure', () => {
    const { read } = counted();
    read.land();
    read.fail(WHY);

    read.begin();

    expect(read.answered).toBe(false);
    expect(read.failed).toBeNull();
    // and the read of the new address is a first read: it fails alone
    read.fail('the engine could not read the queue either');
    expect(read.shown).toBe(false);
  });

  it('«Try again» asks the same reads, and asks nothing else: the words stay, with their way out, until an answer lands', () => {
    const { read, asks } = counted();
    read.fail(WHY);

    read.again();

    expect(asks).toHaveBeenCalledTimes(1);
    expect(read.failed).toBe(WHY);
    expect(read.shown).toBe(false);
    // it fails again: said all the same, and the way out is still there
    read.fail(WHY);
    read.again();
    expect(asks).toHaveBeenCalledTimes(2);
    expect(read.failed).toBe(WHY);
    // the answer lands: the alert goes
    read.land();
    expect(read.failed).toBeNull();
    expect(read.answered).toBe(true);
    expect(asks).toHaveBeenCalledTimes(2);
  });

  it('each read is its own: several share a page, and one failing says nothing of the others', () => {
    const overview = counted();
    const islands = counted();

    islands.read.fail('the islands could not be read');
    overview.read.land();

    expect(islands.read.failed).toBe('the islands could not be read');
    expect(islands.read.shown).toBe(false);
    expect(overview.read.failed).toBeNull();
    expect(overview.read.answered).toBe(true);
    // and «Try again» on one asks its own reads
    overview.read.again();
    expect(overview.asks).toHaveBeenCalledTimes(1);
    expect(islands.asks).not.toHaveBeenCalled();
  });
});
