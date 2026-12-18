// SPDX-License-Identifier: Apache-2.0

// v0.6.2 (S3): the pairing across TWO Node processes, on loopback
// without a relay — the SAS compared by the test and confirmed from both
// sides, the refusals (one side says no, nobody answers, the ticket
// expires by hand), confirm before the digits, the QR form entering.
// The S4 event tests (arrived, removed, the resting cycle) live here
// too: they need two processes with the service on.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const readline = require('node:readline');
const { spawn } = require('node:child_process');

// v0.6.11 (K3): the bench folder of this file — its own, new, and
// cleaned at the end of the run (failures included)
const TMP = require('./tmpdir.js').testTmp('sync-pair');

/** One device, its own Node process. */
class Peer {
  constructor(env = {}) {
    this.child = spawn(process.execPath, [path.join(__dirname, 'sync-peer.js')], {
      cwd: __dirname,
      stdio: ['pipe', 'pipe', 'inherit'],
      env: { ...process.env, ...env },
    });
    this.rl = readline.createInterface({ input: this.child.stdout });
    this.next = 1;
    this.pending = new Map();
    this.rl.on('line', (line) => {
      if (!line.trim()) return;
      const res = JSON.parse(line);
      const settle = this.pending.get(res.id);
      if (settle) {
        this.pending.delete(res.id);
        settle(res);
      }
    });
  }

  cmd(op, args = {}) {
    const id = this.next++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, (res) => {
        if (res.ok) resolve(res.out);
        else {
          const err = new Error(res.message);
          err.code = res.code;
          reject(err);
        }
      });
      this.child.stdin.write(`${JSON.stringify({ id, op, args })}\n`);
      setTimeout(() => {
        if (this.pending.has(id)) {
          this.pending.delete(id);
          reject(new Error(`«${op}» non ha risposto in tempo`));
        }
      }, 120000).unref();
    });
  }

  async quit() {
    try {
      await this.cmd('quit');
    } catch {
      /* the pipe may close first */
    }
    this.child.kill();
    await new Promise((resolve) => {
      if (this.child.exitCode !== null) resolve();
      else this.child.on('exit', resolve);
    });
  }
}

const rootName = () => path.join(TMP, `p-${Math.random().toString(36).slice(2, 8)}`);

test('S3: full pairing between two Node processes, the SAS compared here', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    await a.cmd('put', { cell: 'memoria', body: 'la nota che attraversa' });
    // the invite FIRST (it names the list as the caller asked), then the
    // share, then the join: the cells stream after the SAS
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    assert.match(invite.ticket, /^engramma-invite-v1\./);
    assert.ok(invite.ticketQr);
    assert.equal(invite.rounds, 1, 'a ticket pairing shows one SAS');
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    const sasA = (await a.cmd('sas', { key: 'p' })).sas;
    const sasB = (await b.cmd('sas', { key: 'p' })).sas;
    assert.match(sasA, /^\d{6}$/, 'six digits');
    assert.equal(sasA, sasB, 'the two screens show the same digits');
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    const doneA = await a.cmd('done', { key: 'p' });
    const doneB = await b.cmd('done', { key: 'p' });
    assert.equal(doneA.peer.name, 'mac');
    assert.equal(doneB.peer.name, 'laptop');
    assert.ok(doneB.cells.some((c) => c.name === 'memoria' && c.ops >= 1));
    const devices = await a.cmd('devices');
    assert.ok(devices.some((d) => d.name === 'mac' && d.isSelf === false));
    assert.ok(devices.some((d) => d.name === 'laptop' && d.isSelf === true));
  } finally {
    await a.quit();
    await b.quit();
  }
});

test('S3: the QR form wears the QR alphabet and enters', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    const invite = await a.cmd('invite', { key: 'p' });
    assert.ok(
      [...invite.ticketQr].every((c) => /[0-9A-Z]/.test(c) || '$%*+-./:'.includes(c)),
      `solo caratteri alfanumerici del QR: ${invite.ticketQr}`,
    );
    await b.cmd('join', { ticketOrCode: invite.ticketQr, key: 'p' });
    const sasA = (await a.cmd('sas', { key: 'p' })).sas;
    const sasB = (await b.cmd('sas', { key: 'p' })).sas;
    assert.equal(sasA, sasB);
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    const devices = await a.cmd('devices');
    assert.ok(devices.some((d) => d.name === 'mac'), 'the QR form entered');
  } finally {
    await a.quit();
    await b.quit();
  }
});

test('S3: a refused SAS leaves PAIRING_REJECTED on both sides, no add', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    const invite = await a.cmd('invite', { key: 'p' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    // THIS side says no
    await a.cmd('confirm', { same: false, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await assert.rejects(a.cmd('done', { key: 'p' }), (err) => err.code === 'PAIRING_REJECTED');
    await assert.rejects(b.cmd('done', { key: 'p' }), (err) => err.code === 'PAIRING_REJECTED');
    const devices = await a.cmd('devices');
    assert.ok(!devices.some((d) => d.name === 'mac'), 'no add landed');
  } finally {
    await a.quit();
    await b.quit();
  }
});

test('S3: an unanswered SAS times out (short window), nobody hangs', async () => {
  const a = new Peer({ ENGRAMMA_SAS_TIMEOUT_MS: '1500' });
  const b = new Peer({ ENGRAMMA_SAS_TIMEOUT_MS: '1500' });
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    const invite = await a.cmd('invite', { key: 'p' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    // nobody answers: both time out on their own, none hangs
    await assert.rejects(a.cmd('done', { key: 'p' }), (err) => err.code === 'PAIRING_TIMEOUT');
    await assert.rejects(b.cmd('done', { key: 'p' }), (err) => err.code === 'PAIRING_TIMEOUT');
  } finally {
    await a.quit();
    await b.quit();
  }
});

test('S3: confirm before the digits is INVALID_ARGUMENT', async () => {
  const a = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await a.cmd('invite', { key: 'p' });
    // no joiner has knocked: the digits cannot be out
    await assert.rejects(a.cmd('confirm', { same: true, key: 'p' }), (err) =>
      err.code === 'INVALID_ARGUMENT',
    );
  } finally {
    await a.quit();
  }
});

test('S3: cancel closes this side, the other hears a clean refusal', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    const invite = await a.cmd('invite', { key: 'p' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    a.cmd('cancel', { key: 'p' });
    await assert.rejects(a.cmd('done', { key: 'p' }), (err) => err.code === 'CANCELLED');
    // B's human still answers yes — and meets a closed wire
    await b.cmd('confirm', { same: true, key: 'p' });
    await assert.rejects(b.cmd('done', { key: 'p' }), (err) => err.code === 'PAIRING_REJECTED');
  } finally {
    await a.quit();
    await b.quit();
  }
});

// ---------------------------------------------------------------------------
// S4: the events and the lifecycle, across the two processes with the
// service on both
// ---------------------------------------------------------------------------

test('S4: a put on A arrives on B as an event, and the note is readable', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    await a.cmd('put', { cell: 'memoria', body: 'la base' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    await b.cmd('cell', { cell: 'memoria' });
    // both services on; the books learn the other's live address the way
    // the Rust tests do it: by hand, on loopback (the pairing-era
    // endpoints die with the pairing)
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await b.cmd('events-on');
    // the write, from A's OWN process (a different connection on the same
    // file: the guardian must see it — the C4 lesson, seen from JS)
    await a.cmd('put', { cell: 'memoria', body: 'la nota che attraversa js' });
    const { event } = await b.cmd('wait-event', { type: 'arrived', timeoutMs: 5000 });
    assert.ok(event, 'B never said the arrival out loud');
    assert.equal(event.cell, 'memoria');
    assert.ok(event.count >= 1);
    // and the note is READABLE on B (within the same bound: the event
    // lands when the session ENDS, the list right after)
    let list = [];
    for (let i = 0; i < 50; i++) {
      list = await b.cmd('list', { cell: 'memoria' });
      if (list.some((n) => n.body === 'la nota che attraversa js')) break;
      await new Promise((r) => setTimeout(r, 200));
    }
    assert.ok(
      list.some((n) => n.body === 'la nota che attraversa js'),
      'the note is readable on B',
    );
  } finally {
    await a.quit();
    await b.quit();
  }
});

test('S4: thirty seconds of silence, zero pass events (the resting cycle)', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    await a.cmd('put', { cell: 'memoria', body: 'la base' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await a.cmd('events-on');
    await b.cmd('events-on');
    // one write first: it crosses, the cycle runs — then it must STOP
    await a.cmd('put', { cell: 'memoria', body: 'lultima scritta' });
    await a.cmd('wait-event', { type: 'pass', timeoutMs: 5000 });
    // thirty seconds of silence: no SECOND pass may arrive (the wait
    // drains the queue, so anything that fires now is news)
    await new Promise((r) => setTimeout(r, 30000));
    const { event } = await a.cmd('wait-event', { type: 'pass', timeoutMs: 2000 });
    assert.equal(event, null, 'the resting cycle ran a pass in the silence');
  } finally {
    await a.quit();
    await b.quit();
  }
});

test('S4: removing B from A, B hears it and its service stops by itself', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    await a.cmd('put', { cell: 'memoria', body: 'la base' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await b.cmd('events-on');
    const out = await a.cmd('remove', { name: 'mac' });
    assert.equal(out.removed, 'mac');
    assert.ok(out.rotated.some((r) => r.cell === 'memoria'));
    const { event } = await b.cmd('wait-event', { type: 'removed', timeoutMs: 30000 });
    assert.ok(event, 'B never heard the removal');
    const status = await b.cmd('status');
    assert.equal(status.serving, false, 'B stopped by itself');
  } finally {
    await a.quit();
    await b.quit();
  }
});

// ---------------------------------------------------------------------------
// v0.6.3 (C5.3/C5.4)
// ---------------------------------------------------------------------------

// v0.6.3 (C5.3): a cell shared by ANOTHER PROCESS under an Engine that
// holds it OPEN. B opens the cell first (its handle never reopens); a
// third process on the SAME root shares it (the CLI's road); only then B
// writes — the write must carry its device's signature and ARRIVE on the
// peer. Before the fix the arm was decided at the open: B's stale handle
// wrote unsigned and the peer's gate refused it forever.
test('C5.3: a share by another process under an open cell, and the write arrives', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    const rootB = path.join(TMP, `c53-${Math.random().toString(36).slice(2, 8)}`);
    fs.rmSync(rootB, { recursive: true, force: true });
    await b.cmd('open', { root: rootB, name: 'mac' });
    // B's handle of the cell — open BEFORE anything is shared
    await b.cmd('cell', { cell: 'memoria' });
    await b.cmd('put', { cell: 'memoria', body: 'la base' });
    // B invites; BEFORE the join, a third process on B's own root shares
    // the cell (what the CLI does while Homun holds the engine open)
    const invite = await b.cmd('invite', { key: 'p' });
    await new Promise((resolve, reject) => {
      const child = spawn(process.execPath, ['-e', `
        const { Engine } = require(${JSON.stringify(require.resolve('..'))});
        (async () => {
          const e = await Engine.open({ root: ${JSON.stringify(rootB)}, embedder: 'none', actor: 'cli' });
          const sync = await e.sync({ relay: 'none' });
          await sync.share('memoria');
          await e.close();
          console.log('shared');
        })().catch((err) => { console.error(err); process.exitCode = 3; });
      `], { stdio: ['ignore', 'pipe', 'inherit'] });
      let said = false;
      child.stdout.on('data', (d) => {
        if (String(d).includes('shared')) said = true;
      });
      child.on('exit', (code) => (code === 0 && said ? resolve() : reject(new Error(`la condivisione esterna è fallita (${code})`))));
    });
    // A joins the shared cell, both services run
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await a.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    await a.cmd('cell', { cell: 'memoria' });
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await a.cmd('events-on');
    // B writes through the STALE handle, never reopened
    await b.cmd('put', { cell: 'memoria', body: 'scritta senza riaprire' });
    const { event } = await a.cmd('wait-event', { type: 'arrived', timeoutMs: 5000 });
    assert.ok(event, 'the write never arrived: unsigned, the gate refused it');
    let list = [];
    for (let i = 0; i < 50; i++) {
      list = await a.cmd('list', { cell: 'memoria' });
      if (list.some((n) => n.body === 'scritta senza riaprire')) break;
      await new Promise((r) => setTimeout(r, 200));
    }
    assert.ok(
      list.some((n) => n.body === 'scritta senza riaprire'),
      'the write of the stale handle is readable on the peer',
    );
  } finally {
    await a.quit();
    await b.quit();
  }
});

// v0.6.3 (C5.4): stop() with a REAL session in flight — thousands of
// notes crossing — must conclude within 5 s (the old test stopped during
// an EMPTY pass: nothing was ever in flight).
test('C5.4: stop() during a session with many notes concludes within 5 s', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    await a.cmd('put', { cell: 'memoria', body: 'la base' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    await a.cmd('sas', { key: 'p' });
    await b.cmd('sas', { key: 'p' });
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await b.cmd('events-on');
    // A writes twenty thousand notes WITHOUT waiting for the bulk to end:
    // while it streams, A's watcher fires pass after pass (the debounce
    // counts from the first writes, ~2.5 s) and B receives session after
    // session — the service is provably BUSY, not over an empty pass
    const bulkSent = Date.now();
    // A slow external disk can take more than one RPC deadline for the
    // whole fixture. Check forward progress in chunks, with no sleep.
    const bulk = (async () => {
      let count = 0;
      for (let batch = 0; batch < 4; batch++) {
        const part = await a.cmd('put-many', {
          cell: 'memoria', count: 5000,
          body: `la nota che riempie la passata ${batch}`,
        });
        assert.equal(part.count, 5000);
        count += part.count;
      }
      return {count};
    })();
    await new Promise((r) => setTimeout(r, 2600));
    const t0 = Date.now();
    await b.cmd('stop');
    const elapsed = Date.now() - t0;
    const stopReturned = Date.now();
    console.log(`stop() durante il flusso da 20000 note: ${elapsed} ms`);
    assert.ok(elapsed < 5000, `stop() durante il flusso ha impiegato ${elapsed} ms`);
    assert.equal((await b.cmd('status')).serving, false);
    // the corpus was STILL BEING WRITTEN when stop() returned: the bulk's
    // answer lands only now, well after the stop — the sync was in
    // flight (the parent clock is enough: the reply was not queued yet)
    const written = await bulk;
    assert.equal(written.count, 20000);
    console.log('C5.4 bulk ms', Date.now() - bulkSent);
    assert.ok(Date.now() > stopReturned + 250, 'the bulk finished before the stop');
    // Keep the first pass assertion even when diagnosing full convergence.
    async function resume() {
      const start = Date.now();
      const pass = await b.cmd('runOnce');
      const row = pass.cells?.find(c => c.cell === 'memoria');
      const received = row?.received ?? 0;
      console.log('C5.4 resume', JSON.stringify({
        ms: Date.now() - start, cells: pass.cells,
        peers: pass.devices?.map(({reached, whyNot}) => ({reached, whyNot})),
      }));
      assert.equal(pass.devices?.[0]?.reached, true);
      assert.equal(row?.refused, 0);
      assert.equal(row?.conflicts, 0);
      return received;
    }
    const first = await resume();
    assert.ok(first > 0, 'the first pass received no notes');
    if (process.env.ENGRAMMA_VERIFY_CONVERGENCE === '1') {
      await b.cmd('cell', {cell:'memoria'});
      const rows = peer => peer.cmd('list', {cell:'memoria',filter:{limit:20002}});
      const expected = await rows(a);
      assert.equal(expected.length,20001);
      // A single reconciliation is frame-limited. Bound the total work
      // and require progress on EVERY pull. Read both full lists once.
      let received = first;
      for (let i = 1; received < 20000 && i < 16; i++) {
        const delta = await resume();
        if (!delta) break; // some operations may have arrived before stop
        received += delta;
      }
      const actual = await rows(b);
      console.log('C5.4 final rows', actual.length);
      const digest = notes => require('node:crypto').createHash('sha256')
        .update(JSON.stringify(notes.sort((a,b)=>a.id.localeCompare(b.id)))).digest('hex');
      assert.equal(digest(actual), digest(expected));
    }
  } finally {
    await a.quit();
    await b.quit();
  }
});

// v0.6.4 (D3): the conflict list and its resolution, across two paired
// devices. A concurrent body write opens a DURABLE copy on both sides —
// an agent's loser is born in quarantine, in the queue — and the
// resolution closes it everywhere.
test('D3: conflicts and resolveConflict across two devices', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop', actor: 'user' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    const put = await a.cmd('put', { cell: 'memoria', body: 'alpha\nbeta\ngamma' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    const sasA = (await a.cmd('sas', { key: 'p' })).sas;
    const sasB = (await b.cmd('sas', { key: 'p' })).sas;
    assert.equal(sasA, sasB);
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    // both services on; the books learn the other's live address the way
    // the other tests do it: by hand, on loopback
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await b.cmd('cell', { cell: 'memoria' });

    // two concurrent body writes from the same base: the human's wins,
    // the agent's loser is the durable copy
    await a.cmd('patch', { cell: 'memoria', id: put.id, body: 'la mano umana al lavoro' });
    await b.cmd('patch', { cell: 'memoria', id: put.id, body: 'alpha\nX\ngamma' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');

    for (const peer of [a, b]) {
      const list = await peer.cmd('conflicts', { cell: 'memoria' });
      assert.equal(list.length, 1, `one open copy: ${JSON.stringify(list)}`);
      const c = list[0];
      assert.equal(c.originalId, put.id);
      assert.equal(c.loserClass, 'agent');
      assert.equal(c.loserActor, 'homun');
      assert.equal(c.quarantined, true, 'the agent loser is born in quarantine');
      assert.equal(c.visible, true);
      const original = await peer.cmd('get', { cell: 'memoria', id: put.id });
      assert.equal(original.body, 'la mano umana al lavoro', 'the human tip won');
      // the agent's copy is QUARANTINED: `get` answers null — the closed
      // oracle holds for it as for every hidden note (the queue is its
      // surface). Its body proves itself below, when `keep: copy` makes
      // it the original's.
      const copy = await peer.cmd('get', { cell: 'memoria', id: c.copyId });
      assert.equal(copy.there, false, 'a quarantined copy answers null');
    }
    const copyId = (await a.cmd('conflicts', { cell: 'memoria' }))[0].copyId;

    // resolving with `copy`: the loser's body becomes the original's,
    // and the OLD copy closes on both devices. v0.6.5: the resolution
    // leans on the VISIBLE HEAD (the human winner), so it is SEQUENTIAL
    // — no spurious new conflict is born (v0.6.4's «conflitto nuovo»
    // was the old base rule leaning on the loser, the R4 defect
    // itself); the pre-resolution body was the user's explicit choice
    // to discard. Quiet, and the note shows the copy's body.
    await a.cmd('resolve', { cell: 'memoria', id: copyId, keep: 'copy' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    for (const peer of [a, b]) {
      const list = await peer.cmd('conflicts', { cell: 'memoria' });
      assert.equal(list.length, 0, `quiet after the resolution: ${JSON.stringify(list)}`);
      const original = await peer.cmd('get', { cell: 'memoria', id: put.id });
      assert.equal(original.body, 'alpha\nX\ngamma', "the copy's body won by hand");
    }

    // v0.6.5 (E5): `conflict(copyId)` reads what the user is choosing —
  // the quarantined copy included, which `get` can never show
  {
    const list = await a.cmd('conflicts', { cell: 'memoria' });
    // (the scene is quiet here; rebuild one conflict for the read)
    const put2 = await a.cmd('put', { cell: 'memoria', body: 'uno\ndue\ntre' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('patch', { cell: 'memoria', id: put2.id, body: 'la seconda mano umana' });
    await b.cmd('patch', { cell: 'memoria', id: put2.id, body: 'uno\nX\ntre' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    const fresh = (await a.cmd('conflicts', { cell: 'memoria' })).find(
      (c) => c.originalId === put2.id,
    );
    assert.ok(fresh, `the fresh conflict is there: ${JSON.stringify(await a.cmd('conflicts', { cell: 'memoria' }))}`);
    const detail = await a.cmd('conflict', { cell: 'memoria', id: fresh.copyId });
    assert.equal(detail.copyId, fresh.copyId);
    assert.equal(detail.originalId, put2.id);
    assert.equal(detail.originalBody, 'la seconda mano umana');
    assert.equal(detail.copyBody, 'uno\nX\ntre');
    assert.equal(detail.forkBody, 'uno\ndue\ntre');
    assert.equal(detail.quarantined, true);
    // a quarantined copy is readable HERE and only here
    const hidden = await a.cmd('get', { cell: 'memoria', id: fresh.copyId });
    assert.equal(hidden.there, false, 'get stays the closed oracle');
    // an unknown copy is NOT_FOUND
    await assert.rejects(
      a.cmd('conflict', { cell: 'memoria', id: '01AAAAAAAAAAAAAAAAAAAAAAAA' }),
      (err) => err.code === 'NOT_FOUND',
    );
    // a CLOSED copy is NOT_FOUND too: resolve it, then read it again
    await a.cmd('resolve', { cell: 'memoria', id: fresh.copyId, keep: 'original' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await assert.rejects(
      a.cmd('conflict', { cell: 'memoria', id: fresh.copyId }),
      (err) => err.code === 'NOT_FOUND',
    );
  }

  // the errors of the contract: unknown is NOT_FOUND, closed is CONFLICT
    await assert.rejects(
      a.cmd('resolve', { cell: 'memoria', id: '01AAAAAAAAAAAAAAAAAAAAAAAA', keep: 'original' }),
      (err) => err.code === 'NOT_FOUND',
    );
    // a copy closed WITHOUT operations of its own (the resolution
    // contained it) is GONE — NOT_FOUND for a second resolution.
    await assert.rejects(
      a.cmd('resolve', { cell: 'memoria', id: copyId, keep: 'original' }),
      (err) => err.code === 'NOT_FOUND',
    );
  } finally {
    await a.quit();
    await b.quit();
  }
});

// v0.6.4 (D3): a header-only patch does not close the copy and does not
// create one — across the wire too.
test('D3: a title patch neither closes nor creates copies', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop', actor: 'user' });
    await b.cmd('open', { root: rootName(), name: 'mac' });
    await a.cmd('cell', { cell: 'memoria' });
    const put = await a.cmd('put', { cell: 'memoria', body: 'alpha\nbeta\ngamma' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    const sasA = (await a.cmd('sas', { key: 'p' })).sas;
    const sasB = (await b.cmd('sas', { key: 'p' })).sas;
    assert.equal(sasA, sasB);
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    // both services on; the books learn the other's live address the way
    // the other tests do it: by hand, on loopback
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await b.cmd('cell', { cell: 'memoria' });

    await b.cmd('patch', { cell: 'memoria', id: put.id, body: 'alpha\nX\ngamma' });
    await a.cmd('patch', { cell: 'memoria', id: put.id, body: 'il corpo della mano umana' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    assert.equal((await a.cmd('conflicts', { cell: 'memoria' })).length, 1);

    // a TITLE-only patch on the original: the copy stays
    await a.cmd('patch', { cell: 'memoria', id: put.id, title: 'il titolo ritoccato' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    for (const peer of [a, b]) {
      const list = await peer.cmd('conflicts', { cell: 'memoria' });
      assert.equal(list.length, 1, 'a title patch does not close the copy');
      assert.equal(list[0].loserActor, 'homun', 'the loser did not move');
    }

    // a title CONCURRENT to a body creates nothing: only the body conflicts
    await a.cmd('patch', { cell: 'memoria', id: put.id, title: 'un altro titolo' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    const list = await a.cmd('conflicts', { cell: 'memoria' });
    assert.equal(list.length, 1, 'a concurrent title creates no copy');
  } finally {
    await a.quit();
    await b.quit();
  }
});

// v0.6.7 (G2): the copies follow the lapide. A conflict is open on both
// devices — the loser is a HUMAN hand that wrote EARLIER than the winner
// (an agent loser, or any loser sorting AFTER the winner, is erased by the
// lapide's own rollback rule: its row is gone, and NOT_FOUND is the honest
// answer); the ORIGINAL is then deleted — and while the note stays in the
// bin its copy is not in `conflicts()`, not searchable (the owner's wide
// view included), and `conflict(copyId)` — a read by id, honest — answers
// with `originalDeleted: true`.
test('G2: a deleted note hides its copies; conflict(copyId) says originalDeleted', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop', actor: 'user' });
    await b.cmd('open', { root: rootName(), name: 'mac', actor: 'user@peer' });
    await a.cmd('cell', { cell: 'memoria' });
    const put = await a.cmd('put', { cell: 'memoria', body: 'alpha\nbeta\ngamma' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    const sasA = (await a.cmd('sas', { key: 'p' })).sas;
    const sasB = (await b.cmd('sas', { key: 'p' })).sas;
    assert.equal(sasA, sasB);
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await b.cmd('cell', { cell: 'memoria' });

    // the conflict: two concurrent human hands — which one loses is the
    // total order's word (B's later hand, as a rule; in the same
    // millisecond the device id decides: see H1, below). The copy is
    // active and visible
    await a.cmd('patch', { cell: 'memoria', id: put.id, body: 'occhiello turchino' });
    await b.cmd('patch', { cell: 'memoria', id: put.id, body: 'la mano umana al lavoro' });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    const list = await a.cmd('conflicts', { cell: 'memoria' });
    assert.equal(list.length, 1, `one open copy: ${JSON.stringify(list)}`);
    const copyId = list[0].copyId;
    // the copy's text is the LOSER's, whoever the loser is (v0.6.21: the
    // test once presumed B's win, and went red about once in twenty)
    const whole = (await a.cmd('get', { cell: 'memoria', id: copyId })).body;
    assert.ok(
      whole === 'occhiello turchino' || whole === 'la mano umana al lavoro',
      `the copy carries one hand's text: ${whole}`,
    );
    const found = await a.cmd('search', { cell: 'memoria', text: whole });
    assert.ok(found.some((h) => h.id === copyId), 'before the delete the copy is searchable');

    // the bin: the original goes, and its copy follows the lapide
    await a.cmd('delete', { cell: 'memoria', id: put.id });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    for (const peer of [a, b]) {
      const hidden = await peer.cmd('conflicts', { cell: 'memoria' });
      assert.equal(hidden.length, 0, `the bin hides the copy: ${JSON.stringify(hidden)}`);
      const hits = await peer.cmd('search', { cell: 'memoria', text: whole });
      assert.ok(hits.every((h) => h.id !== copyId), 'the bin answers no search');
      const wide = await peer.cmd('search', {
        cell: 'memoria',
        text: whole,
        wide: true,
      });
      assert.ok(wide.every((h) => h.id !== copyId), 'not even the owner wide view searches the bin');
      // a read by id is honest: the detail answers and says why it is hidden
      const detail = await peer.cmd('conflict', { cell: 'memoria', id: copyId });
      assert.equal(detail.copyId, copyId);
      assert.equal(detail.originalId, put.id);
      assert.equal(detail.originalDeleted, true, 'the lapide is named');
      assert.equal(detail.copyBody, whole, 'the text is still a choice');
    }
  } finally {
    await a.quit();
    await b.quit();
  }
});

// v0.6.8 (H1): the bin has ONE predicate, and the binding speaks it —
// `list()` (the living shape and the tombstone shape) and `get()` answer
// a copy whose original holds a lapide exactly as they answer a deleted
// note: nowhere, null. The same test watches the copy come back WHOLE
// when the note reopens: one predicate, one flip.
test('H1: list() and get() speak the bin; the reopen brings the copy back', async () => {
  const a = new Peer();
  const b = new Peer();
  try {
    await a.cmd('open', { root: rootName(), name: 'laptop', actor: 'user' });
    await b.cmd('open', { root: rootName(), name: 'mac', actor: 'user@peer' });
    await a.cmd('cell', { cell: 'memoria' });
    const put = await a.cmd('put', { cell: 'memoria', body: 'alpha\nbeta\ngamma' });
    const invite = await a.cmd('invite', { key: 'p' });
    await a.cmd('share', { cell: 'memoria' });
    await b.cmd('join', { ticketOrCode: invite.ticket, key: 'p' });
    const sasA = (await a.cmd('sas', { key: 'p' })).sas;
    const sasB = (await b.cmd('sas', { key: 'p' })).sas;
    assert.equal(sasA, sasB);
    await a.cmd('confirm', { same: true, key: 'p' });
    await b.cmd('confirm', { same: true, key: 'p' });
    await a.cmd('done', { key: 'p' });
    await b.cmd('done', { key: 'p' });
    const infoA = await a.cmd('start');
    const infoB = await b.cmd('start');
    await b.cmd('remember', { device: 'laptop', serve: infoA });
    await a.cmd('remember', { device: 'mac', serve: infoB });
    await a.cmd('runOnce');
    await b.cmd('runOnce');
    await b.cmd('cell', { cell: 'memoria' });

    // the conflict: two concurrent human hands. Which one loses is the
    // total order's word — B's later hand, as a rule; but when the two
    // patches fall in the SAME millisecond the device id decides, and
    // A's can win (v0.6.21: the test once presumed B's win, and went red
    // about once in ten on a fast machine — the engine was converging on
    // both devices, with the other hand's text in the copy). The copy is
    // active and visible, and list() counts it before the delete
    await a.cmd('patch', { cell: 'memoria', id: put.id, body: 'occhiello turchino' });
    await b.cmd('patch', { cell: 'memoria', id: put.id, body: 'la mano umana al lavoro' });
    for (const peer of [a, b]) await peer.cmd('runOnce');
    for (const peer of [a, b]) await peer.cmd('runOnce');
    const list = await a.cmd('conflicts', { cell: 'memoria' });
    assert.equal(list.length, 1, `one open copy: ${JSON.stringify(list)}`);
    const copyId = list[0].copyId;
    // WHOLE means the body the copy had before the bin: the loser's,
    // whoever the loser is
    const whole = (await a.cmd('get', { cell: 'memoria', id: copyId })).body;
    assert.ok(
      whole === 'occhiello turchino' || whole === 'la mano umana al lavoro',
      `the copy carries one hand's text: ${whole}`,
    );
    const before = await a.cmd('list', { cell: 'memoria' });
    assert.ok(
      before.some((n) => n.id === copyId && n.status === 'active'),
      'before the delete the copy lists as a living note',
    );

    // the bin: the original goes, the copy follows the lapide
    await a.cmd('delete', { cell: 'memoria', id: put.id });
    for (const peer of [a, b]) await peer.cmd('runOnce');
    for (const peer of [a, b]) await peer.cmd('runOnce');
    for (const peer of [a, b]) {
      const living = await peer.cmd('list', { cell: 'memoria' });
      assert.ok(
        living.every((n) => n.id !== copyId),
        'list() hides the bin copy',
      );
      const tombstones = await peer.cmd('list', {
        cell: 'memoria',
        filter: { status: ['deleted'] },
      });
      assert.ok(
        tombstones.some((n) => n.id === put.id),
        'the deleted original lists as a tombstone',
      );
      assert.ok(
        tombstones.every((n) => n.id !== copyId),
        'the bin copy is not a tombstone to list',
      );
      const got = await peer.cmd('get', { cell: 'memoria', id: copyId });
      assert.equal(got.there, false, 'get(copy) answers null, like a deleted note');
      const gotOriginal = await peer.cmd('get', { cell: 'memoria', id: put.id });
      assert.equal(gotOriginal.there, false, 'get(original) answers null too');
    }

    // the reopen: one write that saw the lapide, and everything the bin
    // held comes back together
    await a.cmd('patch', { cell: 'memoria', id: put.id, body: 'riaperta per prova' });
    for (const peer of [a, b]) await peer.cmd('runOnce');
    for (const peer of [a, b]) await peer.cmd('runOnce');
    const back = await b.cmd('list', { cell: 'memoria' });
    assert.ok(
      back.some((n) => n.id === copyId && n.status === 'active'),
      'the copy returns to list() after the reopen',
    );
    const again = await b.cmd('get', { cell: 'memoria', id: copyId });
    assert.equal(again.there, true, 'the copy reads again by id');
    assert.equal(again.body, whole, 'the copy reads whole');
  } finally {
    await a.quit();
    await b.quit();
  }
});
