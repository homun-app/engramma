# The app of Engramma

One page — Svelte 5, Vite, TypeScript — that speaks **only** to the local API
of `engramma serve` ([`docs/serve.md`](../docs/serve.md)), like every other
client will. Its built files go inside the `engramma` binary and are served
from there: nothing is installed, nothing is downloaded, nothing leaves the
computer.

In this version the project holds the **frame** — the rail of sections, the
connection, the session — and one placeholder page per section: the sections
arrive with the next tasks.

## What it needs

- Node 24 (`.nvmrc`) and npm.
- The `engramma` binary, for `npm run openapi` (below):
  `cargo build -p engramma-cli` from the repository.

## The commands

All from this folder, after `npm ci`. `node_modules/` and `dist/` are not
committed; `package-lock.json` is, and every dependency is pinned to an exact
version.

| Command | What it does |
|---|---|
| `npm run dev` | the page in development, with the API proxied to `engramma serve` |
| `npm test` | Vitest on jsdom: no network, no browser |
| `npm run lint` | svelte-check (the types of the `.svelte` files included), then ESLint |
| `npm run build` | `dist/`: `index.html` and the assets with a hash in their name |
| `npm run openapi` | copies `openapi.json` from the server (below) |
| `npm run api` | writes `src/api/schema.d.ts` from `openapi.json` |

## To develop: two terminals

1. `engramma serve` — it prints the way in, `http://127.0.0.1:43110/enter?token=…`.
2. `npm run dev` here — Vite listens on `http://localhost:5173` and proxies
   `/api`, `/enter` and `/mint` to `127.0.0.1:43110`.
3. Open the way in **with its port replaced by Vite's**:
   `http://localhost:5173/enter?token=…`. The token is good once: when it is
   spent, `engramma app` prints a fresh one.

The proxy gives every request the server's own `Origin`, as it does its `Host`:
a write that came from `localhost:5173` would be `403 Missing or foreign
Origin`. In the built app there is no proxy — the page and the API are the
same origin.

## `openapi.json` and the types

The server describes itself: `GET /api/v1/openapi.json` is built from the same
declaration that registers the routes, so it cannot tell of a route the router
does not have. `npm run openapi` copies it into `openapi.json`:

```
node scripts/openapi.mjs [<path to the engramma binary>]
```

The script starts `engramma serve` on a temporary root (`engramma init` runs
there first), spends the way in the server prints, reads the document and
stops the server. The binary sees a `HOME` of the script's own and
`ENGRAMMA_NO_UPDATE_CHECK=1`: the person's root is never opened and nothing is
asked of the network. The binary is the argument, or `target/debug/engramma`
of the repository. The copy is pretty-printed with two spaces, the keys in the
order the server gave them.

Then `npm run api` writes `src/api/schema.d.ts` (`openapi-typescript`): the
types of the client and of the frame come from there —
`components["schemas"]["CapabilitiesOut"]` and the others — and nothing is
typed by hand twice. `openapi.json` and `src/api/schema.d.ts` are committed:
the app is built without the binary. After a change to the routes, run both
commands and commit the two files.

## The rules the code keeps

- **The CSP of `serve` closes everything.** No inline style — never a
  `style="…"` attribute, never `style={…}` in a template; a class, or a
  `style:prop` directive — and no `<style>` written at runtime: Vite extracts
  every component's CSS into the stylesheet of the build. No resource from
  outside: the fonts are the system's.
- **The text of a note is hostile.** It enters the page as text, never as
  markup: no `{@html}`, no `innerHTML`, no `outerHTML`, no
  `insertAdjacentHTML` — ESLint makes each of them an error.
- **The cell is never written by hand.** The one cell the server serves is
  read in `capabilities.cell`; `cellPath()` in `src/api/client.ts` builds
  every path of the memory from it. A test reads every file under `src` and
  finds the address written by hand in none.
- **Every visible string is in two places**, `src/i18n/en.json` and
  `src/i18n/it.json`, under the same key: a test compares them. The language is
  the system's at the first start, then the one kept in `localStorage`.
- **No network in the tests.** The client is tested under a `fetch` of ours.

## Where things are

| File | What it is |
|---|---|
| `src/main.ts` | the entry: the frame, then `session.load()` |
| `src/App.svelte` | the frame: the rail, the connection, the page |
| `src/sections.ts` | the registry: the one place where a section exists |
| `src/router.svelte.ts` | the router, on the History API |
| `src/session.svelte.ts` | the session: `loading`, `ready`, `expired` |
| `src/api/client.ts` | the one client of the API, `ApiError`, `cellPath` |
| `src/api/schema.d.ts` | the types of the API, written by `npm run api` |
| `src/i18n/` | `t`, `setLang`, and the two languages |
| `src/theme.css` | the variables of the two themes |
| `src/components/` | the shared pieces: `Badge`, `Mark`, `Icon`, `Expired`, `Placeholder` |
