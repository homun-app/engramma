// SPDX-License-Identifier: Apache-2.0

// What waits for the person, by section — the one place the rail's orange
// dot reads. A page that reads what waits feeds its count: the Home and
// the Queue the proposals (`queue`), the Grants the requests (`asks`), the
// Updates and the Home the version that is out (`update`). Each is what
// was read, or `null` until a page read it — nothing is shown before the
// first answer, and nothing invented when the count could not be read.
// The store outlives the page that fed it: the dot stays on while the
// person is elsewhere, and the next read says what is true then.

class Waiting {
  /** How many proposals wait in the Queue; `null` until a page read them. */
  queue = $state<number | null>(null);
  /** How many requests wait for a concession; `null` until a page read them. */
  asks = $state<number | null>(null);
  /** Whether a version is out; `null` until a page read the updates. */
  update = $state<boolean | null>(null);
}

export const waiting = new Waiting();
