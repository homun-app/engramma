// SPDX-License-Identifier: Apache-2.0

// Copies the OpenAPI document from the server itself, into
// `app/openapi.json`. `engramma serve` builds it from the same
// declaration that registers its routes, so the copy cannot tell of a
// route the router does not have — and the types of the app (`npm run
// api`) and the test of the binary that compares the two read this file.
//
//   node scripts/openapi.mjs [<path to the engramma binary>]
//
// The binary is the argument, or `target/debug/engramma` of the
// repository: build it first (`cargo build -p engramma-cli`). For the
// time of one read a server runs on a root of ours, under a HOME of
// ours: the person's root is never opened, the network is never asked
// (`ENGRAMMA_NO_UPDATE_CHECK=1`), and everything it wrote goes with it.

import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const scripts = dirname(fileURLToPath(import.meta.url));
const repository = resolve(scripts, '../..');
const binary = process.argv[2]
  ? resolve(process.argv[2])
  : join(repository, 'target', 'debug', 'engramma');
const output = resolve(scripts, '../openapi.json');

/** How long the server has to say its way in. */
const PATIENCE = 30_000;
/** How long a server that was told to stop has to go, before it is killed. */
const GRACE = 5_000;

// a stage of ours: the HOME the binary will see, and the root it will serve
const stage = mkdtempSync(join(tmpdir(), 'engramma-openapi-'));
const home = join(stage, 'home');
const root = join(stage, 'root');
mkdirSync(home);
const env = { HOME: home, ENGRAMMA_NO_UPDATE_CHECK: '1' };

/** The way in, from the first line the server says. */
function wayIn(server) {
  return new Promise((settle, refuse) => {
    let said = '';
    let complained = '';
    const timer = setTimeout(() => {
      refuse(new Error(`the server said no way in within ${PATIENCE} ms`));
    }, PATIENCE);
    server.stdout.on('data', (chunk) => {
      said += chunk;
      const address = said.match(/http:\/\/\S+/);
      if (address) {
        clearTimeout(timer);
        settle(address[0]);
      }
    });
    server.stderr.on('data', (chunk) => {
      complained += chunk;
    });
    server.on('error', (error) => {
      clearTimeout(timer);
      refuse(new Error(`the binary did not start: ${error.message}`));
    });
    server.on('exit', (code, signal) => {
      clearTimeout(timer);
      refuse(
        new Error(
          `the server ended before its way in (${signal ?? `exit ${code}`})` +
            (complained.trim() ? `: ${complained.trim()}` : ''),
        ),
      );
    });
  });
}

/** Stop the server as a terminal would — SIGTERM — and wait for it to go. */
function stop(server) {
  return new Promise((settle) => {
    if (server.exitCode !== null || server.signalCode !== null) {
      settle();
      return;
    }
    server.once('exit', () => settle());
    server.kill('SIGTERM');
    setTimeout(() => server.kill('SIGKILL'), GRACE).unref();
  });
}

let server = null;
try {
  const init = spawnSync(binary, ['--root', root, 'init'], {
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
    encoding: 'utf8',
  });
  if (init.error) throw init.error;
  if (init.status !== 0) {
    throw new Error(`init ended with ${init.status}: ${init.stderr.trim()}`);
  }

  server = spawn(binary, ['--root', root, 'serve'], {
    env,
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  const entry = new URL(await wayIn(server));

  // the way in is good once: spent here for the cookie of the session
  const spent = await fetch(entry, { redirect: 'manual' });
  if (spent.status !== 303) {
    throw new Error(`the way in was not taken: the server answered ${spent.status}`);
  }
  const cookie = spent.headers
    .getSetCookie()
    .map((line) => line.split(';')[0])
    .join('; ');

  const answer = await fetch(new URL('/api/v1/openapi.json', entry.origin), {
    headers: { Cookie: cookie },
  });
  if (answer.status !== 200) {
    throw new Error(`the document was not given: the server answered ${answer.status}`);
  }
  const document = await answer.json();
  if (!String(document.openapi).startsWith('3.') || !document.paths) {
    throw new Error('what the server answered is not an OpenAPI 3 document');
  }
  if (!document.components?.schemas?.CapabilitiesOut?.properties?.cell) {
    throw new Error(
      'this binary predates the cell in the capabilities (v0.7.1): rebuild it first',
    );
  }

  writeFileSync(output, `${JSON.stringify(document, null, 2)}\n`);
  console.log(
    `openapi: ${Object.keys(document.paths).length} paths, OpenAPI ${document.openapi}, ` +
      `from engramma ${document.info.version} — ${relative(process.cwd(), output)}`,
  );
} catch (error) {
  console.error(`openapi: ${error.message}`);
  process.exitCode = 1;
} finally {
  if (server) await stop(server);
  rmSync(stage, { recursive: true, force: true });
}
