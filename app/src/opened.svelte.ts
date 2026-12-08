// SPDX-License-Identifier: Apache-2.0

// What a page has open, by its name — a note —, for the frame: the title
// of the tab carries it («Gaia lives in Milan · Note»). The page says it
// when its answer lands, and takes it back when it moves or goes: what is
// open belongs to the page alone, and nothing else invents a name.
// The frame reads it and writes the title — one writer, as for every
// page: a page never writes the tab's title itself.

class Opened {
  /** The name of what the page has open; `null` when the page shows a section, not a thing. */
  name = $state<string | null>(null);
}

export const opened = new Opened();
