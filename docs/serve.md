# `engramma serve` — the local JSON API of the app (v0.7.1-a)

`engramma serve` is the local JSON API that the app of Engramma talks
to. It listens on the **loopback only** — `127.0.0.1`, or `::1` with
`--listen ::1` — and it is for **the person**: every request carries the
person's session, and the writes and document routes are the person's alone.
The memory never leaves the computer.

The API is described by an OpenAPI 3.1 document, served by the server
itself: `GET /api/v1/openapi.json` (behind the session, like everything
else: it describes a private memory). The document is not written by
hand — it is built from the same declaration that registers the routes,
so it cannot tell of a route the router does not have. This page says
what the document cannot: how to start the server, how one comes in, and
where the limits of this phase are.

## Start it

```console
$ engramma serve
serve: http://127.0.0.1:43110/enter?token=<64 hex characters>
```

- `engramma serve [--port N] [--listen ADDRESS] [--root <dir>] [--cell <name>]`
  — `--port` is any free one unless given; `--listen` takes `127.0.0.1`
  (the default) or `::1`, and nothing else (exit `2`, nothing bound).
- **Cells served**: the primary cell `--cell` names (`default` unless said),
  opened at startup as `engramma review` opens it, **plus every `Documents`
  cell** in `<root>/cells/` (discovered on demand, including `docs` created on
  the first document upload). Every other cell name — including other memory
  cells — answers `404 no such cell`. A root without the primary cell refuses
  to start — nothing is bound, and the error says `run engramma init first?`.
- One line on stdout: the **way in**, an entry URL. Nothing else while it
  serves.
- **One server for a data root.** A second `engramma serve` on the same
  root ends at once (exit `1`) and says where the first one is.
- **Stop** with Ctrl-C or `SIGTERM`: exit `0`, and `serve.json` goes with
  it. The stop waits for a request in flight; a **second** Ctrl-C (or
  `SIGTERM`) ends it there and then — exit `130` (`143`) — with nothing
  left behind.

To keep `serve` running in the background across logins without an open
terminal, install the user service with `engramma service install` (macOS
launchd or Linux systemd user unit; see [cli.md](cli.md#v075-service)). The
service runs `engramma serve --service` — an **internal flag** (hidden from
`--help`) with two differences from foreground `serve`:

- **No entry URL in logs.** It prints only `serve: listening on <addr>
  (service)` — never `/enter?token=…`, so an unspent entry token never
  lands in `~/Library/Logs/Engramma/serve.log` or the systemd journal. You
  always enter through `engramma app`, which mints a fresh entry via
  `POST /mint`.
- **No restart loop when another server holds the root.** If a live
  `serve.json` already exists on the root (for instance a foreground
  `engramma serve`), `serve --service` prints `serve: the root is held by
  pid N; the service stays idle` and exits `0`. Because the LaunchAgent sets
  `KeepAlive = { SuccessfulExit = false }` and the systemd unit sets
  `Restart=on-failure`, neither manager restarts it in a loop.

## The person's session

**The way in is good once.** The entry URL that `serve` prints — and the
one `engramma app` prints — carries a token of 256 random bits. Opened
once, `GET /enter?token=…` spends it and answers `303` to `/` with the
session cookie set:

```
Set-Cookie: engramma_app_43110=<256 bits, hex>; HttpOnly; SameSite=Strict; Path=/
```

The cookie's **name carries the port**, so two servers — or a leftover
cookie — never share a session. A second use of the same token is `401`:
`engramma app` prints a new one.

**Without the cookie, nothing.** Every `/api/…` request is `401
UNAUTHORIZED`, an unknown path included: a stranger never learns which
routes exist, nor that a cell is missing. The only two addresses that
are not behind the session are `/enter` (the token is the key) and
`/mint` (the bearer is the key).

**A write carries three things, or it is `403 FORBIDDEN`.** A write is
any method but `GET`, `HEAD` and `OPTIONS`:

| What | Value |
|---|---|
| `Origin` | `http://` and the request's **own** `Host` — `http://127.0.0.1:43110` if that is where it was sent |
| `X-Engramma-CSRF` | the `csrf` of `GET /api/v1/session` — a token of this session, 32 hex characters |
| `Content-Type` | `application/json` (or `application/octet-stream` with `X-Engramma-Filename` on `POST /api/v1/cells/{cell}/documents`) |

A key of the body that is not one of the body's own is `400 BAD_REQUEST`,
on every write, and nothing is read or written.

**A foreign `Host` is refused** on every route, reads included: `403`,
before anything runs. Only the loopback name the server was reached on
counts (`127.0.0.1:<port>`, `localhost:<port>`, `[::1]:<port>`). This is
the door against DNS rebinding.

**Every answer is closed**: a CSP that allows nothing but the app's own
scripts, `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`,
`Content-Type: application/json`, and `Cache-Control: no-store` wherever
a session can travel. The interface of the app is closed the same way,
with the content type of each of its files.

**Who acts.** The person's decisions on the cell — deciding a proposal,
restoring a note, cancelling one decision, changing the policy — are
signed `user@app`, the person's hand, in the app. Two things are signed
otherwise: the bulk revert, `user@bulk-revert` (below), and the acts on
the grants, by the device (below too). `GET /api/v1/session` says the
actor in `actor`.

## One shape for every error

```json
{ "error": { "code": "NOT_FOUND", "message": "no such cell" } }
```

No route answers an error in any other shape — a guard, an unknown
path, a parameter, the engine.

| Status | Code | When |
|---|---|---|
| `400` | `BAD_REQUEST` | the request itself is wrong: a parameter, a body, a word that names no decision |
| `401` | `UNAUTHORIZED` | no live session; the message says where the way in comes from |
| `403` | `FORBIDDEN` | a write without its guards; a foreign `Host` |
| `403` | `NOT_GRANTED` | the engine's own: nobody may — the judge refused the write |
| `404` | `NOT_FOUND` | no such route; another cell; a note, a proposal, a decision, a concession or a request that is not there |
| `405` | `NOT_FOUND` | a route that exists, called with a method it does not take (`no such route for this method`) |
| `409` | `CONFLICT` | the memory's rules refuse it — decided already, reverted already, a later operation in the way |
| `409` | `STALE_TARGET` | the correction's target was closed by a later one |
| `409` | `NOTE_PURGED` | the note was purged: that id never comes back |
| `409` | `PROPOSAL_REJECTED` | the proposal was refused: a write does not bring it back |
| `413` | `PAYLOAD_TOO_LARGE` | a document upload exceeds the per-route 200 MiB ceiling |
| `500` | `ENGINE` | the server could not answer — the engine, a file, a judge; never dressed as a refusal |

The engine's words travel in every `message`, in English.

## `serve.json`

After the bind — and before the banner — `serve` writes
`<root>/serve.json` (`~/.engramma/serve.json` by default):

```json
{ "listen": "127.0.0.1", "port": 43110, "pid": 81234, "started_at": "2026-12-07T09:41:02.518204Z",
  "mint_secret": "<64 hex characters>", "version": "0.7.5" }
```

- **Private from birth**: `0600` from the first byte — a temporary file
  created under that mode, then renamed over the old one. It holds the
  mint secret.
- **Versioned (since v0.7.5)**: `version` records the `engramma` version
  serving this root so `engramma service status` (and `engramma app`) can
  spot a stale daemon after an upgrade. Legacy five-key files written
  before v0.7.5 still read cleanly and report version `unknown`.
- **Gone on a clean stop**, by the process that wrote it.
- **A stale file blocks nothing.** A server that was killed leaves the
  file behind; it is believed only when its `listen` is one of the two
  loopbacks, its `pid` is alive and its port answers on that address.
  Anything else is ignored, and the next `serve` rewrites it.

## `service.json`

`<root>/service.json` remembers when you chose not to run the background
service on this computer:

```json
{"background":"declined","at":"2026-12-12T10:00:00Z"}
```

It is written atomically when you answer no to the background service
question in `engramma setup`, `engramma app`, or `engramma self update`, or
when `engramma service uninstall` removes an installed service. Installing
the service (`engramma service install`, `engramma setup`, or answering yes
to the offer) removes the file. A missing, unreadable, corrupt, or
unrecognized file counts as "no choice yet" and never fails a command.
`service.json` lives in the data root outside `cells/`: it is a preference
of this computer, not part of the memory, and is never included in exports
or in sync between devices.

## `engramma app` and `POST /mint`

```console
$ engramma app [--port N] [--no-open]
app: http://127.0.0.1:43110/enter?token=<64 hex characters>
```

`app` reuses the server that runs — `serve.json` names it — or starts
one. If a background user service (`engramma service`) is installed for
this root:

- when the service is stopped (no live `serve.json`), `app` starts it and
  waits up to 5 s for `serve.json` instead of starting a foreground
  `serve` of its own;
- when `serve.json` is live for the service but its `version` differs from
  the binary on disk (or is absent, as in a pre-v0.7.5 file), `app`
  restarts the service (`stop` + `start`) first.

Otherwise — when no background service is installed and no server is
running — `app` offers to install the background service on an interactive
terminal (unless previously declined in `<root>/service.json`, or running
as root, in `CI`, or inside a container). If you accept, it installs and
starts the service and returns to the prompt; otherwise it prints one line
on stderr explaining that closing the terminal stops the app and starts a
foreground server in its own process. To reuse a running server (whether
background service or foreground `serve`), it asks **that address and no
other** for a fresh way in:

```http
POST /mint
Authorization: Bearer <the mint_secret of serve.json>
```

`200 { "url": "<entry URL, good once>" }`, or `401` for any other
bearer. No session and no CSRF token are involved: nothing here is a
cookie, and a browser attaches no bearer of its own. `app` takes the
answer only when it is a `200` whose url is an entry token written on
that very address.

**The interface of the app is inside the binary.** It is built from
`app/` first (`npm run build` in that folder; the release does it before
the Rust build) and `build.rs` bakes `app/dist/` into `engramma`. The
server answers it at every route outside the API, behind the session:
[the app](#the-app), below.

A binary built **without** the interface (`cargo build` with no
`app/dist/`) carries none: `app` opens no browser — `--no-open` changes
nothing — and says on stderr where the API is:

```
this build has no app interface: the API is at http://127.0.0.1:43110/api/v1
```

## The app

The interface of the app: **eleven sections** — Home, Search (with its map
and grouped document passages), Documents (with the PDF viewer), Queue, Notes,
Decisions, Assistants, Grants, Devices, Settings and Updates — in English and
in Italian, light and dark. It speaks to this API and to nothing else. Its
sources are in `app/` (Svelte 5, Vite, TypeScript); how it is built, how
to develop it and the rules its code keeps are in
[`app/README.md`](../app/README.md).

**Open it with `engramma app`.** The command reuses a running server on
the same root — or starts the installed background service (restarting it
first if its `serve.json` version does not match the binary on disk), or
starts a foreground server of its own when no service is installed — prints
the way in and opens the browser at it: the token is spent, the cookie is
set, the Home is there. When the background service is installed, `app`
exits `0` once the browser opens without holding a terminal open.
`engramma app --no-open` is the second way in: the address is printed and
nothing is opened, to paste into another browser of this computer (the
server is on the loopback: no other computer reaches it). While the server
runs, every `engramma app` is one more way in — a second tab, another
browser.

**A session lives as long as the server.** Nothing times it out. It ends
when the server ends — Ctrl-C on `engramma app`, a stop of `serve`, the
computer turned off — and a tab left open says so at its next request:
*The session has expired*, with the command to run. `engramma app` again
prints a fresh way in and opens it.

**What the server answers outside the API.** `GET` and `HEAD` only, and
the person first: without the session, each of the four below is the
`401` of the gate — the index, a file of the build and a file that is not
there alike — so a stranger learns nothing of the interface. In session:

| The path asks for | The answer | `Cache-Control` |
|---|---|---|
| a route of the app — `/`, `/search`, `/documents`, `/documents/<id>`, `/queue`, `/notes`, `/notes/<id>`, `/decisions`, `/assistants`, `/grants`, `/devices`, `/settings`, `/updates` | the index, `text/html`: the page's own router reads the address, so a bookmark and a reload land on the page | `no-store` |
| a file of the build at its root, by its own name — `/index.html`, `/favicon.svg` | the file, with the MIME type of its extension (`text/html`, `image/svg+xml`) | `no-store` |
| a hashed file of the build — `/assets/index-<hash>.js`, `/assets/index-<hash>.css` | the file, with the MIME type of its extension | `public, max-age=31536000, immutable` |
| anything else — `/favicon.ico`, `/assets/nope.js` | `404 NOT_FOUND`, `no such route`, in the one shape | nothing travels |

A route never has a dot in its last stretch: `/notes/01ABC` is the page
of a note, `/notes/01ABC.js` is a file that is not there. A hashed file
is kept for good because its name changes with its content; the index
never is — by a route or by its own name —, because a new build is a new
page. Another method on a route of the app is `405`. **The build carries
its icon**, `/favicon.svg`: the mark of the design, from `app/public/`,
which the page declares (`<link rel="icon" type="image/svg+xml">`). A
browser reads the declaration: the Chrome of this machine asks for that
file — and for nothing else at the first open —, answered `200` as
`image/svg+xml` behind the session like the page, and the console of the
first open is empty. A browser that asked for `/favicon.ico` by its own
would get the `404` of the last row: no build writes that file.

**The app page CSP** also applies to ordinary API responses.

```
default-src 'none'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'; script-src 'self'; img-src 'self' data:; connect-src 'self'
```

No `unsafe-inline`, no `unsafe-eval`, no external resource — and no
`font-src`: a font falls back on `default-src 'none'`, so the page uses
the system's. The interface is built to fit it: one external script, one
external stylesheet, no inline script, no `<style>`, no `style=`
attribute, and the text of a note enters the page as text, never as
markup. A test of the binary holds the built page to it
(`crates/engramma-cli/tests/app_ui.rs`).

Only the optional, hash-verified OCR worker response permits
`script-src 'wasm-unsafe-eval'`. Its `default-src 'none'` blocks network
connections. The app passes a raster and verified local language bytes to
the worker by transfer. Original downloads keep their sandbox.

**What the first version has, and what it has not.** The Home shows the
memory from far — the map by type and by tag —, the first proposals that
wait, the memory in brief and the card of an update. The Search answers a
question, on a day, and walks the graph around an entity; the list beside
the map is the way to the notes. The Queue decides — accept, reject, edit
and accept —; the Notes filter, and show the story of a note with the way
to bring a version back; the Decisions cancel one decision, or many after
a preview. The Assistants only show what `connect --status` reads. The
Grants show the requests that wait and the concessions, and approve, deny,
restrict and revoke. The Devices show the devices of the root and how the
cell stands in the sync. The Settings change the policy — signed
`user@app` —, the language and the theme, and read the reviewers and the
models. The Updates show the changelog of the version installed and the
release that is out. **What it has not stays with the CLI.** Connecting
and disconnecting an assistant (`engramma connect`,
`engramma disconnect <client>`) and downloading and choosing the
embedding model (`engramma model pull <id>`, `engramma model use <id>`):
the Assistants and the Settings only read, and show the command to run.
Creating and dropping a cell (`engramma cell`) has no page either. Sharing a
memory with other people is **not in this version** — `engramma vault` is a
Markdown view of the notes, and `engramma sync` is between the devices of one
person. Documents are served in the **Documents** section (list, drag-and-drop
or URL upload, PDF viewer with self-hosted `pdfjs-dist` worker and bounding-box
overlays, download link for Office/HTML, Forget with preview and optional on-demand OCR). Fact extraction is pending.

**Settings → Local OCR** checks this server and the current browser on request.
System Fast uses installed Tesseract, pdftoppm and matching Fast ita+eng data.
Set `ENGRAMMA_NO_SYSTEM_OCR=1` to exclude system programs. Browser Fast uses
PDF.js and a local WebAssembly SIMD worker with Web Locks. Only an explicit
install or repair asks jsDelivr and GitHub for fixed component files. No
document data travels with those requests. Installation is scoped to
`<root>/ocr-fast-v1`, independent of the embedding model directory. Removing
the active package turns recognition off. Removing the other package preserves the selection.
Optional Latin uses system pdftoppm and a separate Rust CPU process per page.
Only installation or repair contacts ModelScope for two fixed PP-OCRv5 ONNX files
(12.1 MiB, SHA-256 verified). The files share the same directory as browser Fast
and are never served to the browser. See [Latin](report/ocr-latin.md). Package changes never modify
documents or passages. See [measurements and limitations](report/ocr-components.md).

SLANet_plus is a separate optional structure model for Latin selections. Only explicit
installation or repair contacts Hugging Face for the pinned 7.42 MiB ONNX file.
Verification and removal work offline. Neither action nor installation changes
the OCR engine. A previously copied `ocr-fast-v1/sla.onnx` is managed at the same
path, including removal. See [structure settings and review](report/ocr-plus.md).

In the document viewer, Recognize selection checks local components
with the verify action before previewing the user-drawn region. With
Latin active and ready it requests slanet if verified, otherwise lines.
Other readers request text only. The server still enforces the active
reader and component checks. No implicit download or preference change.
Advanced options expose the manual requests. Confirm and save submits
only the reviewed draft. Highlighted initial letters indicate possible
lowercase L versus uppercase i confusion, not numeric confidence.

For Latin table requests, line grouping also checks for stacked words.
If Plus cannot assign the text or predicts an empty spanning heading,
the worker first checks closed borders, then looks for complete aligned
text rows of the predicted width. Wrapped lines inside a ruled cell become
one space-separated value. Check the proposed associations before saving.
The app keeps grid and plain text edits separate while reviewing and sends
only the selected draft on acceptance. See [examples and limits](report/ocr-multiline.md).

If Plus predicts a single column throughout or only in the first row,
repeated pairs can support a `sparse` draft. With one fewer predicted row
or a vertical span that splits a physical pair, recovery also requires at
least three data rows with a consistent integer column and alphabetic labels.
Plain text stays selected. Closed two-column grids with vertical spans take
precedence over model geometry. Without a closed grid, runs of multiword
phrases without numbers can suppress a two-column suggestion. The worker
keeps the selection and runs OCR once. See [margin checks](report/ocr-margins.md)
and [vertical spans](report/ocr-vertical.md).

An optional `aligned_grid` in a Plus preview indicates disagreement
between a two-column `slanet` grid and physical Latin rows. With source
`aligned`, it can also flag a single offset pair in a Latin grid.
Only label the primary grid SLANet_plus if its source is `slanet`.
Keep the original `grid`, both header counts and all edits independent.
This alternative comes with `column_text`. Show the conflict, start with
`text`, and submit only the chosen reading in `text`. PUT rejects a
non-null `aligned_grid`. See [conflicts](report/ocr-conflicts.md).

An open two-column layout with three or more complete pairs anywhere
can also suggest rows with blank slots, even on the first line. Normally each
gap must fall within 20% of the initial pitch. With a leading blank,
three consecutive pairs can establish the pitch instead. Only partial
lines may follow shorter gaps, down to 30% of that pitch. If a single
pair looks staggered after grouping, compare the separate and paired
readings as described in [short gaps](report/ocr-short.md).
If deskewing separates two overlapping fragments in opposite columns
after a leading blank, the reader can offer separate rows when the same
pitch checks pass in the detector frame. Three complete pairs must
follow. See [offsets](report/ocr-offsets.md).
For a single pair of stacked fragments in the same column opposite a
partial header, the internal break can be shorter than 30%. The boxes
must overlap horizontally and occupy distinct detector levels. Three
or more complete rows must follow, with all outer gaps within 20% of
their pitch. Offer separate rows for explicit review. See
[stacked fragments](report/ocr-stacked.md).
For three fragments, both internal breaks can be short. Require a
common horizontal overlap, distinct consecutive detector levels and a
column of integers or consistently formatted euro amounts opposite
labels containing letters in every following pair. The euro option
requires a Euro, EUR or € heading and two decimal digits. The decimal
mark and position of any attached € must agree across the column.
Grouping is optional in blocks of three using the opposite separator.
Check short dates and codes manually. The initial text stays selected
and the draft preserves the recognized strings. See [prices](report/ocr-prices.md).
At least one internal gap must be below 30% for this exception.
Both must be positive and at most 120%. Review either boundary
independently. See [three labels](report/ocr-triples.md).
When the page pitch fails for stacked fragments, retry in detector
coordinates only if the vertical offset decreases within every complete
pair. Recompute the reference pitch and all gaps together. This does
not rotate the selection or the citation. See [tilted rows](report/ocr-angles.md).
Skip this recovery for a clipped
frame. If Plus abstains, the proposal is returned as `grid` with source
`aligned`. If it disagrees with a two-column model grid, keep both.
An empty string marks an unassigned slot. A missing value and a wrapped
label can look identical. In the reader, eligible partial rows start
separate. A run can include the preceding complete pair unless it is
the first row. Within a run, join all or toggle individual boundaries.
Edits belong to the exact interval as for sparse groups. Exclude grids
with spans or embedded line breaks from these controls.
See [blank slots](report/ocr-blanks.md) and [runs](report/ocr-partial.md).

A Plus preview can include `column_text` with or without a grid. This
alternative reads down the left column, inserts a blank line and reads
down the right. When present, keep `text` selected initially. A clear
gutter and complete aligned pairs can restore a descriptive grid as
an explicit option even for phrases without numbers. Keep the drafts
independent. PUT takes the selected content in `text` and rejects a
non-null `column_text`. See [column readings](report/ocr-columns.md).

A table preview may include `open_border: true` even without a grid.
Several rules reach an open edge of the selected raster. Suggest checking
the border and optionally adjusting the selection manually. This flag
does not change the region and must be omitted from PUT.
See [examples and limitations](report/ocr-borders.md).

A table preview with a grid includes `grid_source`. The values are `lines`
(closed borders), `slanet` (model assignment), `aligned` (aligned
columns) and `sparse` (line spacing). For `sparse`, each proposed row is a group.
Split each cell on newlines, preserving intermediate empty strings. Align
the parts by line index, padding shorter columns at the end with empty
parts. Users can start a row at any internal line boundary. For each
contiguous run, join nonempty parts within each column with spaces.
Preserve empty columns. Key edits by group and exact range of source
lines, independent of the displayed row number.
The app starts with plain text selected. It retains separate edits for
each interpretation until review ends. Omit both `grid` and `grid_source`
from PUT. Only submit reviewed text. See the
[examples and limitations](report/ocr-boundaries.md).

## The routes, and who each is for

Under `/api/v1`, every operation carries a **class**, the tag of the
operation in the document:

- **`person`** — only the person writes: deciding, restoring, cancelling
  decisions, the concessions and their requests, the policy. No tool ever
  calls these. Signed `user@app`: the decision, the restore, the single
  revert, the policy; by the device: the four acts of the grants;
  `user@bulk-revert`: the bulk revert.
- **`person-or-tool`** — a read. Today it sits behind the person's
  session like everything else; **from v0.7.1-b the tools share these
  routes**, each request signed with the key of its own grant (RFC
  9421). The class of the tools arrives with v0.7.1-b: until then, a
  request without the person's session is `401`.

| Method | Path | Class | What it answers |
|---|---|---|---|
| GET | `/enter?token=…` | — | the way in, once: `303`, the cookie |
| POST | `/mint` | — | a fresh entry, for the bearer of `serve.json` |
| GET | `/api/v1/session` | person-or-tool | the CSRF token of the session, and `actor` |
| GET | `/api/v1/capabilities` | person-or-tool | the version, the sections of the app, the device, the cell served |
| GET | `/api/v1/openapi.json` | person-or-tool | the OpenAPI 3.1 document of this API |
| GET | `/api/v1/cells/{cell}/overview?since=` | person-or-tool | the numbers of the home, by day from `since` |
| GET | `/api/v1/cells/{cell}/islands?limit=` | person-or-tool | the groups the living notes form, and their bridges |
| GET | `/api/v1/cells/{cell}/proposals` | person-or-tool | the queue: what waits for a decision |
| GET | `/api/v1/cells/{cell}/notes?q&tag&type&actor&since&until&limit&cursor` | person-or-tool | a page of the notes, and the cursor of the next |
| POST | `/api/v1/cells/{cell}/notes` | **person** | save a personal note (`{"body":"…","title":"…"}`, title optional) in the active memory; the server sets author, source, status and dates |
| GET | `/api/v1/cells/{cell}/notes/{id}` | person-or-tool | a note by its id, with the versions before, and the note that corrected it (`superseded_by`) |
| POST | `/api/v1/cells/{cell}/notes/{id}/restore` | **person** | a previous version becomes the note again (`{version}`) |
| GET | `/api/v1/cells/{cell}/search?q&at&limit` | person-or-tool | the notes (and, when searching the primary memory cell, passages merged across every documents cell in the root) that answer a text, with `kind`, `cell`, `cite` and `citation` on passages |
| GET | `/api/v1/cells/{cell}/neighbors?entity&depth` | person-or-tool | the walk around an entity, one to three steps out — each step says where it starts and which note declares it |
| GET | `/api/v1/cells/{cell}/timeline?entity` | person-or-tool | the notes about an entity, in the order of their validity |
| GET | `/api/v1/cells/{cell}/tags?prefix` | person-or-tool | the tags with the notes that carry them |
| POST | `/api/v1/cells/{cell}/proposals/{id}/decision` | **person** | decide a proposal: `accept`, `edit` (with a `text`) or `reject` |
| GET | `/api/v1/cells/{cell}/decisions?since&until&actor` | person-or-tool | the registry of the decisions — each says whether it still stands, and which operation cancelled it |
| POST | `/api/v1/cells/{cell}/decisions/revert` | **person** | many decisions at once, or the preview (`dry_run`) |
| POST | `/api/v1/cells/{cell}/decisions/{op}/revert` | **person** | one decision cancelled — the proposal returns to the queue |
| GET | `/api/v1/grants` | person-or-tool | the concessions with their expiry, the open requests, the tools |
| POST | `/api/v1/grants/{id}/restrict` | **person** | narrow a concession — never wider |
| POST | `/api/v1/grants/{id}/revoke` | **person** | end a concession |
| POST | `/api/v1/asks/{id}/approve` | **person** | grant exactly what a request asked |
| POST | `/api/v1/asks/{id}/deny` | **person** | say no to a request |
| GET | `/api/v1/devices` | person-or-tool | the devices of the root, and how the served cell stands in the sync |
| GET | `/api/v1/assistants` | person-or-tool | the assistants on this computer, as `connect --status` reads them — and which of their entries point at the root served |
| POST | `/api/v1/assistants/link` | **person** | review a local connection with `{"client":"…","disconnect":false}`, then confirm by sending the returned `review`. With `disconnect: true` it also revokes the assistant's permissions |
| GET | `/api/v1/cells/{cell}/policy` | person-or-tool | the policy of the cell, as `policy show --json` |
| PUT | `/api/v1/cells/{cell}/policy` | **person** | change the policy of the cell, a field at a time |
| GET | `/api/v1/reviewers` | person-or-tool | the reviewers by name and kind — nothing else of them |
| GET | `/api/v1/models` | person-or-tool | the embedding models and the state the cell gives each, as `model list --json` |
| POST | `/api/v1/models/pull` | **person** | download a pinned built-in model (`{"id":"…"}`) and verify its files, without selecting it |
| POST | `/api/v1/models/use` | **person** | select a verified local model for the archive (`{"id":"…"}`) and schedule indexing |
| GET | `/api/v1/indexing` | **person** | the selected local model and how much of each served cell search can find |
| POST | `/api/v1/verify` | **person** | check a cell's operation chain, text index and vectors (`{"cell":"…"}`), without repair |
| GET | `/api/v1/updates` | person-or-tool | what is installed, and the release that is out |
| POST | `/api/v1/transfer/export` | **person** | write the whole memory in one file (`{}`): every cell, and the originals of the documents |
| GET | `/api/v1/transfer/file` | **person** | download that file, once: it leaves the root's folder when the download ends |
| POST | `/api/v1/transfer/import` | **person** | read and check such a file (raw bytes), and say what it holds and where it would go; nothing changes |
| POST | `/api/v1/transfer/apply` | **person** | put the checked memory in its place (`{}`): only where there is none, or an empty one |
| GET | `/api/v1/cells/{cell}/documents` | **person** | all living documents in a documents cell, newest first |
| POST | `/api/v1/cells/{cell}/documents` | **person** | add a file (`application/octet-stream` + `X-Engramma-Filename`, up to 200 MiB) or a URL snapshot (`{"url":"…"}`); parses in the isolated reader child, writes atomically as `user@app`, and embeds in the background |
| GET | `/api/v1/cells/{cell}/documents/{id}` | **person** | a document with its passages in reading order and whether its blob is shared |
| PATCH | `/api/v1/cells/{cell}/documents/{id}` | **person** | rename a document's display title (`{"title":"…"}`) signed `user@app`, keeping `full_title` and the original blob intact and returning `{unchanged, document, note}` |
| PUT | `/api/v1/cells/{cell}/documents/{id}/page` | **person** | Send `{"page":1,"edits":[{"id":"<passage ULID>","original":"Previous text","body":"Corrected text"}]}` to correct a PDF page atomically. Returns the changed passages. Stale text, duplicate IDs and passages outside the page reject the whole request. Use individual correction for passages spanning multiple pages. |
| POST | `/api/v1/cells/{cell}/documents/{id}/reprocess` | **person** | Send `{}` to rebuild passages from the saved original, including offline web snapshots. Returns the updated document summary. Keeps the document ID, title and original. Changed passages get new IDs. Manual corrections and approved OCR block replacement. |
| POST | `/api/v1/ocr` | **person** | Send `{"action":"verify"}` for component and resource status. Use `installslanet` to install or repair, `removeslanet` to delete only sla.onnx. `slanet_managed` indicates a directory entry, `slanet` a verified model. Latin uses `installlatin` (install or repair and activate), `latin` (select installed models), `removelatin`. Check `latin_detector`, `latin_recognizer`, `latin_managed` and `poppler`. Other actions are `install` (download missing or damaged files and activate), `browser`, `native`, `disable` and `remove`. |
| GET | `/api/v1/ocr/assets/{file}` | **person** | When browser Fast is selected, serve the verified worker `core.js` or model `ita.traineddata` or `eng.traineddata`. No network fallback. |
| POST | `/api/v1/cells/{cell}/documents/{id}/ocr` | **person** | Send `{"page":1,"hash":"<original blob hash>"}` to preview one eligible PDF page with the selected engine. Add optional `"region":[x0,y0,x1,y1]` for an explicit rectangle on any PDF page. Coordinates run from 0 to 1 from the top left of the visible rotated page. Both dimensions must stay positive after rounding to four decimals. Returns `{page,hash,text}` and the rounded region when supplied, without indexing. Latin adds `latin:true`. For a region with Latin selected, optionally send `"table":"lines"` (ruled tables) or `"table":"slanet"` (separate verified local model). The optional `grid` is a rectangular string matrix. ← and ↑ denote slots covered from the left or above. Plus can also return optional `column_text` and `aligned_grid` for review. With browser Fast, `browser:true` and empty text indicate that the app must run the worker on the validated page before review. |
| PUT | `/api/v1/cells/{cell}/documents/{id}/ocr` | **person** | Send the reviewed `{page,hash,text}` to append page passages atomically. Echo `latin:true` for Latin drafts to label the source even after a preference change. The label is user-supplied. Returns the updated document summary. Echo the preview region for a selection. Omit `grid`, `aligned_grid`, `grid_source`, `column_text` and `open_border`. Send the reviewed table as pipe-delimited text with a separator after the chosen header rows. See [local structure and model setup](report/ocr-structure.md). Full pages and regions are separate. A second acceptance with the same page and identical rounded bounds (or two full pages) is rejected. Overlapping regions can duplicate text. See [table selection](report/ocr-selection.md). |
| GET | `/api/v1/cells/{cell}/documents/{id}/original` | **person** | the immutable original bytes with its canonical `Content-Type`, `Content-Security-Policy: sandbox` and `X-Content-Type-Options: nosniff` (`404 original not on this device` when absent locally) |
| DELETE | `/api/v1/cells/{cell}/documents/{id}` | **person** | purge the document and its passages, and collect the blob if unreferenced across every documents cell |
| PUT | `/api/v1/cells/{cell}/documents/{id}/passages/{pid}` | **person** | correct a passage's extracted text (`{"body":"…"}`) as a new version signed `user@app` with `x-corrected: true` (same id, anchor, section, and `part_of`), reindexing and scheduling background embedding, returning `{unchanged, passage, note}` |

Tools have no access to the **person** routes, document routes included. Every path
parameter `{cell}` addresses either the primary `--cell` or any `Documents`
cell of the root (any other name — including other memory cells — is `404`);
`POST /api/v1/cells/docs/documents` creates the default `docs` documents cell
automatically when absent, and is the only route with a 200 MiB body limit
(every other route keeps the 2 MiB default).

## What some answers hold

The document types every answer; this says, in words, what a few of them
hold that a table cannot.

**`GET /api/v1/cells/{cell}/neighbors`** — `steps`, one step of the walk
each:

| Field | What |
|---|---|
| `depth` | `1` for the entity's own neighbours, `2` one step further, `3` the last |
| `entity` | the entity the step reaches |
| `from` | the entity the step starts from, in the namespace of `entity` (a note's is `note:<id>`): the entity asked for at the first depth — named as the graph names it, the display name, where the case of the query's may differ —, an entity the depth before reached at the next ones |
| `rel`, `direction` | the relation, and `->` or `<-` from the walk's point of view |
| `note_id` | the note that declares the edge; `null` for a manual edge |
| `title` | the title of that note; `null` when there is no note, when it has no title, or when it is gone |
| `valid_from`, `valid_to` | the validity of the edge |

An edge is drawn from `from` to `entity` at any depth, and a node the
page knows no note of is named by `title`.

**`GET /api/v1/cells/{cell}/decisions`** — each decision holds `op_id`,
`proposal`, `target`, `decision`, `actor`, `decided_at`, `reason`,
`review` and `state`, `reverted_by`: the operation that cancelled it,
`null` while it stands, and `title`: the name of the note decided — its
title, else the first line of its text —, `null` when the note is no
longer there.

**The typed shapes.** What the document typed as a bare object is a row
now, the same struct the CLI prints its JSON through:

- `GET /api/v1/devices`: `devices` is a list of `{ name, device,
  transport }`, as `devices list --json`; `sync` is `{ cell, head,
  frontier, pending, epoch, unsent, waiting }` — the row `sync status
  --json` gives for the cell served — or `null` when the cell is not
  shared.
- `GET /api/v1/cells/{cell}/policy` and `PUT
  /api/v1/cells/{cell}/policy`: `policy` is the six fields of the policy
  — `write` (`off`, `propose`, `confirm` or `auto`), `reviewer`,
  `min_confidence`, `kinds`, `allow_supersede` (`none`, `inferred` or
  `any`), `max_auto_per_hour` — each optional and nullable. The GET
  answers the engine's reading: all six are there, and `reviewer` is
  `null` when there is none. The PUT takes the same six in its body, each
  optional, and `null` takes the field away; it answers the document as
  it stands — the fields it holds, and only those, as `policy set --json`
  prints them. An unknown field and an empty body are still `400`, with
  the CLI's own words.
- `GET /api/v1/models`: `models` is a list of `{ id, model_id, dim,
  max_tokens, bytes, downloaded, state }`, as `model list --json`.
- `GET /api/v1/grants`: `grants` is the concessions by id — `{ id,
  subject, actor, cell, actions, in_force, tracts, answers, note }`, each
  tract `{ from, until, actions, cells }`, where `cells` is `*` for every
  cell, a cell's name for one, or `{ "except": [...] }` for every cell
  but these; `queue` is the open requests — `{ id, subject, cell,
  actions, until, note, at, closed }`, `closed` being `null` while one
  waits; `tools` is the tools linked — `{ id, label, actor, source,
  client, oauth_grant }`. As `grants list --json`, `grants queue --json`
  and `grants tools --json` print them. A subject and an action are the
  registry's own words, strings: `tool:<id>`, `host:*` or a label;
  `read`, `propose`, `write`, `delete`.

What stays any JSON, because it is free by nature: the `entry` of an
assistant (whatever the client's file holds), and the `review` of a
proposal and of a decision.

**`GET /api/v1/assistants`** says which entries point at the root served.
A client that holds an entry carries `root`: `served` when the entry
points at the root this server serves, `another` when it points
elsewhere. An entry points at the root its `--root` names, else at the
default one — so, on a computer whose entries all name another memory,
the app counts none of them as connected to this one.
`connect --status --json` never carries `root`: the terminal knows its
own root.

## The memory in one file

Settings → "Move the memory" exports the whole memory in one
`.engramma` file and imports it in a new Engramma, on this computer or on
another one.

- **In the file:** every cell of the root as it stands — notes, versions, the
  queue, the decisions, the policy, the vectors — and the originals of the
  documents. It is a zip: `cells/`, `blobs/` and `engramma-memory.json`, the
  list with the length and the BLAKE3 digest of every part.
- **Not in the file:** the key of the device, the permissions of the
  assistants and their launch keys, the shared devices, the configuration,
  the authorised folders, the folders of the Markdown views. On the new
  computer the assistants are connected again. The name of the assistant that
  wrote a note stays with the note, as its author.
- **What was written keeps its effect.** A memory accepted or refused on the
  old computer is so on the new one, whatever an assistant with the same name
  may do there. The permissions of the new Engramma speak of what is written
  from the import on.
- **It is not encrypted.** Whoever has the file reads the memory. Import only
  files you made.
- **An import never mixes two memories.** Each cell is created, or takes the
  place of one nobody has written in. If one of them holds something else,
  nothing is imported.
- **It is a copy, not a sync.** The two memories go on separately from there.
  A shared cell arrives as a local copy. An imported memory cannot be shared
  with other devices yet: they would judge its old operations by the new
  permissions. For two computers in use together, share the memory from the
  computer where it was born: see [sync.md](sync.md).
- **Room.** While a transfer runs its files are in `<root>/transfer/`: keep
  free about twice the size of the memory. What an interrupted one leaves
  there goes away when the server starts again.

## The policy changes from a human surface only

`PUT /api/v1/cells/{cell}/policy` is the one way the policy changes from
the app. Each field of the body goes on top of the document, as
`engramma policy set` does; `null` takes a field away. The operation is
written on the cell, signed `user@app`. The policy is never changed
from MCP, never from a tool, never from a remote page (DESIGN § 8.5).

## Vectors

When `<root>/config.json` configures an embedder that matches the cell's
target model, `serve` computes note vectors **in the background**:

- **After every write** that makes a note live or changes its text —
  accepting or editing a proposal (`POST …/proposals/{id}/decision`),
  reverting decisions when notes come back (`POST …/decisions/{op}/revert`
  and `POST …/decisions/revert` without `dry_run`), and restoring an
  earlier version (`POST …/notes/{id}/restore`). Rejecting a proposal
  starts nothing.
- **On startup**, once the port is open and `serve.json` is written, if
  the cell still has living notes without a vector for its target model
  (catching up notes accepted by earlier versions). When no note is
  pending, the model is not loaded.

The HTTP response never waits for embedding or for model loading. The
embedder is loaded lazily on the first pass that actually has work to do,
off the async runtime, and at most one pass runs at a time — concurrent
writes fold into a single follow-up pass. After 60 seconds with no new
writes, `serve` drops the embedder and reloads it in the background on the
next write:

- **On macOS**, the binary uses `mimalloc` and collects freed pages after
  dropping the model (`mi_collect(true)`). `mimalloc` decommits them with
  `MADV_FREE_REUSABLE`, so the process's physical footprint and dirty
  memory return to the OS right away (from ~923 MiB back to ~17 MiB on
  the 97M model; XNU may keep those clean reusable pages counted in `ps`
  RSS until another process needs physical RAM, reclaiming them without
  paging).
- **On Linux**, the binary uses the system allocator (glibc), which
  returns the freed model pages to the OS when the weights are dropped.

An embedding error never fails a write: `serve` logs one line to stderr
(never the text of a note) and the note waits for `engramma embed`.

## The limits of this phase

- **One cell per server.** `serve` opens the one cell `--cell` names;
  any other name in a path is `404`, `no such cell`. A stranger hears of
  no cell at all.
- **No signature of the tools yet.** The requests of the tools (RFC
  9421) arrive with v0.7.1-b. Today every request without the person's
  session is `401`, the `person-or-tool` reads included.
- **One service per root, on `default`.** `engramma service` runs one
  background `serve --service` per data root on the `default` cell (see
  *Start it* and [cli.md](cli.md#v075-service)).
- **The search of the present does not list a faded fact.** A
  superseded note is not among the hits of `search` now: it is read by
  id (`GET …/notes/{id}`, marked by its `status`), or found again with
  `at`. The note read by id carries the link to the one that corrected
  it — `superseded_by`, the engine's `Cell::superseded_by(id)`: the
  newest living correction when more than one stands, and `null` when
  the note that did is no longer a living one — quarantined or deleted.
- **The bulk revert is signed `user@bulk-revert`.** For real,
  `POST …/decisions/revert` undoes many decisions in one operation and
  the engine fixes that actor; the single revert, `POST
  …/decisions/{op}/revert`, is signed `user@app`, as the decision and
  the restore are. With `dry_run` nothing moves, and the report says
  what would happen.
- **The acts of the grants carry no actor today.** A restriction, a
  revocation, a grant and a denial are signed by the **device** (`by`
  in the answer): the terminal or the app is only where the person
  asked. The phase of the grants per actor will record who acts —
  `actor` inside the signed bytes.
- **`GET …/notes` reads the notes one by one.** The engine has no bulk
  listing: the route walks the ids and reads each note until the page
  is full and one more passes the filters. Linear in the notes of the
  cell when few pass the filters; fine for a personal memory, and worth
  an engine read the day it is not.
