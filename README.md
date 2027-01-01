<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/engramma-lockup-dark.svg">
    <img src="docs/assets/engramma-lockup-light.svg" alt="Engramma" width="420">
  </picture>
</p>

<p align="center">
  <strong>The memory your assistants share — on your computer, in readable notes.</strong><br>
  An open-source memory engine for assistants, written in Rust.
</p>

<p align="center">
  <a href="https://github.com/homun-app/engramma/releases"><img src="https://img.shields.io/github/v/release/homun-app/engramma?include_prereleases&label=release&color=3A5BD9" alt="Release"></a>
  <img src="https://img.shields.io/badge/macOS-Apple%20Silicon-black?logo=apple" alt="macOS Apple Silicon">
  <img src="https://img.shields.io/badge/Linux-x86__64%20%7C%20arm64-black?logo=linux&logoColor=white" alt="Linux x86_64 and arm64">
  <img src="https://img.shields.io/badge/MCP-server-3A5BD9" alt="MCP server">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue" alt="Apache-2.0"></a>
  <a href="https://github.com/homun-app/engramma/stargazers"><img src="https://img.shields.io/github/stars/homun-app/engramma?style=social" alt="Stars"></a>
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#connect-your-assistants">Connect your assistants</a> ·
  <a href="#search-by-meaning-the-granite-model">Search by meaning</a> ·
  <a href="https://homun.app/docs/engramma/">Docs</a> ·
  <a href="docs/cli.md">Command reference</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

https://github.com/user-attachments/assets/9a7b8254-34b9-41c9-9dbe-05a58762b1c0

<p align="center"><sub>Claude proposes, you decide, ChatGPT remembers.</sub></p>

---

Engramma keeps what your assistants know about you, a family or a company as
**readable notes** (Markdown), tied into a **graph**, with **tags**, **time**
(validity), **sources** and **confidence**. Claude, Cursor, Gemini and the
other MCP clients read the same memory, and every answer **explains** why it
came back.

- **Yours, on your computer.** One SQLite file per *cell* (a memory space).
  No server, no account, no cloud service.
- **Assistants propose, you decide.** A connected assistant reads the cells
  you chose and *proposes* notes; a proposal waits in quarantine — invisible
  to every search — until you accept or reject it. Every decision can be
  undone.
- **Mixed search.** Words (BM25), **meaning** (local embeddings), the graph
  and time, fused — with the explanation of which branch carried each
  result.
- **Time-aware.** Notes carry `valid_from`/`valid_to`: "where did they live
  in August?" and "where do they live now?" have different answers. A fact
  that changed is superseded, not overwritten.
- **A log, not a folder.** Every write is an operation with a hybrid logical
  clock and a hash chain; replaying the log rebuilds exactly the same state,
  and `engramma verify` proves it.
- **Sync between your devices**, end-to-end encrypted (`engramma sync`, see
  [`docs/sync.md`](docs/sync.md)).

```sh
curl -LsSf https://homun.app/engramma/install.sh | sh   # installs, then runs `engramma setup`
```

### How it differs from the usual assistant memory

| | Usual assistant memory | Engramma |
|---|---|---|
| Where it lives | A cloud service or a vector database | One SQLite file on your computer |
| What you can read | Embeddings only the system understands | Markdown notes, with source and confidence |
| Who writes | Whatever the assistant decides to keep | Assistants propose; you accept or reject |
| When a fact changes | Overwritten | Superseded, with its validity dates (`--as-of`) |
| Why a result came back | A similarity score | Which list found it, the graph path, its validity |
| Which assistants | The one that wrote it | Every MCP client you connect |

### Measured in the open

- **LongMemEval-S (cleaned): the right session in the top 5 for 97.5% of
  the questions** (`recall_any@5` at session level, hybrid search, on 320
  questions held out before the defaults were chosen; the official metrics
  of LongMemEval's `eval_utils.py`). This is a retrieval score, not
  answer accuracy. The method, the split and the other metrics are in
  [`docs/DESIGN.md`](docs/DESIGN.md) § 11 (in Italian); the run is
  `bench/examples/longmemeval.rs`.
- **1,600+ tests**, property tests included, and a
  [data promise](#the-data-promise) where every line has the test that
  proves it.

## Status — a developer preview

**[Version `0.8.0-beta.9`](https://github.com/homun-app/engramma/releases/tag/v0.8.0-beta.9) is a public beta.** Test it with a
separate archive and synthetic data. Keep sync and external connections
off. Before upgrading a v1 permissions registry, stop clients, services,
automatic restarts and sync. After installing, run `engramma app`
in a terminal for the [guided offline upgrade](docs/mcp.md). Confirming
permanently retires v1 after backup verification. The new memory opens
at the same path with assistant access suspended. Review permissions
and reconfigure connections and sync. Never mix versions on the same memory.

Not stable yet: the CLI's command surface may still move, the Node.js
binding tracks its consumer's needs ([`docs/node.md`](docs/node.md)), and
search scores may improve between versions (results can change order;
nothing is lost). The roadmap is in [`docs/DESIGN.md`](docs/DESIGN.md) § 12.

## Quick start

For an existing installation, stop clients and review the
[offline migration guide](docs/mcp.md) first. Check custom archive paths
yourself. Use `--no-setup` with the short installer to install only the binary.

One line (macOS Apple Silicon, Linux arm64/x86_64):

```sh
curl -LsSf https://homun.app/engramma/install.sh | sh
```

It installs the `engramma` binary, then runs `engramma setup`: it finds your
assistants and helps set up your memory in `~/.engramma`. Review the
connections and optional search model download (~420 MB).

If the shell says `command not found`, open a new terminal: the installer
adds `~/.cargo/bin` to your `PATH` for the shells that start after it (or
run `~/.cargo/bin/engramma setup` this once).

The short installer is a [small script](https://homun.app/engramma/install.sh)
that downloads the versioned release installer, runs it, then starts
`engramma setup` (`--no-setup` skips it). To run the two steps yourself:

```sh
curl --proto '=https' --tlsv1.2 -LsSf \
  https://github.com/homun-app/engramma/releases/download/v0.8.0-beta.9/engramma-cli-installer.sh | sh
engramma setup
```

Check Permissions before using an assistant. Reading and proposing
require separate permissions. See [local access](docs/mcp.md).

## Install

### The shell installer

```sh
curl --proto '=https' --tlsv1.2 -LsSf \
  https://github.com/homun-app/engramma/releases/download/v0.8.0-beta.9/engramma-cli-installer.sh | sh
```

This command installs **only** the `engramma` binary; run `engramma setup`
afterwards to set up the rest, including your memory, assistants, search
model, and background service.

It downloads the archive for your platform, checks its sha256, and puts the
`engramma` binary in `~/.cargo/bin` (created if missing). The URL names the
version on purpose: GitHub's `releases/latest` link skips prereleases, so
while only `-beta` versions exist it points at nothing. All versions are on
the [releases page](https://github.com/homun-app/engramma/releases).

The maintainer signs the Apple Silicon archive checksums and manifest.
The Apple Silicon executable is signed with Developer ID and notarized by
Apple starting with 0.8.0-beta.2. Gatekeeper may need internet access to
retrieve the ticket on first launch.
See [verification instructions](docs/macos-release.md) before installing.
Both Linux archives carry GitHub build attestations.

### Windows

A PowerShell installer, from 0.8.0-beta.8: see
[docs/windows.md](docs/windows.md).

### Updates

When a newer version is out, Engramma says so at the end of a command on
the terminal:

```console
engramma 0.8.1 is out (you have 0.8.0-beta.9) — run: engramma self update
```

`engramma self update` installs it through the same installer, in the same
place (on Windows it takes the archive itself, and compares its sha256); `engramma self update --check` only says whether there is one. The
check is one request a day to GitHub, and it can be turned off — see
[what Engramma sends over the network](#what-engramma-sends-over-the-network).

### Uninstall

```sh
engramma self uninstall
```

It asks everything first — the plan, the search model, the memory — and
touches nothing until the last answer. It disconnects every assistant,
removes the model, and the binary last. **The memory stays** unless you
say so: then it shows what would go, offers an export to
`~/engramma-export`, and asks you to type `delete`. The details:
[`docs/cli.md`](docs/cli.md#engramma-self-uninstall---yes---delete-memory---keep-model).

### The app

**`engramma app` opens the app** — the interface of your memory, inside
the binary: nothing to install, nothing downloaded, and it speaks only to
the local API. It opens on the search: results are numbered, linked in a
graph, and open on the saved passage or the whole document. From there you
save a note, add documents, decide what the assistants proposed, connect
an assistant and set what it may do, for a day, a week or until you revoke
it. Under Management are the assistants, the cells, the search model
(download and indexing) and the preferences. In English and in Italian,
light and dark. How to open it and what it answers:
[`docs/serve.md`](docs/serve.md#the-app). How it is built and how to work
on it: [`app/README.md`](app/README.md).

### Build from source

Requires Rust 1.95 (edition 2024). The app's interface is TypeScript and
it goes inside the binary: Node 24 builds it, and `cargo build` bakes it
in — that is the npm line below, to run before the build. Without it the
binary builds all the same and the API is whole; `engramma app` says
`this build has no app interface` instead of opening it:

```sh
git clone https://github.com/homun-app/engramma.git
cd engramma
(cd app && npm ci && npm run build)   # the interface, for the binary to carry
cargo build --release --locked -p engramma-cli
# binary: target/release/engramma
```

### Platforms

| Platform | Status |
|---|---|
| macOS arm64 (Apple Silicon) | **shipped** — test suite in CI; the release binary exercised by hand |
| Linux arm64 (glibc) | **shipped** — built on a native arm runner; test suite in CI; exercised in Docker |
| Linux x86_64 (glibc) | **shipped** — test suite in CI; exercised in Docker |
| macOS Intel | not shipped — its CI job is exploratory (non-blocking) |
| Windows (WSL2) | **runs the Linux binary inside WSL2** — smoke test in CI inside WSL (weekly, non-blocking); the app and the assistants tried by hand; see [docs/windows.md](docs/windows.md) |
| Windows (x86_64) | prebuilt binary, from 0.8.0-beta.8 — new; signed from 0.8.0-beta.9; see [docs/windows.md](docs/windows.md) |

The Linux binaries need **glibc ≥ 2.35** (Ubuntu 22.04+, Debian 12+,
Fedora 36+). RHEL 9 and its rebuilds ship 2.34: build from source there.

## Connect your assistants

```sh
engramma connect
```

`connect` looks for the MCP clients on your computer — **Claude Code,
Claude Desktop, Cursor, VS Code, Codex (and the ChatGPT app, which reads
Codex's configuration), Gemini CLI, OpenCode, Z Code, Grok**, the ones
that are there — and, on a terminal, asks which to connect. It writes each
client's configuration with the client's own CLI when there is one, or in
its file with a backup beside it (`.bak`), touching nothing else in it.
When there is no data root yet, it creates it, as `engramma init` would.
Inside WSL it also reaches the apps installed on Windows, whose entry
starts Engramma inside WSL ([docs/windows.md](docs/windows.md)).

With no terminal, `connect --yes` and `setup --yes` leave new requests
for you to review in Permissions. To approve a new reader explicitly
under the free preset, name both the client and the cells.

```sh
engramma connect --client cursor --cells default --yes
```

The managed preset still requires a separate approval. Use `--propose`
to request proposals as well. The cell policy controls how proposals
are processed. Use `engramma policy show` to check it. Agents can only
add or update notes directly with the corresponding permissions and a
dedicated connection. See [agent permissions](docs/mcp.md).

**Decide what was proposed:**

```sh
engramma proposals              # the queue
engramma proposals accept <id>  # the note becomes active (--edit to fix it first)
engramma proposals reject <id>
engramma review                 # the same, on a local page (127.0.0.1 only)
```

A reviewer can decide for you within limits you set (`write=auto`, a local
model or an OpenAI-compatible endpoint), and every decision can be undone
(`engramma revert`). See [`docs/cli.md`](docs/cli.md).

**See and undo:** `engramma connect --status` says what is connected, with
which identity and what it may do; `engramma disconnect <client>` removes a
client's entry and revokes what it held.

### By hand, or another MCP client

`engramma mcp` speaks MCP over stdio and exposes **only the cells you
name** (add `--follow-grants`, as `connect` does, to serve the ones you
grant later too, with no restart):

```sh
engramma grants tool add reader
engramma grants profile consultation --tool reader --on default --apply
engramma mcp --cells default --actor reader --agent-key "$(engramma agent-key reader)"
```

Each local agent needs its own credential. Old entries without a key
must be updated. See [local access and offline recovery](docs/mcp.md).

Five read tools — `memory_search`, `memory_get`, `memory_neighbors`,
`memory_tags`, `memory_timeline` — and, with `--write` or
`--follow-grants`, `memory_propose`.
Every result carries its explanation and its `source`; quarantined notes
never appear. No tool ever confirms, deletes or changes a policy. Over HTTP
with OAuth 2.1 (for ChatGPT and claude.ai): [`docs/mcp.md`](docs/mcp.md).

## Your documents

Keep PDFs, Word (`.docx`), PowerPoint (`.pptx`), Excel (`.xlsx`),
UTF-8 text (`.txt`), Markdown (`.md`, `.markdown`), CSV, and web page
snapshots alongside your memory — stored immutably on your computer and cited
down to the page, slide, sheet range, and bounding box:

```sh
engramma docs add /home/claudio/orion-contract.pdf https://example.invalid/handbook
engramma docs list
engramma search "cancellation notice period"
engramma app                       # open Documents and click any citation to jump to the highlighted page
engramma docs forget <id>          # purge document, passages, and unreferenced original
```

- **Separate from memory.** Documents live in dedicated `documents` cells
  (default `docs`), so they never clutter your memory graph or mix with facts
  you decided to keep. Originals are content-addressed in `<root>/blobs/`.
- **Safe local reading.** Every file is parsed in pure Rust inside an isolated,
  low-priority child process (`nice 19`, 120 s timeout, 200 MiB and 2 000-page
  ceilings).
- **Cited everywhere.** `engramma search`, the app's Search, and MCP
  `memory_search` automatically search your documents cells alongside your
  memory, returning `kind: "passage"` with `cite` and `citation` (and
  reading-order `neighbors` in `memory_get`). In the app, clicking a citation
  chip opens the PDF on the exact page with the passage highlighted.

## Search by meaning: the Granite model

Engramma has its own embedding engine, built in: the model runs **on your
computer**, in pure Rust (ONNX through `tract`), with no native library and
no service to call. The model's **weights** are not inside the binary: you
download them once.

```sh
engramma model pull granite-embedding-97m-multilingual-r2   # download, sha256-checked
engramma model use granite-embedding-97m-multilingual-r2    # set it for the memory
engramma embed                                              # compute the notes' vectors
```

- `pull` downloads a pinned revision from `huggingface.co` and checks its
  sha256, into `~/.cache/engramma/models` (`ENGRAMMA_MODEL_DIR` moves it).
- `use` sets the memory's model. The switch is blue/green: the new index is
  built while search keeps going on the old one.
- `embed` computes the vectors of the notes that are there; new notes are
  embedded as they come. `engramma model list` says the state —
  `building`, then `ready`.

### What changes

**Without the model**, search is words + graph + time: it finds a note when
the query shares words (by their stem) or entities with it. **With the
model** a meaning branch joins in: paraphrases, and notes written in
another language.

A note written in Italian, and a question in English that shares no word
with it:

```console
$ engramma search "moved house"
no result above the threshold
```

After the three commands above, the same question:

```console
$ engramma search "moved house"
1. [active] Claudio abita a Milano (HPX9ZKP4)
   score 1.0000 (raw 0.6500)
   lists: vector
   semantic rank: 1
   cosine: 0.7474
   support: weak
   winning chunk: 0
   graph weight: 0.35 (gap 0.00)
   validity: 2026-09-01 → now
   source: user
```

`lists: vector` says the meaning branch found it. The MCP server uses that
branch on its own as soon as the memory has a `ready` model: your
assistants get it without configuring anything.

### How much it weighs

| Model | Download | Vectors | RAM while it works | MTEB Multilingual Retrieval |
|---|---|---|---|---|
| `granite-embedding-97m-multilingual-r2` — **the default** | 420 MB | 384 dimensions | about 0.9–1.3 GB | 59.6 |
| `granite-embedding-311m-multilingual-r2` — more precise, heavier | 1277 MB | 768 dimensions | more (not measured here) | 64.0 |

The RAM is held while the model is loaded (an `embed`, a search, the MCP
server) and given back when the process ends. Embedding runs at about
135–148 notes a second (10 000 notes in a little over a minute). The scores
are those of IBM's model card; the model reads up to 32 768 tokens.

### Languages

Granite R2 was pretrained on text in more than 200 languages, with
reinforced support — retrieval pairs and cross-lingual training — for 52 of
them, and for code (Python, Go, Java, JavaScript, PHP, Ruby, SQL, C, C++).

<details>
<summary>The 52 languages with reinforced support</summary>

Albanian, Arabic, Azerbaijani, Bengali, Bulgarian, Catalan, Chinese,
Croatian, Czech, Danish, Dutch, English, Estonian, Finnish, French,
Georgian, German, Greek, Hebrew, Hindi, Hungarian, Icelandic, Indonesian,
Italian, Japanese, Kazakh, Khmer, Korean, Latvian, Lithuanian, Malay,
Marathi, Norwegian, Persian, Polish, Portuguese, Romanian, Russian,
Serbian, Slovak, Slovenian, Spanish, Swahili, Swedish, Tagalog, Telugu,
Thai, Turkish, Ukrainian, Urdu, Uzbek, Vietnamese.

Source: the model card of
[`ibm-granite/granite-embedding-97m-multilingual-r2`](https://huggingface.co/ibm-granite/granite-embedding-97m-multilingual-r2).
</details>

The word search, without the model, stems six languages — Italian,
English, French, German, Spanish, Portuguese — and matches whole words in
the others. The model brings search by meaning to all the languages above.

### Privacy, and other embedders

The model runs locally: your notes never leave the computer to be
embedded. The only network request is the download of the weights, once.

Prefer Ollama or another OpenAI-compatible endpoint? Write
`<root>/config.json` and run `engramma embed`:

```json
{ "embedder": { "kind": "ollama", "model": "nomic-embed-text",
                 "url": "http://127.0.0.1:11434", "dim": 768 } }
```

## Your first notes

Notes stay in your own language; `[[…]]` marks an entity, and the graph
grows with them.

```console
$ printf 'Claudio ha traslocato a [[Milano]] con [[Gaia]] a settembre 2026.\n' > body.md
$ engramma add body.md --source user --confidence stated \
    --title "Claudio abita a Milano" --type fact --tag casa/milano --valid-from 2026-09-01
added: 01M96HRA5HXVPK04EKHPX9ZKP4
$ engramma verify
log verified: 2 operations, hash chain, reconstruction and FTS index in place
vector coverage: granite-embedding-97m-multilingual-r2@835ad140 [ready] 1/1 notes
```

More of the surface: time-aware queries (`--as-of`), the Markdown vault
view (`engramma vault`), the right to be forgotten (`engramma purge`),
export and import (`engramma export`, or the whole memory in one file from
the Settings of the app), sync between devices
(`engramma sync`). The full reference: [`docs/cli.md`](docs/cli.md).

## What Engramma sends over the network

By itself, Engramma makes **one** kind of request: the update check —
**one `GET` to the releases API of GitHub**
(`api.github.com/repos/homun-app/engramma/releases`), **at most once a
day**. It sends **no data of yours**: no notes, no name, no identifier of
the computer — the request carries the repository's address and your
binary's version (in the `User-Agent`). The answer stays in your data root
(`<root>/update-check.json`).

It runs on its own only on a terminal, in an interactive command — never
from `engramma mcp`, `sync serve`, `review` or `mailbox`, never with
`--json`, never without a terminal. **To turn it off**:
`ENGRAMMA_NO_UPDATE_CHECK=1` in the environment, or in the data root's
`config.json`:

```json
{ "update_check": false }
```

Everything else that touches the network is something you start:
`engramma model pull` downloads a model's weights from `huggingface.co`,
once; `engramma embed` talks to the Ollama or OpenAI-compatible endpoint you
configured, if you did; `engramma sync` talks to your devices — and, to find
them, to n0's public relays unless you set your own (`--relay`) or none
(`--no-relay`); `engramma self update` downloads the release installer from
GitHub (on Windows, the archive and its sha256).

## The data promise

- **Every future version opens a cell written by this one, without
  losses.** Each schema-changing release freezes a *golden cell*, and every
  later version must open and verify all of them.
- **An older version refuses a cell written by a newer one, and does not
  touch it**: a readable error, and the file stays byte for byte what it
  was.
- **Sync refuses mismatched versions** before a single operation moves; you
  update both devices and it resumes.
- **The MCP tool names and arguments are stable** for the whole beta
  series; a breaking change is announced in the
  [`CHANGELOG.md`](CHANGELOG.md).

The details, the limits, and the test behind each line:
[`docs/compatibilita.md`](docs/compatibilita.md).

## Documentation

- [homun.app/docs/engramma](https://homun.app/docs/engramma/) — the guided
  documentation: install, first steps, connecting your assistants, sync
  (the app links to it, from the foot of its side bar)
- [`docs/cli.md`](docs/cli.md) — the full command reference
- [`docs/serve.md`](docs/serve.md) — the local JSON API of the app (`engramma serve`, `engramma app`)
- [`docs/mcp.md`](docs/mcp.md) — the MCP server (stdio and HTTP)
- [`docs/sync.md`](docs/sync.md) — end-to-end encrypted sync between devices
- [`docs/node.md`](docs/node.md) — the Node.js binding
- [`docs/compatibilita.md`](docs/compatibilita.md) — the data promise, with
  the test that proves each line
- [`docs/DESIGN.md`](docs/DESIGN.md) — the design; § 12 is the roadmap
- [`CHANGELOG.md`](CHANGELOG.md) — what changed

## Layout

- `crates/engramma-core` — format, cell, change log, search, vector index
  (no network I/O)
- `crates/engramma-embed` — the embedders: builtin ONNX via tract (pure
  Rust), Ollama, OpenAI-compatible HTTP
- `crates/engramma-vault` — the two-way Markdown view (`engramma vault`)
- `crates/engramma-node` — the Node.js (N-API) binding, for in-process hosts
- `crates/engramma-cli` — the `engramma` binary
- `crates/engramma-background` — what keeps it running in the background on
  Windows, without a window
- `crates/engramma-mcp` — the MCP server
- `crates/engramma-sync` — the end-to-end encrypted sync
- `app/` — the interface of the app (Svelte 5, Vite, TypeScript), baked
  into the `engramma` binary at build ([`app/README.md`](app/README.md))
- `spec/` — the note format specification, with valid and invalid examples
  used as tests
- `bench/` — the benchmark (`engramma-bench`, deterministic corpus)
- `dist-workspace.toml` — the release configuration (cargo-dist)

## Model licences

The builtin Granite embedding models are Apache-2.0. **EmbeddingGemma** is
supported only through a folder you supply, with its own `manifest.json`:
its Gemma licence does not allow bundling or downloading the weights for
you, so it is not included and no test runs with it.

Tests that need the real models fail with a clear message when the models
are absent; CI without models sets `ENGRAMMA_SKIP_MODEL_TESTS=1`.

## License

Apache-2.0 (see [`LICENSE`](LICENSE)).

---

*Not in this release, on purpose: a Homebrew tap, crates.io
publishing, macOS Intel builds.*
