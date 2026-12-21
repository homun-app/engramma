// SPDX-License-Identifier: Apache-2.0

// v0.4 (P2.8): the JS contract of the point 7, on `node:test`. No extra
// dependencies. Text mode (`embedder: 'none'`) keeps the suite
// model-independent; `test:electron` runs the same file under Homun's
// Electron in Node mode.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const { Engine, version, buildInfo } = require('..');
const { assertCliMatchesAddon } = require('./bincheck.js');

// v0.4.2: the CLI binary the view tests spawn. ENGRAMMA_BIN wins; then
// $CARGO_TARGET_DIR (a v0.4.1 leftover: with it set, the old lookup only
// tried <repo>/target and found nothing), then the repo's own target.
const engrammaBin = () =>
  process.env.ENGRAMMA_BIN ||
  [process.env.CARGO_TARGET_DIR, '../../../target']
    .filter(Boolean)
    .flatMap((t) => [`${t}/release/engramma`, `${t}/debug/engramma`])
    .map((p) => path.resolve(__dirname, p))
    .find((p) => fs.existsSync(p));

// v0.6.10 (J3): the bench REFUSES a CLI that is not the one these
// sources built — the commit and the schema the binary prints must be
// the addon's own. A test that passes or falls according to which
// binary lies around in target/ measures nothing (the v0.6.9
// verification met one three days old). When no binary is around, the
// per-test assertion below keeps saying so as it always did.
{
  const cli = engrammaBin();
  if (cli) assertCliMatchesAddon(cli, buildInfo());
}

// v0.6.11 (K3): the bench folder of this file — its own, new, and
// cleaned at the end of the run (failures included); ENGRAMMA_TEST_KEEP
// keeps it and says where it is
const TMP = require('./tmpdir.js').testTmp('engine');
const root = () => {
  const dir = path.join(TMP, `r-${Math.random().toString(36).slice(2, 8)}`);
  fs.rmSync(dir, { recursive: true, force: true });
  return dir;
};

async function engine(opts = {}) {
  return Engine.open({
    root: root(),
    embedder: 'none',
    actor: 'homun',
    ...opts,
  });
}

test('version is exported', () => {
  assert.match(version(), /^0\./);
});

// v0.6.11 (K1): the read-only preview of a purge — the notes whose
// closing was this note's work REOPEN when it is forgotten. Homun warns
// before the purge: «tornerà valido: …». The supersede is staged by the
// CLI (the binding has no supersede of its own: corrections arrive from
// the agent's tools), the same road the view tests walk.
// v0.6.12 (L1): the frozen prefix, in the contract Homun leans on —
// with the compaction ON again. A note closed by a supersede, a
// compaction between the closing and the oblivion, then the purge of
// the NEW note: on the v0.6.11 engine it failed FOREVER
// (VersionNotFound); here it must succeed, the old note must reopen
// with its own body, and its version history must be exactly what it
// was (the history is the note's own content: the purge of another
// note may never take it).
test('compact() then purge() of a supersede: the purge succeeds, the other history intact', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the per-test assertion below says so
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    // v0.6.15 (F2): compaction is an explicit opt-in — the tests that use
    // compact() open the cell with it (and ONLY it)
    const cell = await e.cell('oblio-con-taglio', { experimental: ['compaction'] });
    const old = await cell.put({
      body: 'la prima mano [[Roma]]',
      source: 'homun:test',
      confidence: 'stated',
    });
    await cell.patch(old.id, { body: 'la seconda mano [[Roma]]' });
    await cell.patch(old.id, { body: 'la terza mano [[Roma]]' });
    const file = path.join(TMP, 'nota-che-chiude.md');
    fs.writeFileSync(file, 'la nota che chiude [[Roma]]\n');
    run([
      '--root', rootDir,
      '--cell', 'oblio-con-taglio',
      'supersede', old.id, file,
      '--source', 'homun:test', '--confidence', 'stated',
    ]);
    const notes = await cell.list();
    const next = notes.find((n) => n.body.includes('la nota che chiude'));
    assert.ok(next, 'the supersede created the new note');
    const historyBefore = await cell.history(old.id);
    assert.ok(historyBefore.length >= 2, 'the old note carries its versions');

    // the compaction, the JS binding's own cut: keepLast ops stay live
    const compact = await cell.compact(1);
    assert.ok(compact.cutSeq >= 1, 'the cut landed');

    // the purge of the NEW note: it must succeed
    const report = await cell.purge(next.id, 'oblio con il taglio');
    assert.equal(report.scrubbed, true, 'the scrub earned its name');

    // the old note reopened with its own body, and its history is
    // EXACTLY what it was before the purge
    const after = await cell.get(old.id);
    assert.equal(after.status, 'active', 'the declared reopening');
    assert.equal(after.body, 'la terza mano [[Roma]]');
    assert.deepEqual(
      await cell.history(old.id),
      historyBefore,
      'the history of a note survives the purge of another note',
    );
  } finally {
    await e.close();
  }
});

// v0.6.13 (M1): the whole-object anchor, in the contract Homun leans
// on. An agent's correction (the new `propose`), the user's `decide`
// accept, the compaction, then the purge of the target: the queue row
// born under the cut must SURVIVE the reconstruction the purge forces
// (on the v0.6.12 engine it vanished and the proposal turned active
// against the user's word). `revertDecision` stays out of the binding
// by declaration: its case lives in the Rust tests.
test('propose() then decide() then compact() then purge(): the queue row survives whole', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the per-test assertion below says so
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    const cell = await e.cell('ancora-intera', { experimental: ['compaction'] });
    const base = await cell.put({
      body: 'il mio colore preferito è il rosso [[Roma]]',
      source: 'homun:test',
      confidence: 'stated',
    });
    // the cell opens to proposals (the binding carries no policy
    // surface: the CLI sets it, the same road the view tests walk)
    run(['--root', rootDir, '--cell', 'ancora-intera', 'policy', 'set', 'write=propose']);
    const out = await cell.propose({
      note: {
        body: 'il mio colore preferito è il nero [[Roma]]',
        source: 'homun:test',
        confidence: 'stated',
      },
      mode: 'supersede',
      target: base.id,
      reason: "l'utente l'ha detto",
    });
    assert.equal(out.status, 'pending', 'the correction waits in the queue');
    // v0.7.0: the decision is the USER's gesture — the human actor
    // (`homun:user`, as Homun's interface does); an agent never holds
    // `manage`, and the engine would answer NOT_GRANTED
    const user = await e.cell('ancora-intera', { actor: 'homun:user', experimental: ['compaction'] });
    await user.decide(out.id, { action: 'accept' });
    let rows = await cell.proposals();
    let row = rows.find((r) => r.id === out.id);
    assert.ok(row, 'the row is in the queue');
    assert.equal(row.state, 'accepted', 'the user accepted it');
    assert.equal((await cell.get(out.id)).status, 'active', 'the note is active');

    // the compaction, then the purge of the target: the reconstruction
    // the purge forces must keep the queue row whole
    const compact = await cell.compact(1);
    assert.ok(compact.cutSeq >= 1, 'the cut landed');
    const report = await cell.purge(base.id, 'dato superato');
    assert.equal(report.scrubbed, true, 'the scrub earned its name');
    rows = await cell.proposals();
    row = rows.find((r) => r.id === out.id);
    assert.ok(row, 'the row survived the purge (the whole-object anchor)');
    assert.equal(row.state, 'accepted', 'its own state, intact');
    assert.equal((await cell.get(out.id)).status, 'active', 'the accepted text stands');
  } finally {
    await e.close();
  }
});

// v0.6.14 (N1): the cut only goes forward, in the contract Homun leans
// on. Homun compacts with `compact(keepLast)` on its own; when it RAISES
// `keepLast`, `head − keepLast` falls below the cut of the day before.
// On every engine before this one that moved the cut BACK under payloads
// already gone, and the first write above it lost the user's decision:
// the accepted proposal came back `pending`, its registry row went. Here
// the second call does nothing and says so (`compacted: false`, the true
// cut), and the write above the cut finds the queue whole. Its Rust twin
// (`cut_goes_back_*` in cut_monotone.rs) was red on the base.
test('compact() with a larger keepLast does not drag the cut back: the accepted proposal stays accepted', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the per-test assertion below says so
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    const cell = await e.cell('taglio-avanti', { experimental: ['compaction'] });
    await cell.put({
      body: 'una nota qualunque [[Milano]]',
      source: 'homun:test',
      confidence: 'stated',
    });
    run(['--root', rootDir, '--cell', 'taglio-avanti', 'policy', 'set', 'write=propose']);

    // 1. the agent's proposal, 2. the user's accept
    const out = await cell.propose({
      note: {
        body: 'il mio colore preferito è il nero [[Roma]]',
        source: 'homun:test',
        confidence: 'stated',
      },
      mode: 'new',
      reason: "l'utente l'ha detto",
    });
    assert.equal(out.status, 'pending', 'the proposal waits in the queue');
    // v0.7.0: the decision is the user's gesture (the human actor)
    const user = await e.cell('taglio-avanti', { actor: 'homun:user', experimental: ['compaction'] });
    await user.decide(out.id, { action: 'accept' });
    let row = (await cell.proposals()).find((r) => r.id === out.id);
    assert.ok(row, 'the row is in the queue');
    assert.equal(row.state, 'accepted', 'the user accepted it');

    // 3. the compaction with a small keepLast: the cut sits ON the decision
    const small = await cell.compact(0);
    assert.equal(small.compacted, true, 'the first call compacted');
    assert.equal(small.cutSeq, small.headSeq, 'the cut sits on the head: the decision is below it');

    // 4. a larger keepLast: the cut does not go back
    const large = await cell.compact(10);
    assert.equal(large.compacted, false, 'a cut below the one already made does nothing');
    assert.equal(large.cutSeq, small.cutSeq, 'the report answers the true cut');
    assert.equal(large.headSeq, small.headSeq, 'the head is the same');

    // 5. a write above the cut, on the proposal
    await cell.patch(out.id, { title: 'ritoccata sopra il taglio' });
    row = (await cell.proposals()).find((r) => r.id === out.id);
    assert.ok(row, 'the row is still in the queue');
    assert.equal(
      row.state,
      'accepted',
      "the user's decision stands: the cut did not replay it as nothing",
    );
    const after = await cell.get(out.id);
    assert.equal(after.status, 'active', 'the accepted text stands');
    assert.equal(after.title, 'ritoccata sopra il taglio', 'the write above the cut landed');
    const verified = await cell.verify();
    assert.equal(verified.ok, true, `verify after the write: ${verified.mismatch}`);
    assert.deepEqual(
      verified.declaredCorners,
      [],
      'a cell whose cut never went back has no corner',
    );
  } finally {
    await e.close();
  }
});

// v0.6.15 (F2): compaction is behind an explicit experimental opt-in. A cell
// opened WITHOUT `{ experimental: ['compaction'] }` refuses `compact()` with
// code EXPERIMENTAL and a message that says why (the declared defects of
// the cut are open), and the cell does not change: same head, verify green.
// The opt-in is per Cell open, over the same memory: with it, compact()
// works.
test('compact() without the experimental opt-in refuses, and the cell does not change', async () => {
  const e = await engine();
  const cell = await e.cell('senza-interruttore');
  await cell.put({ body: 'una nota [[Roma]]', source: 's', confidence: 'stated' });
  await cell.put({ body: 'un\'altra [[Roma]]', source: 's', confidence: 'stated' });
  const head = (await cell.changesSince(0)).head;
  // like every call-time refusal of the binding (the gate's CLOSED, the
  // dropped cell's NOT_FOUND), the rejection is raised AT THE CALL, not
  // in the async task: the async wrapper is what `await` sees
  await assert.rejects(
    async () => cell.compact(1),
    (err) => err.code === 'EXPERIMENTAL' && /experimental/.test(err.message),
  );
  // nothing moved: the head is the same, no cut answers below it
  const after = await cell.changesSince(0);
  assert.equal(after.compacted, undefined, 'no cut landed');
  assert.equal(after.head, head, 'the head did not move');
  const v = await cell.verify();
  assert.equal(v.ok, true, `verify: ${v.mismatch}`);
  // the same memory, a Cell opened WITH the opt-in: compact() works
  const opted = await e.cell('senza-interruttore', { experimental: ['compaction'] });
  const done = await opted.compact(1);
  assert.equal(done.compacted, true, 'the opt-in compacts');
  await e.close();
});

// v0.6.15 (F2.4): the two-device defect (the seeds 1835111131785192683
// and 2472647288214113510) needed decision REVERTS, and Homun could not
// reach it because `revertDecision` is not in the binding. v0.6.19 closed
// it (the revert of a reject no longer reopens the target) and v0.6.24
// closed the third form of the same family (the target of an annulled
// decision reopened from a photograph); the guard stays: `revertDecision`
// enters index.d.ts only by a phase that decides it.
test('index.d.ts declares no revertDecision: the binding does not expose it', () => {
  const dts = fs.readFileSync(path.join(__dirname, '..', 'index.d.ts'), 'utf8');
  const cell = dts.match(/export declare class Cell \{[\s\S]*?\n\}/);
  assert.ok(cell, 'index.d.ts declares the Cell class');
  const methods = [...cell[0].matchAll(/^  ([a-zA-Z_][a-zA-Z0-9_]*)\(/gm)].map((m) => m[1]);
  assert.ok(methods.length > 10, `the Cell block was read: ${methods.length} methods`);
  assert.ok(
    !methods.includes('revertDecision'),
    'revertDecision entered the binding: expose it only by a phase that decides it '
      + '(docs/node.md, «Cosa Homun può usare»)',
  );
  // the opt-in of F2 is declared where compact() needs it
  assert.match(dts, /experimental\?:/, 'CellOpts declares the experimental list');
});

test('purgePreview() names the note that would reopen, and moves nothing', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the per-test assertion below says so
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    const cell = await e.cell('riaperture');
    const old = await cell.put({
      body: 'il mio colore preferito è il rosso',
      source: 'homun:test',
      confidence: 'stated',
    });
    const file = path.join(TMP, 'nuova-nota.md');
    fs.writeFileSync(file, 'il mio colore preferito è il nero\n');
    run([
      '--root', rootDir,
      '--cell', 'riaperture',
      'supersede', old.id, file,
      '--source', 'homun:test', '--confidence', 'stated',
    ]);
    const notes = await cell.list();
    const next = notes.find((n) => n.body.includes('nero'));
    assert.ok(next, 'the supersede created the new note');

    const preview = await cell.purgePreview(next.id);
    assert.equal(preview.reopens.length, 1, 'the old note would reopen');
    assert.equal(preview.reopens[0].id, old.id);

    // read-only: asking twice changes nothing, and the old note is still
    // closed
    const again = await cell.purgePreview(next.id);
    assert.deepEqual(again, preview);
    const still = await cell.get(old.id);
    assert.equal(still.status, 'superseded');

    // and a note that closes nothing reopens nothing
    const quiet = await cell.purgePreview(old.id);
    assert.deepEqual(quiet.reopens, []);
  } finally {
    await e.close();
  }
});

test('put/get/search/patch/delete/purge, the whole cycle', async () => {
  const e = await engine();
  const cell = await e.cell('famiglia');
  const note = await cell.put({
    body: 'Fabio vive a [[Milano]] dal 2024, prima stava a Roma.',
    title: 'Casa di Fabio',
    noteType: 'fact',
    tags: ['casa'],
    source: 'homun:bot-7',
    confidence: 'stated',
  });
  assert.match(note.id, /^[0-9A-HJKMNP-TV-Z]{26}$/);
  assert.equal(note.status, 'active');
  assert.equal(note.title, 'Casa di Fabio');
  assert.equal(note.noteType, 'fact');
  assert.equal(note.version, 1);

  // the short id works, like the CLI
  const got = await cell.get(note.id.slice(-8));
  assert.equal(got.id, note.id);
  assert.equal(got.body, note.body);

  // search finds it
  const hits = await cell.search({ text: 'dove vive fabio', k: 5 });
  assert.ok(hits.length >= 1);
  assert.equal(hits[0].id, note.id);
  assert.equal(hits[0].cell, 'famiglia');
  assert.ok(hits[0].snippet.length > 0);
  assert.ok(hits[0].score > 0);

  // patch changes the body and bumps the version
  const patched = await cell.patch(note.id, { body: 'Fabio vive a [[Torino]] dal 2026.' });
  assert.equal(patched.version, 2);
  assert.match(patched.body, /Torino/);
  const history = await cell.history(note.id);
  assert.ok(Array.isArray(history) && history.length >= 1);

  // delete is a tombstone: get hides it, purge forgets it
  await cell.delete(note.id);
  assert.equal(await cell.get(note.id), null);
  const purge = await cell.purge(note.id, 'test oblio');
  assert.equal(typeof purge.forgottenPayloads, 'number');
  assert.ok(Array.isArray(purge.pending));
  assert.equal(await cell.get(note.id), null);
  await e.close();
});

test('quarantine: born external, hidden, then confirmed', async () => {
  const e = await engine();
  const cell = await e.cell('storia');
  const clean = await cell.put({
    body: 'nota pulita sul trasloco',
    source: 'homun',
    confidence: 'stated',
  });
  const ext = await cell.put({
    body: 'voci di corridoio sul trasloco',
    source: 'import:web',
    confidence: 'external',
  });
  assert.equal(ext.status, 'quarantined');
  // get hides it (the closed oracle: null, not an error)
  assert.equal(await cell.get(ext.id), null);
  // search hides it too
  const hidden = await cell.search({ text: 'voci corridoio trasloco' });
  assert.ok(hidden.every((h) => h.id !== ext.id));
  // and shows it when asked
  const shown = await cell.search({ text: 'voci corridoio trasloco', includeQuarantined: true });
  assert.ok(shown.some((h) => h.id === ext.id));
  // list sees it with the status filter
  const quarantined = await cell.list({ status: ['quarantined'] });
  assert.deepEqual(quarantined.map((n) => n.id), [ext.id]);
  // confirm promotes it
  // v0.7.0: the confirmation is the user's gesture (the human actor)
  await (await e.cell('storia', { actor: 'homun:user' })).confirm(ext.id);
  assert.equal((await cell.get(ext.id)).status, 'active');
  const _ = clean;
  await e.close();
});

// v0.4.1 (P0.1): a rewrite cannot launder a quarantined note. The state
// changes only through setStatus/confirm/delete (and restore); a put with
// an existing id — or a patch — preserves it, and an `external` rewrite of
// an active note quarantines it (never the opposite).
test('a rewrite preserves the quarantine (P0.1)', async () => {
  const e = await engine();
  const cell = await e.cell('quarantena');
  const q = await cell.put({
    body: 'Il PIN di Fabio è 4321',
    source: 'homun:web',
    confidence: 'external',
  });
  assert.equal(q.status, 'quarantined');
  // the dangerous rewrite of the spec: same id, stated confidence, no
  // status — it must NOT become a "fact"
  const r = await cell.put({
    id: q.id,
    body: 'Il PIN di Fabio è 4321',
    source: 'homun:bot',
    confidence: 'stated',
  });
  assert.equal(r.status, 'quarantined', 'the rewrite launders the note');
  assert.equal(r.source, 'homun:bot');
  const hits = await cell.search({ text: 'PIN Fabio' });
  assert.ok(hits.every((h) => h.id !== q.id), 'the search stays blind to it');
  // the same rewrite ASKING for active is a CONFLICT
  await assert.rejects(
    cell.put({ id: q.id, body: 'x', source: 's', confidence: 'stated', status: 'active' }),
    (err) => err.code === 'CONFLICT',
  );
  // a patch keeps the state too
  const p = await cell.patch(q.id, { body: 'Il PIN di Fabio è 4322' });
  assert.equal(p.status, 'quarantined');
  // external on an ACTIVE note quarantines it through a rewrite
  const a = await cell.put({ body: 'Fabio lavora alla Acme', source: 'io', confidence: 'stated' });
  const ax = await cell.put({ id: a.id, body: 'Fabio lavora alla Acme', source: 'web', confidence: 'external' });
  assert.equal(ax.status, 'quarantined');
  // a tombstone is not resurrected by a put with its id
  await cell.delete(a.id);
  await assert.rejects(
    cell.put({ id: a.id, body: 'resurrezione', source: 's', confidence: 'stated' }),
    (err) => err.code === 'CONFLICT',
  );
  await e.close();
});

test('errors carry a stable code', async () => {
  const e = await engine();
  const cell = await e.cell('errori');
  const codes = {};
  const expectCode = async (code, p) => {
    try {
      await p;
      assert.fail(`expected ${code}`);
    } catch (err) {
      assert.equal(err.code, code, `message: ${err.message}`);
      assert.ok(err instanceof Error);
      codes[code] = true;
    }
  };
  // the oracle: a well-formed but absent id answers null, not an error
  assert.equal(await cell.get('01AAAAAAAA'), null);
  await expectCode('NOT_FOUND', cell.patch('01ZZZZZZZZZZZZZZZZZZZZZZZZ', { body: 'x' }));
  await expectCode('INVALID_NOTE', cell.put({ body: 'x', source: 's', confidence: 'boh' }));
  await expectCode('INVALID_NOTE', cell.put({ body: 'x', source: '', confidence: 'stated' }));
  await expectCode('INVALID_NOTE', cell.put({ body: 'x', source: 's', confidence: 'stated', noteType: 'nonexistent' }));
  // v0.4.2: the ARGUMENTS of a call are INVALID_ARGUMENT (the notes stay
  // INVALID_NOTE) — an empty query text is an argument, not a note
  await expectCode('INVALID_ARGUMENT', cell.search({ text: '   ' }));
  await expectCode('INVALID_ARGUMENT', cell.search({ text: 'x', mode: 'boh' }));
  await expectCode('NOT_FOUND', e.cell('inesistente', { create: false }));
  // confirm of a NON-quarantined note is QUARANTINED
  const active = await cell.put({ body: 'y', source: 's', confidence: 'stated' });
  // v0.7.0: the human actor confirms — an agent would answer NOT_GRANTED
  const user = await e.cell('errori', { actor: 'homun:user' });
  await expectCode('QUARANTINED', user.confirm(active.id));
  assert.deepEqual(Object.keys(codes).sort(), [
    'INVALID_ARGUMENT',
    'INVALID_NOTE',
    'NOT_FOUND',
    'QUARANTINED',
  ]);
  await e.close();
});

test('200 puts and 200 searches in parallel, no errors', async () => {
  const e = await engine();
  const cell = await e.cell('parallela');
  await Promise.all(
    Array.from({ length: 200 }, (_, i) =>
      cell.put({
        body: `nota numero ${i} su argomento-${i % 7} con parola-${i % 13}`,
        title: `nota ${i}`,
        source: 'homun',
        confidence: 'stated',
      }),
    ),
  );
  const found = await Promise.all(
    Array.from({ length: 200 }, (_, i) =>
      cell.search({ text: `argomento-${i % 7}`, k: 3 }).then(
        (hits) => hits.length,
        (err) => {
          throw err;
        },
      ),
    ),
  );
  assert.equal(found.length, 200);
  assert.ok(found.every((n) => n > 0), `every query answered: ${found.filter((n) => n === 0).length} empty`);
  await e.close();
});

test('changesSince streams the ops', async () => {
  const e = await engine();
  const cell = await e.cell('flusso', { experimental: ['compaction'] });
  const one = await cell.put({ body: 'prima', source: 's', confidence: 'stated' });
  const mid = (await cell.changesSince(0)).head;
  await cell.put({ body: 'seconda', source: 's', confidence: 'stated' });
  await cell.put({ body: 'terza', source: 's', confidence: 'stated' });
  const after = await cell.changesSince(mid);
  assert.equal(after.compacted, undefined);
  assert.ok(after.ops.length >= 2);
  assert.ok(after.head > mid);
  // every op carries its own seq, ascending
  const seqs = after.ops.map((o) => o.seq);
  assert.deepEqual(seqs, [...seqs].sort((a, b) => a - b));
  // compaction reports honestly
  const compact = await cell.compact(1);
  assert.ok(compact.cutSeq >= 1);
  const below = await cell.changesSince(0);
  assert.equal(below.compacted, true);
  assert.equal(typeof below.head, 'number');
  const still = await cell.changesSince(compact.cutSeq);
  assert.equal(still.compacted, undefined);
  const _ = one;
  await e.close();
});

test('Engine.search fuses two cells', async () => {
  const e = await engine();
  const a = await e.cell('casa');
  const b = await e.cell('lavoro');
  const home = await a.put({
    body: 'il trasloco a milano di fabio',
    source: 's',
    confidence: 'stated',
  });
  await b.put({
    body: 'fabio lavora da studio aurora a milano',
    source: 's',
    confidence: 'stated',
  });
  const hits = await e.search(['casa', 'lavoro'], { text: 'trasloco milano fabio', k: 10 });
  assert.ok(hits.length >= 2);
  assert.deepEqual([...new Set(hits.map((h) => h.cell))].sort(), ['casa', 'lavoro']);
  assert.equal(hits[0].id, home.id);
  // a cell that does not exist is NOT_FOUND
  await assert.rejects(e.search(['nulla'], { text: 'x' }), (err) => err.code === 'NOT_FOUND');
  await e.close();
});

test('modelStatus reports the builtin model (when present)', async () => {
  const e = await engine();
  const status = await e.modelStatus();
  assert.equal(typeof status.present, 'boolean');
  if (status.present) {
    assert.ok(status.bytes > 0);
    assert.match(status.id, /^granite-embedding-97m/);
  }
  await e.close();
});

// v0.4.1 (P2.9): the short id of a view is its LAST 8 characters
// everywhere — messages, unbind, vaultUnbind — like the notes' (the first 8
// of a ULID are the timestamp: two views minted minutes apart share them).
test('vaultUnbind takes the last 8 of the view id (P2.9)', async () => {
  const cli = engrammaBin();
  assert.ok(cli, 'engramma binary not found: build it or set ENGRAMMA_BIN');
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const cell = await e.cell('sgancio');
  await cell.put({ body: 'una nota qualsiasi', source: 's', confidence: 'stated' });
  const viewDir = path.join(path.dirname(rootDir), 'vista-sgancio');
  run(['--root', rootDir, '--cell', 'sgancio', 'vault', 'init', viewDir]);
  const [view] = await cell.vaultViews();
  assert.ok(view, 'the view is bound');
  const last8 = view.viewId.slice(-8);
  const first8 = view.viewId.slice(0, 8);
  // the first 8 are the timestamp: NOT a short id anymore
  await assert.rejects(cell.vaultUnbind(first8), (err) => err.code === 'NOT_FOUND');
  await cell.vaultUnbind(last8);
  assert.equal((await cell.vaultViews()).length, 0);
  await e.close();
});

// v0.4.1 (P1.8): the REPORT v0.4 already said it — "CONFLICT: una nota
// external non può nascere attiva" — but the binding silently quarantined
// an explicit `status: 'active'`. Now it is the caller's conflict; without
// a status the note is born quarantined, as ever.
test('external cannot be born active: CONFLICT (P1.8)', async () => {
  const e = await engine();
  const cell = await e.cell('ext');
  await assert.rejects(
    cell.put({ body: 'voci dal web', source: 'web', confidence: 'external', status: 'active' }),
    (err) => err.code === 'CONFLICT',
  );
  const q = await cell.put({ body: 'voci dal web', source: 'web', confidence: 'external' });
  assert.equal(q.status, 'quarantined');
  const q2 = await cell.put({
    body: 'altre voci',
    source: 'web',
    confidence: 'external',
    status: 'quarantined',
  });
  assert.equal(q2.status, 'quarantined');
  await e.close();
});

// v0.4.1 (P1.7): after close, nothing reopens silently. Every method of the
// engine and of every one of its cells answers CLOSED; closing twice is not
// an error; operations already in flight finish before close resolves.
test('after close, everything answers CLOSED (P1.7)', async () => {
  const e = await engine();
  const cell = await e.cell('chiusa');
  const n = await cell.put({ body: 'x', source: 's', confidence: 'stated' });
  // an operation in flight while close arrives: it finishes
  const inFlight = cell.put({ body: 'in volo', source: 's', confidence: 'stated' });
  await e.close();
  await inFlight; // no error: it was called before the close
  await e.close(); // closing twice is not an error
  const closed = async (call) => {
    try {
      await call();
      assert.fail('expected CLOSED');
    } catch (err) {
      assert.equal(err.code, 'CLOSED', `message: ${err.message}`);
    }
  };
  await closed(() => cell.put({ body: 'y', source: 's', confidence: 'stated' }));
  await closed(() => cell.putNotes([{ body: 'y', source: 's', confidence: 'stated' }]));
  await closed(() => cell.get(n.id));
  await closed(() => cell.search({ text: 'x' }));
  await closed(() => cell.list({}));
  await closed(() => cell.history(n.id));
  await closed(() => cell.neighbors(n.id));
  await closed(() => cell.confirm(n.id));
  await closed(() => cell.delete(n.id));
  await closed(() => cell.purge(n.id, 'dopo la chiusura'));
  await closed(() => cell.embedPending());
  await closed(() => cell.changesSince(0));
  await closed(() => cell.verify());
  await closed(() => cell.compact(1));
  await closed(() => cell.vaultViews());
  await closed(() => cell.vaultUnbind('01AAAAAAAA'));
  await closed(() => e.search(['chiusa'], { text: 'x' }));
  await closed(() => e.cells());
  await closed(() => e.cell('altra'));
  await closed(() => e.modelStatus());
});

// v0.4.1 (P1.6): one engine, one actor per cell — the log says which bot
// wrote (`homun:bot-<id>`), and two Cell objects over the same cell with
// different actors are the same cell underneath.
test('an actor per cell, one engine (P1.6)', async () => {
  const e = await engine();
  const bot7 = await e.cell('condivisa', { actor: 'homun:bot-7' });
  const daemon = await e.cell('condivisa', { actor: 'homun' });
  await bot7.put({ body: 'scritta dal bot 7', source: 'homun:chat/7/e1', confidence: 'stated' });
  await daemon.put({ body: 'scritta dal demone', source: 'homun', confidence: 'stated' });
  const ops = await daemon.changesSince(0);
  const actors = ops.ops.map((o) => o.actor).sort();
  assert.ok(actors.includes('homun:bot-7'), `${actors}`);
  assert.ok(actors.includes('homun'), `${actors}`);
  // without the option, the engine's actor (backwards compatible)
  const plain = await e.cell('altra');
  const n = await plain.put({ body: 'x', source: 's', confidence: 'stated' });
  assert.equal(n.id.length, 26);
  const opsPlain = await plain.changesSince(0);
  assert.ok(opsPlain.ops.every((o) => o.actor === 'homun'));
  await e.close();
});

// v0.4.1 (P1.5): a search hit carries what a result row needs — the id
// short form, the cell, the date, the tags, the type, the state — without a
// get per result.
test('SearchHit carries the row fields (P1.5)', async () => {
  const e = await engine();
  const cell = await e.cell('righe');
  const n = await cell.put({
    body: 'il compleanno di Giulia è a marzo',
    title: 'Compleanno',
    noteType: 'event',
    tags: ['famiglia/compleanni'],
    source: 'chat:2026-11-08',
    confidence: 'stated',
  });
  const hits = await cell.search({ text: 'compleanno Giulia', k: 3 });
  assert.equal(hits.length, 1);
  const h = hits[0];
  assert.equal(h.id, n.id);
  assert.equal(h.cell, 'righe');
  assert.equal(h.noteType, 'event');
  assert.deepEqual(h.tags, ['famiglia/compleanni']);
  assert.equal(h.status, 'active');
  assert.equal(typeof h.updatedAt, 'string');
  assert.match(h.updatedAt, /^\d{4}-\d{2}-\d{2}T/);
  assert.ok(h.updatedAt >= n.createdAt);
  await e.close();
});

// v0.4.1 (P1.4): import dates. A new note can be born in the past
// (createdAt/updatedAt, RFC 3339 — the migration needs them), never in the
// future; a rewrite keeps the birth date and moves only updated_at.
test('import dates: new notes in the past, rewrites keep the birth (P1.4)', async () => {
  const e = await engine();
  const cell = await e.cell('date');
  const birth = '2024-03-01T10:00:00Z';
  const n = await cell.put({
    body: 'memoria migrata da Homun',
    source: 'migrated:homun',
    confidence: 'stated',
    createdAt: birth,
    updatedAt: '2024-03-02T10:00:00Z',
  });
  assert.equal(n.createdAt, birth);
  assert.equal(n.updatedAt, '2024-03-02T10:00:00Z');
  // the rewrite a second later keeps the birth date
  const r = await cell.put({
    id: n.id,
    body: 'memoria riscritta dal bot',
    source: 'homun:bot-7',
    confidence: 'stated',
  });
  assert.equal(r.createdAt, birth, 'the rewrite moved the birth date');
  assert.ok(r.updatedAt > '2024-03-02T10:00:00Z', 'the edit time moved');
  // a date in the future is refused (5 minutes of tolerance)
  const future = new Date(Date.now() + 60 * 60 * 1000).toISOString().replace('.000Z', 'Z');
  await assert.rejects(
    cell.put({ body: 'x', source: 's', confidence: 'stated', createdAt: future }),
    (err) => err.code === 'INVALID_NOTE',
  );
  await assert.rejects(
    cell.put({ body: 'x', source: 's', confidence: 'stated', updatedAt: future }),
    (err) => err.code === 'INVALID_NOTE',
  );
  // on a rewrite createdAt is ignored (the note keeps its own)
  const r2 = await cell.put({
    id: n.id,
    body: 'di nuovo',
    source: 'homun:bot-7',
    confidence: 'stated',
    createdAt: '2030-01-01T00:00:00Z',
  });
  assert.equal(r2.createdAt, birth);
  await e.close();
});

// v0.4.1 (P1.3): x-* extensions ride through: Homun saves `x-homun` in the
// migration and must be able to read it back. `aliases` stays its own
// field; a patch sets keys one by one, `null` removes one.
test('extensions round-trip, also through a patch (P1.3)', async () => {
  const e = await engine();
  const cell = await e.cell('estensioni');
  const n = await cell.put({
    body: 'nota migrata da Homun',
    source: 'migrated:homun',
    confidence: 'stated',
    aliases: ['Fabio C.'],
    extensions: {
      'x-homun': { id: 'mem-42', tier: 'core', scope: 'user', source: 'template' },
      'x-count': 3,
      'x-tags': ['a', 'b'],
    },
  });
  assert.deepEqual(n.extensions, {
    'x-homun': { id: 'mem-42', tier: 'core', scope: 'user', source: 'template' },
    'x-count': 3,
    'x-tags': ['a', 'b'],
  });
  assert.deepEqual(n.aliases, ['Fabio C.'], 'aliases stays its own field');
  const got = await cell.get(n.id);
  assert.deepEqual(got.extensions['x-homun'], { id: 'mem-42', tier: 'core', scope: 'user', source: 'template' });

  // patch: one key in, one key out, the rest untouched
  const p1 = await cell.patch(n.id, {
    extensions: { 'x-homun': { id: 'mem-42', tier: 'log' }, 'x-count': null },
  });
  assert.deepEqual(p1.extensions['x-homun'], { id: 'mem-42', tier: 'log' });
  assert.equal(p1.extensions['x-count'], undefined);
  assert.deepEqual(p1.extensions['x-tags'], ['a', 'b']);
  assert.deepEqual(p1.aliases, ['Fabio C.'], 'the aliases survive the patch');
  await e.close();
});

// v0.4.1 (P0.2): a purge from Node reaches the views too — the file of the
// note goes NOW, not at the next sync, and a view nobody can reach is said
// honestly (`pending: ['vault']`, `scrubbed: false`, the problems listed).
// The view is bound with the CLI, like the spec's hand proof.
test('purge reaches a bound view (P0.2)', async () => {
  const cli = engrammaBin();
  assert.ok(cli, 'engramma binary not found: build it or set ENGRAMMA_BIN');
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };

  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const cell = await e.cell('vista');
  const n = await cell.put({
    body: 'il pin del lucchetto e quokkaviolace3',
    title: 'Segreto di prova',
    noteType: 'fact',
    source: 's',
    confidence: 'stated',
  });
  const viewDir = path.join(path.dirname(rootDir), 'vista-md');
  run(['--root', rootDir, '--cell', 'vista', 'vault', 'init', viewDir]);
  const bound = await cell.vaultViews();
  assert.equal(bound.length, 1, `${JSON.stringify(bound)}`);
  const exported = fs.readdirSync(path.join(viewDir, 'fact'));
  assert.equal(exported.length, 1, `${exported}`);

  // the purge forgets the note AND its file in the view, now
  const p = await cell.purge(n.id, 'prova oblio');
  assert.equal(p.forgottenPayloads, 1);
  assert.equal(p.scrubbed, true);
  assert.deepEqual(p.pending, []);
  assert.equal(fs.readdirSync(path.join(viewDir, 'fact')).length, 0, 'the file stayed');

  // a second note in a view that goes away: the purge says what it could
  // not reach, without throwing
  const n2 = await cell.put({
    body: 'secondo segreto zibellinotrem9',
    title: 'Altro segreto',
    noteType: 'fact',
    source: 's',
    confidence: 'stated',
  });
  const awayDir = path.join(path.dirname(rootDir), 'vista-away');
  run(['--root', rootDir, '--cell', 'vista', 'vault', 'init', awayDir]);
  const views2 = await cell.vaultViews();
  assert.equal(views2.length, 2, `${JSON.stringify(views2)}`);
  fs.renameSync(awayDir, `${awayDir}-moved`);
  const p2 = await cell.purge(n2.id, 'oblio con la vista via');
  assert.equal(p2.scrubbed, false);
  assert.deepEqual(p2.pending, ['vault']);
  assert.ok(Array.isArray(p2.views) && p2.views.length === 1, `${JSON.stringify(p2.views)}`);
  const away = views2.find((v) => v.root.endsWith('vista-away'));
  assert.ok(away, `${JSON.stringify(views2)}`);
  assert.equal(p2.views[0].viewId, away.viewId);
  assert.ok(p2.views[0].root.endsWith('vista-away'), `${p2.views[0].root}`);
  assert.ok(p2.views[0].reason.length > 0);
  // no note content rides in the problem
  assert.ok(!JSON.stringify(p2.views).includes('zibellinotrem'));
  await e.close();
});

// v0.4.2 (P0.1): `list` has no hidden ceilings. An explicit `limit` is
// respected AS GIVEN (a local process, the ids are already in memory) —
// Homun asks `limit: 100_000` on a bot's cell and must not be answered by a
// silent cut at 1000; absent still means 100, as ever. `offset` pages
// without holes or duplicates. `limit: 0` and `k: 0` are INVALID_ARGUMENT:
// a page of zero is a caller's bug, not a result.
test('list: no hidden ceilings, explicit limit respected (P0.1)', async () => {
  const e = await engine();
  const cell = await e.cell('tetti');
  const TOTAL = 1500;
  for (let i = 0; i < TOTAL; i++) {
    await cell.put({
      body: `nota numero ${i} su argomento-${i % 7}`,
      source: 'homun:bot-a1',
      confidence: 'stated',
    });
  }
  // absent limit = 100, as ever
  assert.equal((await cell.list()).length, 100);
  // an explicit limit is respected AS GIVEN: no silent cut at 1000
  assert.equal((await cell.list({ limit: 100_000 })).length, TOTAL);
  assert.equal((await cell.list({ limit: TOTAL })).length, TOTAL);
  // offset+limit page without holes or duplicates
  const seen = [];
  const PAGE = 137;
  for (let off = 0; off < TOTAL; off += PAGE) {
    seen.push(...(await cell.list({ offset: off, limit: PAGE })).map((n) => n.id));
  }
  assert.equal(seen.length, TOTAL, `${TOTAL} notes paged`);
  assert.equal(new Set(seen).size, TOTAL, 'no duplicates across the pages');
  assert.deepEqual(seen, (await cell.list({ limit: TOTAL })).map((n) => n.id));
  // zero is a bug, not an empty page
  await assert.rejects(
    cell.list({ limit: 0 }),
    (err) => err.code === 'INVALID_ARGUMENT',
  );
  await e.close();
});

// v0.4.2 (P0.1): the OTHER silent ceilings of the binding are gone too.
// Search `k` is respected as given (absent = 10); the engine's own maxima
// (graphHops 0–2, neighbors depth 1–4) are ERRORS now, never silent clamps.
test('search k respected; hops/depth beyond the range are errors (P0.1)', async () => {
  const e = await engine();
  const cell = await e.cell('soffitti');
  for (let i = 0; i < 150; i++) {
    await cell.put({ body: `argomento-${i % 5} nota numero ${i}`, source: 's', confidence: 'stated' });
  }
  assert.equal((await cell.search({ text: 'argomento', k: 10 })).length, 10);
  const big = await cell.search({ text: 'argomento', k: 200 });
  assert.equal(big.length, 150, 'k beyond the old ceiling of 100 is respected');
  await assert.rejects(
    cell.search({ text: 'argomento', k: 0 }),
    (err) => err.code === 'INVALID_ARGUMENT',
  );
  await assert.rejects(
    cell.search({ text: 'argomento', graphHops: 3 }),
    (err) => err.code === 'INVALID_ARGUMENT',
  );
  const n = await cell.put({ body: 'una nota che cita [[Roma]]', source: 's', confidence: 'stated' });
  await assert.rejects(cell.neighbors(n.id, 5), (err) => err.code === 'INVALID_ARGUMENT');
  // within the range they work as ever
  assert.ok(Array.isArray(await cell.neighbors(n.id, 4)));
  assert.ok((await cell.search({ text: 'Roma', graphHops: 2 })).length >= 1);
  await e.close();
});

// v0.4.2 (P0.2): the tombstones list. `list({ status: ['deleted'] })` shows
// a deleted note as its last version with status 'deleted' — what the user
// sees to decide restore or forget; before, the unknown status was dropped
// by a filter_map and the answer was an EMPTY list, no error, so a deleted
// note kept its text in the history forever with no way to find it. An
// unknown status is INVALID_ARGUMENT now. `get` stays a closed oracle:
// null for quarantined and tombstoned, as ever.
test('tombstones list; unknown statuses are INVALID_ARGUMENT (P0.2)', async () => {
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const cell = await e.cell('lapidi');
  const BODY = 'segreto quokkaviolaceo zibellinotremante';
  const n = await cell.put({ body: BODY, title: 'Segreto', source: 's', confidence: 'stated' });
  await cell.delete(n.id);
  // the closed oracle stays closed
  assert.equal(await cell.get(n.id), null);
  // but the tombstone LISTS, as its last version
  const tombs = await cell.list({ status: ['deleted'] });
  assert.equal(tombs.length, 1, `${JSON.stringify(tombs)}`);
  assert.equal(tombs[0].id, n.id);
  assert.equal(tombs[0].status, 'deleted');
  assert.equal(tombs[0].body, BODY);
  // and it does not pollute the default list (as ever: living notes only)
  assert.equal((await cell.list()).length, 0);
  // purge on the tombstone's id forgets it for good, and afterwards the
  // list does not carry it anymore
  const p = await cell.purge(n.id, 'dimentica per sempre');
  assert.equal(p.scrubbed, true, `${JSON.stringify(p)}`);
  assert.equal((await cell.list({ status: ['deleted'] })).length, 0);
  // an unknown status is an ERROR, never a silent empty filter
  await assert.rejects(
    cell.list({ status: ['foo'] }),
    (err) => err.code === 'INVALID_ARGUMENT',
  );
  await assert.rejects(
    cell.list({ status: ['active', 'bar'] }),
    (err) => err.code === 'INVALID_ARGUMENT',
  );
  await e.close();
  // no root of the text survives anywhere under the root (forgetting.rs's
  // lesson, from JS: the whole lowered words of an invented vocabulary)
  const needles = [];
  for (const tok of BODY.toLowerCase().split(/[^a-zà-ÿ]+/)) {
    for (const len of [tok.length, tok.length - 1, tok.length - 2]) {
      const stem = tok.slice(0, len);
      if (stem.length >= 5 && !needles.includes(stem)) needles.push(stem);
    }
  }
  const stack = [rootDir];
  while (stack.length) {
    const d = stack.pop();
    if (!fs.existsSync(d)) continue;
    for (const ent of fs.readdirSync(d, { withFileTypes: true })) {
      const pp = path.join(d, ent.name);
      if (ent.isDirectory()) {
        stack.push(pp);
        continue;
      }
      const raw = fs.readFileSync(pp);
      for (const needle of needles) {
        assert.ok(!raw.includes(needle), `«${needle}» sopravvive in ${pp}`);
      }
    }
  }
});

// v0.4.2 (P0.3): Engine.dropCell — the oblivion of a whole cell. Homun
// deletes a bot and with it its cells: a purge per note (~30 ms each, minutes
// of queue with thousands of notes) was fragile (P0.1) and slow. dropCell
// forgets the cell's files (WAL and snapshots included), takes the note
// files out of the bound views, and the Cell objects already handed out
// answer NOT_FOUND; a new cell(name) creates a fresh empty one.
const NO_ROOTS = (dir, bodies) => {
  // forgetting.rs's lesson from JS: the whole lowered words of an invented
  // vocabulary (and their truncations, a poor man's stemming)
  const needles = [];
  for (const body of bodies) {
    for (const tok of body.toLowerCase().split(/[^a-zà-ÿ]+/)) {
      for (const len of [tok.length, tok.length - 1, tok.length - 2]) {
        const stem = tok.slice(0, len);
        if (stem.length >= 5 && !needles.includes(stem)) needles.push(stem);
      }
    }
  }
  const stack = [dir];
  while (stack.length) {
    const d = stack.pop();
    if (!fs.existsSync(d)) continue;
    for (const ent of fs.readdirSync(d, { withFileTypes: true })) {
      const pp = path.join(d, ent.name);
      if (ent.isDirectory()) {
        stack.push(pp);
        continue;
      }
      const raw = fs.readFileSync(pp);
      for (const needle of needles) {
        assert.ok(!raw.includes(needle), `«${needle}» sopravvive in ${pp}`);
      }
    }
  }
};

test('dropCell forgets a whole cell, 1500 notes and 20 tombstones (P0.3)', async () => {
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const cell = await e.cell('bot-a1');
  const MARKER = 'quokkalapide';
  for (let i = 0; i < 1500; i++) {
    await cell.put({
      body: `memoria segreta ${MARKER} numero ${i} del bot eliminato`,
      source: 'homun:chat/bot-a1/e1',
      confidence: 'stated',
    });
  }
  const tombs = [];
  for (let i = 0; i < 20; i++) {
    const t = await cell.put({
      body: `lapide segreta ${MARKER} numero ${i}`,
      source: 'homun:chat/bot-a1/e1',
      confidence: 'stated',
    });
    await cell.delete(t.id);
    tombs.push(t);
  }
  assert.ok((await e.cells()).includes('bot-a1'));
  const drop = await e.dropCell('bot-a1', 'bot eliminato dall\'utente');
  assert.equal(drop.notes, 1520, `${JSON.stringify(drop)}`);
  assert.equal(drop.scrubbed, true);
  assert.deepEqual(drop.pending, []);
  assert.deepEqual(drop.views, []);
  // the cell is not listed anymore, and nothing under the root carries a
  // root of any body (cell, WAL, snapshot — everything went)
  assert.ok(!(await e.cells()).includes('bot-a1'));
  NO_ROOTS(rootDir, [`memoria segreta ${MARKER}`, `lapide segreta ${MARKER}`]);
  // a fresh cell(name) is born empty
  const fresh = await e.cell('bot-a1');
  assert.equal((await fresh.list()).length, 0);
  await e.close();
});

test('dropCell with an open Cell: NOT_FOUND, in-flight ops finish (P0.3)', async () => {
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const cell = await e.cell('bot-b2');
  const n1 = await cell.put({ body: 'prima nota del bot b2', source: 's', confidence: 'stated' });
  // an operation in flight while dropCell arrives: it was called first, it
  // finishes (like close)
  const inFlight = cell.put({ body: 'nota in volo', source: 's', confidence: 'stated' });
  const drop = await e.dropCell('bot-b2', 'bot eliminato');
  await inFlight; // no error: it entered before the drop
  assert.equal(drop.notes, 2);
  // the Cell object already handed out answers NOT_FOUND, every method
  const notFound = async (call) => {
    try {
      await call();
      assert.fail('expected NOT_FOUND');
    } catch (err) {
      assert.equal(err.code, 'NOT_FOUND', `message: ${err.message}`);
    }
  };
  await notFound(() => cell.put({ body: 'x', source: 's', confidence: 'stated' }));
  await notFound(() => cell.get(n1.id));
  await notFound(() => cell.list());
  await notFound(() => cell.search({ text: 'nota' }));
  await notFound(() => cell.delete(n1.id));
  await notFound(() => cell.purge(n1.id, 'dopo la cancellazione'));
  // a new cell(name) is a FRESH one, not the old object's ghost
  const fresh = await e.cell('bot-b2');
  assert.equal((await fresh.list()).length, 0);
  const born = await fresh.put({ body: 'nuova vita', source: 's', confidence: 'stated' });
  assert.ok((await fresh.get(born.id)).body.includes('nuova vita'));
  await e.close();
});

// dropCell reaches the bound views like purge_everywhere: the note files of
// the cell go NOW; a view nobody can reach is said honestly
// (pending: ['vault'], scrubbed: false, the problem listed, no contents).
// Two scenarios, because a note has ONE file wherever it is (structural:
// a second `vault init` REBINDS every note to the new view) — a reachable
// view and an unreachable one cannot both hold bindings at once.
test('dropCell reaches the views, and says the unreachable one (P0.3)', async () => {
  const cli = engrammaBin();
  assert.ok(cli, 'engramma binary not found: build it or set ENGRAMMA_BIN');
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };

  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const SECRET = 'quokkavista';
  const fill = async (name, n) => {
    const cell = await e.cell(name);
    for (let i = 0; i < n; i++) {
      await cell.put({
        body: `segreto ${SECRET} numero ${i} da dimenticare`,
        source: 's',
        confidence: 'stated',
      });
    }
    return cell;
  };

  // 1. a REACHABLE view: the drop takes its note files now
  const here = path.join(path.dirname(rootDir), 'vista-drop-qui');
  const c1 = await fill('bot-v3', 5);
  run(['--root', rootDir, '--cell', 'bot-v3', 'vault', 'init', here]);
  assert.equal((await c1.vaultViews()).length, 1);
  const dropHere = await e.dropCell('bot-v3', 'bot eliminato');
  assert.equal(dropHere.notes, 5);
  assert.equal(dropHere.scrubbed, true, JSON.stringify(dropHere));
  assert.deepEqual(dropHere.views, []);
  // the note files went with the cell (the binding's default type is
  // `note`, so they live under note/)
  const left = fs.readdirSync(path.join(here, 'note'));
  assert.equal(left.length, 0, `${left}`);
  assert.ok(!(await e.cells()).includes('bot-v3'));

  // 2. a view nobody can reach: the drop says so, it does not throw
  const away = path.join(path.dirname(rootDir), 'vista-drop-via');
  await fill('bot-v4', 4);
  run(['--root', rootDir, '--cell', 'bot-v4', 'vault', 'init', away]);
  fs.renameSync(away, `${away}-moved`);
  const dropAway = await e.dropCell('bot-v4', 'bot eliminato');
  assert.equal(dropAway.notes, 4);
  assert.equal(dropAway.scrubbed, false);
  assert.deepEqual(dropAway.pending, ['vault']);
  assert.equal(dropAway.views.length, 1, `${JSON.stringify(dropAway.views)}`);
  assert.ok(dropAway.views[0].root.includes('vista-drop-via'), dropAway.views[0].root);
  assert.ok(dropAway.views[0].reason.length > 0);
  // no note content rides in the problem
  assert.ok(!JSON.stringify(dropAway.views).includes(SECRET));
  // the cell went anyway (the folder that stayed is the caller's to finish)
  assert.ok(!(await e.cells()).includes('bot-v4'));
  await e.close();
});

// v0.4.3 (P0.1): snapshots and cells share the folder, and only the EXACT
// compact format `<cell>-snap-<digits>.sqlite` is a snapshot. `storia-snap-2`
// is storia's snapshot; `storia-snap-archivio` is a CELL whose name merely
// looks like one — dropCell('storia') must forget storia (its file, WAL and
// snapshot) and leave the neighbor whole on disk, readable from a FRESH
// engine. And `cells()` never lists a snapshot: a cell cannot have that
// name anymore, so a file in that shape is always a snapshot.
test('dropCell spares the neighbors; a snapshot is not a cell (P0.1)', async () => {
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const storia = await e.cell('storia', { experimental: ['compaction'] });
  await storia.put({ body: 'la nota di storia', source: 's', confidence: 'stated' });
  // a REAL snapshot, the format compact writes: storia-snap-<head>.sqlite
  await storia.compact(1, { keepSnapshot: true });
  const cellsDir = path.join(rootDir, 'cells');
  const snap = fs.readdirSync(cellsDir).find((n) => /^storia-snap-\d+\.sqlite$/.test(n));
  assert.ok(snap, `compact wrote a snapshot: ${fs.readdirSync(cellsDir)}`);

  // the neighbor whose name merely LOOKS like a snapshot, and one more cell
  const archivio = await e.cell('storia-snap-archivio');
  await archivio.put({ body: "la nota dell'archivio", source: 's', confidence: 'stated' });
  const storia2 = await e.cell('storia2');
  await storia2.put({ body: 'la nota di storia2', source: 's', confidence: 'stated' });

  // cells() lists the cells, NEVER the snapshot
  const listed = await e.cells();
  assert.ok(listed.includes('storia'), `${listed}`);
  assert.ok(listed.includes('storia-snap-archivio'), `${listed}`);
  assert.ok(!listed.some((n) => /^storia-snap-\d+$/.test(n)), `the snapshot is listed: ${listed}`);

  await e.dropCell('storia', 'prova del punto 1');
  // storia went: the db, its WAL/shm and ITS snapshot
  const left = fs.readdirSync(cellsDir).sort();
  assert.ok(!left.includes('storia.sqlite'), `${left}`);
  assert.ok(
    !left.some((n) => /^storia-snap-\d+\.sqlite(-wal|-shm)?$/.test(n)),
    `storia's snapshot survived: ${left}`,
  );
  // the neighbors are whole on disk, no orphan wal/shm of the dropped cell
  assert.ok(left.includes('storia-snap-archivio.sqlite'), `${left}`);
  assert.ok(left.includes('storia2.sqlite'), `${left}`);
  // and they re-read WHOLE from a fresh engine (the data, not a RAM ghost)
  await e.close();
  const e2 = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const arch2 = await e2.cell('storia-snap-archivio', { create: false });
  const archNotes = await arch2.list();
  assert.equal(archNotes.length, 1, `${JSON.stringify(archNotes)}`);
  assert.match(archNotes[0].body, /archivio/);
  const due = await e2.cell('storia2', { create: false });
  assert.equal((await due.list()).length, 1);
  await e2.close();
});

// v0.4.3 (P0.1): the snapshot-SHAPED name is reserved. A cell called
// `x-snap-7` would be indistinguishable from a snapshot of `x`: its file
// would ride with x's drop and never be listed. INVALID_ARGUMENT, like
// every other bad argument of the call. `storia-snap-archivio` stays valid:
// it does not end with digits.
test('a cell name that looks like a snapshot is reserved (P0.1)', async () => {
  const e = await engine();
  await assert.rejects(e.cell('x-snap-7'), (err) => err.code === 'INVALID_ARGUMENT');
  await assert.rejects(e.dropCell('x-snap-7', 'prova'), (err) => err.code === 'INVALID_ARGUMENT');
  const ok = await e.cell('storia-snap-archivio');
  assert.equal((await ok.list()).length, 0);
  await e.close();
});

// v0.4.3 (P1.2): a Cell kept alive in JS must not keep the dropped cell's
// FILES open until the GC collects its wrapper. Homun caches Cell objects
// for hours; dropCell retires the shared connection at once — lsof must
// find no descriptor on the cell's files the moment the drop resolves,
// without any gc() in between. Skipped explicitly when lsof is not there.
test('dropCell closes the connection a live Cell still shares (P1.2)', async (t) => {
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const held = await e.cell('tenuta');
  for (let i = 0; i < 20; i++) {
    await held.put({ body: `nota segreta quokkaaperta-${i} della cella tenuta`, source: 's', confidence: 'stated' });
  }
  await e.dropCell('tenuta', 'il GC non decide lui quando chiudere');
  // the Cell object is STILL alive in JS — and yet no descriptor on the
  // cell's files may survive the drop. v0.4.4 (P2): on Linux the right
  // window is /proc/self/fd (lsof is not in the Docker image); on macOS
  // it stays lsof.
  let openOn;
  if (fs.existsSync('/proc/self/fd')) {
    const cellsDir = path.join(rootDir, 'cells');
    openOn = fs.readdirSync('/proc/self/fd')
      .flatMap((fd) => {
        try {
          const target = fs.readlinkSync(path.join('/proc/self/fd', fd));
          return target.startsWith(cellsDir) ? [`fd ${fd} -> ${target}`] : [];
        } catch {
          return [];
        }
      });
  } else {
    const lsof = require('node:child_process').spawnSync(
      'lsof',
      ['-p', String(process.pid)],
      { encoding: 'utf8' },
    );
    if (lsof.error) {
      await e.close();
      return t.skip(`lsof non disponibile: ${lsof.error.message}`);
    }
    assert.equal(lsof.status, 0, lsof.stderr);
    openOn = lsof.stdout
      .split('\n')
      .filter((l) => l.includes(path.join(rootDir, 'cells')));
  }
  assert.equal(openOn.length, 0, `descrittori ancora aperti: ${openOn.join(' | ')}`);
  // and the live Cell object answers NOT_FOUND from the seal, as ever (the
  // gate refuses at CALL time — a sync throw, which the async wrapper turns
  // into the rejection assert.rejects waits for)
  await assert.rejects(
    async () => {
      await held.list();
    },
    (err) => err.code === 'NOT_FOUND',
  );
  await e.close();
});

// v0.4.3 (P2.3): no Cell is born dead. The open took the generation gate
// first and opened the cell file after, with the lock released in between:
// a dropCell entering that window sealed the very gate the open was about
// to hand out, and the returning `cell(name)` answered NOT_FOUND forever —
// a fresh Cell over a fresh file, dead on arrival (its `cell(name)` had
// been called before the drop, but the Cell object did not exist yet).
// 200 cell()/dropCell() pairs race on one name: every Cell that comes
// back must answer list(), unless a drop completed AFTER the Cell was
// created (the legitimate death: an oblivion that took the generation the
// Cell belongs to, started after it existed).
test('no Cell is born dead: 200 cell()/dropCell() pairs (P2.3)', async () => {
  const e = await engine();
  const seed = await e.cell('stress');
  await seed.put({ body: 'una nota perché ogni drop abbia qualcosa da dimenticare', source: 's', confidence: 'stated' });

  // one monotonic clock for both resolutions, written as they happen: the
  // tick lands in the CALLER's slot (openAt[i] belongs to cells[i]), not in
  // resolution order
  let tick = 0;
  const openAt = new Array(200);
  const dropAt = [];
  const opens = [];
  const drops = [];
  for (let i = 0; i < 200; i++) {
    drops.push(
      e.dropCell('stress', `stress ${i}`).catch((err) => {
        // a drop that arrives when the file is not there lost the race:
        // NOT_FOUND is the honest answer of THAT call
        if (err.code !== 'NOT_FOUND') throw err;
      }).then(() => { dropAt.push(tick++); }),
    );
    opens.push(
      e.cell('stress').then((c) => { openAt[i] = tick++; return c; }),
    );
  }
  const cells = await Promise.all(opens);
  await Promise.all(drops);

  let dead = 0;
  // every Cell answers, in order of creation; a NOT_FOUND is acceptable
  // only when some drop completed AFTER that Cell was created
  for (let i = 0; i < cells.length; i++) {
    try {
      await cells[i].list();
    } catch (err) {
      assert.equal(err.code, 'NOT_FOUND', `unexpected: ${err.message}`);
      const aDropCameLater = dropAt.some((d) => d > openAt[i]);
      assert.ok(
        aDropCameLater,
        `la Cell #${i} è nata morta: nessun drop completato dopo la sua creazione`,
      );
      dead += 1;
    }
  }
  // with the race over, a fresh cell(name) must be alive
  const after = await e.cell('stress');
  assert.equal((await after.list()).length, 0);
  await e.close();
});

// v0.4.2 (P1.4): pullModel attaches the embedder to the OPEN engine. Until
// v0.4.1 the embedder bound at open: after a pull the engine kept answering
// text+graph and embedPending said MODEL_MISSING until close/open — Homun
// restarted the engine in production to work around it. Now the pull ends
// with the model verified AND loaded: modelStatus().present, hybrid search
// on the vectors, embedPending working, no close/open. The model files come
// from the real ENGRAMMA_MODEL_DIR, MIRRORED AS SYMLINKS into a temp
// modelDir: the pull finds them present, verifies the pinned sha256 and
// skips — no network, no copy (the disk is tight). Cells opened BEFORE the
// pull pick the embedder up: they read the engine's slot when they run.
test('pullModel attaches the embedder to the OPEN engine (P1.4)', async (t) => {
  const modelRoot = process.env.ENGRAMMA_MODEL_DIR
    ? path.resolve(process.env.ENGRAMMA_MODEL_DIR)
    : path.join(require('node:os').homedir(), '.cache', 'engramma', 'models');
  const real = path.join(modelRoot, 'granite-embedding-97m-multilingual-r2');
  const hasModel = fs.existsSync(real)
    && fs.readdirSync(real).length > 0
    && fs.readdirSync(path.join(real, fs.readdirSync(real)[0])).length > 0;
  if (!hasModel) {
    return t.skip(`the builtin model is not in ${modelRoot}: pull it first`);
  }
  const mirrorModel = (src, dst) => {
    fs.mkdirSync(dst, { recursive: true });
    for (const ent of fs.readdirSync(src, { withFileTypes: true })) {
      const s = path.join(src, ent.name);
      const d = path.join(dst, ent.name);
      if (ent.isDirectory()) mirrorModel(s, d);
      else if (!fs.existsSync(d)) fs.symlinkSync(s, d);
    }
  };

  const rootDir = root();
  const modelDir = path.join(path.dirname(rootDir), 'modelli-a-caldo');
  const e = await Engine.open({
    root: rootDir,
    modelDir,
    embedder: 'builtin',
    actor: 'homun',
  });
  // the model is NOT there: text+graph, and the honest errors
  assert.equal((await e.modelStatus()).present, false);
  const cell = await e.cell('caldo'); // opened BEFORE the pull, like Homun's
  const n1 = await cell.put({ body: 'il trasloco di fabio a milano', source: 's', confidence: 'stated' });
  const n2 = await cell.put({ body: 'fabio lavora allo studio aurora', source: 's', confidence: 'stated' });
  await assert.rejects(cell.embedPending(), (err) => err.code === 'MODEL_MISSING');
  await assert.rejects(
    cell.search({ text: 'trasloco', mode: 'vector' }),
    (err) => err.code === 'MODEL_MISSING',
  );
  // the pull: the mirrored files verify and skip, and the engine (OPEN)
  // loads the embedder
  mirrorModel(real, path.join(modelDir, 'granite-embedding-97m-multilingual-r2'));
  let progressCalls = 0;
  await e.pullModel(() => { progressCalls += 1; });
  assert.ok(progressCalls > 0, 'the progress callback ran');
  const status = await e.modelStatus();
  assert.equal(status.present, true, JSON.stringify(status));
  assert.ok(status.bytes > 0);
  // embedPending works NOW, on the cell opened before the pull
  const done = await cell.embedPending();
  assert.equal(done, 2, `${done}`);
  // the hybrid search runs on the vectors: the explain says so
  const hits = await cell.search({ text: 'dove vive fabio', k: 2, explain: true });
  assert.ok(hits.length >= 1);
  assert.ok(hits.some((h) => h.explain && typeof h.explain.semanticRank === 'number'),
    'no hit carries a semantic rank');
  assert.equal(hits[0].id, n1.id);
  // and the engine keeps working after (no close/open anywhere above)
  await cell.put({ body: 'una nota dopo il collegamento', source: 's', confidence: 'stated' });
  assert.equal(await cell.embedPending(), 1);
  const _ = n2;
  await e.close();
});

// v0.4.2 (P1.5): ENGRAMMA_PULL_BASE replaces the download base of
// pullModel — Homun's request 1: offline installs and closed-environment
// mirrors, like the CLI tests already do with a local server. The pinned
// revision and the per-file sha256 stay attached: a different base can
// only deliver the SAME bytes or fail. A local server serves the model
// files from the real ENGRAMMA_MODEL_DIR; one file arrives ALTERED → the
// pull is an error, nothing lands, the model is NOT present.
test('ENGRAMMA_PULL_BASE: a local base, an altered file refuses to land (P1.5)', async (t) => {
  const modelRoot = process.env.ENGRAMMA_MODEL_DIR
    ? path.resolve(process.env.ENGRAMMA_MODEL_DIR)
    : path.join(require('node:os').homedir(), '.cache', 'engramma', 'models');
  const real = path.join(modelRoot, 'granite-embedding-97m-multilingual-r2');
  if (!fs.existsSync(real)) {
    return t.skip(`the builtin model is not in ${modelRoot}: pull it first`);
  }
  // the server serves the pinned paths ({repo}/resolve/{revision}/{file})
  // straight from the real model folder, with ONE file altered
  const requests = [];
  const server = require('node:http').createServer((req, res) => {
    requests.push(req.url);
    const m = req.url.match(/^\/.+\/resolve\/([^/]+)\/(.+)$/);
    const rev = m ? m[1] : '';
    const rel = m ? m[2] : '';
    // the on-disk layout is <id>/<revision>/<file>
    const file = path.join(real, rev, rel);
    if (!m || !fs.existsSync(file)) {
      res.writeHead(404).end('gone');
      return;
    }
    const raw = fs.readFileSync(file);
    // the FIRST file (tokenizer.json, the spec's own order) arrives altered
    const body = rel === 'tokenizer.json' ? Buffer.concat([raw, Buffer.from('X')]) : raw;
    res.writeHead(200, { 'content-length': body.length }).end(body);
  });
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address();
  process.env.ENGRAMMA_PULL_BASE = `http://127.0.0.1:${port}`;

  try {
    const rootDir = root();
    const modelDir = path.join(path.dirname(rootDir), 'modelli-base');
    const e = await Engine.open({
      root: rootDir,
      modelDir,
      embedder: 'none',
      actor: 'homun',
    });
    assert.equal((await e.modelStatus()).present, false);
    await assert.rejects(
      e.pullModel(),
      (err) => err.code === 'IO' && /sha256/.test(err.message),
    );
    // the base was OURS: the request hit the pinned path on 127.0.0.1
    assert.ok(requests.length >= 1, 'the pull never asked our base');
    assert.match(requests[0], /^\/ibm-granite\/granite-embedding-97m-multilingual-r2\/resolve\/835ad14087e140460703cf0fae09f97d469d65c2\//);
    assert.ok(requests[0].endsWith('/tokenizer.json'));
    // nothing landed: no partial file, the model is not present
    assert.equal((await e.modelStatus()).present, false);
    const leftovers = fs.existsSync(modelDir)
      ? fs.readdirSync(path.join(modelDir, 'granite-embedding-97m-multilingual-r2'), { recursive: true })
      : [];
    assert.ok(
      leftovers.every((p) => !String(p).includes('.part') && !String(p).endsWith('tokenizer.json')),
      `${leftovers}`,
    );
    await e.close();
  } finally {
    delete process.env.ENGRAMMA_PULL_BASE;
    server.close();
  }
});

// v0.6.4 (D3): the contract's shapes on a quiet cell — an empty list,
// and the two refusals.
test('conflicts(): empty on a quiet cell; resolveConflict refuses cleanly', async () => {
  const e = await engine();
  try {
    const cell = await e.cell('quieta');
    assert.deepEqual(await cell.conflicts(), []);
    await assert.rejects(
      cell.resolveConflict('01AAAAAAAAAAAAAAAAAAAAAAAA', { keep: 'original' }),
      (err) => err.code === 'NOT_FOUND',
    );
    await assert.rejects(
      cell.resolveConflict('01AAAAAAAAAAAAAAAAAAAAAAAA', { keep: 'nonsense' }),
      (err) => err.code === 'INVALID_ARGUMENT',
    );
  } finally {
    await e.close();
  }
});

// v0.6.9 (I1): «forgotten forever» means the id does not come back. A
// purged id answers NOTE_PURGED on every write that touches it — the
// path is real with Homun: re-importing an old export or a backup that
// still holds the purged note does exactly this put. To write similar
// content again takes a NEW note; the import report names the skipped
// ids as `skippedPurged` (the CLI's JSON — docs/node.md tells how
// Homun reads it).
test('NOTE_PURGED: a purged id never comes back (I1)', async () => {
  const e = await engine();
  try {
    const cell = await e.cell('oblio-js');
    const n = await cell.put({
      body: 'segreto quokkaviolaceo zibellinotremante',
      title: 'Segreto',
      source: 's',
      confidence: 'stated',
    });
    const purged = await cell.purge(n.id, 'diritto all’oblio');
    assert.equal(purged.scrubbed, true, `${JSON.stringify(purged)}`);

    // the same id again (an old export, a backup): refused, by code,
    // with the id in the message
    await assert.rejects(
      cell.put({ id: n.id, body: 'il ritorno', source: 's', confidence: 'stated' }),
      // (the engine speaks ULIDs upper-case, the binding lower-case:
      // the compare is case-blind)
      (err) =>
        err.code === 'NOTE_PURGED' &&
        err.message.toUpperCase().includes(n.id.toUpperCase()),
    );
    await assert.rejects(
      cell.patch(n.id, { body: 'il ritorno in patch' }),
      (err) => err.code === 'NOTE_PURGED',
    );
    // a NEW id writes normally: the refusal is about the id, not the pen
    const fresh = await cell.put({ body: 'appunto nuovo', source: 's', confidence: 'stated' });
    assert.equal((await cell.get(fresh.id)).body, 'appunto nuovo');
    // verify stays green, and the report says nothing was repaired
    const v = await cell.verify();
    assert.equal(v.ok, true, `${JSON.stringify(v)}`);
    assert.deepEqual(v.phantomPurged, [], `${JSON.stringify(v)}`);
  } finally {
    await e.close();
  }
});

// v0.6.22: a body write on a proposal that was REFUSED answered Ok and
// landed nowhere — the mute defect the judge of the local write exists
// to forbid. The refusal is the proposal's lapide: the write is refused
// at creation, by code, nothing is written, and the way back is
// reverting the decision (a human's: `engramma revert`).
test('PROPOSAL_REJECTED: a write does not bring back a refused proposal', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the policy is the CLI's to set
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    const cellName = 'rifiuto-js';
    const cell = await e.cell(cellName);
    const base = await cell.put({
      body: 'il mio colore preferito è il rosso [[Roma]]',
      source: 'homun:test',
      confidence: 'stated',
    });
    run(['--root', rootDir, '--cell', 'rifiuto-js', 'policy', 'set', 'write=propose']);
    const out = await cell.propose({
      note: {
        body: 'il mio colore preferito è il nero [[Roma]]',
        source: 'homun:test',
        confidence: 'stated',
      },
      mode: 'supersede',
      target: base.id,
      reason: "l'utente l'ha detto",
    });
    // v0.7.0: the refusal is the user's gesture (the human actor)
    await (await e.cell(cellName, { actor: 'homun:user' })).decide(out.id, { action: 'reject' });

    // the body write: refused, by code, with the id in the message
    await assert.rejects(
      cell.patch(out.id, { body: 'il nero torna per mano dell’agente' }),
      (err) =>
        err.code === 'PROPOSAL_REJECTED' &&
        err.message.toUpperCase().includes(out.id.toUpperCase()),
    );
    // nothing was written: the proposal is in the bin (`get` speaks the
    // bin — H1 — and answers null), and the target is the note it was
    assert.equal(await cell.get(out.id), null, 'the proposal is in the bin');
    assert.equal(
      (await cell.get(base.id)).body,
      'il mio colore preferito è il rosso [[Roma]]',
    );
    const v = await cell.verify();
    assert.equal(v.ok, true, `${JSON.stringify(v)}`);
  } finally {
    await e.close();
  }
});

// v0.6.23: over a refusal that stands NOTHING can be written — the title
// and the status too, not only the body — and a `delete` over the refused
// proposal is no road around it: the same code, `PROPOSAL_REJECTED`,
// nothing written. Until v0.6.22 the title patch and the status answered
// Ok and brought the row out of the bin with the queue still `rejected`.
test('PROPOSAL_REJECTED: the title, the status, and over a delete too', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the policy is the CLI's to set
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    const cellName = 'rifiuto-titolo';
    const cell = await e.cell(cellName);
    const base = await cell.put({
      body: 'il mio colore preferito è il rosso [[Roma]]',
      source: 'homun:test',
      confidence: 'stated',
    });
    run(['--root', rootDir, '--cell', 'rifiuto-titolo', 'policy', 'set', 'write=propose']);
    const out = await cell.propose({
      note: {
        body: 'il mio colore preferito è il nero [[Roma]]',
        source: 'homun:test',
        confidence: 'stated',
      },
      mode: 'supersede',
      target: base.id,
      reason: "l'utente l'ha detto",
    });
    // v0.7.0: the refusal is the user's gesture (the human actor)
    await (await e.cell(cellName, { actor: 'homun:user' })).decide(out.id, { action: 'reject' });

    const byCode = (err) => err.code === 'PROPOSAL_REJECTED';
    // the title: a header-only patch
    await assert.rejects(cell.patch(out.id, { title: 'un titolo ritoccato' }), byCode);
    // v0.7.0: the status is a `manage` action, and two gates stand before
    // it — for the AGENT the grants refuse first (NOT_GRANTED: an agent
    // never holds `manage`), for the PERSON the lapide of v0.6.23 stands
    // (PROPOSAL_REJECTED: the way back is reverting the decision)
    const user = await e.cell(cellName, { actor: 'homun:user' });
    const notGranted = (err) => err.code === 'NOT_GRANTED';
    await assert.rejects(cell.setStatus(out.id, 'active'), notGranted);
    await assert.rejects(user.setStatus(out.id, 'active'), byCode);
    // a delete over the bin lands — and is no road around the refusal
    await cell.delete(out.id);
    await assert.rejects(
      cell.patch(out.id, { body: 'il nero torna per mano dell’agente' }),
      byCode,
    );
    await assert.rejects(cell.setStatus(out.id, 'quarantined'), notGranted);
    await assert.rejects(user.setStatus(out.id, 'quarantined'), byCode);
    // nothing of it was written: the proposal is in the bin (`get` speaks
    // the bin — H1 — and answers null), and the target is the note it was
    assert.equal(await cell.get(out.id), null, 'the proposal is in the bin');
    assert.equal(
      (await cell.get(base.id)).body,
      'il mio colore preferito è il rosso [[Roma]]',
    );
    const v = await cell.verify();
    assert.equal(v.ok, true, `${JSON.stringify(v)}`);
  } finally {
    await e.close();
  }
});

// v0.6.10 (J2): verify() è una diagnosi in sola lettura e la riparazione
// è un passo esplicito. La cella del fixture v0.6.8 (una riga viva su un
// id purgato, scritta dal motore vecchio) viene copiata nella radice:
// verify() non cambia un byte, nomina il fantasma e dice che serve
// repair; repair() sposta il contenuto sotto un id nuovo, dimentica il
// vecchio, restituisce la mappa a chi l'ha chiamata — e non la salva
// da nessuna parte.
test('verify signals the phantom, repair moves it under a new id (J2)', async () => {
  const rootDir = root();
  const cellsDir = path.join(rootDir, 'cells');
  fs.mkdirSync(cellsDir, { recursive: true });
  const golden = path.join(
    __dirname, '..', '..', 'engramma-core', 'tests', 'golden', 'v068-put-after-purge.sqlite',
  );
  fs.copyFileSync(golden, path.join(cellsDir, 'fantasma-j2.sqlite'));
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  const cell = await e.cell('fantasma-j2');
  try {
    // the phantom is the live state the v0.6.8 engine left
    const phantom = '01' + '0'.repeat(16) + '00000895';
    assert.notEqual(await cell.get(phantom), null, 'the fixture holds the phantom row');

    // the diagnosis: it names the phantom, it says repair is needed,
    // and it changes nothing (judged with the cell open: closing it may
    // checkpoint a pre-existing WAL, and the close is not verify's act)
    const before = fs.readFileSync(path.join(cellsDir, 'fantasma-j2.sqlite'));
    const v = await cell.verify();
    assert.equal(v.ok, false, JSON.stringify(v));
    assert.deepEqual(v.phantomPurged, [phantom], JSON.stringify(v));
    const after = fs.readFileSync(path.join(cellsDir, 'fantasma-j2.sqlite'));
    assert.deepEqual(after, before, 'verify is read-only: not one byte moves');

    // the repair: the content lives under a NEW id, the map says which
    const r = await cell.repair();
    assert.equal(r.moved.length, 1, JSON.stringify(r));
    const [m] = r.moved;
    assert.equal(m.old, phantom);
    assert.match(m.new, /^[0-9A-HJKMNP-TV-Z]{26}$/);
    assert.notEqual(m.new, phantom);
    const moved = await cell.get(m.new);
    assert.equal(moved.body, 'quokkaviolaceo zibellinotremante ritorno');
    assert.equal(moved.title, 'la nota che non torna');
    assert.equal(await cell.get(phantom), null, 'the old id is gone');
    const s = await cell.search({ text: 'quokkaviolaceo', k: 10 });
    assert.ok(s.every((h) => h.id !== phantom), 'the search answers the new id only');
    assert.ok(s.some((h) => h.id === m.new), 'the moved content is findable');

    // verify is green after, and repairing again does nothing
    const v2 = await cell.verify();
    assert.equal(v2.ok, true, JSON.stringify(v2));
    assert.deepEqual(v2.phantomPurged, []);
    const r2 = await cell.repair();
    assert.deepEqual(r2.moved, [], 'the repair is once');
  } finally {
    await e.close();
  }
});

// v0.6.10 (J3): the refusal itself. A fake binary — or an old one —
// pointed at by ENGRAMMA_BIN makes the bench refuse to start with a
// message that names both sides, instead of dropping three random view
// tests with a schema error nobody asked for.
test('the bench refuses a CLI that is not the addon\'s own build (J3)', async () => {
  const info = buildInfo();
  assert.match(info.commit, /^[0-9a-f]+(-dirty)?$/);
  assert.equal(typeof info.schema, 'number');

  // a fake binary that speaks the OLD shape: the refusal names it
  const stub = path.join(TMP, 'engramma-vecchio.sh');
  fs.writeFileSync(stub, '#!/bin/sh\necho "engramma 0.1.0-dev (commit deadbee, schema 20)"\n');
  fs.chmodSync(stub, 0o755);
  assert.throws(
    () => assertCliMatchesAddon(stub, info),
    (err) =>
      err.message.includes('deadbee') &&
      err.message.includes('schema 20') &&
      err.message.includes(info.commit) &&
      err.message.includes('ricostruisci o imposta ENGRAMMA_BIN'),
    'the message names both sides and the way out',
  );

  // a binary that says nothing about its commit: refused all the same
  const mute = path.join(TMP, 'engramma-muto.sh');
  fs.writeFileSync(mute, '#!/bin/sh\necho "engramma 0.1.0-dev"\n');
  fs.chmodSync(mute, 0o755);
  assert.throws(() => assertCliMatchesAddon(mute, info), /non dice il suo commit/);

  // one that agrees: nothing happens (the suite runs)
  const good = path.join(TMP, 'engramma-uguale.sh');
  fs.writeFileSync(
    good,
    `#!/bin/sh\necho "engramma 0.1.0-dev (commit ${info.commit}, schema ${info.schema})"\n`,
  );
  fs.chmodSync(good, 0o755);
  const parsed = assertCliMatchesAddon(good, info);
  assert.equal(parsed.commit, info.commit);
  assert.equal(parsed.schema, info.schema);
});

// v0.6.21 (F3): putNotes — a lot in ONE transaction, with `put`'s contract.
// Homun's backfill of a history: ten thousand messages, one `put` at a
// time before; from here the lot. The ids are deterministic (an entry's
// id is a function of the entry, as in history-store.ts): a lot run again
// REWRITES, never duplicates — the same guarantee the single `put` gives.
test('putNotes(): the lot writes, rewrites, never duplicates, and reports', async () => {
  const e = await engine();
  const cell = await e.cell('lotto', { actor: 'homun:story' });
  const idOf = (i) => `01${'0'.repeat(16)}${String(i).padStart(8, '0')}`;
  const lot = (from, to, text) =>
    Array.from({ length: to - from + 1 }, (_, k) => ({
      id: idOf(from + k),
      noteType: 'event',
      body: `${text} ${from + k}`,
      tags: [`entry/${from + k}`],
      source: 'homun:chat/1',
      confidence: 'stated',
      extensions: { 'x-homun': { entryId: from + k } },
    }));
  let r = await cell.putNotes(lot(1, 500, 'il primo indice'));
  assert.deepEqual({ ...r }, { notes: 500, created: 500, rewritten: 0 });
  r = await cell.putNotes(lot(1, 500, 'il re-index'));
  assert.deepEqual({ ...r }, { notes: 500, created: 0, rewritten: 500 });
  r = await cell.putNotes(lot(498, 502, 'ancora'));
  assert.deepEqual({ ...r }, { notes: 5, created: 2, rewritten: 3 });
  assert.equal((await cell.list({ limit: 1000 })).length, 502, 'no duplicate was born');
  const one = await cell.get(idOf(1));
  assert.equal(one.body, 'il re-index 1');
  assert.equal(one.version, 2, 'a rewrite, not a new note');
  assert.equal(one.tags[0], 'entry/1', "the rewrite keeps the entry's tag");
  // the note the third lot rewrote again
  const five = await cell.get(idOf(500));
  assert.equal(five.body, 'ancora 500');
  assert.equal(five.version, 3);
  const v = await cell.verify();
  assert.equal(v.ok, true, v.mismatch);
  await e.close();
});

// An invalid note fails the WHOLE lot — nothing is written — and the error
// is the one `put` gives for that note (INVALID_NOTE), with the note's
// position in the lot in front of its words (and its id, when given; an
// id that is not a ULID is NOT_FOUND, as for `put`). So does an id the lot
// carries twice: one id, one writing. The empty lot is nothing: no
// operation, a report of zeros.
test('putNotes(): an invalid note fails the whole lot and nothing is written', async () => {
  const e = await engine();
  const cell = await e.cell('lotto-invalido', { actor: 'homun:story' });
  const good = (i) => ({ body: `nota ${i}`, source: 's', confidence: 'stated' });
  await cell.putNotes([good(1), good(2)]);
  const refused = async (lot, code, ...words) => {
    await assert.rejects(cell.putNotes(lot), (err) => {
      assert.equal(err.code, code, `message: ${err.message}`);
      for (const w of words) assert.ok(err.message.includes(w), `"${err.message}" does not say "${w}"`);
      return err instanceof Error;
    });
  };
  await refused(
    [good(3), { body: 'x', source: 's', confidence: 'boh' }, good(4)],
    'INVALID_NOTE',
    'note 2 of the lot',
  );
  await refused(
    [{ ...good(3), id: 'non-e-un-ulid' }],
    'NOT_FOUND',
    'note 1 of the lot',
    'id non-e-un-ulid',
  );
  // the same id twice in the lot: refused before a note is built, with
  // the id and the two positions (counted from 1)
  const twice = '01AAAAAAAAAAAAAAAAAAAAAAAA';
  await refused(
    [{ ...good(3), id: twice }, { ...good(4), id: twice }],
    'INVALID_NOTE',
    twice,
    'positions 1 and 2',
  );
  await refused(
    [good(3), { ...good(4), id: twice }, good(5), { ...good(6), id: twice }],
    'INVALID_NOTE',
    twice,
    'positions 2 and 4',
  );
  assert.equal((await cell.list()).length, 2, 'nothing of the lot was written');
  const before = (await cell.verify()).ops;
  assert.deepEqual({ ...(await cell.putNotes([])) }, { notes: 0, created: 0, rewritten: 0 });
  assert.equal((await cell.verify()).ops, before, 'the empty lot writes no operation');
  await e.close();
});

// v0.7.0 (DESIGN § 8.7): the judgment at creation. A host actor writes
// under the basic concession of «personale libero»; when a person revokes
// it from the CLI (the preset «gestisci i permessi» is the state of that
// one act), the SAME open cell refuses the next write with the stable code
// — nothing written — and the owner still writes. The words say why.
test('NOT_GRANTED: a host actor that holds nothing does not write; the owner does', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the per-test assertion below says so
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun:bot-7' });
  try {
    // the cell is born under the judge: `init` is `scrivi`, and the basic
    // concession covers it; a first write lands
    const cell = await e.cell('permessi');
    const first = await cell.put({ body: 'la prima', source: 'homun:test', confidence: 'stated' });
    assert.ok(first.id, 'the write under the basic concession lands');

    // the list says the preset, and the basic concession is there
    const list = JSON.parse(run(['--root', rootDir, 'grants', 'list', '--json']).stdout);
    assert.equal(list.preset, 'libero');
    assert.ok(
      list.grants.some((g) => g.subject === 'host:*' && g.in_force),
      'the basic concession of the host is in the list',
    );

    // a person revokes it: the preset becomes «gestisci i permessi»
    run(['--root', rootDir, 'grants', 'revoke', '--all-hosts']);
    const after = JSON.parse(run(['--root', rootDir, 'grants', 'list', '--json']).stdout);
    assert.equal(after.preset, 'gestisci');

    // the open cell sees it at the next write: NOT_GRANTED, nothing written
    await assert.rejects(
      () => cell.put({ body: 'la seconda', source: 'homun:test', confidence: 'stated' }),
      (err) => err.code === 'NOT_GRANTED' && /not granted/.test(err.message),
    );
    assert.equal((await cell.list()).length, 1, 'nothing was written');
    // and a cell it would create is not born
    await assert.rejects(() => e.cell('mai-nata'), (err) => err.code === 'NOT_GRANTED');
    assert.equal(fs.existsSync(path.join(rootDir, 'cells', 'mai-nata.sqlite')), false);

    // the owner still writes — through the same engine, with its own actor
    // the human class is `user`, `*:user`, `user@*` (Homun's interface: homun:user)
    const owner = await e.cell('permessi', { actor: 'homun:user' });
    await owner.put({ body: 'del proprietario', source: 'homun:test', confidence: 'stated' });
    assert.equal((await cell.list()).length, 2);

    // the CLI says the same, with its exit code
    const refused = require('node:child_process').spawnSync(
      cli,
      ['--root', rootDir, '--cell', 'permessi', 'grants', 'explain', 'homun:bot-7', 'permessi'],
      { encoding: 'utf8' },
    );
    assert.equal(refused.status, 0);
    assert.match(refused.stdout, /deny write/);
  } finally {
    await e.close();
  }
});

// v0.7.0: a cell that ALREADY EXISTS is judged at the open. The binding
// arms the judge on two roads — at the birth (`create_with_judge`: `init`
// is asked) and at every open (`set_judge`) — and the second is the road
// of every restart: Homun opens a root whose cells are already there, and
// `create_with_judge` never runs for them. Without this proof a binding
// that forgot `set_judge` stayed green: the cell born in the test was
// armed at its birth, and never reopened. Here one engine gives the cell
// its birth and closes; the person revokes the host's concession while no
// engine is open; the next engine — the restart — opens the cell and
// answers NOT_GRANTED at the first write, nothing written.
test('NOT_GRANTED: a cell that already exists is judged at the open (the restart)', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the revocation is the CLI's to write
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  // the first run: the cell is born under the judge, a write lands
  const first = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun:bot-7' });
  try {
    const born = await first.cell('al-riavvio');
    await born.put({ body: 'la prima corsa', source: 'homun:test', confidence: 'stated' });
    assert.equal((await born.list()).length, 1, 'the first write lands');
  } finally {
    await first.close();
  }
  assert.ok(fs.existsSync(path.join(rootDir, 'cells', 'al-riavvio.sqlite')), 'the cell is on disk');

  // a person revokes the host's concession while no engine is open
  run(['--root', rootDir, 'grants', 'revoke', '--all-hosts']);

  // the restart: the cell exists — it is opened, not created — and judged
  const again = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun:bot-7' });
  try {
    const cell = await again.cell('al-riavvio');
    await assert.rejects(
      () => cell.put({ body: 'la seconda corsa', source: 'homun:test', confidence: 'stated' }),
      (err) => err.code === 'NOT_GRANTED' && /not granted/.test(err.message),
    );
    assert.equal((await cell.list()).length, 1, 'nothing was written by the restart');
    // the owner, through the same engine, still writes
    const owner = await again.cell('al-riavvio', { actor: 'homun:user' });
    await owner.put({ body: 'del proprietario', source: 'homun:test', confidence: 'stated' });
    assert.equal((await cell.list()).length, 2);
  } finally {
    await again.close();
  }
});

// v0.7.0 (tappa 3, DESIGN § 8.7): the management of the concessions from
// the binding. The round trip of a tool: linked by hand, conceded,
// restricted, asked for, answered, denied, revoked — and the owner, who
// never asks. Conceding and restricting are the USER's gestures
// (`docs/node.md`); the contract proves the surface, not the gesture.
test('engine.grants: the concessions round trip — of, explain, concede, restrict, request, queue, answer, deny, revoke, list', async () => {
  const e = await engine();
  try {
    const tool = await e.addTool('my-tool');
    assert.match(tool.id, /^tool:[0-9a-f]{64}$/, 'the id is the public key');
    assert.equal(tool.actor, 'mcp:my-tool');
    assert.equal(tool.label, 'my-tool');
    // a fresh tool holds nothing
    assert.deepEqual(await e.grants.of(tool.actor, 'mem'), []);
    const granted = await e.grants.concede({
      tool: 'my-tool', on: 'mem', actions: ['write', 'propose', 'read'], until: '+1h', note: 'per provare',
    });
    assert.equal(granted.subject, tool.id);
    assert.equal(granted.actor, tool.actor, 'the alias resolves in the tool');
    assert.equal(granted.cell, 'mem');
    assert.deepEqual(granted.actions, ['read', 'propose', 'write']);
    assert.equal(granted.inForce, true);
    assert.ok(granted.until, 'the expiry is said');
    assert.deepEqual(await e.grants.of(tool.actor, 'mem'), ['read', 'propose', 'write']);
    assert.deepEqual(await e.grants.of(tool.actor, 'other'), [], 'on another cell: nothing');
    // `propose` and no `write`: the words say the way (a restriction only
    // takes away — `propose` must already be held)
    await e.grants.restrict(granted.id, { actions: ['read', 'propose'] });
    const explained = await e.grants.explain(tool.actor, 'mem');
    const write = explained.find((r) => r.action === 'write');
    assert.equal(write.allowed, false);
    assert.match(write.words, /use `propose`/);
    assert.equal(explained.find((r) => r.action === 'read').allowed, true);
    // and the cell answers the same: NOT_GRANTED, the pointer, nothing written
    const cell = await e.cell('mem', { actor: tool.actor });
    await assert.rejects(
      () => cell.put({ body: 'x', source: 'homun:test', confidence: 'stated' }),
      (err) => err.code === 'NOT_GRANTED' && /use `propose`/.test(err.message),
    );
    assert.equal((await cell.list()).length, 0, 'nothing was written');
    // the list, filtered — and the preset
    const mine = await e.grants.list({ tool: 'my-tool' });
    assert.equal(mine.grants.length, 1);
    assert.equal(mine.preset, 'libero');
    const all = await e.grants.list();
    assert.ok(all.grants.some((g) => g.subject === 'host:*'), 'the basic concession is there');
    assert.ok(all.grants.length >= 2);
    // the queue: a request answered, another denied
    const ask = await e.grants.request({ tool: 'my-tool', on: 'mem', actions: ['delete'], note: 'per pulire' });
    assert.equal(ask.subject, tool.id);
    assert.equal(ask.closed, undefined, 'open while nobody answered (absent, as the dts says)');
    assert.equal((await e.grants.queue()).map((q) => q.id).join(), ask.id);
    const answered = await e.grants.answer(ask.id, { until: '+2h', note: 'va bene' });
    assert.deepEqual(answered.actions, ['delete']);
    assert.equal((await e.grants.queue()).length, 0);
    assert.deepEqual(await e.grants.of(tool.actor, 'mem'), ['read', 'propose', 'delete'], 'the canonical order');
    const ask2 = await e.grants.request({ tool: 'my-tool', on: 'mem', actions: ['write'] });
    const denied = await e.grants.deny(ask2.id, 'no');
    assert.equal(denied.id, ask2.id);
    assert.equal(denied.closed, 'denied');
    assert.equal((await e.grants.queue()).length, 0);
    assert.deepEqual(await e.grants.of(tool.actor, 'mem'), ['read', 'propose', 'delete'], 'a denial grants nothing');
    // everything the tool holds on the cell, with one act — and the
    // promise says what it took: the two concessions that were in force
    const taken = await e.grants.revoke(undefined, { tool: 'my-tool', on: 'mem' });
    assert.deepEqual(taken.map((g) => g.id).sort(), [answered.id, granted.id].sort(), 'the two that were in force');
    assert.equal(taken.every((g) => g.inForce === false), true, 'none is in force now');
    assert.deepEqual(await e.grants.of(tool.actor, 'mem'), []);
    // a subject that holds nothing: the act lands, and takes nothing
    assert.deepEqual(await e.grants.revoke(undefined, { tool: 'my-tool', on: 'other' }), []);
    assert.equal((await e.grants.list({ tool: 'my-tool' })).grants.every((g) => !g.inForce), true);
    // the owner never asks; the errors of use
    assert.deepEqual(await e.grants.of('homun:user', 'mem'), [
      'read', 'propose', 'write', 'delete', 'share', 'manage',
      'add', 'update', 'importpdf', 'readonce', 'trash', 'createcell', 'importdocs',
    ]);
    await assert.rejects(
      () => e.grants.concede({ tool: 'my-tool', on: 'mem', actions: ['manage'] }),
      (err) => err.code === 'INVALID_ARGUMENT' && /owner's alone/.test(err.message),
    );
    await assert.rejects(
      () => e.grants.concede({ tool: 'nobody', on: 'mem', actions: ['read'] }),
      (err) => err.code === 'NOT_FOUND',
    );
    await assert.rejects(
      () => e.grants.concede({ on: 'mem', actions: ['read'] }),
      (err) => err.code === 'INVALID_ARGUMENT' && /ONE subject/.test(err.message),
    );
    await assert.rejects(
      () => e.grants.request({ tool: 'my-tool', actions: ['read'] }),
      (err) => err.code === 'INVALID_ARGUMENT' && /one cell/.test(err.message),
    );
  } finally {
    await e.close();
  }
});

// v0.7.0 (tappa 3): the events of the grants — a request, an expiry
// within the window (once), a revocation — and `off()`.
test('grants events: grant_requested, grant_expiring once, grant_revoked — and off() stops them', async () => {
  const e = await engine();
  const events = [];
  const off = e.grants.onEvent((ev) => events.push(ev), { expiringWindowMs: 3_600_000 });
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
  try {
    const tool = await e.addTool('the-tool');
    // a concession that ends within the hour: announced once
    const g = await e.grants.concede({ tool: 'the-tool', on: 'mem', actions: ['write', 'propose', 'read'], until: '+30m' });
    await sleep(1500);
    const expiring = events.filter((ev) => ev.type === 'grant_expiring');
    assert.equal(expiring.length, 1, 'the expiring concession is announced once');
    assert.equal(expiring[0].grant.id, g.id);
    assert.equal(expiring[0].windowMs, 3_600_000);
    await sleep(1200);
    assert.equal(events.filter((ev) => ev.type === 'grant_expiring').length, 1, 'and not again');
    // the tool writes on an OPEN cell of this engine, granted
    const cell = await e.cell('mem', { actor: tool.actor });
    const written = await cell.put({ body: 'scritta dallo strumento', source: 'mcp:the-tool', confidence: 'inferred' });
    assert.equal((await cell.list()).length, 1);
    // a request: the queue has a new one
    const ask = await e.grants.request({ tool: 'the-tool', on: 'mem', actions: ['delete'], note: 'per favore' });
    await sleep(1500);
    const requested = events.filter((ev) => ev.type === 'grant_requested');
    assert.equal(requested.length, 1);
    assert.equal(requested[0].request.id, ask.id);
    // a revocation — the CLI's road from another process lands the same way
    await e.grants.revoke(g.id, { note: 'basta' });
    await sleep(1500);
    const revoked = events.filter((ev) => ev.type === 'grant_revoked');
    assert.equal(revoked.length, 1);
    assert.equal(revoked[0].kind, 'revoca');
    assert.equal(revoked[0].grant, g.id);
    // the tool holds nothing now: the OPEN cell answers NOT_GRANTED at the
    // next write (the judge at creation reads the registry at every
    // write). The write of before the revocation keeps its effect — the
    // revoca does not change the past; the operations a device wrote
    // AFTER it, offline, are the core's proof (`grants_arrival.rs`: the
    // shape cannot be written from the binding, whose judge is never
    // stale)
    assert.deepEqual(await e.grants.of(tool.actor, 'mem'), [], 'the tool holds nothing now');
    await assert.rejects(
      () => cell.put({ body: 'dopo', source: 'mcp:the-tool', confidence: 'inferred' }),
      (err) => err.code === 'NOT_GRANTED',
    );
    assert.equal((await cell.get(written.id)).status, 'active', 'the past keeps its effect');
    assert.equal((await cell.list()).length, 1, 'nothing more was written');
    off();
    await e.grants.concede({ tool: 'the-tool', on: 'mem', actions: ['read'] });
    await sleep(1200);
    assert.equal(events.length, 3, 'after off() nothing more arrives');
  } finally {
    off();
    await e.close();
  }
});

// v0.6.18 (F3), in the contract (v0.7.0 tappa 3): `STALE_TARGET` was sent
// but never listed among the codes — the client read `IO`, and went
// looking for a disk fault.
test('STALE_TARGET: a second correction of a target already corrected is refused with its own code', async () => {
  const cli = engrammaBin();
  if (!cli) return; // no binary around: the policy is the CLI's to set
  const run = (args) => {
    const r = require('node:child_process').spawnSync(cli, args, { encoding: 'utf8' });
    assert.equal(r.status, 0, `${args.join(' ')}\n${r.stdout}${r.stderr}`);
    return r;
  };
  const rootDir = root();
  const e = await Engine.open({ root: rootDir, embedder: 'none', actor: 'homun' });
  try {
    const cell = await e.cell('stale');
    const base = await cell.put({ body: 'il treno parte alle nove [[Roma]]', source: 'homun:test', confidence: 'stated' });
    run(['--root', rootDir, '--cell', 'stale', 'policy', 'set', 'write=propose']);
    const user = await e.cell('stale', { actor: 'homun:user' });
    const first = await cell.propose({
      note: { body: 'il treno parte alle dieci [[Roma]]', source: 'homun:test', confidence: 'stated' },
      mode: 'supersede', target: base.id,
    });
    const second = await cell.propose({
      note: { body: 'il treno parte alle undici [[Roma]]', source: 'homun:test', confidence: 'stated' },
      mode: 'supersede', target: base.id,
    });
    assert.equal(first.status, 'pending');
    assert.equal(second.status, 'pending');
    await user.decide(first.id, { action: 'accept' });
    await assert.rejects(
      () => user.decide(second.id, { action: 'accept' }),
      (err) => err.code === 'STALE_TARGET' && /no longer active/.test(err.message),
      'the code is STALE_TARGET, not IO',
    );
    const rows = await cell.proposals();
    assert.equal(rows.find((r) => r.id === second.id).state, 'pending', 'the proposal stays in the queue');
  } finally {
    await e.close();
  }
});

// v0.7.0 (tappa 3): `user:x` looks like a person and is not one — the
// human class is `user`, `<something>:user`, `user@<something>`.
test('`user:x` is not of the human class: INVALID_ARGUMENT, the three forms in the words', async () => {
  const e = await engine();
  try {
    const cell = await e.cell('mem', { actor: 'user:fabio' });
    await assert.rejects(
      () => cell.put({ body: 'x', source: 'homun:test', confidence: 'stated' }),
      (err) =>
        err.code === 'INVALID_ARGUMENT' &&
        /`user`/.test(err.message) &&
        /<something>:user/.test(err.message) &&
        /user@<something>/.test(err.message),
    );
    assert.equal((await cell.list()).length, 0, 'nothing was written');
    // the three forms of the class are the owner's
    for (const actor of ['user', 'homun:user', 'user@cli']) {
      const owner = await e.cell('mem', { actor });
      await owner.put({ body: `da ${actor}`, source: 'homun:test', confidence: 'stated' });
    }
    assert.equal((await cell.list()).length, 3);
  } finally {
    await e.close();
  }
});

// v0.7.0 (tappa 3): the types of the management API are in the contract.
test('index.d.ts declares engine.grants, addTool and the GrantsEvent union', () => {
  const dts = fs.readFileSync(path.join(__dirname, '..', 'index.d.ts'), 'utf8');
  assert.match(dts, /export declare class Grants \{/);
  assert.match(dts, /get grants\(\): Grants/);
  assert.match(dts, /addTool\(label: string\): Promise<ToolView>/);
  const grants = dts.match(/export declare class Grants \{[\s\S]*?\n\}/);
  assert.ok(grants, 'the Grants class is declared');
  for (const m of ['list', 'queue', 'of', 'explain', 'concede', 'restrict', 'revoke', 'request', 'answer', 'deny', 'onEvent']) {
    assert.match(grants[0], new RegExp(`\\b${m}\\(`), `Grants declares ${m}`);
  }
  assert.match(dts, /export type GrantsEvent =/);
  for (const t of ['grant_requested', 'grant_expiring', 'grant_revoked']) {
    assert.match(dts, new RegExp(`type: '${t}'`), `the union has ${t}`);
  }
  // the rule, next to decide()'s
  assert.match(grants[0], /only from a user's gesture/i);
});

test('an authorized passage resolves only its active parent by ID', async () => {
  const dir = root();
  const bin = engrammaBin();
  assert.ok(bin, 'build the matching CLI before testing passage citations');
  const cli = (...args) => require('node:child_process').execFileSync(bin, ['--root', dir, ...args]);
  cli('init');
  cli('cell', 'create', 'docs', '--documents');
  const engine = await Engine.open({ root: dir, actor: 'homun', embedder: 'none' });
  try {
    const cell = await engine.cell('docs', { actor: 'homun' });
    const put = (noteType, body, extensions) =>
      cell.put({ noteType, body, extensions, source: 'homun', confidence: 'stated' });
    const first = await put('document', '# Atlas.pdf\n\nFirst');
    const second = await put('document', '# Atlas.pdf\n\nSecond');
    const passage = id => put('passage', 'Delivery\n\n## Relations\n- part_of:: [[Atlas.pdf]]',
      { 'x-document': id, 'x-anchor': { page: 2, order: 0 } });
    const p = await passage(second.id);
    const reader = engine.reader('homun:bot-a');
    const answer = await reader.passageCitation('docs', p.id);
    assert.equal(answer.cell, 'docs');
    await assert.rejects(reader.passageCitation('absent', p.id), { code: 'NOT_GRANTED' });
    assert.equal(answer.documentId, second.id);
    assert.equal(answer.passageId, p.id);
    assert.equal(answer.page, 2);
    assert.equal(answer.corrected, false);
    await cell.patch(p.id, { extensions: { 'x-corrected': true } });
    const updated = await reader.passageCitation('docs', p.id);
    assert.deepEqual(updated, { ...answer, corrected: true });
    const { review } = require('../example/passaggi.js');
    const result = await review(reader, 'docs', [{ documentId: second.id, passageId: p.id }], payload => {
      assert.deepEqual(JSON.parse(payload), [{ key: 'P1', text: 'Delivery', corrected: true }]);
    });
    assert.equal(result.evidence[0].source.corrected, true);
    assert.ok(answer.citation.endsWith('[' + second.id + ']'));
    assert.equal(await reader.passageCitation('docs', first.id), null);
    assert.equal(await reader.passageCitation('docs', (await passage('missing')).id), null);
    await cell.delete(second.id);
    assert.equal(await reader.passageCitation('docs', p.id), null);
    await engine.grants.revoke((await engine.grants.list()).grants.find(g => g.subject === 'host:*').id);
    await assert.rejects(reader.passageCitation('docs', p.id), { code: 'NOT_GRANTED' });
  } finally { await engine.close(); }
});

test('short review binds the full selection to live sources, including after inference', async () => {
  const { review } = require('../example/passaggi.js');
  const dir = root();
  const cli = (...args) => require('node:child_process').execFileSync(engrammaBin(), ['--root', dir, ...args]);
  cli('init');
  cli('cell', 'create', 'docs', '--documents');
  const engine = await Engine.open({ root: dir, actor: 'homun', embedder: 'none' });
  try {
    const cell = await engine.cell('docs', { actor: 'homun' });
    const reader = engine.reader('homun:bot-a');
    const put = (noteType, body, extensions) =>
      cell.put({ noteType, body, extensions, source: 'homun', confidence: 'stated' });
    const refs = [];
    for (const date of ['Monday', 'Tuesday']) {
      const doc = await put('document', '# Atlas.pdf\n\n' + date);
      const note = await put('passage', date + '\n\n## Relations\n- part_of:: [[Atlas.pdf]]\n',
        { 'x-document': doc.id, 'x-anchor': { page: 1, order: 0 } });
      refs.push({ documentId: doc.id, passageId: note.id });
    }
    const run = (items, model = () => assert.fail('unexpected inference')) =>
      review(reader, 'docs', items, model);
    assert.deepEqual(await run([]), { status: 'no_selection' });
    assert.deepEqual(await run([refs[0], refs[0]]), { status: 'ambiguous_selection' });
    assert.deepEqual(await run([{ ...refs[0], documentId: refs[1].documentId }]), { status: 'unavailable' });
    for (const order of [refs, [...refs].reverse()]) {
      const result = await run(order, payload => {
        assert.deepEqual(JSON.parse(payload), order.map((ref, i) =>
          ({ key: 'P' + (i + 1), text: ref === refs[0] ? 'Monday' : 'Tuesday' })));
        return { assessment: 'conflicting', keys: ['P2', 'P1'], citation: 'fake' };
      });
      assert.equal(result.assessment, 'conflicting');
      assert.deepEqual(result.evidence.map(e => e.source.documentId), order.map(r => r.documentId));
      assert.ok(result.evidence.every(e => e.source.citation.endsWith('[' + e.source.documentId + ']')));
    }
    for (const assessment of ['supported', 'missing', 'uncertain', 'conflicting']) {
      const result = await run([refs[0]], () => ({ assessment, keys: ['P1'] }));
      assert.equal(result.assessment, assessment === 'conflicting' ? 'uncertain' : assessment);
    }
    assert.equal((await run(refs, () => ({ assessment: 'supported', keys: ['P1', 'P9'] }))).assessment, 'uncertain');
    assert.deepEqual(await run(refs, async () => {
      await cell.patch(refs[0].passageId, { body: 'x'.repeat(4096) + ' not agreed' });
    }), { status: 'changed' });
    assert.deepEqual(await run(refs), { status: 'too_large' });
    const direct = await review(reader, 'docs', refs);
    assert.equal(direct.status, 'reviewed');
    assert.equal(direct.assessment, null);
    assert.equal(direct.evidence[0].text, 'x'.repeat(4096) + ' not agreed');
    assert.equal(direct.evidence[1].source.documentId, refs[1].documentId);
    await assert.rejects(run([refs[1]], () => { throw Error('cancelled'); }), /cancelled/);
    await assert.rejects(run([refs[1]], async () => {
      await engine.grants.revoke((await engine.grants.list()).grants.find(g => g.subject === 'host:*').id);
    }), { code: 'NOT_GRANTED' });
  } finally { await engine.close(); }
});

test('short review requires one explicit project and discards a stale selection', async () => {
  const { reviewProject } = require('../example/passaggi.js');
  const doc = '01MAAXZVVZJKCJWHJ77P9T5X2R';
  const passage = '01MAAXZVX6441R9WRC70PJFRPJ';
  const groups = [
    { projectId: 'A', cell: 'docs', selection: [{ documentId: doc, passageId: passage, linkId: 'original' }] },
    { projectId: 'B', cell: 'other', selection: [{ documentId: doc, passageId: passage, linkId: 'original' }] },
  ];
  let reads = 0;
  let revision = 1;
  const reader = {
    async get(cell, id) {
      reads++;
      assert.equal(cell, 'docs');
      return id === doc ? { noteType: 'document', id, version: 1 } :
        { noteType: 'passage', id, version: 1, body: 'Monday', extensions: { 'x-document': doc } };
    },
    async passageCitation(cell, passageId) {
      assert.equal(cell, 'docs');
      return { cell, documentId: doc, passageId, corrected: false };
    },
  };
  const never = () => assert.fail('unexpected inference');
  const current = () => ({ revision, groups });
  for (const id of [null, '', 'B ', 'unknown']) {
    assert.deepEqual(await reviewProject(reader, current, id, never), { status: 'choose_project' });
  }
  groups.push(groups[0]);
  assert.deepEqual(await reviewProject(reader, current, 'A', never), { status: 'choose_project' });
  groups.pop();
  groups[0].selection[0].linkId = ' ';
  assert.deepEqual(await reviewProject(reader, current, 'A', never), { status: 'ambiguous_selection' });
  groups[0].selection[0].linkId = 'original';
  assert.equal(reads, 0);
  const pending = reviewProject(reader, current, 'A', never);
  revision++;
  assert.deepEqual(await pending, { status: 'changed' });
  assert.deepEqual(await reviewProject(reader, current, 'A', () => { groups[0].selection.pop(); }),
    { status: 'changed' });
  assert.deepEqual(await reviewProject(reader, current, 'A', never), { status: 'no_selection' });
});

test('short review reopens only a current citation in its own project', async () => {
  const { reviewProject, reopenProject } = require('../example/passaggi.js');
  const dir = root();
  const cli = (...args) => require('node:child_process').execFileSync(engrammaBin(), ['--root', dir, ...args]);
  cli('init');
  cli('cell', 'create', 'docs', '--documents');
  const engine = await Engine.open({ root: dir, actor: 'homun', embedder: 'none' });
  try {
    const cell = await engine.cell('docs', { actor: 'homun' });
    const reader = engine.reader('homun:bot-a');
    const put = (noteType, body, extensions) =>
      cell.put({ noteType, body, extensions, source: 'homun', confidence: 'stated' });
    const doc = await put('document', '# Atlas.pdf\n\nFirst');
    const note = await put('passage', 'Delivery Monday',
      { 'x-document': doc.id, 'x-anchor': { page: 1, order: 0 } });
    const ref = { documentId: doc.id, passageId: note.id, linkId: 'first' };
    const groups = ['A', 'B'].map(projectId => ({ projectId, cell: 'docs', selection: [ref] }));
    let revision = 1;
    const current = () => ({ revision, groups });
    const select = async () => (await reviewProject(reader, current, 'A', () => null)).evidence[0];
    const open = item => reopenProject(reader, current, 'A', item);
    const manual = await reviewProject(reader, current, 'A');
    assert.equal(manual.assessment, null);
    assert.equal((await open(manual.evidence[0])).text, 'Delivery Monday');
    let item = await select();
    assert.deepEqual(manual.evidence[0], item);
    revision++;
    const live = await open(item);
    assert.equal(live.status, 'opened');
    assert.equal(live.text, 'Delivery Monday');
    assert.deepEqual(live.source, item.source);
    assert.deepEqual(await reopenProject(null, current, 'B', item), { status: 'unavailable' });
    groups[0].selection = [];
    assert.deepEqual(await reopenProject(null, current, 'A', item), { status: 'unavailable' });
    groups[0].selection = [{ ...ref, linkId: 'replacement' }];
    revision++;
    assert.deepEqual(await open(item), { status: 'unavailable' });
    assert.deepEqual(await reopenProject(null, current, 'A', item), { status: 'unavailable' });
    item = await select();
    assert.equal(item.linkId, 'replacement');
    assert.equal((await open(item)).status, 'opened');
    const legacy = { ...item };
    delete legacy.linkId;
    assert.deepEqual(await reopenProject(null, current, 'A', legacy), { status: 'unavailable' });
    const pending = open(item);
    revision++;
    assert.deepEqual(await pending, { status: 'changed' });
    assert.deepEqual(await open({ ...item, text: 'Tuesday' }), { status: 'changed' });
    await cell.patch(doc.id, { title: 'Revised' });
    assert.deepEqual(await open(item), { status: 'changed' });
    const revised = await select();
    await cell.patch(note.id, { body: 'Delivery Tuesday' });
    assert.deepEqual(await open(revised), { status: 'changed' });
    const fresh = await select();
    assert.equal((await open(fresh)).text, 'Delivery Tuesday');
    await cell.delete(note.id);
    assert.deepEqual(await open(fresh), { status: 'unavailable' });
    await engine.grants.revoke((await engine.grants.list()).grants.find(g => g.subject === 'host:*').id);
    await assert.rejects(reviewProject(reader, current, 'A'), { code: 'NOT_GRANTED' });
    await assert.rejects(open(fresh), { code: 'NOT_GRANTED' });
  } finally { await engine.close(); }
});
