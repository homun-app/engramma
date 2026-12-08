// SPDX-License-Identifier: Apache-2.0

// What waits for the person, by section — the one place the rail's orange
// dot reads. A page that reads the proposals feeds it (the Home and the
// Queue): `queue` is how many wait, or `null` until a page read them —
// nothing is shown before the first answer, and nothing invented when the
// count could not be read. The store outlives the page that fed it: the
// dot stays on while the person is elsewhere, and the next read says what
// is true then.

class Waiting {
  /** How many proposals wait in the Queue; `null` until a page read them. */
  queue = $state<number | null>(null);
}

export const waiting = new Waiting();
