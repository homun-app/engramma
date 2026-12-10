# The app of Engramma

One page — Svelte 5, Vite, TypeScript — that speaks **only** to the local API of
`engramma serve` ([`docs/serve.md`](../docs/serve.md)), like every other client will.
Its built files go **inside the `engramma` binary**: `crates/engramma-cli/build.rs`
bakes `app/dist/` in when the folder is there at build time, and `engramma serve` and
`engramma app` serve them behind the session — nothing to install, nothing downloaded,
nothing that leaves the computer. A binary built without them says it has no interface.

In this version the project holds the **frame** — the rail of sections, the
connection, the session — and eleven pages: the Home, the Search with its
map, the Queue, the Notes, the page of a note, the Decisions, the Assistants,
the Grants, the Devices, the Settings and the Updates. Every section of the
registry has its page; the sections that are not of this version have no
entry.

## What it needs

- Node 24 (`.nvmrc`) and npm.
- The `engramma` binary, for `npm run openapi` (below):
  `cargo build -p engramma-cli` from the repository.

## The commands

All from this folder, after `npm ci`. `node_modules/` and `dist/` are not committed;
`package-lock.json` is, and every dependency is pinned to an exact version.

| Command | What it does |
|---|---|
| `npm run dev` | the page in development, with the API proxied to `engramma serve` |
| `npm test` | Vitest on jsdom: no network, no browser |
| `npm run lint` | svelte-check (the types of the `.svelte` files included), then ESLint — type-aware on promises |
| `npm run build` | `dist/`: `index.html`, the assets with a hash in their name, and what `public/` holds at the root (the icon) |
| `npm run openapi` | copies `openapi.json` from the server (below) |
| `npm run api` | writes `src/api/schema.d.ts` from `openapi.json` |

## How to develop

### The page against a local server: two terminals

1. A server on the port the proxy aims at, **and nothing opened**:
   `engramma app --no-open --port 43110` — it starts the server there when
   none runs on the root, or reuses the one that runs, and prints the way
   in: `app: http://127.0.0.1:43110/enter?token=…`, on the address of the
   server it found. A server of its own serves until it is stopped.
   (`engramma app` alone, on a binary that carries the interface, opens
   the browser at the way in and spends the token it just printed: the
   built page would open, and the token would be lost to the tab of Vite.
   `engramma serve --port 43110` starts a server and prints a way in all
   the same, and opens nothing.)
   **The port is not free to choose.** The proxy of `vite.config.ts` aims
   at one fixed address, the constant `API` there
   (`http://127.0.0.1:43110`): there is no environment variable. The
   server listens on `127.0.0.1` — `serve` by default and `app` always —,
   or on `::1` with `engramma serve --listen ::1`: a server on another
   port, or on `::1`, is not reached — to aim elsewhere, change `API`
   (Vite starts again when its configuration changes).
2. `npm run dev` here — Vite listens on `http://localhost:5173` and proxies
   `/api`, `/enter` and `/mint` to that address.
3. Open the way in **with its port replaced by Vite's**:
   `http://localhost:5173/enter?token=…`. The token is good once: when it is
   spent, `engramma app --no-open` prints a fresh one — on the server's
   address (`127.0.0.1:43110`), so its port is replaced by Vite's again.

The proxy gives every request the server's own `Origin`, as it does its `Host`: a
write that came from `localhost:5173` would be `403 Missing or foreign Origin`. In
the built app there is no proxy — the page and the API are the same origin.

The page under `npm run dev` is Vite's: it sends no CSP, and asks no session for
its files. It proves nothing of the closed CSP — the build does (`npm run
build`, then the tests of the binary, `crates/engramma-cli/tests/app_ui.rs`),
and so do the tripwires of `src/source.test.ts` (the rules below).

### The gates: `npm run lint`, `npm test`

Before a commit: `npm run lint` (svelte-check, then ESLint with
`--max-warnings 0`) and `npm test` (Vitest on jsdom: no network, no browser).
The `app` job of CI runs the same two, after `npm audit --omit=dev
--audit-level=high`.

### When the server's document changes

A route, a parameter or an answer that moves on the server moves the types the
app is written against. Build the binary first (`cargo build -p engramma-cli`
from the repository: the script runs it), then, from this folder:

```
npm run openapi     # app/openapi.json: the document, from the server itself
npm run api         # src/api/schema.d.ts: the types, from the copy
npm run lint        # red where the app used a field that moved
```

and commit the two files. A copy left behind is red in the Rust suite too:
`openapi_copy_is_current` (`crates/engramma-cli/tests/app_ui.rs`) compares
`app/openapi.json` with what the binary serves, and says to run `npm run
openapi`. How the copy is read is under
[`openapi.json` and the types](#openapijson-and-the-types).

### Before a Rust build: `npm run build`

The binary carries `dist/` **as it stands when `engramma-cli` is compiled**:
`build.rs` walks the folder and bakes every file. So `npm run build` comes
BEFORE `cargo build -p engramma-cli`, and again after a change under `src/` —
or the binary keeps serving the interface it baked. No `cargo clean` in
between: `build.rs` watches the folder, present or not.

Without `dist/` the binary builds all the same and carries none: `engramma
app` prints the way in, says on stderr `this build has no app interface: the
API is at …`, and opens no browser. In `cargo test`, the tests of `app_ui.rs`
that need the page skip with a line each (`ENGRAMMA_APP_UI=0: skipping …`) and
FAIL instead under `ENGRAMMA_REQUIRE_APP_UI=1` — the `app` job of
`.github/workflows/ci.yml` sets it, so a skip is never a green job there. A
`dist/` without an `index.html` (what an interrupted build leaves) carries
nothing either: `build.rs` says so in a warning.

## How the pieces look at each other

Everything goes one way; nothing comes back.

- **The registry** (`src/sections.ts`) is the one place where a section exists.
  It imports the pages.
- **The router** (`src/router.svelte.ts`) reads the registry to match an address,
  and owns the navigation: `router.go(url)` and `navigate(event)`, the handler of
  every link of the app. The query of the address lives here too (`router.query`),
  and is handed to the page with the path: a page never reads `window.location`.
  No page reads `router.query` by key today — each takes `query` as it is handed
  it —; it stays for the pages to come.
  `go(url, { replace: true })` writes the entry in place, for a box a person types
  in and for a line that moves; every link and every Enter push.
- **The Search** (`src/sections/Search.svelte`) is one page, and its address says
  which way it is. `/search` is the islands, the memory from far.
  `/search?island=<tag:<key> | type:<key>>` is an island opened: its notes around it
  and beside it, asked by its tag or by its type — and, being in the address, Back
  closes it. `/search?q=…&at=…` is a question — `at` an RFC 3339 instant in UTC, the
  memory as it stood then; the line of time writes it in place, and the notes are
  judged faded at that day, not at today. `/search?focus=…&depth=…` is a focus and
  its neighbours, one to three steps out; a click on a node pushes the next focus,
  so Back returns to the one before. An empty or a blank question is no question:
  the box goes back to the islands, and no empty text is ever asked. A new
  question — typed or entered — **keeps the day viewed**: the line under the map
  says which day, and «Back to today» clears it.
- **The rows of a queue** (`src/components/QueueList.svelte`) are one
  component for two senses, and know neither: a page hands it `items`,
  `actions`, `busy` and `errors`, and it shows what an item carries — its
  name (the way to its note), its text, who asks and why, how sure, what it
  corrects and the text before, the words of a review that did not decide —
  with the buttons it was given and the server's message beside a refusal.
  Nothing in it says «proposal»: a row is what the page built
  (`src/lib/queue.ts`: a proposal of the API becomes `{ id, text, title?,
  who, why?, confidence?, correction?, before?, reviewError?, kind? }`). The
  Home decides the first proposals from these rows; the Queue decides them
  all, with the way to edit the text and accept it, and with its shortcuts.
  **The page owns the list**: it wraps the rows in the `<ul>` it names, and
  the Queue marks the current row with `aria-current` — the row so marked
  is told apart by the component's style.
- **The filters of the Notes and of the Decisions live in the address**
  (`/notes?tag=…&type=…&actor=…&since=…&until=…`,
  `/decisions?actor=…&since=…&until=…`), written in place through
  `router.go(…, { replace: true })`: Back leaves the page, it does not walk
  through every filter. A filter left empty is never asked. On the Notes
  every filter is **chosen**: who wrote it, from a select — «Anyone», then
  the assistants connected, read where the page of Assistants reads them
  (`GET /assistants`: their name is the label, their identity the value, which
  is the `source` of the notes they proposed), then the person — «You» is
  `user`, and «You, from the terminal» is `cli`: the two words the engine
  gives a kind of author, which a note carries as its `source` and the
  server compares `actor` with (`NotesFilter::keeps`, in
  `crates/engramma-cli/src/serve/api/memory.rs`). `user@app` and
  `user@cli` are not offered: they are who DECIDES, in the registry. A
  writer the address names that the select does not offer stays a choice,
  so an old link keeps its filter, and when the read of the assistants
  fails the select keeps «Anyone» and the person — who is no call's to
  read —, and the page works the same. On
  the Decisions the actor is typed, shown as the address wrote it and asked
  trimmed. The notes come a page at a time: «Load more» asks the page after
  from the cursor the server gave, with the same filters.
- **What waits is told, not guessed** (`src/waiting.svelte.ts`): the Home and
  the Queue read the proposals and say how many wait; the Grants say how many
  requests wait; the Updates and the Home say whether a version is out. The
  rail reads it and puts the orange dot on the entry — of the Decisions (whose
  page is the Queue), of the Grants, of Updates — hidden from a reader, and
  gives the entry its name
  with what waits («Decisions, 3 proposals wait», «Grants, 1 request waits»,
  «Updates, a version is out»). Nothing is shown until a page read it, and
  all of it is dropped with the session: it does not outlive what it was
  read under.
- **The tab carries what a page has open** (`src/opened.svelte.ts`): the page of
  a note says the note's name, and the title of the tab becomes «Gaia lives in
  Milan · Note · engramma» — the name cut where it is long (`shortName`), and
  the section alone on leaving.
- **The rail knows where the person is**: an entry is in view
  (`aria-current="page"`) when the page shown is its own or a page within
  its section — `within` in the registry: a note is of the Memory (the
  `notes` section: its entry is «Memory», and one note is «Note»). The
  Decisions are two pages behind **one entry**: the Queue — «To decide»,
  what waits —, and the registry of what was decided — «Decisions» is the
  entry, the registry is within it. Each page carries the other as a tab
  (`src/components/DecisionsTabs.svelte`) — links in a `<nav>` of their own,
  never `role="tab"`: they are two addresses, not two panels of one page. A
  page that is within a section has no entry of the rail, as a route with a
  parameter has none. The first group of the rail — the main entries: Home,
  Search, Decisions, Memory — has **no heading**: its entries stand under
  the mark; the other groups (Access, Devices, System) keep theirs
  (`hasHeading`, in the registry). A group with no heading is a group for a
  reader all the same: its `<ul>` is named by `nav.group.<group>`, as every
  list is — and that name is never the name of one of its entries, or a
  reader would hear it twice. The entry of the Search carries its key
  — `aria-keyshortcuts`, and a `<kbd aria-hidden>` for the eye —: ⌘K, or Ctrl+K
  off a Mac, leads there from anywhere with the box in the focus. There is no
  other box to jump from.
- **The label of an entry closes at the click**: the entry survives the
  navigation, and a label that stayed would cover the text of the page that
  came. The label takes no pointer (`pointer-events: none`: the hover ends at
  the icon, never on the label), and a click — the mouse's, or Enter on the
  link — marks the entry `quiet` until the pointer comes back or the focus
  leaves it.
- **A page** is handed where it is: the frame renders
  `<Page section={route.section} params={route.params} query={route.query} />`.
  A page takes what it needs of `PageProps` and imports neither the router nor
  the registry to know that.
- **The client** (`src/api/client.ts`) knows nothing of the app. The session store
  (`src/session.svelte.ts`) is the one module that knows both: it loads the session
  through the client, and tells it — `api.onUnauthorized`, `api.onUnreachable` —
  what the end of a session is, and what a server that does not answer is.
- **The paths** (`src/api/paths.ts`) are the document's, and nobody writes them:
  `paths` names the ones the app uses — each a key of `paths` in `src/api/schema.d.ts`,
  so a path the document does not have does not compile — and two builders fill
  them: `apiPath(paths.updates)` for every path outside the memory, and `cellPath`
  for the memory, under THE cell. What a path asks for is typed from the path
  (`cellPath(paths.note, { id })`: a missing `id` does not compile), and the path
  built carries its answer: `api.get(cellPath(paths.overview))` is `OverviewOut`,
  and `api.send` takes the body the document says. `withQuery(path, { limit: 24 })`
  appends the query, and leaves out a value that is `undefined` or `null`. The
  query is the path's too (`QueryOf`): its keys are the ones the document gives
  the path's operation, typed as the server reads them — a key the document
  does not have does not compile, and one the server requires cannot be
  forgotten (`withQuery(cellPath(paths.search), { limit: 24 })` is red). A path
  of the document typed by hand (`api.get('/api/v1/capabilities')`) still
  compiles — as an untyped address, answering `unknown` — so this is a rule of
  the review, not of the compiler: never in a page, only the constants.
- **The cell** (`src/api/cell.ts`): `cellPath(paths.notes)` builds a path of the
  memory under THE cell, the one the server names in `capabilities.cell`. The app
  never writes a cell's name by hand; a test reads every file under `src` to check.

### To add a section

1. A line in the registry: `{ id, capability, group, icon, route, component }`. The
   rail shows it when the server serves its `capability`; a route with a parameter
   (`/notes/:id`), or a page that is within another (`/decisions`, the second tab
   of the Decisions — the Queue is their entry, and the first), is a page reached
   from a section, not an entry of the rail —
   `within` says of which section it is, so the rail marks that entry. And a
   route never ends in a dotted segment: the server would answer a 404, not the
   index — see the rules below.
2. Its name, `nav.<id>`, in `src/i18n/en.json` **and** `src/i18n/it.json` — a
   section without a name does not compile.
3. Its component: a `.svelte` that takes `{ section, params, query }: PageProps` (or
   a part of them), brought with the section — every entry of the registry
   points at a page of its own. A link inside the page imports `navigate`
   from the router, and a page reads a section's capability from the registry
   (the Home, to count only what the server serves; the Settings, to read a
   part only when the server serves it): the two exceptions to «nothing comes
   back» above, and harmless ones — both are touched only inside a function,
   never while a module loads.

### The session

Four states. `loading` (the skeleton: the client is coming in and reading the
capabilities), `ready`, `expired` — the server answered 401, and the frame shows
the way in again (`engramma app`) instead of everything — and `unreachable`: the
server does not answer, because the network fails or because fifteen seconds
passed and nothing came (every request carries that deadline; a call may wait
less with `{ timeoutMs }`). The frame shows a page in its place — what went
wrong, and «Try again», which loads the session again and brings the person
back on the route they were, the focus on the main. A load the server fails
(500 on the way in) is `unreachable` too, with the server's message — and other
words: that server is up, nobody is sent to restart it. A page's secondary call
says `{ unreachable: false }`: its silence is the page's business. When the
session ends, or the server falls silent, what it read is dropped with it — the
capabilities, and the count of what waits (`waiting`): nothing of a session is
shown under the next.

A call may carry a `{ signal }`: when it aborts, the call ends `ABORTED`, and
nothing is said of the server. **A page aborts its own requests when it
unmounts** — the page that owns them unmounts with the screen. A request left
alone runs out of time later: the store does not listen to a request older than
its last load, so the screen is not tripped twice, but the promise the page
held rejects all the same.

## `openapi.json` and the types

The server describes itself: `GET /api/v1/openapi.json` is built from the same
declaration that registers the routes, so it cannot tell of a route the router does
not have. `npm run openapi` copies it into `openapi.json`:

```
node scripts/openapi.mjs [<path to the engramma binary>]
```

The script starts `engramma serve` on a temporary root (`engramma init` runs there
first), spends the way in the server prints, reads the document and stops the
server. The binary sees a `HOME` of the script's own and `ENGRAMMA_NO_UPDATE_CHECK=1`:
the person's root is never opened and nothing is asked of the network — the one
address the script fetches has to be on the loopback, or it refuses it. The binary is
the argument, or `target/debug/engramma` of the repository. The copy is
pretty-printed with two spaces, the keys in the order the server gave them.

Then `npm run api` writes `src/api/schema.d.ts` (`openapi-typescript`): the types of
the client and of the frame come from there —
`components["schemas"]["CapabilitiesOut"]` and the others — and nothing is typed by
hand twice. `openapi.json` and `src/api/schema.d.ts` are committed: the app is built
without the binary. After a change to the routes, run both commands and commit the
two files — the order, and the test that goes red on a stale copy, are under
[How to develop](#how-to-develop).

## The rules the code keeps

- **The CSP of `serve` closes everything.** No inline style — never a `style="…"`
  attribute, never `style={…}` in a template; a class, or a `style:prop` directive
  — and no `<style>` written at runtime: Vite extracts every component's CSS into
  the stylesheet of the build. No `eval`: ESLint forbids it, as it forbids the rest.
- **The text of a note is hostile.** It enters the page as text, never as markup:
  no `{@html}`, no `innerHTML`, no `outerHTML`, no `insertAdjacentHTML` — ESLint
  makes each of them an error, and a third tripwire of `src/source.test.ts`
  reads every file under `src` and finds the tag that hands markup to Svelte
  in none. Every name from the memory carries `dir="auto"`,
  and a word of the memory is never looked up among what an object inherits: the
  page's own words are found with `Object.hasOwn`.
- **Markdown is read, never handed over as markup** (`src/lib/markdown.ts`,
  `src/components/Markdown.svelte`): the changelog of the installed version
  goes through a reader that turns a string into TOKENS — blocks, and the
  marks inside them —, and the component draws them as Svelte nodes. A tag,
  an image, a table or a reference-style link in the source is text (an image
  shows its alt, and is never fetched). A link shows its address beside it,
  in code, and is an `<a>` only when the address is `https:` — never `http:`,
  never `javascript:`, never a relative path (`openable`). The reader is pure,
  deterministic and bounded: a line-based scanner with a stack, no expression
  over the whole text, and two caps — lists nest at most `NESTED_AT_MOST`, a
  link and a code span are read within `LINK_AT_MOST` characters of where they
  open; it takes under a millisecond on the changelog of today (50 KB, 900
  lines). A document drawn under a heading of the page takes its levels below
  it (`level`): the changelog of the Updates sits under the title of its part —
  a `#` of the source is an `h3` there — so the page keeps one `h1`, its own,
  and the look of a heading stays that of the level the source was written at.
  The notes of a release are not Markdown at all: they came from the network,
  and the page shows them as they are — text, `white-space: pre-wrap`.
- **A write is the person's act, and asks first when it changes the story.** A
  decision on a proposal goes through the one helper (`Decisions.take`): the id is
  busy while the call is in flight — and a second decision on it is refused
  there, whoever asks; a page begins no request for a row in flight either, for
  a begun request aborts the one before it —, a refusal is the server's message
  beside the row, and the list is read again after either. After a write that
  changes what is shown the place is kept: a status that is in the page BEFORE
  it has anything to say tells what the server did (a reader hears its text
  change, never its arrival), and the focus goes to what stays — the story's
  heading after a restore, the row after a cancellation, the heading of the
  bulk after a run; in the Queue the focus stays in the list: the row that
  took the place of the one that left, else the heading of the list. A restore, one cancellation and
  the bulk one are written by their page, on a path of the document, with the
  page's signal: the first two ask in the page — a restore says the current
  text becomes a version, a cancellation asks its reason —; the bulk
  cancellation is **a preview first**: the first click sends `dry_run: true`,
  and the confirm is not in the page before the server answered a preview, nor
  after the form changed.
- **On the grants, revoking costs one click and conceding costs two**
  (`src/sections/Grants.svelte`). The four acts — restrict, revoke, approve,
  deny — are written by the page, each with the signal of its row, one at a
  time on a row, and the view is read again after either. They are signed by
  **the device**, not `user@app`: the page never says they are the person's,
  from the app. *Revoke* and *Deny* go at the first click, with the note
  typed on the row when there is one. *Approve* asks first: the first click
  shows what it grants — the actions, the cell, the expiry —, and the act
  goes only from the confirmation. *Restrict* is a form on the row that
  offers only the actions the concession holds, so the page can never ask
  wider (the server would refuse it, with its words beside the row); its
  way is closed while it changes nothing — no expiry and every action kept —,
  and the form's own submission sends nothing then.
- **The policy is saved a field at a time**
  (`src/sections/settings/Policy.svelte`, `src/lib/policy.ts`): Save sends
  only the fields that differ from the reading the form shows — the route
  answers 400 to an empty body —, `null` for one left empty (it takes the
  field away), the types as a set, a number as a number. The way is closed
  while nothing changed, while the write is in flight, and while the form
  holds a number that is no number or a choice that is no word of the
  document. After a save the policy is read again and the form shows what
  the engine reads now; a reading that comes for another reason — «Try
  again» after another part of the page failed — leaves a form that holds
  edits alone. THE TWO NUMBER FIELDS ARE TEXT, with the keyboard of a
  decimal (`inputmode="decimal"`) and of digits (`inputmode="numeric"`): a
  number input of the browser refuses in its own bubble, in the language of
  the BROWSER, and reads what it cannot read as an empty field. The page
  reads the text itself (`confidenceOf`, `autoPerHourOf` in `policy.ts`): a
  comma is the dot; the confidence is a number from 0 to 1, and the breaker
  a whole number from 0 to 4 294 967 295 — the engine's `u32` —, in digits
  alone — a dot or a comma in a count
  may be a thousand, and a thousand is never saved as one. A number that is
  no number of its range is refused in the page's words, beside its field —
  never the browser's —, and the way stays closed: nothing is asked. A field
  shows the reading in the figures of the language in use (`numberInWords`:
  `0,8` in Italian, `0.8` in English) and reads it back as the same number.
- **The shortcuts of the Queue are the page's, and the page names them.** `j`
  and `k` move the current item, `a` accepts it, `r` rejects it, `e` opens its
  text, Enter opens its note. They are silent while a field has the focus, under
  any modifier, and when a key is held down; Enter on a button, a link or a
  field is the browser's own. The current item is marked (`aria-current`),
  said by a status, and brought into view.
- **A read that fails says so, and offers «Try again»**
  (`src/components/Failed.svelte`): one alert — `role="alert"`, the page's words,
  the server's in English — with the way out in it. Every read a page is built
  on offers it: the primary reads of the Home, the Search, the Queue, the Notes,
  the page of a note, the Decisions, the Assistants, the Grants, the Devices
  and the Updates, the three of the Settings — which share one alert —, and
  the list of the Search when it fails
  alone under a map that was drawn. A read with a way of its own says why beside
  that way, which is pressed again: the next page of the Notes («Load more»).
  What the page holds stays under the alert, by three cases:
  - a **first** read that fails shows the alert alone — there is nothing to hold;
  - the **re-read after a write** that fails (a decision, a restore, a
    cancellation, an act on the grants, a save of the policy) keeps the last good answer under the alert — the rows, the
    article — and the focus where it was: in the Queue the row keeps its place
    as after a good re-read; after a restore the status still says what came
    back, for the write happened;
  - a read that **follows a change of the address** drops what was held — it
    answered another address — and shows the alert alone.
  «Try again» asks the same reads at the same addresses. The alert owns its
  presence — `message` is null: there is no alert —, and a page writes
  `<Failed message={read.failed} … />` directly in its template: the component
  is always mounted and decides itself. It says the page when it goes with the
  focus inside it — `onGone`, a required prop, so a page cannot forget it —,
  when the answer lands and when the address changes alike, and the page moves
  that focus to its heading (`<h1 tabindex="-1">`); in the Queue, to the row
  that keeps the place. It asks the document in `$effect.pre`, which Svelte
  runs before the alert's own block removes its nodes: the page is told while
  the alert is still in the document, the focus leaves first and the alert goes
  after, and nothing is kept of `focusin` / `focusout` — the same on every
  engine, where a memory of events was not (in Chromium, a page that holds
  the focus says `blur` and `focusout` on the focused element before taking
  its node away, and a teardown runs when the nodes are gone). Two limits
  are the page's. An alert taken with a branch of the PAGE's goes before
  its effect runs and says nothing: an alert never stands under an `{#if}`
  of the page's that can change while it is shown. And a page that goes
  is not told: its heading goes with it. A 404 of a note
  is a state, not a failure; the refusal of a write stays beside its form,
  whose way is pressed again.
- **The lifecycle of a read is said once** (`src/lib/read.svelte.ts`): a `Read`
  holds what six pages spelled each its own way — `failed` (the server's words,
  or nothing), `answered` (whether a good answer is held), `shown` (whether
  the content is drawn: the three cases above) —, and its four moments:
  `begin` (the address changed: what was held is dropped), `land`, `fail` and
  `again`. A page keeps its reads, its requests and its content, and stops
  spelling the bookkeeping of a failure and its way out: it calls
  `read.begin()` when the address changes and `read.land()` where its answer
  lands, and hands `read.fail` to `load` and `read.again` to the alert. A page
  with several alerts has several reads (the Search: the map's and the
  list's); several reads can share one alert (the Home: the first of their
  failures is the one said, and «Try again» asks each again; the Settings,
  with its three: the policy, the reviewers, the models).
- **The decision that decided a note is read from the whole registry**
  (`src/lib/registry.ts`). `GET …/decisions` filters by actor and by days,
  never by one proposal, so the page of a note reads it whole and looks for
  the decision whose `proposal` is the note — a secondary read, which fails
  alone: no alert, no line, and the page whole. Of several decisions on a
  note one that stands is said before one cancelled, and the newest before
  the older: a proposal stands decided until its decision is cancelled. The
  line says who, when, and «cancelled» when it no longer stands — who
  decided is a name from the memory, with `dir="auto"` —, and leads to the
  registry; the id is compared whole, as the page read it from the note.
- **A button is `.button`, or `.button-quiet`**, written once in `src/theme.css`
  — the primary is the ink of the brand and carries the page's colour, the quiet
  one carries the ink on the mockup's light; both with the focus ring. A page
  uses them, never copies a button: the CSP forbids sharing a component's style,
  so the global stylesheet is the one place a button can be shared from.
- **The blocks every page shares are written once too, in `src/theme.css`**, and
  a page uses the class: `.failed` (the alert of a read that failed; `.again` is
  the one with the way out, a column), `.empty` (nothing to show; `.center` is
  the Home's, `.flush` the frame's own 404), `.field` (a field of a filter),
  `.filters` (their form), `.acts` (the row of the ways), `.chip` (a tag, a
  type, the kind of a row), `.tabs` (the segmented control of a page's tabs —
  `DecisionsTabs`, links). A component's `<style>` names none of them — a test reads every one
  under `src` (`src/source.test.ts`). What varies by design stays each page's.
  A SELECT of a field is as wide as its longest word (`width: max-content`),
  never past its field (`max-width: 100%`): a select sizes to its widest
  option, and a cap in pixels cut the value it showed mid-word.
- **A text filter has the pause** (`src/lib/typing.ts`): a letter typed moves
  the page `TYPING_MS` after the last one, Enter moves it at once and forgets
  the pause, and a page that goes ends it (`stop()`). What a move means is the
  page's: the Decisions replace the address, the Search's box replaces it on a
  pause and pushes a step on Enter. (The Notes do not type: who wrote it is
  a select.)
- **A write has one shape** (`src/lib/write.ts`): `write(request, method, path,
  body)` answers the document's answer, the server's refusal in its words, or
  `null` when the request no longer counts — aborted before or after the call:
  nothing is shown, nothing is read again. What the client throws that is not
  its one shape is thrown back. The busy state is the page's — a set of ids, a
  boolean, an operation, a preview or a run, by design — and the page clears it.
- **Every visible string is in two places**, `src/i18n/en.json` and
  `src/i18n/it.json`, under the same key: a test compares them. The language is the
  system's at the first start, then the one kept in `localStorage`; Aspetto
  offers the system again (`followSystem` forgets the choice kept, and
  `keptLang` says whether there is one). A count is
  two keys, `<key>.one` and `<key>.other`, and `tCount` picks one.
- **The name of a type is the page's word** (`src/i18n/`): two helpers,
  `typeName` and `typeGroup` — the singular and the plural. Which names
  what, and why a type the app does not know is given back as it came, is
  said once, at the head of `src/i18n/index.ts`.
- **A word of the engine is said in the words of the page, through ONE
  table each** — the vocabulary a page shows: the types (`typeName` and
  `typeGroup`), the statuses (`STATUS`, on the page of a note), the
  decisions (`DECISION`, on the Decisions; `DECIDED`, on the page of a
  note — the line of the decision that decided it), the confidence
  (`confidenceName`, with the words it knows in `CONFIDENCES`), the
  source (`sourceName`, with the words it knows in `SOURCES`). The
  engine's word is never printed as it is on a page that is not English:
  it is looked up with `Object.hasOwn` among the page's own keys — never
  among what an object inherits — and says what it MEANS («Confidenza:
  dedotta» for `inferred`, «dichiarata» for `stated`, «esterna» for
  `external`; «Fonte: persona» for `user`, «terminale» for `cli`); a
  word the table does not have is given back as it came, and kept in
  English on its own side (`lang="en"`). English keeps the engine's
  word, with no language said over it. The source is the one table
  whose field holds more than words: `user` and `cli` name a KIND of
  author — a person at a keyboard, the terminal —, and everything else
  is an identity (`mcp:<label>`, `user@app`, `import:web`): a name,
  shown as it came. The select of who wrote a note offers the same two
  words, under words of its own — «You», «You, from the terminal» —:
  they are what the server compares `actor` with, and the identity of an
  assistant (`mcp:<label>`) is never one of them.
- **The map is Svelte's SVG.** `d3-force` gives the forces and nothing else — no
  d3-selection, no d3-zoom, not its simulation — and the integrator of `tick()` is
  ours (`src/lib/layout/`): the layout runs to its end at once, no timer is
  started and none is left on the main thread (a test under a fake clock holds it),
  and the same graph gives the same positions — in a test and in the page, in
  every engine. The layout's arithmetic is `+ − × ÷` and `Math.sqrt`, the kind
  every engine gives equal; its first positions come from a spiral turned by two
  constants (`spiral`, `settle.ts`), never from `Math.cos`, and a tripwire of
  `src/source.test.ts` holds every file of the layout to it. Measured
  2026-12-09: Node 24 and Chrome 159 answer `cos`, `sin`, `atan2`, `exp` and
  `log` with different bits, and laid the same islands out two ways; with this
  arithmetic they give the same map — the islands in two languages and a focus of
  two steps, node for node. One limit is named: the graphemes of a name are the
  engine's to count (`Intl.Segmenter`), and a name two engines cut differently is
  the one case the promise does not cover. The map is ONE stop of the keyboard:
  the node that holds the stop is the centre (or the first node), the arrow keys
  move it to the nearest node on that side, Home and End to the first and the last,
  Enter and Space open as a click does; the list beside stays the keyboard's way to
  the notes. A node that can be operated is a button a reader hears by its whole
  name; a position is an attribute, never a style. What no longer holds is faded by
  colour, never by an opacity — a text under an opacity loses the contrast it was
  given.
- **The map fills its frame.** The layout answers a VIEW (`viewBox`): the
  smallest box of the page's ratio — 3 : 2, always, so the page never jumps
  when the graph changes — around everything drawn and a margin (6 % of the
  larger side at least, 12 units at least). It never grows past the box the
  nodes were laid out in (nothing is zoomed out of) and never shrinks below
  480 × 320 (a focus of three neighbours is not a wall). THE BOX grows with
  what is drawn — the room the nodes take with their names —, never below the
  660 × 440 it always had, never above 1590 × 1060: the forces work in a room
  that fits, the view scales it to the frame. The radius of an island grows
  with the square root of its count, from 9 to the 34 of the largest island
  drawn. THE FRAME is 720 pixels wide wherever the map is: the hero of the
  Home caps its canvas there, and so does the Search when no list stands
  beside the map — the same graph has the same size on every page (the eye
  saw the islands drawn twice as large in the whole width of the Search).
- **No name sits on a circle, or on another.** Every name is OUTSIDE its
  shape — under it, where the collision measured it (an island's count on a
  second line; the centre's under the centre), or moved from a thread: the
  bullet after this one. Each node keeps a BOX — as wide as the wider of its
  shape and its name, as tall
  as both — and the collision is ours, in place of d3's `forceCollide`, which
  knows circles alone: the boxes are parted on the axis where the overlap is
  smaller, a few times a tick, and for good when the run is over — while the
  box has room for them; past its cap, what could not be parted stays —; the
  walls answer the box too, so a label never leaves the view. UNDER the cap a
  crowd that stays is JAMMED — the eye saw the circle of an island on the
  count of another, on the islands of a small, dense memory. A pass undoes a
  pair on the axis where the overlap is smaller, so a chain of boxes wedged
  between the count of a bridge — which only follows its thread, and comes to
  stand inside a box — and another chain or a wall is pushed back, at every
  pass, as far as it moved, and nothing moves it sideways. `part` has two
  rounds for that (`collide.ts`): passes that let every box slide on its other
  axis too; then the nodes parted as if no count had reserved a place — a
  count is written where no ink is when the layout writes it. A graph that
  parts within the first passes never comes to them: its positions are what
  they were. The width of a name is ESTIMATED from its graphemes, never
  measured (a test has no metrics, and the same graph must give the same
  positions in a test and in the page): the advances of SF Pro semi-bold by
  class, read in the browser — `t` 0.40 em, `b` and a digit 0.68, an uppercase
  letter 0.66–0.79, a wide script 1, a combining mark 0 —, 1.08 over all, so
  the estimate is over the real width in the common cases: a sans wider than
  the stack's own (DejaVu Sans Bold, on many a Linux) may overrun a long
  name's box by a hair, which the pad and the hair around every name absorb
  (`layout.test.ts` holds the words the eye found under it). Two names on one
  line are eleven units apart: at a word's width they read as one. The count a
  bridge carries is a body of the collision too — the place it is written at
  follows the middle of its thread, and the nodes keep off it (`labelSpot`
  finds the place: on the thread, or a hair beside it when the thread is
  taken) — or it fell on an island's count, and «3» on «3 note» read «33
  note». A count already written is ink to the ones after it: two bridges
  never share a place. Nor does a thread of another bridge pass under a
  count: the count moves along its own thread from it, and where no place is
  free the thread is cut at its box, the same two units (`shield`) — the
  count's own thread is not cut, the count sits on it.
- **A thread never crosses a name — nor the count of a bridge** (`names.ts`). The collision parts the
  nodes, but a thread — a segment from the centre of a node to the centre of
  another — is no body, and one could pass under the name of a third node,
  or under the name of its own (a node whose neighbour lay under its name).
  After the boxes are parted and before the nodes are rounded, one
  deterministic pass — the centre first, its name being the one the eye looks
  for, then by id — counts the threads under each
  label: a label none crosses stays; else the other places are tried in a
  fixed order — above the shape; beside it on the right; on the left — and the
  first CLEAN place is taken: inside the walls, on no shape but its own, on no
  other label (those already placed, and those still under their shape), under
  no thread. THE LIMIT is a node HEMMED IN, one with no clean place. It keeps
  the place its threads cross the least — under its shape, when as many cross
  each —, and no thread is drawn through its label: each is cut at the label's
  box, two units around it, and taken up again where it leaves it (`gaps`;
  `parts` hands the page what is left): the name sits in a gap of the thread.
  On the largest graphs most crossed names are hemmed, a hub having a thread
  on every side — on the walk of three depths of forty, 42 names moved and 97
  of 120 threads are cut (measured 2026-12-09, with the arithmetic of
  `settle.ts`) —; on the graphs a person reads every day few are — a focus of
  eleven: four names moved, one thread cut. The halo of the wash stays
  under every word (`paint-order`), for a thread that only comes close.
  The COUNT of a bridge is kept the same way, by its own rule: a thread of
  another bridge would be cut at it — and a count in the gap of a thread
  reads as that thread's (the eye took «1» for the count of a bridge it was
  not) —, so it moves along its own thread from it, and hemmed in it keeps
  the place where the fewest are cut (`labelSpot`, `shield`).
- **An island by type is a rounded square, by tag a circle**: told apart by
  shape, never by colour alone (WCAG 1.4.1). Each of the seven types has a
  fill and a stroke in `src/theme.css` (`--type-fact`, `--type-fact-stroke`…),
  with the figures of its stroke on the wash; the tag islands keep the neutral
  tint of the brand (`--island`), a tag being a name the person gave. The
  thread (`--thread`) and every stroke are 3 : 1 at least on the wash in both
  themes (WCAG 1.4.11): `src/theme.test.ts` reads the file and computes them.
- **A short id is the LAST eight characters** of its id (`shortId`, in
  `lib/graph.ts`): the engine's way, and what the API takes as a unique suffix.
  A ULID is ten characters of time and sixteen of chance — the first eight are
  the same for every id born in one 256 ms, a burst of proposals or an import.
- **A day is whole.** The engine holds a note to the end of the last day it names:
  `2026-12-08` holds on the 8th of December, and stops holding from
  `2026-12-09T00:00Z`. One function holds that calendar, `noLongerHoldsFrom(value)` in
  `lib/graph.ts` — the day after a day, the instant itself for a datetime — and two
  things ask it, so they can never drift apart: `isPast(value, now)`, the fade, judged
  at the day viewed (the page hands `now` — that of the address, or today — to the
  builders of the graph and to the cards); and the card's sentence, «No longer valid
  since …», which names that instant. The builders are pure: nothing in them reads
  the clock.
- **A walk says where each step starts** (`from`) and, when a note declares the
  edge, that note's `title` (`neighborsGraph`): a link is drawn from `from` to
  the entity at every depth when both are nodes; a step of the first depth is
  linked to the centre whatever `from` spells (the API echoes the address it
  was asked in `entity`, and `from` is the display name — `?entity=gaia` is
  answered `from: "Gaia"`); a step whose `from` is no drawn node draws nothing,
  and the node floats. A `note:<id>` node is named by the step's `title` when
  the note that declares the edge is that very note (a conflict copy or a
  correction declares an edge to ANOTHER note), else by its note when that
  note is among the notes about the entity — the timeline the page already
  holds —, else by the eight characters of its id. What the walk still does
  not say is what an entity IS (its type): the mockup prints «progetto» inside
  a node, and the app cannot.
- **No network in the tests — by construction.** Before every test `src/test/setup.ts`
  makes `fetch` a word that refuses («no network in the tests: stub the server»); a
  test that speaks to the server installs a server over it, and one that has lost
  its server fails on the spot. The client is tested under a `fetch` of ours; the
  pages under the one fake server, `src/test/server.ts` (`stubServer`), which
  answers by path and by query and is named by the constants as the app is. A
  literal address of the API is a lint error everywhere outside `src/api/` and
  that file — in the code and in the markup of a component (`<a href="/api/v1/…">`
  is an attribute's `SvelteLiteral`, and it is caught too).
- **A page aborts its own requests** (`src/lib/requests.ts`): each carries the
  signal of the page, a newer request supersedes the older, and none outlives it.
- **The theme is `light-dark()`**: each colour is written once in `src/theme.css`
  (`--blue: light-dark(#3a5bd9, #5574e8)`) and the browser picks by the
  `color-scheme` in force. On `:root` it is `light dark` — the system's preference
  decides; the choice of Impostazioni is the attribute `data-theme="light"` or
  `"dark"` on `<html>`. The store `src/theme.svelte.ts` — the shape of the
  language's — wears the choice as its MODULE loads — the script is
  deferred — and keeps it in `localStorage`; it holds the CHOICE (`system`,
  `light`, `dark`), never the theme in use, which only a browser knows;
  «system» takes the attribute away, and nothing in the script knows a
  colour. One limit is named: before that module runs nothing is worn, so
  the first paint of the empty page can be the system's theme for a person
  who chose the other — the page carries no inline script to wear it
  sooner. `light-dark()` is baseline
  since 2024 (Chrome 123, Safari
  17.5, Firefox 120), which is why the source is written this way; the build
  downgrades it for older browsers (Lightning CSS, on Vite's default CSS target),
  so a browser older than that gets the page with its colours all the same. Of
  the script it says nothing: its floor is Vite's own target, as right below.
- **The floor of the browsers.** `light-dark()` sets none: the build downgrades
  it. Two things of the script are guarded too, so that the page lives without
  them — and each guard gives something up:
  - `Intl.Segmenter` (Firefox 125) cuts a name by graphemes. Without it a name
    is cut by code points (`lib/graph.ts`, and the layout that measures it): a
    sign and its skin tone are two then, and the cut may fall between them.
  - `AbortSignal.any` (Firefox 124) joins the signal of a page and the deadline
    of its request. Without it a request holds its deadline alone
    (`api/client.ts`): when the page that asked it goes, the request is not cut
    short on the road — it runs to its answer or to its deadline, fifteen
    seconds —, and the page, which checks its own signal, still shows nothing of
    an answer that comes after it stopped waiting.
  Nothing else is guarded: the rest of the script is Vite's own target.
- **The icon is the mark of the design** — `public/favicon.svg`, the symbol
  of `docs/assets/engramma-lockup-light.svg` alone, not the word —, linked
  from `index.html` (`<link rel="icon" type="image/svg+xml">`). A file of
  `public/` lands at the root of `dist/`, `build.rs` bakes it, the server
  answers it as `image/svg+xml` behind the session like the page, and the
  CSP takes it as an image of the same origin. Before it, the console of
  the first open said `/favicon.ico`: 404.
- **A file under `assets/` is served immutable for a year** — so only Vite's
  hashed files go there, nothing of `public/assets/`.
- **The server answers the index only where the last stretch of the path has
  no dot** — a route of the app never ends in a dotted segment (`/notes/01ABC`,
  never `/notes/Dr. House`). The 404 is the built server's: under `npm run dev`
  Vite answers the index for a dotted route all the same.

## Where things are

| File | What it is |
|---|---|
| `src/main.ts` | the entry: the frame, then `session.load()` |
| `src/App.svelte` | the frame: the rail, the connection, the page |
| `src/sections.ts` | the registry: the one place where a section exists |
| `src/router.svelte.ts` | the router and the navigation, on the History API |
| `src/session.svelte.ts` | the session: `loading`, `ready`, `expired`, `unreachable` |
| `src/api/client.ts` | the one client of the API, `ApiError`, the deadline of a request |
| `src/api/paths.ts` | `paths`: the paths of the document, named — and `apiPath`, `withQuery` (its keys typed from the document: `QueryOf`) |
| `src/api/cell.ts` | `cellPath`: the paths of the memory, under the cell the server names |
| `src/api/schema.d.ts` | the types of the API, written by `npm run api` |
| `src/icons.ts` | the signs of the rail: the `d` of one inline SVG each |
| `src/i18n/` | `t`, `tCount` (a count, in its plural), `typeName` (the name of a type of note, the singular — the type of one note) and `typeGroup` (its plural, the name of a group; `TYPES` are the seven the app knows), `confidenceName` (how sure a note is — what the engine's word MEANS, in the language in use; `CONFIDENCES` are the three it knows), `sourceName` (who wrote a note — `user` is a person, `cli` the terminal, in the language in use; `SOURCES` are the two it knows; anything else is an identity, a name that comes back as it came), `dayInWords` (a day in words), `momentInWords` (a moment in words — a day stays a day), `numberInWords` (a number in the figures of the language, exact: a field of the policy shows it, and reads it back), `setLang`, `followSystem` (the language follows the system again: the choice kept is forgotten), `keptLang` (the choice kept, or nothing), and the two languages (`lang.svelte.ts` holds the rune) |
| `src/theme.css` | the variables of the theme (the colours of the map included: the thread, the seven types), `.sr-only`, the two buttons, and the blocks every page shares (`.failed`, `.empty`, `.field`, `.filters`, `.acts`, `.chip`, `.tabs`) |
| `src/theme.svelte.ts` | the theme of the app, one rune: the choice — the system’s, `light` or `dark` — worn as `data-theme` on `<html>` and kept in `localStorage` (`setTheme`; `theme.current`) |
| `src/sections/` | the pages: `Home.svelte`, `Search.svelte` (one page, four ways — the address decides), `Queue.svelte` («To decide»: the shortcuts; the first tab of the Decisions), `Notes.svelte` («Memory»: the filters in the address, a page at a time), `NoteDetail.svelte` (the note, its story, the decision that decided it, the way to bring a version back), `Decisions.svelte` («Decided»: the registry, one cancellation; the bulk one in `decisions/Bulk.svelte`, where the page had grown past one file), `Assistants.svelte` (what `connect --status` reads, in three groups — it only shows), `Grants.svelte` (the requests, the concessions, the tools; the four acts), `Devices.svelte` (the devices of the root, the sync of the cell), `Settings.svelte` (four parts — the policy, the reviewers, the models, the appearance —, each in `settings/`, its own file), `Updates.svelte` (what is installed and its changelog, what is out, why nothing is) |
| `src/lib/` | what the pages stand on, with no DOM: `graph.ts` (the shape the map draws; `shortId`; `shortName`, a name cut by graphemes where a reader must not hear it whole), `layout/` (the layout of the map, one subject a file: `index.ts` — `layout()`, a walk in bands one a depth, and `labelSpot`; `estimate.ts`, the width of a text; `shape.ts`, a node measured; `collide.ts`, the collision of the boxes; `names.ts`, no thread through a name — a label moves, or the thread is cut around it; `settle.ts`, an integrator of ours for the forces of `d3-force`, run to its end at once; `frame.ts`, the box that grows and the view that fits), `address.ts` (the query of an address, read and written; the address of a note's page), `read.svelte.ts` (the lifecycle of a read, said once: failed, answered, shown; begin, land, fail, again), `requests.ts` (the signals of a page), `registry.ts` (the registry of the decisions read for one note: the decision that decided it — the newest, and one that stands before one cancelled), `decide.svelte.ts` (the one helper of a decision: accept, reject, edit), `queue.ts` (the row of a queue: what a page builds for `QueueList`, and the actions it hands it), `typing.ts` (the pause of a text filter), `write.ts` (the one shape of a write), `markdown.ts` (the reader of Markdown: a string in, tokens out — never markup; `openable` says whether a link’s address may open), `policy.ts` (the form of the policy, and what its Save sends: only the fields that changed), `fixtures.ts` (the fake answers of the tests) |
| `src/waiting.svelte.ts` | what waits for the person, by section — the proposals of the Queue, the requests of the Grants, the version that is out —: the pages that read them say it, the rail reads it — and the session drops it with what it read |
| `src/opened.svelte.ts` | what a page has open, by its name (a note): the frame reads it for the title of the tab |
| `src/test/server.ts` | the one fake server of the tests |
| `src/components/` | the shared pieces: `Badge`, `Mark`, `Icon`, `Expired`, `Unreachable`, `Failed` (the alert of a read that failed; it owns its presence, and says the page before it goes with the focus inside it), `Markdown` (the tokens of the reader, drawn as nodes), `Map`, `SearchBox`, `Timeline`, `NoteCard`, `QueueList`, `DecisionsTabs` (the two pages of the Decisions — to decide, and decided — as a segmented control: links, styled by the global `.tabs`) |
| `src/test/setup.ts` | what every test file gets: a `fetch` that refuses before each test (no network, by construction), the unmount after each test, no fake left |
| `scripts/openapi.mjs` | the copy of the OpenAPI document |
