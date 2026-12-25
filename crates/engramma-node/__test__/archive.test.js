// SPDX-License-Identifier: Apache-2.0
'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { Engine, preflight } = require(process.env.ENGRAMMA_TEST_ADDON || '..');
const base = require('./tmpdir.js').testTmp('archive');
const options = root => ({ root, actor: 'homun', embedder: 'none' });
function inventory(root) {
  return fs.readdirSync(root, {recursive:true}).sort().map(name => {
    const p = path.join(root, name);
    const st = fs.lstatSync(p);
    return [name, st.mode, st.mtimeMs, st.isFile() && crypto.createHash('sha256').update(fs.readFileSync(p)).digest('hex')];
  });
}
test('preflight leaves a new root absent, checks existing v2, and open checks again', async () => {
  const root = path.join(base, 'space ?#%');
  assert.deepEqual(await preflight({root}), {code:'READY'});
  assert.equal(fs.existsSync(root), false);
  await (await Engine.open(options(root))).close();
  const before = inventory(root);
  assert.deepEqual(await preflight({root}), {code:'READY'});
  assert.deepEqual(inventory(root), before);
  fs.writeFileSync(path.join(root, '.migration-pending'), '');
  const pending = inventory(root);
  await assert.rejects(Engine.open(options(root)), {code:'ARCHIVE_BLOCKED'});
  assert.deepEqual(inventory(root), pending);
});
test('refuse ambiguous roots without bootstrapping a new identity', async () => {
  for (const [i, file] of ['grants.db', 'grants.db-journal', 'cells/a.sqlite', '.migration-pending'].entries()) {
    const root = path.join(base, String(i));
    fs.mkdirSync(path.join(root,'cells'), {recursive:true});
    fs.writeFileSync(path.join(root,file), 'broken');
    const before = inventory(root);
    await assert.rejects(preflight({root}), {code:'ARCHIVE_BLOCKED'});
    await assert.rejects(Engine.open(options(root)), {code:'ARCHIVE_BLOCKED'});
    assert.deepEqual(inventory(root),before);
  }
});

test('agent reads apply grants before ranking and paging, including after revocation', async t => {
  const root = path.join(base,'agents');
  let e = await Engine.open(options(root));
  t.after(() => e.close());
  for (const actor of ['', 'user', 'homun:user', 'mcp:user', 'user@local', 'host:*', ' mcp:one', 'mcp:']) {
    assert.throws(() => e.reader(actor), {code:'INVALID_ARGUMENT'}, actor);
  }
  const mint = async (label, on) => {
    const {actor} = await e.addTool(label);
    const grant = await e.grants.concede({tool:label, on, actions:['read']});
    return {reader:e.reader(actor), grant};
  };
  const alpha = await e.cell('alpha');
  const beta = await e.cell('beta');
  const note = body => ({body,source:'homun',confidence:'stated'});
  const b = await beta.put(note('Zaffiro privato'));
  const a = await alpha.put(note('Zaffiro pubblico'));
  await alpha.put({id:a.id,...note('Zaffiro aggiornato')});
  const hidden = await alpha.put({...note('Zaffiro sospeso'),status:'quarantined'});
  await alpha.put(note('Zaffiro secondo'));
  const {reader:r,grant} = await mint('one','alpha');
  const {reader:s} = await mint('two','beta');
  const deny = {code:'NOT_GRANTED'};
  assert.deepEqual(await r.cells(),['alpha']);
  assert.deepEqual(await s.cells(),['beta']);
  assert.equal((await s.get('beta',b.id)).body,'Zaffiro privato');
  assert.equal((await r.get('alpha',a.id)).body,'Zaffiro aggiornato');
  assert.ok((await r.history('alpha',a.id)).some(v=>v.note.body==='Zaffiro pubblico'));
  assert.equal(await r.get('alpha',hidden.id),null);
  assert.deepEqual(await r.history('alpha',hidden.id),[]);
  assert.equal((await r.list('alpha')).length,2);
  assert.equal((await r.list('alpha',{limit:1,offset:1})).length,1);
  assert.deepEqual(await r.list('alpha',{limit:1,offset:2}),[]);
  await assert.rejects(r.list('alpha',{status:['quarantined']}),deny);
  for(const name of ['beta','absent','ALPHA','../beta']) {
    await assert.rejects(r.get(name,b.id),deny);
    await assert.rejects(r.history(name,b.id),deny);
    await assert.rejects(r.list(name),deny);
  }
  assert.deepEqual(await e.cells(),['alpha','beta']);
  const q = {text:'Zaffiro',mode:'hybrid',graphHops:1,k:1,explain:true};
  for(const set of [[],['beta','absent']]) assert.deepEqual(await r.search(set,q),[]);
  await assert.rejects(r.search(['alpha'],{...q,includeQuarantined:true}),deny);
  const hits = await r.search(['beta','alpha','alpha'],q);
  assert.equal(hits.length,1);
  assert.equal(hits[0].cell,'alpha');
  assert.doesNotMatch(JSON.stringify(hits),/privato|sospeso/);
  await Promise.all(Array.from({length:16},async()=>assert.deepEqual(await r.cells(),['alpha'])));
  const pending = r.list('alpha');
  // Block JS delivery until another process commits the revocation.
  const child = require('node:child_process').spawnSync(process.execPath,['-e',`
    const {Engine}=require(process.argv[1]);
    (async()=>{
      const engine=await Engine.open({root:process.argv[2],actor:'homun',embedder:'none'});
      await engine.grants.revoke(process.argv[3],{note:'test'});
      await engine.close();
    })().catch(e=>{console.error(e);process.exitCode=1});
  `,require.resolve(process.env.ENGRAMMA_TEST_ADDON || '..'),root,grant.id],{encoding:'utf8',timeout:15000});
  assert.equal(child.status,0,child.stderr);
  await assert.rejects(pending,deny);
  await assert.rejects(r.get('alpha',a.id),deny);
  assert.deepEqual(await r.search(['alpha','beta'],q),[]);
  assert.deepEqual(await r.cells(),[]);
  assert.equal((await alpha.list()).length >= 2,true);
  await e.close();
  e=await Engine.open(options(root));
  await assert.rejects(e.reader('mcp:one').list('alpha'),deny);
  assert.deepEqual(await e.reader('mcp:two').cells(),['beta']);
});

if (process.env.ENGRAMMA_SYNTHETIC_FIXTURES) {
  test('stopped v1, recheck, retired source and migrated v2 with suspended grants', async t => {
    const root=path.join(base,'legacy');
    const copy=name=>fs.cpSync(path.join(process.env.ENGRAMMA_SYNTHETIC_FIXTURES,name),root,{recursive:true});
    assert.equal((await preflight({root})).code,'READY');
    copy('v1');
    const before=inventory(root);
    await assert.rejects(Engine.open(options(root)),{code:'MIGRATION_REQUIRED'});
    assert.equal((await preflight({root})).code,'MIGRATION_REQUIRED');
    assert.deepEqual(inventory(root),before);
    fs.rmSync(root,{recursive:true});
    copy('retire');
    await assert.rejects(preflight({root}),{code:'ARCHIVE_BLOCKED'});
    fs.rmSync(root,{recursive:true});
    copy('v2');
    assert.equal((await preflight({root})).code,'READY');
    const e=await Engine.open(options(root));
    t.after(()=>e.close());
    assert.match((await (await e.cell('default')).list())[0].body,/HE01ZaFFiro87317/);
    await assert.rejects(e.reader('mcp:first').list('default'),{code:'NOT_GRANTED'});
    assert.deepEqual(await e.reader('homun:bot-7').cells(),[]);
  });
}

test('registry format changes are rejected without writes after READY', async () => {
  const { DatabaseSync } = require('node:sqlite');
  const root = path.join(base, 'format');
  await (await Engine.open(options(root))).close();
  assert.equal((await preflight({root})).code, 'READY');
  for (const [value, code] of [
    ['1', 'MIGRATION_REQUIRED'], ['01', 'ARCHIVE_BLOCKED'],
    ['3', 'SCHEMA_TOO_NEW'], ['2147483647', 'ARCHIVE_BLOCKED'],
  ]) {
    const db = new DatabaseSync(path.join(root, 'grants.db'));
    try {
      db.prepare("UPDATE meta SET value=? WHERE key='schema_version'").run(value);
    } finally {
      db.close();
    }
    const before = inventory(root);
    if (value === '1') assert.equal((await preflight({root})).code, code);
    else await assert.rejects(preflight({root}), {code});
    await assert.rejects(Engine.open(options(root)), {code});
    assert.deepEqual(inventory(root), before);
  }
});

test('a later Node cut cannot erase an acknowledged write in the same policy millisecond', async t => {
  const { DatabaseSync } = require('node:sqlite');
  for (const cut of ['revoke','restrict']) {
    const root=path.join(base,'clock-'+cut);
    let e=await Engine.open(options(root));
    await e.close();
    // Advance only the synthetic registry clock. The next grant, write
    // and cut would all share one physical millisecond, regardless of I/O.
    const db=new DatabaseSync(path.join(root,'grants.db'));
    try {
      const wall=(Date.now()+60000).toString(16).padStart(12,'0');
      db.prepare("UPDATE meta SET value=? WHERE key='hlc'").run(wall+'00000000.engrammagrants');
    } finally {db.close();}
    e=await Engine.open(options(root));
    try {
      const c=await e.cell('clock');
      const actor=(await e.addTool('clock-test')).actor;
      const grant=await e.grants.concede({tool:'clock-test',on:'clock',actions:['read','write']});
      const w=await e.cell('clock',{actor});
      const input={body:'just committed',source:actor,confidence:'inferred'};
      const saved=await w.put(input);
      assert.equal(saved.status,'active');
      if(cut==='revoke')await e.grants.revoke(grant.id);
      else await e.grants.restrict(grant.id,{actions:['read']});
      await assert.rejects(w.put(input),{code:'NOT_GRANTED'});
      assert.equal((await c.get(saved.id))?.body,input.body);
      await e.close();
      e=await Engine.open(options(root));
      assert.equal((await (await e.cell('clock')).get(saved.id))?.body,input.body);
      const reader=e.reader(actor);
      if(cut==='revoke')await assert.rejects(reader.list('clock'),{code:'NOT_GRANTED'});
      else assert.equal((await reader.list('clock')).length,1);
    } finally {await e.close();}
  }
});

// A journal is on disk only while a permission write is open. A child is
// killed at a random instant of its loop until one is left; a machine may
// never oblige in 40 attempts, and the case then says so instead of
// passing unproven.
test('an interrupted permission write is resolved by the next preflight', async t => {
  const root = path.join(base, 'journal');
  const journal = path.join(root, 'grants.db-journal');
  const addon = require.resolve(process.env.ENGRAMMA_TEST_ADDON || '..');
  let e = await Engine.open(options(root));
  await e.cell('c');
  await e.close();
  let left = false;
  for (let attempt = 0; attempt < 40 && !left; attempt++) {
    const child = require('node:child_process').spawn(process.execPath, ['-e', `
      const {Engine}=require(process.argv[1]);
      (async()=>{
        const engine=await Engine.open({root:process.argv[2],actor:'homun',embedder:'none'});
        await engine.addTool('killed');
        console.log('loop');
        for(;;){
          const grant=await engine.grants.concede({tool:'killed',on:'c',actions:['read']});
          await engine.grants.revoke(grant.id,{note:'killed'});
        }
      })().catch(e=>{console.error(e);process.exitCode=1});
    `, addon, root], {stdio:['ignore','pipe','pipe']});
    let stderr = '';
    child.stderr.setEncoding('utf8').on('data', chunk => { stderr += chunk; });
    await new Promise((ok, ko) => {
      child.stdout.once('data', ok);
      child.once('exit', () => ko(new Error(`the writer never reached its loop: ${stderr}`)));
    });
    await new Promise(resolve => setTimeout(resolve, crypto.randomInt(0, 80)));
    const exited = new Promise(resolve => child.once('exit', resolve));
    child.kill('SIGKILL');
    await exited;
    left = fs.existsSync(journal);
  }
  if (!left) return t.skip('no journal was left in 40 attempts');
  assert.deepEqual(await preflight({root}), {code:'READY'});
  e = await Engine.open(options(root));
  t.after(() => e.close());
  assert.equal(fs.existsSync(journal), false);
});
