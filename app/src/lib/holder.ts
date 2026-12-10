// SPDX-License-Identifier: Apache-2.0

/**
 * Who holds a grant, in words a person reads. The registry names a holder
 * by a subject — `tool:<id>`, `mcp:<label>`, `host:*`, `homun:<name>` —
 * and a `tool:` id is a hash nobody can tell apart. The page says the
 * name of the tool instead, its label in title case («claude-code» is
 * «Claude Code»), and keeps the subject under it, small, for whoever
 * needs the exact one.
 */

/** A tool of the registry, as the grants view lists it: what a `tool:` subject is resolved by. */
export interface Tool {
  id: string;
  label: string;
}

/** The name of a holder: `everyone` for `host:*` — the page says it in its language —, else a name. */
export type Holder = { kind: 'everyone' } | { kind: 'named'; name: string };

/** A label in title case: `claude-code` → `Claude Code`, `cursor` → `Cursor`. */
export function titled(label: string): string {
  return label
    .split(/[-_\s]+/)
    .filter((word) => word.length > 0)
    .map((word) => word[0]!.toUpperCase() + word.slice(1))
    .join(' ');
}

/** Who a subject is: the tool's label for `tool:<id>`, the label for `mcp:<label>`, everyone for `host:*`, the subject itself otherwise. */
export function holderOf(subject: string, tools: readonly Tool[]): Holder {
  if (subject === 'host:*') return { kind: 'everyone' };
  if (subject.startsWith('tool:')) {
    const tool = tools.find((one) => one.id === subject);
    if (tool && tool.label.trim()) return { kind: 'named', name: titled(tool.label) };
  }
  if (subject.startsWith('mcp:') && subject.length > 4) return { kind: 'named', name: titled(subject.slice(4)) };
  return { kind: 'named', name: subject };
}

/** A subject short enough to sit under a name: the id of a tool cut to its first twelve characters. */
export function subjectInBrief(subject: string): string {
  return subject.startsWith('tool:') && subject.length > 17 ? `${subject.slice(0, 17)}…` : subject;
}
