// SPDX-License-Identifier: Apache-2.0

// Every note of the memory, page after page, up to a number: what the
// graph of the notes draws. The engine lists them by id; a page that is
// not full is the last, and a cursor given twice would read a page twice.

import type { components } from '../api/schema';

type NoteOut = components['schemas']['NoteOut'];
type NotesOut = components['schemas']['NotesOut'];

/** The size of a page the graph asks for: the most the server gives. */
export const PAGE = 200;

/** The notes, page after page from the first, until `most` or the last page. */
export async function allNotes(page: (cursor: string | undefined) => Promise<NotesOut>, most: number): Promise<NoteOut[]> {
  const all: NoteOut[] = [];
  let cursor: string | undefined;
  do {
    const answer = await page(cursor);
    all.push(...answer.notes);
    const next = answer.notes.length < PAGE ? undefined : (answer.next_cursor ?? undefined);
    cursor = next === cursor ? undefined : next;
  } while (cursor !== undefined && all.length < most);
  return all.slice(0, most);
}
