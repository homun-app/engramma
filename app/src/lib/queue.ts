// SPDX-License-Identifier: Apache-2.0

// The shape of a row of a queue, as `QueueList` shows it — and the
// actions a page hands the component. The component knows no sense of the
// word «queue»: a row is what a page built. The Home and the Queue build
// it from a proposal the API answers (`queueItem`); the day notes go out
// to a shared cell, a page will build it from a note, and the component
// will show that all the same — the same look, the same speed of decision.
// Nothing here looks at a page or at a server: functions over the types of
// the document alone.

import type { components } from '../api/schema';
import type { Key } from '../i18n';
import { firstLine } from './graph';

type Out = components['schemas'];

/** One thing that waits to be decided: a row of a queue. */
export interface QueueItem {
  /** What tells it from every other row: the id a write on it takes — and the id of its note, the server says the same of a proposal. */
  id: string;
  /** The text it carries, whole: what a person reads, and what an edit starts from. */
  text: string;
  /** Its name, when it has one of its own; else the first line of the text is. */
  title?: string;
  /** Who asks. */
  who: string;
  /** Why they ask. */
  why?: string;
  /** How sure they are (`stated`, `inferred`, `external`…). */
  confidence?: string;
  /** Whether it corrects a thing that is already kept. */
  correction?: boolean;
  /** What it corrects, when it corrects a thing: the text that thing has now. Absent when that thing is gone. */
  before?: string;
  /** Why an automatic review did not decide, in the engine's words. */
  reviewError?: string;
  /** What it is: the type of the note it carries (`fact`, `person`…). */
  kind?: string;
}

/** What a row offers: a button, named in the language in use, with its tone. `ok` is the primary button, the others the quiet one. */
export interface QueueAction {
  /** `edit` is the one the component knows: it opens the text. Every other is a button that hands itself on. */
  id: 'accept' | 'reject' | 'edit';
  label: Key;
  tone: 'ok' | 'no' | 'edit';
}

/** What an action carries: `text` with an edit — the text the note will have — and `reason`, for the story of the decision. */
export interface QueuePayload {
  text?: string;
  reason?: string;
}

export const ACCEPT: QueueAction = { id: 'accept', label: 'proposal.accept', tone: 'ok' };
export const REJECT: QueueAction = { id: 'reject', label: 'proposal.reject', tone: 'no' };
export const EDIT: QueueAction = { id: 'edit', label: 'proposal.edit', tone: 'edit' };

/** The two decisions of the Home. */
export const DECIDE: QueueAction[] = [ACCEPT, REJECT];
/** The three of the Queue: the same, and the way to edit. */
export const DECIDE_AND_EDIT: QueueAction[] = [ACCEPT, REJECT, EDIT];

/** A proposal of the queue as a row shows it. What the API says of its state, its client and its times stays out of the row. */
export function queueItem(proposal: Out['ProposalOut']): QueueItem {
  // what is not there is no field at all — never a field holding nothing
  const title = proposal.note.title?.trim();
  const why = proposal.reason?.trim();
  return {
    id: proposal.id,
    text: proposal.note.body,
    ...(title ? { title } : {}),
    who: proposal.proposer,
    ...(why ? { why } : {}),
    confidence: proposal.note.confidence,
    correction: proposal.mode === 'supersede',
    ...(proposal.target_text ? { before: proposal.target_text } : {}),
    ...(proposal.review_error ? { reviewError: proposal.review_error } : {}),
    kind: proposal.note.type,
  };
}

/** The proposals of the queue as its rows, in their order. */
export function queueItems(proposals: Out['ProposalOut'][]): QueueItem[] {
  return proposals.map(queueItem);
}

/** The name of a row: its title, else the first line of its text. */
export function queueName(item: QueueItem): string {
  return item.title ?? firstLine(item.text);
}
