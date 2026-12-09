// SPDX-License-Identifier: Apache-2.0

// The reader of Markdown: a string in, tokens out. The page of the updates
// reads the changelog of the installed version through it, and it reads
// what that changelog uses (the file of the repository): headings,
// paragraphs, bullet lists nested by indentation — an item holding several
// blocks —, and inline code, strong, emphasis and a link. It reads a rule
// and a fenced block too, which the changelog of today does not hold and
// a version after may.
// The rest is text: a tag, an image (its alt is shown, never fetched), a
// table, a reference-style link, a line quoted — the reader invents no
// structure it was not asked for, and never an element.
//
// The tokens are drawn by `components/Markdown.svelte`, as Svelte nodes:
// nothing here makes markup, and nothing there hands it any. A link keeps
// its address beside its text, and opens — `openable` — only when that
// address is `https:`: never `http:`, never `javascript:`, never a path of
// another kind. The changelog is the binary's own; the reader knows
// nothing of who wrote a text, and reads each the same way.
//
// It is a LINE-BASED scanner: a line is looked at once, by the block it
// starts, and the marks of a paragraph are read in one pass with a stack —
// no expression over the whole text, so nothing backtracks. Two caps make
// the reading bounded, whatever the text: the nesting of lists (past
// `NESTED_AT_MOST` a marker is a character, or a text would be read by a
// recursion as deep as its indentation) and the reach of a link and of a
// code span (the text and the address of a link, and the text of a span,
// are read within `LINK_AT_MOST` characters of where they open, or ten
// thousand open brackets — or as many runs of backticks — would each be
// followed to the end). The changelog is 50 KB and 900 lines today, and
// the reader takes under a millisecond on it — ten times as long takes
// ten times as long, and a text of 300 KB built to defeat it a few
// (`markdown.test.ts` holds ceilings far above what was measured, so a
// loaded machine stays green).
//
// The dialect is CommonMark's where the changelog lives, and says so where
// it is thinner: `_` is no mark of emphasis (a word of code keeps its
// underscores), the end of a line inside a paragraph is a space, a block
// indented is a paragraph, and a line of dashes under a paragraph is a
// rule — this reader knows no underlined title.

/** A block of a text: what a line starts. A heading by its level; a paragraph; a list — bullet, or ordered — whose every item holds blocks of its own; a fenced block of code, with the word after its fence when there is one; a rule. */
export type Block = Heading | Paragraph | List | Code | Rule;

export interface Heading {
  kind: 'heading';
  /** From 1 to 6. */
  level: number;
  inline: Inline[];
}

export interface Paragraph {
  kind: 'paragraph';
  inline: Inline[];
}

export interface List {
  kind: 'list';
  /** `1.` and `1)` open an ordered list; `-`, `*` and `+` a bullet one. */
  ordered: boolean;
  /** The blocks of each item, in their order: one paragraph in a tight list, more when a blank line parts them or a list is nested. */
  items: Block[][];
}

export interface Code {
  kind: 'code';
  /** The lines of the block, as they are. */
  text: string;
  /** The word after the opening fence, when there is one (`console`). */
  info?: string;
}

export interface Rule {
  kind: 'rule';
}

/** A mark inside a paragraph: text; a span of code; strong and emphasis, around the marks they hold; a link, with its address. */
export type Inline = Text | CodeSpan | Strong | Em | Link;

export interface Text {
  kind: 'text';
  text: string;
}

export interface CodeSpan {
  kind: 'code';
  text: string;
}

export interface Strong {
  kind: 'strong';
  inline: Inline[];
}

export interface Em {
  kind: 'em';
  inline: Inline[];
}

export interface Link {
  kind: 'link';
  /** What the brackets hold, as it was written. */
  text: string;
  /** The address the parentheses hold: shown beside the text, and opened only by `openable`. */
  href: string;
}

/** How deep lists may nest before a marker is a character like any other. The changelog nests two. */
export const NESTED_AT_MOST = 16;

/** How far from where it opens a link is read — its text and its address —, and a code span. Beyond it the bracket, and the backtick, are characters like any other. */
export const LINK_AT_MOST = 1024;

/**
 * The address a link opens at: itself when it is `https:`, and nothing
 * for every other — `http:` is not allowed by the CSP of `serve` nor by
 * the rule of the repository, `javascript:` is no address, and a path
 * would be a page of this app. The scheme is read as a browser reads it:
 * from the first character, whatever its case.
 */
export function openable(href: string): string | null {
  return /^https:/i.test(href) ? href : null;
}

/** Read a text: its blocks, in their order. Pure, and the same text gives the same blocks. */
export function readMarkdown(text: string): Block[] {
  return readBlocks(linesOf(text), 0);
}

// ---------------------------------------------------------------------------
// the lines
// ---------------------------------------------------------------------------

/** The lines of a text: each end of line one way — LF, CRLF, a lone CR —, and each tab the columns it takes. */
function linesOf(text: string): string[] {
  return text.replace(/\r\n?/g, '\n').split('\n').map(columns);
}

/** A line with its tabs replaced by the spaces they stand for: each takes the line to the next column of four. */
function columns(line: string): string {
  if (!line.includes('\t')) return line;
  let out = '';
  let at = 0;
  for (const ch of line) {
    if (ch === '\t') {
      const spaces = 4 - (at % 4);
      out += ' '.repeat(spaces);
      at += spaces;
    } else {
      out += ch;
      at += 1;
    }
  }
  return out;
}

/** A line that holds spaces only — or nothing. */
function isBlank(line: string): boolean {
  return line.trim() === '';
}

/** How many columns of spaces a line starts with. */
function indentOf(line: string): number {
  return line.length - line.trimStart().length;
}

/** The line without the spaces it starts with. */
const bodyOf = (line: string): string => line.slice(indentOf(line));

const HEADING = /^(#{1,6})(?:[ \t]+(.*))?$/;
const FENCE = /^(`{3,}|~{3,})(.*)$/;
const RULE = /^([-*_])([ \t]*\1){2,}[ \t]*$/;
/** A bullet — `-`, `*` or `+` — with what follows it, or nothing. */
const BULLET = /^([-*+])(?:[ \t]+(.*))?$/;
/** A number and a dot or a parenthesis, with what follows it, or nothing. */
const ORDERED = /^(\d{1,9}[.)])(?:[ \t]+(.*))?$/;

/** The item a line starts, if it starts one: its marker, and what follows it when something does. */
function itemOf(body: string): RegExpExecArray | null {
  return BULLET.exec(body) ?? ORDERED.exec(body);
}

/** The title of a heading: its closing marks of `#` are not part of it. */
function titleOf(rest: string | undefined): string {
  const title = (rest ?? '').trim();
  return title.replace(/(^|[ \t])#+$/, '$1').trim();
}

/** Whether a line closes the fence `mark` opened: the same character, as many at least, and nothing else. */
function closesFence(line: string, mark: string): boolean {
  if (indentOf(line) > 3) return false;
  const body = line.trim();
  return body.length >= mark.length && [...body].every((ch) => ch === mark[0]);
}

/**
 * Whether a line starts a block of its own — so that it is no
 * continuation of the paragraph before it. An item that holds nothing
 * cannot interrupt a paragraph; and past the cap of the nesting no line
 * starts a list.
 */
function startsBlock(body: string, depth: number): boolean {
  if (HEADING.test(body) || FENCE.test(body) || RULE.test(body)) return true;
  if (depth >= NESTED_AT_MOST) return false;
  const item = itemOf(body);
  return item !== null && item[2] !== undefined;
}

/** The blocks of lines whose indentation is already that of their container: `depth` is how many lists enclose them. */
function readBlocks(lines: string[], depth: number): Block[] {
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const body = bodyOf(lines[i]!);
    if (isBlank(body)) {
      i += 1;
      continue;
    }

    const heading = HEADING.exec(body);
    if (heading) {
      out.push({ kind: 'heading', level: heading[1]!.length, inline: readInline(titleOf(heading[2])) });
      i += 1;
      continue;
    }

    const fence = FENCE.exec(body);
    if (fence) {
      const mark = fence[1]!;
      const info = fence[2]!.trim();
      const held: string[] = [];
      i += 1;
      while (i < lines.length && !closesFence(lines[i]!, mark)) {
        // up to three spaces of indentation are the fence's own
        held.push(lines[i]!.slice(Math.min(3, indentOf(lines[i]!))));
        i += 1;
      }
      // the closing fence, when there is one: a block nobody closes runs to the end
      i += 1;
      out.push(info ? { kind: 'code', text: held.join('\n'), info } : { kind: 'code', text: held.join('\n') });
      continue;
    }

    if (RULE.test(body)) {
      out.push({ kind: 'rule' });
      i += 1;
      continue;
    }

    const item = depth < NESTED_AT_MOST ? itemOf(body) : null;
    if (item) {
      const list = readList(lines, i, ORDERED.test(body), item[1]!, depth);
      out.push(list.blocks);
      i = list.next;
      continue;
    }

    // a paragraph: the lines until one that is blank, or starts a block of its own
    const held = [body];
    i += 1;
    while (i < lines.length && !isBlank(lines[i]!) && !startsBlock(bodyOf(lines[i]!), depth)) {
      held.push(bodyOf(lines[i]!));
      i += 1;
    }
    out.push({ kind: 'paragraph', inline: readInline(held.join('\n')) });
  }
  return out;
}

/**
 * The list that starts at the item on line `at`: its items, each with the
 * blocks of its own, and where the list ends. An item holds what is
 * indented past its marker — and, while its paragraph is open, the lines
 * that follow without the indentation (a lazy continuation). A blank line
 * ends the item unless the next line is indented past the marker: then
 * the item goes on, with a block more. The list goes on while a line
 * starts an item of the same kind; any other marker starts another list.
 * `depth` is how many lists enclose this one.
 */
function readList(lines: string[], at: number, ordered: boolean, marker: string, depth: number): { blocks: List; next: number } {
  const items: Block[][] = [];
  let i = at;
  for (;;) {
    const line = lines[i]!;
    const ind = indentOf(line);
    const item = itemOf(line.slice(ind))!;
    const contentIndent = ind + item[1]!.length + 1;
    const held = [item[2] ?? ''];
    let open = (item[2] ?? '').trim() !== '';
    i += 1;

    while (i < lines.length) {
      const next = lines[i]!;
      if (isBlank(next)) {
        let after = i;
        while (after < lines.length && isBlank(lines[after]!)) after += 1;
        if (after < lines.length && indentOf(lines[after]!) >= contentIndent) {
          held.push('');
          i = after;
          open = false;
          continue;
        }
        i = after;
        break;
      }
      const indNext = indentOf(next);
      if (indNext >= contentIndent) {
        held.push(next.slice(contentIndent));
        open = true;
        i += 1;
        continue;
      }
      const body = next.slice(indNext);
      const other = itemOf(body);
      // an item that holds something starts a block, in this list or in another; one that holds nothing is no interruption
      if (other !== null && other[2] !== undefined) break;
      if (open && !startsBlock(body, depth)) {
        held.push(body);
        i += 1;
        continue;
      }
      break;
    }

    items.push(readBlocks(held, depth + 1));

    if (i >= lines.length) break;
    const next = itemOf(bodyOf(lines[i]!));
    // the list goes on with an item of its own kind: a bullet has the same marker, a number any number
    if (next === null || (ORDERED.test(bodyOf(lines[i]!)) !== ordered) || (!ordered && next[1] !== marker)) break;
  }
  return { blocks: { kind: 'list', ordered, items }, next: i };
}

// ---------------------------------------------------------------------------
// the marks of a paragraph
// ---------------------------------------------------------------------------

/** A character of punctuation, as the marks of emphasis read it: the ASCII ones, and every sign and punctuation of Unicode. */
function punctuation(ch: string): boolean {
  const code = ch.charCodeAt(0);
  return (
    (code >= 0x21 && code <= 0x2f) ||
    (code >= 0x3a && code <= 0x40) ||
    (code >= 0x5b && code <= 0x60) ||
    (code >= 0x7b && code <= 0x7e) ||
    /\p{P}|\p{S}/u.test(ch)
  );
}

const isSpace = (ch: string | undefined): boolean => ch === undefined || /\s/.test(ch);

/**
 * Where the code span opened by the run of `run` backticks at `open`
 * closes: the start of the next run of exactly that many — a run of
 * another length is inside the span. THE SPAN IS READ WITHIN THE REACH OF
 * A LINK: its closing run ends within `LINK_AT_MOST` characters of the
 * backtick that opens it, or the backticks are characters like any other
 * — with no reach, a text of runs would each be followed to its end.
 */
function codeClose(text: string, open: number, run: number): number | null {
  const limit = Math.min(text.length, open + LINK_AT_MOST);
  let at = text.indexOf('`', open + run);
  while (at !== -1 && at + run <= limit) {
    let end = at;
    while (text[end] === '`') end += 1;
    if (end - at === run) return at;
    at = text.indexOf('`', end);
  }
  return null;
}

/** The text of a code span: the end of a line is a space, and one space is taken off each side when both have one. */
function codeText(raw: string): string {
  const text = raw.replace(/\n/g, ' ');
  return text.length >= 2 && text.startsWith(' ') && text.endsWith(' ') && text.trim() !== ''
    ? text.slice(1, -1)
    : text;
}

/** The address inside the parentheses of a link: in `<…>`, whole; else up to its first space — a title after it is not read. Around it, spaces are nothing. */
function destination(inside: string): string {
  const trimmed = inside.trim();
  if (trimmed.startsWith('<')) {
    const end = trimmed.indexOf('>');
    return end === -1 ? trimmed.slice(1) : trimmed.slice(1, end);
  }
  const space = trimmed.search(/\s/);
  return space === -1 ? trimmed : trimmed.slice(0, space);
}

/** A link as it stands in a paragraph: where it ends, its text, its address. */
interface Found {
  end: number;
  text: string;
  href: string;
}

/**
 * The link that starts at the `[` on `at`: brackets balanced, then
 * parentheses balanced — and nothing when either is missing within the
 * reach of a link. `lastBracket` is where the last `](` of the paragraph
 * stands: past it no bracket opens a link, and the search is not begun.
 */
function linkAt(text: string, at: number, lastBracket: number): Found | null {
  if (at > lastBracket) return null;
  const limit = Math.min(text.length, at + LINK_AT_MOST);
  let depth = 0;
  let close = -1;
  for (let i = at; i < limit; i += 1) {
    const ch = text[i]!;
    if (ch === '\\') {
      i += 1;
    } else if (ch === '[') {
      depth += 1;
    } else if (ch === ']') {
      depth -= 1;
      if (depth === 0) {
        close = i;
        break;
      }
    }
  }
  if (close === -1 || text[close + 1] !== '(') return null;
  let parentheses = 1;
  let end = -1;
  for (let i = close + 2; i < limit; i += 1) {
    const ch = text[i]!;
    if (ch === '\\') {
      i += 1;
    } else if (ch === '(') {
      parentheses += 1;
    } else if (ch === ')') {
      parentheses -= 1;
      if (parentheses === 0) {
        end = i;
        break;
      }
    }
  }
  if (end === -1) return null;
  return { end: end + 1, text: text.slice(at + 1, close).replace(/\n/g, ' '), href: destination(text.slice(close + 2, end)) };
}

/**
 * The marks of a paragraph, read from left to right: a code span is taken
 * whole before anything else, a star opens or closes strong and emphasis
 * as it stands — flanked as CommonMark reads it —, a link is read whole,
 * and everything else is text. What nobody closes is a character: when the
 * paragraph ends, each mark still open gives itself back before what it
 * held.
 */
function readInline(text: string): Inline[] {
  const root: Inline[] = [];
  /** The tokens of each container still open: the paragraph, and the strong and the emphasis inside it. */
  const open: Inline[][] = [root];
  /** The mark that opened each container after the paragraph. */
  const marks: string[] = [];
  let held = '';
  const flush = (): void => {
    if (held === '') return;
    open[open.length - 1]!.push({ kind: 'text', text: held });
    held = '';
  };
  const lastBracket = text.lastIndexOf('](');

  let i = 0;
  while (i < text.length) {
    const ch = text[i]!;

    // an escaped character is a character
    if (ch === '\\') {
      const next = text[i + 1];
      if (next !== undefined && punctuation(next)) {
        held += next;
        i += 2;
      } else {
        held += ch;
        i += 1;
      }
      continue;
    }

    // the end of a line is a space in a paragraph
    if (ch === '\n') {
      if (!held.endsWith(' ')) held += ' ';
      i += 1;
      continue;
    }

    if (ch === '`') {
      let end = i;
      while (text[end] === '`') end += 1;
      const run = end - i;
      const close = codeClose(text, i, run);
      if (close === null) {
        held += '`'.repeat(run);
      } else {
        flush();
        open[open.length - 1]!.push({ kind: 'code', text: codeText(text.slice(end, close)) });
        end = close + run;
      }
      i = end;
      continue;
    }

    if (ch === '*') {
      let end = i;
      while (text[end] === '*') end += 1;
      const before = text[i - 1];
      const after = text[end];
      const spaceBefore = isSpace(before);
      const spaceAfter = isSpace(after);
      const punctBefore = before !== undefined && punctuation(before);
      const punctAfter = after !== undefined && punctuation(after);
      // a star opens on the left of a word and closes on its right, as CommonMark reads the flanks
      const opens = !spaceAfter && (!punctAfter || spaceBefore || punctBefore);
      const closes = !spaceBefore && (!punctBefore || spaceAfter || punctAfter);
      let count = end - i;
      while (count > 0) {
        const top = marks.length;
        const strong = marks[top - 1] === '**';
        if (top > 0 && closes && (!strong || count >= 2)) {
          flush();
          open.pop();
          marks.pop();
          count -= strong ? 2 : 1;
        } else if (opens) {
          flush();
          if (count >= 2) {
            const node: Strong = { kind: 'strong', inline: [] };
            open[top]!.push(node);
            open.push(node.inline);
            marks.push('**');
            count -= 2;
          } else {
            const node: Em = { kind: 'em', inline: [] };
            open[top]!.push(node);
            open.push(node.inline);
            marks.push('*');
            count -= 1;
          }
        } else {
          held += '*';
          count -= 1;
        }
      }
      i = end;
      continue;
    }

    // an image shows its alt as text, and is never fetched; a link keeps its address
    if ((ch === '!' && text[i + 1] === '[') || ch === '[') {
      const found = linkAt(text, ch === '!' ? i + 1 : i, lastBracket);
      if (found) {
        // the image: its alt joins the text around it
        if (ch === '!') held += found.text;
        else {
          flush();
          open[open.length - 1]!.push({ kind: 'link', text: found.text, href: found.href });
        }
        i = found.end;
        continue;
      }
    }

    held += ch;
    i += 1;
  }
  flush();

  // the marks nobody closed are characters: the innermost first, each before what it held
  while (open.length > 1) {
    const inner = open.pop()!;
    const parent = open[open.length - 1]!;
    const node = parent.pop();
    if (node?.kind === 'strong' || node?.kind === 'em') {
      parent.push({ kind: 'text', text: marks.pop()! }, ...inner);
    }
  }
  return root;
}
