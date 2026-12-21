// SPDX-License-Identifier: Apache-2.0
'use strict';

const { isDeepStrictEqual } = require('node:util');

async function snapshot(reader, cell, refs) {
  const rows = [];
  for (const { documentId, passageId } of refs) {
    const note = await reader.get(cell, passageId);
    if (note?.noteType !== 'passage' || note.id !== passageId ||
        note.extensions['x-document'] !== documentId) return null;
    const parent = await reader.get(cell, documentId);
    if (parent?.noteType !== 'document' || parent.id !== documentId) return null;
    const source = await reader.passageCitation(cell, passageId);
    if (source?.cell !== cell || source.documentId !== documentId ||
        source.passageId !== passageId ||
        source.corrected !== (note.extensions['x-corrected'] === true)) return null;
    // Strip only the exact generated footer. Never truncate a clause.
    const text = note.body.replace(/\n\n## Relations\n- part_of:: \[\[[^\n]*\]\]\n?$/, '');
    if (!text.trim()) return null;
    rows.push({ text, source, version: note.version, parentVersion: parent.version });
  }
  return rows;
}

// The host supplies the Reader, one cell and the complete selection.
// The model sees only local keys, text and correction flags, never an Engine or a lookup tool.
async function review(reader, cell, selection, classify, isCurrent = () => true) {
  if (!Array.isArray(selection) || !selection.length) return { status: 'no_selection' };
  if (selection.length > 4) return { status: 'too_large' };
  const refs = Array.from(selection, item => ({
    documentId: item?.documentId, passageId: item?.passageId,
  }));
  const valid = id => typeof id === 'string' && /^[0-7][0-9A-HJKMNP-TV-Z]{25}$/i.test(id);
  if (!cell || refs.some(r => !valid(r.documentId) || !valid(r.passageId)) ||
      new Set(refs.map(r => r.passageId)).size !== refs.length) {
    return { status: 'ambiguous_selection' };
  }

  const before = await snapshot(reader, cell, refs);
  if (!before) return { status: 'unavailable' };
  const context = before.map(({ text, source }, i) => ({
    key: 'P' + (i + 1), text, ...(source.corrected ? { corrected: true } : {}),
  }));
  // No classifier means evidence only. Do not retry failed inference as a manual read.
  let assessment = null;
  if (classify !== undefined) {
    const payload = JSON.stringify(context);
    if (Buffer.byteLength(payload) > 4096) return { status: 'too_large' };

    // A proposal, never a factual verdict. Keep every selected passage visible.
    if (!isCurrent()) return { status: 'changed' };
    const proposal = await classify(payload);
    if (!isCurrent()) return { status: 'changed' };
    const keys = proposal?.keys;
    const allowed = ['supported', 'missing', 'uncertain', 'conflicting'];
    const acceptable = allowed.includes(proposal?.assessment) && Array.isArray(keys) &&
      keys.length === context.length && context.every(row => keys.includes(row.key)) &&
      (proposal.assessment !== 'conflicting' || context.length >= 2);
    assessment = acceptable ? proposal.assessment : 'uncertain';
  }
  const after = await snapshot(reader, cell, refs);
  if (!isCurrent() || !isDeepStrictEqual(before, after)) return { status: 'changed' };
  return {
    status: 'reviewed', assessment,
    evidence: context.map((row, i) => ({ key: row.key, ...after[i] })),
  };
}

// current() is a synchronous host snapshot. A project ID is a selection,
// never a grant. Even a single available project requires a deliberate choice.
function scope(current, projectId) {
  if (typeof projectId !== 'string' || !projectId.trim()) return null;
  const { revision, groups } = current();
  if (!Number.isSafeInteger(revision) || !Array.isArray(groups)) return null;
  const matches = groups.filter(group => group?.projectId === projectId);
  if (matches.length !== 1) return null;
  const { cell, selection } = matches[0];
  if (typeof cell !== 'string' || !cell.trim() || !Array.isArray(selection)) return null;
  return { revision, cell, selection };
}

// The host issues a fresh ID when it links a source again, even if the
// project, cell and document IDs are unchanged.
function hasLink(ref) {
  return typeof ref?.linkId === 'string' && ref.linkId.trim().length > 0;
}

async function reviewProject(reader, current, projectId, classify) {
  const selected = scope(current, projectId);
  if (!selected) return { status: 'choose_project' };
  if (selected.selection.length > 4) return { status: 'too_large' };
  if (!selected.selection.every(hasLink)) return { status: 'ambiguous_selection' };
  const initial = structuredClone(selected);
  const result = await review(reader, initial.cell, initial.selection, classify,
    () => isDeepStrictEqual(initial, scope(current, projectId)));
  if (result.status !== 'reviewed') return result;
  if (!isDeepStrictEqual(initial, scope(current, projectId))) return { status: 'changed' };
  const evidence = result.evidence.map((row, i) => ({
    ...row, projectId, linkId: initial.selection[i].linkId,
  }));
  return { ...result, evidence };
}

// Reopen a client-owned evidence row. Never display cached text on failure.
async function reopenProject(reader, current, projectId, item) {
  const selected = scope(current, projectId);
  if (!selected || item?.projectId !== projectId || item.source?.cell !== selected.cell) {
    return { status: 'unavailable' };
  }
  const { documentId, passageId } = item.source;
  const matches = selected.selection.filter(ref =>
    ref?.documentId === documentId && ref?.passageId === passageId);
  if (matches.length !== 1 || !hasLink(item) || matches[0].linkId !== item.linkId) {
    return { status: 'unavailable' };
  }
  const initial = structuredClone(selected);
  const { text, source, version, parentVersion } = structuredClone(item);
  const rows = await snapshot(reader, initial.cell, [{ documentId, passageId }]);
  if (!rows) return { status: 'unavailable' };
  if (!isDeepStrictEqual(initial, scope(current, projectId)) ||
      !isDeepStrictEqual(rows[0], { text, source, version, parentVersion })) {
    return { status: 'changed' };
  }
  return { status: 'opened', ...rows[0] };
}

module.exports = { review, reviewProject, reopenProject };
