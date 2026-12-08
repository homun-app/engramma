// SPDX-License-Identifier: Apache-2.0

// The pause of a text filter: a box a person types in moves the page a
// moment after the LAST letter — the history is not flooded, and the list
// does not flicker. Enter does not wait, and forgets the pause: what is
// asked is the text on the box, now. A page that goes ends its pause
// (`stop`): nothing runs after it. The Search, the Notes and the
// Decisions type through this; what a pause means is theirs — the address
// written in place, or pushed as a step.

/** How long after the last letter the page moves. */
export const TYPING_MS = 250;

export class Typing {
  #timer: ReturnType<typeof setTimeout> | undefined;
  #after: (text: string) => void;
  #enter: (text: string) => void;

  /**
   * `after` is called with the text once the pause has run out; `enter`
   * with the text at once. The same one serves both where the page makes
   * no difference between them.
   */
  constructor(after: (text: string) => void, enter: (text: string) => void = after) {
    this.#after = after;
    this.#enter = enter;
  }

  /** A letter typed: the pause starts again, and `after` is called when this one runs out. */
  type(text: string): void {
    this.stop();
    this.#timer = setTimeout(() => {
      this.#timer = undefined;
      this.#after(text);
    }, TYPING_MS);
  }

  /** Enter: `enter` is called now, and the pause is forgotten. */
  enter(text: string): void {
    this.stop();
    this.#enter(text);
  }

  /** The page is going, or the pause is no longer wanted: nothing runs after this. */
  stop(): void {
    clearTimeout(this.#timer);
    this.#timer = undefined;
  }
}
