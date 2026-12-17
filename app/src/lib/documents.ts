// SPDX-License-Identifier: Apache-2.0

// Pure helpers for the Documents section, the Document Viewer, and grouped
// passage citations in Search. Kept separate from `.svelte` components so
// every transformation is testable in isolation.

import type { components } from '../api/schema';

type Out = components['schemas'];
export type HitOut = Out['HitOut'];
export type PassageOut = Out['PassageOut'];
export type AnchorMetaOut = Out['AnchorMetaOut'];
export type DocumentSummaryOut = Out['DocumentSummaryOut'];
export type DocumentDetailOut = Out['DocumentDetailOut'];

/** One grouped cluster of passage search hits belonging to the same document. */
export interface PassageGroup {
  key: string;
  cell: string;
  documentId: string | null;
  documentTitle: string;
  topScore: number;
  hits: HitOut[];
}

/** One normalised `[0..1]` bounding box on a specific PDF page, tied to its passage. */
export interface PageBox {
  key: string;
  passageId: string;
  order: number;
  x: number;
  y: number;
  width: number;
  height: number;
  section: string | null;
}

/** Format a byte count into a short human-readable string (`512 B`, `12.4 KB`, `3.2 MB`). */
export function formatBytes(bytes: number): string {
  const kb = 1024;
  const mb = 1024 * 1024;
  const gb = 1024 * 1024 * 1024;
  if (bytes >= gb) return `${(bytes / gb).toFixed(1)} GB`;
  if (bytes >= mb) return `${(bytes / mb).toFixed(1)} MB`;
  if (bytes >= kb) return `${(bytes / kb).toFixed(1)} KB`;
  return `${bytes} B`;
}

/** Strip the trailing `## Relations` section from a passage body for display. */
export function stripRelations(body: string): string {
  const lines = body.split('\n');
  let cut = -1;
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i]!.trim();
    if (trimmed === '## Relations' || trimmed === '# Relations') {
      cut = i;
    } else if (trimmed.startsWith('# ') || trimmed.startsWith('## ')) {
      cut = -1;
    }
  }
  const kept = cut === -1 ? lines : lines.slice(0, cut);
  return kept.join('\n').trim();
}

/** Format a short, readable location label from a passage's `AnchorMetaOut`. */
export function anchorLocation(anchor: AnchorMetaOut | null | undefined): string | null {
  if (!anchor) return null;
  const primary = anchor.primary;
  if (primary.page != null) {
    const pages = [primary.page, ...anchor.extra.map((e) => e.page).filter((p): p is number => p != null)];
    const min = Math.min(...pages);
    const max = Math.max(...pages);
    return max > min ? `pp. ${min}–${max}` : `p. ${primary.page}`;
  }
  const loc = primary.locator?.trim();
  return loc ? loc : null;
}

/** Maximum character length of the document title shown inside a citation chip. */
export const CHIP_TITLE_MAX_CHARS = 32;

/** Structured parts of a single-line citation pill chip in Search. */
export interface CiteChip {
  /** Shortened document title (<= 32 chars with ellipsis when truncated). */
  title: string;
  /** Page (`p. 38`) or format-specific locator (`slide 2`, `Sheet1!A1:C10`), if any. */
  location: string | null;
  /** Section title, omitted when absent or redundant with document/locator. */
  section: string | null;
  /** Joined single-line label `<title> · <location> · <section>`. */
  label: string;
  /** Complete citation (with full document title & section) for `title=` and `aria-label`. */
  full: string;
}

/** Shorten a document title to at most `maxChars` characters with `…` on a clean boundary. */
export function shortenChipTitle(title: string, maxChars = CHIP_TITLE_MAX_CHARS): string {
  const trimmed = title.trim();
  const chars = Array.from(trimmed);
  if (chars.length <= maxChars || maxChars < 2) return trimmed;
  const limit = maxChars - 1;
  let cut = limit;
  const nextIsSpace = /\s/.test(chars[limit] ?? '');
  if (!nextIsSpace) {
    let lastSpace = -1;
    for (let i = limit - 1; i > Math.floor(limit / 2); i -= 1) {
      if (/\s/.test(chars[i]!)) {
        lastSpace = i;
        break;
      }
    }
    if (lastSpace > 0) cut = lastSpace;
  }
  const head = chars.slice(0, cut).join('').trimEnd();
  return `${head}…`;
}

/**
 * Build the structured parts of a single-line citation chip:
 * `<short title> · p. 38 · <section>`, omitting `section` when absent or
 * redundant, while keeping the full title and citation in `full` for `title=` / `aria-label`.
 */
export function citeChip(hit: HitOut): CiteChip {
  const cite = hit.cite;
  if (!cite) {
    const raw = (hit.citation ?? hit.note.title ?? hit.note.id).trim();
    const short = shortenChipTitle(raw);
    return { title: short, location: null, section: null, label: short, full: raw };
  }

  const title = shortenChipTitle(cite.document);
  const location =
    cite.page != null
      ? `p. ${cite.page}`
      : cite.locator && cite.locator.trim() !== ''
        ? cite.locator.trim()
        : null;

  const rawSection = cite.section?.trim() ?? '';
  const dupDoc = rawSection === cite.document.trim();
  const dupSheetLocator =
    location !== null &&
    (location === rawSection ||
      location.startsWith(`${rawSection}!`) ||
      location.startsWith(`'${rawSection}'!`));
  const section = rawSection !== '' && !dupDoc && !dupSheetLocator ? rawSection : null;

  const parts = [title, location, section].filter((p): p is string => Boolean(p));
  const label = parts.join(' · ');
  const full =
    hit.citation?.trim() ||
    [cite.document.trim(), location, section].filter((p): p is string => Boolean(p)).join(' · ');

  return { title, location, section, label, full };
}

/**
 * Format the clickable citation chip label for a passage hit, e.g.
 * `"Contratto Acme.pdf · p. 4 · Recesso"` or `"Budget.xlsx · Sheet1!A1:C10"`.
 */
export function citeChipLabel(hit: HitOut): string {
  return citeChip(hit).label;
}

/**
 * Group `passage` search hits by document, preserving the order of each
 * document's highest-scoring passage.
 */
export function groupPassageHits(hits: readonly HitOut[]): PassageGroup[] {
  const byKey = new Map<string, PassageGroup>();
  const groups: PassageGroup[] = [];
  for (const hit of hits) {
    if (hit.kind !== 'passage') continue;
    const docId = hit.cite?.document_id ?? null;
    const docTitle = hit.cite?.document ?? hit.note.title ?? hit.note.source;
    const key = `${hit.cell}:${docId ?? docTitle}`;
    let group = byKey.get(key);
    if (!group) {
      group = {
        key,
        cell: hit.cell,
        documentId: docId,
        documentTitle: docTitle,
        topScore: hit.score,
        hits: [],
      };
      byKey.set(key, group);
      groups.push(group);
    }
    group.hits.push(hit);
    if (hit.score > group.topScore) group.topScore = hit.score;
  }
  return groups;
}

/**
 * Collect every normalised `[0..1]` bounding box that lies on `page` across all
 * passages (both primary anchors and cross-page extra anchors).
 */
export function boxesForPage(passages: readonly PassageOut[], page: number): PageBox[] {
  const out: PageBox[] = [];
  for (const passage of passages) {
    if (!passage.anchor) continue;
    const points = [passage.anchor.primary, ...passage.anchor.extra];
    for (let i = 0; i < points.length; i += 1) {
      const point = points[i]!;
      if (point.page !== page || !point.bbox || point.bbox.length !== 4) continue;
      const [rawX0, rawY0, rawX1, rawY1] = point.bbox as [number, number, number, number];
      const x0 = Math.max(0, Math.min(1, Math.min(rawX0, rawX1)));
      const y0 = Math.max(0, Math.min(1, Math.min(rawY0, rawY1)));
      const x1 = Math.max(0, Math.min(1, Math.max(rawX0, rawX1)));
      const y1 = Math.max(0, Math.min(1, Math.max(rawY0, rawY1)));
      const width = Math.max(0.004, x1 - x0);
      const height = Math.max(0.004, y1 - y0);
      out.push({
        key: `${passage.id}:${i}`,
        passageId: passage.id,
        order: point.order,
        x: x0,
        y: y0,
        width,
        height,
        section: passage.section ?? null,
      });
    }
  }
  return out;
}

/** First 1-based page number associated with a passage, if any. */
export function passagePage(passage: PassageOut | undefined): number | null {
  if (!passage?.anchor) return null;
  if (passage.anchor.primary.page != null) return passage.anchor.primary.page;
  for (const extra of passage.anchor.extra) {
    if (extra.page != null) return extra.page;
  }
  return null;
}

/** Whether a string looks like an HTTP(S) URL. */
export function isHttpUrl(input: string): boolean {
  const trimmed = input.trim();
  return trimmed.startsWith('http://') || trimmed.startsWith('https://');
}

/** Build a clean download filename from a document summary. */
export function originalFilename(doc: DocumentSummaryOut): string {
  const raw = doc.source.startsWith('file:') ? doc.source.slice('file:'.length).trim() : doc.title;
  const clean = raw.replace(/[/\\]/g, '_').trim() || 'document';
  const ext = doc.kind === 'file' ? '' : `.${doc.kind}`;
  if (ext && !clean.toLowerCase().endsWith(ext)) return `${clean}${ext}`;
  return clean;
}

/** One-based page numbers. Older imports have no assessment. */
export function ocrPages(kinds: string[] = []): number[] {
  return kinds.flatMap((kind, i) => kind === 'scan' || kind === 'marginal' ? [i + 1] : []);
}
