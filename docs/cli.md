# `engramma` CLI reference

Every command and option of the binary, as `engramma <command> --help`
prints it. New to Engramma? The guided documentation — install, first
steps, connecting your assistants, sync — is at
[homun.app/docs/engramma](https://homun.app/docs/engramma/); the app links
to the page of each of its sections (the foot of the side bar).

Common options (global):

| Option | Meaning |
|---|---|
| `--root DIR` | data root (default `~/.engramma`, or `$ENGRAMMA_ROOT`); cells live in `<root>/cells/<name>.sqlite` |
| `--cell NAME` | cell to operate on (default `default`); names are `[a-z0-9_-]+` |
| `--json` | stable JSON output (schemas below) |

**Exit codes**: `0` success, `2` usage error, `3` note not found, `4`
internal error. Note ids accept a unique prefix or suffix (≥ 4 characters).
Short ids shown by the CLI and used in export file names are the **last 8**
characters of the ULID — its random part: the first 8 are a timestamp and
collide in bulk imports.

## Glossary (v0.6.19)

From v0.6.19 everything a user, a client or a developer reads is in English:
the CLI's human output, the review page, the MCP server, the OAuth pages,
the refusals of sync, the Node binding's errors. The Italian documents
(`DESIGN.md`, `sync.md`, `node.md`, `mcp.md`) keep their own words: this
table is the bridge. `--json` did not change — who parsed the textual
output switches to it. The same words are the ones the beta printed in
Italian.

| The CLI says | The Italian docs say | What it is |
|---|---|---|
| note | nota | the unit of memory |
| cell | cella | one memory: `<root>/cells/<name>.sqlite` |
| queue | coda | where the assistants' proposals wait |
| proposal | proposta | what an assistant asks to store |
| decision | decisione | accept or reject, signed by who decides |
| correction | rettifica | a `supersede` proposal |
| revert | annullamento | undoing a decision, the `git revert` of the registry |
| tombstone | lapide | a deleted note: the text stays, search hides it |
| purge | oblio, purga | the right to be forgotten: the content goes |
| incomplete forgetting | oblio incompleto | a purge that could not reach every copy (exit 5) |
| quarantine | quarantena | written, not yet confirmed: search never shows it |
| conflict copy | copia di conflitto | the losing body of a concurrent edit, kept as a note |
| phantom | fantasma | a living row on a purged id |
| log | registro | the hash-chained operations log |
| snapshot | istantanea | the compaction's file copy of the cell |
| cut | taglio | where the compaction stopped keeping payloads |
| view | vista | a Markdown folder bound to the cell (`vault`) |
| embed | incorporare | give a note its vector |
| coverage | copertura | how many living notes have their vector |
| support | supporto | `strong` (text agrees) or `weak` (vector alone) |
| graph off | grafo spento | the question named no entity: the walk never starts |
| device | dispositivo | one of the paired copies |
| laptop | portatile | the default name of the first device |
| pairing | abbinamento | `invite`, `code`, `join` |
| verification code | codice di verifica | the six digits compared on both screens (SAS) |
| ticket | biglietto | the invite's text, `engramma-invite-v1.…` |
| code | codice | the invite's short form, `NUMBER-WORD-WORD` |
| mailbox | casella postale | the blind node that relays what devices miss |
| pass | passata | one round of synchronization |
| direct | diretta | a session that rode no relay; in JSON `via` is `"diretta"` or `"relay"` — stable values, Italian for good |
| epoch | epoca | the generation of a shared cell's key |
| frontier | frontiera | what every device acknowledged |
| connection | collegamento | an OAuth link between a client and the memory |
| request | richiesta | an authorization waiting for the human |
| label | etichetta | the actor of a connection's proposals, `mcp:<label>` |
| scopes | ambiti | `memory:read`, `memory:propose` |
| policy | politica | who may propose, how far the machine may go |
| reviewer | revisore | the automatic review of a proposal |
| breaker | interruptore | `max_auto_per_hour` tripped: a human decides |
| experimental | sperimentale | `--experimental` (the beta's `--sperimentale` still answers) |

## Commands

### `init`
Creates `<root>/cells/` and the `default` cell.
JSON: `{"root": "<path>"}`.

### `cell list|create NAME [--documents]|drop NAME --reason WHY`
`create --documents` creates a dedicated `documents` cell (otherwise a `memory` cell).
`list` prints each cell with its kind (`memory` or `documents`); JSON:
`{"cells": ["default", ...], "kinds": {"default": "memory", ...}}`.
`create` JSON: `{"ok": "<name>", "kind": "memory"|"documents"}`.
`drop` wants `--reason` (the caller's audit trail; the engine keeps no
registry); JSON: `{"ok": "<name>"}`.

### `docs add|list|show|fix|rename|forget`
Manage PDF, Word (`.docx`), PowerPoint (`.pptx`), Excel (`.xlsx`), UTF-8 text
(`.txt`), Markdown (`.md`, `.markdown`), CSV and HTML
documents or web page snapshots inside a documents cell (default `--cell docs`,
created automatically on first `add`). Files are always parsed inside an
isolated child process (`nice 19`, 120 s timeout, 200 MiB and 2 000-page
ceilings, plus 2 GiB `RLIMIT_AS` on Linux) and stored immutably by blake3 hash
under `<root>/blobs/`.

- `engramma docs add <file|url>... [--cell NAME] [--no-embed]` — adds one or
  more local files or `http(s)://` web page snapshots (capped at 50 MiB),
  splits them into cited passages, commits the `document` note and all
  `passage` notes in one atomic operation signed `user@cli`, and runs
  `embed_pending` if an embedding model is configured. Skips duplicates by hash
  in the same cell and reports pages without a text layer (`N pages need OCR:
  coming in a later release`).
- `engramma docs list [--cell NAME]` — lists documents with title, format,
  pages, passages, date, and size (marking missing local blobs).
- `engramma docs show <id> [--cell NAME]` — shows a document's metadata and
  ordered passages with their anchors (`p. N`, `slide N`, `Sheet!A1:C10`),
  marking human-corrected passages with `[corrected]`.
- `engramma docs fix <passage-id> [--text TEXT | --file PATH] [--cell NAME] [--no-embed]` —
  corrects the extracted text of a `passage` (reading from `--text`, `--file`,
  or stdin) by writing a new version of the same note signed `user@cli` with
  `x-corrected: true`, preserving the original blob, `id`, anchor, section, and
  `part_of` relation, reindexing FTS and re-embedding. Returns `unchanged` when
  the text did not change. Use `engramma --cell docs restore <passage-id> <version>`
  to bring back an earlier version (restoring the original version resets
  `corrected` to `false`).
- `engramma docs rename <doc-id> <title> [--cell NAME] [--no-embed]` — renames
  a document's display title by writing a new version signed `user@cli` while
  keeping `full_title` and the original blob intact; passage citations use the
  new title immediately.
- `engramma docs forget <id> [--cell NAME] [--yes] [--reason WHY]` — previews
  the passages and blob to be removed, asks for confirmation (refuses without
  a terminal and without `--yes`), purges the document and all its passages,
  and deletes the original blob if no other documents cell cites it.

All six commands support `--json`.

### `add FILE`
`FILE` is the body Markdown (`-` = stdin). Required: `--source SRC`,
`--confidence stated|inferred|external`. Options: `--type` (default `fact`),
`--title`, `--tag` (repeatable), `--valid-from DATE`, `--lang it|en|fr|de|es|pt`,
`--no-embed` (skip the embedding pass: the note stays pending).
An `external` note is created `quarantined`.
JSON: `{"id": "<ulid>"}`.

### `get ID`
Human: the canonical note file (quarantined and deleted notes get a
`⚠ status: quarantined|deleted` warning line first — the CLI may show them, the MCP server may
not). JSON: the complete note object:
`{id, type, title, body, tags, lang, source, confidence, status, valid_from,
valid_to, supersedes, created_at, updated_at, x}`.

### `edit ID`
Opens the note in `$EDITOR`; on save the difference is applied as a
`patch_note` operation. The `id` and `created_at` cannot change. Clearing the
`lang` field is not expressible in v0.1 (omit it instead). JSON:
`{"id": ..., "patched": true}` or nothing changed → exit 0.

### `rm ID` / `confirm ID`
`rm` is a logical delete (tombstone; `verify` and the log keep it).
`confirm` promotes a quarantined note to active, recording the actor.
JSON: `{"ok": "<id>"}`.

### `supersede OLD FILE`
Closes `OLD` (validity end = the new note's `valid_from`, or today) and adds
the new note from `FILE`. Same required flags as `add`. JSON:
`{"closed": OLD, "new": NEW}`.

### `search TEXT`
Options: `--k` (default 10), `--hops 0-2` (default 1 for memory, 0 for documents), `--as-of YYYY-MM-DD`,
`--tag` (repeatable, children included), `--type` (repeatable),
`--include-quarantined`, `--lang`.
JSON:

```json
{ "query": "...",
  "hits": [
    { "score": 0.94,
      "explain": { "matched_terms": ["trasloc"], "bm25_rank": 1,
                    "via": "[[Gaia]] -lives_in-> [[Milano]]",
                    "confidence": "stated", "valid_from": "2026-09-01",
                    "valid_to": null, "source": "user" },
      "note": { "id": "...", "type": "fact", "title": "...", "body": "...",
                 "tags": [], "source": "user", "confidence": "stated",
                 "status": "active", "valid_from": "2026-09-01",
                 "valid_to": null, "created_at": "...", "updated_at": "..." } }
  ] }
```

Human output prints score, matched terms, BM25 rank, graph path, validity and
source for each hit. Quarantined and tombstoned notes never appear; superseded
notes appear only for `--as_of` questions they answer.

### `neighbors ENTITY [--depth N] [--rel R ...] [--include-quarantined]`
Edges declared by quarantined or deleted notes are excluded (manual `link`
edges always stay); `--include-quarantined` brings the quarantined ones back.
JSON: `{entity, neighbors: [{depth, entity, from, rel, direction, note_id,
valid_from, valid_to}]}` — `from` is the entity the step starts from (the one
asked for at depth 1, named as the graph names it).

### `path A B [--include-quarantined]`
Shortest graph path (≤ 4 steps), same edge visibility rules as `neighbors`.
JSON: `{from, to, steps: [{from, rel, to}]}` or `steps: null`.

### `tags [PREFIX] [--include-quarantined]` / `entities [PREFIX]`
A tag prefix includes its children; quarantined and deleted notes do not count
unless `--include-quarantined` (deleted never). JSON: `{tags: [{name, parent,
note_count}]}` / `{entities: [{name, id, note_id}]}`.

### `timeline ENTITY [--include-quarantined]`
Notes about an entity ordered by validity (oldest first), with each note's
explain fields.

### `history ID [--diff]` / `restore ID VERSION`
`--diff` prints a line-by-line diff between consecutive versions. `history` JSON: `{id, versions: [{version, op_id, note}]}`. `restore` is
itself an operation in the log. JSON: `{"ok": "<id>"}`.
**(v0.6.14, N2) `restore` brings back the CONTENT of the version, not its
state**: body, title, tags, type, scope, language, validity and
extensions come back; status, confidence, `supersedes`, source and the
birth date stay as the operations of the lifecycle left them (DESIGN §
4.4 has the two lists). A closed note stays closed — keeping its closing
date — a note in quarantine stays there, a note the user confirmed is
not demoted. The way back from a tombstone is `status` (or a patch whose
base is the tombstone), no longer `restore`.

### `import DIR [--obsidian] [--no-embed]`
Engramma folder (with `engramma.json`) or, with `--obsidian`, any Markdown
vault: hidden entries (`.obsidian/`, `.trash/`) and non-Markdown files are
skipped, symlinks never followed, notes without an Engramma header get one
(`source: import:obsidian/<relative path>`). When the folder contains PDF,
Office (`.docx`, `.pptx`, `.xlsx`), or HTML files, they are skipped and the
summary prints `N files were skipped: add them with engramma docs add`
(`skipped_documents` in `--json`). Importing an export that contains
`document` or `passage` notes into a `memory` cell stops with a clear error
before writing anything. JSON:
`{imported, skipped: [..], skippedPurged: [id..], skipped_documents: N, errors: [..], warnings: [..]}`.
`--no-embed` skips the embedding pass at the end (the notes stay pending).
`skippedPurged` (v0.6.9) nomina gli id che la cella ha purgato: il file
torna, l'id no — l'import non si ferma, e tocca all'utente buttare o
riscrivere quei file con un id nuovo (`docs/node.md` dice come li legge
Homun).

### `export DIR`
Writes `<dir>/<type>/<slug>-<id8>.md` plus `engramma.json`. Tombstones are
never exported; superseded notes are.

### `verify`
Recomputes the hash chain, rebuilds the whole state by replaying the log in
memory, compares every table and runs the FTS integrity-check (the index
must hold exactly the non-tombstoned notes). After a compaction the `replay`
field (and a human line) says what was actually checked: `full` (no
compaction), `from_snapshot` (the tail replays on the snapshot file) or
`chain_only` — a checkpoint without a file, where verify checks the whole
chain, every surviving payload's digest, the derived indexes (the `d…`
edges re-derived from the notes, no vector for a note that no longer lives)
and the state digest while the head has not moved past the checkpoint.
**(v0.6.14, N1.2)** verify also checks the compaction threshold: every
operation whose payload the cut removed sits at or below the registered
cut — one above it is a broken cell (a cut that went back, as engines
before v0.6.14 accepted), and `mismatch` names it.
JSON: `{ops, replay, hash_chain_ok, replay_ok, fts_ok, mismatch,
phantom_purged, declared_corners, derived_with_rules, awaits_catch_up,
coverage, ok}` — `declared_corners`
(v0.6.14, N1.3) is prose, never a failure: the corners a migration
declared (today one kind: a cut that went back under the v0.6.13 engine,
with no copy file to rebuild some objects from); the human output prints
one line each — `coverage` lists the vector coverage per
model (`{model, state, covered, living}`; embeddings are derived data,
their absence is never a verification failure). The human output prints one
`vector coverage` line per model. **(v0.6.22) The audit never writes.**
The cell opens as it is (`Cell::open_as_is`): when its state was last
derived under older rules, the command says so and exits non-zero —
`derived_with_rules` (0: no numbered rules) and `awaits_catch_up` in
JSON, a human line — until the cell is opened for writing once (any
command that writes, or Homun), which rebuilds every note of the cell
from its operations (DESIGN § 4.3.1). **(v0.6.10, J2) verify is read-only**:
it runs inside a deferred transaction that always rolls back, and when the
cell holds «phantom» notes — a living row on a purged id, written by the
v0.6.7/v0.6.8 engines — it NAMES them (`phantom_purged`), the outcome says
the cell needs repair, and not one byte moves. The phantom is content the
user wrote after the purge (a reimport, a backup): the rule forgot the id,
not the text.

### `repair` (v0.6.10)
The explicit step verify asks for. For each phantom, in its own
transaction (an interruption leaves every note either as it was or
repaired, never halfway): the content of the living row goes to a note
with a NEW id, with a normal `put` (actor `engramma:repair`); then the
forgetting rule applies to the old id — state rows, closure over the
conflict copies, log scrub, `secure_delete`. The same call settles the
rows the v0.6.9-or-older engines wrote with halves that no longer replay
(the resurrected `supersedes` of a decide over a purged proposal): the
co-objects re-derive, and verify is green after. JSON:
`{moved: [{old, new}], verify_ok}` — the map goes to the CALLER (Homun's
references) and is saved nowhere: the forgotten id must not stay written
anywhere new. The human output prints `id8 → id8` per note.

### `--version` (v0.6.10)
Prints the version, the **commit** the binary was built from (with the
`-dirty` mark when the tree was not clean) and the cell **schema** it
supports: `engramma 0.7.4-beta.1 (commit 05f7917, schema 24)`. The JS bench
compares this line with the addon's own build and refuses to run when
they disagree — a test that passes or falls according to which binary
lies around in `target/` measures nothing.

### `search TEXT` (v0.2)
Options: `--mode text|vector|hybrid` (default: `hybrid` when the cell has a
`ready` embedding model matching the configured embedder, else `text`),
`--with-docs` / `--no-docs` (when `--cell` is omitted and at least one
documents cell exists, `--with-docs` is active by default and merges results
across the memory cell and every documents cell by score, attaching `kind`,
`cell`, `cite`, and `citation` to `passage` hits),
`--fusion rrf|convex-0.3|convex-0.5|convex-0.7` (a `convex-mm-`/`convex-th-`
prefix picks the cosine normalisation: min-max over the candidates, or the
theoretical −1..1 limits),
`--tau` (abstention floor for vector-only results, default 0.30),
`--strict` (drop `support: "weak"` results: vector-only with a thin
cosine margin — near in meaning, unconfirmed by any discriminative text
match), plus the v0.1 options (`--k`, `--hops`, `--as-of`, `--tag`,
`--type`, `--include-quarantined`, `--lang`).

JSON adds `mode`, `embed_ms`, `search_ms`, and per hit: `raw_score` (before
the display normalisation — the top hit is not always "1.0 of something")
and the new explain fields (`support` is `"strong"`/`"weak"`):

```json
{ "query": "...", "mode": "hybrid", "embed_ms": 8.2, "search_ms": 3.1,
  "hits": [
    { "score": 1.0, "raw_score": 0.612,
      "explain": { "matched_terms": ["milan"], "bm25_rank": 1,
                    "semantic_rank": 2, "cosine": 0.8268,
                    "fused_score": 0.93, "lists": ["text", "vector"],
                    "winning_chunk": 0, "via": null,
                    "confidence": "stated", "valid_from": "2026-09-01",
                    "valid_to": null, "source": "user" },
      "note": { ... } } ] }
```

Human output prints lists, ranks, cosine and the winning chunk.

### `model list|pull ID|use ID` (v0.2)
`list` shows the known models (builtin + user folders with their own
`manifest.json`), their size, whether they are downloaded, and their state
in this cell (`building|ready|retired|—`). `pull` downloads the pinned
revision and verifies each file's sha256 before renaming it into place (a
failed check leaves no partial file). `use` registers the model in the
cell as `building` — the blue/green switch — and writes `<root>/config.json`
for the builtin kind. Remote embedders are configured by writing the file
by hand:

```json
{ "embedder": { "kind": "ollama", "model": "nomic-embed-text",
                 "url": "http://127.0.0.1:11434", "dim": 768 } }
{ "embedder": { "kind": "http", "model": "text-embedding-3-small",
                 "url": "https://api.example.com", "token_env": "MY_TOKEN",
                 "dim": 1536 } }
```

JSON `list`: `{model_root, models: [{id, model_id, dim, max_tokens, bytes,
downloaded, state}]}`; `use`: `{model, state: "building", config}`.

### `embed [--all]` (v0.2)
Embeds the pending notes with the configured embedder, in batches, and
promotes a `building` model to `ready` when its coverage reaches 100% (the
old model retires and its vectors are deleted, in one transaction).
`--all` re-embeds every living note. JSON: `{embedded, pending, promoted?}`.
`add` and `import` run the pass automatically (`--no-embed` skips it: the
notes stay pending).

### `recover-archive BACKUP [--apply]`

Specify a new destination with `--root`. Preview first. Use a trusted,
stopped backup. Applying verifies the staged data and suspends previous
access. The optional terminal review can grant selected permanent reads.
See [offline recovery](mcp.md#recuperare-una-copia-offline) for limits.

### `agent-key LABEL [--rotate]`

Print the private launch file path for an existing local agent. Rotation
invalidates previous launchers and subsequent calls from open sessions.
No permissions are granted.

### `mcp --cells a,b [--write a] --actor name --agent-key FILE`
Starts the read-only MCP server on stdio (the HTTP transport is a v0.5.2
flag of the same command, see below). Without `--cells` it refuses to
start (no cell would be exposed). `memory_search` joins the vector branch
automatically when the cell has a `ready` model matching the embedder in
`<root>/config.json`; without a configuration every search is the v0.1
text+graph one.

With `--follow-grants` (stdio only) `--cells` is where the server begins,
not its limit: a cell you grant to the `--actor` later, for reading or for
proposals, is served from the next call, with no restart of the assistant.
A revocation closes a cell at the next call either way.

### Models: where they live, and licences

`ENGRAMMA_MODEL_DIR` overrides the model root (default
`~/.cache/engramma/models`). The builtin Granite models are Apache-2.0.
EmbeddingGemma is supported only as a user folder with its own manifest
(its Gemma licence forbids bundling or auto-downloading the weights); no
test runs with it.

## v0.3 commands

### `engramma purge <id> --reason <why> [--yes]`

The right to be forgotten: the note, its versions, the edges it declares,
its vectors, its FTS row, the entities left with no references and the
tags no note carries anymore — all gone, plus the **payloads of its
operations** (log v2: the chain covers salted digests, not the bodies).
`secure_delete` zeroes the freed pages, the FTS `optimize` merges the
segments (the **stems** leave the index too) and a `VACUUM` rebuilds the
file: no byte — and no root — of the body survives in the cell. The
purge's own payload keeps only the id and the reason, never content.
`[[Mentions]]` of the note in OTHER notes stay (they are other notes).
**Exports made before the purge are outside the engine's control.**

v0.3.2: the cell remembers its views and the purge reaches every one of
them right away — the note's file AND every `.conflitto` copy of it go in
the same command (`Vault::forget_note`; the MCP server is read-only and
does not expose purge, but the call is there for when it does). A
`delete_note` (tombstone, reversible) does NOT remove conflict copies.

v0.4: a view has an **identity**, not a path. `vault init` writes a
`view_id` (ULID) into the folder's `engramma.json`; the cell binds its
`vault_views` row (and the view's file and conflict-copy rows) to that
id. Moving the folder and syncing from the new place UPDATES the root —
one view, not two — and a purge reaches the view at its new place. An
unreachable view keeps the purge pending (exit **5**,
`pending: ["vault"]`) **only while it still holds something of the note**
(a bound file or a conflict copy); the message says a view was
unreachable and offers both ways out — `vault sync` to reach it again,
`vault unbind` to detach it. A cell whose views cannot even be read is not
a completed forgetting either.

The WAL is truncated after the vacuum (`wal_checkpoint(TRUNCATE)`). When
another process holds a read transaction open, the truncation cannot
happen: the purge says so and exits with code **5** (`scrubbed: false`,
`pending: ["wal"]`); the checkpoint is retried on the next write and at
cell close, and `--json` carries the same fields. A failed `VACUUM` or
PRAGMA is an error, never a silent success.

### `engramma compact [--experimental] [--keep-last N] [--keep-snapshot]`

**(v0.6.15, F2) Sperimentale, dietro un interruttore esplicito.** Senza
`--experimental` (v0.6.19: la beta lo chiamava `--sperimentale`, che
risponde ancora) il comando rifiuta (exit 2) e dice perché: i difetti
dichiarati del taglio sono aperti
(`crates/engramma-core/tests/open-defects.txt`). La compattazione è
un'ottimizzazione — la manutenzione di una memoria che cresce — e finché
i suoi difetti sono aperti sta all'utente deciderla, non al motore. Il
binding JS chiede la stessa cosa all'apertura della cella:
`{ experimental: ['compaction'] }` (docs/node.md).

Registers a **checkpoint** and forgets the payloads up to `head − N`
(default `keep-last` 1000): the row records the head hash and the state
digest of the logical state at the head, **without a file** — the live
cell already is the durable state, and a second copy of it (the v0.3.1
snapshot) only served the full audit. The skeletons and the hash chain
stay whole; the last `keep-last` operations stay replayable;
`changes_since` below the cut answers `Compacted`. `verify` says what it
could check (`replay: chain only from seq N (compacted without a
snapshot)` in `replay`): the whole chain, every surviving payload's
digest, the derived indexes — but no from-zero replay is possible.

With `--keep-snapshot` the v0.3.1 behavior: `VACUUM INTO
<cell>-snap-<seq>.sqlite`, stripped to the **logical state** (payloads
up to the cut, vectors, model registry, vault bindings and FTS content
go). Only the **last** row stays, with or without a file: the latest
compaction replaces the previous one, and a compaction without the flag
deletes the file of the previous one. A later `purge` scrubs a snapshot
file (its row records the redacted digest with `redacted_by` naming the
purge, spec §6.4) and **nulls a checkpoint's digest** (it described a
state that contained the purged note).

**(v0.6.14, N1) The cut only goes forward.** A compaction asking a cut
BELOW the one already made does nothing: it prints
`no new cut: the cut stays at seq N` (JSON `"compacted": false`
with the true `cut_seq`) — not an error, so an automatic caller that
raises `keep-last` never fails. The same cut asked again keeps the
behavior it always had: the restart point is registered again, in the
form asked (a file snapshot becomes a checkpoint, and the other way
round).

`--json` carries `cut_seq`, `head_seq`, `head_hash`, `state_digest`,
`snapshot` (null for a checkpoint), `bytes_before`/`bytes_after` — the
latter measured over cell + WAL + snapshot files.

### `engramma vault init <dir> | sync <dir> [--allow-deletions] | watch <dir> | unbind <dir|view_id>`

The markdown view: `init` exports the cell into the folder; `sync` runs
one scan-based reconciliation and prints the report (new notes from
files, notes updated from files, files rewritten from the cell,
conflicts — the cell wins and the file's version becomes a
`<name>.conflitto-<ts>.md` copy — deletions, moves); `watch` reconciles
on filesystem events (500 ms debounce) and every 60 s, Ctrl-C exits. A
file is bound to its note by the `id` in the header, never by its path:
renaming or moving a file moves the note's binding. More than 20 files
(or 10% of the notes) vanishing at once stops the sync with an error —
an unmounted folder — unless `--allow-deletions`.

`unbind` (v0.4) detaches a view: the cell forgets it and ITS bindings
(files and conflict copies); the files stay on disk, they were never the
engine's. Accepts the folder or the view id — full, or its last 8
characters.

### `engramma consolidate [--limit N] [--json]`

Near duplicates (cosine ≥ 0.95 on the ready model AND entity Jaccard
≥ 0.5) and probable contradictions (same subject, same functional
relation — `lives_in`, `works_at`, `partner_of` — two destinations,
overlapping validity). Proposals only: the engine never merges. Not
exposed over MCP.

## v0.5 commands

### `engramma proposals [--state S] [--by ACTOR] [show|accept|reject|review]`

The queue of what the assistants proposed, and its decisions. Without a
subcommand: the queue (and the decided ones with `--json`), narrowed by
`--state pending|accepted|rejected|reverted` and `--by` (a proposer, exact
or prefix, e.g. `mcp:`). `show <id>`
is one proposal in full — note, proposer, decision, reviewer metadata.
`accept <id>` makes the note active and computes its vector right away
(v0.6.18, like `add` does; `--no-embed` skips it — the note waits for
`engramma embed`; `--edit` opens the text in `$EDITOR` before accepting),
`reject <id> [--reason WHY]` refuses it (the tombstone keeps the text,
the revert can undo), `review` retries the FAILED automatic reviews
(never the escalated ones) and embeds what it makes active.

### `engramma decisions [--by ACTOR] [--proposed-by ACTOR] [--since DATE] [--until DATE] [--state active|reverted]`

The decisions registry: who, when, what, why. `--by` takes an exact
actor or a prefix (e.g. `reviewer:`); dates are `YYYY-MM-DD`, `--until`
inclusive. `--proposed-by` (v0.6.18) narrows to the decisions taken on
the proposals of that actor (exact or prefix, e.g. `mcp:claude-code`):
look before you undo.

### `engramma revert [DECISION] [--by ACTOR] [--proposed-by ACTOR] [--since DATE] [--until DATE] [--dry-run] [--yes]`

Cancel decisions — the git revert of the registry. By decision op id
(or its last-8 prefix), or in bulk with `--by` (every decision of that
actor, prefix) narrowed by `--since`.

Who DECIDES and who PROPOSES are two different people: a decision is
signed by its decider (`user@cli`, `reviewer:<name>`), and an `mcp:`
actor only ever proposes — `--by mcp:…` would select nothing, so it is
a usage error (v0.6.18). To undo what an assistant filled the queue
with, `--proposed-by mcp:claude-code` selects every decision taken on
that actor's proposals (exact or prefix), combining with `--by`,
`--since` and `--until`; `--dry-run` previews, the `[y/N]` prompt
confirms (`--yes` skips it). The decisions whose content was purged
keep counting among the `purged` — cancelled in the log, nothing comes
back.

A decision another correction stands on is not reverted before that
one (v0.6.18), like a commit in git: if C corrects the note P made
current, reverting P's decision is a conflict that names C — revert C
first. In bulk the run goes newest first, so a filter that selects
both undoes both, and `--dry-run` says so.

### `engramma policy show|set`

The cell's policy: who may propose, how far the machine may go.
`set write=… reviewer=… min_confidence=… kinds=a,b
allow_supersede=… max_auto_per_hour=…` — from a human surface only:
here, or the Settings of the app (v0.7.1, signed `user@app`,
[serve.md](serve.md)); never from MCP, never from a tool.

### `engramma review [--port N] [--open]`

The local review page: the queue, the decisions, the notes. Serves on
127.0.0.1 only (any free port by default), `--open` opens the browser
at the printed address, Ctrl-C stops it.

## v0.5.2 commands

### `mcp --http 127.0.0.1:8787 --public-url https://memoria.example.net [--cells a,b] [--write a] [--allow-dcr] [--compat chatgpt]`

The HTTP transport (see `docs/http.md`): the loopback listen address is
mandatory and only loopback is accepted; `--public-url` (https, no query,
no fragment) is the address the tunnel publishes and every OAuth URL is
derived from it. `--write` names the cells that accept proposals (a
subset of `--cells`) — but there is **no `--actor`** here: over HTTP the
proposing actor is the grant's label (`mcp:<label>`), chosen when you
approve the connection. `--allow-dcr` turns on RFC 7591 dynamic
registration (deprecated by the spec; off by default), `--compat chatgpt`
adds the fixed-schema `search`/`fetch` wrappers. Every request to `/mcp`
wants a bearer token; the access log on stderr carries time, grant id,
MCP method, tool, status and duration — never tokens or note text.
SIGINT/SIGTERM cancel the transport, drain the listener and close the
cells.

### `engramma oauth pending | approve | deny | grants | revoke | log`

The human surface of the HTTP authorization flow (state in
`<root>/oauth.db`, 0600):

- `pending` — the requests waiting for you: code, client, redirect host,
  scopes, age.
- `approve <XXXX-XXXX> --label chatgpt [--cells a] [--scope memory:read]
  [--yes]` — the code is the one the **user's browser** shows. The label
  (`[a-z0-9-]{1,32}`) becomes the actor `mcp:<label>` of the proposals;
  `--cells`/`--scope` only restrict what the server offers (a cell the
  server does not offer is a usage error). Before the confirmation the CLI
  prints the client's host and the redirect's. The code may be typed in
  lowercase and without the dash. A label belongs to one **live**
  connection at a time: after `revoke` (or the 90-day expiry) the same
  label can be approved again for the reconnection.
- `deny <XXXX-XXXX> | --all` — refuse it, or every pending request at
  once (the flood answer: the waiting pages redirect each client away
  with `access_denied`).
- `grants` — label, client, cells, scopes, creation, last use, standing.
- `revoke <label> | --all` — the tokens die at their next request (by
  label: the live grant under that label).
- `log` — the event history: approvals, refusals, revocations, reuse
  alarms, rejected clients. No secrets, no note text.


## `engramma devices` (v0.6.1)

- `init` — crea `device.key` (o mostra l'esistente) e il primo dispositivo dell'elenco
- `invite [--name <name>] [--relay <url>|--no-relay]` — lega l'endpoint, stampa il biglietto con l'indirizzo vero e resta in attesa (10 minuti, un uso); SPAKE2 sul segreto, conferma di chiave RFC 9382, sei cifre su entrambi gli schermi. `--name` (predefinito `laptop`) nomina questo dispositivo quando l'elenco nasce qui (v0.6.2)
- `code [--name <name>] [--relay <url>|--no-relay]` — apre il canale sul nodo cieco e stampa il codice breve (`7-tigre-lago`); dopo le sei cifre un biglietto fresco passa sigillato nel relay e l'ingresso corre in diretta. `--name` come sopra (v0.6.2)
- `join <ticket-or-code> --name <name> [--relay <url>|--no-relay]` — l'ingresso (biglietto in diretta, codice tramite il nodo); le sei cifre si confermano su entrambi
- `list` — nome, id corto, ultimo contatto, epoche
- `remove <name>` — la `remove` firmata con la radice e il conto dell'insieme accettato, l'epoca nuova di ogni cella condivisa, le chiavi avvolte per i rimasti; tutto raggiunge gli altri alla sessione successiva. Ciò che il rimosso aveva lo tiene
- `log` — il registro dell'elenco, con le firme

## `engramma sync` (v0.6.1)

Un solo servizio per radice (v0.6.2): un lucchetto esclusivo (`<radice>/sync.lock`) copre `serve` e ogni `run`; un secondo rifiuta con una riga dedicata e uscita 7.

Dalla v0.7.0 ogni sessione riconcilia anche **le concessioni** (`grants.db`): dopo l'elenco dei dispositivi e prima delle celle, così una revoca scritta su un dispositivo raggiunge gli altri (e l'abbinamento porta l'insieme intero al dispositivo nuovo).


- `share <cell>` — `adopt` + epoca 0; dopo la conferma la cella viaggia verso tutti i dispositivi
- `unshare <cell>` — smette da qui; le copie altrove restano (e lo dice)
- `run [--relay <url>|--no-relay]` — una passata con ogni dispositivo vivo raggiungibile e il nodo cieco configurato, poi esce; il riepilogo JSON dice inviate/ricevute/rifiuti/conflitti/frontiera per cella, e per dispositivo se la sessione è avvenuta e per quale strada (`diretta` o `relay` in JSON — valori stabili, restano italiani; sulla riga per umani `direct`) — un irraggiungibile è una riga, non un errore
- `serve [--relay <url>|--no-relay]` — in ascolto (ALPN `engramma/sync/13`), cancello all'accettazione, sincronizza a ogni scrittura locale (rimbalzo 2 s) e ogni 5 minuti; stop pulito su SIGINT/SIGTERM; convive con un altro processo che scrive sulla stessa radice. La scelta del relay si salva nella radice: la si dà una volta, non a ogni avvio (un flag esplicito vince)
- `status` — per cella: dispositivi, ultima sessione, operazioni non ancora confermate altrove, frontiera stabile, epoca; e (v0.6.22) gli oggetti che **aspettano** (`waiting`): un'operazione arrivata che poggia su ciò che un altro dispositivo non ha ancora mandato — una patch prima della sua put, un ripristino prima della fotografia della sua versione — è registrata e si applica quando quella arriva; sulla riga compare solo se ce ne sono, in `--json` sempre (`waiting` per cella, e `waiting_objects` con oggetto e operazione)

## `engramma conflicts` (v0.6.4)

The conflict copies to resolve: who lost, when, in quarantine or not —
the copy is a note, read it with `get`.

- `show <cell> <copy>` (v0.6.5) — una copia per intero: il corpo
  dell'originale, il corpo alla biforcazione e il corpo della copia —
  anche per una copia in quarantena, che `get` non mostra mai; una copia
  inesistente o chiusa risponde «is not an open conflict copy»
- `resolve <copy> --keep original|copy|merged [--body-file <f>]` — la
  risoluzione: `original` tiene l'originale (la copia va via), `copy` fa
  vincere il corpo della copia, `merged` prende la fusione a mano da un
  file (`-` = stdin)

## `engramma mailbox` (v0.6.1)

- `serve --root <dir> [--relay <url>|--no-relay]` — il nodo cieco in esecuzione (ALPN `engramma/mailbox/3`, ritenzione 180 giorni): stampa il proprio biglietto, deposito/enumerazione/consegna, purge firmata, incontro dei codici
- `add <node-ticket>` — registra il nodo e gli consegna l'elenco firmato
- `status` — ultimo contatto, buste conservate (conteggio e byte, chiesti al nodo), ritenzione
- `remove` — la radice lo dimentica

Ogni comando accetta `--json`. Gli errori non contengono testo di note.

## v0.7.0: le concessioni (`engramma grants`)

**Chi può fare che cosa su quale cella** (DESIGN § 8.7). Le concessioni
sono atti firmati in un registro per radice, `<radice>/grants.db`, che
`init` crea (e una radice di prima riceve al primo accesso della CLI, del
binding o dell'MCP): il primo atto è la concessione di base del preset
«personale libero» — gli attori dell'host leggono, propongono, scrivono
e cancellano su ogni cella, mai `manage` né `share`. Le azioni si
chiamano `read`, `propose`, `write`, `delete`, `share`, `manage` (valgono
anche le parole italiane degli atti: `leggi`, `proponi`, …).

- `list [--on <cella>] [--tool <etichetta|tool:id> | --host <attore> | --all-hosts] [--json]` — le concessioni (per id, soggetto, cella, azioni, se è in vigore, i tratti), il preset e le richieste aperte
- `tools [--json]` — gli strumenti collegati: id (la chiave pubblica), etichetta, l'attore con cui firmano le operazioni (`mcp:<etichetta>`), la provenienza
- `tool add <etichetta> [--json]` — collega uno strumento a mano: stampa l'id e l'attore
- `concede (--tool … | --host <attore> | --all-hosts) [--on <cella>] --actions read,propose,write,delete [--until YYYY-MM-DD | +30d | +12h | never] [--note <perché>] [--json]` — dà le azioni su una cella (su ogni cella senza `--on`), con o senza scadenza. `manage` e `share` sono del solo proprietario: nessun atto li dà
- `restrict <id> [--actions …] [--until …] [--note …] [--json]` — restringe una concessione: meno azioni, una scadenza più vicina; mai allarga (l'atto che lo farebbe è rifiutato, uscita 2)
- `revoke <id> [--note <perché>] [--json]` — la concessione nominata è senza effetto da ora; `revoke (--tool … | --host … | --all-hosts) [--on <cella>]` — tutto ciò che un soggetto ha (su una cella, o su ogni cella). Il preset «gestisci i permessi» è `revoke --all-hosts`; tornare a «libero» è `concede --all-hosts --actions read,propose,write,delete`
- `request (--tool … | --host … | --all-hosts) --on <cella> --actions … [--until …] [--note …] [--json]` — chiede per conto di un soggetto (è ciò che `memory_request_grant` scrive dall'MCP); `queue [--json]` — le richieste aperte; `answer <richiesta> [--until …] [--note …] [--json]` — concede ciò che chiedeva e la chiude; `deny <richiesta> [--note …] [--json]` — dice no e la chiude
- `explain <attore> <cella> [--actions …] [--json]` — che cosa dice il giudice **adesso** per un attore su una cella (tutte e sei le azioni senza `--actions`): `allow`/`deny` per azione, in `--json` anche le parole del perché. L'attore come lo nominano le operazioni: `mcp:<etichetta>`, `tool:<id>`, `homun:bot-7`, `user@cli`. Un'etichetta che sembra una persona e non lo è (`user:gaia`: la classe umana è `user`, `<qualcosa>:user`, `user@<qualcosa>`) ha una riga prima delle risposte — in `--json`, il campo `note` — che dice che è un agente: una superficie la rifiuta come errore d'uso, e il giudice risponde per un agente

**`NOT_GRANTED` (uscita 8).** Ogni scrittura è giudicata alla creazione,
prima che l'operazione esista: un'azione che l'attore non ha sulla cella
risponde `NOT_GRANTED: not granted: …` e non scrive nulla — anche la
scrittura di chi ha solo `propose` (le parole dicono di usare
`propose`). Gli attori `engramma:` e `reviewer:` sono del motore: la CLI
li rifiuta come errore d'uso (uscita 2), mai come permesso negato.

**La CLI scrive come una persona.** Dalla v0.7.0 ogni operazione della
CLI porta l'attore `user@cli` (prima `cli` e `cli-user`, che il giudice
delle concessioni avrebbe rifiutato come mano di agente in `confirm` e
`policy set`); la vista markdown scrive `user@vault`, la condivisione in
sync `user@sync`. Le operazioni di prima restano come erano.

**MCP.** Stdio richiede nome e credenziale anche nel preset libero.
Il primo avvio non modifica il registro. HTTP usa la concessione OAuth
e il client associato. Gli strumenti MCP possono chiedere nuovi diritti,
la decisione spetta al proprietario.

**Un attore che sembra una persona e non lo è** (`user:gaia`, tappa 3):
la classe umana è `user`, `<qualcosa>:user`, `user@<qualcosa>`; `user:x`
non lo è, e la CLI lo rifiuta come errore d'uso (uscita 2) con le tre
forme nel messaggio. Le operazioni di prima restano come erano.

## v0.7.0.1: connect

### `engramma connect [--client a,b] [--cells c,d] [--propose] [--hooks] [--yes] [--dry-run] [--status]`

A new entry lists default unless you name other cells. With `--yes`,
specify both `--client` and `--cells` to approve access in the free
preset. Otherwise new entries request access and await review.
Include document cells explicitly. Use --propose for proposals on memory
cells. Existing cell policies still apply. The selected client might send
data to remote models. A new identity starts without access until the client
entry has been verified. A failed operation may leave an inactive identity.
Use grants explain to inspect effective rights.

For a linked local tool, preview with
`engramma grants profile autonomous --tool cursor --on default,docs --except docs=consultation`.
Repeat with --apply to replace grants in those cells. Choices are consultation
(read), collaborative (also propose), autonomous (also add, update and importpdf). Exceptions
also accept `deny` and `inherit`. Use `--all-future` for current and future
cells. Profile changes retain named exceptions and selective revocations.
Use `--except default=inherit` to remove an exception deliberately. The
app replaces the full scope. Check current and planned rights before saving.
Profiles do not change the MCP entry or cell policy.

Local memory cells also accept `add`, `update`, `addonce`, `updateonce`
and `proposeonce` as exceptions. Each includes persistent read access.
A proposal attempt is spent before duplicate detection. A direct note
write reserves its use immediately before commit. A failed commit can cost a use. Reapplying a profile preserves an outstanding
single use and does not renew a spent one unless explicitly selected.
Use `readonce` on either kind of cell for a single search or get attempt,
`importpdf` on a document cell for read and approved PDF intake,
`importdocs` for read and approved mixed-format intake, or `trash`
on a memory cell for read and recoverable deletion. The owner uses
`recover ID VERSION` with the last active version from `history ID`.
Only `grants concede --tool cursor --on NAME --actions createcell` explicitly
authorizes creation of an empty memory cell by that name. A full rollback
can restore old permissions. Review grants before restarting clients.
For mixed folders, review `engramma grants profile consultation --tool cursor --on docs --except docs=importdocs`
and repeat with `--apply`. The folder must also allow all formats. Choose
**All supported formats** in Documents or add `--all-formats` to
`local-source allow`. Existing folders stay PDF-only. Read access covers all
saved documents in the cell, even after unlinking. Use separate cells for
different readers. These grants apply to local stdio import only.

See [local stdio writes](mcp.md) for the separate connection flags.

| id | found by | a new entry is written | the entry is read from |
|---|---|---|---|
| `claude-code` | `claude` in the `PATH` | `claude mcp add --scope user engramma -- …` | `~/.claude.json` → `mcpServers` |
| `claude-desktop` | `~/Library/Application Support/Claude/` | by connect, in the file | `…/Claude/claude_desktop_config.json` → `mcpServers` |
| `cursor` | `~/.cursor/` | by connect, in the file | `~/.cursor/mcp.json` → `mcpServers` |
| `vscode` | `code` in the `PATH`, when it is VS Code's own — Cursor installs a `code` of its own, and that one is not | `code --add-mcp '<json>'` | the user profile's `mcp.json` → `servers`; also `~/.copilot/mcp-config.json` → `mcpServers` |
| `codex` | `codex` in the `PATH` | `codex mcp add engramma -- …` | `~/.codex/config.toml` → `[mcp_servers.engramma]` |
| `gemini` | `~/.gemini/`, or `gemini` in the `PATH` | `gemini mcp add --scope user engramma <engramma> -- mcp …`, or by connect in the file when the CLI is not there | `~/.gemini/settings.json` → `mcpServers` |
| `opencode` | `opencode` in the `PATH` | `opencode mcp add --global engramma -- …` | `~/.config/opencode/opencode.json(c)` → `mcp.servers` |

`CLAUDE_CONFIG_DIR` and `CODEX_HOME` are followed when they are set: the
files of Claude Code (its hooks included) and of Codex are then read, copied
and written there. Run `disconnect` with the same variable.

The entry is
`<binary> mcp [--root <root>] --cells <cells> [--write <cells>] --follow-grants --agent-key <file> --actor <id>`:
the binary is this one, canonical and absolute. `--root` is there when the
root is not the default one (`--root` or `ENGRAMMA_ROOT`): a client does
not inherit this shell's variables.

What happens, in order:

1. **Read.** Every client found, with the entry it holds. Nothing is written.
2. **Ask.** On a terminal: the list to tick — the clients already connected
   stay out — then one question. An entry that differs from what `connect`
   writes today (another binary, other arguments, an entry of before
   without `--actor`) is shown old → new and replaced only on a yes of its
   own. With `--client` there is no list. With `--yes` there is no question.
   **Without a terminal and without `--yes`, `connect` prints the plan and
   exits with 2: nothing is written.** `--json` never asks.
3. **Link.** Reserve a new identity without access. Under
   «gestisci i permessi» nothing is granted implicitly: the tool asks, and
   the line says to answer with `engramma grants queue`.
4. **Write.** Through the client's CLI when there is one — with an argv,
   never a string for a shell — else in the file, surgically: only the
   `engramma` key of the container of the servers is touched, the other
   servers keep their values and their order, the file keeps its
   indentation. A copy `<file>.bak` is made first (also before a client's
   CLI writes over a file that is there). The write is a temporary file in
   the same folder and a `rename`; a symlink is followed and stays. **A
   file that is not plain JSON — a comment is enough — is never
   rewritten**: `connect` says which file and why, and shows the block to
   paste by hand. Use --hooks to add the two Claude Code hooks.
5. **Prove.** Activate initial rights only after verifying the entry.
   An entry the CLI says it wrote and `connect` cannot read back
   (`"verified": false`) gets no new right: the line gives the command to
   run once you have checked it. The comments of OpenCode's configuration
   are read past, so they do not prevent the proof. A replacement whose
   `add` fails puts the entry of before back.
   A CLI that fails, that exits 0 without writing what was expected, or
   that does not end within 120 s is said with its own words, and the
   others go on. What counts is the file: when the entry is there as it
   should be, the client is connected and the failure is a note.

The entry follows the grants: a memory you give this assistant later is
there with no restart. An entry of an earlier version stays within its
`--cells` until you run `connect` again and restart the assistant once.

Reconnecting may narrow permissions. Include the intended cells and
--propose each time. A cell granted apart from `connect` is not taken back
by leaving it out: use `grants revoke`. Reconnecting does not restore
withdrawn grants.
A new root with proposals enabled uses confirm. Existing policies are preserved.

The summary says, for each client, whether it is connected, how (the CLI,
or the file — with the path of the copy), and whether the app wants a
restart (Claude Desktop does: it reads its configuration at start).

`--dry-run` shows what would change — the command a CLI would run, the
`diff -u` of a file, the hooks of Claude Code — and writes nothing, not
even the data root. When the data root does not exist, `connect` creates
it as `init` does and says so; no other cell is born: a `--cells` name
that does not exist is a usage error.

Use --no-hooks to remove existing hooks. Omitting both options leaves them alone.

**Exit codes**: `0` done, or nothing to do; `2` a usage error, or no
terminal to ask on (nothing written), or the question declined; `4` at
least one client was not connected — the lines above say why.

### `engramma connect --status`

What is connected, for every client found on this computer: with which
identity (`mcp:<id>`, or «anonymous (before 0.7.0)» for an entry without
`--actor`), what the tool holds, whether the entry still points at a
binary that exists («binary gone», with the command that mends it), and
where the entry is. It reads: no CLI runs, no data root is born. For
Claude Code the line ends with whether the hooks are there: `hooks: on`
(both), `hooks: SessionStart only`, `hooks: off`, or `hooks: unknown`
(`~/.claude/settings.json` cannot be read). The first
line says the version. The second says whether it is the latest: from the
file of the update check when one completed within the day, asked now
otherwise (at most 1.5 s; never when the check is off) — `update: 0.7.1
is out (you have 0.7.0-beta.3) — run: engramma self update`, `update:
0.7.0-beta.3 is the latest`, `update: check off, …` or `update: could not
check: …` (below, [the notice](#the-notice-of-an-update)).

Claude Code keeps a **local** scope for every project: an `engramma` entry
there — what `claude mcp add` writes without `--scope user` — wins, in that
project, over the user-scope one `connect` writes. `connect` and `--status`
say so, with the projects and the `claude mcp remove engramma` to run in
each (`also_in` in the JSON), and never touch them.

### Claude Code: the hooks

Claude Code keeps a memory of its own, in files, and its system prompt
sends «remember this» there: the `instructions` of an MCP server weigh
less. So `connect` gives Claude Code two **hooks** — commands Claude Code
runs by itself, in `~/.claude/settings.json` — that put Engramma in front
of that memory. Both run the same binary, `engramma hook claude-code
<event>`, a command a program reads (hidden from `--help`), and are in
force from the next session of Claude Code.

- **`SessionStart`** — on `startup`, `clear` and `compact`; a session
  resumed keeps the context it had — puts two things in the context, before
  the first prompt. The **rule**: a fact to remember goes to Engramma with
  `memory_propose`, never to the file memory — that stays for the working
  notes about code and how to work; a correction is a proposal with
  `supersedes`; look at the index before answering, `memory_search` for
  the rest. And an **index** of the notes.
- **`UserPromptSubmit`** adds one line, only when the message asks to
  remember (it, en, fr, de, es, pt): «If the user is asking you to
  remember a fact for later, propose it to Engramma with `memory_propose`
  … If it is only an instruction for the current task, ignore this note.»
  The words of a session of code — *save this file*, *don't forget the
  tests*, *note that this fails* — are not requests to remember, and add
  nothing.

What enters the index:

- only **active** notes — never one in quarantine, superseded or deleted;
- only the cells the entry exposes (`--cells`: the `default` cell) that
  `mcp:claude-code` may **read**: a cell its tool holds nothing on stays
  out;
- the notes of the project first — the name of the folder Claude Code
  starts in, and of its git repository (`origin`; a folder that says no
  project, like `src` or `Documents`, says nothing) — then the most
  recent ones;
- at most **40 lines and 2000 characters** (about 500 tokens), one line
  per note, `id8 · title — first line of the body`; the line after says
  how many are left out: `(40 of 212 active notes; use memory_search for
  the rest)`.

A hook and the entry always point at the same memory: the binary, the
root and the cells are the entry's own. A hook is Engramma's when its
`command` contains ` hook claude-code session-start` or
` hook claude-code user-prompt-submit` (an `atuin hook claude-code` is not): `connect` replaces those — one
per event — and never touches the hooks of another plugin, Superpowers
included; the file is written like the clients' (a copy
`settings.json.bak`, the whole file at once, read back before it is
called written).

**They never block Claude Code.** Whatever is wrong — no data root, no
registry, a cell that cannot be read, a stdin that is not the event — the
hook exits `0`: the rule alone for `SessionStart`, nothing for
`UserPromptSubmit`, and a line `engramma hook: …` on stderr says why. It
never writes: no registry, no device key, no note. The search behind the
index is text only (BM25 + graph): no embedding model is loaded, no
update check runs.

To do without them: `engramma connect --client claude-code --no-hooks`
(the entry alone, and the hooks of Engramma's taken away), or
`engramma disconnect claude-code`. `engramma connect --status` says
whether they are there (`hooks: on`). The file memory of Claude Code is
not cancelled: it stays, for what it is for — its working notes about code
and how to work.

### `engramma disconnect <client>`

Takes the client's entry away — by its CLI when it has a remove
(`claude mcp remove --scope user engramma`, …), else from the file,
surgically, with a copy — and revokes everything its tool holds, on every
cell; its open requests are closed. The concessions die even when the entry
could not be taken (a file that is not plain JSON): said, with the way.
For Claude Code the hooks of Engramma's go with the entry, and only those,
with a copy of `~/.claude/settings.json`: a group left with no hook goes,
and so does a `hooks` key left empty; when they stay, the line says why.
A client removed from the computer before Engramma is looked for in its
files too.
Exit `2` an id `connect` does not know, `3` a client that is not on this
computer and left nothing of Engramma's in its files, `4` the entry stays — or the hooks of Claude Code do. Connecting
the client again links its tool again, and writes its hooks again.

### JSON

`connect --json` — with `--yes`, with `--dry-run`, and on the exit 2
without a terminal (the plan: `result` is `planned`):

```json
{ "root": "/home/you/.engramma", "created_root": false,
  "binary": "/home/you/.cargo/bin/engramma",
  "cells": ["default"], "propose": true, "dry_run": false,
  "policy": { "default": "off" },
  "clients": [
    { "id": "cursor", "name": "Cursor", "selected": true,
      "action": "connect", "result": "done", "via": "file",
      "file": "/home/you/.cursor/mcp.json",
      "backup": "/home/you/.cursor/mcp.json.bak",
      "replaced": false, "verified": true, "note": null,
      "before": null,
      "after": { "command": "/home/you/.cargo/bin/engramma",
                 "args": ["mcp", "--cells", "default", "--write", "default",
                          "--agent-key", "/private/path/to/key", "--actor", "cursor"] },
      "identity": "mcp:cursor", "grants": { "default": ["read", "propose"] },
      "asked": [], "restart": false, "error": null, "by_hand": null } ] }
```

- `action`: `connect`, `replace`, `up-to-date`, `refuse`.
- `result`: `done`, `up-to-date`, `failed` (tried, and it did not go),
  `refused` (connect would not touch the file), `planned`, `left-alone`
  (its replacement was declined), `not-selected`.
- `policy`: the cells whose policy is `off`, or that `connect` opened
  (`confirm`) in this run, when the assistants may propose.
- `before`: the entry as it was — a local server's `command` and `args`,
  or what sat under the name. `error` and `by_hand` when it did not go;
  `asked`: the cells the tool asked for, under «gestisci i permessi».
- `hooks`: Claude Code alone carries it — `{ "result", "file", "backup",
  "error", "by_hand" }`, the hooks in `~/.claude/settings.json`.
  `result` is `written` (with the copy in `backup` when the file was
  there), `up-to-date`, `planned`, `failed` (`error` says why,
  `by_hand` the block to paste), `left-alone` (their own question was
  answered no) or `off` (`--no-hooks`: `file` and `backup` when some were
  taken away). No other client has the key.

`connect --status --json`:

```json
{ "version": "<this version>", "binary": "/home/you/.cargo/bin/engramma",
  "root": "/home/you/.engramma", "cells": ["default"],
  "update": { "state": "outdated", "current": "0.7.0-beta.3",
              "latest": "0.7.1", "tag": "v0.7.1",
              "sync_rules_change": null, "checked_at": 1790000000,
              "reason": null },
  "clients": [
    { "id": "cursor", "name": "Cursor", "connected": true,
      "identity": "mcp:cursor", "anonymous": false, "binary_exists": true,
      "entry": { "command": "/home/you/.cargo/bin/engramma", "args": ["…"] },
      "file": "/home/you/.cursor/mcp.json", "via": "file",
      "how": "~/.cursor/mcp.json",
      "grants": { "default": ["read", "propose"] }, "error": null } ] }
```

`hooks` is there only where Claude Code is: `{ "file", "events", "error" }`
— the events that hold a hook of Engramma's (`SessionStart`,
`UserPromptSubmit`), and why the file cannot be read, when it cannot.
`grants` is `null` without a data root, or for an anonymous entry. `update`
is one shape, whatever was learned: `state` is `outdated`, `current`, `off`
(the check is off: `reason` says by what) or `failed` (nothing was learned
now and no check completed within the day: `reason` says why); `latest`,
`tag` and `sync_rules_change` are `null` at the newest and when nothing is
known; `checked_at` is when the answer was learned, in seconds of the Unix
epoch.

`disconnect <client> --json`: `{ "client": "cursor", "entry": "removed",
"how": "…", "file": "…", "backup": "…", "grants": "revoked", "error": null }`
— `entry` is `absent` when there was none, `failed` when it stays;
`grants` is `revoked`, `held nothing` or `nothing to revoke`. For
`claude-code` five keys more: `hooks` is `removed`, `absent` or `failed`
(`hooks_error`, `hooks_by_hand`), with `hooks_file` and `hooks_backup`.

In the JSON every path is absolute and real; the lines for a person write
them `~/…`.

## v0.7.0.1: self update

### `engramma self update [--check]`

From 0.8.0-beta.3, interactive `update`, `self update` and `app`
offer a [guided upgrade](mcp.md) for a stopped local v1 archive.
Stop clients, services, sync and automatic restarts first. Enter cancels.
Confirming permanently retires v1 after backup verification and activates
v2 at the same path. This happens before the update request, even if the
request subsequently fails. Review permissions and reconfigure connections,
settings and sync. Check-only requests skip migration. Scripts and JSON
cannot grant consent. After installing from an older CLI, run `engramma app`
in a terminal to start the upgrade.

Updates the binary with the release installer — the one of cargo-dist that
`curl … | sh` runs (`install-path = "CARGO_HOME"`: the binary is in
`$CARGO_HOME/bin`, and the installer leaves a receipt in
`~/.config/engramma-cli/engramma-cli-receipt.json`).

1. **What is out.** One `GET` to the releases API of GitHub — the same
   request the notice makes, so the two cannot disagree — asked now,
   whatever the file of an earlier check says. The release to install is
   the newest of the binary's channel that is newer than this one and
   carries the installer: a binary on a `-beta` follows the prereleases
   (while only `-beta` versions exist, everybody does), a binary on a
   stable version is offered stable versions only.
2. **The receipt.** axoupdater reads it. **No receipt** (`cargo install`, a
   build of a checkout): nothing is touched, and the command says why, with
   the two ways to take the new version — its installer, `cargo install`
   (exit `3`). **A receipt for another binary** (`target/debug/engramma`
   while `~/.cargo/bin/engramma` is the installed one): this one is left
   alone and that one is named (exit `2`).
3. **The install.** axoupdater downloads that release's
   `engramma-cli-installer.sh` — over TLS, from the address the API gives —
   and runs it with the install prefix of the receipt; the installer speaks
   for itself on the terminal. **The sha256 is the installer's check**: it
   downloads the archive and refuses it unless its hash is the one
   cargo-dist wrote into it for that release (`checksum = "sha256"` in
   `dist-workspace.toml`). Engramma verifies no hash of its own — one
   check, in one place. **On Windows** Engramma does this step itself:
   it takes `engramma-cli-<arch>-pc-windows-msvc.zip` and its `.sha256`
   from the same release, compares them, starts the new program once to
   read its version, and only then renames the old programs away and the
   new ones into their place, `engramma.exe` last. If a rename fails, those
   done are undone. An update that is stopped is run again. Assistants
   that are connected go on with the version they started, until they
   are restarted.
4. **The background service.** After the binary is replaced, if a
   background service is installed for this data root (`engramma service`),
   `self update` restarts it (`stop` + `start`) so it runs the new version
   right away, and prints `service: restarted · <label>`. When no service
   is installed yet and none was previously declined in `<root>/service.json`,
   `self update` offers to install it (using the newly replaced binary) on
   an interactive terminal (`stdin` and `stderr` are terminals, without
   `--json`, and not running as root, in `CI`, or inside a container):
   answering yes prints `service: on · <label> — it starts when you log in
   (engramma service uninstall takes it away)`; answering no remembers the
   choice in `<root>/service.json` so it will not ask again (Esc or Ctrl-C
   declines without saving); without a terminal (and without `--json`) it
   prints a one-line hint on stderr without installing or writing anything;
   if already declined or not applicable here, nothing extra is printed.

When the new version changes the sync rules — its notes carry
`sync-rules: <n>` with a number other than the protocol this binary speaks
(`sync/13` today) — this line comes before the install:

```
this version changes the sync rules: update every device
```

The other devices stop talking to this one until they are updated too.

`--check` says only whether a version is out: `engramma <new> is out (you
have <old>) — run: engramma self update`, or `engramma <old> is the latest`.

**Exit codes**: `0` at the newest, or updated; `10` a version is out
(`--check`); `2` this binary is not the installed one; `3` no receipt; `4`
nothing could be learned (no network, a rate limit) or the installer
failed — the lines say which. With `--json` the exit code stays, and the
answer is on stdout.

The switches of the notice do not touch these commands: who asks for an
update, gets a check.

### JSON

`self update --json` — `--check` too, with its exit code:

```json
{ "current": "0.7.0-beta.3", "latest": "0.7.1", "tag": "v0.7.1",
  "sync_rules_change": null, "outdated": true, "check": false,
  "updated": true, "receipt": true, "installed_binary": true,
  "installer": "https://github.com/homun-app/engramma/releases/download/v0.7.1/engramma-cli-installer.sh",
  "install_prefix": "/home/claudio/.cargo", "service_restarted": true,
  "service_installed": true, "error": null, "by_hand": null }
```

- `latest`, `tag`: `null` at the newest. `sync_rules_change`: the number the
  new release declares, when it is not the one this binary speaks.
- `outdated`: a release of the channel is newer. `check`: the run was a
  `--check`.
- `updated`: `null` until an install happened, `true` after.
- `receipt`: the installer's receipt is there (`null` until it was looked
  for, when nothing could be learned); `installed_binary`: it is for the
  binary that is running.
- `installer`: the shell installer of the new release; `install_prefix`:
  where the installer was told to put the binary.
- `service_restarted`: `null` until an update runs; `true` when an
  installed background service for this root was restarted after the
  update, `false` otherwise.
- `service_installed`: `null` until an update runs; `true` when a
  background service is installed for this root after the update (whether
  already present or installed during the update), `false` otherwise.
- `error`, `by_hand`: when the command stopped — why, and the commands to
  run by hand (the installer of the new release; `cargo install`).

### The notice of an update

On a terminal, at the end of an interactive command, when a newer release
is out:

```
engramma 0.7.1 is out (you have 0.7.0-beta.3) — run: engramma self update
this version changes the sync rules: update every device
```

The second line only when the move changes the sync rules. Its rules:

- **Only on stderr, and only if stderr is a terminal.**
- **Never** in `mcp`, `sync serve`, `review`, `serve`, `app`, `mailbox` or
  `self`, and never with `--json`: in those **no request is made at all**.
  Without a terminal neither: a script, a client or a server never finds
  Engramma on the network behind their back.
- **A completed check a day.** The answer stays in
  `<root>/update-check.json` (`0600`), and the commands after it read the
  file; twenty-four hours later a check runs again. The next request carries
  the `ETag` of the last answer, and a `304` brings no list.
- **In a process of its own, left behind by the command.** The command
  that starts a check waits nothing for it — a network that hangs makes no
  command slow — and says nothing yet: the check is the same one as
  `engramma self update --check`, on the same root, heard by nobody, and it
  ends by itself within 1.5 s. **The notice is for the command after**,
  which reads the file. A check that could not end (no network) leaves its
  start on record, and for an hour no other begins, so a network that hangs
  is not asked by every command.
- **Silent when it cannot know**: offline, a rate limit (403), an answer
  that is not the list. No output, no error, the same exit code.
- **Off** with `ENGRAMMA_NO_UPDATE_CHECK=1`, or `"update_check": false` in
  `<root>/config.json`. (`engramma model use` writes that file too, and
  keeps what else is written there; a file that is not JSON is left alone.)
- **What it sends**: the request, and nothing of yours — README, *What
  Engramma sends over the network*.

`engramma connect --status` says the same in its own words, and checks when
the file is stale.

`ENGRAMMA_UPDATE_API_URL` replaces the base of the API
(`https://api.github.com`): **the tests alone set it**, to speak with a
server of theirs on the loopback (`http://127.0.0.1:PORT/api/v3`). In the
same proofs, axoupdater is told by its own `ENGRAMMA_CLI_INSTALLER_GHE_BASE_URL`
(its variable for a GitHub Enterprise).

## v0.7.4: setup

### `engramma setup [--yes] [--no-model] [--propose]`

The first run, guided: the memory, the assistants, the search model. It is
what the short installer of homun.app launches at its end:

```sh
curl -LsSf https://homun.app/engramma/install.sh | sh
```

That script runs the release installer of the current version (its
sha256 check and its receipt are the release's), then hands the terminal
to `engramma setup` — it reads the keys from `/dev/tty`, since the pipe
feeds `sh`. Without a terminal (CI, a container) it prints the command to
run and exits `0`; `sh -s -- --no-setup`, or `ENGRAMMA_NO_SETUP=1`,
installs without the setup. The release installer alone (the GitHub URL
of the README) does not run it: then run `engramma setup` yourself. It can be run again
whenever you like, and says in one line what is already in place — it
never asks about a step that is done.

The steps, in order, each complete in itself (interrupted, what is done
stays):

1. **The memory.** If the data root is not there, `setup` creates it as
   `engramma init` does. Connections read default. Pass --propose to
   enable proposals. Existing cell policies are preserved.
2. **The assistants.** The engine of `connect` (detection, plan, write,
   verify) with the same list; the assistants already connected sit in an
   `Already connected` step before the list, and submitting the list is
   the confirmation.
3. **The hooks of Claude Code**, only when Claude Code is connected and the
   two hooks are not there (skipped with --yes): `Claude Code: add the two hooks?`.
4. **Decisions**, only when `setup` opened `default` in step 1: asks
   `Where do you decide what your assistants want to remember?` with three
   choices — **In the chat** (`write: confirm`, recommended and default
   with `--yes`), **In the Queue** (`write: propose`), or **A reviewer**
   (keeps `write: confirm` and prints `engramma policy set write=auto
   reviewer=…`; the reviewer is not configured in `setup`). When `default`
   already had a policy, `setup` skips the question and shows
   `Decisions · <write>`.
5. **The model**, only when the cell has no `Ready` model and it is not
   skipped: `Download the search model? (~<MB> MB, once)`. Yes downloads
   `granite-embedding-97m-multilingual-r2` (pinned revision, sha256-verified)
   and runs the same operation as `engramma model use`. No says the command
   to run later.
6. **The background service.** If a user service manager is available
   (macOS launchd, Linux systemd user, or Windows) and the service is not already
   installed or previously declined in `<root>/service.json`, `setup` asks
   `Keep Engramma running in the background?`
   (`It starts when you log in, so the app is always one click away.`,
   default yes; `--yes` installs it). Answering no records the choice in
   `<root>/service.json` so `setup`, `engramma app`, and `engramma self
   update` will not ask again (and `setup --yes` will not install over it);
   if `<root>/service.json` already records a decline, `setup` skips the
   question and shows `Background · off` with `engramma service install` as
   the way back. Installing clears `<root>/service.json`. When the service
   is already installed, `setup` skips the question and shows
   `Background · on`. Where no service manager is available (such as WSL
   without systemd), `setup` shows `Background · not available here` with
   the reason and continues.
7. **The summary**: `Connected N · hooks on|off · model ready|not
   downloaded`, one line per connected assistant matching `default`'s write
   policy, `Background: on` or `Background: off`, who to restart, and
   `Try: engramma app`.

`--yes` takes the defaults without asking; `--no-model` skips the model.
Without a terminal and without `--yes`, `setup` prints the steps it would
do and exits as `connect` does. Interrupted (Esc or Ctrl-C), it says what
is done and `Run engramma setup to continue.`

## v0.7.4: self uninstall

### `engramma self uninstall [--yes] [--delete-memory] [--keep-model]`

Takes Engramma away, cleanly. In a terminal every question comes first —
the plan, the model, the memory — and nothing is touched until the last
answer: Esc or Ctrl-C at any of them stops it all. With `--yes` no question.
Then, in order:

1. **The app or the sync**, running on the memory's root: a manually
   started `engramma serve` or a sync service holding the memory is
   reported and the command exits without touching anything. When the root
   is held by the background service itself (`serve.json`'s pid matches the
   service's state), `self uninstall` does not refuse — it stops and
   removes the service below.
2. **The background service**, when installed (shown in the plan and in the
   outro as `the background service`), stopped and uninstalled as the first
   act after any memory export. On macOS, `self uninstall` also removes
   `~/Library/Logs/Engramma`, and on Windows
   `%LOCALAPPDATA%\Engramma\Logs` (whereas `engramma service uninstall` leaves
   the log folder); on Linux logs live in the systemd journal.
3. **Every assistant** that `connect --status` sees connected is
   disconnected, whatever root its entry points at, and the hooks of Claude
   Code go with it. A client that cannot be disconnected is said, and the
   rest go on.
4. **The search model** (`ENGRAMMA_MODEL_DIR`, else `~/.cache/engramma/models`):
   asked, yes by default; with `--yes` it is removed, unless `--keep-model`.
5. **The memory** — one root alone: that of `--root`/`ENGRAMMA_ROOT`, or the
   default. `--yes` without `--delete-memory` **never** deletes it. In a
   terminal it asks `Delete your memory too?`; on a yes it shows what this
   deletes (one line a cell: the notes, the proposals waiting, the last
   write; the size; the other devices it syncs with), offers an export, and
   asks to type `delete`. The export, when chosen, is the first act of all:
   every cell into `~/engramma-export/<cell>` (or `engramma-export-2`, `-3`…
   when that folder is there), as `engramma export` writes it; if it fails,
   the command stops and nothing is stopped, disconnected or deleted. Entries
   that pointed at other roots leave them untouched, named as `not touched`.
   On Windows a memory another program has open is not deleted, not even in
   part: the command stops before the assistants are disconnected, and says to
   close them.
6. **The binary and its receipt**, last. Without a receipt (exit 3) or with
   another binary's (exit 2) the binary stays — the rest is done, and the
   words say how to take it (`cargo uninstall engramma-cli`). On Windows
   `engramma-background.exe` goes too, and `engramma.exe` as soon as the
   command ends; the folder stays on the `PATH`, as cargo's own does.

`engramma update` and `engramma uninstall` are hidden aliases of
`engramma self update` and `engramma self uninstall`; the plan and the
messages always name the `self` form.

## v0.7.1: serve and app

### `engramma serve [--port N] [--listen ADDRESS]`

The local JSON API for the app. It listens on the loopback only —
`127.0.0.1`, or `::1` with `--listen ::1` — on any free port unless
`--port` says one, and prints one line: the way in.

```
serve: http://127.0.0.1:43110/enter?token=<64 hex characters>
```

The cell is opened at the start — the one `--cell` names (`default`
unless said): a root without it refuses to start, and nothing is bound.
The API is described in [serve.md](serve.md) and, by the server itself,
at `GET /api/v1/openapi.json` (OpenAPI 3.1, behind the session).

That address is good **once**: opened, it becomes the cookie
`engramma_app_<port>` (HttpOnly, SameSite=Strict) and the browser is sent
on to a clean address. A second time it is a 401 — `engramma app` prints
a new one. Without the cookie nobody hears anything under `/api/v1/`, an
unknown address included: a stranger gets a 401, never a map of the
routes. A write — anything but `GET`, `HEAD` and `OPTIONS` — wants three
things, or it is a 403: the request's own `Origin` (`http://` and the
very `Host` it was sent to, `http://127.0.0.1:<port>`), the `csrf` of
`GET /api/v1/session` repeated in `X-Engramma-CSRF`, and
`Content-Type: application/json`. Every error has one shape:
`{"error":{"code":<CODE>,"message":<English>}}`.

**Loopback only.** `--listen` with anything but `127.0.0.1` or `::1` is a
usage error (exit `2`), and nothing is bound:

```
engramma: --listen 0.0.0.0: serve listens on the loopback only (127.0.0.1 or ::1) — the memory stays on this computer
```

**One server for a root.** After the bind, `serve` writes
`<root>/serve.json` (`~/.engramma/serve.json` by default), `0600` — the
owner alone reads it, from the first byte written:

```json
{ "listen": "127.0.0.1", "port": 43110, "pid": 81234, "started_at": "2026-12-07T09:41:02.518204Z",
  "mint_secret": "<64 hex characters>", "version": "0.7.5" }
```

Files written before v0.7.5 carry five keys (without `version`) and still
read cleanly.

The file is there when the line above is printed. It goes with the
server on a clean stop — Ctrl-C or SIGTERM, exit `0`. The stop can wait
for a request in flight; a **second** Ctrl-C (or SIGTERM) ends it there
and then, exit `130` (`143`) — the file is already gone by then. One
left behind by a server that was killed is no obstacle: a `listen` that
is not `127.0.0.1` or `::1`, a `pid` that is gone, or a `port` that does
not answer on that address, is ignored, and the next `serve` rewrites
the file. While the server runs, a second `serve` on the same root ends
at once (exit `1`) and says where the first is:

```
engramma: already serving this root at http://127.0.0.1:43110/ (pid 81234): stop it first, or reuse it with `engramma app`
```

### `engramma app [--port N] [--no-open]`

The app. When a background user service (`engramma service`) is installed
for this root:

- if no server is responding (`serve.json` absent or stale), `app` starts
  the service and waits up to 5 s for `serve.json` instead of starting a
  foreground server of its own;
- if `serve.json` is live for the service and its `version` differs from
  this binary's version (including a pre-v0.7.5 five-key file without
  `version`), `app` restarts the service (`stop` + `start`) first.

When `serve.json` names a live server — the background service or a
foreground `serve` — `app` asks **that address** for a fresh way in:
`POST /mint`, with the file's `mint_secret` as the bearer, and to no other
address. It takes the answer only when it is a `200` whose url is an entry
token written on that very address. Anything else (a pid the system reused,
a port something else took) is no server to it.

When no background service is installed and no live server is found, before
starting a foreground `serve`, `app` offers to install the background user
service — only when `stdin` and `stderr` are both connected to a terminal,
`--json` was not passed, `<root>/service.json` does not record a previous
decline, and Engramma is not running as root, in `CI`, or inside a
container:

- **Yes** (the default): installs and starts the background service, clears
  `<root>/service.json`, waits for `serve.json`, mints a fresh entry URL,
  opens the browser (unless `--no-open`), and returns to the prompt.
- **No**: remembers the choice in `<root>/service.json` so it will not ask
  again, then starts a foreground server in this terminal. Esc or Ctrl-C
  declines for this run without writing `<root>/service.json`.
- **Whenever `app` serves in the terminal** (declined, non-interactive,
  `--json`, root/`CI`/container, or no service manager), it prints one line
  on stderr before starting:
  - with a service manager available:
    `Serving in this terminal: closing it stops the app. Run engramma service install to keep it in the background.`
  - without a service manager (or in root/`CI`/container):
    `Serving in this terminal: closing it stops the app. — <reason>`

Either way, stdout does not change: `app` prints only the one line with the
way in:

```
app: http://127.0.0.1:43110/enter?token=<64 hex characters>
```

Then it depends. A background service or another server was running: `app`
ends (exit `0`) and leaves it running (after `engramma self update`, an
installed background service is restarted automatically; a manually
started foreground `serve` still needs Ctrl-C on its terminal to pick up
the new binary). No service is installed and no server was running: the
server lives in `app`'s own process, and `app` ends when the server does
(Ctrl-C, exit `0`). As `serve`, `app` serves the root `--root` names
(`~/.engramma` unless said) and the one cell `--cell` names: a root without
that cell refuses before any server starts (`run engramma init first?`).

**`--port` is for a server of its own**: any free one unless given. On
the reuse path the port is the running server's, whoever chose it. `app`
listens on `127.0.0.1` and takes no `--listen`.

**The interface of the app is inside the binary** when it was built
after `npm run build` in `app/` — the release always is. Then `app` opens
the browser at that address, and the server answers the app at every
route outside the API, behind the session ([serve.md](serve.md)).
**`--no-open` is the second way in**: the address is printed and no
browser is opened — to paste into another browser of this computer. A
binary built **without** the interface opens no browser — `--no-open`
changes nothing — and says on stderr where the API is:

```
this build has no app interface: the API is at http://127.0.0.1:43110/api/v1
```

**The session ends with the server.** It is the server's memory, and
nothing else ends it: a tab that is open when the server stops — Ctrl-C,
the computer turned off — gets a `401` at its next request and shows
*The session has expired*, with the command. Run `engramma app` again:
a fresh way in is printed, and the browser opens at it — on a new
address, when no server was left to reuse.

## v0.7.5: service

### `engramma service install | uninstall | status`

Runs `engramma serve` as a background user service — started on login,
restarted on crash, and reused by `engramma app` so no terminal window has
to stay open. All three subcommands honour the global `--root` and `--json`
flags.

- **Service name (one per data root).** The default root (`~/.engramma`)
  uses `app.homun.engramma`. Any other root (via `--root` or
  `ENGRAMMA_ROOT`) appends `.` and the first 8 lowercase hex characters of
  the SHA-256 of its canonical path (`app.homun.engramma.<hash>`), and the
  unit passes `--root <canonical root>` explicitly because user services do
  not inherit shell environment variables.
- **macOS (launchd).** Writes a LaunchAgent plist to
  `~/Library/LaunchAgents/<label>.plist` running
  `<binary> serve --service [--root …]` with `RunAtLoad = true`,
  `KeepAlive = { SuccessfulExit = false }`, and logs in
  `~/Library/Logs/Engramma/serve.log`. Managed with `launchctl bootstrap`,
  `bootout`, `kickstart`, and `print` in `gui/<uid>`.
- **Linux (systemd user).** Writes a user unit to
  `~/.config/systemd/user/<label>.service` (or
  `$XDG_CONFIG_HOME/systemd/user/<label>.service`) with `ExecStart=<binary>
  serve --service [--root …]`, `Restart=on-failure`, and
  `WantedBy=default.target`. Logs go to the user journal
  (`journalctl --user -u <label>.service`). Managed with
  `systemctl --user daemon-reload`, `enable --now`, `disable --now`, and
  `show -p MainPID -p ActiveState`.
- **Windows (the `Run` key).** Writes one value, named as the service, under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`: no administrator is
  needed. It starts `engramma-background.exe`, which must be beside
  `engramma.exe`: a program without a console, so no black window opens. It
  runs `engramma serve --service [--root …]` and starts it again when it
  falls, after 1 s, then 2, 4… up to a minute. The log is
  `%LOCALAPPDATA%\Engramma\Logs\serve.log`. The entry is listed in Settings >
  Apps > Startup; turned off there, `status` and `install` say so
  (`off_at_login` in the JSON, on Windows alone) and do not turn it back on.
  If `engramma-background.exe` itself is killed, its server ends with it, and
  both are back at the next sign-in or with `engramma app`. Windows takes a
  startup line of 260 characters at most: a longer one is refused. So is a
  terminal opened as administrator: Engramma would stay on with those rights.
- **WSL / systems without systemd.** On Linux when `/run/systemd/system` is
  absent, `service` exits `2` with
  `no service manager here: keep Engramma open with engramma app`.
- **No entry URLs in logs.** The service runs `engramma serve --service`
  (internal hidden flag): it logs only `serve: listening on <addr>
  (service)` and never prints `/enter?token=…`. If another `serve` already
  holds the root, it logs `serve: the root is held by pid N; the service
  stays idle` and exits `0` so launchd/systemd does not restart it in a
  loop.

Subcommands:

- **`engramma service install`**: resolves the canonical path of the
  running binary (`current_exe()`), reinstalls if a service with the same
  label already exists (`uninstall` then `install`), starts it, clears any
  saved decline in `<root>/service.json`, waits up to 5 s (15 on Windows) for
  `<root>/serve.json` to answer with a pid matching the service's own
  state, and prints `service: running · <label> · pid N`. If another
  `serve` already holds the root (so the pid in `serve.json` does not
  match the service's state), `install` prints
  `service: installed · <label> · idle: the root is held by pid N (stop it, then engramma app)`
  and exits `0`. If the binary sits inside a Cargo `target/` directory, it
  adds a warning:
  `this binary is a build: the service stops working if it moves`.
- **`engramma service uninstall`**: stops, disables, and removes the
  service unit file (leaving `~/Library/Logs/Engramma` on macOS; `engramma
  self uninstall` removes the log folder too). When it removes an installed
  service, it records the choice in `<root>/service.json` so `engramma app`
  and `engramma self update` will not offer the background service again.
  If no service is installed for this root, it prints `service: not
  installed`, leaves `<root>/service.json` untouched, and exits `0`.
- **`engramma service status`**: prints whether the service is installed,
  `running · pid <N> · port <P>` or `stopped`, whether another `serve`
  holds the root (`the root is held by pid N, not by the service`), the
  configured binary path and whether it still exists on disk (warning if
  gone or under `target/`), and the running version from `serve.json`
  against this binary's version. Legacy five-key `serve.json` files
  (v0.7.4, without `version`) read cleanly and show `unknown`. When the
  running version differs from the binary on disk, prints:
  `the service runs <v1>, the binary is <v2>: engramma app restarts it`.

`ENGRAMMA_SERVICE_DIR` redirects unit files to another folder and disables
calling `launchctl` or `systemctl`, or touching the registry (for tests: only
unit files are read, written, or removed).

### JSON

`service status --json`:

```json
{
  "label": "app.homun.engramma",
  "root": "/home/claudio/.engramma",
  "installed": true,
  "state": "running",
  "pid": 48291,
  "port": 43110,
  "held_by": null,
  "binary": "/home/claudio/.cargo/bin/engramma",
  "binary_exists": true,
  "build_binary": false,
  "running_version": "0.7.5",
  "binary_version": "0.7.5",
  "version_mismatch": false
}
```

- `state`: `"absent"`, `"stopped"`, or `"running"`.
- `pid`, `port`: numbers while running with a live `serve.json`, else `null`.
- `held_by`: pid of another live `serve` holding this root when the service
  is idle or has a different pid, else `null`.
- `binary`, `binary_exists`: the binary path from the unit file and whether
  it exists on disk (`null` when `installed` is `false`).
- `build_binary`: `true` when `binary` lies inside a `target/` folder.
- `running_version`: `version` from `serve.json`, or `null` when stopped or
  when `serve.json` was written before v0.7.5 (human output shows `unknown`).
- `binary_version`: version of the `engramma` binary on disk.
- `version_mismatch`: `true` when the running `serve.json` version does not
  match `binary_version` (including `null` from a pre-v0.7.5 file).

`service install --json`:

```json
{
  "label": "app.homun.engramma",
  "root": "/home/claudio/.engramma",
  "binary": "/home/claudio/.cargo/bin/engramma",
  "installed": true,
  "running": true,
  "pid": 48291,
  "port": 43110,
  "held_by": null,
  "build_binary": false
}
```

`service uninstall --json`:

```json
{
  "label": "app.homun.engramma",
  "root": "/home/claudio/.engramma",
  "uninstalled": true,
  "was_installed": true
}
```
