// SPDX-License-Identifier: Apache-2.0

// The width of a text, in units of the box: ESTIMATED from its
// graphemes, never measured. The layout knows numbers alone, and no
// language: the words a node shows are the page's. And it could not
// measure even if it would — a test has no metrics, and the same graph
// must give the same positions in a test and in the page —: so the width
// of a name is a table, read once from the font the page draws with,
// each class rounded up to its widest letter, and a safety factor over
// all (`textWidth`). What the reading did not reach is said at the
// table; the room a node keeps on every side of its name (`LABEL_PAD`,
// in `shape.ts`) is what covers a letter or two of it.

import { graphemes } from '../graph';

/**
 * What a grapheme takes, in em of the size it is drawn at. The figures are
 * the ADVANCES of the font the page draws a name with on a Mac — SF Pro,
 * the `system-ui` of the stack, read in the browser at 12 px on 2026-12-08,
 * in its semi-bold, the weight of an island's name and the widest the page
 * draws —, each class rounded UP to its widest letter, so every letter of
 * the font is met before the factor:
 *
 *   - a combining mark adds nothing: an accent over a letter (a grapheme
 *     of marks alone, or a mark cut loose where there is no segmenter);
 *   - an emoji is 1.25 (it is drawn larger than a letter), a grapheme of
 *     the wide scripts — Han, kana, Hangul, the fullwidth forms — and the
 *     ellipsis 1;
 *   - the widest letters: `W` 1.00, `m` 0.92, `M` 0.90, `w` 0.83;
 *   - `b d g p q` and the digits are 0.68 (0.64–0.68);
 *   - the rest of the lowercase of Latin is 0.63 (0.55–0.62);
 *   - `f t` are 0.40, `r` 0.42, `i j l I` 0.31;
 *   - an uppercase letter is 0.79 for the wide ones (D G H N O Q U),
 *     0.74 for the others but the narrow, 0.66 for E F J L T;
 *   - the points and the apostrophes 0.34, the brackets 0.42, the hyphen
 *     0.49; a letter with its accent is the letter;
 *   - a space 0.28, a letter of another script 0.68 (0.65): the two the
 *     reading did not reach.
 *
 * The reading is of Latin, the accents, the signs, the wide scripts and
 * one emoji alone: SVG gives a run of spaces nothing, and no other script
 * was in it. The space is the font's own — 0.28 in its regular and 0.27
 * in its semi-bold (read from the font itself on 2026-12-09, not in a
 * browser) —. The 0.65 of Greek and Cyrillic is a figure of the hand,
 * under their capitals: `Ω` is 0.79 and `Ш` 1.00 in the same reading, and
 * the pad takes a few of such letters, not a name of them. A flag — two
 * regional indicators, one grapheme — and a conjunct of an Indic script
 * fall to the same class, under what they draw: a flag is what the pad
 * covers, one and not a name.
 *
 * All of it is then taken 1.08 times. SF is met before the factor, and so
 * are Segoe UI and Roboto, narrower than it; the factor is for the fonts
 * that come after them in the stack on a machine without those — DejaVu
 * Sans Bold, the sans of many a Linux, is wider still by a few per cent,
 * and there a long name may overrun its box by a hair, which the pad and
 * the hair around every name absorb. So the estimate is over the real
 * width in the common cases, never under: a name keeps more room than it
 * needs, and never less.
 */
const SAFETY = 1.08;
const MARK = /^\p{M}+$/u;
const EMOJI = /\p{Extended_Pictographic}/u;
const WIDE = /\p{Script=Han}|\p{Script=Hiragana}|\p{Script=Katakana}|\p{Script=Hangul}|[\uFF01-\uFF60\uFFE0-\uFFE6…]/u;
const UPPER = /\p{Uppercase}/u;
/** What a sign of the ASCII table takes: the rest of its characters fall back on `OTHER`. */
const SIGNS: Record<string, number> = {
  '|': 0.29,
  '/': 0.33,
  '\\': 0.33,
  '.': 0.34,
  ',': 0.34,
  ';': 0.34,
  ':': 0.34,
  "'": 0.34,
  '·': 0.34,
  '(': 0.42,
  ')': 0.42,
  '[': 0.42,
  ']': 0.42,
  '{': 0.42,
  '}': 0.42,
  '-': 0.49,
  '°': 0.49,
  '–': 0.62,
  '_': 0.62,
  '#': 0.66,
  '“': 0.53,
  '”': 0.53,
  '"': 0.54,
  '&': 0.74,
  '—': 0.9,
  '@': 1,
  '%': 1,
};
/**
 * A character nothing else names: a sign the table does not hold, a letter
 * of another script, a flag, a conjunct of an Indic script — of none of
 * which the reading is (`SAFETY`).
 */
const OTHER = 0.68;
const SPACE = 0.28;
/** The table of the ASCII characters, by class: a letter of it is found here in one look. */
const ASCII: Record<string, number> = {};
for (const [letters, em] of [
  ['W', 1],
  ['m', 0.92],
  ['M', 0.9],
  ['w', 0.83],
  ['bdgpq0123456789', 0.68],
  ['acehknosuvxyz', 0.63],
  ['ft', 0.4],
  ['r', 0.42],
  ['ijlI', 0.31],
  ['GHNOQUD', 0.79],
  ['ABCKPRSVXYZ', 0.74],
  ['EFLTJ', 0.66],
] as const) {
  for (const letter of letters) ASCII[letter] = em;
}

/** What one grapheme takes, in em: its class in the table above. */
function taken(grapheme: string): number {
  if (MARK.test(grapheme)) return 0;
  if (EMOJI.test(grapheme)) return 1.25;
  if (WIDE.test(grapheme)) return 1;
  if (/\s/u.test(grapheme)) return SPACE;
  // the letter under its accent, however it was typed: `è` is an `e`
  for (const char of grapheme.normalize('NFD')) {
    if (MARK.test(char)) continue;
    const em = ASCII[char] ?? SIGNS[char];
    if (em !== undefined) return em;
    return UPPER.test(char) ? 0.79 : OTHER;
  }
  return 0;
}

/** The width a text takes, in units of the box, ESTIMATED: the numbers and their origin are at `SAFETY`. */
export function textWidth(text: string, px: number): number {
  let em = 0;
  for (const grapheme of graphemes(text)) em += taken(grapheme);
  return em * SAFETY * px;
}
