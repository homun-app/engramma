// SPDX-License-Identifier: Apache-2.0

// The lifecycle of a page's read, said once. Six pages spelled it each its
// own way — `failed`; a flag called `read` in three pages and `answered`
// in a fourth; a `shown` derived two ways; an `again()` of three lines;
// the focus carried by hand at the landing — and five more pages would
// have copied one of the six. A read begins, lands or fails; «Try again»
// asks the same reads again; and what the page holds stays or goes under
// the alert, by three cases:
//
// - a FIRST read that fails shows the alert alone — there is nothing to
//   hold, and nothing is drawn under the alert;
// - the RE-READ after a write that fails (a decision, a restore, a
//   cancellation) keeps the last good answer under the alert — the rows,
//   the article —: nothing is begun again, and what was answered is held;
// - a read that follows a CHANGE OF THE ADDRESS drops what was held — it
//   answered another address: the read begins again (`begin`).
//
// The page keeps what is its own: the reads — their addresses, their
// requests (`lib/requests.ts`) — and the content it holds, the rows, the
// article. What it stops spelling is the bookkeeping of a failure and its
// way out. The alert itself is `components/Failed.svelte`, which says when
// it goes with the focus inside it: the page moves that focus where its
// rule says, to its heading as a rule.

/**
 * A read of a page, from its beginning to its answer: whether it failed
 * and why, whether an answer is held, and the way out of a failure. One
 * page reads through several of these when it has several alerts (the
 * Search: the map's and the list's), and several reads can share one alert
 * (the Home: the first of their failures is the one said).
 */
export class Read {
  /** Why the server could not answer: its words, in English — or nothing. They stay until an answer lands, so «Try again» keeps its button in the page while the answer is on its way. */
  failed = $state<string | null>(null);
  /** Whether the page holds a good answer to what it asks now. Until then nothing is said to be empty, and a read that fails shows the alert alone. */
  answered = $state(false);
  /** Whether the content of the page is drawn: with no alert, and under the alert once an answer is held. */
  shown = $derived(this.failed === null || this.answered);

  #asks: () => void;

  /** `asks` reads what the alert is about — the same reads, at the same addresses —, and «Try again» calls it again. */
  constructor(asks: () => void) {
    this.#asks = asks;
  }

  /**
   * The read begins — the page came, or its address changed. What was
   * held answered another question, and is dropped; what was said of a
   * failure is not said of this one. A re-read — after a write, or from
   * «Try again» — begins nothing: it is the same read, again.
   */
  begin(): void {
    this.failed = null;
    this.answered = false;
  }

  /** An answer landed: the alert goes with it, and the answer is held. */
  land(): void {
    this.failed = null;
    this.answered = true;
  }

  // the two a page hands on as they are — `fail` to `load`, `again` to the alert —, so each is bound to this read
  // by being a field: a method taken off the class would be called on whatever received it

  /** «Try again»: the same reads, at the same addresses. What is held stays, and the words stay, until an answer lands. */
  again = (): void => {
    this.#asks();
  };

  /** The server could not answer: its words are the alert's, and what was answered before stays under it. */
  fail = (message: string): void => {
    this.failed = message;
  };
}
