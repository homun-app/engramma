# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

### Added

- Settings → "Move the memory" exports the whole memory in one file — notes,
  history, decisions and original documents — to keep on an external disk or
  to take to another computer, and imports it in a new, empty Engramma. No
  terminal is needed. Every part is checked before anything changes, and a
  memory that holds something is never written over. The file is not
  encrypted, and the permissions of the assistants stay behind: see
  [docs/serve.md](docs/serve.md).

## [0.8.0-beta.9] - 2026-12-28

**After the update, once:** run `engramma connect` again for the assistants
already connected, and restart each of them one last time. Until then they
work as before, within the memories of their old entry. From then on a
permission given or taken back holds from the next call. In the app, "Fix
launch" does the same for one assistant: it appears when you give it a
memory its old entry does not reach.

### Added

- A memory you give an assistant that is already connected is there at its
  next call, to read or to propose to, with no restart, as a revocation
  already was. `connect` writes the new `--follow-grants` in the entry. An
  entry of before, or one written by hand without it, stays within its
  `--cells`.
- The two Windows programs are signed, by the maintainer's Certum
  certificate for open source developers.

### Fixed

- A permission taken back while a confirmation form is open refuses its
  answer: the proposal waits in the queue for you.
- A change of the grants that cannot be read refuses every call until it
  can, not only the first one.
- On Windows, `self update` and `self uninstall` wait a moment for a program
  that another one, such as an antivirus, has open, instead of stopping.

### Known limits

- Taking a permission back stops the next readings. What the assistant has
  already read stays in that conversation.
- On Windows the text of scanned PDFs and pictures is not recognised yet:
  see [docs/windows.md](docs/windows.md).

sync-rules: 14

## [0.8.0-beta.8] - 2026-12-27

### Added

- Engramma for Windows x86_64 in the release: an archive with its two
  programs and a PowerShell installer. They are not signed yet. See
  [docs/windows.md](docs/windows.md).
- The native Windows build imports documents from an
  authorised folder: from an assistant (`local-source`, `memory_import`)
  and from the app. The permission is on that folder, not on its path. A
  link, a junction, a hidden file, a file with a second name and a file
  another program is writing are not taken.
- On Windows Engramma can stay on in the background: `engramma service
  install` starts it at every sign-in, with no administrator and no black
  window, and starts it again if it falls. `service status` says how it is,
  also when it was turned off in Windows's own settings, and `service
  uninstall` and `self uninstall` take it away.
- Over stdio a `memory_search` without `cell` over several memories finds
  by meaning too, as it did with one: until now it compared words alone.
  When the embedder does not answer, the search goes on by words and says
  so in `mode`.
- On Windows `self update` changes both programs, and puts the old ones
  back if one cannot be changed: the archive
  is downloaded, its sha256 compared and the new program started once
  before anything is touched, and the assistants may stay connected. `self
  uninstall` takes both programs away, and does not begin to delete a
  memory another program is using.

### Fixed

- `self uninstall` said the binary was removed also when it could not be: it
  now says why it stays, and keeps the install receipt.
- A real failure of the sync lock file, such as a lock the filesystem
  refuses, is no longer reported as `SYNC_BUSY`: only a lock held by
  another service on the same root is "busy".
- An interrupted permission write, for example a process killed while
  saving grants, no longer leaves `preflight` and `Engine.open` answering
  `ARCHIVE_BLOCKED` for good: SQLite undoes that write during preflight.
  Anything else uncertain still stops the archive.
- `device.key` and `oauth.db` are private to their owner from the first
  byte on macOS and Linux, and `oauth.db` is tightened at every open as
  `grants.db` is: until now both were created with the usual permissions
  and tightened right after, and an `oauth.db` left loose stayed so.
  `devices.db`, which holds the keys of the shared cells, had the usual
  permissions and is now tightened at every open as well.
- `connect` no longer waits for ever when a client's command ends and
  leaves something running that holds its output open. The document reader
  and the page recognition stop what their program left behind.
- `connect` gives new rights only for an entry it could read back. The
  comments of OpenCode's configuration are read past, so its entry is
  proven too; when the proof fails, the line gives the command to run.
- Reconnecting with fewer cells takes the rights on the others away also
  when the root is written as a relative path or reached through a link.
- `disconnect` says an entry is gone only when its file says so, and finds
  the entry and the hooks of a client already removed from the computer.
  `self uninstall` names the assistants it could not disconnect.
- `connect` follows `CLAUDE_CONFIG_DIR` and `CODEX_HOME`, as Claude Code
  and Codex do.
- When a client's command removes the old entry and then fails to add the
  new one, the old entry is put back.
- A Claude Code hook left under another matcher is written again.

### Known limits

- On Windows the text of scanned PDFs and pictures is not recognised yet:
  see [docs/windows.md](docs/windows.md).

sync-rules: 14

## [0.8.0-beta.7] - 2026-12-25

### Local app

- Show the results closest to the best match first when search uses the
  built-in Granite 97M model. A result also found by its text may be
  further away. The test only compares scores, so it treats every language
  the same and can show related content that does not hold the answer.
  Other candidates stay available under "Show other results".
- Keep search at hand, open numbered results from the graph and follow a
  citation to the saved passage or the full document. The complete graph
  and the activity summary remain available.
- Save a personal note or drop files and choose their documents cell.
  Creating a note requires the person session and uses the active memory.
- Group pending work, assistant access, cell and model status, and
  preferences under Management. Existing grant and review rules still apply.
- Download a pinned built-in model from Health after confirmation. Its
  files are verified before use. Select it to index the archive in the
  running app, new cells included.
- Show how much of each cell is indexed. With a local model selected, the
  app only returns notes that are up to date and documents whose passages
  are all ready, and says when a search is partial.
- Check a cell's integrity and vector coverage from Health, without repair.
- Limit an assistant's permissions to 24 hours or 7 days. The previous
  permissions do not resume at expiry.
- Connect an assistant to a cell separately from its permissions.
  Disconnecting revokes its permissions and removes the local connection.
- Say why a result was found and flag weak evidence. Reduce the graph's
  motion in Preferences.

### Assistants and command line

- Rank results from several cells by closeness in meaning when a local
  model is ready. Each cell's first result used to count as a perfect
  match, so unrelated cells could push the right note out of the list.
  The order within a single cell and text-only searches are unchanged.
- Tell assistants to look in memory before answering a question that may
  concern something the user saved, to search with the whole question
  instead of keywords, and to say when memory has no answer.

sync-rules: 14

## [0.8.0-beta.6] - 2026-12-22

### Local assistants

- Distinguish a connected client with no permissions from a running session
  with verified access. Show limitations per cell and when a restart is due.
- Select several assistants, review the profile and cells, then confirm one
  atomic permission change. Unselected cells keep their grants.
- Fix an existing local launch after a separate review in Assistants. Close
  the client, compare the cells and write mode, save, then restart and
  refresh. Engramma backs up the original next to the file. To undo, close
  the client and restore the backup after checking for later changes.
  The repair preserves permissions, policies, identity and other MCP
  servers. Proposals and direct edits require different launch modes.
  Import launches and ambiguous identities are excluded.

sync-rules: 14

## [0.8.0-beta.5] - 2026-12-21

### Documents and project sources

- Import UTF-8 TXT, Markdown and CSV with line or record references.
  Choose PDF only or all supported formats (including DOCX, XLSX, PPTX
  and HTML) for each new folder. Existing approvals stay PDF-only.
- Give paired tools the explicit `importdocs` profile for mixed sources.
  Reading saved documents and permission to import remain separate.
- Attach folders to project notes, browse and search across them, and
  reopen a matching passage. MCP can list documents without a keyword,
  distinguish folders by ID and optional alias, and search one folder
  or a project without exposing private paths.

- Preview and import direct files into an existing documents cell, once
  or on demand until unlinked. Preserve saved copies, provenance and
  version history when two folders diverge or a previous file returns.
- Mark locally observed versions in MCP passage results. Keep cell
  permissions separate from source approval.
- Distinguish locally tracked copies by stable document ID in MCP
  citations. Report linked folder counts separately from saved versions in
  search and get, without returning folder names or paths.
- Refuse a proposal to replace an external source before queuing it.
  Older pending proposals can still be rejected.

sync-rules: 14

## [0.8.0-beta.4] - 2026-12-18

### Embedded memory

- Check stopped archives before backup or opening. The Node host can
  distinguish a required offline upgrade from a blocked archive.
- Give trusted hosts an actor-bound reader for active notes. Apply grants
  before pagination and ranking and check again at result delivery.
  Existing administrative APIs remain privileged.
- Order Node permission cuts after acknowledged writes in the same
  millisecond on open cells. Keep support for stopped pre-grant cells
  without an existing device identity.
- Keep sync transport active while applying permission changes. Updated
  peers can continue comparing large archives when a second exchange
  still leaves differences. Older peers keep their two-round limit.

sync-rules: 14

## [0.8.0-beta.3] - 2026-12-18

### Guided memory upgrade

- After installing this version, run `engramma app` in a terminal.
  A stopped local v1 archive can be upgraded at its existing path with
  one confirmation. Engramma verifies a private backup before permanently
  retiring v1. Review permissions and configure connections and sync again.
- The same prompt applies to `engramma update` when run by this version.
  Scripts and check-only requests never approve a migration.
  See [offline requirements and recovery](docs/mcp.md).

sync-rules: 14

## [0.8.0-beta.2] - 2026-12-18

### Apple Silicon distribution

- Sign the Mac executable with Developer ID and the hardened runtime.
  Require Apple notarization before packaging the signed binary for download.
  The first launch may need internet access to retrieve the notarization ticket.
- Keep the existing archive format, installer and independent maintainer signature.
  The [offline migration requirements](docs/mcp.md) for v1 registries still apply.

sync-rules: 14

## [0.8.0-beta.1] - 2026-12-17

This candidate is for local testing. Stop clients and automatic restarts
before [migrating a v1 registry offline](docs/mcp.md). Keep versions
separate and review suspended permissions before reconnecting.

### Claude Code hooks

- Changing the archive, executable, cells or launch credential can leave
  a session hook pointing at the old memory. Connect now removes incompatible
  hooks before switching entries. Choose `--hooks` to enable the index again.
  Restart Claude Code to reload the settings.

### Local permission inspection (B1.7)

- Permissions now compares known saved entries with observed local stdio
  sessions and shows remaining actions per cell. Differences and shared
  identities open the comparison automatically. Refreshing spends no uses.
- The person-only grants response can include a local inspection. CLI
  output is unchanged. Older processes and unrecognised launchers may
  remain unobserved. See the [local guide](docs/mcp.md).

### Offline migration (B1.6)

- **Breaking for v1 grants registries.** New and recovered roots use v2.
  Stop clients and automatic restarts before using `migrate-archive` on
  a trusted active v1 root. Explicit retirement verifies the private
  backup and suspended destination first. The backup includes secrets.
  Existing client configurations are left untouched. See the
  [offline migration guide](docs/mcp.md).

### Local access and recovery (B1.5)

- **Breaking for existing stdio launchers.** Each agent needs a local
  credential. Review permissions and update entries through `connect` or
  `agent-key`. Anonymous and label-only launches no longer start.
  Unattended discovery requests permission. See [migration](docs/mcp.md).
- `recover-archive` restores a stopped backup into a new location with
  access suspended. Optional terminal review can grant selected reads.
  A manual rollback of all files can still restore older permissions.

### Added

- Single-use local search or lookup, separate grants for adding notes,
  updating notes and importing PDFs, and opt-in recoverable deletion and
  named memory cell creation. Local PDF intake now requires `importpdf`.

- Persistent local profile exceptions and a before/after permissions view.
  Dedicated stdio note writes with version checks and optional single-use
  add, edit or proposal permissions.

- Local permission profiles with per-cell exceptions, preview and review
  reminders. PDF indexing can cover future files or one attempt on a named file.

- Search across readable memory and document cells over stdio. An optional
  local test profile imports a PDF from an explicitly approved folder, tracks
  multiple origins, and keeps source access separate from document access.

- Recognize a selected table with one action using local components.
  Review the draft alongside the original and confirm before indexing.
  Manual recognition options remain available under Advanced options.
- Review three stacked labels above consistently formatted euro
  amounts in selected OCR tables. Keep the original decimal marks,
  digit grouping and currency symbols in the draft.
- Review three stacked labels with missing values in two-column OCR
  tables. Keep them separate or join either or both adjacent lines.
- Review stacked labels in tilted OCR tables when deskewing aligns
  every complete pair more closely. Joining the labels remains optional.
- Review two closely spaced labels in one OCR column when both values
  are missing. Keep separate rows or join them before saving.
- Review staggered OCR rows when deskewing separates two cells that
  overlap on the page. The reader keeps the initial text selected.
- Compare separate and paired readings for offset cells in open two-column
  OCR tables with a leading blank. Review short continuations independently.

- Review consecutive partial OCR rows together or one boundary at a time.
  Latin can now suggest a blank in the first row of a two-column table.

- Review missing values in open two-column OCR tables. Compare Latin
  rows with Plus, leave a slot blank or join a continuation explicitly.
  Switching back restores edits for each layout.

- When a two-column SLANet_plus proposal disagrees with complete Latin
  line pairs, review either grid with independent edits and header counts.
  The initial text stays selected until you choose a reading.

- Offer a separate column reading for suitable two-column Latin Plus
  selections. Keep the initial text selected and retain independent
  edits to text, columns and any candidate grid until confirmation.

- Suggest widening a table selection when several rules reach an open
  edge. Keep the selected region and citation under user control.
- Recover reviewable OCR pairs when Plus drops one row or splits an
  aligned value across a vertical span. Prefer closed two-column spans
  and suppress likely parallel prose. Text stays selected for spacing
  suggestions.
- Recover a reviewable two-column grid when selection margins cause
  SLANet_plus to miss a column. Keep plain text selected.
- Start a new row at any line inside a proposed OCR group. Corrections
  follow the same source lines when surrounding rows change.
- Choose which groups of closely spaced OCR lines to join in the same
  table. Review cells spanning three or more lines and switch between
  interpretations without losing edits elsewhere in the draft.

- Show how each OCR grid was built. When line spacing suggests a possible
  continuation in a borderless table, review joined and separate rows
  independently. Plain text stays selected until you choose the grid.

- Install, verify, repair or remove optional SLANet_plus in Local OCR settings
  without switching engines. Preview merged cells, review suggested header depth,
  remove an empty leading row and edit saved OCR grids through Edit page.
  Recover wrapped labels from closed cell borders and check aligned columns
  when Plus conflicts with the text or adds a blank spanning heading.
  Switch between editable text and grid drafts before accepting. Review
  possible lowercase L / uppercase i confusion in capitalized labels.

- Optional local table recognition for selected PDF regions with Latin. Choose
  ruled lines or a separately provisioned SLANet_plus model, review cells,
  spans and header rows, then search the accepted values with a region citation.

- Select a table on a PDF page, adjust its bounds and review its text
  with local Fast or Latin. Search results highlight the accepted region.
  Cell structure is not inferred.

- Choose optional PP-OCRv5 Latin in Local OCR settings. Install, verify,
  repair or remove its models separately from Fast. Recognize PDF scans
  offline on CPU with system pdftoppm and Rust, review drafts and search
  approved passages with page citations.

- Check local OCR components and system resources in Settings. Install,
  repair or remove optional browser Fast with Italian and English models,
  switch to system Fast or turn recognition off. Saved text stays searchable.

- Recognize scanned PDF pages on demand with locally installed Tesseract
  Fast and Poppler. Review, edit or discard each draft alongside the PDF.
  Search approved text with page citations while preserving native passages
  and manual corrections. The app still runs without OCR components.

- Compare SLANet_plus, Table Transformer and visual separators in the
  isolated OCR preview. Inspect merged cells, Heron detections and the
  effect of keeping the entire selected rectangle on synthetic pages.

- Compare automatic table localization with simulated explicit regions
  on mixed synthetic pages. Inspect citations and false positives in
  the isolated preview and try manual rectangles in a separate local lab.

- Compare OCR row alignment, visual separators and quantized Table Transformer
  in the isolated lab. Show structure, adjacency, headers, row assignments
  and false table detections alongside searchable citations. Check RTen
  and ONNX Runtime on identical tensors.

- Compare Rust DB geometry, principal axes and row alignment on frozen OCR
  maps in the isolated lab. Show numeric and table errors on individual
  pages, controlled timings and a local resource snapshot.

- Replay frozen OCR crops with a Rust perspective sampler and compare
  detector geometry, selective Tiny retries and memory budgets in the
  isolated document lab.

- Compare the Tiny detector with Latin recognition on isolated OCR copies.
  Add a separate validation set and replay table layout in Rust.

- Compare tract-onnx and ONNX Runtime with shared OCR crops in the isolated
  lab. Show a separate validation sample, silent numeric errors and exact
  table counts alongside links to cited passages.

- Compare Tesseract, PP-OCRv5 Latin and PP-OCRv6 on isolated offline
  lab copies, including resource use, table cells, silent errors and
  links to cited passages. Add a separate tract-onnx parity probe.

- Compare OCR across progressive resolution, blur, contrast and JPEG
  changes in the isolated lab, with separate validation samples,
  proposed decisions and page-specific citations.

- Compare four OCR retries on separate synthetic lab copies, with raw
  text, proposed decisions, costs and links to matching passages.

- Preview TSV page retention, review and abstention in the isolated OCR
  lab with text-free images and sparse scans. Keep all raw output available.

- Show arithmetic discrepancies, unreadable tables and low TSV word scores
  in the isolated OCR lab. Link to the indexed table and total and separate
  these checks from comparisons with known synthetic values.

- Extend the isolated OCR lab with a four-column receipt, simulated
  camera views, partial text overlap and checks for missing rows,
  quantities, prices, dates and exact text in cited passages.

- Compare direct Tesseract TSV with intermediate PDFs in the isolated OCR
  lab, including rotation, word boxes, table checks and passage links.

- Local macOS OCR evaluation script and an opt-in Documents comparison
  view for synthetic fixtures, with text, citations, timing and memory.

- Review possible scans in the PDF viewer. Jump to each candidate and see
  why OCR might help, including pages with just a digital footer. Reprocess
  earlier imports without manual corrections to get the assessment. This
  step does not run OCR.

### Changed

- Managed connections default to reading only the default cell. Proposals
  and hooks require opt-in. Disconnect revokes local grants before removal.
  HTTP embeddings require explicit loopback approval. OpenAI reviewers
  are disabled in this development build.

sync-rules: 14

## [0.7.7-beta.4] - 2026-12-15

### Added

- Reprocess text-based invoices to detect aligned item tables with Italian
  or English headers. Review the extracted rows next to the original PDF.
- Use **Edit page** to correct text and table cells together. **Save page**
  updates search and retains passage history. Passages spanning multiple
  pages remain available through individual correction.
- Invoice extraction handles centred labels, bilingual column headings,
  numbered products and stacked billing-period headers. Review the extracted
  amounts against the PDF before using them.

sync-rules: 14

## [0.7.7-beta.3] - 2026-12-15

### Added

- Choose **Reprocess** in Documents to rebuild the search index from a saved
  original, including offline web snapshots. The document keeps its ID and
  title. Links to replaced passages can change. Manual corrections block
  reprocessing to protect your edits.
- Preview detected PDF fields beside the original, filter them, and switch to
  Edit to correct individual passages. Drag to pan above 100% zoom.

### Fixed

- PDF text extraction now respects clipped cells and indexes detected labels
  with their values separately. Reprocess existing PDFs to apply the fix.

sync-rules: 14

## [0.7.7-beta.2] - 2026-12-15

### Changed

- Search notes and documents directly from Memory, or filter the passages of
  one open document. Saved web pages have a reading view and numbered passages.
- Document searches skip graph expansion by default to avoid unrelated passages
  from the same file. Memory still uses one hop. Explicit CLI and MCP hop
  settings continue to apply.
- New imports keep aligned labels and numeric values together in compact PDF
  forms and preserve more word boundaries on web pages. Existing documents
  and manual corrections remain unchanged.

sync-rules: 14

## [0.7.7-beta.1] - 2026-12-14

For the beta developers — **your documents, cited page by page**: PDF,
Word, PowerPoint, Excel and web pages become passages you can search next
to your memory, each with its page, section and box, opened on the
original in the app's new Documents section, and correctable without ever
touching the original. **The sync rules change (`sync/14`): update every
device together.** The MCP tools are those of 0.7.6-beta.1, with search
hits that now carry `kind`, `cite`, `citation` and `corrected`.

### Added

- **Your documents, cited page by page.** Add PDF, Word (`.docx`), PowerPoint
  (`.pptx`), Excel (`.xlsx`), and HTML files or web page snapshots via
  `engramma docs add` or by dragging them into the new **Documents** section of
  the app (`engramma app`). Originals are stored immutably by content hash in
  `<root>/blobs/`, parsed inside an isolated low-priority child process, and
  kept in dedicated `documents` cells (`docs` by default; `engramma cell create
  <name> --documents`) so they never clutter your memory graph.
- **Cited search across memory and documents.** `engramma search`, the app's
  Search, and MCP `memory_search` now search your documents cells alongside
  your memory, returning `kind: "passage"` results with `cite` and a readable
  `citation` (e.g. `Orion Contract.pdf, p. 4 — Cancellation`), plus adjacent
  passages in `memory_get`. `engramma connect` exposes existing documents cells
  to your assistants read-only.
- **PDF viewer with passage highlights in the app.** Clicking any citation chip
  in Search (where passages are grouped by document) opens `/documents/<id>` on
  the exact page with the passage's bounding box highlighted on a self-hosted
  PDF.js viewer, alongside the ordered passages and a previewed *Forget this
  document* flow.
- **Correct extracted passages and rename documents without touching originals.**
  Fix misread dates, names, or figures right inside the Document Viewer (keeping
  the original highlighted on the left) or via `engramma docs fix`, and rename
  document titles in place or via `engramma docs rename` (updating citations
  immediately). Every correction is a human-only new version of the same
  passage (`x-corrected: true`, same anchor and `part_of`), reindexed and
  re-embedded for search, with full version history and one-click restore
  reused from the note view. MCP search hits and `memory_get` expose
  `corrected: true|false` while keeping citations unchanged.

### Changed

- **The sync speaks `engramma/sync/14` (and `mailbox/14`)**: this release
  introduces document cells (`CellKind::Documents`) and the `document` and
  `passage` note types (passages keep only explicit `## Relations` edges and
  never create entities or `mentions` edges from body `[[links]]`). A peer
  still on `sync/13` does not understand these note types or cell kinds and
  is refused at the handshake before any operation moves — update every
  device together. At the first open for writing each cell re-derives once,
  as from 0.6.22.

### Fixed

- **Editing a note right after a search no longer corrupts the graph's
  counters.** Removing a note's edges counted each one twice, which could
  crash a debug build and skew the graph's degrees in a release build.
- **Downloaded pages and uploaded files are held in an unpredictable
  private temporary file** (mode 0600) instead of a fixed shared
  directory another local user could have created first.

sync-rules: 14

## [0.7.6-beta.1] - 2026-12-13

For the beta developers — **the background service for everyone, and the
app's notes found by meaning**: `engramma app` and `engramma self update`
now offer the background service to people who upgraded, and remember a
no. Notes written from the app get their vectors, a correction that only
adds a `[[link]]` is accepted, and on macOS the service gives the model's
memory back a minute after its last write. The data format, the sync rules
(`sync/13`), the MCP tools and the binding's API are those of
0.7.5-beta.1; the MCP server's instructions gain one line.

### Changed

- **The background service now reaches people who upgrade or installed the
  binary on its own.** If you open `engramma app` or update with
  `engramma self update` without the background service set up yet,
  Engramma now asks if you want to keep it running in the background so
  opening the app does not tie up a terminal window. Saying no — or
  removing the service later with `engramma service uninstall` — is
  remembered on this computer so you are not asked again, and
  `engramma service install` turns it back on whenever you want. Without a
  terminal, with `--json`, as root, in CI, or inside a container, nothing
  is installed on its own, and running `engramma app` in the terminal now
  tells you clearly that closing the terminal stops the app.
- **Assistants link what they remember.** The MCP server's instructions
  now ask assistants to name people, projects and places as `[[Name]]`,
  so their notes join the graph that `memory_timeline` and
  `memory_neighbors` read.

### Fixed

- Notes accepted in the app get their vector, so search finds them by meaning
  too; the app also catches up the notes accepted before, and on macOS the
  background service gives the model's memory back to the system a minute
  after its last write.
- **A correction that only adds a link is no longer refused.** Proposing a
  correction (`supersedes`) whose only change was a `[[link]]`, the case or
  the spacing was refused as a duplicate of the very note it corrects. It
  now reaches the queue; a correction identical to the note, or a twin of
  another note, is still refused.

sync-rules: 13

## [0.7.5-beta.1] - 2026-12-12

For the beta developers — **you decide in the chat, and the app is always
there**: a memory that `setup` or `connect` opens now asks you in the chat
before it keeps anything (`write: confirm`), where the assistant can ask;
one that can't leaves it in the Queue. `engramma service` keeps the app's
server running in the background — a LaunchAgent on macOS, a `systemd
--user` unit on Linux — so the app is one click away without a terminal
open, and `setup` offers it. The data format, the sync rules (`sync/13`),
the MCP tools and the binding's API are those of 0.7.4-beta.1.

### Added

- **The app links to the docs.** At the foot of the side bar, «Docs» opens
  the page of homun.app that explains the section in view — the
  assistants `connect`, the devices `sync`, the updates `install` — in the
  language in use, in a tab of its own (`noopener noreferrer`).
- **`engramma setup`: choose where to decide proposals and keep Engramma
  running in the background.** When `setup` opens a new or closed `default`
  cell, it now asks where to decide proposals (`In the chat` → `confirm`,
  `In the Queue` → `propose`, or `A reviewer` → `confirm` with the
  `engramma policy set` command; `--yes` picks `In the chat`). Cells that
  already have a policy skip the question and show `Decisions · <write>`.
  After the search model, `setup` offers to install the background user
  service (`Keep Engramma running in the background?`, default yes;
  reports `Background · not available here` when no service manager exists).
  The final summary lists each connected assistant according to the cell's
  write policy and ends with `Background: on|off`.
- **`engramma service`: run `serve` as a background user service.** New
  `engramma service install | uninstall | status` subcommands (with
  `--root` and `--json`) install a macOS launchd LaunchAgent
  (`~/Library/LaunchAgents/app.homun.engramma[.hash].plist`, logs in
  `~/Library/Logs/Engramma/serve.log`) or a Linux systemd user unit
  (`~/.config/systemd/user/app.homun.engramma[.hash].service`), and refuse
  cleanly on Linux/WSL systems without systemd. The service invokes the
  hidden `serve --service` flag, which never writes `/enter?token=…` entry
  URLs to logs and exits `0` when another `serve` already holds the root
  so neither launchd nor systemd loops. `serve.json` now records `version`
  (legacy five-key v0.7.4 files still read cleanly as `unknown`), and
  `service install` / `service status` detect when the root is held by a
  foreign `serve` (`held_by` in JSON) instead of claiming its pid.
- **Background service integration across `app`, `self update`, and `self
  uninstall`.** `engramma app` starts an installed stopped service (waiting
  up to 5 s) instead of launching a foreground `serve`, and restarts the
  service (`stop` + `start`) automatically when `serve.json` reports a
  different or missing version. `engramma self update` restarts an
  installed service after replacing the binary. `engramma self uninstall`
  includes the background service in its plan and outro, uninstalls it as
  the first act after any memory export (removing `~/Library/Logs/Engramma`
  on macOS while `service uninstall` leaves logs intact), and stops the
  service itself instead of refusing with «Stop the app first» when the
  service holds the root (a manually started `serve` still triggers the
  refusal).

### Changed

- **Chat confirmation (`write: confirm`) is the default for newly opened
  cells.** `engramma connect` and `engramma setup` now open new or closed
  cells with `write: confirm` instead of `write: propose`, so clients that
  support MCP elicitation ask directly in the chat and others fall back to
  the Queue. Existing policies (such as `propose`) are never changed.

### Fixed

- **The docs match the `--help` of 0.7.4-beta.1.** `docs/cli.md` gains the
  options it did not name (`add`/`import --no-embed`, `history --diff`,
  `cell drop --reason`, `proposals --state/--by`, `proposals accept --edit`,
  `proposals reject --reason`, `grants revoke/answer --note`), says that
  `vault sync` and `vault watch` want their folder, and describes the short
  installer of homun.app that ends in `engramma setup`. `docs/sync.md`
  spells `conflicts` and `conflicts resolve` as the binary takes them,
  `docs/mcp.md` gives `policy set` its `--cell`, `docs/windows.md` installs
  with the setup, and the README says how to uninstall and where the
  guided docs are. `engramma self --help` names uninstall too.

sync-rules: 13

## [0.7.4-beta.1] - 2026-12-11

For the beta developers — **a guided first run, and a clean way out**:
`engramma setup` takes you from the install to a working memory, with the
assistants connected and search by meaning on; `engramma self uninstall`
takes everything away, and deletes your memory only on an explicit,
informed choice. The short install on homun.app now ends in `setup`. The
data format, the sync rules (`sync/13`), the MCP tools and the binding's
API are those of 0.7.3-beta.1.

### Added

- **`engramma setup`: the first run, guided.** One command that takes you
  from the install to a working memory: it creates the data root (as
  `engramma init` does) and opens it to proposals, connects your assistants
  with the `connect` engine and its list, offers the two hooks of Claude
  Code, and downloads and selects the search model
  (`granite-embedding-97m-multilingual-r2`, pinned revision, sha256-verified)
  when the cell has none. Each step is complete in itself — interrupted, what
  is done stays, and a re-run says in one line what is in place. `--yes`
  takes the defaults, `--no-model` skips the model. The prompts and steps
  go through the `ui` module (the cliclack style of the `create-*`
  scaffolds), as `connect` now does too.
- **`engramma self uninstall`: a clean way out.** Every question first —
  the plan, the model, the memory — and nothing is touched until the last
  answer: Esc or Ctrl-C at any of them stops it all. With `--yes` no
  question. It refuses while the app or the
  sync holds the memory, disconnects every assistant (whatever root its
  entry points at) and takes the hooks away, removes the search model, asks
  about the memory — which `--yes` alone never deletes, and which on a yes
  is shown first (one line a cell: notes, proposals waiting, last write; the
  size; the other devices), offered an export that runs before any other
  act (into `~/engramma-export`, never over an earlier one), and guarded by
  typing `delete` — and, last, removes the binary and its receipt (without a
  receipt, or with another binary's, the binary stays and the words say
  how to take it). `engramma update` and `engramma uninstall` are hidden
  aliases of the `self` forms.

sync-rules: 13

## [0.7.3-beta.1] - 2026-12-11

For the beta developers — **Claude Code remembers in Engramma**: `engramma
connect` adds two hooks to Claude Code, so a fact to keep goes to your
memory as a proposal instead of Claude's own file memory, and every
session starts with an index of your notes. The data format, the sync
rules (`sync/13`), the MCP tools and the binding's API are those of
0.7.2-beta.1: run `engramma connect` again to get the hooks.

### Added

- **Claude Code: the hooks.** `engramma connect` gives Claude Code two
  hooks in `~/.claude/settings.json`, right after its entry and pointing
  at the same memory, that keep Engramma in front of Claude's own file
  memory. `SessionStart` puts in the context the rule (a fact to remember
  goes to Engramma with `memory_propose`, never to the file memory) and an
  index of the active notes — the notes of the project first, then the
  most recent; 40 lines, 2000 characters; only the cells `mcp:claude-code`
  may read. `UserPromptSubmit` adds a conditional reminder when a message
  asks to remember, in it, en, fr, de, es and pt; the words of a session of
  code (*save this file*, *don't forget the tests*, *note that this
  fails*) add nothing. Both run `engramma hook claude-code <event>`, a
  command a program reads (hidden): it never blocks Claude Code and never
  writes — 23–25 ms on 2000 notes. `--no-hooks` connects the entry alone
  and takes the hooks away, `disconnect` removes them, `connect --status`
  says whether they are there; the hooks of the other plugins are never
  touched. The `instructions` of an MCP server that accepts proposals say
  where a «remember» goes. Docs: `docs/cli.md`, `docs/mcp.md`.

### Fixed

- **`connect` reaches Gemini CLI again.** Today's `gemini mcp add` takes
  everything after `--` as the server's args, the command included, and
  stopped with «Not enough non-option arguments: got 1, need at least 2»;
  the line «by hand» had the same fault. connect puts the command before
  `--` now — a form an older Gemini reads the same.

sync-rules: 13

## [0.7.2-beta.1] - 2026-12-10

For the beta developers — **Windows, inside WSL2**: the Linux binary runs
in the Linux that Windows ships, opens the app in the Windows browser, and
connects the assistants installed on Windows. Native Windows is still not
shipped. The data format, the sync rules (`sync/13`), the MCP contract and
the binding's API are those of 0.7.1-beta.1: nothing to change on your
side.

### Added

- **Windows, inside WSL2.** The Linux binary runs inside WSL2, and now
  knows it: `engramma app` (and `review --open`) opens the **Windows**
  browser — `wslview`, else `explorer.exe` — and says so on stderr. A
  memory on a Windows drive (`/mnt/c`) works but is said on stderr by
  `init`, `app`, `serve`, `review` and `mcp`: the file locks are not
  reliable there. `docs/windows.md` says how to install, where to keep the
  memory, and how to connect the assistants. A weekly CI job runs the
  release-built binary inside WSL.
- **`engramma connect` inside WSL reaches the apps installed on Windows**:
  Claude Desktop, Cursor, VS Code, Codex / the ChatGPT app and Gemini CLI,
  found in the Windows profile (asked of `cmd.exe`, or named by
  `ENGRAMMA_WINDOWS_PROFILE` and `ENGRAMMA_WINDOWS_APPDATA`). Their entry
  starts Engramma inside WSL — `wsl.exe -d <distro> --exec <binary> mcp …`
  — with an identity of its own (`mcp:cursor-windows`). A configuration
  file with `\r\n` lines or a BOM keeps them, for every client.

### Fixed

- `engramma review --open` ran `open` on Linux too, where there is none:
  it uses the same opener as `engramma app`.

sync-rules: 13

## [0.7.1-beta.1] - 2026-12-10

For the beta developers — **the app**: `engramma app` opens your memory in
the browser, served by the binary itself on the loopback, to see it as a
map, search it, and decide what the assistants propose. The data format,
the sync rules (`sync/13`), the MCP contract and the binding's API are
those of 0.7.0-beta.5, plus the additions below: nothing to change on your
side.

### Added

- **`engramma serve` and `engramma app`: the local JSON API for the app.**
  `serve` listens on the loopback only and opens the one cell `--cell`
  names; `app` prints a way in and reuses the server that runs, or starts
  one. The way in is good once and becomes an HttpOnly cookie; every write
  wants the request's own `Origin`, a CSRF token and a JSON body. The API
  — the memory and its decisions, the grants, the devices, the assistants,
  the policy, the reviewers, the models, the updates — is described by an
  OpenAPI 3.1 document at `GET /api/v1/openapi.json`. See `docs/serve.md`.
- **`superseded_by` on a note, and `cell` in the capabilities.** `GET
  /api/v1/cells/{cell}/notes/{id}` answers the id of the note that
  corrected the one asked for — `null` when nobody did, or when that
  note is no longer a living one, quarantined or deleted — through the
  engine's new read `Cell::superseded_by(id)`. And
  `GET /api/v1/capabilities` names in `cell` the one cell the server
  serves: the app reads it there, and never writes `default` by hand.
- **The interface of the app is inside the `engramma` binary.** Built
  from `app/` before the Rust build (`npm run build`; the release does
  it in its own build setup), it is baked in by `build.rs` and served at
  every route outside the API — behind the session, under the same CSP,
  which does not move: the index is `no-store`, the hashed files
  `immutable`, a file that is not there is a `404`. `engramma app` opens
  the browser at the way in unless `--no-open`; a binary built without
  the interface says so, as before.
- **The app: see the memory and decide what it proposed.** The rail has
  four main entries and three groups under them.
  - **Home**: the memory drawn as a living graph of its notes and tags —
    zoom, drag, and a point that opens its note —, the proposals that
    wait, the memory in brief and the last memories.
  - **Search**: a question on a day, its answers beside their map; a
    result and its point light together, and a better score draws a
    larger point. Without a question it draws the islands of the memory.
  - **Decisions**: two tabs. *To decide* accepts, rejects, or accepts
    with an edit what the assistants proposed; *Decided* is the history,
    where one decision or many are cancelled, after a preview.
  - **Memory**: the notes, filtered by tag, type, who wrote them (an
    assistant by its name, or you) and day; a note tells its story,
    says which decision accepted it, and brings a version back — never
    one with the very words it has now.
  - **Assistants**, **Grants**, **Devices**, **Settings** and
    **Updates** read what `connect --status`, `grants`, `devices`, the
    policy and the update check read. The Grants name who holds a
    concession — «Claude Code», «every assistant of this computer» —
    and approve, deny, restrict and revoke; the Settings change the
    policy (signed `user@app`), the language and the theme; the Updates
    tell what changed in the version installed.
- **In English and in Italian, light and dark, with the keyboard.** The
  language and the theme follow the system until the Settings choose
  them. ⌘K or Ctrl+K goes to the Search. *To decide* takes `j` and `k`,
  `a`, `r`, `e` and Enter, and names its shortcuts on the page; every
  point of a map is a button behind the canvas, one stop of the keyboard,
  the arrows going from one to the next. A read that fails says so and offers
  «Try again»; when the answer lands, the focus goes to the heading of
  the page.
- **What the app does not do yet stays with the CLI**: connecting and
  disconnecting an assistant (`engramma connect`,
  `engramma disconnect <client>`), downloading and choosing the embedding
  model (`engramma model pull <id>`, `engramma model use <id>`), creating
  and dropping a cell (`engramma cell`). The Assistants and the Settings
  show the command of the first two; the cells, the documents and the
  sharing of a memory have no page in this version. What the first
  version has is in `docs/serve.md`.
- **What the app changed after its first proof, that a person sees.**
  The page carries its icon (`/favicon.svg`, the mark of the design), so
  the first open no longer logs a `404`. The confidence of a note —
  `stated`, `inferred`, `external` — and its source — `user`, `cli` —
  are said in the language of the page.
  No thread of the map is drawn through a name, nor through the count of
  a bridge: a label moves from a thread, or the thread is cut around it. A
  select is as wide as its longest word, and never past its field. The
  Updates keep one title, the changelog under it. The two numbers of the
  policy are typed as text, with a comma in Italian — and the breaker
  stops where the engine does.
- **A step of the graph says where it starts, and the document types what
  was a bare object.** `engramma neighbors --json`, `memory_neighbors`
  and the Node binding carry `from` on every step — the entity the step
  leaves, the one asked for at the first depth, named as the graph names
  it — and `GET
  /api/v1/cells/{cell}/neighbors` carries `from` and `title`, the title of
  the note that declares the edge. `GET …/decisions` carries
  `reverted_by`: the operation that cancelled a decision, `null` while it
  stands, and `title`: the name of the note decided, so the app lists
  what was decided and not its id. The devices, the sync of the served cell, the policy (read and
  written), the models and the view of the grants — the concessions with
  their tracts, the open requests, the tools — are typed in the OpenAPI
  document, with the structs the CLI prints its own JSON through:
  `devices list --json`, `sync status --json`, `policy show --json`,
  `model list --json`, `grants list --json`, `grants queue --json` and
  `grants tools --json` print the same bytes as before; `policy set
  --json` prints its fields in the order of `policy show`. `GET
  /api/v1/assistants` says with `root` which
  entries point at the root served, and the Home counts as connected only
  those: the entries of a computer can all point at another memory.

### Security

- `serde_json` 1.0.157 (in the lock; 1.0.154 before): deserializing a
  `RawValue` from a map skipped JSON validation (RUSTSEC-2026-0649), and
  parsing a `Value` from untrusted input could overflow the stack
  (RUSTSEC-2026-0650).

sync-rules: 13

## [0.7.0-beta.5] - 2026-12-06

For the beta developers — **one command, and the assistants can propose**.
The data format, the sync rules (`sync/13`), the MCP contract and the
binding's API are those of 0.7.0-beta.4: nothing to change on your side.
The Node addon carries the search fix below.

### Changed

- **`engramma connect` leaves a new installation ready to propose.** The
  assistants it connects hold `propose`, but a new memory refuses
  proposals (`policy write: off`): a second command was owed, and the
  one connect said was wrong. Now a data root that connect creates is
  opened to proposals (`write: propose`, the operation `policy set`
  writes, signed `user@cli`) — every proposal still waits for your
  decision, and `engramma policy set write=off` closes it. On a root that
  was there the policy stays yours: connect asks in a terminal, and with
  `--yes` it only says the command. `connect --status` says a memory that
  refuses proposals; `--json` gains `opened` (connect) and `policy`
  (`--status`).

### Added

- **`engramma connect` reaches the ChatGPT app, Z Code and Grok.**
  - Codex is found by its folder `~/.codex` too, not only by the `codex`
    CLI: the ChatGPT app reads `~/.codex/config.toml` and brings no CLI.
    Without the CLI, connect writes the TOML itself: only the
    `[mcp_servers.engramma]` table moves (an entry of before — a remote
    `url` — is shown and replaced whole), the comments and the order of
    the rest stay, and the copy `config.toml.bak` is left beside it.
    `disconnect codex` takes it away the same way.
  - **Z Code**: `~/.zcode/cli/config.json`, under `mcp.servers`.
  - **Grok**: `~/.grok/config.toml`, under `[mcp_servers]`. Grok also reads
    Cursor's and Claude Code's files, below its own: the entry of its own
    gives it its own identity (`mcp:grok`).
  - Restart the ChatGPT app, Z Code and Grok after connecting: they read
    their configuration at start.

### Fixed

- **A note found by its words explains its own validity, source and
  confidence.** When only the text branch carried a result — every search
  without an embedding model — its explanation said `validity: always →
  now`, an empty `source` and `confidence: stated`, whatever the note held;
  the MCP server handed those to the assistants. They are now the note's,
  as in the other branches. The ranking does not change.
- The command `connect` said to open a memory to proposals now works:
  `engramma policy set write=propose` (`--cell <name>` for another
  memory), not `engramma policy set default write=propose`.
- **An automatic review that cannot run says why.** `policy set
  write=auto reviewer=<name>` with no `<name>` in `reviewers.yaml` was
  stored in silence, and every proposal then waited for you marked
  `automatic review failed`, with no word of the cause. Now `policy set`
  warns (the policy is still stored: the file may come after), and
  `proposals` / `proposals show` say the error the review met —
  ``reviewer `demo` is not configured``, a timeout, an unreadable answer;
  `proposals show --json` gains `review_error`.

sync-rules: 13

## [0.7.0-beta.4] - 2026-12-06

A fix release over 0.7.0-beta.3. The data format, the sync rules
(`sync/13`), the MCP contract and the binding's API do not change; the
Node addon carries the engine fix, so rebuild or download it if you use
reviewers.

### Fixed

- **A write made right after the sync service starts is no longer missed.**
  The service read its write baseline only after answering that it was
  serving: a note written in that moment counted as already seen, and it
  left for the other devices only with the five-minute clock. The baseline
  is now read before the answer.

- **A reviewer's decision no longer turns `engramma verify` red.** Since
  0.7.0, a proposal accepted or rejected by a reviewer (`reviewer=local` or
  an LLM reviewer) kept the reviewer's metadata in a different key order
  from the one the log replays: `verify` reported `replay=false` on that
  cell from then on, and a copy that received the decision through the sync
  computed a different digest. The metadata is now stored in its canonical
  form, and the first open for writing mends the rows an engine of 0.7.0
  wrote — no command to run, nothing lost, the sync rules unchanged.

sync-rules: 13

## [0.7.0-beta.3] - 2026-12-06

For the beta developers — **from the installation to the use in a minute**.
The data format, the sync rules (`sync/13`), the MCP contract and the
binding's API are those of 0.7.0-beta.2: nothing to change on your side,
and the Node addon is the same.

### Added

- **Connect your assistants with one command.** `engramma connect` finds
  the MCP clients on your computer (Claude Code, Claude Desktop, Cursor, VS
  Code, Codex, Gemini CLI, OpenCode — the ones that are there), asks which
  ones to connect and configures them, each with an identity of its own: it
  may read the cells you chose and propose notes, which wait for your
  decision — it never writes. `engramma init` says so as its next step.
- **See what is connected.** `engramma connect --status` says which client
  is linked, with which identity, whether its entry still points at a
  binary that exists, and whether your version is the latest. `engramma
  disconnect <client>` takes one away and revokes what it holds.
- **Be told when a version is out, and update.** On a terminal, at the end
  of an interactive command (the one after the first of the day, which
  leaves a short check behind), Engramma says `engramma <new> is out (you
  have <old>) — run: engramma self update`; when the new version changes
  the sync rules, it says to update every device. `engramma self update`
  installs it through the release installer, in the same place; `engramma
  self update --check` only says whether there is one. The check is one
  request a day to the releases API of GitHub and sends nothing of yours
  (README: *What Engramma sends over the network*); `ENGRAMMA_NO_UPDATE_CHECK=1`,
  or `"update_check": false` in the data root's `config.json`, turn it off.

### Changed

- `engramma model use` rewrites the data root's `config.json` keeping what
  else is written in it (the switch of the update check included), and
  leaves alone a file that is not JSON.

sync-rules: 13

## [0.7.0-beta.2] - 2026-12-05

For the beta developers — **fixes only**, nothing to change on your side:
the data format, the sync rules (`sync/13`), the MCP contract and the
binding's API are those of 0.7.0-beta.1.

### Fixed

- **Two processes opening a new data root at once no longer trip over the
  concessions' registry.** The first opening of `grants.db` decided whether
  the file was new before writing its tables, so a second process arriving
  in between — the CLI's `sync serve` and a library's sync service on the
  same root — read a file without tables and failed with
  `no such table: meta`; a process killed in that instant left an empty
  `grants.db` that no later opening could read. The choice is now made
  inside the write that creates the tables, and an empty file left behind
  is created again.
- **`grants.db` is kept private at every opening.** The file (it will hold
  the tools' key seeds) was made readable only by its owner just once, by
  the process that created it and after its first write: a process killed
  in between, or a failed permission change, left it readable by other
  users for good. Every opening now tightens a looser file, before any
  write.
- **A sync session that breaks after its data landed still says what it
  brought.** The operations a session received were counted only when the
  whole session ended cleanly: if the connection dropped after they were
  saved (a receipt or the closing acknowledgement that could not leave),
  the data stayed on disk but the continuous service announced no arrival,
  the write guard did not learn the session, and a device removed during
  that session did not stop its own service. The counts now grow as each
  operation is saved, on both sides of the session, and the service reads
  them whatever the outcome.

### Security

- `cookie` 0.18.3 (a transitive dependency): private cookie nonces could
  repeat in processes that fork.

## [0.7.0-beta.1] - 2026-12-03

For the beta developers — **who may do what on which cell**. Every data
root now holds a signed registry of concessions: a tool is linked with an
identity of its own and holds only what a person granted, on which cell
and until when; a person sees the list, changes it and revokes from any
device; a revocation reaches the devices that stayed offline. The MCP
contract and the binding's API only add (the binding's `put`, `patch`,
`delete`, `propose`, `setStatus`, `confirm`, `decide` can answer a new
code, `NOT_GRANTED`); the sync protocol goes to version 13 (see Changed):
**every device upgrades together.** No one loses what they had (see
Changed, the migration).

### Added

- **Who may do what on which cell.** Every data root now holds a signed
  registry of concessions (`grants.db`, created by `engramma init` and by
  the first access of an older root). A concession says which actions —
  `read`, `propose`, `write`, `delete` — a tool or a host actor holds on
  a cell, and until when. The owner never asks: a human actor has
  everything. `manage` and `share` are the owner's alone: no act gives
  them.
- **Linking a tool gives it an identity.** A tool's id is a public key;
  its label is only a name. `engramma mcp --actor <label>` links it at
  the first start with `read` on `--cells` and `propose` on `--write`,
  and never more; `engramma grants tools` lists what is linked.
- **Seeing and revoking a tool's permissions.** `engramma grants list`
  shows every concession (and whether it is in force), `concede`,
  `restrict`, `revoke` change them, `explain` says what the judge answers
  right now for an actor on a cell — and says when a label that looks
  like a person's (`user:x`) is an agent's. A restriction never widens.
- **Expiry.** A concession may end (`--until YYYY-MM-DD | +30d | never`);
  the renewal is a new concession. Setting the clock back reopens
  nothing.
- **The concessions travel with the sync.** Every session reconciles the
  registry of the concessions after the device list and before the cells,
  and the pairing brings the whole set to the new device: a revocation
  written on one device reaches the others.
- **Two presets, one policy.** «personale libero» (the default: host
  actors hold the basic concession on every cell) and «gestisci i
  permessi» (nothing implicit): passing from one to the other is revoking
  or granting the basic concession, one act like any other.
- **The queue of requests.** A tool asks (`engramma grants request`, and
  `memory_request_grant` from the MCP); a person answers from any device
  (`queue`, `answer`, `deny`).
- **`NOT_GRANTED`**: a write the actor does not hold on the cell is
  refused before anything is written — in the binding
  `e.code === 'NOT_GRANTED'`, in the CLI exit code 8, from the MCP an
  error whose message starts with `NOT_GRANTED:`. The message says why,
  and the way when `propose` is it.
- **A revocation reaches the device that stayed offline.** An operation
  is judged by the concessions in force at its own instant, on every
  device: the writes a tool made after a revocation — in the total order
  — lose their effect when the revocation arrives, on every copy
  included the one that wrote them (a write the tool could have proposed
  becomes a proposal in quarantine; anything else is without effect, and
  the text never leaves the log). What was written before the concessions
  existed (the era) keeps its effect: nothing of the past moves.
- **The binding manages the concessions**: `engine.grants` — `list`, `of`,
  `explain`, `concede`, `restrict`, `revoke`, `request`, `queue`,
  `answer`, `deny` — with `engine.addTool(label)` to link a tool by hand.
  **Conceding and restricting are the user's gestures**, like `decide()`
  (`docs/node.md`). The events `grant_requested`, `grant_expiring` (once
  per concession, 3 days before by default) and `grant_revoked` arrive on
  `engine.grants.onEvent`; the open cells follow a revocation written
  elsewhere (the CLI in another process, the sync) before the event does.
- **The MCP asks, never grants**: `memory_grants` (its own concessions)
  and `memory_request_grant` (the queue a person answers from any
  device), on stdio and HTTP. No tool concedes.
- `engramma mcp --actor <label>` **without `--write`** is an identity for
  the reads; under «gestisci i permessi» a server without an identity does
  not start.
- `STALE_TARGET` is listed among the binding's codes (it was sent and
  read as `IO`).

### Changed

- **The sync speaks `engramma/sync/13` (and `mailbox/13`)**: the state of
  a cell is now a function of its operations and of the concessions that
  touch it, so a peer of the v0.6.24 is refused before a single operation
  moves — every device upgrades together. At the first open for writing
  every cell re-derives once, as from the v0.6.22.
- **The migration keeps what everyone had.** Existing installations start
  in «personale libero»: the first act of the registry is the basic
  concession of the host actors, and everything written before it keeps
  its effect. The OAuth grants approved by the earlier versions become
  tools with their concession at the first start of the HTTP server
  (`engramma oauth approve` is also the linking, from now on), and nobody
  re-does a connection; a server MCP on stdio started with `--actor` is
  linked from the configuration at its first start.
- **Every cell opens with the judge of its root** (`RootCells` in the
  core): the CLI, the binding, the MCP and the sync open through one
  factory; `init`, `cell create`, `cell drop` and the sync's openings
  included.
- **An actor that looks like a person and is not one** (`user:x`) is
  refused on every surface as a usage error: the human class is `user`,
  `<something>:user`, `user@<something>`; the operations written before
  stay as they were.
- **The CLI writes as a person.** Every operation of the CLI now carries
  the actor `user@cli` (before, `cli` and `cli-user`, which the grants
  would have refused as an agent's hand in `confirm` and `policy set`);
  the markdown view writes `user@vault`, the sharing in sync `user@sync`.
  Operations written before stay as they were.
- **`engramma oauth revoke` takes the tool's concessions away** with the
  grant.
- **A cell a tool may not read answers like a cell it never had** (over
  the MCP), and the permissions are asked before the cell's policy, so a
  tool that holds nothing learns nothing of the cell.
- **The canonical JSON is written, not inherited.** The engine's
  canonical form (the digest — the identity — of every operation, the
  hash chain, the stored texts, the signatures of the device list) no
  longer depends on the order serde_json's maps happen to iterate in: a
  dependency of the v0.7.0 (`cedar-policy-core`) turns `preserve_order`
  on for the whole binary. The bytes are the same as every earlier
  version wrote; the golden cells prove it.

### Fixed

- **A correction written where a tool still held `write` closes nobody
  once the restriction reaches that device.** The tool corrects a note on
  a device that has not seen the restriction; where the correction was
  written it had closed the old note and written the `supersedes` row.
  On every other copy it arrives as a proposal in quarantine (or is
  without effect). When the acts reached the device that wrote it, the
  old note was back but the row stayed: two copies, two states. Now the
  old side takes the row back, as it does for a closing the bin holds.
  The same when the corrected note's birth is held on the copies that
  know the act and a later correction brings the note back: the closing
  never applies there, and the row its first application wrote goes.
- **A write the concessions hold brings nothing back from the bin.** A
  tool that no longer holds `write` patches a deleted note: on the
  copies that know the revocation the write is held, but it had reopened
  the bin first — on arrival and in the replay — and the note was
  `active` again without a decision, the text index without its row
  (`verify` red on every copy). The concessions are asked first now,
  once per operation.
- **The audit of a cancelled decision keeps its body on every road.** A
  decision is cancelled after its proposal was purged: the cancel writes
  an audit operation, and nothing comes back. When a later cancel
  rematerialized the purged note (a cancel's target replays from the
  whole set), the purge's scrub censored that audit in the replay only:
  `verify` was red on one cell alone. The scrub leaves an audit cancel as
  the writer wrote it — it carries no content of the purged note and
  moves no state. A cell written by 0.6.24 verifies green again, in
  either shape it may hold.
- **Purging a correction reopens the note it closed, under a compaction
  too** (present since 0.6.13; declared in 0.7.0-beta.1 as a red
  `verify` «reachable without options» — read again from its story, the
  compaction is there, behind `experimental: ['compaction']`): after a
  compaction, when the closing sits at or below the cut and the
  correction — or the superseding note — is purged above it, the note
  kept the closing of a note that no longer existed. `verify` was red
  (`state differs around … valid_to`) when a second correction of the
  same note had been refused, or when the person had changed the note's
  status above the cut. Three words of the derivation: a refusal is not
  a closing; a closing stands while its closer lives, whatever its
  decision says; the correction of an anchor is written into the anchor.
  The first open for writing rebuilds a cell written by 0.6.24 with that
  row, and `verify` is green — under the rules 13, no new version.

### Known issues

- **A correction over a note that waits in the queue moves it without a
  decision** (the invariant of the quarantine, by the letter): a tool's or
  a host actor's `supersede` closes it, and anybody's `supersede` whose
  new side is that note makes it live. Reachable from the core's Rust API
  alone (`Cell::supersede`): the binding has no `supersede` (a correction
  is `propose` in mode `supersede`, which waits like every proposal), the
  CLI's `supersede` builds a fresh note, the MCP does not correct.
  `verify` is green and no text is lost. Present in the earlier versions
  too; declared, not fixed: closing it is a rule of the derivation, to
  decide on its own.
- **Under a compaction, three shapes of the same family stay open**
  (declared; found by reading, no property walks them: the stories are
  the ignored tests of `crates/engramma-core/tests/purge_wins_per_op.rs`):
  a status written on the old note **before** the cut keeps the closing
  of a closer purged above the cut (`verify` stays green — the cell and
  its copy file agree on a word the cell without the cut does not say);
  two closings in a chain leave the date of the purged one in the live
  cell; a cancel whose payload the cut took away reads as a decision
  that stands. Behind `experimental: ['compaction']` alone; closing them
  is a rule of the derivation, to decide on its own.
- **The fleet's judge reads as lost a text that two losers carried
  together, on one copy the person then closed** (declared; found by the
  corrective step's hunt at full budget, seed `2651872470166719382`; it
  falls on `v0.6.24-beta.1` too, so it predates the 0.7.0): two
  concurrent patches and the loser's copy; the note rewritten with the
  loser's own text (that write is the copy's witness: the copy closes);
  a write of the human class, concurrent with it, that wins: the rewrite
  loses in turn and opens a copy of its own — the same text again —,
  because a copy's id is born from its loser's hash and time and a copy
  closed with a witness never reopens; the person closes that copy. The
  judge looks for an operation on the id computed from the FIRST loser,
  and the copy the text lived in carries the other's. The text is not
  lost — it stays in the closed copy and in two operations of the log,
  `verify` is green —, and the story can be written from the stable API
  (seven acts, by hand, give the same red). Whether the judge (in (c),
  to accept a copy whose loser carries the same text, as (b) already
  does) or the derivation is to change: the reviewer decides.

## [0.6.24-beta.1] - 2026-11-30

For the beta developers — an annulled decision no longer brings a note
out of the quarantine by an old photograph, and what the user put in the
bin or in the quarantine stays there. The schema and the MCP contract do
not change; the binding's API does not change (the CLI's
`revert --dry-run --json` gains one outcome, `no_effect`); the sync
protocol goes to version 12 (see Changed).

### Fixed

- **Cancelling the acceptance of a correction no longer reopens the
  corrected note «as it was».** Two devices. A proposes P and accepts
  it; A proposes a correction P2; B accepts P2 — and that decision
  photographs P as B holds it, `active`. Before the two devices sync, A
  sends P back to the queue; when the acceptance of P2 is cancelled too,
  the cancel wrote the photograph over whatever P had become: P was
  `active` again, with the queue still saying `reverted`, and no decision
  after its return to the queue. The same photograph overwrote a status
  the user had set after the decision, and reopened a note that a second
  correction had closed in the meantime — two active versions of one
  fact. Now the state of the corrected note is what its own operations
  give: a decision that has been cancelled never closed it, and the
  cancel changes nothing on it. A note that went back to the queue stays
  there. (Reachable from the core API and `engramma revert`, not from the
  binding. Present in the earlier versions too.)
- **A write over a deleted note brings it back where it was, not to
  `active`.** The user puts a note in quarantine, deletes it, then edits
  its body over the deletion (the way out of the bin): the note came back
  `active`, out of the quarantine with no decision after it. Now it comes
  back to the state it had before the deletion — quarantined, here;
  `active` if it was active.
- **A correction accepted where a note was alive does not reopen it where
  it is in the bin.** On one device the user deletes a note; on another,
  which has not seen that, the user accepts a correction of it (or
  corrects it). After the sync the deleted note was `superseded` —
  readable again — with `verify` green. Now the deletion stays, and the
  accepted text lives as a new note. A `supersede` of a note in the bin
  is refused at creation.
- **Cancelling a decision that lost the total order changes nothing.**
  Two devices decide the same proposal before syncing: the first decision
  in the total order wins, the other stays on record. Cancelling the
  losing one sent the proposal back to the queue while the winning
  decision still stood, not annulled. Now such a cancel has no effect and
  is refused at creation (`engramma revert --dry-run` says `no_effect`);
  and decisions or cancels without effect no longer stand in the way of
  cancelling the one that won.
- **Cancelling the acceptance of a correction is no longer refused on a
  compacted cell.** After a compaction the decision's payload is gone;
  cancelling the acceptance of a correction answered «the payload of the
  decision was compacted away: the target cannot be reopened exactly;
  supersede again instead», and the correction could never be undone.
  Now the cancel names the corrected note all the same — its id is in the
  index — and the note derives its state from its own operations, as
  everywhere else: a cancelled acceptance closes nothing. (Compaction is
  experimental and off by default.)
- **`engramma revert` looks at the total order.** The guard «not over a
  later correction» read the order of arrival of the device it ran on:
  the same set of operations answered `Revertable` on one device and
  `Conflict` on another. Now it reads the total order. The right state
  was never the guard's to give — the replay derives it (above).

### Changed

- **The sync speaks `engramma/sync/12` (and `mailbox/12`).** The rules
  that derive a cell's state from its operations changed (above), and a
  device still on 0.6.23 derives another state from the same operations:
  the two do not exchange any more (`PEER_OUTDATED`, as ever). **Update
  every device together**; the sync resumes where it was. At its first
  open for writing, a cell derived under the rules of 11 rebuilds its
  notes from its own operations, once, as in 0.6.22.

### Known issues

- **A deletion and a quarantine written on two devices that have not
  synced do not combine: the deletion wins.** One device puts a note in
  quarantine while another deletes it; whichever of the two was written
  without seeing the other is discarded — the quarantine, if the deletion
  came without it, or the quarantine again, if it arrives over the
  deletion without having seen it. If the note is then edited over the
  deletion, it comes back as the deleting device had it: `active`, not in
  quarantine. This is the rule of the bin (unchanged since 0.6.4 and
  0.6.22: a deletion beats what it did not see); no text is lost and
  `verify` is green. Declared, not fixed: changing it is its own phase.

## [0.6.23-beta.1] - 2026-11-29

For the beta developers — an agent's write over the user's word no
longer pushes the user's text out of sight, and nothing can be written
over a refused proposal. The schema, the binding's API and the MCP
contract do not change; the sync protocol goes to version 11 (see
Changed).

### Fixed

- **An agent's rewrite over a note whose open conflict the user won
  keeps the user's line.** Two writes raced on the body of a note and
  the newer one won: the note showed it, and the other text was a
  conflict copy. If an agent then rewrote the body leaning on that text,
  the conflict was computed again over the author of the new write
  alone: it lost the weight of the word it leaned on, and the note went
  back to the text that word had beaten. The text on screen a moment
  before was in no note and in no copy; the agent's new text went to a
  copy in quarantine, or nowhere; `verify` stayed green. Nothing was gone
  from the cell — `history` listed the version, and `restore` wrote it
  back. Now a write is as strong as the strongest word of its line: the
  agent's rewrite is the note, the hand that had lost keeps its conflict
  copy, and a concurrent human word newer than the one the agent leaned
  on still wins, as before. Present in the earlier versions too
  (reproduced on 0.6.20-beta.1 and 0.6.21-beta.1).
- **Nothing can be written over a refused proposal, and the way back is
  open.** A title-only patch or a status written over the rejection
  answered Ok and brought the proposal's row out of the bin while the
  queue still said `rejected`. A `delete` over the refused proposal was
  a road around it: from there every write landed again, a body rewrite
  included. And `engramma revert` refused over any operation received
  after the decision — one that had landed made the proposal impossible
  to annul, and one that the refusal had held left it impossible to
  write AND to annul. Now every write over a refusal that stands is
  refused with `PROPOSAL_REJECTED` — a title, a status or a body,
  whatever was written after the rejection — and a write that arrives
  from elsewhere stays in the log without effect. The words the refusal
  held no longer stand in the way of `engramma revert`, which returns
  the proposal to the queue: the only way back.

### Changed

- **The sync speaks `engramma/sync/11` (and `mailbox/11`).** The rules
  that derive a cell's state from its operations changed (above), and a
  device still on 0.6.22 derives another state from the same operations:
  the two do not exchange any more (`PEER_OUTDATED`, as ever). **Update
  every device together**; the sync resumes where it was, because the
  cells are not touched by the refusal. At its first open for writing, a
  cell derived under the rules of 10 rebuilds its notes from its own
  operations, once, as in 0.6.22.

## [0.6.22-beta.1] - 2026-11-29

For the beta developers — an operation written on one device lands on
every device. The schema, the binding's API and the MCP contract do not
change; the sync protocol goes to version 10 (see Changed). This release
also carries 0.6.21, which was not published on its own:
`cell.putNotes(notes)` and the insert fixes are in the section below.

### Added

- **`engramma sync status` says what waits.** An operation that arrived
  before what it leans on — a patch before its `put`, a restore before
  the photograph of its version — is stored and applied when that
  arrives; it now shows: `waiting` for each cell, and `waiting_objects`
  in `--json`.

### Changed

- **The sync speaks `engramma/sync/10` (and `mailbox/10`).** The rules
  that derive a cell's state from its operations changed (below), and a
  device still on 0.6.20 derives another state from the same operations:
  the two do not exchange any more (`PEER_OUTDATED`, as ever). **Update
  every device together**; the sync resumes where it was, because the
  cells are not touched by the refusal.
- **A cell re-derives its state once, at its first open for writing.**
  The derived state is a cache of the log under the rules of a version;
  a cell that an older engine derived is rebuilt from its own operations
  the first time this version opens it for writing (any command that
  writes, or Homun) — every note of the cell, one after the other (about
  three seconds on a cell of ten thousand notes, once). Two kinds of row
  are no projection of their own operations and stay where they are: a
  phantom (a living row under a purged id — the explicit `repair` moves
  it, as ever) and a conflict copy (rebuilt with its original). `engramma
  verify` never writes: on a cell that still awaits that rebuild it says
  so (`awaits_catch_up`) instead of failing silently.

### Fixed

- **A sync no longer refuses an operation because the note moved on
  another device.** Two devices deciding the same proposal — one with
  `confirm`, one with `decide` — each refused the other's word at every
  sync: two logs, two queues, and `verify` green on both. The same for a
  status, a rewrite or a patch that arrived after another device had
  changed the note. An operation valid where it was written now lands
  everywhere: where the context no longer allows its effect, it stays in
  the log without that effect, and it never loses the text — a rewrite
  brings its body, the new note of a `supersede` is born. The error at
  creation is the one of today. **Cells heal at the next sync**: the
  refused operation is still on the device that wrote it, the sync sends
  it again, and it lands. No migration.
- **A deleted note no longer comes back when another device retouches
  its title or changes its status without having seen the deletion.**
  The rule the body always had is now one rule for every write: a write
  takes a note out of the bin only if its author saw the latest
  deletion — a `delete`, or the rejection of a proposal. The bug had
  been there since 0.6.4.
- **A `restore` waits** for the operation that photographed its
  version, instead of being refused until the sync after.
- An `accept` written on a proposal that another device had already
  put in the bin no longer refuses the sync: the proposal stays in the
  bin.
- **A body rewrite on a refused proposal is refused, with
  `PROPOSAL_REJECTED`.** It answered Ok and landed nowhere: the refusal
  is what closed the proposal, and only reverting that decision (a
  human's word, `engramma revert`) returns it to the queue. Nothing is
  written. The same rewrite arriving from a device that had not seen the
  refusal stays in the log without effect, as every operation the
  context does not allow.

### Known issues

- **A cell compacted by an earlier version** keeps, at its compaction
  cut, the state that version derived: on it a note that version had
  brought back from the bin stays out of the bin, and the one-time
  rebuild above does not reach it. The same for a correction whose
  acceptance that version cancelled above the cut: its cancel did not
  name the corrected note, and the note stays closed, as that version
  left it. Compaction is experimental and off by default; the cell stays
  consistent with its own snapshot.
- A note marked `external` and then confirmed can be neither patched nor
  superseded, even on one device: both answer «an `external` note can
  only be `quarantined`». No data is lost; the error is loud.

## [0.6.21-beta.1] - 2026-11-28

For the beta developers — the insert is fast again, and a history can go
in as one lot. The schema, the MCP contract and the sync protocol do not
change; the binding's API grows by one method.

### Added

- **`cell.putNotes(notes)`** writes a lot of notes in ONE transaction —
  the backfill of a history. One operation per note, with `put`'s
  contract: a deterministic id, and a note that exists is rewritten, never
  duplicated. An invalid note, or an id the lot carries twice, fails the
  WHOLE lot — nothing is written — and the error says which note, or the
  id and its two positions. It answers `{ notes, created, rewritten }`.
  On the 10 000-note bench a lot writes 8 333 new notes a second, against
  3 492 one `put` at a time.

### Changed

- **The insert is fast again.** On `bench/examples/put_bench.rs` (10 000
  notes, no embedding, median of three runs), the time per note against
  0.4.3:

  | | 0.6.20 | 0.6.21 |
  |---|---:|---:|
  | new notes | +15% | +12% |
  | re-index, same body | +73% | +49% |
  | rewrite, changed body | ×9 220 | +48% |

  The two were measured in different sessions, and the machine's load
  moves these figures by a few points. Two changes: a body write on a
  note whose operations are all `put_note` or `patch_note` and form one
  chain no longer pays the whole conflict derivation, and the tag prune
  looks up the note's tags on the index instead of scanning `note_tags` —
  the quadratic cost behind a rewrite of a changed body (2.5 s a `put`).

### Fixed

- **`engramma verify` no longer fails after a purge** when a tag of the
  purged note has a descendant in another letter case on another note
  (`Arg/x` against `arg/y`): the prune asked the table with `LIKE`, which
  SQLite matches without case.

### Known issues

- A body write that does not take the fast path — a note with more heads,
  waiting objects or heavy operations — still replays the whole note
  (`needs_replay`, a false positive). The state is right; only the time
  is.

## [0.6.20-beta.1] - 2026-11-27

For the beta developers — one fix to the engine: a cell written before
0.6 opens with its history intact. The schema, the MCP contract and the
binding's API do not change.

### Fixed

- **A cell written before 0.6 no longer turns its rewrites into
  conflict copies.** The operations of a pre-0.6 log carry no `base`: the
  conflict derivation read each of them as a root, concurrent with the
  others, so every rewrite of a note became a conflict copy — and the
  human hand won back over a newer agent body (a note the user wrote and
  an assistant rewrote went back to the user's old text, the rewrite in
  quarantine). In a log written before 0.6 — marked by its migration, or
  adopted from one device's pre-sync log — an unsigned operation without
  `base` past the note's first one is now chained to the operation before
  it, as the v15 migration always declared. Everywhere else a base-less
  write stays a root. The golden cell `v043.sqlite`, written by the 0.4.3 engine, pins
  it. Found by Homun's hook of 0.6.19, before any release of it.

### Known issues

- A pre-0.6 cell that a 0.6.16–0.6.19 engine already opened keeps the
  wrong derived state (the copies, the old body): the log is right, and
  `engramma verify` now reports the difference instead of passing. Open a
  copy of the cell taken before that engine touched it. No Homun release
  shipped a 0.6 engine.
- `engramma search` without an embedding model prints `source:` empty
  and `validity: always → now` for the hits found by words (`explain`
  carries no source and no validity there); the note's own fields are
  right.

## [0.6.19-beta.1] - 2026-11-27

For the beta developers — everything a user, a client or a developer
reads is in English: the CLI's human output, the review page, the MCP
server, the OAuth pages, the errors of the Node binding. The engine does
not change.

### Changed

- **The human output and the messages are in English.** Who parsed the
  textual output must switch to `--json`. `--json` does not change: same
  keys, same enumerated values, same exit codes; the OAuth `error` codes
  and the binding's `e.code` are the same too. Only **prose fields**
  change language:
  - `decisions[].reason` and `proposals[].decision_reason`, for the decisions to
    come: `accepted from the CLI`, `reverted from the CLI`, `accepted
    from the review page`, `reverted from the review page`, `bulk
    revert`, `confirmed from the client's form` when the MCP form
    decides, and the reason of a proposal the automatic reviewer hands
    over to a human. Cells created before keep the Italian reasons they
    hold, and `engramma decisions` shows them.
  - The MCP tool answers: the `reason` of a decision taken on the form
    (`confirmed from the form`, `confirmed (with an edit) from the
    form`, `rejected from the form`) and the prose `note` of a proposal
    that stays `pending`.
  - `engramma verify`: `declared_corners` and `mismatch`.
  - `engramma search`: `explain.graph.off` and `explain.via`.
  - `engramma consolidate`: `detail`.
  - Sync: `why_not`, `relay_warning`, and the `why` of the operations
    that could not leave (`unsent_events[].why`, `engramma sync status`).
  - `vault sync --json` and `import --json`: `warnings` and `errors`.
  - `engramma oauth log`: `detail`; and the `error_description` of every
    OAuth answer.
  - The `message` of every error, on stderr and in `--json`.
- The first device of a new data root is called `laptop` (`portatile`
  before).
- The `.conflitto` suffix of the conflict files stays: it is a name on
  disk, not a message.
- The interactive confirmations (`purge`, the bulk `revert`, `oauth
  approve`, the SAS of a pairing) say `[y/N]` and read `y` and `yes`. `s`
  still confirms, for who has scripts or habits with the beta; the SAS
  prompt no longer reads `si` or `sì`.
- `engramma compact` takes `--experimental`; `--sperimentale`, the
  beta's name, still answers.
- The review page moved to English addresses: `/queue`, `/notes`,
  `/notes/<id>`, `/decisions`, `/policy`, `/enter`, `/style.css`. The
  beta's addresses (`/coda`, `/note`, `/note/<id>`, `/decisioni`,
  `/politica`, `/stile.css`, `/entra`) answer 308, for good: a bookmark
  lands on the new page, and the entry's token and a note's id ride
  along. The forms are renamed with their routes (`text`, `reason`,
  `version`, `since`, `until`, `confirm`); the old POST routes are gone,
  so a tab left open on the beta's page gets a 404 instead of a decision.
- The MCP server speaks English: the confirmation form (its message and
  the description of its field), the lines it writes on stderr, the
  examples in the tool schemas.
- The OAuth pages speak English. The waiting page lives at
  `/pending/<handle>`; the beta's `/attesa/<handle>` answers 308, for
  good.
- The sync service speaks English: its refusals (the pairing, the share,
  the removal of a device), its warnings, the reasons an operation could
  not leave, the lines of `ENGRAMMA_TRACE`.
- The reasons `vault sync`, `purge` and `cell drop` report are in English:
  an unreachable view, an orphan `.conflitto` copy, a file that would
  change a note's status, the guard against a mass deletion.
- The error messages of the Node binding are in English; the `Error` a
  client catches keeps its `e.code`.
- `docs/cli.md` opens with a glossary, the English words against the
  Italian ones the other documents keep; what it quotes, its placeholders
  and its flags follow the CLI. The README's sample is the real output.

### Fixed

- The decisions page of `engramma review` no longer renders markup that
  arrives in a URL: what it shows after a POST is built by the server
  itself, every value escaped where it is built.
- `/token` answers `server_error` (RFC 6749 §5.2) when the authorization
  store cannot be read. It used to answer with the file's name,
  `oauth.db`, which is not an error code.
- The sync service told a refused SAS by the word «rifiutata» inside the
  message: it is a typed variant now, whatever language the words speak.
- **Reverting a reject no longer reopens its target.** A reject never
  touched the target, but its revert restored the target as the decision
  had seen it — overwriting what came later. Two corrections P1 and P2 of
  a quarantined note T: P1 accepted, P2 rejected, P1 purged (T back in
  quarantine), then `engramma revert` of P2's reject left T `superseded`
  with no decision — out of the quarantine, and silent to `verify`.
  Reachable from the CLI since 0.6.18-beta.1; the same root closes the
  two-device form declared since 0.6.14. Reverts already written replay
  as they were.

### Known issues

- `engramma search` prints `source:` with nothing after it, and answers
  `"source": ""` inside `explain`, when no embedding model is configured
  (`mode: "text"`): the note's source is in `note.source`. It was already
  in 0.6.18-beta.1.

## [0.6.18-beta.1] - 2026-11-25

For the beta developers — the propose/review/accept/revert loop is what
this release is about. Four defects in it were found by capturing the
public documentation session, and every one is fixed here with the test
that failed on the previous release first.

### Fixed

- `revert <id> --dry-run` was IGNORED on a single decision id: the
  preview performed the revert for real and the proposal went back to
  the queue. Anyone who ran it has already cancelled something — check
  `engramma decisions` (the bulk path honoured the flag and is
  unchanged). The dry run now previews through the same classifier the
  real revert runs, writes nothing, and answers `dry_run: true` in
  JSON.
- `revert --by mcp:<actor>` was silently accepted and undid nothing:
  decisions are signed by WHO DECIDES (`user@cli`, `reviewer:<nome>`),
  never by who proposes. It is a usage error now (exit 2, with the
  fix suggested in the message). The undo of what an assistant filled
  the queue with is the new `--proposed-by <actor>` (exact or prefix),
  on `revert` and on `decisions`; it combines with `--by`, `--since`
  and `--until`, honours `--dry-run` and the `[s/N]` confirmation, and
  purged decisions keep counting among the `purged`.
- Two `supersede` proposals on the same note, accepted one after the
  other, left TWO ACTIVE notes for the same fact (and no conflict
  copy). Like a git merge, a correction is worth against the version it
  corrected: the second accept now refuses with `StaleTarget`
  (CLI exit 4; the Node binding raises `e.code === 'STALE_TARGET'`
  naming the closed target and the note that now carries the fact).
  The proposal stays in the queue; when the first correction is
  reverted, the second is decidable again. A purged target stays
  decidable as before (v0.6.11).
- Reverting a decision that ANOTHER correction stands on went through
  and left two active versions of the same fact (P corrects T, C
  corrects P, both accepted: reverting P reopened T under a living C,
  and accepting P again put P back under C). It was already in
  0.6.17-beta.1 and `verify` does not flag it. Like a commit in git,
  that revert is now a conflict naming the correction to revert first;
  a bulk revert goes newest first, so selecting both undoes both. An
  accept that would not land on the current version — over a proposal
  still in the queue, over a target another correction already closed,
  or of a proposal a standing correction already corrected — refuses
  with `StaleTarget`. A cell where 0.6.17 already left two active
  versions is not repaired automatically: reject or revert the extra
  one (`engramma decisions`, `engramma revert`).
- A proposal that was accepted had no vector until `engramma embed`
  ran: a question with no word in common did not find the note even
  though it was active (`copertura vettori: 8/14 note` in the capture).
  `proposals accept`, `proposals review` and the MCP auto reviewer now
  compute the vectors of the notes they make active, the same way
  `add` does (`--no-embed` skips it on `accept`). In MCP the vector is
  computed in the same process, after the decision, outside the write
  lock — a failure leaves the note waiting for `engramma embed` and is
  never an error of the decision. The Node binding is unchanged: Homun
  keeps its own embed cycle.

### Changed

- `engramma mcp --actor` without `--write` was an internal error from
  inside the server (`mcp: …`, exit 4): an MCP client only saw a server
  that dies. It is a CLI usage error now (exit 2, same message).
- The `--compat` without `--http` error message no longer carries
  broken spacing.

## [0.6.17-beta.1] - 2026-11-25

First public developer preview of the Engramma memory engine: the
`engramma` CLI and the MCP server, with prebuilt binaries and a shell
installer for macOS arm64 and Linux (arm64, x86_64).

- Memory cells are single SQLite files: notes (Markdown), graph, tags,
  validity, sources, confidence — every write is an operation in a
  hash-chained log, and `engramma verify` replays it end to end.
- Mixed search: text (BM25, Italian stemming included), meaning (local
  embeddings), graph and time — and every result explains itself.
- MCP for Claude and other clients, over stdio and HTTP (OAuth 2.1):
  five read-only tools, plus opt-in proposals with review and rollback.
- End-to-end encrypted sync between one owner's devices.
- The data promise, written down: future versions open your cells,
  older versions refuse them without touching a byte
  (`docs/compatibilita.md`).
