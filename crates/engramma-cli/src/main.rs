// SPDX-License-Identifier: Apache-2.0

//! `engramma`: the command line. Layout of a data root:
//! `<root>/cells/<name>.sqlite` (default root: `~/.engramma`).

mod alloc;
mod connect;
mod contained;
mod docs;
mod embedding;
mod folders;
mod grantscli;
mod hook;
#[cfg(unix)]
mod local_source;
mod mailboxcli;
mod output;
mod platform;
mod profiles;
mod recovery;
mod review;
mod serve;
mod service;
mod setup;
mod synccli;
mod ui;
mod update;

// v0.4.4 (P1) → v0.4.5 (P2): the executable picks the allocator, and it
// picks it PER PLATFORM: mimalloc on macOS (the system allocator keeps
// the freed pages of the work resident; mimalloc holds far less), the
// system allocator on Linux (glibc returns them: 637 vs 1166 MB at
// rest, REPORT v0.4.5). The libraries stay allocator-neutral — whoever
// links them chooses.
#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::port::{export, import_cell, import_obsidian};
use engramma_core::search::Query;
use engramma_core::{Cell, CellError, Confidence, DERIVED_RULES, NotePatch, Status, Validity};
use output::{CliError, hit_human_in, hit_json_in, note_json, said_yes};
use ulid::Ulid;

/// v0.7.0 (D10): the CLI is a HUMAN surface — every operation it writes is
/// the person's, and says so with an actor of the human class (`user@…`).
/// Before, `cli` and `cli-user` were of class AGENT: with the grants judging
/// every write, `engramma confirm` and `policy set` would have been refused
/// as an agent's hand.
pub(crate) const USER_AT_CLI: &str = "user@cli";

/// v0.6.10 (J3): `--version` says WHICH sources built this binary — the
/// commit (with the `-dirty` mark when the tree was not clean) and the
/// schema it supports. A bench (the JS one compares this line with the
/// addon's own) or a human can refuse a stale binary instead of
/// measuring it.
const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (commit ",
    env!("ENGRAMMA_BUILD_COMMIT"),
    ", schema ",
    env!("ENGRAMMA_SCHEMA"),
    ")"
);

#[derive(Parser)]
#[command(
    name = "engramma",
    version = LONG_VERSION,
    about = "Personal memory engine: notes, graph, time, search",
    disable_help_subcommand = true
)]
struct Cli {
    /// Data root (default: ~/.engramma)
    #[arg(long, global = true)]
    root: Option<PathBuf>,

    /// Cell to operate on (default: "default", or "docs" for `engramma docs`)
    #[arg(long, global = true)]
    cell: Option<String>,

    /// Stable JSON output
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Command,
}

impl Cli {
    /// Selected cell name, defaulting to `"default"`.
    pub(crate) fn cell_name(&self) -> &str {
        self.cell.as_deref().unwrap_or("default")
    }

    /// Selected cell name for `engramma docs`, defaulting to `"docs"`.
    pub(crate) fn docs_cell_name(&self) -> &str {
        self.cell
            .as_deref()
            .unwrap_or(docs::ingest::DEFAULT_DOCS_CELL)
    }
}

/// The flags of `engramma setup`.
#[derive(clap::Args)]
pub(crate) struct SetupArgs {
    /// Enable proposal requests. Existing policies, including off, stay unchanged.
    #[arg(long)]
    propose: bool,
    /// Configure detected assistants without granting implicit read access
    #[arg(long)]
    yes: bool,
    /// Skip the search model
    #[arg(long)]
    no_model: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Migrate a stopped v1 archive to a NEW --root, saving a separate private backup
    MigrateArchive {
        source: PathBuf,
        #[arg(long)]
        backup: PathBuf,
        /// Confirm clients and automatic restarts are stopped. Verify both copies then retire SOURCE.
        #[arg(long)]
        apply_and_retire: bool,
    },
    /// Preview or restore a stopped offline backup into a NEW --root
    RecoverArchive {
        backup: PathBuf,
        /// Create the isolated copy after reviewing the plan
        #[arg(long)]
        apply: bool,
    },
    /// Get a private launch file for an existing local agent (no grants)
    AgentKey {
        label: String,
        /// Invalidate the previous key, including running sessions
        #[arg(long)]
        rotate: bool,
    },
    /// Create the data root and the default cell
    Init,
    /// Set up Engramma: your memory, your assistants, the search model
    Setup(SetupArgs),
    /// Configure MCP clients. With --yes, name both --client and --cells to
    /// authorize a new tool in the free preset. Otherwise review requests in Permissions.
    Connect {
        /// Only these clients, by id (comma-separated)
        #[arg(long, value_delimiter = ',')]
        client: Vec<String>,
        /// The memory the assistants read (comma-separated; the `default` cell)
        #[arg(long, value_delimiter = ',')]
        cells: Vec<String>,
        /// The assistants only read: no proposals
        #[arg(long)]
        no_propose: bool,
        /// Allow proposals on memory cells, subject to their existing policy
        #[arg(long, conflicts_with_all=["no_propose","status"])]
        propose: bool,
        /// Install the Claude Code hooks (inject note index on session start)
        #[arg(long, conflicts_with_all=["no_hooks","status"])]
        hooks: bool,
        /// Only the entries: no hooks in the assistants that have them
        /// (Claude Code)
        #[arg(long)]
        no_hooks: bool,
        /// Skip the questions (for scripts)
        #[arg(long)]
        yes: bool,
        /// Show what would be written, change nothing
        #[arg(long)]
        dry_run: bool,
        /// Say what is connected, change nothing
        #[arg(long, conflicts_with_all = ["yes", "dry_run", "no_propose", "no_hooks"])]
        status: bool,
    },
    /// Remove a client's entry and revoke what its tool holds (v0.7.0.1)
    Disconnect {
        /// The client, by id
        client: String,
    },
    /// Called by the hooks an assistant runs: a program reads it (hidden).
    /// The client and the event are optional so that clap never refuses
    /// the command: on `UserPromptSubmit` an exit 2 blocks the prompt.
    #[command(hide = true)]
    Hook {
        #[arg(long)]
        agent_key: Option<PathBuf>,
        /// The assistant: `claude-code`
        client: Option<String>,
        /// The event: `session-start` or `user-prompt-submit`
        event: Option<String>,
        /// The cells to index (comma-separated; the `default` cell)
        #[arg(long, value_delimiter = ',', default_value = "default")]
        cells: Vec<String>,
    },
    /// Update or uninstall engramma itself (v0.7.0.1; uninstall v0.7.4)
    Self_ {
        #[command(subcommand)]
        action: SelfAction,
    },
    /// Alias of `self update` (hidden; the commands name the `self` form)
    #[command(hide = true)]
    Update {
        /// Only say whether a newer version is out
        #[arg(long)]
        check: bool,
    },
    /// Alias of `self uninstall` (hidden; the commands name the `self` form)
    #[command(hide = true)]
    Uninstall {
        /// No questions: the defaults
        #[arg(long)]
        yes: bool,
        /// Delete the memory too
        #[arg(long)]
        delete_memory: bool,
        /// Keep the search model
        #[arg(long)]
        keep_model: bool,
    },
    /// Manage cells
    Cell {
        #[command(subcommand)]
        action: CellAction,
    },
    /// Add, inspect, and forget documents (PDF, Office, web pages)
    Docs {
        #[command(subcommand)]
        action: DocsAction,
    },
    /// Add a note (body from a file or stdin)
    Add {
        /// File with the body markdown ("-" = stdin)
        file: String,
        /// Skip the embedding pass at the end (notes stay pending)
        #[arg(long)]
        no_embed: bool,
        /// Provenance (required)
        #[arg(long)]
        source: String,
        /// Reliability (required)
        #[arg(long)]
        confidence: String,
        /// Note type
        #[arg(long, default_value = "fact")]
        r#type: String,
        /// Title
        #[arg(long)]
        title: Option<String>,
        /// Tag (repeatable)
        #[arg(long = "tag")]
        tags: Vec<String>,
        /// Valid from (date or datetime)
        #[arg(long)]
        valid_from: Option<String>,
        /// Language override for stemming
        #[arg(long)]
        lang: Option<String>,
    },
    /// Read a note (id or id prefix)
    Get { id: String },
    /// Edit a note in $EDITOR and apply the difference
    Edit { id: String },
    /// Logical delete (tombstone)
    Rm { id: String },
    /// Promote a quarantined note to active
    Confirm { id: String },
    /// Right to be forgotten: the note, its versions, its edges and the
    /// payloads of its operations go, for good (v0.3)
    Purge {
        id: String,
        /// Why (kept in the log; never the content)
        #[arg(long)]
        reason: String,
        /// Skip the interactive confirmation (for scripts)
        #[arg(long)]
        yes: bool,
    },
    /// Close a note and replace it with a new one from a file
    Supersede {
        /// Note to close (id or prefix)
        old: String,
        /// File with the new note body
        file: String,
        #[arg(long)]
        source: String,
        #[arg(long)]
        confidence: String,
        #[arg(long, default_value = "fact")]
        r#type: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long = "tag")]
        tags: Vec<String>,
        #[arg(long)]
        valid_from: Option<String>,
    },
    /// Search notes
    Search {
        /// Query text
        text: String,
        /// text | vector | hybrid (default: hybrid when an embedder is ready)
        #[arg(long)]
        mode: Option<String>,
        /// Fusion for hybrid search: rrf | convex-0.3 | convex-0.5 | convex-0.7
        #[arg(long)]
        fusion: Option<String>,
        /// Abstention threshold for vector-only results (default 0.30)
        #[arg(long)]
        tau: Option<f32>,
        /// Drop `support: "weak"` results (vector-only, thin cosine margin:
        /// near in meaning, unconfirmed by any text match)
        #[arg(long)]
        strict: bool,
        #[arg(long, default_value = "10")]
        k: usize,
        /// Graph expansion 0-2 (default: 1 for memory, 0 for documents)
        #[arg(long)]
        hops: Option<u8>,
        /// Valid at this date (YYYY-MM-DD)
        #[arg(long)]
        as_of: Option<String>,
        #[arg(long = "tag")]
        tags: Vec<String>,
        #[arg(long = "type")]
        types: Vec<String>,
        #[arg(long)]
        include_quarantined: bool,
        #[arg(long)]
        lang: Option<String>,
        /// Include documents cells in the search (active by default when a
        /// documents cell exists and `--cell` is not set)
        #[arg(long, overrides_with = "no_docs")]
        with_docs: bool,
        /// Search only the target cell, excluding documents cells
        #[arg(long, overrides_with = "with_docs")]
        no_docs: bool,
    },
    /// Graph neighbours of an entity
    Neighbors {
        entity: String,
        #[arg(long, default_value = "1")]
        depth: u8,
        #[arg(long = "rel")]
        rels: Vec<String>,
        /// Include edges declared by quarantined notes
        #[arg(long)]
        include_quarantined: bool,
    },
    /// Shortest path between two entities
    Path {
        a: String,
        b: String,
        /// Include edges declared by quarantined notes
        #[arg(long)]
        include_quarantined: bool,
    },
    /// Tags (with children)
    Tags {
        prefix: Option<String>,
        /// Count quarantined notes too
        #[arg(long)]
        include_quarantined: bool,
    },
    /// Entities by prefix
    Entities { prefix: Option<String> },
    /// Notes about an entity ordered by validity
    Timeline {
        entity: String,
        /// Include edges declared by quarantined notes
        #[arg(long)]
        include_quarantined: bool,
    },
    /// Versions of a note (v0.5: who proposed, who decided, and why)
    History {
        id: String,
        /// Line-by-line diff between consecutive versions
        #[arg(long)]
        diff: bool,
    },
    /// The proposals queue and its decisions (v0.5)
    Proposals {
        /// Only this state (pending | accepted | rejected | reverted)
        #[arg(long)]
        state: Option<String>,
        /// Only this proposer (exact or prefix, e.g. `mcp:`)
        #[arg(long)]
        by: Option<String>,
        #[command(subcommand)]
        action: Option<ProposalsAction>,
    },
    /// The conflict copies to resolve (v0.6.4): who lost, when, in
    /// quarantine or not — the copy is a note, read it with `get`
    Conflicts {
        #[command(subcommand)]
        action: Option<ConflictsAction>,
    },
    /// The decisions registry: who, when, what, why (v0.5)
    Decisions {
        /// Only this actor (exact or prefix, e.g. `reviewer:`)
        #[arg(long)]
        by: Option<String>,
        /// Only decisions on this proposer's proposals (exact or prefix,
        /// e.g. `mcp:`) (v0.6.18)
        #[arg(long)]
        proposed_by: Option<String>,
        /// Decided since this date (YYYY-MM-DD)
        #[arg(long)]
        since: Option<String>,
        /// Decided until this date (YYYY-MM-DD, inclusive)
        #[arg(long)]
        until: Option<String>,
        /// Only this standing (active | reverted)
        #[arg(long)]
        state: Option<String>,
    },
    /// Cancel decisions — the git revert of the registry (v0.5)
    Revert {
        /// A decision op id (or its last-8 prefix)
        decision: Option<String>,
        /// Bulk: every decision of this actor (prefix), e.g. `reviewer:x`
        #[arg(long)]
        by: Option<String>,
        /// Bulk: every decision taken on this proposer's proposals (exact
        /// or prefix), e.g. `mcp:claude-code` (v0.6.18)
        #[arg(long)]
        proposed_by: Option<String>,
        /// Bulk: only decisions taken since this date (YYYY-MM-DD)
        #[arg(long)]
        since: Option<String>,
        /// Bulk: only decisions taken until this date (YYYY-MM-DD)
        #[arg(long)]
        until: Option<String>,
        /// Show what would happen, change nothing
        #[arg(long)]
        dry_run: bool,
        /// Skip the interactive confirmation (for scripts)
        #[arg(long)]
        yes: bool,
    },
    /// The grants: who may do what on which cell — list, concede, restrict,
    /// revoke, the tools and the queue of requests (v0.7.0)
    Grants {
        #[command(subcommand)]
        action: GrantsAction,
    },
    /// The cell's policy: who may propose, how far the machine may go (v0.5)
    Policy {
        #[command(subcommand)]
        action: PolicyAction,
    },
    /// The local review page: the queue, the decisions, the notes
    /// (127.0.0.1 only, Ctrl-C to stop) (v0.5)
    Review {
        /// Port (default: any free one)
        #[arg(long)]
        port: Option<u16>,
        /// Open the browser at the printed address
        #[arg(long)]
        open: bool,
    },
    /// The local JSON API for the app, on the loopback only (Ctrl-C to
    /// stop) (v0.7.1)
    Serve {
        /// Port (default: any free one)
        #[arg(long)]
        port: Option<u16>,
        /// The loopback address to listen on (default: 127.0.0.1; only
        /// 127.0.0.1 or ::1)
        #[arg(long)]
        listen: Option<std::net::IpAddr>,
        /// Internal flag used by the background user service: never print an
        /// entry URL, and exit 0 when another server already holds the root
        #[arg(long, hide = true)]
        service: bool,
    },
    /// The app: reuse a running serve, else start one (v0.7.1)
    App {
        /// Port (default: any free one)
        #[arg(long)]
        port: Option<u16>,
        /// Do not open the browser at the printed address
        #[arg(long)]
        no_open: bool,
    },
    /// Manage the background user service for `serve`
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
    /// Recover a note trashed by an assistant, using its last active version from history
    Recover { id: String, version: i64 },
    /// Restore a version
    Restore { id: String, version: i64 },
    /// Import a folder (Engramma export or `--obsidian` vault)
    Import {
        dir: PathBuf,
        /// Import a plain Obsidian vault
        #[arg(long)]
        obsidian: bool,
        /// Skip the embedding pass at the end (notes stay pending)
        #[arg(long)]
        no_embed: bool,
    },
    /// Export the cell as an Engramma folder
    Export { dir: PathBuf },
    /// Manage embedding models (list, pull, use)
    Model {
        #[command(subcommand)]
        action: ModelAction,
    },
    /// Embed pending notes with the configured embedder
    Embed {
        /// Re-embed every living note, even fresh ones
        #[arg(long)]
        all: bool,
    },
    /// Manage the devices of this data root (v0.6)
    Devices {
        #[command(subcommand)]
        action: DevicesAction,
    },
    /// Synchronize this data root's cells (v0.6)
    Sync {
        #[command(subcommand)]
        action: SyncAction,
    },
    /// The blind mailbox node (v0.6)
    Mailbox {
        #[command(subcommand)]
        action: MailboxAction,
    },
    /// Verify the log (hash chain + replay)
    Verify,
    /// Repair what verify found: the phantom notes' content moves to
    /// NEW ids, the old (purged) ids are forgotten by the rule
    Repair,
    /// Compact the log: register a checkpoint (no second copy of the cell)
    /// and forget the old payloads
    Compact {
        /// Keep the last N operations uncompacted (default 1000)
        #[arg(long, default_value_t = 1_000)]
        keep_last: i64,
        /// Also keep a snapshot FILE next to the cell (the v0.3.1 behavior:
        /// the logical state; purge scrubs it with the cell)
        #[arg(long)]
        keep_snapshot: bool,
        /// v0.6.15 (F2): the compaction is experimental — without this flag
        /// the command refuses and says why (the declared defects of the
        /// cut are open: crates/engramma-core/tests/open-defects.txt).
        /// v0.6.19: `--sperimentale`, the beta's name, still answers.
        #[arg(long, alias = "sperimentale")]
        experimental: bool,
    },
    /// Consolidation candidates: near duplicates and probable
    /// contradictions — the engine proposes, the application decides (v0.3)
    Consolidate {
        /// Max candidates per kind
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// The markdown view: two-way sync with a folder of notes (v0.3)
    Vault {
        #[command(subcommand)]
        action: VaultAction,
    },
    /// The OAuth grants of `mcp --http`: what waits for you, what you
    /// approved, and how to cut it off (v0.5.2)
    Oauth {
        #[command(subcommand)]
        action: OauthAction,
    },
    /// Manage local document import permissions and inspect origins (owner only)
    #[cfg(unix)]
    LocalSource {
        #[command(subcommand)]
        action: local_source::Action,
    },
    /// Start the MCP server (stdio, or HTTP with --http)
    Mcp {
        /// Private launch file from connect or agent-key (stdio only)
        #[arg(long, conflicts_with = "http")]
        agent_key: Option<PathBuf>,
        /// Opt into document import from an owner-approved source (stdio only)
        #[arg(long, requires="actor", conflicts_with_all=["http","write"])]
        import_source: Option<String>,
        /// Enable versioned note writes on a dedicated local stdio connection
        #[arg(long, requires="actor", conflicts_with_all=["http","write","import_source"])]
        direct: bool,
        /// Exposed cells (comma-separated; without this flag no cell is exposed)
        #[arg(long, value_delimiter = ',')]
        cells: Vec<String>,
        /// Cells that also accept PROPOSALS through `memory_propose`
        /// (comma-separated; a subset of --cells)
        #[arg(long, value_delimiter = ',')]
        write: Vec<String>,
        /// The label of this server's tool, `mcp:<actor>`: who signs the
        /// proposals (required with --write) and whose concessions
        /// `memory_grants` shows (v0.7.0: an identity for the reads too).
        /// stdio only: over HTTP the actor is the grant's label
        #[arg(long)]
        actor: Option<String>,
        /// Serve over HTTP on this loopback address instead of stdio
        /// (v0.5.2): `--http 127.0.0.1:8787`
        #[arg(long)]
        http: Option<String>,
        /// The https URL the tunnel publishes for this server (required
        /// with --http)
        #[arg(long)]
        public_url: Option<String>,
        /// Accept RFC 7591 dynamic client registration (off by default)
        #[arg(long)]
        allow_dcr: bool,
        /// Client compatibility shims: `chatgpt` adds the fixed-schema
        /// `search`/`fetch` tools its connectors want
        #[arg(long)]
        compat: Option<String>,
    },
}

#[derive(Subcommand)]
enum ServiceAction {
    /// Install and start the background service for this data root
    Install,
    /// Stop and remove the background service for this data root
    Uninstall,
    /// Show whether the background service is installed and running
    Status,
}

#[derive(Subcommand)]
enum SelfAction {
    /// Take the newest release and install it over this one
    Update {
        /// Only say whether a newer version is out: exit 0 when this is the
        /// newest, 10 when one is out
        #[arg(long)]
        check: bool,
    },
    /// Take Engramma away: the assistants, the model, the memory, the binary
    Uninstall {
        /// No questions: the defaults
        #[arg(long)]
        yes: bool,
        /// Delete the memory too
        #[arg(long)]
        delete_memory: bool,
        /// Keep the search model
        #[arg(long)]
        keep_model: bool,
    },
}

#[derive(Subcommand)]
enum OauthAction {
    /// The authorization requests waiting for your decision
    Pending,
    /// Approve one: the code is the one the user's browser shows
    Approve {
        /// The approval code shown in the browser (`XXXX-XXXX`)
        code: String,
        /// How this connection's proposals sign: `mcp:<label>`
        /// ([a-z0-9-]{1,32})
        #[arg(long)]
        label: String,
        /// Keep only these cells of what the server offers (comma-separated)
        #[arg(long, value_delimiter = ',')]
        cells: Vec<String>,
        /// Keep only these scopes (memory:read, memory:propose)
        #[arg(long, value_delimiter = ',')]
        scope: Vec<String>,
        /// Skip the interactive confirmation (for scripts)
        #[arg(long)]
        yes: bool,
    },
    /// Refuse one (or, with --all, every pending request at once)
    Deny {
        /// The code the user's browser shows
        code: Option<String>,
        /// Refuse EVERY pending request (the flood answer)
        #[arg(long)]
        all: bool,
    },
    /// The grants: label, client, cells, scopes, when, last use
    Grants,
    /// Revoke a grant (or all of them): its tokens die at the next request
    Revoke {
        /// The grant's label
        grant: Option<String>,
        /// Every grant
        #[arg(long)]
        all: bool,
    },
    /// The event log: approvals, refusals, revocations, alarms
    Log,
}

#[derive(Subcommand)]
enum ProposalsAction {
    /// One proposal in full: note, proposer, decision, reviewer metadata
    Show { id: String },
    /// Accept it: the note becomes active (with --edit, fix the text first)
    Accept {
        id: String,
        /// Edit the text in $EDITOR before accepting
        #[arg(long)]
        edit: bool,
        /// Skip the embedding pass (the note stays without vector, like add)
        #[arg(long)]
        no_embed: bool,
    },
    /// Reject it: the lapide keeps the text, the revert can undo
    Reject {
        id: String,
        /// Why
        #[arg(long)]
        reason: Option<String>,
    },
    /// Retry the FAILED automatic reviews (never the escalated ones)
    Review,
}

#[derive(Subcommand)]
enum ConflictsAction {
    /// Read one copy in full (v0.6.5): the original's body, the copy's
    /// body and the fork's — the quarantined copies too, which `get`
    /// never shows
    Show {
        /// The cell that holds the conflict
        cell: String,
        /// The copy's id (or prefix)
        id: String,
    },
    /// Resolve one copy: `--keep original` (the delete), `--keep copy`
    /// (the copy's body wins), `--keep merged --body-file <f>` (the hand
    /// merge; `-` = stdin)
    Resolve {
        /// The copy's id (or prefix)
        id: String,
        /// original | copy | merged
        #[arg(long)]
        keep: String,
        /// The merged body, from a file or stdin (`-`), with --keep merged
        #[arg(long)]
        body_file: Option<String>,
    },
}

/// `engramma grants …` (v0.7.0, DESIGN § 8.7). A human surface: it may
/// widen and restrict; the device signs the act. `manage` and `share` are
/// the owner's alone and no command gives them.
#[derive(Subcommand)]
enum GrantsAction {
    /// Preview or apply a permission profile to a linked local tool
    Profile(profiles::Plan),
    /// The concessions of this root (the owner sees all), and the open requests
    List {
        /// Only the concessions that touch this cell
        #[arg(long)]
        on: Option<String>,
        #[command(flatten)]
        subject: grantscli::SubjectArgs,
    },
    /// The tools linked to this root
    Tools,
    /// The tools: link one by hand
    Tool {
        #[command(subcommand)]
        action: GrantsToolAction,
    },
    /// Give a subject some actions on a cell (`--on`; every cell when left out)
    Concede {
        #[command(flatten)]
        subject: grantscli::SubjectArgs,
        /// The cell (`--on`); every cell when left out
        #[arg(long)]
        on: Option<String>,
        /// read, propose, add, update, importpdf, importdocs, readonce, trash, createcell, write, delete (comma-separated)
        #[arg(long, value_delimiter = ',')]
        actions: Vec<String>,
        /// When it ends: YYYY-MM-DD, +30d, +12h or never (the default)
        #[arg(long)]
        until: Option<String>,
        /// Why, for the audit
        #[arg(long)]
        note: Option<String>,
    },
    /// Narrow a concession by id: fewer actions, a nearer end (never wider)
    Restrict {
        /// The concession's id
        grant: String,
        /// The actions it keeps; none = it ends now
        #[arg(long, value_delimiter = ',')]
        actions: Vec<String>,
        /// The nearer end
        #[arg(long)]
        until: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// End a concession by its id, or everything a subject holds (`--tool`,
    /// `--host`, `--all-hosts`; on one cell with `--on`)
    Revoke {
        /// A concession's id
        target: Option<String>,
        #[command(flatten)]
        subject: grantscli::SubjectArgs,
        /// Only on this cell (`--on`, with a subject)
        #[arg(long)]
        on: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Ask on behalf of a subject (what `memory_request_grant` writes)
    Request {
        #[command(flatten)]
        subject: grantscli::SubjectArgs,
        /// The cell (`--on`)
        #[arg(long)]
        on: String,
        #[arg(long, value_delimiter = ',')]
        actions: Vec<String>,
        #[arg(long)]
        until: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// The open requests
    Queue,
    /// Say no to a request by id
    Deny {
        request: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// Grant what a request asked (the request closes)
    Answer {
        request: String,
        /// When the concession ends; the request's own end when left out
        #[arg(long)]
        until: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// What the judge says now for an actor on a cell
    Explain {
        /// The actor as the operations name it (`mcp:<label>`, `tool:<id>`, `homun:bot-7`, `user@cli`)
        actor: String,
        /// The cell
        cell: String,
        /// The actions to ask about; all when left out
        #[arg(long, value_delimiter = ',')]
        actions: Vec<String>,
    },
}

/// `engramma grants tool …`
#[derive(Subcommand)]
enum GrantsToolAction {
    /// Link a tool by hand: prints its id and the actor it signs with
    Add {
        /// The label (lowercase letters, digits and `-`): its actor is `mcp:<label>`
        label: String,
    },
}

#[derive(Subcommand)]
enum PolicyAction {
    /// The current policy
    Show,
    /// Change it: `write=... reviewer=... min_confidence=... kinds=a,b
    /// allow_supersede=... max_auto_per_hour=...` (only from here — never
    /// from the web, never from MCP)
    Set { pairs: Vec<String> },
}

#[derive(Subcommand)]
enum VaultAction {
    /// Export the cell into the folder and bind every note to its file
    Init { dir: PathBuf },
    /// One reconciliation, with the report
    Sync {
        dir: PathBuf,
        /// Proceed even when too many files vanished at once
        #[arg(long)]
        allow_deletions: bool,
    },
    /// Reconcile on filesystem events (500 ms debounce) and every 60 s;
    /// Ctrl-C exits
    Watch { dir: PathBuf },
    /// Detach a view (v0.4): the cell forgets it and ITS bindings — the
    /// files stay on disk, they were never the engine's. Accepts the
    /// folder or the view id (even just its first 8 characters).
    Unbind { dir_or_view_id: String },
}

#[derive(Subcommand)]
enum ModelAction {
    /// List the known models and their state in this cell
    List,
    /// Download a model (pinned revision, sha256-verified)
    Pull { id: String },
    /// Set the cell's embedding model (blue/green: builds while the old one serves)
    Use { id: String },
}

/// The relay flags every command that binds an endpoint carries (R2):
/// `--relay <url>` for one's own, `--no-relay` for direct connections only,
/// nothing for the saved choice (n0's public relays when nothing is saved).
#[derive(clap::Args)]
struct RelayArgs {
    /// A relay of one's own (https://host:port)
    #[arg(long, conflicts_with = "no_relay")]
    relay: Option<String>,
    /// No relay: direct connections only
    #[arg(long)]
    no_relay: bool,
}

/// The flags to the sync layer's resolver: `Some` when given explicitly
/// (it wins over what is saved), `None` when the saved choice rules.
fn relay_flag(args: &RelayArgs) -> Option<engramma_sync::relay::RelayChoice> {
    if let Some(url) = &args.relay {
        Some(engramma_sync::relay::RelayChoice::Own(url.clone()))
    } else if args.no_relay {
        Some(engramma_sync::relay::RelayChoice::Disabled)
    } else {
        None
    }
}

#[derive(Subcommand)]
enum DevicesAction {
    /// Create the device key (or show the existing one)
    Init,
    /// Bind the pairing endpoint and print the invite ticket with the real
    /// address; waits (10 minutes, one use) for the device that enters
    Invite {
        /// This device's name in the list, when it is the first
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        relay: RelayArgs,
    },
    /// Print a short pairing code
    Code {
        /// This device's name in the list, when it is the first
        #[arg(long)]
        name: Option<String>,
        #[command(flatten)]
        relay: RelayArgs,
    },
    /// Join with a ticket or a code
    Join {
        /// The ticket (textual) or the code (NUMBER-WORD-WORD)
        ticket_or_code: String,
        /// This device's name
        #[arg(long)]
        name: String,
        #[command(flatten)]
        relay: RelayArgs,
    },
    /// List the devices (name, short id, last contact, epochs)
    List,
    /// Remove a device (rotates every shared cell's key)
    Remove { name: String },
    /// The device list's own log
    Log,
}

#[derive(Subcommand)]
enum SyncAction {
    /// Share a cell with the other devices (adopt + key epoch 0)
    Share { cell: String },
    /// Stop sharing a cell from here (copies elsewhere stay)
    Unshare { cell: String },
    /// One pass with every reachable device and the mailbox, then exit
    Run {
        #[command(flatten)]
        relay: RelayArgs,
    },
    /// Serve: sync on every local write and every 5 minutes
    Serve {
        #[command(flatten)]
        relay: RelayArgs,
    },
    /// Per cell: devices, last session, pending ops, frontier, epoch
    Status,
    /// The conflict copies this copy holds
    Conflicts,
}

#[derive(Subcommand)]
enum MailboxAction {
    /// Run the blind mailbox node
    Serve {
        /// The node's data root
        #[arg(long)]
        root: PathBuf,
        #[command(flatten)]
        relay: RelayArgs,
    },
    /// Add the mailbox to this data root's device list
    Add { ticket: String },
    /// Remove the mailbox
    Remove,
    /// The mailbox's health
    Status,
}

#[derive(Subcommand)]
enum DocsAction {
    /// Add one or more document files (PDF, DOCX, PPTX, XLSX, HTML, TXT, Markdown, CSV) or web URLs
    Add {
        /// File paths or HTTP(S) URLs to add
        #[arg(required = true)]
        inputs: Vec<String>,
        /// Skip the embedding pass at the end (passages stay pending)
        #[arg(long)]
        no_embed: bool,
    },
    /// List documents in the documents cell
    List,
    /// Show a document and its passages with anchors
    Show {
        /// Document id (or unique id prefix/suffix)
        id: String,
    },
    /// Correct the extracted text of a passage (keeps original file and anchor intact)
    Fix {
        /// Passage id (or unique id prefix/suffix)
        id: String,
        /// Corrected text for the passage
        #[arg(long, conflicts_with = "file")]
        text: Option<String>,
        /// Read the corrected text from a file (`-` for stdin)
        #[arg(long, conflicts_with = "text")]
        file: Option<PathBuf>,
        /// Skip the embedding pass after writing (passage stays pending)
        #[arg(long)]
        no_embed: bool,
    },
    /// Rename a document's display title (keeps full_title and updates citations)
    Rename {
        /// Document id (or unique id prefix/suffix)
        id: String,
        /// New display title for the document
        title: String,
        /// Skip the embedding pass after writing
        #[arg(long)]
        no_embed: bool,
    },
    /// Forget a document, all its passages, and its unreferenced original blob
    Forget {
        /// Document id (or unique id prefix/suffix)
        id: String,
        /// Skip the interactive confirmation (required without a terminal)
        #[arg(long)]
        yes: bool,
        /// Why (kept in the purge log; never the content)
        #[arg(long)]
        reason: Option<String>,
    },
    /// Read one document file and emit ReadDocument JSON on stdout (internal)
    #[command(hide = true, name = "read-child")]
    ReadChild {
        /// Path to the document file
        path: PathBuf,
        /// Document MIME type (or "auto")
        mime: String,
        /// Maximum file size in bytes
        #[arg(long, default_value_t = engramma_docs::DEFAULT_MAX_FILE_BYTES)]
        max_bytes: u64,
        /// Maximum number of pages or slides
        #[arg(long, default_value_t = engramma_docs::DEFAULT_MAX_PAGES)]
        max_pages: u32,
    },
}

#[derive(Subcommand)]
enum CellAction {
    /// List cells
    List,
    /// Create a cell
    Create {
        name: String,
        /// Create a documents cell (holds only `document` and `passage` notes)
        #[arg(long)]
        documents: bool,
    },
    /// Forget a whole cell: its notes, its files (WAL and snapshots
    /// included) and the note files of its bound views (v0.4.2) —
    /// irreversible
    Drop {
        name: String,
        /// Why (the caller's audit trail; the engine keeps no registry)
        #[arg(long)]
        reason: String,
    },
}

pub(crate) fn root(cli: &Cli) -> PathBuf {
    cli.root.clone().unwrap_or_else(default_root)
}

/// The root nobody named with `--root`: the one `ENGRAMMA_ROOT` names,
/// else `~/.engramma`, else `.engramma` of the current folder — what
/// `engramma mcp` starts from when it is given no root. v0.7.1: the root
/// a client's entry points at when its arguments name none, as the
/// assistants route reads it, in the environment of the server.
pub(crate) fn default_root() -> PathBuf {
    std::env::var("ENGRAMMA_ROOT")
        .ok()
        .map(PathBuf::from)
        .or_else(home_root)
        .unwrap_or_else(|| PathBuf::from(".engramma"))
}

fn home_root() -> Option<PathBuf> {
    platform::home_dir().map(|home| home.join(".engramma"))
}

/// Create the data root and the `default` cell — what `engramma init`
/// does, and what `connect` does when it finds no root (v0.7.0.1).
/// Idempotent: what is there stays. Back comes the root.
pub(crate) fn init_root(cli: &Cli) -> Result<PathBuf, CliError> {
    let r = root(cli);
    // the root is the owner's folder before anything is born in it: on
    // Windows a new file inherits ITS access list
    engramma_core::private::prepare_root(&r)?;
    std::fs::create_dir_all(cells_dir(&r))?;
    // v0.7.0: the grants registry is born with the root — the first
    // act is the basic concession of «personale libero», which
    // opens the era — and the device key with it; the cell
    // `default` is born AFTER it, through the factory (tappa 3: the
    // registry exists before the first cell, and the cell opens
    // under the judge)
    let key = engramma_sync::device::DeviceKey::load_or_create(&r)
        .map_err(|e| CliError::internal(e.to_string()))?;
    let grants = grantscli::open_root_grants(&r, &key)?;
    let default = cell_path(cli, "default")?;
    if !default.exists() {
        let judge = grants.handle.as_judge();
        engramma_core::RootCells::new(&r, judge).create(&default, "default", USER_AT_CLI)?;
    }
    Ok(r)
}

fn cells_dir(r: &Path) -> PathBuf {
    r.join("cells")
}

fn cell_path(cli: &Cli, name: &str) -> Result<PathBuf, CliError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        || name.starts_with('-')
    {
        return Err(CliError::usage(format!(
            "cell name `{name}` is invalid (use lowercase letters, digits, - and _)"
        )));
    }
    Ok(cells_dir(&root(cli)).join(format!("{name}.sqlite")))
}

pub(crate) fn open_cell(cli: &Cli) -> Result<Cell, CliError> {
    let path = cell_path(cli, cli.cell_name())?;
    let cell = open_cell_armed(&path)?;
    Ok(cell)
}

/// v0.6.22: open a cell to AUDIT it — as it is ([`Cell::open_as_is`]).
/// The audit never writes: what a writer owes the cell (the rebuild of
/// its derived state under today's rules) is left to a writer, and no
/// signer is armed — a key is never created for an audit.
fn open_cell_to_audit(cli: &Cli) -> Result<Cell, CliError> {
    let path = cell_path(cli, cli.cell_name())?;
    Cell::open_as_is(&path).map_err(|e| {
        if matches!(e, CellError::SchemaTooNew { .. }) {
            CliError::from(e)
        } else {
            CliError::internal(format!(
                "cell `{}`: {e} (run `engramma init` first?)",
                path.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default()
            ))
        }
    })
}

/// The words of an open that failed: a newer schema is said as itself, the
/// rest is internal and names the cell.
pub(crate) fn open_cell_error(path: &std::path::Path, e: CellError) -> CliError {
    if matches!(e, CellError::SchemaTooNew { .. }) {
        CliError::from(e)
    } else {
        CliError::internal(format!(
            "cell `{}`: {e} (run `engramma init` first?)",
            path.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        ))
    }
}

/// Open a cell and arm the sync era's signer when this root has a device
/// key: every LOCAL write on a shared cell must carry its device and
/// signature, or the peers' gate refuses it (rightly).
///
/// v0.7.0 (tappa 3): the cell opens through the root's FACTORY — the root's
/// grants (the registry, its era at the first access) and the judge come
/// with the open, in one place ([`RootGrants::open_cell`]).
pub(crate) fn open_cell_armed(path: &std::path::Path) -> Result<Cell, CliError> {
    // the root two levels up from cells/<name>.sqlite
    let Some(root) = path.parent().and_then(|c| c.parent()) else {
        return Cell::open_unjudged(path).map_err(|e| open_cell_error(path, e));
    };
    let key = match engramma_sync::device::DeviceKey::load_or_create(root) {
        Ok(key) => key,
        // the drive cannot keep the key private: that is said, never got
        // round by opening the cell without its judge
        Err(engramma_sync::Error::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported => {
            return Err(CliError::from(e));
        }
        // a root with a registry or a key is ours, and its cells have a
        // judge: a key that cannot be read is said, not a way past it. What
        // cannot be looked at counts as there
        Err(e)
            if ["grants.db", "device.key"].iter().any(|name| {
                !matches!(root.join(name).symlink_metadata(),
                    Err(why) if why.kind() == std::io::ErrorKind::NotFound)
            }) =>
        {
            return Err(CliError::internal(format!(
                "the device key of {} cannot be used: {e}",
                root.display()
            )));
        }
        // a root without a device key is no root of ours: the cell as it is
        Err(_) => return Cell::open_unjudged(path).map_err(|e| open_cell_error(path, e)),
    };
    let grants = grantscli::open_root_grants(root, &key)?;
    let cell = grants.open_cell(root, path)?;
    cell.set_signer(std::sync::Arc::new(
        engramma_sync::arrival::DeviceSigner::new(&key),
    ))
    .ok();
    Ok(cell)
}

fn parse_confidence(s: &str) -> Result<Confidence, CliError> {
    Confidence::parse(s).map_err(|e| CliError::usage(e.to_string()))
}

fn parse_type(s: &str) -> Result<NoteType, CliError> {
    NoteType::parse(s).map_err(|e| CliError::usage(e.to_string()))
}

fn parse_validity(s: &str) -> Result<Option<Validity>, CliError> {
    if s.is_empty() {
        return Ok(None);
    }
    Validity::parse(s)
        .map(Some)
        .map_err(|e| CliError::usage(e.to_string()))
}

fn read_body(file: &str) -> Result<String, CliError> {
    if file == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| CliError::internal(format!("stdin: {e}")))?;
        Ok(buf)
    } else {
        std::fs::read_to_string(file).map_err(|e| CliError::usage(format!("{file}: {e}")))
    }
}

// Every field of a note as an explicit argument: the count is the point.
#[allow(clippy::too_many_arguments)]
fn build_note(
    id: Ulid,
    now: At,
    body: String,
    note_type: NoteType,
    title: Option<String>,
    tags: Vec<String>,
    valid_from: Option<Validity>,
    lang: Option<Lang>,
    source: &str,
    confidence: Confidence,
) -> Note {
    let status = if confidence == Confidence::External {
        Status::Quarantined
    } else {
        Status::Active
    };
    Note {
        id,
        note_type,
        title,
        body,
        tags,
        scope: None,
        lang,
        source: source.to_string(),
        confidence,
        status,
        valid_from,
        valid_to: None,
        supersedes: vec![],
        created_at: now,
        updated_at: now,
        extensions: vec![],
    }
}

fn parse_as_of(s: &str) -> Result<time::OffsetDateTime, CliError> {
    Validity::parse(s)
        .map(|v| v.start())
        .map_err(|e| CliError::usage(format!("--as-of: {e}")))
}

pub(crate) fn print_json(v: &serde_json::Value) {
    println!("{}", serde_json::to_string_pretty(v).unwrap_or_default());
}

fn main() -> ExitCode {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--latin-child")) {
        return docs::ocr::latin::child();
    }
    // v0.7.0.1: the client of the updater brought rustls a second provider
    // of cryptography (aws-lc-rs) next to `ring`, the one this binary always
    // spoke — and a rustls with two cannot pick one on its own. `ring` is
    // the process's, as it was before: no road of the binary finds the
    // choice missing.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let cli = Cli::parse();
    // v0.7.0.1: the check for a newer version starts before the command
    // does its work, and is said at its end (update.rs)
    let notice = update::Notice::start(&cli);
    let result = run(&cli);
    if let Some(notice) = notice {
        notice.finish();
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            // a command that said it all and ends with a code of its own
            // says nothing more
            if !e.message.is_empty() {
                eprintln!("engramma: {e}");
            }
            ExitCode::from(e.code.clamp(1, 255) as u8)
        }
    }
}

fn run(cli: &Cli) -> Result<(), CliError> {
    // v0.7.2: a memory on a Windows drive under WSL works, badly — said
    // on stderr by the commands that open it for long, and they go on
    if matches!(
        cli.command,
        Command::Init
            | Command::App { .. }
            | Command::Serve { .. }
            | Command::Review { .. }
            | Command::Mcp { .. }
    ) {
        platform::warn_if_on_windows_drive(&root(cli));
    }
    match &cli.command {
        Command::MigrateArchive {
            source,
            backup,
            apply_and_retire,
        } => recovery::migration::run(cli, source, backup, *apply_and_retire),
        Command::RecoverArchive { backup, apply } => recovery::run(cli, backup, *apply),
        Command::AgentKey { label, rotate } => {
            let root = root(cli);
            if !root.join("grants.db").is_file() {
                return Err(CliError::usage("unknown agent"));
            }
            let reg = engramma_core::GrantRegistry::open(&root).map_err(CliError::from_registry)?;
            if *rotate {
                engramma_mcp::credential::revoke(&root, label)
                    .map_err(|e| CliError::internal(e.to_string()))?;
            }
            let path = engramma_mcp::credential::issue(&root, label, &reg)
                .map_err(|e| CliError::usage(e.to_string()))?;
            if cli.json {
                print_json(&serde_json::json!({"agent_key":path}));
            } else {
                println!("{}", path.display());
            }
            Ok(())
        }
        Command::Init => {
            let r = init_root(cli)?;
            if cli.json {
                print_json(&serde_json::json!({ "root": r.display().to_string() }));
            } else {
                println!("initialized: {}", r.display());
                // v0.7.0.1: from the installation to the use in a minute
                println!("Next: engramma connect");
            }
            Ok(())
        }
        Command::Setup(a) => setup::run(cli, a),
        Command::Connect {
            client,
            cells,
            no_propose,
            propose,
            hooks,
            no_hooks,
            yes,
            dry_run,
            status,
        } => connect::run(
            cli,
            &connect::ConnectArgs {
                client,
                cells,
                no_propose: *no_propose || !*propose,
                hooks: *hooks,
                no_hooks: *no_hooks,
                yes: *yes,
                dry_run: *dry_run,
                status: *status,
            },
        ),
        Command::Disconnect { client } => connect::disconnect(cli, client),
        Command::Hook {
            agent_key,
            client,
            event,
            cells,
        } => {
            let r = root(cli);
            let valid = agent_key.as_ref().is_some_and(|key| {
                r.join("grants.db").is_file()
                    && engramma_core::GrantRegistry::open(&r).is_ok_and(|reg| {
                        engramma_mcp::credential::Session::authenticate(
                            &r,
                            "claude-code",
                            key,
                            &reg,
                        )
                        .is_ok()
                    })
            });
            hook::run(cli, client.as_deref(), event.as_deref(), cells, valid);
            Ok(())
        }
        Command::Self_ { action } => match action {
            SelfAction::Update { check } => update::self_update(cli, *check),
            SelfAction::Uninstall {
                yes,
                delete_memory,
                keep_model,
            } => update::uninstall::self_uninstall(
                cli,
                &update::uninstall::UninstallArgs {
                    yes: *yes,
                    delete_memory: *delete_memory,
                    keep_model: *keep_model,
                },
            ),
        },
        Command::Update { check } => update::self_update(cli, *check),
        Command::Uninstall {
            yes,
            delete_memory,
            keep_model,
        } => update::uninstall::self_uninstall(
            cli,
            &update::uninstall::UninstallArgs {
                yes: *yes,
                delete_memory: *delete_memory,
                keep_model: *keep_model,
            },
        ),
        Command::Cell { action } => run_cell(cli, action),
        Command::Docs { action } => match action {
            DocsAction::Add { inputs, no_embed } => docs::cli::run_add(cli, inputs, *no_embed),
            DocsAction::List => docs::cli::run_list(cli),
            DocsAction::Show { id } => docs::cli::run_show(cli, id),
            DocsAction::Fix {
                id,
                text,
                file,
                no_embed,
            } => docs::cli::run_fix(cli, id, text.as_deref(), file.as_deref(), *no_embed),
            DocsAction::Rename {
                id,
                title,
                no_embed,
            } => docs::cli::run_rename(cli, id, title, *no_embed),
            DocsAction::Forget { id, yes, reason } => {
                docs::cli::run_forget(cli, id, *yes, reason.as_deref())
            }
            DocsAction::ReadChild {
                path,
                mime,
                max_bytes,
                max_pages,
            } => docs::run_read_child(path, mime, *max_bytes, *max_pages),
        },
        Command::Add {
            file,
            no_embed,
            source,
            confidence,
            r#type,
            title,
            tags,
            valid_from,
            lang,
        } => {
            let cell = open_cell(cli)?;
            let body = read_body(file)?;
            let confidence = parse_confidence(confidence)?;
            let note_type = parse_type(r#type)?;
            let lang = match lang.as_deref() {
                Some(l) => Some(Lang::parse(l).map_err(|e| CliError::usage(e.to_string()))?),
                None => None,
            };
            let now = At(time::OffsetDateTime::now_utc());
            let note = build_note(
                engramma_core::id::new_ulid().map_err(CliError::from)?,
                now,
                body,
                note_type,
                title.clone(),
                tags.clone(),
                parse_validity(valid_from.as_deref().unwrap_or(""))?,
                lang,
                source,
                confidence,
            );
            cell.put_note(&note, USER_AT_CLI)?;
            let embedded = if *no_embed {
                None
            } else {
                embed_after_write(cli, &cell)?
            };
            if cli.json {
                let mut v = serde_json::json!({ "id": note.id.to_string() });
                if let Some((done, remaining)) = embedded {
                    v["embedded"] = done.into();
                    v["pending"] = remaining.into();
                }
                print_json(&v);
            } else {
                println!("added: {}", note.id);
                if let Some((done, remaining)) = embedded {
                    println!("embedded: {done} (pending: {remaining})");
                }
            }
            Ok(())
        }
        Command::Get { id } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            let note = cell.get(&id)?;
            if cli.json {
                print_json(&note_json(&note));
            } else {
                if matches!(note.status, Status::Quarantined | Status::Deleted) {
                    println!("⚠ status: {}", note.status.as_str());
                }
                println!(
                    "{}",
                    note.serialize()
                        .map_err(|e| CliError::internal(e.to_string()))?
                );
            }
            Ok(())
        }
        Command::Edit { id } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            let note = cell.get(&id)?;
            let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".to_string());
            let tmp = tempfile_in_engramma_tmp()?;
            std::fs::write(
                &tmp,
                note.serialize()
                    .map_err(|e| CliError::internal(e.to_string()))?,
            )?;
            let status = std::process::Command::new(&editor)
                .arg(&tmp)
                .status()
                .map_err(|e| CliError::internal(format!("{editor}: {e}")))?;
            if !status.success() {
                std::fs::remove_file(&tmp).ok();
                return Err(CliError::internal(format!("{editor} exited with {status}")));
            }
            let edited = std::fs::read_to_string(&tmp)?;
            std::fs::remove_file(&tmp).ok();
            let parsed = engramma_core::format::parse(&edited, engramma_core::ParseMode::Strict)
                .map_err(CliError::from)?;
            let mut n = parsed.note;
            if n.id != note.id {
                return Err(CliError::usage("the note id cannot change in edit"));
            }
            n.created_at = note.created_at; // not editable
            if n == note {
                if !cli.json {
                    println!("no changes");
                }
                return Ok(());
            }
            let patch = NotePatch {
                title: (n.title != note.title).then(|| n.title.clone()),
                body: (n.body != note.body).then(|| n.body.clone()),
                tags: (n.tags != note.tags).then(|| n.tags.clone()),
                scope: (n.scope != note.scope).then(|| n.scope.clone()),
                lang: n.lang.filter(|l| Some(*l) != note.lang),
                source: (n.source != note.source).then(|| n.source.clone()),
                confidence: (n.confidence != note.confidence).then_some(n.confidence),
                valid_from: (n.valid_from != note.valid_from).then_some(n.valid_from),
                valid_to: (n.valid_to != note.valid_to).then_some(n.valid_to),
                extensions: (n.extensions != note.extensions).then(|| n.extensions.clone()),
            };
            cell.patch_note(&id, &patch, USER_AT_CLI)?;
            if cli.json {
                print_json(&serde_json::json!({ "id": id.to_string(), "patched": true }));
            } else {
                println!("updated: {}", id);
            }
            Ok(())
        }
        Command::Rm { id } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            cell.delete_note(&id, USER_AT_CLI)?;
            report_ok(cli, "deleted (tombstone)", &id.to_string());
            Ok(())
        }
        Command::Confirm { id } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            cell.confirm(&id, USER_AT_CLI)?;
            report_ok(cli, "confirmed", &id.to_string());
            Ok(())
        }
        Command::Purge { id, reason, yes } => {
            let cell = open_cell(cli)?;
            let note_id = cell.resolve_note_id(id)?;
            let note = cell.get(&note_id)?;
            if !*yes {
                println!(
                    "about to purge \"{}\" ({}) for good:",
                    note.display_title(),
                    engramma_core::id::id8(&note_id)
                );
                println!("  the note, its versions, the edges it declares and its vectors");
                println!("  go, with the payloads of its operations in the log.");
                println!("Exports made before now are outside the engine's control.");
                print!("proceed? [y/N] ");
                use std::io::Write as _;
                std::io::stdout().flush().ok();
                let mut answer = String::new();
                std::io::stdin()
                    .read_line(&mut answer)
                    .map_err(|e| CliError::internal(format!("stdin: {e}")))?;
                if !said_yes(&answer) {
                    if !cli.json {
                        println!("aborted");
                    }
                    return Ok(());
                }
            }
            // v0.4.1 (P0.2): the purge that knows about the views lives in
            // one place now — `engramma_vault::purge_everywhere`, shared
            // with the Node binding. The messages and the exit codes are
            // the ones the CLI has printed since v0.3.2/v0.4.
            let (report, problems) =
                engramma_vault::purge_everywhere(&cell, &note_id, reason, USER_AT_CLI).map_err(
                    |e| match e {
                        engramma_vault::VaultError::Cell(c) => c.into(),
                        other => CliError::internal(format!("purge: {other}")),
                    },
                )?;
            for problem in &problems {
                eprintln!("engramma: {}", problem.reason);
            }
            if cli.json {
                print_json(&serde_json::json!({
                    "purged": note_id.to_string(),
                    "forgotten_payloads": report.forgotten_payloads,
                    "scrubbed": report.scrubbed,
                    "pending": report.pending,
                }));
            } else {
                println!(
                    "purged: {} ({} payloads forgotten)",
                    note_id, report.forgotten_payloads
                );
            }
            if !report.pending.is_empty() {
                // the purge is not done: say so, with its own exit code
                let why = report
                    .pending
                    .iter()
                    .map(|p| match p.as_str() {
                        "wal" => "the WAL was not truncated (a reader held \
                                  the cell open; retried at the next write)"
                            .to_string(),
                        "vault" => "a markdown view was unreachable \
                                    (`vault sync` finishes the job, or \
                                    `vault unbind` detaches it)"
                            .to_string(),
                        // v0.6.7 (G3): a snapshot the scrub left something
                        // in — the file is named, the words say the rest
                        other => {
                            format!("{other}: the snapshot still holds rows of the purged family")
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("; ");
                return Err(CliError::incomplete_forgetting(format!(
                    "incomplete forgetting ({}): {why}",
                    report.pending.join(", ")
                )));
            }
            Ok(())
        }
        Command::Supersede {
            old,
            file,
            source,
            confidence,
            r#type,
            title,
            tags,
            valid_from,
        } => {
            let cell = open_cell(cli)?;
            let old_id = cell.resolve_note_id(old)?;
            let body = read_body(file)?;
            let confidence = parse_confidence(confidence)?;
            let now = At(time::OffsetDateTime::now_utc());
            let new = build_note(
                engramma_core::id::new_ulid().map_err(CliError::from)?,
                now,
                body,
                parse_type(r#type)?,
                title.clone(),
                tags.clone(),
                parse_validity(valid_from.as_deref().unwrap_or(""))?,
                None,
                source,
                confidence,
            );
            cell.supersede(&old_id, &new, None, USER_AT_CLI)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "closed": old_id.to_string(),
                    "new": new.id.to_string(),
                }));
            } else {
                println!("superseded: {} → {}", old_id, new.id);
            }
            Ok(())
        }
        Command::Search {
            text,
            mode,
            fusion,
            tau,
            strict,
            k,
            hops,
            as_of,
            tags,
            types,
            include_quarantined,
            lang,
            with_docs,
            no_docs,
        } => {
            let r = root(cli);
            let include_docs = if *no_docs {
                false
            } else if *with_docs {
                true
            } else {
                cli.cell.is_none()
            };
            let mut target_cells: Vec<(String, Cell)> = Vec::new();
            let primary_name = cli.cell_name().to_string();
            let primary_path = cell_path(cli, &primary_name)?;
            if primary_path.exists() || !include_docs {
                target_cells.push((primary_name.clone(), open_cell(cli)?));
            }
            if include_docs {
                for doc_cell_name in connect::document_cells(&r) {
                    if target_cells.iter().any(|(n, _)| n == &doc_cell_name) {
                        continue;
                    }
                    let p = cell_path(cli, &doc_cell_name)?;
                    target_cells.push((doc_cell_name, open_cell_armed(&p)?));
                }
            }
            if target_cells.is_empty() {
                target_cells.push((primary_name, open_cell(cli)?));
            }

            let mut q = Query::text(text).k(*k);
            q.filters.include_quarantined = *include_quarantined;
            if let Some(a) = as_of {
                q.filters.as_of = Some(parse_as_of(a)?);
            }
            for t in tags {
                q.filters.tags.push(t.clone());
            }
            for t in types {
                q.filters.types.push(parse_type(t)?);
            }
            if let Some(l) = lang {
                q.lang = Some(Lang::parse(l).map_err(|e| CliError::usage(e.to_string()))?);
            }
            if let Ok(spec) = std::env::var("ENGRAMMA_GRAPH")
                && !spec.is_empty()
            {
                let o = parse_graph_env(&spec)?;
                q.weights.graph_policy = o.policy;
                q.weights.graph_weight = o.weight;
                q.weights.graph_seeding = o.seeding;
            }

            let embedder = load_embedder_or_warn(cli)?;
            if let Some(m) = mode.as_deref()
                && !matches!(m, "text" | "vector" | "hybrid")
            {
                return Err(CliError::usage(format!(
                    "unknown --mode `{m}` (text, vector, hybrid)"
                )));
            }
            let parsed_fusion = match fusion.as_deref() {
                Some(f) => Some(parse_fusion(f)?),
                None => None,
            };

            let mut any_hybrid_ready = false;
            let mut any_semantic_ran = false;
            let mut total_embed_ms = 0.0_f64;
            let mut total_search_ms = 0.0_f64;
            let mut total_graph_pushed = 0_usize;
            let mut merged: Vec<(
                String,
                engramma_core::search::Hit,
                Option<engramma_core::docs::PassageCite>,
            )> = Vec::new();

            for (cell_name, cell) in &target_cells {
                // Sibling passages share a source, not necessarily a topic.
                q.graph_hops = match hops {
                    Some(h) => *h,
                    None if cell.kind()? == engramma_core::CellKind::Documents => 0,
                    None => 1,
                };
                let ready_model = cell.models().ok().and_then(|ms| {
                    ms.into_iter()
                        .find(|m| m.state == engramma_core::ModelState::Ready)
                });
                let hybrid_ready = embedder.as_ref().is_some_and(|e| {
                    ready_model
                        .as_ref()
                        .is_some_and(|m| e.model_id() == m.model)
                });
                if hybrid_ready {
                    any_hybrid_ready = true;
                }
                let cell_mode = match mode.as_deref() {
                    Some("text") => "text",
                    Some(m @ ("vector" | "hybrid")) => {
                        if hybrid_ready {
                            m
                        } else {
                            continue;
                        }
                    }
                    None if hybrid_ready => "hybrid",
                    None => "text",
                    _ => unreachable!("mode validated above"),
                };
                let outcome = if cell_mode == "text" {
                    let hits = cell.search(&q)?;
                    engramma_core::search::SearchOutcome {
                        hits,
                        embed_ms: 0.0,
                        search_ms: 0.0,
                        graph_pushed_edges: 0,
                    }
                } else {
                    any_semantic_ran = true;
                    let e = embedder
                        .as_ref()
                        .unwrap_or_else(|| unreachable!("hybrid_ready implies an embedder"));
                    let mut sem = engramma_core::search::Semantic::new(std::sync::Arc::clone(e))
                        .with_tau(tau.unwrap_or(0.30));
                    if let Some(f) = parsed_fusion {
                        sem = sem.with_fusion(f);
                    }
                    if cell_mode == "vector" {
                        cell.search_semantic(
                            &q,
                            &sem.with_mode(engramma_core::search::Mode::Vector),
                        )?
                    } else {
                        cell.search_semantic(&q, &sem)?
                    }
                };
                total_embed_ms += outcome.embed_ms;
                total_search_ms += outcome.search_ms;
                total_graph_pushed += outcome.graph_pushed_edges;

                for h in outcome.hits {
                    let cite = if h.note.note_type == NoteType::Passage {
                        Some(cell.passage_cite(&h.note)?)
                    } else {
                        None
                    };
                    merged.push((cell_name.clone(), h, cite));
                }
            }

            if matches!(mode.as_deref(), Some("vector" | "hybrid")) && !any_hybrid_ready {
                return Err(CliError::usage(
                    "no ready embedding model for this cell: run `engramma model use <id>` \
                     and `engramma embed`, or search with --mode text",
                ));
            }

            if *strict {
                // a weak result is a signal to verify, not an answer
                merged.retain(|(_, h, _)| h.explain.support != Some("weak"));
            }
            if target_cells.len() > 1 {
                // One embedder serves every cell here, so their cosines compare.
                engramma_core::search::merge_cells(&mut merged, *k);
            }

            let chosen = match mode.as_deref() {
                Some(m) => m,
                None if any_semantic_ran => "hybrid",
                None => "text",
            };
            let show_cell = target_cells.len() > 1;
            if cli.json {
                let arr: Vec<serde_json::Value> = merged
                    .iter()
                    .map(|(cell_name, h, cite)| hit_json_in(h, cell_name, cite.as_ref()))
                    .collect();
                print_json(&serde_json::json!({
                    "query": text,
                    "mode": chosen,
                    "embed_ms": total_embed_ms,
                    "search_ms": total_search_ms,
                    "graph_pushed_edges": total_graph_pushed,
                    "hits": arr,
                }));
            } else {
                for (i, (cell_name, h, cite)) in merged.iter().enumerate() {
                    if i > 0 {
                        println!();
                    }
                    println!(
                        "{}",
                        hit_human_in(h, i + 1, cell_name, cite.as_ref(), show_cell)
                    );
                }
                if merged.is_empty() {
                    println!("no result above the threshold");
                }
            }
            Ok(())
        }
        Command::Neighbors {
            entity,
            depth,
            rels,
            include_quarantined,
        } => {
            let cell = open_cell(cli)?;
            let rel_refs: Vec<&str> = rels.iter().map(String::as_str).collect();
            let ns = cell.neighbors(entity, *depth, &rel_refs, *include_quarantined)?;
            if cli.json {
                let arr: Vec<serde_json::Value> = ns
                    .iter()
                    .map(|n| {
                        serde_json::json!({
                            "depth": n.depth, "entity": n.entity, "from": n.from,
                            "rel": n.rel, "direction": n.direction, "note_id": n.note_id,
                            "valid_from": n.valid_from, "valid_to": n.valid_to,
                        })
                    })
                    .collect();
                print_json(&serde_json::json!({ "entity": entity, "neighbors": arr }));
            } else {
                for n in &ns {
                    let note = n
                        .note_id
                        .as_deref()
                        .filter(|id| id.len() >= 8)
                        .map(|id| format!(" (note {})", &id[id.len() - 8..]))
                        .unwrap_or_default();
                    println!(
                        "{}{} {} {}{}",
                        "  ".repeat(usize::from(n.depth.saturating_sub(1))),
                        if n.direction == "->" { "-" } else { "<-" },
                        n.rel,
                        n.entity,
                        note
                    );
                }
            }
            Ok(())
        }
        Command::Path {
            a,
            b,
            include_quarantined,
        } => {
            let cell = open_cell(cli)?;
            match cell.path(a, b, *include_quarantined)? {
                Some(steps) => {
                    if cli.json {
                        let arr: Vec<serde_json::Value> = steps
                            .iter()
                            .map(|s| serde_json::json!({"from": s.from, "rel": s.rel, "to": s.to}))
                            .collect();
                        print_json(&serde_json::json!({ "from": a, "to": b, "steps": arr }));
                    } else {
                        let mut line = format!("[[{a}]]");
                        for s in &steps {
                            line.push_str(&format!(" -{}-> [[{}]]", s.rel, s.to));
                        }
                        println!("{line}");
                    }
                }
                None => {
                    if cli.json {
                        print_json(&serde_json::json!({ "from": a, "to": b, "steps": null }));
                    } else {
                        println!("no path within 4 steps");
                    }
                }
            }
            Ok(())
        }
        Command::Tags {
            prefix,
            include_quarantined,
        } => {
            let cell = open_cell(cli)?;
            let tags = cell.tags(prefix.as_deref().unwrap_or(""), *include_quarantined)?;
            if cli.json {
                let arr: Vec<serde_json::Value> = tags
                    .iter()
                    .map(|t| {
                        serde_json::json!({
                            "name": t.name, "parent": t.parent, "note_count": t.note_count
                        })
                    })
                    .collect();
                print_json(&serde_json::json!({ "tags": arr }));
            } else {
                for t in &tags {
                    println!("{:<4} {}", t.note_count, t.name);
                }
            }
            Ok(())
        }
        Command::Entities { prefix } => {
            let cell = open_cell(cli)?;
            let es = cell.entities(prefix.as_deref().unwrap_or(""))?;
            if cli.json {
                let arr: Vec<serde_json::Value> = es
                    .iter()
                    .map(|e| serde_json::json!({"name": e.name, "id": e.id, "note_id": e.note_id}))
                    .collect();
                print_json(&serde_json::json!({ "entities": arr }));
            } else {
                for e in &es {
                    println!("{}", e.name);
                }
            }
            Ok(())
        }
        Command::Timeline {
            entity,
            include_quarantined,
        } => {
            let cell = open_cell(cli)?;
            let cell_name = cli.cell_name();
            let tl = cell.timeline(entity, *include_quarantined)?;
            if cli.json {
                let arr: Vec<serde_json::Value> =
                    tl.iter().map(|h| hit_json_in(h, cell_name, None)).collect();
                print_json(&serde_json::json!({ "entity": entity, "notes": arr }));
            } else {
                for h in &tl {
                    println!(
                        "{} → {}  {} ({})",
                        h.explain.valid_from.as_deref().unwrap_or("always"),
                        h.explain.valid_to.as_deref().unwrap_or("now"),
                        h.note.display_title(),
                        engramma_core::id::id8(&h.note.id),
                    );
                }
            }
            Ok(())
        }
        Command::History { id, diff } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            run_history(cli, &cell, &id, *diff)
        }
        Command::Recover { id, version } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            cell.recover_trashed(id, *version)?;
            report_ok(cli, "recovered", &id.to_string());
            Ok(())
        }
        Command::Restore { id, version } => {
            let cell = open_cell(cli)?;
            let id = cell.resolve_note_id(id)?;
            cell.restore(&id, *version, USER_AT_CLI)?;
            report_ok(cli, "restored", &id.to_string());
            Ok(())
        }
        Command::Import {
            dir,
            obsidian,
            no_embed,
        } => {
            let cell = open_cell(cli)?;
            let summary = if *obsidian {
                import_obsidian(&cell, dir, USER_AT_CLI)?
            } else {
                import_cell(&cell, dir, USER_AT_CLI)?
            };
            let embedded = if *no_embed {
                None
            } else {
                embed_after_write(cli, &cell)?
            };
            if cli.json {
                let mut v = serde_json::json!({
                    "imported": summary.imported,
                    "skipped": summary.skipped,
                    // v0.6.9 (I1): the ids the cell forgot — the file came
                    // back, the id did not. Homun reads this list to tell
                    // the user which files to drop or rewrite (docs/node.md)
                    "skippedPurged": summary.skipped_purged,
                    "skipped_documents": summary.skipped_documents,
                    "errors": summary.errors,
                    "warnings": summary.warnings,
                });
                if let Some((done, remaining)) = embedded {
                    v["embedded"] = done.into();
                    v["pending"] = remaining.into();
                }
                print_json(&v);
            } else {
                if let Some((done, remaining)) = embedded {
                    println!("embedded: {done} (pending: {remaining})");
                }
                println!("imported: {}", summary.imported);
                println!("skipped: {}", summary.skipped.len());
                for s in &summary.skipped {
                    println!("  - {s}");
                }
                if !summary.skipped_purged.is_empty() {
                    println!("purged (ids gone for good):");
                    for id in &summary.skipped_purged {
                        println!("  ⌫ {id}");
                    }
                }
                println!("errors: {}", summary.errors.len());
                for e in &summary.errors {
                    println!("  ! {e}");
                }
                for w in &summary.warnings {
                    println!("  ⚠ {w}");
                }
                if !summary.skipped_documents.is_empty() {
                    println!(
                        "{} files were skipped: add them with engramma docs add",
                        summary.skipped_documents.len()
                    );
                }
            }
            Ok(())
        }
        Command::Export { dir } => {
            let cell = open_cell(cli)?;
            let s = export(&cell, dir)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "written": s.written,
                    "tombstones": s.tombstones,
                    "errors": s.errors,
                }));
            } else {
                println!("exported: {} notes to {}", s.written, dir.display());
                if !s.errors.is_empty() {
                    println!("errors: {}", s.errors.len());
                }
            }
            Ok(())
        }
        Command::Model { action } => run_model(cli, action),
        Command::Embed { all } => {
            let cell = open_cell(cli)?;
            let (done_total, promoted) = embed_cell(cli, &cell, *all, &mut |_, _| {})?;
            if cli.json {
                let mut v = serde_json::json!({ "embedded": done_total, "pending": 0 });
                if let Some(p) = promoted {
                    v["promoted"] = p.into();
                }
                print_json(&v);
            } else {
                println!("embedded: {done_total} notes");
                if let Some(p) = promoted {
                    println!("model ready: {p}");
                }
            }
            Ok(())
        }
        Command::Compact {
            keep_last,
            keep_snapshot,
            experimental,
        } => {
            // v0.6.15 (F2): behind an explicit switch, like the binding's
            // `experimental: ['compaction']` — same reason, same refusal
            if !experimental {
                return Err(CliError::usage(
                    "compaction is experimental: the declared defects of the cut \
                     (crates/engramma-core/tests/open-defects.txt) are open — \
                     add --experimental to use it anyway",
                ));
            }
            let cell = open_cell(cli)?;
            let head: i64 = cell
                .debug_column("SELECT CAST(COALESCE(MAX(seq), 0) AS TEXT) FROM ops")
                .ok()
                .and_then(|v| v.first().and_then(|s| s.parse().ok()))
                .unwrap_or(0);
            let target = head - keep_last;
            if target >= 1 {
                // the payloads up to `target` are forgotten, the last
                // `keep_last` stay replayable; the restart point is a
                // checkpoint without a file unless --keep-snapshot
                let report = cell.compact(
                    target,
                    &engramma_core::cell::CompactOptions {
                        keep_snapshot: *keep_snapshot,
                    },
                )?;
                if cli.json {
                    print_json(&serde_json::json!({
                        "compacted": report.compacted,
                        "cut_seq": report.cut_seq,
                        "head_seq": report.head_seq,
                        "head_hash": report.head_hash,
                        "state_digest": report.state_digest,
                        "snapshot": report.snapshot.as_ref()
                            .map(|p| p.display().to_string()),
                        "bytes_before": report.bytes_before,
                        "bytes_after": report.bytes_after,
                    }));
                } else if !report.compacted {
                    // v0.6.14 (N1): the cut only goes forward
                    println!(
                        "no new cut: the cut stays at seq {} (head {}) — compaction \
                         only moves forward (cell+WAL+snapshots: {} bytes)",
                        report.cut_seq, report.head_seq, report.bytes_after
                    );
                } else if let Some(snap) = &report.snapshot {
                    println!(
                        "compacted up to seq {} (head {}): {} \
                         (cell+WAL+snapshots: {} → {} bytes)",
                        report.cut_seq,
                        report.head_seq,
                        snap.display(),
                        report.bytes_before,
                        report.bytes_after
                    );
                } else {
                    println!(
                        "compacted up to seq {} (head {}): a checkpoint without \
                         a file (cell+WAL+snapshots: {} → {} bytes)",
                        report.cut_seq, report.head_seq, report.bytes_before, report.bytes_after
                    );
                }
            } else if cli.json {
                print_json(&serde_json::json!({ "compacted": false, "seq": head }));
            } else {
                println!(
                    "nothing to compact: {} operations, keeping the last {keep_last}",
                    head
                );
            }
            Ok(())
        }
        Command::Devices { action } => devices_run(cli, action),
        Command::Sync { action } => sync_run(cli, action),
        Command::Mailbox { action } => mailbox_run(cli, action),
        Command::Verify => {
            // v0.6.22: an audit never writes. The cell opens as it is,
            // and the report says whether it awaits the rebuild of its
            // derived state (`awaits_catch_up`)
            let cell = open_cell_to_audit(cli)?;
            let report = cell.verify()?;
            // Vector coverage per model (derived data: reported, never a
            // verification failure) — v0.2.1: the REPORT v0.2 claimed it,
            // the command never showed it.
            let coverage: Vec<serde_json::Value> = report
                .coverage
                .iter()
                .map(|c| {
                    serde_json::json!({
                        "model": c.model,
                        "state": c.state.as_str(),
                        "covered": c.covered,
                        "living": c.living,
                    })
                })
                .collect();
            // v0.3.2 (P0.2): say WHAT was verified — a checkpoint compaction
            // leaves no snapshot to replay on, and silence would imply the
            // full reconstruction.
            let replay_json = match &report.replay {
                engramma_core::cell::Replay::Full => serde_json::json!({"kind": "full"}),
                engramma_core::cell::Replay::FromSnapshot { seq } => {
                    serde_json::json!({"kind": "from_snapshot", "seq": seq})
                }
                engramma_core::cell::Replay::ChainOnly { since_seq } => {
                    serde_json::json!({"kind": "chain_only", "since_seq": since_seq})
                }
            };
            if cli.json {
                print_json(&serde_json::json!({
                    "ops": report.ops,
                    "replay": replay_json,
                    "hash_chain_ok": report.hash_chain_ok,
                    "replay_ok": report.replay_ok,
                    "fts_ok": report.fts_ok,
                    "mismatch": report.mismatch,
                    "phantom_purged": report.phantom_purged,
                    "misplaced_notes": report.misplaced_notes,
                    "bad_blobs": report.bad_blobs,
                    "declared_corners": report.declared_corners,
                    "derived_with_rules": report.derived_with_rules,
                    "awaits_catch_up": report.awaits_catch_up(),
                    "coverage": coverage,
                    "ok": report.ok(),
                }));
            } else if !report.phantom_purged.is_empty() {
                // v0.6.10 (J2): the phantoms are FOUND, not repaired —
                // the repair is an explicit step, and the user is told
                // which command takes it
                println!(
                    "the cell holds {} phantom notes (a living row under a purged id,",
                    report.phantom_purged.len()
                );
                println!("written by the v0.6.7/v0.6.8 engines):");
                for id in &report.phantom_purged {
                    println!(
                        "  {}",
                        engramma_core::id::id8(&Ulid::from_string(id).unwrap_or_default())
                    );
                }
                println!("verify changes nothing: `engramma repair` moves the content to new ids");
                return Err(CliError::internal("the cell needs repair".to_string()));
            } else if !report.misplaced_notes.is_empty() {
                println!(
                    "the cell holds {} note(s) whose type does not match this cell's kind:",
                    report.misplaced_notes.len()
                );
                for entry in &report.misplaced_notes {
                    println!("  {entry}");
                }
                return Err(CliError::internal(
                    "the cell holds misplaced notes".to_string(),
                ));
            } else if !report.bad_blobs.is_empty() {
                println!(
                    "the cell holds {} document(s) with missing or corrupt original blobs:",
                    report.bad_blobs.len()
                );
                for entry in &report.bad_blobs {
                    println!("  {entry}");
                }
                return Err(CliError::internal(
                    "the cell has missing or corrupt original blobs".to_string(),
                ));
            } else if report.ok() {
                match &report.replay {
                    engramma_core::cell::Replay::Full => println!(
                        "log verified: {} operations, hash chain, reconstruction and FTS index in place",
                        report.ops
                    ),
                    engramma_core::cell::Replay::FromSnapshot { seq } => {
                        println!(
                            "log verified: {} operations, hash chain, reconstruction \
                             (the tail from the snapshot at seq {seq}) and FTS index in place",
                            report.ops
                        );
                    }
                    engramma_core::cell::Replay::ChainOnly { since_seq } => {
                        println!(
                            "log verified: {} operations, hash chain and derived \
                             indexes in place",
                            report.ops
                        );
                        println!(
                            "replay: chain only from seq {since_seq} (compacted without a snapshot)"
                        );
                    }
                }
                for c in &report.coverage {
                    println!(
                        "vector coverage: {} [{}] {}/{} notes",
                        c.model,
                        c.state.as_str(),
                        c.covered,
                        c.living
                    );
                }
                // v0.6.14 (N1.3): the declared corners — said, never judged
                for corner in &report.declared_corners {
                    println!("{corner}");
                }
            } else if report.awaits_catch_up() {
                // v0.6.22: the state was derived under other rules. Its
                // first open for writing rebuilds it; until then this
                // says so, instead of a mute red
                let under = if report.derived_with_rules == 0 {
                    "no numbered rules (an engine before the v0.6.22)".to_string()
                } else {
                    format!("rules {}", report.derived_with_rules)
                };
                println!(
                    "the cell awaits the rebuild of its derived state: it was last derived \
                     under {under}, and this engine derives under rules {DERIVED_RULES}"
                );
                println!(
                    "open the cell for writing once — any command that writes, or Homun — \
                     and verify again"
                );
                println!("verify changes nothing");
                for corner in &report.declared_corners {
                    println!("{corner}");
                }
                return Err(CliError::internal(format!(
                    "the cell awaits the rebuild of its derived state: {}",
                    report.mismatch.unwrap_or_default()
                )));
            } else {
                return Err(CliError::internal(format!(
                    "verification failed: chain={} replay={} {}",
                    report.hash_chain_ok,
                    report.replay_ok,
                    report.mismatch.unwrap_or_default()
                )));
            }
            Ok(())
        }
        Command::Repair => {
            let cell = open_cell(cli)?;
            let report = cell.repair()?;
            if cli.json {
                let moved: Vec<serde_json::Value> = report
                    .moved
                    .iter()
                    .map(|(old, new)| serde_json::json!({ "old": old, "new": new }))
                    .collect();
                print_json(&serde_json::json!({
                    "moved": moved,
                    // the map is for the CALLER (Homun's references): it
                    // is saved nowhere
                    "verify_ok": cell.verify().map(|r| r.ok()).unwrap_or(false),
                }));
            } else if report.moved.is_empty() {
                println!("nothing to repair: no phantoms");
            } else {
                println!(
                    "repaired {} phantom notes (the content lives under new ids):",
                    report.moved.len()
                );
                for (old, new) in &report.moved {
                    println!(
                        "  {} → {}",
                        engramma_core::id::id8(&Ulid::from_string(old).unwrap_or_default()),
                        engramma_core::id::id8(&Ulid::from_string(new).unwrap_or_default())
                    );
                }
                println!("the old → new map is saved nowhere: keep it now");
            }
            Ok(())
        }
        Command::Consolidate { limit } => {
            let cell = open_cell(cli)?;
            let out =
                cell.consolidation_candidates(*limit, &engramma_core::Consolidation::default())?;
            if cli.json {
                let arr: Vec<serde_json::Value> = out
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "kind": c.kind.as_str(),
                            "a": c.a.to_string(),
                            "b": c.b.to_string(),
                            "detail": c.detail,
                        })
                    })
                    .collect();
                print_json(&serde_json::json!({ "candidates": arr }));
            } else {
                for c in &out {
                    let (ta, tb) = (cell.get(&c.a), cell.get(&c.b));
                    let title = |r: Result<engramma_core::Note, _>| {
                        r.map(|n| n.display_title().to_string())
                            .unwrap_or_else(|_| "?".into())
                    };
                    println!(
                        "[{}] {} ({}) ↔ {} ({})
  {}",
                        c.kind.as_str(),
                        title(ta),
                        engramma_core::id::id8(&c.a),
                        title(tb),
                        engramma_core::id::id8(&c.b),
                        c.detail
                    );
                }
                if out.is_empty() {
                    println!("no candidates");
                }
            }
            Ok(())
        }
        Command::Proposals { state, by, action } => run_proposals(cli, state, by, action),
        Command::Conflicts { action } => run_conflicts(cli, action),
        Command::Decisions {
            by,
            proposed_by,
            since,
            until,
            state,
        } => run_decisions(cli, by, proposed_by, since, until, state),
        Command::Revert {
            decision,
            by,
            proposed_by,
            since,
            until,
            dry_run,
            yes,
        } => run_revert(cli, decision, by, proposed_by, since, until, *dry_run, *yes),
        Command::Policy { action } => run_policy(cli, action),
        Command::Grants { action } => grantscli::grants_run(cli, action),
        Command::Review { port, open } => {
            let cell = open_cell(cli)?;
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|e| CliError::internal(format!("tokio: {e}")))?;
            rt.block_on(review::run(cell, *port, *open))
                .map_err(|e| CliError::internal(format!("review: {e}")))
        }
        Command::Serve {
            port,
            listen,
            service,
        } => {
            let listen = serve::loopback_only(*listen).map_err(CliError::usage)?;
            let r = root(cli);
            // one server for a root: said before anything is bound
            if let Some(first) = serve::discovery::live(&r) {
                if *service {
                    println!(
                        "serve: the root is held by pid {}; the service stays idle",
                        first.pid
                    );
                    return Ok(());
                }
                return Err(CliError::already_serving(serve::command::already_serving(
                    &first,
                )));
            }
            // v0.7.1: the cell the memory routes serve, opened as `review`
            // opens it — after the refusal above: a second server says so
            // before touching the cell
            let cell = open_cell(cli)?;
            let cell_name = cli.cell_name().to_string();
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|e| CliError::internal(format!("tokio: {e}")))?;
            let as_service = *service;
            rt.block_on(serve::command::run(
                serve::command::Opts {
                    root: &r,
                    listen,
                    port: *port,
                    cell,
                    cell_name,
                },
                move |s| {
                    if as_service {
                        println!("serve: listening on {} (service)", s.base);
                    } else {
                        println!("serve: {}", s.entry);
                    }
                },
            ))
            .map_err(|e| CliError::internal(format!("serve: {e}")))
        }
        Command::App { port, no_open } => {
            let upgraded = recovery::upgrade::offer(cli)?;
            // v0.7.1: the cell BEFORE the runtime (`app` builds its own);
            // a root without it refuses here, before any server starts
            let cell = open_cell(cli)?;
            if upgraded {
                // A previously installed service may still point at an older CLI.
                return serve::command::run_foreground(
                    &root(cli),
                    *port,
                    *no_open,
                    cell,
                    cli.cell_name().to_owned(),
                );
            }
            serve::command::app(
                &root(cli),
                *port,
                *no_open,
                cli.json,
                cell,
                cli.cell_name().to_string(),
            )
        }
        Command::Service { action } => match action {
            ServiceAction::Install => service::cmd_install(cli),
            ServiceAction::Uninstall => service::cmd_uninstall(cli),
            ServiceAction::Status => service::cmd_status(cli),
        },
        Command::Oauth { action } => run_oauth(cli, action),
        Command::Vault { action } => run_vault(cli, action),
        #[cfg(unix)]
        Command::LocalSource { action } => local_source::manage(&root(cli), action),
        Command::Mcp {
            agent_key,
            import_source,
            direct,
            cells,
            write,
            actor,
            http,
            public_url,
            allow_dcr,
            compat,
        } => {
            if cells.is_empty() {
                return Err(CliError::usage(
                    "`engramma mcp` needs --cells <a,b>: without it no cell would be exposed",
                ));
            }
            if !write.is_empty() && actor.is_none() && http.is_none() {
                return Err(CliError::usage(
                    "`--write` needs `--actor <name>`: proposals must be attributable",
                ));
            }
            for w in write {
                if !cells.contains(w) {
                    return Err(CliError::usage(format!(
                        "`--write {w}` names a cell that is not in `--cells`"
                    )));
                }
            }
            if let Some(spec) = compat.as_deref()
                && spec != "chatgpt"
            {
                return Err(CliError::usage(format!(
                    "`--compat {spec}` does not exist (only `chatgpt` for now)"
                )));
            }
            // v0.5.3 (P2): the wrappers are a per-grant HTTP matter — over
            // stdio there is no grant to bind them to, and no ChatGPT
            // either: the flag was silently ignored before
            if compat.is_some() && http.is_none() {
                return Err(CliError::usage(
                    "`--compat chatgpt` goes with `--http`: over stdio there is no \
                     grant (the ChatGPT client) to bind the compatibility tools to",
                ));
            }
            if http.is_some() && actor.is_some() {
                return Err(CliError::usage(
                    "`--actor` goes with stdio: over HTTP the actor comes from the \
                     grant (`mcp:<label>`, chosen with `engramma oauth approve --label`)",
                ));
            }
            if let Some(addr) = http {
                return run_mcp_http(
                    cli,
                    cells.clone(),
                    write.clone(),
                    addr,
                    public_url.clone(),
                    *allow_dcr,
                    compat.is_some(),
                );
            }
            if actor.is_none() {
                return Err(CliError::usage(
                    "this server has no identity: use --actor and --agent-key, or run connect",
                ));
            }
            let key = agent_key.as_deref().ok_or_else(|| {
                CliError::usage("missing --agent-key: run connect or agent-key for this --actor")
            })?;
            let names: Vec<String> = cells.clone();
            let writable: Vec<String> = write.clone();
            let options = engramma_mcp::LocalOptions {
                direct: *direct,
                #[cfg(unix)]
                folder_lookup: Some(local_source::folder_lookup(root(cli))),
                ..Default::default()
            };
            if *direct {
                return engramma_mcp::run_local(
                    root(cli),
                    &names,
                    &[],
                    actor.as_deref(),
                    key,
                    options,
                )
                .map_err(|e| CliError::internal(e.to_string()));
            }
            // the import from a folder is Unix's alone; elsewhere the flag
            // is refused before anything is opened
            #[cfg(unix)]
            if let Some(id) = import_source {
                return local_source::run(root(cli), id, &names, actor.as_deref(), key);
            }
            #[cfg(not(unix))]
            if import_source.is_some() {
                return Err(CliError::usage("local import unsupported"));
            }
            engramma_mcp::run_local(root(cli), &names, &writable, actor.as_deref(), key, options)
                .map_err(|e| CliError::internal(format!("mcp: {e}")))
        }
    }
}

fn open_vault(cli: &Cli, dir: &Path) -> Result<engramma_vault::Vault, CliError> {
    let cell = open_cell(cli)?;
    engramma_vault::Vault::open(cell, dir).map_err(|e| CliError::internal(format!("vault: {e}")))
}

fn run_vault(cli: &Cli, action: &VaultAction) -> Result<(), CliError> {
    match action {
        VaultAction::Init { dir } => {
            let vault = open_vault(cli, dir)?;
            let report = vault
                .init()
                .map_err(|e| CliError::internal(format!("vault init: {e}")))?;
            if cli.json {
                print_json(&serde_json::json!({
                    "root": vault.root().display().to_string(),
                    "warnings": report.warnings,
                }));
            } else {
                println!("vault initialized: {}", vault.root().display());
            }
            Ok(())
        }
        VaultAction::Sync {
            dir,
            allow_deletions,
        } => {
            let vault = open_vault(cli, dir)?;
            let report = vault
                .sync_once(*allow_deletions)
                .map_err(|e| CliError::internal(format!("vault sync: {e}")))?;
            if cli.json {
                print_json(&serde_json::json!({
                    "created": report.created,
                    "updated_from_file": report.updated_from_file,
                    "updated_files": report.updated_files,
                    "conflicts": report.conflicts,
                    "deleted": report.deleted,
                    "moved": report.moved,
                    "errors": report.errors,
                    "warnings": report.warnings,
                }));
            } else {
                print_sync_report(&report);
            }
            Ok(())
        }
        VaultAction::Watch { dir } => {
            let vault = open_vault(cli, dir)?;
            let handle = vault
                .watch(500, std::time::Duration::from_secs(60))
                .map_err(|e| CliError::internal(format!("vault watch: {e}")))?;
            if !cli.json {
                println!(
                    "watching {} (500 ms debounce, a scan every 60 s, Ctrl-C to stop)",
                    vault.root().display()
                );
            }
            // one reconciliation right away, then wait for Ctrl-C
            let report = vault
                .sync_once(false)
                .map_err(|e| CliError::internal(format!("{e}")))?;
            if !cli.json && !report.is_noop() {
                print_sync_report(&report);
            }
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .build()
                .map_err(|e| CliError::internal(format!("tokio: {e}")))?;
            rt.block_on(async {
                let _ = tokio::signal::ctrl_c().await;
            });
            if !cli.json {
                println!("shutting down");
            }
            handle
                .stop()
                .map_err(|e| CliError::internal(format!("watch stop: {e}")))?;
            Ok(())
        }
        VaultAction::Unbind { dir_or_view_id } => {
            let cell = open_cell(cli)?;
            let arg = dir_or_view_id.trim();
            // a folder (canonicalized when it exists) first, then the view
            // id — full, or its LAST 8 characters (v0.4.1, P2.9: the short
            // id is the random part, like the notes'; two views minted
            // minutes apart share the first 8)
            let by_path = std::fs::canonicalize(arg)
                .ok()
                .and_then(|c| cell.vault_view_by_root(&c.to_string_lossy()).ok().flatten());
            let short_of = |vid: &str| -> String {
                ulid::Ulid::from_string(vid)
                    .map(|u| engramma_core::id::id8(&u))
                    .unwrap_or_else(|_| vid.split_at(vid.len().saturating_sub(8)).1.to_string())
            };
            let view = match by_path {
                Some(v) => Some(v),
                None => {
                    let hits: Vec<_> = cell
                        .vault_views()?
                        .into_iter()
                        .filter(|v| {
                            v.view_id == arg || (arg.len() == 8 && v.view_id.ends_with(arg))
                        })
                        .collect();
                    match hits.len() {
                        1 => Some(hits[0].clone()),
                        0 => None,
                        _ => {
                            let list = hits
                                .iter()
                                .map(|v| format!("{} ({})", v.root, short_of(&v.view_id)))
                                .collect::<Vec<_>>()
                                .join(", ");
                            return Err(CliError::usage(format!(
                                "\"{arg}\" names {} views: {list}",
                                hits.len()
                            )));
                        }
                    }
                }
            };
            let Some(view) = view else {
                return Err(CliError::not_found(format!("no view bound to \"{arg}\"")));
            };
            let (files, conflicts) = cell.vault_unbind(&view.view_id)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "unbound": view.view_id,
                    "root": view.root,
                    "files": files,
                    "conflicts": conflicts,
                }));
            } else {
                println!(
                    "unbound: {} ({}) — {} files and {} conflict copies \
                     forgotten by the cell; the files stay where they are",
                    view.root,
                    short_of(&view.view_id),
                    files,
                    conflicts
                );
            }
            Ok(())
        }
    }
}

fn print_sync_report(report: &engramma_vault::SyncReport) {
    let line = |verb: &str, items: &[String]| {
        if !items.is_empty() {
            println!("{verb}: {}", items.len());
            for i in items {
                println!("  - {i}");
            }
        }
    };
    line("new notes from files", &report.created);
    line("notes updated from files", &report.updated_from_file);
    line("files rewritten by the cell", &report.updated_files);
    line(
        "conflicts (the cell wins, a .conflitto copy)",
        &report.conflicts,
    );
    line("notes deleted (files gone)", &report.deleted);
    line("files moved or renamed", &report.moved);
    line("errors", &report.errors);
    line("warnings", &report.warnings);
    if report.is_noop() {
        println!("nothing to do");
    }
}

fn run_cell(cli: &Cli, action: &CellAction) -> Result<(), CliError> {
    match action {
        CellAction::List => {
            let dir = cells_dir(&root(cli));
            let mut entries: Vec<(String, engramma_core::CellKind)> = Vec::new();
            if dir.is_dir() {
                for entry in std::fs::read_dir(&dir)? {
                    let entry = entry?;
                    let p = entry.path();
                    // v0.4.3 (P0.1): a compaction snapshot is not a cell. A
                    // cell can no longer have that name (refused at
                    // creation), so a file in that shape is ALWAYS a
                    // snapshot — it does not list
                    if p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| engramma_core::snapshot_of(n).is_some())
                    {
                        continue;
                    }
                    if p.extension().is_some_and(|e| e == "sqlite")
                        && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
                    {
                        let kind = Cell::open_as_is(&p)
                            .and_then(|c| c.kind())
                            .unwrap_or(engramma_core::CellKind::Memory);
                        entries.push((stem.to_string(), kind));
                    }
                }
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            if cli.json {
                let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
                let kinds: serde_json::Map<String, serde_json::Value> = entries
                    .iter()
                    .map(|(n, k)| (n.clone(), serde_json::Value::String(k.as_str().into())))
                    .collect();
                print_json(&serde_json::json!({
                    "cells": names,
                    "kinds": kinds,
                }));
            } else {
                let width = entries.iter().map(|(n, _)| n.len()).max().unwrap_or(0);
                for (n, kind) in &entries {
                    println!("{n:<width$}  {}", kind.as_str());
                }
            }
            Ok(())
        }
        CellAction::Create { name, documents } => {
            // v0.4.3 (P0.1): the snapshot-shaped name is reserved — a cell
            // called `x-snap-7` would be indistinguishable from a snapshot
            // of `x` (its file would ride with x's drop, `cell list` could
            // never show it). Opening an existing cell by name stays
            // possible: the CLI is the way out for legacy cells
            if engramma_core::snapshot_of(&format!("{name}.sqlite")).is_some() {
                return Err(CliError::usage(format!(
                    "cell name `{name}` is reserved (the `-snap-<digits>` shape \
                     belongs to compact's snapshots)"
                )));
            }
            // v0.4.4 (P2): on Windows `con.sqlite` still resolves to the
            // device; gated so macOS and Linux keep accepting the names.
            #[cfg(windows)]
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "con"
                    | "prn"
                    | "aux"
                    | "nul"
                    | "com1"
                    | "com2"
                    | "com3"
                    | "com4"
                    | "com5"
                    | "com6"
                    | "com7"
                    | "com8"
                    | "com9"
                    | "lpt1"
                    | "lpt2"
                    | "lpt3"
                    | "lpt4"
                    | "lpt5"
                    | "lpt6"
                    | "lpt7"
                    | "lpt8"
                    | "lpt9"
            ) {
                return Err(CliError::usage(format!(
                    "cell name `{name}` is reserved on Windows"
                )));
            }
            let path = cell_path(cli, name)?;
            // v0.7.0 (tappa 3): the cell is born through the factory, under
            // the root's judge
            let r = root(cli);
            let key = engramma_sync::device::DeviceKey::load_or_create(&r)
                .map_err(|e| CliError::internal(e.to_string()))?;
            let grants = grantscli::open_root_grants(&r, &key)?;
            let judge = grants.handle.as_judge();
            let cells = engramma_core::RootCells::new(&r, judge);
            let created = if *documents {
                cells.create_documents(&path, name, USER_AT_CLI)?
            } else {
                cells.create(&path, name, USER_AT_CLI)?
            };
            let kind = created.kind()?;
            if let Some(spec) = embedding::local_spec(&r) {
                embedding::align(&created, &spec)?;
            }
            if cli.json {
                print_json(&serde_json::json!({
                    "ok": name,
                    "kind": kind.as_str(),
                }));
            } else if *documents {
                println!("created: {name} (documents)");
            } else {
                println!("created: {name}");
            }
            Ok(())
        }
        CellAction::Drop { name, reason } => {
            if reason.trim().is_empty() {
                return Err(CliError::usage("--reason is required"));
            }
            let path = cell_path(cli, name)?;
            if !path.exists() {
                return Err(CliError::not_found(format!("cell {name} not found")));
            }
            // v0.4.2 (P0.3): the whole-cell oblivion the engine binding's
            // dropCell runs, one place for both — the views lose the note
            // files they hold for this cell NOW, and the honest report says
            // what could not be reached. The old code just unlinked the
            // file: the bound views kept their copies forever.
            // v0.7.0 (tappa 3): opened through the factory, like every cell
            let r = root(cli);
            let key = engramma_sync::device::DeviceKey::load_or_create(&r)
                .map_err(|e| CliError::internal(e.to_string()))?;
            let cell = grantscli::open_root_grants(&r, &key)?.open_cell(&r, &path)?;
            let report = engramma_vault::drop_cell_everywhere(&cell).map_err(|e| match e {
                engramma_vault::VaultError::Cell(c) => c.into(),
                other => CliError::internal(format!("drop: {other}")),
            })?;
            for problem in &report.problems {
                eprintln!("engramma: {}", problem.reason);
            }
            // v0.4.3 (P1.2): the connection closes before the files go —
            // retire swaps in an in-memory placeholder and closes the real
            // one (the engine binding needs it: its Cell clones outlive the
            // drop; here it also lets SQLite drop the -wal/-shm cleanly)
            cell.retire()?;
            drop(cell);
            // the cell, its WAL, its shm and every snapshot file
            for suffix in ["", "-wal", "-shm"] {
                let mut p = path.clone();
                p.set_file_name(format!("{name}.sqlite{suffix}"));
                std::fs::remove_file(&p).ok();
            }
            if let Some(dir) = path.parent() {
                // v0.4.3 (P0.1): only THIS cell's own snapshots — the exact
                // compact format, one predicate in the core. The old prefix
                // match took a neighboring cell called `storia-snap-archivio`
                // with it
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let file_name = entry.file_name();
                        let n = file_name.to_string_lossy();
                        if engramma_core::snapshot_of(&n).is_some_and(|(cell, _)| cell == name) {
                            std::fs::remove_file(entry.path()).ok();
                        }
                    }
                }
            }
            if cli.json {
                print_json(&serde_json::json!({
                    "dropped": name,
                    "reason": reason,
                    "notes": report.notes,
                    "files": report.files,
                    "scrubbed": report.pending.is_empty(),
                    "pending": report.pending,
                }));
            } else {
                println!(
                    "forgotten: {name} — {reason} ({} notes, {} view files)",
                    report.notes, report.files
                );
                if !report.pending.is_empty() {
                    println!(
                        "WARNING: forgetting is incomplete ({}): an unreachable \
                         view still holds the note files",
                        report.pending.join(", ")
                    );
                }
            }
            Ok(())
        }
    }
}

fn report_ok(cli: &Cli, verb: &str, what: &str) {
    if cli.json {
        print_json(&serde_json::json!({ "ok": what }));
    } else {
        println!("{verb}: {what}");
    }
}

/// Temp file inside the system temp dir with an engramma prefix.
fn tempfile_in_engramma_tmp() -> Result<PathBuf, CliError> {
    let dir = std::env::temp_dir().join("engramma-edit");
    std::fs::create_dir_all(&dir)?;
    let name = format!(
        "{}.md",
        engramma_core::id::new_ulid().map_err(CliError::from)?
    );
    Ok(dir.join(name))
}

// ---------------------------------------------------------------------------
// embedding: CLI plumbing (models, embed passes, search helpers)
// ---------------------------------------------------------------------------

/// The configured embedder, or None with a stderr note when configuration is
/// missing/broken. A cell without an embedder keeps the v0.1 search.
fn load_embedder_or_warn(
    cli: &Cli,
) -> Result<Option<std::sync::Arc<dyn engramma_core::embed::Embedder>>, CliError> {
    match engramma_embed::config::load_embedder(&root(cli)) {
        Ok(Some(e)) => Ok(Some(e)),
        Ok(None) => Ok(None),
        Err(e) => {
            eprintln!("engramma: an embedder is configured but unusable: {e}");
            Ok(None)
        }
    }
}

/// After a write command (add/import): embed what the cell is holding, when
/// an embedder is configured and matches the cell's target model. Returns
/// `(done, remaining)` or None when nothing ran.
fn embed_after_write(cli: &Cli, cell: &Cell) -> Result<Option<(usize, usize)>, CliError> {
    embed_after_write_with(cell, load_embedder_or_warn(cli)?)
}

/// The same pass, for a caller that already holds the embedder (`proposals
/// review` loads it for the reviewer and reuses it here).
fn embed_after_write_with(
    cell: &Cell,
    embedder: Option<std::sync::Arc<dyn engramma_core::embed::Embedder>>,
) -> Result<Option<(usize, usize)>, CliError> {
    let report = embedding::embed_pending_if_target(
        cell,
        embedder.as_deref(),
        embedding::WRITE_EMBED_BATCH,
    )?;
    Ok(report.map(|r| (r.done, r.remaining)))
}

/// The pass `engramma embed` runs, and `setup` runs after selecting the
/// model: embed the cell's pending notes with the configured embedder, one
/// batch at a time, until the model is ready. `force` re-embeds every
/// living note (the `--all` of `embed`). `progress(done, remaining)` is
/// called after every batch.
pub(crate) fn embed_cell(
    cli: &Cli,
    cell: &Cell,
    force: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(usize, Option<String>), CliError> {
    let Some(embedder) = load_embedder_or_warn(cli)? else {
        return Err(CliError::usage(
            "no embedder configured: write <root>/config.json with \
             {\"embedder\": {\"kind\": \"builtin\", \"model\": \"granite-embedding-97m-multilingual-r2\"}}",
        ));
    };
    embed_with(cell, embedder.as_ref(), force, progress)
}

/// The embed pass with a given embedder, one batch at a time, until the
/// model is ready (or no note is left to embed). Back comes `(done,
/// promoted model id)`.
pub(crate) fn embed_with(
    cell: &Cell,
    embedder: &dyn engramma_core::embed::Embedder,
    force: bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(usize, Option<String>), CliError> {
    let mut done_total = 0_usize;
    let mut promoted = None;
    loop {
        let report = if force && done_total == 0 {
            // one force pass, then normal passes settle the count
            cell.embed_all(embedder, 512)?
        } else {
            cell.embed_pending(embedder, 512)?
        };
        done_total += report.done;
        if report.promoted.is_some() {
            promoted = report.promoted.clone();
        }
        progress(done_total, report.remaining);
        if report.remaining == 0 || report.done == 0 {
            break;
        }
    }
    Ok((done_total, promoted))
}

// ---------------------------------------------------------------------------
// v0.5.2 (P3): `engramma oauth` — the human surface of the authorization
// ---------------------------------------------------------------------------

/// The host of a client_id or redirect URL, for the approval's own display.
fn oauth_host(url: &str) -> &str {
    url.split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(url)
        .split(['/', ':', '?'])
        .next()
        .unwrap_or(url)
}

fn run_oauth(cli: &Cli, action: &OauthAction) -> Result<(), CliError> {
    use engramma_mcp::oauth::store::{OAuthStore, RequestStatus, SCOPE_PROPOSE, SCOPE_READ};
    let store = OAuthStore::open(&root(cli).join("oauth.db"))
        .map_err(|e| CliError::internal(format!("{e}")))?;
    match action {
        OauthAction::Pending => {
            let now = time::OffsetDateTime::now_utc().unix_timestamp();
            let pending = store
                .requests_pending(now)
                .map_err(|e| CliError::internal(format!("{e}")))?;
            if cli.json {
                let arr: Vec<serde_json::Value> = pending
                    .iter()
                    .map(|r| {
                        serde_json::json!({
                            "code": r.approval_code,
                            "client": r.client_name,
                            "client_id_host": oauth_host(&r.client_id),
                            "redirect_host": oauth_host(&r.redirect_uri),
                            "scopes": r.scopes,
                            "age_secs": now - r.created_at,
                        })
                    })
                    .collect();
                print_json(&serde_json::json!({ "pending": arr }));
            } else {
                if pending.is_empty() {
                    println!("no pending request");
                }
                for r in &pending {
                    println!(
                        "{}  {} (client {}) → {} — {} — {} s",
                        r.approval_code,
                        r.client_name.as_deref().unwrap_or("unnamed client"),
                        oauth_host(&r.client_id),
                        oauth_host(&r.redirect_uri),
                        r.scopes.join(" "),
                        now - r.created_at
                    );
                }
            }
            Ok(())
        }
        OauthAction::Approve {
            code,
            label,
            cells,
            scope,
            yes,
        } => {
            if !label
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                || label.is_empty()
                || label.len() > 32
            {
                return Err(CliError::usage(format!(
                    "`--label {label}` is not valid: it takes 1-32 characters among a-z, 0-9 and -"
                )));
            }
            let code = &engramma_mcp::oauth::normalize_approval_code(code);
            let now = time::OffsetDateTime::now_utc().unix_timestamp();
            let Some(req) = store
                .request_by_code(code)
                .map_err(|e| CliError::internal(format!("{e}")))?
            else {
                return Err(CliError::not_found(format!("no request with code {code}")));
            };
            if req.status != RequestStatus::Pending || req.expires_at <= now {
                return Err(CliError::usage(format!(
                    "request {code} can no longer be decided (expired, or already decided)"
                )));
            }
            // the phishing fence: SHOW whose client and whose redirect,
            // then let the human say yes
            println!(
                "client: {} ({})",
                req.client_name.as_deref().unwrap_or("unnamed"),
                oauth_host(&req.client_id)
            );
            println!("redirect: {}", oauth_host(&req.redirect_uri));
            println!("scopes requested: {}", req.scopes.join(" "));
            if !*yes {
                use std::io::Write as _;
                print!("approve {code} with the label `{label}`? [y/N] ");
                std::io::stdout().flush().ok();
                let mut answer = String::new();
                std::io::stdin()
                    .read_line(&mut answer)
                    .map_err(|e| CliError::internal(format!("stdin: {e}")))?;
                if !said_yes(&answer) {
                    println!("aborted");
                    return Ok(());
                }
            }
            // one live connection per label: the label is the actor
            // `mcp:<label>` of its proposals, two would sign alike
            let label_taken = store
                .grants()
                .map_err(|e| CliError::internal(format!("{e}")))?
                .iter()
                .any(|g| &g.label == label && g.revoked_at.is_none() && g.absolute_expiry > now);
            if label_taken {
                return Err(CliError::usage(format!(
                    "the label `{label}` already belongs to a live connection: revoke \
                     it (`engramma oauth revoke {label}`) or choose another"
                )));
            }
            // the grant can only RESTRICT what the server offered: a name
            // outside the offer is a typo, said before anything is written
            if let Some(stray) = cells.iter().find(|c| !req.offered_cells.contains(c)) {
                return Err(CliError::usage(format!(
                    "`--cells {stray}`: the server offers only {}",
                    req.offered_cells.join(", ")
                )));
            }
            let cells: Vec<String> = req
                .offered_cells
                .iter()
                .filter(|c| cells.is_empty() || cells.contains(c))
                .cloned()
                .collect();
            let mut scopes: Vec<String> = req
                .scopes
                .iter()
                .filter(|sc| scope.is_empty() || scope.contains(sc))
                .cloned()
                .collect();
            // propose survives only where the server can write AND the
            // grant kept a writable cell
            if !req.offered_write.iter().any(|w| cells.contains(w)) {
                scopes.retain(|sc| sc != SCOPE_PROPOSE);
            }
            if !scopes.iter().any(|sc| sc == SCOPE_READ) {
                scopes.push(SCOPE_READ.to_string());
            }
            let grant = store
                .request_approve(code, label, &cells, &scopes, now)
                .map_err(|e| CliError::internal(format!("{e}")))?
                .ok_or_else(|| CliError::usage("the approval did not go through: try again"))?;
            // v0.7.0 (DESIGN § 8.7): the approval is also the LINKING — the
            // grant becomes a tool with its concession (`leggi` on the
            // cells, `proponi` with the scope, until the grant's absolute
            // expiry); from now on the concession is the authority
            let tool = match grantscli::link_oauth_grant(&root(cli), &grant) {
                Ok(tool) => tool,
                Err(error) => {
                    store.grant_revoke(Some(&grant.id), now).map_err(|e| {
                        CliError::internal(format!("{error:?}; OAuth rollback failed: {e}"))
                    })?;
                    return Err(error);
                }
            };
            if cli.json {
                print_json(&serde_json::json!({
                    "approved": code,
                    "label": label,
                    "cells": cells,
                    "scopes": scopes,
                    "tool": tool.id,
                }));
            } else {
                println!(
                    "approved: {label} (cells: {}, scopes: {})",
                    cells.join(", "),
                    scopes.join(" ")
                );
            }
            Ok(())
        }
        OauthAction::Deny { code, all } => {
            let now = time::OffsetDateTime::now_utc().unix_timestamp();
            match (code, *all) {
                (Some(typed), false) => {
                    let code = &engramma_mcp::oauth::normalize_approval_code(typed);
                    let denied = store
                        .request_deny(code, now)
                        .map_err(|e| CliError::internal(format!("{e}")))?;
                    if denied {
                        report_ok(cli, "denied", code);
                    } else {
                        return Err(CliError::not_found(format!(
                            "no pending request with code {code}"
                        )));
                    }
                }
                (None, true) => {
                    let n = store
                        .request_deny_all(now)
                        .map_err(|e| CliError::internal(format!("{e}")))?;
                    if cli.json {
                        print_json(&serde_json::json!({ "denied_all": n }));
                    } else if n == 0 {
                        println!("no pending request");
                    } else {
                        println!(
                            "denied {n} requests: the waiting pages send the clients back with access_denied"
                        );
                    }
                }
                _ => {
                    return Err(CliError::usage(
                        "a code is needed, or --all to deny them all",
                    ));
                }
            }
            Ok(())
        }
        OauthAction::Grants => {
            let grants = store
                .grants()
                .map_err(|e| CliError::internal(format!("{e}")))?;
            if cli.json {
                let arr: Vec<serde_json::Value> = grants
                    .iter()
                    .map(|g| {
                        serde_json::json!({
                            "id": g.id,
                            "label": g.label,
                            "client": oauth_host(&g.client_id),
                            "cells": g.cells,
                            "scopes": g.scopes,
                            "created_at": g.created_at,
                            "last_used_at": g.last_used_at,
                            "revoked_at": g.revoked_at,
                        })
                    })
                    .collect();
                print_json(&serde_json::json!({ "grants": arr }));
            } else {
                if grants.is_empty() {
                    println!("no grants");
                }
                for g in &grants {
                    println!(
                        "{}  {}  cells: {}  scopes: {}  created {}  {}",
                        g.label,
                        oauth_host(&g.client_id),
                        g.cells.join(","),
                        g.scopes.join(" "),
                        g.created_at,
                        if g.revoked_at.is_some() {
                            "REVOKED"
                        } else {
                            "live"
                        }
                    );
                }
            }
            Ok(())
        }
        OauthAction::Revoke { grant, all } => {
            let (id, label) = match (grant, *all) {
                (Some(label), false) => {
                    let grants = store
                        .grants()
                        .map_err(|e| CliError::internal(format!("{e}")))?;
                    // the LIVE one first: a label comes back after a revoke
                    let pick = grants
                        .iter()
                        .find(|g| &g.label == label && g.revoked_at.is_none())
                        .or_else(|| grants.iter().find(|g| &g.label == label));
                    match pick {
                        Some(g) => (Some(g.id.clone()), label.clone()),
                        None => {
                            return Err(CliError::not_found(format!(
                                "no grant with the label `{label}`"
                            )));
                        }
                    }
                }
                (None, true) => (None, "*".to_string()),
                _ => {
                    return Err(CliError::usage(
                        "a label is needed, or --all to revoke them all",
                    ));
                }
            };
            let now = time::OffsetDateTime::now_utc().unix_timestamp();
            // v0.7.0: the grants that are about to die — their tools lose
            // their concessions with them (one gesture: «revoca e
            // ricollegamento»)
            let dying: Vec<String> = store
                .grants()
                .map_err(|e| CliError::internal(format!("{e}")))?
                .into_iter()
                .filter(|g| g.revoked_at.is_none())
                .filter(|g| id.as_deref().is_none_or(|want| want == g.id))
                .map(|g| g.id)
                .collect();
            let n = store
                .grant_revoke(id.as_deref(), now)
                .map_err(|e| CliError::internal(format!("{e}")))?;
            let tools = grantscli::revoke_oauth_tools(&root(cli), &dying)?;
            if cli.json {
                print_json(&serde_json::json!({ "revoked": label, "grants": n, "tools": tools }));
            } else {
                println!("revoked {n} grants ({label}): their tokens die at the next request");
                if !tools.is_empty() {
                    println!("and their tools' concessions: {}", tools.join(", "));
                }
            }
            Ok(())
        }
        OauthAction::Log => {
            let events = store
                .events()
                .map_err(|e| CliError::internal(format!("{e}")))?;
            if cli.json {
                let arr: Vec<serde_json::Value> = events
                    .iter()
                    .map(|(at, kind, detail)| {
                        serde_json::json!({ "at": at, "kind": kind, "detail": detail })
                    })
                    .collect();
                print_json(&serde_json::json!({ "events": arr }));
            } else {
                if events.is_empty() {
                    println!("no events");
                }
                for (at, kind, detail) in &events {
                    println!("{at}  {kind}  {detail}");
                }
            }
            Ok(())
        }
    }
}

/// `engramma mcp --http` (v0.5.2, P1): the HTTP surface — OAuth and `/mcp`
/// on one loopback listener; TLS belongs to the tunnel in front of it.
fn run_mcp_http(
    cli: &Cli,
    cells: Vec<String>,
    write: Vec<String>,
    addr: &str,
    public_url: Option<String>,
    allow_dcr: bool,
    compat_chatgpt: bool,
) -> Result<(), CliError> {
    use engramma_mcp::http::{HttpConfig, HttpState};
    let Some(public) = public_url else {
        return Err(CliError::usage(
            "`--http` needs `--public-url https://…`: it is the address the \
             tunnel publishes, and every OAuth URL is derived from it",
        ));
    };
    let bind: std::net::SocketAddr = addr
        .parse()
        .map_err(|e| CliError::usage(format!("`--http {addr}` is not an address: {e}")))?;
    let cfg = HttpConfig {
        bind,
        public_url: public.clone(),
        cells,
        write,
        allow_dcr,
        compat_chatgpt,
        chatgpt_client_id: engramma_mcp::CHATGPT_CLIENT_ID.to_string(),
        allow_insecure_public_url: false,
        allow_loopback_cimd: false,
    };
    if let Err(why) = cfg.validate() {
        return Err(CliError::usage(why));
    }
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| CliError::internal(format!("tokio: {e}")))?;
    rt.block_on(async move {
        let root = root(cli);
        let state = HttpState::open_with_mcp(&root, cfg)
            .map_err(|e| CliError::internal(format!("mcp --http: {e}")))?;
        let bound = cfg_bind_of(&state);
        println!(
            "mcp-http: listening on http://{bound} — public: {public} \
             (approve the connections with `engramma oauth pending`)"
        );
        let ct = tokio_util_shim::token();
        let server = tokio::spawn(engramma_mcp::http::serve_until(
            std::sync::Arc::new(state),
            ct.clone(),
        ));
        // SIGINT or SIGTERM: cancel rmcp, let the listener drain, the
        // cells close when the state drops
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let mut term = signal(SignalKind::terminate())
                .map_err(|e| CliError::internal(format!("signal: {e}")))?;
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {},
                _ = term.recv() => {},
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        eprintln!("mcp-http: shutting down");
        ct.cancel();
        server
            .await
            .map_err(|e| CliError::internal(format!("join: {e}")))?
            .map_err(|e| CliError::internal(format!("serve: {e}")))?;
        Ok(())
    })
}

fn cfg_bind_of(state: &engramma_mcp::http::HttpState) -> std::net::SocketAddr {
    state.cfg.bind
}

/// A tiny indirection so the CLI does not name tokio-util directly.
mod tokio_util_shim {
    pub fn token() -> tokio_util::sync::CancellationToken {
        tokio_util::sync::CancellationToken::new()
    }
}

/// `engramma model list|pull|use`.
fn run_model(cli: &Cli, action: &ModelAction) -> Result<(), CliError> {
    let model_root = engramma_embed::spec::model_root();
    match action {
        ModelAction::List => {
            let states = open_cell(cli)
                .ok()
                .and_then(|cell| cell.models().ok())
                .unwrap_or_default();
            // v0.7.1: the same rows the app's models route answers — and
            // the same problems, said here where they always were
            let (lines, problems) = model_rows(&model_root, &states);
            for problem in &problems {
                eprintln!("{problem}");
            }
            if cli.json {
                print_json(
                    &serde_json::json!({ "model_root": model_root.display().to_string(), "models": lines }),
                );
            } else {
                println!("models in {}", model_root.display());
                for l in &lines {
                    let state = l.state.as_deref().unwrap_or("—");
                    println!(
                        "{}  {} dim, {} MB, {}, state: {}",
                        l.id,
                        l.dim,
                        l.bytes / 1_000_000,
                        if l.downloaded {
                            "downloaded"
                        } else {
                            "to download"
                        },
                        state,
                    );
                }
            }
            Ok(())
        }
        ModelAction::Pull { id } => {
            // Only the pinned builtin specs are downloadable.
            let spec = engramma_embed::spec::ModelSpec::builtin_models()
                .into_iter()
                .find(|s| s.id == *id || s.model_id().starts_with(&format!("{id}@")))
                .ok_or_else(|| {
                    CliError::usage(format!(
                        "`{id}` is not a downloadable model (see `engramma model list`)"
                    ))
                })?;
            let report = engramma_embed::pull::pull(
                &model_root,
                &spec,
                model_base().as_deref(),
                std::time::Duration::from_secs(600),
            )
            .map_err(|e| CliError::internal(e.to_string()))?;
            if cli.json {
                print_json(&serde_json::json!({
                    "pulled": spec.model_id(),
                    "downloaded": report.downloaded,
                    "skipped": report.skipped,
                }));
            } else {
                println!(
                    "downloaded: {} in {}",
                    spec.model_id(),
                    model_root.display()
                );
            }
            Ok(())
        }
        ModelAction::Use { id } => {
            let cell = open_cell(cli)?;
            let (model, cfg_path) = use_model(cli, &cell, id)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "model": model,
                    "state": "building",
                    "config": cfg_path.display().to_string(),
                }));
            } else {
                println!(
                    "model {model} is building (config in {}): `engramma embed` fills it, \
                     the search goes on with the current model",
                    cfg_path.display()
                );
            }
            Ok(())
        }
    }
}

/// Set the archive embedding model to `id` — the operation of
/// `engramma model use`, shared with `setup`. Back comes the model id and
/// the configuration file, for the words of the command.
pub(crate) fn use_model(cli: &Cli, cell: &Cell, id: &str) -> Result<(String, PathBuf), CliError> {
    use_model_at(&root(cli), cell, id)
}

fn use_model_at(root: &Path, cell: &Cell, id: &str) -> Result<(String, PathBuf), CliError> {
    let model_root = engramma_embed::spec::model_root();
    let (spec, _dir) = engramma_embed::spec::resolve(&model_root, id)
        .map_err(|e| CliError::usage(e.to_string()))?;
    // The configuration follows the choice: <root>/config.json now embeds
    // with this model (remote embedders are configured by writing the file
    // by hand, see docs/cli.md). v0.7.0.1: surgically — the file is the
    // root's and says more than the embedder now (`update_check`): what else
    // is written there stays, and a file that is not plain JSON is left as
    // it is (said), never written over.
    let cfg_path = root.join("config.json");
    let cfg = engramma_embed::config::EmbedderConfig {
        kind: "builtin".into(),
        model: spec.id.clone(),
        url: None,
        token_env: None,
        dim: None,
        max_tokens: None,
    };
    let shown = cfg_path.display().to_string();
    let mut doc = connect::jsonfile::JsonFile::load(&cfg_path).map_err(|e| match e {
        connect::jsonfile::ReadError::Io(e) => CliError::internal(format!("{shown}: {e}")),
        other => CliError::usage(format!(
            "{shown} is {other}: take your notes out of it by hand, then `engramma \
             model use` again — nothing was written"
        )),
    })?;
    doc.set(
        &[],
        "embedder",
        serde_json::to_value(&cfg).unwrap_or_default(),
    )
    .map_err(|e| CliError::usage(format!("{shown} is not a configuration: {e}")))?;
    // Check access to existing cells before replacing the shared selection.
    let mut others = Vec::new();
    for name in embedding::archive_names(root) {
        if name != cell.cell_name() {
            others.push(open_cell_armed(
                &root.join("cells").join(format!("{name}.sqlite")),
            )?);
        }
    }
    doc.write()?;
    embedding::align(cell, &spec)?;
    for other in others {
        embedding::align(&other, &spec)?;
    }
    Ok((spec.model_id(), cfg_path))
}

/// The base of the model downloads: `ENGRAMMA_MODEL_BASE` when set (the
/// tests point it at a local server), else the Hugging Face host.
pub(crate) fn model_base() -> Option<String> {
    std::env::var("ENGRAMMA_MODEL_BASE")
        .ok()
        .filter(|b| !b.is_empty())
}

/// Parse `--fusion`: `rrf`, or the convex combination as
/// `convex[-mm|-th]-α` — `mm` min-maxes the cosine over the candidates
/// (the default), `th` uses the theoretical −1..1 limits.
/// v0.4 (P1.6): `ENGRAMMA_GRAPH` overrides the graph's knobs of a search
/// without touching the defaults — `adaptive:<w_max>,<u_min>,<spw>`
/// (question-entity seeding, gate, per-question weight) or `fixed:<w>`
/// (the v0.3.2 behavior with an explicit weight). The manual proofs of
/// the REPORT run on it.
fn parse_graph_env(spec: &str) -> Result<engramma_core::search::GraphOverride, CliError> {
    use engramma_core::search::{GraphOverride, GraphPolicy, GraphSeeding};
    if let Some(w) = spec.strip_prefix("fixed:") {
        let w: f64 = w
            .replace(',', ".")
            .parse()
            .map_err(|_| CliError::usage(format!("ENGRAMMA_GRAPH: fixed:<weight> — {spec:?}")))?;
        return Ok(GraphOverride {
            policy: GraphPolicy::Fixed,
            weight: w,
            seeding: GraphSeeding::Fused,
        });
    }
    let Some(rest) = spec.strip_prefix("adaptive:") else {
        return Err(CliError::usage(
            "ENGRAMMA_GRAPH: adaptive:<w_max>,<u_min>,<spw> | fixed:<weight>",
        ));
    };
    let nums: Vec<&str> = rest.split(',').map(str::trim).collect();
    if nums.len() != 3 {
        return Err(CliError::usage(
            "ENGRAMMA_GRAPH: adaptive:<w_max>,<u_min>,<spw> (three numbers with a decimal point)",
        ));
    }
    let parse = |v: &str| -> Result<f64, CliError> {
        v.parse::<f64>()
            .map_err(|_| CliError::usage(format!("ENGRAMMA_GRAPH: invalid number {v:?}")))
    };
    let in_unit = |v: f64, name: &str| -> Result<f64, CliError> {
        (0.0..=1.0)
            .contains(&v)
            .then_some(v)
            .ok_or_else(|| CliError::usage(format!("ENGRAMMA_GRAPH: {name}={v} outside [0, 1]")))
    };
    let w_max = in_unit(parse(nums[0])?, "w_max")?;
    let u_min = in_unit(parse(nums[1])?, "u_min")?;
    let spw = in_unit(parse(nums[2])?, "spw")?;
    Ok(GraphOverride {
        policy: GraphPolicy::Adaptive { w_max, u_min },
        weight: w_max,
        seeding: GraphSeeding::Question {
            seed_passage_weight: spw,
        },
    })
}

fn parse_fusion(s: &str) -> Result<engramma_core::search::Fusion, CliError> {
    use engramma_core::search::{CosNorm, Fusion};
    if s == "rrf" {
        return Ok(Fusion::Rrf { k: 60 });
    }
    let (alpha_str, norm) = if let Some(a) = s.strip_prefix("convex-th-") {
        (a, CosNorm::Theoretical)
    } else if let Some(a) = s
        .strip_prefix("convex-mm-")
        .or_else(|| s.strip_prefix("convex-"))
    {
        (a, CosNorm::Candidates)
    } else {
        return Err(CliError::usage(fusion_usage(s)));
    };
    let alpha = match alpha_str.replace(',', ".").as_str() {
        "0.3" => 0.3,
        "0.5" => 0.5,
        "0.7" => 0.7,
        _ => return Err(CliError::usage(fusion_usage(s))),
    };
    Ok(Fusion::Convex {
        alpha,
        cos_norm: norm,
    })
}

fn fusion_usage(s: &str) -> String {
    format!("unknown --fusion `{s}` (rrf, convex-0.3, convex-mm-0.5, convex-th-0.7, …)")
}

// ---------------------------------------------------------------------------
// v0.5 (P4): the queue, the decisions, the revert, the policy
// ---------------------------------------------------------------------------

/// `--since/--until` as a day, inclusive: since = start of day,
/// until = end of day (the engine compares fixed-width Z timestamps).
fn parse_day(s: &str, end: bool) -> Result<time::OffsetDateTime, CliError> {
    let v = Validity::parse(s)
        .map_err(|e| CliError::usage(format!("--{}: {e}", if end { "until" } else { "since" })))?;
    let day = v.start().date();
    let t = if end {
        day.with_hms(23, 59, 59)
            .map_err(|e| CliError::usage(e.to_string()))?
    } else {
        day.with_hms(0, 0, 0)
            .map_err(|e| CliError::usage(e.to_string()))?
    };
    Ok(t.assume_utc())
}

fn proposal_json(row: &engramma_core::cell::proposals::ProposalRow) -> serde_json::Value {
    serde_json::json!({
        "id": row.id.to_string(),
        "state": row.state.as_str(),
        "mode": match &row.mode {
            engramma_core::cell::proposals::ProposalMode::New => "new",
            engramma_core::cell::proposals::ProposalMode::Supersede(_) => "supersede",
        },
        "target": row.target.map(|t| t.to_string()),
        "proposer": row.proposer,
        "client": row.client,
        "reason": row.reason,
        "proposed_at": row.proposed_at,
        "decided_by": row.decided_by,
        "decided_at": row.decided_at,
        "decision_reason": row.decision_reason,
        "review": row.review,
        "auto_failed": row.auto_failed,
        "note": note_json(&row.note),
    })
}

fn decision_json(row: &engramma_core::cell::proposals::DecisionRow) -> serde_json::Value {
    serde_json::json!({
        "op_id": row.op_id.to_string(),
        "proposal": row.proposal.to_string(),
        "target": row.target.map(|t| t.to_string()),
        "decision": row.decision,
        "actor": row.actor,
        "decided_at": row.decided_at,
        "reason": row.reason,
        "review": row.review,
        "reverted_by": row.reverted_by.map(|r| r.to_string()),
        "state": if row.reverted_by.is_some() { "reverted" } else { "active" },
    })
}

/// v0.6.4 (D3): the conflicts list and `resolve`. The copy is a note
/// like every other — the list carries no text, `get` reads it.
fn run_conflicts(cli: &Cli, action: &Option<ConflictsAction>) -> Result<(), CliError> {
    let cell = open_cell(cli)?;
    match action {
        None => {
            let rows = cell
                .conflicts()
                .map_err(|e| CliError::internal(e.to_string()))?;
            if cli.json {
                let arr: Vec<serde_json::Value> = rows.iter().map(conflict_json).collect();
                print_json(&serde_json::json!({ "cell": cli.cell_name(), "conflicts": arr }));
            } else {
                if rows.is_empty() {
                    println!("no conflict copies");
                }
                for r in &rows {
                    println!(
                        "{}  {}  {}  {}{}",
                        &r.copy_id.to_string()[..8],
                        match r.loser_class {
                            engramma_core::cell::conflicts::ActorClass::Human => "human",
                            engramma_core::cell::conflicts::ActorClass::Agent => "agent",
                        },
                        r.loser_actor,
                        r.loser_at,
                        if r.visible {
                            ""
                        } else {
                            "  (waiting: over the cap of three)"
                        }
                    );
                    println!("  original {}", &r.original_id.to_string()[..8]);
                }
            }
            Ok(())
        }
        Some(ConflictsAction::Show { cell: name, id }) => {
            // the cell is a positional here (the task's own shape):
            // `engramma conflicts show <cella> <copia>`
            let path = cell_path(cli, name)?;
            let cell = open_cell_armed(&path)?;
            let full = cell
                .resolve_note_id(id)
                .map_err(|e| CliError::internal(e.to_string()))?;
            let d = cell.conflict(&full).map_err(|e| match e {
                CellError::NoteNotFound(_) => {
                    CliError::not_found(format!("{full} is not an open conflict copy"))
                }
                other => CliError::internal(other.to_string()),
            })?;
            if cli.json {
                print_json(&serde_json::json!({
                    "cell": name,
                    "conflict": conflict_detail_json(&d),
                }));
            } else {
                println!("copy {}  against the original {}", d.copy_id, d.original_id);
                println!(
                    "  {}  {}  {}",
                    match d.loser_class {
                        engramma_core::cell::conflicts::ActorClass::Human => "human",
                        engramma_core::cell::conflicts::ActorClass::Agent => "agent",
                    },
                    d.loser_actor,
                    d.loser_at
                );
                if d.quarantined {
                    println!("  in quarantine (read it here, not with get)");
                }
                println!("--- the original ---");
                println!("{}", d.original_body.as_deref().unwrap_or("(absent)"));
                println!(
                    "--- at the fork{} ---",
                    if d.fork_body.is_none() {
                        " (below the cut)"
                    } else {
                        ""
                    }
                );
                println!("{}", d.fork_body.as_deref().unwrap_or(""));
                println!("--- the copy ---");
                println!("{}", d.copy_body.as_deref().unwrap_or("(absent)"));
            }
            Ok(())
        }
        Some(ConflictsAction::Resolve {
            id,
            keep,
            body_file,
        }) => {
            let id = cell
                .resolve_note_id(id)
                .map_err(|e| CliError::usage(e.to_string()))?;
            let keep = match keep.as_str() {
                "original" => engramma_core::ResolveKeep::Original,
                "copy" => engramma_core::ResolveKeep::Copy,
                "merged" => engramma_core::ResolveKeep::Merged,
                other => {
                    return Err(CliError::usage(format!(
                        "`--keep` takes original | copy | merged, not `{other}`"
                    )));
                }
            };
            let body = match body_file {
                Some(path) => Some(read_body(path)?),
                None => None,
            };
            let original = cell
                .resolve_conflict(&id, keep, body.as_deref(), "user@cli")
                .map_err(|e| match e {
                    engramma_core::CellError::NoteNotFound(_) => {
                        CliError::usage("not a conflict copy".to_string())
                    }
                    engramma_core::CellError::Conflict(m) => CliError::usage(m),
                    other => CliError::internal(other.to_string()),
                })?;
            report_ok(cli, "conflict resolved", &original.to_string());
            Ok(())
        }
    }
}

fn conflict_detail_json(d: &engramma_core::cell::conflicts::ConflictDetail) -> serde_json::Value {
    serde_json::json!({
        "copyId": d.copy_id.to_string(),
        "originalId": d.original_id.to_string(),
        "loserActor": d.loser_actor,
        "loserClass": match d.loser_class {
            engramma_core::cell::conflicts::ActorClass::Human => "human",
            engramma_core::cell::conflicts::ActorClass::Agent => "agent",
        },
        "loserAt": d.loser_at,
        "quarantined": d.quarantined,
        "visible": d.visible,
        "originalBody": d.original_body,
        "copyBody": d.copy_body,
        "forkBody": d.fork_body,
    })
}

fn conflict_json(r: &engramma_core::cell::conflicts::ConflictInfo) -> serde_json::Value {
    serde_json::json!({
        "copyId": r.copy_id.to_string(),
        "originalId": r.original_id.to_string(),
        "loserActor": r.loser_actor,
        "loserClass": match r.loser_class {
            engramma_core::cell::conflicts::ActorClass::Human => "human",
            engramma_core::cell::conflicts::ActorClass::Agent => "agent",
        },
        "loserAt": r.loser_at,
        "quarantined": r.quarantined,
        "visible": r.visible,
    })
}

fn run_proposals(
    cli: &Cli,
    state: &Option<String>,
    by: &Option<String>,
    action: &Option<ProposalsAction>,
) -> Result<(), CliError> {
    let cell = open_cell(cli)?;
    match action {
        None => {
            let state = match state {
                None => None,
                Some(s) => Some(parse_proposal_state(s)?),
            };
            let rows = cell.proposals(&engramma_core::cell::proposals::ProposalsFilter {
                state,
                by: by.clone(),
                ..Default::default()
            })?;
            if cli.json {
                let arr: Vec<serde_json::Value> = rows.iter().map(proposal_json).collect();
                print_json(&serde_json::json!({ "cell": cli.cell_name(), "proposals": arr }));
            } else {
                if rows.is_empty() {
                    println!("the queue is empty");
                }
                for r in &rows {
                    let marker = match r.state {
                        engramma_core::cell::proposals::ProposalState::Pending
                        | engramma_core::cell::proposals::ProposalState::Reverted => "[queued]",
                        _ => "",
                    };
                    println!(
                        "{} {} {} — {}",
                        marker,
                        engramma_core::id::id8(&r.id),
                        r.proposer,
                        r.note.display_title()
                    );
                    if let Some(reason) = &r.reason {
                        println!("      reason: {reason}");
                    }
                    if let engramma_core::cell::proposals::ProposalMode::Supersede(t) = &r.mode {
                        println!("      correction of {}", engramma_core::id::id8(t));
                    }
                    if r.auto_failed {
                        // v0.7.0.2: and why, when the propose recorded it
                        let why = cell
                            .review_error(&r.id)?
                            .map(|e| format!(" ({e})"))
                            .unwrap_or_default();
                        println!(
                            "      automatic review failed{why}: retry with `proposals review`"
                        );
                    }
                    if let (Some(who), Some(at)) = (&r.decided_by, &r.decided_at) {
                        println!("      decided by {who} at {at}");
                    }
                }
            }
            Ok(())
        }
        Some(ProposalsAction::Show { id }) => {
            let id = cell.resolve_note_id(id)?;
            let row = cell
                .proposals(&engramma_core::cell::proposals::ProposalsFilter::default())?
                .into_iter()
                .find(|r| r.id == id)
                .ok_or_else(|| CliError::not_found(format!("proposal {id}")))?;
            if cli.json {
                let mut v = proposal_json(&row);
                // v0.7.0.2: why the automatic review failed, when it did
                v["review_error"] = serde_json::json!(cell.review_error(&row.id)?);
                print_json(&v);
            } else {
                println!(
                    "{}",
                    row.note
                        .serialize()
                        .map_err(|e| CliError::internal(e.to_string()))?
                );
                println!();
                println!("proposed by {} at {}", row.proposer, row.proposed_at);
                if let Some(c) = &row.client {
                    println!("declared client: {c}");
                }
                if let Some(r) = &row.reason {
                    println!("reason: {r}");
                }
                if row.auto_failed {
                    let why = cell
                        .review_error(&row.id)?
                        .map(|e| format!(" ({e})"))
                        .unwrap_or_default();
                    println!("automatic review failed{why}: retry with `proposals review`");
                }
                if let (Some(who), Some(at)) = (&row.decided_by, &row.decided_at) {
                    println!(
                        "decided by {who} at {at}: {}",
                        row.decision_reason.clone().unwrap_or_default()
                    );
                }
            }
            Ok(())
        }
        Some(ProposalsAction::Accept { id, edit, no_embed }) => {
            let id = cell.resolve_note_id(id)?;
            let edited = if *edit {
                let note = cell.get(&id)?;
                let editor = std::env::var("EDITOR").unwrap_or_else(|_| "vi".to_string());
                let tmp = tempfile_in_engramma_tmp()?;
                std::fs::write(
                    &tmp,
                    note.serialize()
                        .map_err(|e| CliError::internal(e.to_string()))?,
                )?;
                let status = std::process::Command::new(&editor)
                    .arg(&tmp)
                    .status()
                    .map_err(|e| CliError::internal(format!("{editor}: {e}")))?;
                if !status.success() {
                    std::fs::remove_file(&tmp).ok();
                    return Err(CliError::internal(format!("{editor} exited with {status}")));
                }
                let text = std::fs::read_to_string(&tmp)?;
                std::fs::remove_file(&tmp).ok();
                let parsed = engramma_core::format::parse(&text, engramma_core::ParseMode::Strict)
                    .map_err(CliError::from)?;
                let mut n = parsed.note;
                if n.id != note.id {
                    return Err(CliError::usage(
                        "the note id cannot change in accept --edit",
                    ));
                }
                n.created_at = note.created_at;
                Some(n)
            } else {
                None
            };
            cell.decide(
                &id,
                &engramma_core::cell::proposals::DecisionInput {
                    action: engramma_core::cell::proposals::DecisionAction::Accept { edited },
                    reason: Some("accepted from the CLI".into()),
                    review: None,
                },
                "user@cli",
            )?;
            // v0.6.18 (F4): the note just became active — its vector goes
            // NOW, not at the next `engramma embed` (the same behavior as
            // `add`): a question with no word in common finds it right away
            let embedded = if *no_embed {
                None
            } else {
                embed_after_write(cli, &cell)?
            };
            if cli.json {
                let mut v = serde_json::json!({ "ok": id.to_string() });
                match embedded {
                    Some((done, remaining)) => {
                        v["embedded"] = done.into();
                        v["pending"] = remaining.into();
                    }
                    // the embedder is missing or the target does not match:
                    // the accept stands, `engramma embed` says what to do
                    None if !no_embed => {
                        v["embedded"] = serde_json::Value::Null;
                    }
                    None => {}
                }
                print_json(&v);
            } else {
                report_ok(cli, "accepted", &id.to_string());
                match embedded {
                    Some((done, remaining)) => {
                        println!("embedded: {done} (pending: {remaining})");
                    }
                    None if !no_embed => {
                        println!("vectors pending: the note is embedded by `engramma embed`");
                    }
                    None => {}
                }
            }
            Ok(())
        }
        Some(ProposalsAction::Reject { id, reason }) => {
            let id = cell.resolve_note_id(id)?;
            cell.decide(
                &id,
                &engramma_core::cell::proposals::DecisionInput {
                    action: engramma_core::cell::proposals::DecisionAction::Reject,
                    reason: reason.clone(),
                    review: None,
                },
                "user@cli",
            )?;
            report_ok(cli, "rejected (tombstone)", &id.to_string());
            Ok(())
        }
        Some(ProposalsAction::Review) => {
            let reviewers = engramma_core::review::Reviewers::load(&root(cli))
                .map_err(|e| CliError::usage(e.to_string()))?;
            let embedder = load_embedder_or_warn(cli)?;
            let ctx = engramma_core::cell::proposals::ProposeContext {
                embedder: embedder.as_deref(),
                reviewers: Some(&reviewers),
            };
            let decided = cell
                .review_failed(&ctx)
                .map_err(|e| CliError::internal(e.to_string()))?;
            // v0.6.18 (F4): the notes a retry made ACTIVE get their vector
            // now — the same pass `add` runs (the embedder is already here)
            let embedded = if decided > 0 {
                embed_after_write_with(&cell, embedder)?
            } else {
                None
            };
            if cli.json {
                let mut v = serde_json::json!({ "decided": decided });
                if let Some((done, remaining)) = embedded {
                    v["embedded"] = done.into();
                    v["pending"] = remaining.into();
                }
                print_json(&v);
            } else {
                match decided {
                    0 => println!("nothing to retry (or nothing for the reviewer to decide)"),
                    n => println!("retried and decided: {n}"),
                }
                if let Some((done, remaining)) = embedded {
                    println!("embedded: {done} (pending: {remaining})");
                }
            }
            Ok(())
        }
    }
}

fn parse_proposal_state(
    s: &str,
) -> Result<engramma_core::cell::proposals::ProposalState, CliError> {
    Ok(match s {
        "pending" => engramma_core::cell::proposals::ProposalState::Pending,
        "accepted" => engramma_core::cell::proposals::ProposalState::Accepted,
        "rejected" => engramma_core::cell::proposals::ProposalState::Rejected,
        "reverted" => engramma_core::cell::proposals::ProposalState::Reverted,
        other => {
            return Err(CliError::usage(format!(
                "`{other}` is not a proposal state (pending | accepted | rejected | reverted)"
            )));
        }
    })
}

fn run_decisions(
    cli: &Cli,
    by: &Option<String>,
    proposed_by: &Option<String>,
    since: &Option<String>,
    until: &Option<String>,
    state: &Option<String>,
) -> Result<(), CliError> {
    let cell = open_cell(cli)?;
    let state = match state {
        None => None,
        Some(s) => Some(match s.as_str() {
            "active" => engramma_core::cell::proposals::DecisionState::Active,
            "reverted" => engramma_core::cell::proposals::DecisionState::Reverted,
            other => {
                return Err(CliError::usage(format!(
                    "`{other}` is not a decision state (active | reverted)"
                )));
            }
        }),
    };
    let rows = cell.decisions(&engramma_core::cell::proposals::DecisionsFilter {
        by: by.clone(),
        proposer: proposed_by.clone(),
        since: since.as_deref().map(|s| parse_day(s, false)).transpose()?,
        until: until.as_deref().map(|s| parse_day(s, true)).transpose()?,
        state,
    })?;
    if cli.json {
        let arr: Vec<serde_json::Value> = rows.iter().map(decision_json).collect();
        print_json(&serde_json::json!({ "cell": cli.cell_name(), "decisions": arr }));
    } else {
        if rows.is_empty() {
            println!("no decisions");
        }
        for r in &rows {
            println!(
                "{}  {}  {}  {}",
                engramma_core::id::id8(&r.op_id),
                if r.decision == "accept" {
                    "accept"
                } else {
                    "reject"
                },
                r.actor,
                r.decided_at
            );
            println!("      proposal {}", engramma_core::id::id8(&r.proposal));
            if let Some(reason) = &r.reason {
                println!("      why: {reason}");
            }
            if let Some(review) = &r.review {
                println!(
                    "      reviewer {} model {} confidence {} prompt {}",
                    review["name"].as_str().unwrap_or("?"),
                    review["model"].as_str().unwrap_or("?"),
                    review["confidence"],
                    &review["prompt_hash"].as_str().unwrap_or("?")[..8],
                );
            }
            if r.reverted_by.is_some() {
                println!("      reverted");
            }
        }
    }
    Ok(())
}

// the clap fields of `revert`, one per flag (v0.6.18 added `--proposed-by`)
#[allow(clippy::too_many_arguments)]
fn run_revert(
    cli: &Cli,
    decision: &Option<String>,
    by: &Option<String>,
    proposed_by: &Option<String>,
    since: &Option<String>,
    until: &Option<String>,
    dry_run: bool,
    yes: bool,
) -> Result<(), CliError> {
    let cell = open_cell(cli)?;
    // v0.6.18 (F2): decisions are signed by WHO DECIDES — an `mcp:` actor
    // proposes and cannot decide, so `--by mcp:…` selects nothing, ever.
    // The mistake is real (the site capture ran it and undid nothing in
    // silence): name it, and point at the filter that answers it.
    if let Some(b) = by
        && b.starts_with("mcp:")
    {
        return Err(CliError::usage(format!(
            "decisions are signed by who decides; to undo what `{b}` proposed \
             use `--proposed-by {b}`"
        )));
    }
    if let Some(id) = decision {
        if by.is_some() || proposed_by.is_some() || since.is_some() || until.is_some() {
            return Err(CliError::usage(
                "a single revert takes a decision id, not --by/--proposed-by/--since/--until",
            ));
        }
        let full = resolve_decision_op(&cell, id)?;
        // v0.6.18 (F1): the dry run PREVIEWS through the same classifier the
        // real revert runs (`Cell::revert_preview`) — it used to fall
        // through and revert for real
        if dry_run {
            use engramma_core::cell::proposals::RevertPreview as P;
            let preview = cell.revert_preview(&full).map_err(CliError::from)?;
            if cli.json {
                print_json(&match preview {
                    P::Revertable { proposal } => serde_json::json!({
                        "dry_run": true,
                        "outcome": "revertable",
                        "proposal": proposal.to_string(),
                    }),
                    P::Purged { proposal } => serde_json::json!({
                        "dry_run": true,
                        "outcome": "purged",
                        "proposal": proposal.to_string(),
                    }),
                    P::AlreadyReverted => serde_json::json!({
                        "dry_run": true,
                        "outcome": "already_reverted",
                    }),
                    // v0.6.24: a decision that lost the total order never
                    // took effect; there is nothing to cancel
                    P::NoEffect { proposal } => serde_json::json!({
                        "dry_run": true,
                        "outcome": "no_effect",
                        "proposal": proposal.to_string(),
                    }),
                    P::Conflict(what) => serde_json::json!({
                        "dry_run": true,
                        "outcome": "conflict",
                        "conflict": what,
                    }),
                });
            } else {
                match preview {
                    P::Revertable { proposal } => println!(
                        "would revert: the proposal goes back to the queue: {}",
                        id8_or(&proposal)
                    ),
                    P::Purged { .. } => {
                        println!(
                            "would revert in the registry, but the content was purged: \
                             it does not come back"
                        );
                    }
                    P::AlreadyReverted => println!("already reverted: nothing to do"),
                    P::NoEffect { proposal } => println!(
                        "would not revert: the decision lost the total order, it never took \
                         effect: {}",
                        id8_or(&proposal)
                    ),
                    P::Conflict(what) => println!("would not revert: {what}"),
                }
            }
            return Ok(());
        }
        let outcome = cell
            .revert_decision(&full, "reverted from the CLI", "user@cli")
            .map_err(CliError::from)?;
        if cli.json {
            print_json(&serde_json::json!({
                "outcome": match &outcome {
                    engramma_core::cell::proposals::RevertOutcome::Reverted { decision, proposal } =>
                        serde_json::json!({ "reverted": true, "decision": decision.to_string(), "proposal": proposal.to_string() }),
                    engramma_core::cell::proposals::RevertOutcome::Purged { decision } =>
                        serde_json::json!({ "reverted": false, "purged": true, "decision": decision.to_string() }),
                }
            }));
        } else {
            match outcome {
                engramma_core::cell::proposals::RevertOutcome::Reverted { proposal, .. } => {
                    report_ok(
                        cli,
                        "reverted: the proposal goes back to the queue",
                        &id8_or(&proposal),
                    );
                }
                engramma_core::cell::proposals::RevertOutcome::Purged { .. } => {
                    println!("reverted, but the content was purged: it does not come back");
                }
            }
        }
        return Ok(());
    }
    if by.is_none() && proposed_by.is_none() && since.is_none() && until.is_none() {
        return Err(CliError::usage(
            "either a decision id, or --by/--proposed-by/--since/--until for the bulk revert",
        ));
    }
    let filter = engramma_core::cell::proposals::RevertFilter {
        by: by.clone(),
        proposer: proposed_by.clone(),
        since: since.as_deref().map(|s| parse_day(s, false)).transpose()?,
        until: until.as_deref().map(|s| parse_day(s, true)).transpose()?,
    };
    let report = cell
        .revert_decisions(&filter, true)
        .map_err(CliError::from)?;
    // the human preview stays out of --json (the JSON answers carry it all)
    if !cli.json {
        println!("would revert {} decisions:", report.reverted);
        println!("  conflicts: {} (left alone)", report.conflicts.len());
        for c in &report.conflicts {
            println!("    {c}");
        }
        println!(
            "  purged: {} (reverted in the registry, the content does not come back)",
            report.purged
        );
    }
    if dry_run {
        if cli.json {
            print_json(&serde_json::json!({
                "dry_run": true,
                "reverted": report.reverted,
                "conflicts": report.conflicts,
                "purged": report.purged,
            }));
        }
        return Ok(());
    }
    if !yes {
        if !cli.json {
            print!("proceed? [y/N] ");
        }
        use std::io::Write as _;
        std::io::stdout().flush().ok();
        let mut answer = String::new();
        std::io::stdin()
            .read_line(&mut answer)
            .map_err(|e| CliError::internal(format!("stdin: {e}")))?;
        if !said_yes(&answer) {
            if cli.json {
                print_json(&serde_json::json!({ "aborted": true }));
            } else {
                println!("aborted");
            }
            return Ok(());
        }
    }
    let report = cell
        .revert_decisions(&filter, false)
        .map_err(CliError::from)?;
    if cli.json {
        print_json(&serde_json::json!({
            "reverted": report.reverted,
            "conflicts": report.conflicts,
            "purged": report.purged,
        }));
    } else {
        println!(
            "reverted {}, conflicts {}, purged {}",
            report.reverted,
            report.conflicts.len(),
            report.purged
        );
    }
    Ok(())
}

fn id8_or(u: &Ulid) -> String {
    engramma_core::id::id8(u)
}

/// A decision op id, or its unique last-8 prefix.
fn resolve_decision_op(cell: &Cell, input: &str) -> Result<Ulid, CliError> {
    let rows = cell
        .decisions(&engramma_core::cell::proposals::DecisionsFilter::default())
        .map_err(CliError::from)?;
    if input.len() == 26 {
        return Ulid::from_string(input)
            .map_err(|_| CliError::usage(format!("`{input}` is not a ULID")));
    }
    let matches: Vec<&engramma_core::cell::proposals::DecisionRow> = rows
        .iter()
        .filter(|r| r.op_id.to_string().ends_with(input))
        .collect();
    match matches.first() {
        Some(only) if matches.len() == 1 => Ok(only.op_id),
        None => Err(CliError::not_found(format!(
            "no decision ends with `{input}`"
        ))),
        Some(_) => Err(CliError::usage(format!("`{input}` is ambiguous"))),
    }
}

/// The six fields of a cell's policy, as `policy set` names them — here
/// and in the app's write of the policy (v0.7.1), from one list.
pub(crate) const POLICY_FIELDS: [&str; 6] = [
    "write",
    "reviewer",
    "min_confidence",
    "kinds",
    "allow_supersede",
    "max_auto_per_hour",
];

// The engine's `WritePolicy` in a type of the CLI's and the API's own: the
// engine stays free to change.
/// Who may propose: `off`, no proposal enters; `propose`, every proposal
/// lands in the queue; `confirm`, the client is asked when it can be, and
/// else the queue; `auto`, the configured reviewer decides, inside the
/// limits of the policy.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WriteOut {
    /// The cell accepts no proposals.
    Off,
    /// Every proposal lands in the queue.
    Propose,
    /// The client is asked through an elicitation form, when it can; else the queue.
    Confirm,
    /// The configured reviewer decides, inside the policy's limits.
    Auto,
}

impl From<&engramma_core::cell::policy::WritePolicy> for WriteOut {
    fn from(write: &engramma_core::cell::policy::WritePolicy) -> Self {
        use engramma_core::cell::policy::WritePolicy;
        match write {
            WritePolicy::Off => Self::Off,
            WritePolicy::Propose => Self::Propose,
            WritePolicy::Confirm => Self::Confirm,
            WritePolicy::Auto => Self::Auto,
        }
    }
}

// The engine's `AllowSupersede` in a type of the CLI's and the API's own.
/// Which notes an automatic supersede may close: `none`, the person
/// decides every correction; `inferred`, only the notes that are not
/// `stated` by a person; `any`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AllowSupersedeOut {
    /// No note: the person decides every correction — `none` on the wire.
    #[serde(rename = "none")]
    No,
    /// Only notes that are not `stated` by a person.
    Inferred,
    /// Any.
    Any,
}

impl From<&engramma_core::cell::policy::AllowSupersede> for AllowSupersedeOut {
    fn from(allow: &engramma_core::cell::policy::AllowSupersede) -> Self {
        use engramma_core::cell::policy::AllowSupersede;
        match allow {
            AllowSupersede::None => Self::No,
            AllowSupersede::Inferred => Self::Inferred,
            AllowSupersede::Any => Self::Any,
        }
    }
}

// The engine's reading and a stored document are one struct, so a field
// is `Option<Option<T>>`: `None` is a field the document does not have,
// `Some(None)` one it holds as `null`. The engine's reading holds all six,
// with no reviewer as `null`; a document written a field at a time
// (`policy set`, the PUT) holds only the fields it was given, and prints
// only those — so the bytes of `policy show --json` are kept, and the
// answer of the PUT carries no key the document does not hold. The order
// of the keys is the order of the fields.
/// The policy document: its six fields, each optional and nullable as the
/// document holds it. The engine's reading holds all six, and `reviewer`
/// is `null` when there is none; a document written a field at a time
/// holds only the fields it was given.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub(crate) struct PolicyDoc {
    /// Who may propose, and how far the machine may go on its own.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "held"
    )]
    #[schema(value_type = Option<WriteOut>)]
    pub write: Option<Option<WriteOut>>,
    /// The name of the reviewer `write: auto` decides through; `null`
    /// when there is none.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "held"
    )]
    pub reviewer: Option<Option<String>>,
    /// The reviewer's declared confidence under which a proposal goes to
    /// the person.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "held"
    )]
    pub min_confidence: Option<Option<f64>>,
    /// The note kinds the automatic path may accept; every kind when the
    /// list is empty.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "held"
    )]
    pub kinds: Option<Option<Vec<String>>>,
    /// Which notes an automatic supersede may close.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "held"
    )]
    #[schema(value_type = Option<AllowSupersedeOut>)]
    pub allow_supersede: Option<Option<AllowSupersedeOut>>,
    /// THE BREAKER: past this many automatic decisions in an hour, every
    /// proposal goes to the person.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "held"
    )]
    pub max_auto_per_hour: Option<Option<u32>>,
}

/// How a field the document may not hold reads back: absent is `None`,
/// `null` is `Some(None)` — serde alone would read the two as one. Of the
/// policy document and of the body of the app's PUT (`serve::api`).
pub(crate) fn held<'d, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: serde::Deserialize<'d>,
    D: serde::Deserializer<'d>,
{
    <Option<T> as serde::Deserialize>::deserialize(deserializer).map(Some)
}

/// v0.7.1: the policy as `policy show --json` writes it — the six fields,
/// all of them there, read from the engine's own type. The API answers
/// the same document.
pub(crate) fn policy_json(policy: &engramma_core::cell::policy::Policy) -> PolicyDoc {
    PolicyDoc {
        write: Some(Some(WriteOut::from(&policy.write))),
        reviewer: Some(policy.reviewer.clone()),
        min_confidence: Some(Some(policy.min_confidence)),
        kinds: Some(Some(
            policy
                .kinds
                .iter()
                .map(|k| k.as_str().to_string())
                .collect(),
        )),
        allow_supersede: Some(Some(AllowSupersedeOut::from(&policy.allow_supersede))),
        max_auto_per_hour: Some(Some(policy.max_auto_per_hour)),
    }
}

/// v0.7.1: the document the cell holds, typed — what `policy set --json`
/// writes and what the app's `PUT …/policy` answers. Nothing can fail on
/// a document of the cell: the engine refused, before storing it, what it
/// could not read back.
///
/// # Errors
///
/// [`CliError::internal`] when the document does not read as the six
/// fields — a document that is not the engine's.
pub(crate) fn policy_doc(doc: &serde_json::Value) -> Result<PolicyDoc, CliError> {
    serde_json::from_value(doc.clone())
        .map_err(|e| CliError::internal(format!("the policy document could not be read: {e}")))
}

/// v0.7.0.2: an automatic review by a reviewer that is not there fails
/// every time, and the proposals land on the human: said when the policy
/// is set, not found out later. A warning, not a refusal — the file may
/// come after the policy. v0.7.1: one function for the CLI (which prints
/// it on stderr) and for the app (which carries it in `warnings`), so the
/// two cannot drift.
pub(crate) fn policy_warning(
    root: &Path,
    policy: &engramma_core::cell::policy::Policy,
) -> Option<String> {
    let file = root.join("reviewers.yaml");
    match (&policy.write, &policy.reviewer) {
        (engramma_core::cell::policy::WritePolicy::Auto, Some(name)) => {
            match engramma_core::review::Reviewers::load(root) {
                Ok(rs) if rs.get(name).is_some() => None,
                Ok(_) => Some(format!(
                    "no reviewer `{name}` in {}: until it is there, every proposal \
                     waits for you (`proposals review` retries them)",
                    file.display()
                )),
                Err(e) => Some(format!(
                    "{} cannot be read ({e}): until it can, every proposal waits for you",
                    file.display()
                )),
            }
        }
        _ => None,
    }
}

fn run_policy(cli: &Cli, action: &PolicyAction) -> Result<(), CliError> {
    let cell = open_cell(cli)?;
    match action {
        PolicyAction::Show => {
            let policy = cell.policy_of().map_err(CliError::from)?;
            if cli.json {
                print_json(&serde_json::json!({
                    "cell": cli.cell_name(),
                    "set": cell.policy().map_err(CliError::from)?.is_some(),
                    "policy": policy_json(&policy),
                }));
            } else {
                println!("write: {}", policy.write.as_str());
                if let Some(r) = &policy.reviewer {
                    println!("reviewer: {r}");
                }
                println!("min_confidence: {}", policy.min_confidence);
                println!(
                    "kinds: {}",
                    if policy.kinds.is_empty() {
                        "all".into()
                    } else {
                        policy
                            .kinds
                            .iter()
                            .map(|k| k.as_str())
                            .collect::<Vec<_>>()
                            .join(",")
                    }
                );
                println!("allow_supersede: {}", policy.allow_supersede.as_str());
                println!("max_auto_per_hour: {}", policy.max_auto_per_hour);
            }
            Ok(())
        }
        PolicyAction::Set { pairs } => {
            if pairs.is_empty() {
                return Err(CliError::usage(
                    "policy set wants key=value pairs (write=propose reviewer=bravo …)",
                ));
            }
            // the current document (or the defaults), then the pairs on top
            let mut doc = cell
                .policy()
                .map_err(CliError::from)?
                .unwrap_or_else(|| serde_json::json!({}));
            for pair in pairs {
                let (k, v) = pair
                    .split_once('=')
                    .ok_or_else(|| CliError::usage(format!("`{pair}` is not key=value")))?;
                doc[k] = parse_policy_value(k, v)?;
            }
            // refuse to store what the engine could not read back
            let parsed =
                engramma_core::cell::policy::Policy::parse(&doc).map_err(CliError::from)?;
            // v0.7.1: and what `--json` prints is the typed document, the
            // one the app's PUT answers — read before anything is written
            let typed = policy_doc(&doc)?;
            let missing = policy_warning(&root(cli), &parsed);
            cell.set_policy(doc, USER_AT_CLI)?;
            if cli.json {
                print_json(&serde_json::json!(typed));
            } else {
                println!("policy updated");
            }
            if let Some(warning) = missing {
                eprintln!("warning: {warning}");
            }
            Ok(())
        }
    }
}

fn parse_policy_value(key: &str, raw: &str) -> Result<serde_json::Value, CliError> {
    match key {
        "write" | "allow_supersede" => Ok(serde_json::Value::String(raw.to_string())),
        "reviewer" => Ok(serde_json::Value::String(raw.to_string())),
        "min_confidence" => raw
            .parse::<f64>()
            .map(serde_json::Value::from)
            .map_err(|_| CliError::usage("min_confidence wants a number in [0, 1]")),
        "max_auto_per_hour" => raw
            .parse::<u32>()
            .map(serde_json::Value::from)
            .map_err(|_| CliError::usage("max_auto_per_hour wants a whole number")),
        "kinds" => Ok(serde_json::Value::Array(
            raw.split(',')
                .map(str::to_string)
                .map(serde_json::Value::String)
                .collect(),
        )),
        other => Err(CliError::usage(format!(
            "`{other}` is not a policy field ({})",
            POLICY_FIELDS.join(", ")
        ))),
    }
}

/// v0.5 (P4): the note's history — the proposal's story (who proposed,
/// who decided, why) and the versions, with the line diff between them.
fn run_history(cli: &Cli, cell: &Cell, id: &Ulid, diff: bool) -> Result<(), CliError> {
    let hist = cell.history(id)?;
    let all_ops = cell.ops().map_err(CliError::from)?;
    let ops: std::collections::HashMap<String, &engramma_core::cell::ops::Op> =
        all_ops.iter().map(|o| (o.op_id.to_string(), o)).collect();
    // the queue row, when this note ever was a proposal
    let proposal = cell
        .proposals(&engramma_core::cell::proposals::ProposalsFilter::default())
        .map_err(CliError::from)?
        .into_iter()
        .find(|r| r.id == *id);

    if cli.json {
        let arr: Vec<serde_json::Value> = hist
            .iter()
            .map(|v| {
                let mut entry = serde_json::json!({
                    "version": v.version,
                    "op_id": v.op_id.to_string(),
                    "note": note_json(&v.note),
                });
                if let Some(op) = ops.get(&v.op_id.to_string()) {
                    entry["op"] = serde_json::json!({
                        "kind": op.kind.as_str(),
                        "actor": op.actor,
                    });
                }
                entry
            })
            .collect();
        let mut out = serde_json::json!({ "id": id.to_string(), "versions": arr });
        if let Some(r) = &proposal {
            out["proposal"] = serde_json::json!({
                "proposer": r.proposer,
                "client": r.client,
                "reason": r.reason,
                "state": r.state.as_str(),
                "proposed_at": r.proposed_at,
                "decided_by": r.decided_by,
                "decided_at": r.decided_at,
            });
        }
        print_json(&out);
        return Ok(());
    }

    if let Some(r) = &proposal {
        println!(
            "proposed by {} at {} — {}",
            r.proposer,
            r.proposed_at,
            r.reason.clone().unwrap_or_else(|| "no reason given".into())
        );
        if let (Some(who), Some(at)) = (&r.decided_by, &r.decided_at) {
            println!("decided by {who} at {at}");
        }
    }
    if diff {
        // each snapshot is the state BEFORE its op: the diff of consecutive
        // snapshots shows what the later op changed, and the last window is
        // the newest snapshot against the CURRENT note
        let current = cell.get(id)?;
        let mut prev: Option<&engramma_core::cell::VersionEntry> = None;
        for (i, v) in hist.iter().enumerate() {
            if let Some(p) = prev {
                let op_line = ops
                    .get(&v.op_id.to_string())
                    .map_or_else(String::new, |op| {
                        format!("  ({}, {})", op.kind.as_str(), op.actor)
                    });
                println!("v{} → v{}{op_line}", p.version, v.version);
                for line in line_diff(&p.note.body, &v.note.body) {
                    println!("  {line}");
                }
            }
            prev = Some(v);
            if i + 1 == hist.len() && v.note.body != current.body {
                println!("v{} → now  (current state)", v.version);
                for line in line_diff(&v.note.body, &current.body) {
                    println!("  {line}");
                }
            }
        }
    } else {
        for v in &hist {
            let op_line = ops
                .get(&v.op_id.to_string())
                .map_or_else(String::new, |op| {
                    format!("  [{}, {}]", op.kind.as_str(), op.actor)
                });
            println!(
                "v{}  {}  {}{op_line}",
                v.version,
                v.note.updated_at,
                v.note.display_title()
            );
        }
    }
    Ok(())
}

/// A tiny line diff (LCS over the lines): `-` removed, `+` added.
fn line_diff(old: &str, new: &str) -> Vec<String> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    // dp[i][j] = LCS length of a[i..], b[j..]
    let mut dp = vec![vec![0_usize; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0_usize, 0_usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(format!("- {}", a[i]));
            i += 1;
        } else {
            out.push(format!("+ {}", b[j]));
            j += 1;
        }
    }
    while i < a.len() {
        out.push(format!("- {}", a[i]));
        i += 1;
    }
    while j < b.len() {
        out.push(format!("+ {}", b[j]));
        j += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// v0.6: devices, sync, mailbox
// ---------------------------------------------------------------------------

// v0.7.1: the rows of `devices list`, `sync status`, `policy show` and
// `model list` are typed (`DeviceOut`, `SyncOut`, `PolicyDoc`, `ModelOut`),
// and the API answers the same structs: the terminal and the app cannot
// drift. The bytes the four commands printed are kept — a test holds each
// against the output of the day before the structs came.

/// v0.7.1: one device of the root's list, as `devices list --json` prints
/// it — the name, the short id of the device, the short id of its
/// transport. The API's devices route answers the same rows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct DeviceOut {
    /// The name its owner chose.
    pub name: String,
    /// The first eight characters of the device's id.
    pub device: String,
    /// The first eight characters of the id of its transport.
    pub transport: String,
}

/// v0.7.1: the devices of a root as `devices list --json` prints them.
/// The API's devices route answers the same rows.
///
/// # Errors
///
/// [`CliError::internal`] when the list cannot be read.
pub(crate) fn device_rows(root: &Path) -> Result<Vec<DeviceOut>, CliError> {
    use engramma_sync::registry::DeviceRegistry;
    let registry = DeviceRegistry::open(root).map_err(|e| CliError::internal(e.to_string()))?;
    let members = registry
        .live_members()
        .map_err(|e| CliError::internal(e.to_string()))?;
    Ok(members
        .iter()
        .map(|m| DeviceOut {
            name: m.name.clone(),
            device: short_id(&m.device),
            transport: short_id(&m.transport),
        })
        .collect())
}

/// v0.7.1: one shared cell as `sync status --json` prints it — the head,
/// the stable frontier, what is pending, the epoch, and what still holds
/// (the events that cannot leave, the objects that wait). The API's
/// devices route answers the same row for the cell it serves.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct SyncOut {
    /// The cell's name.
    pub cell: String,
    /// The last operation the cell holds: its sequence number.
    pub head: i64,
    /// The deepest operation every live device has confirmed holding.
    pub frontier: i64,
    /// The operations past the frontier, still to reach every device;
    /// never below zero.
    pub pending: i64,
    /// The newest key this device holds for the cell.
    pub epoch: u64,
    /// The events of this cell the root still holds, until a pass sends them.
    pub unsent: usize,
    /// The objects of this cell waiting for an operation not arrived yet.
    pub waiting: usize,
}

/// v0.7.1: the row of one shared cell, as `sync status --json` prints
/// it — the head, the stable frontier, what is pending, the epoch, and
/// what still holds (the events that cannot leave, the objects that wait).
/// The API's devices route answers the same row for the cell it serves. A
/// cell whose name cannot be read is named by nothing, as the command
/// always printed it.
pub(crate) fn sync_cell_row(
    root: &Path,
    shared: &engramma_sync::sharedcell::SharedCell,
    unsent: &[engramma_sync::sharedcell::UnsentEvent],
    waiting: &[(String, engramma_core::Waiting)],
) -> SyncOut {
    use engramma_sync::protocol::SyncedCell as _;
    let head = shared.head_seq();
    let frontier = shared.cell().stable_frontier().unwrap_or(0);
    let epoch = shared.current_epoch().unwrap_or(0);
    let name = engramma_sync::serve::cell_name(root, shared.sync_id()).unwrap_or_default();
    SyncOut {
        cell: name.clone(),
        head,
        frontier,
        pending: (head - frontier).max(0),
        epoch,
        unsent: unsent.iter().filter(|(cell, ..)| *cell == name).count(),
        waiting: waiting.iter().filter(|(cell, ..)| *cell == name).count(),
    }
}

/// v0.7.1: one embedding model as `model list --json` prints it. The
/// API's models route answers the same rows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, utoipa::ToSchema)]
pub(crate) struct ModelOut {
    /// The short name of the model.
    pub id: String,
    /// The full identifier every vector is stamped with: `<id>@<revision>`.
    pub model_id: String,
    /// The dimension of its vectors.
    pub dim: usize,
    /// The longest text it reads, in tokens.
    pub max_tokens: usize,
    /// The size of its files, in bytes.
    pub bytes: u64,
    /// Whether every file is on this computer.
    pub downloaded: bool,
    /// The state the cell gives the model, as `model list` spells it;
    /// `null` when the cell knows nothing of it.
    pub state: Option<String>,
}

/// v0.7.1: the rows of `model list` — the builtin models and the folders
/// of the model root that carry a manifest, each with the state the cell
/// gives it — and, apart, what is wrong with a folder that cannot be
/// read, one sentence each (`engramma: <name>: <why>`): the CLI prints
/// them on stderr, the API carries them in its answer. A read says its
/// problems; it does not print.
pub(crate) fn model_rows(
    model_root: &Path,
    states: &[engramma_core::ModelRow],
) -> (Vec<ModelOut>, Vec<String>) {
    // builtin specs + user folders, with the cell's state when known
    let mut specs = engramma_embed::spec::ModelSpec::builtin_models();
    let mut problems = Vec::new();
    // user folders (e.g. EmbeddingGemma, licence Gemma: never bundled)
    if let Ok(entries) = std::fs::read_dir(model_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if specs.iter().any(|s| s.id == name) {
                continue;
            }
            let dir = entry.path();
            let candidates = [
                dir.join("manifest.json"),
                dir.join(
                    std::fs::read_dir(&dir)
                        .ok()
                        .and_then(|mut it| {
                            it.next()
                                .and_then(|e| e.ok())
                                .map(|e| e.path().join("manifest.json"))
                        })
                        .unwrap_or_else(|| dir.join("manifest.json")),
                ),
            ];
            if candidates.iter().any(|p| p.is_file()) {
                match engramma_embed::spec::resolve(model_root, &name) {
                    Ok((spec, _)) => specs.push(spec),
                    Err(e) => problems.push(format!("engramma: {name}: {e}")),
                }
            }
        }
    }
    let rows = specs
        .iter()
        .map(|spec| {
            let present = spec
                .files
                .iter()
                .all(|f| spec.file_path(model_root, f).is_file());
            let state = states
                .iter()
                .find(|m| m.model == spec.model_id())
                .map(|m| m.state.as_str().to_string());
            ModelOut {
                id: spec.id.clone(),
                model_id: spec.model_id(),
                dim: spec.dim,
                max_tokens: spec.max_tokens,
                bytes: spec.files.iter().map(|f| f.bytes).sum::<u64>(),
                downloaded: present,
                state,
            }
        })
        .collect();
    (rows, problems)
}

fn devices_run(cli: &Cli, action: &DevicesAction) -> Result<(), CliError> {
    use engramma_sync::device::DeviceKey;
    use engramma_sync::registry::DeviceRegistry;
    let r = root(cli);
    match action {
        DevicesAction::Init => {
            let dk =
                DeviceKey::load_or_create(&r).map_err(|e| CliError::internal(e.to_string()))?;
            let reg = DeviceRegistry::open(&r).map_err(|e| CliError::internal(e.to_string()))?;
            let n = reg
                .live_members()
                .map_err(|e| CliError::internal(e.to_string()))?
                .len();
            if n == 0 {
                reg.create_first(&dk, "laptop")
                    .map_err(|e| CliError::internal(e.to_string()))?;
            }
            if cli.json {
                print_json(&serde_json::json!({ "device": short_id(&dk.device_id()) }));
            } else {
                println!(
                    "device {} (list: {} live)",
                    short_id(&dk.device_id()),
                    n.max(1)
                );
            }
            Ok(())
        }
        DevicesAction::Invite { name, relay } => {
            synccli::devices_invite(&r, cli.json, relay_flag(relay), name.clone())
        }
        DevicesAction::Code { name, relay } => {
            synccli::devices_code(&r, cli.json, relay_flag(relay), name.clone())
        }
        DevicesAction::Join {
            ticket_or_code,
            name,
            relay,
        } => synccli::devices_join(&r, cli.json, ticket_or_code, name, relay_flag(relay)),
        DevicesAction::List => {
            // v0.7.1: the same rows the app's devices route answers
            let rows = device_rows(&r)?;
            if cli.json {
                print_json(&serde_json::json!({ "devices": rows }));
            } else {
                for row in &rows {
                    println!("{}  {}  {}", row.name, row.device, row.transport);
                }
            }
            Ok(())
        }
        DevicesAction::Remove { name } => synccli::devices_remove_cmd(&r, cli.json, name),
        DevicesAction::Log => {
            let reg = DeviceRegistry::open(&r).map_err(|e| CliError::internal(e.to_string()))?;
            let rows = reg.rows_json();
            if cli.json {
                print_json(&serde_json::json!({ "ops": rows }));
            } else {
                for row in rows {
                    println!(
                        "{}  {}  {}",
                        row["hlc"].as_str().unwrap_or(""),
                        row["kind"].as_str().unwrap_or(""),
                        row["payload"]["name"].as_str().unwrap_or("")
                    );
                }
            }
            Ok(())
        }
    }
}

fn short_id(hex: &str) -> String {
    hex.chars().take(8).collect()
}

fn sync_run(cli: &Cli, action: &SyncAction) -> Result<(), CliError> {
    let r = root(cli);
    match action {
        SyncAction::Share { cell } => {
            let path = cell_path(cli, cell)?;
            synccli::sync_share_cmd(&r, cli.json, cell, &path)
        }
        SyncAction::Unshare { cell } => synccli::sync_unshare_cmd(&r, cli.json, cell),
        SyncAction::Run { relay } => synccli::sync_run_cmd(&r, cli.json, relay_flag(relay)),
        SyncAction::Serve { relay } => synccli::sync_serve_cmd(&r, cli.json, relay_flag(relay)),
        SyncAction::Status => {
            let cells = engramma_sync::sharedcell::SharedCell::all_of(&r)
                .map_err(|e| CliError::internal(e.to_string()))?;
            if cells.is_empty() {
                if cli.json {
                    print_json(&serde_json::json!({ "cells": [] }));
                } else {
                    println!("no cell is shared from here");
                }
                return Ok(());
            }
            let reg = engramma_sync::registry::DeviceRegistry::open(&r)
                .map_err(|e| CliError::internal(e.to_string()))?;
            let devices = reg
                .live_members()
                .map_err(|e| CliError::internal(e.to_string()))?
                .len();
            // R4: the operations that still cannot leave (each an event,
            // no note text)
            let unsent = engramma_sync::sharedcell::unsent_events(&r)
                .map_err(|e| CliError::internal(e.to_string()))?;
            // v0.6.22: the objects that WAIT in each cell — an operation
            // arrived that leans on what another device has not sent yet
            // (a patch before its put, a restore before its version). It
            // applies when that lands; until then it is counted here, so
            // a wait is never mute
            let waiting: Vec<(String, engramma_core::Waiting)> = cells
                .iter()
                .flat_map(|c| {
                    let name = engramma_sync::serve::cell_name(&r, c.sync_id()).unwrap_or_default();
                    c.cell()
                        .waiting()
                        .unwrap_or_default()
                        .into_iter()
                        .map(move |w| (name.clone(), w))
                })
                .collect();
            if cli.json {
                // v0.7.1: each row is the app's too (`sync_cell_row`)
                let rows: Vec<SyncOut> = cells
                    .iter()
                    .map(|c| sync_cell_row(&r, c, &unsent, &waiting))
                    .collect();
                let mut v = serde_json::json!({ "devices": devices, "cells": rows });
                if !waiting.is_empty() {
                    v["waiting_objects"] = serde_json::json!(
                        waiting
                            .iter()
                            .map(|(cell, w)| serde_json::json!({
                                "cell": cell, "object": w.object, "since_op": w.since_op,
                            }))
                            .collect::<Vec<_>>()
                    );
                }
                if !unsent.is_empty() {
                    v["unsent_events"] = serde_json::json!(
                        unsent
                            .iter()
                            .map(|(cell, at, op_id, kind, reason)| serde_json::json!({
                                "cell": cell, "at": at, "op": op_id,
                                "kind": kind, "why": reason,
                            }))
                            .collect::<Vec<_>>()
                    );
                }
                print_json(&v);
            } else {
                println!("devices {devices}");
                for c in &cells {
                    let head = engramma_sync::protocol::SyncedCell::head_seq(c);
                    let frontier = c.cell().stable_frontier().unwrap_or(0);
                    let epoch = c.current_epoch().unwrap_or(0);
                    let name = engramma_sync::serve::cell_name(&r, c.sync_id()).unwrap_or_default();
                    println!(
                        "cell \"{name}\": head {head}, stable frontier {frontier}, \
                         pending {}, epoch {epoch}",
                        (head - frontier).max(0)
                    );
                    let here: Vec<&str> = waiting
                        .iter()
                        .filter(|(cell, ..)| *cell == name)
                        .map(|(_, w)| w.object.as_str())
                        .collect();
                    if !here.is_empty() {
                        let mut shown: Vec<&str> = here.iter().take(5).copied().collect();
                        if here.len() > shown.len() {
                            shown.push("…");
                        }
                        println!(
                            "  waiting {} for operations that have not arrived yet: {}",
                            here.len(),
                            shown.join(", ")
                        );
                    }
                }
            }
            Ok(())
        }
        SyncAction::Conflicts => {
            let cells = engramma_sync::sharedcell::SharedCell::all_of(&r)
                .map_err(|e| CliError::internal(e.to_string()))?;
            if cli.json {
                let rows: Vec<serde_json::Value> = cells
                    .iter()
                    .map(|c| {
                        let copies = c
                            .cell()
                            .debug_column(
                                "SELECT copy_id || ' ← ' || original_id \
                                 FROM conflict_copies ORDER BY copy_id",
                            )
                            .unwrap_or_default();
                        serde_json::json!({
                            "cell": engramma_sync::serve::cell_name(
                                &r, c.sync_id()).unwrap_or_default(),
                            "conflicts": copies,
                        })
                    })
                    .collect();
                print_json(&serde_json::json!({ "cells": rows }));
            } else {
                let mut any = false;
                for c in &cells {
                    let copies = c
                        .cell()
                        .debug_column(
                            "SELECT copy_id || ' ← ' || original_id \
                             FROM conflict_copies ORDER BY copy_id",
                        )
                        .unwrap_or_default();
                    for row in copies {
                        any = true;
                        println!("{row}");
                    }
                }
                if !any {
                    println!("no conflict copies");
                }
            }
            Ok(())
        }
    }
}

fn mailbox_run(cli: &Cli, action: &MailboxAction) -> Result<(), CliError> {
    let r = root(cli);
    match action {
        MailboxAction::Serve { root: dir, relay } => {
            synccli::mailbox_serve_cmd(cli.json, dir, relay_flag(relay))
        }
        MailboxAction::Add { ticket } => synccli::mailbox_add_cmd(&r, cli.json, ticket),
        MailboxAction::Remove => synccli::mailbox_remove_cmd(&r, cli.json),
        MailboxAction::Status => synccli::mailbox_status_cmd(&r, cli.json),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engramma_core::search::{CosNorm, Fusion};

    #[test]
    fn graph_env_parsing() {
        use engramma_core::search::{GraphPolicy, GraphSeeding};
        let fixed = parse_graph_env("fixed:0,35").unwrap(/* test-only */);
        assert_eq!(fixed.policy, GraphPolicy::Fixed);
        assert!((fixed.weight - 0.35).abs() < 1e-12);
        assert_eq!(fixed.seeding, GraphSeeding::Fused);
        let ad = parse_graph_env("adaptive:0.5,0.1,0.05").unwrap(/* test-only */);
        assert_eq!(
            ad.policy,
            GraphPolicy::Adaptive {
                w_max: 0.5,
                u_min: 0.1
            }
        );
        assert!(matches!(
            ad.seeding,
            GraphSeeding::Question {
                seed_passage_weight: 0.05
            }
        ));
        // a comma decimal inside the numbers would eat a field: refused
        assert!(parse_graph_env("adaptive:0,5,0.1").is_err());
        assert!(parse_graph_env("bogus").is_err());
    }

    #[test]
    fn fusion_parsing_covers_norms_and_comma_decimals() {
        assert!(matches!(parse_fusion("rrf"), Ok(Fusion::Rrf { k: 60 })));
        assert_eq!(
            parse_fusion("convex-0,7").ok(),
            Some(Fusion::Convex {
                alpha: 0.7,
                cos_norm: CosNorm::Candidates
            })
        );
        assert_eq!(
            parse_fusion("convex-mm-0.5").ok(),
            Some(Fusion::Convex {
                alpha: 0.5,
                cos_norm: CosNorm::Candidates
            })
        );
        assert_eq!(
            parse_fusion("convex-th-0.3").ok(),
            Some(Fusion::Convex {
                alpha: 0.3,
                cos_norm: CosNorm::Theoretical
            })
        );
        assert!(parse_fusion("convex-0.9").is_err());
        assert!(parse_fusion("bm25").is_err());
    }

    /// v0.7.1: the rows of `devices list`, `sync status`, `policy show`
    /// and `model list` are structs now — the API answers the same — and
    /// they print what the hand-written JSON printed: the same keys, in
    /// the same order, byte for byte. The literals are what the four
    /// commands printed the day before the structs came.
    #[test]
    fn the_typed_rows_print_the_json_they_always_did() {
        /// What `print_json` writes: the value, pretty, and the line's end.
        fn printed(value: &impl serde::Serialize) -> String {
            format!(
                "{}\n",
                serde_json::to_string_pretty(value).unwrap(/* test-only */)
            )
        }
        let device = DeviceOut {
            name: "laptop".into(),
            device: "0d0158be".into(),
            transport: "936aa2f2".into(),
        };
        assert_eq!(
            printed(&serde_json::json!({ "devices": [device] })),
            "{\n  \"devices\": [\n    {\n      \"name\": \"laptop\",\n      \"device\": \"0d0158be\",\n      \
             \"transport\": \"936aa2f2\"\n    }\n  ]\n}\n",
            "`devices list --json`"
        );
        let sync = SyncOut {
            cell: "default".into(),
            head: 2,
            frontier: 0,
            pending: 2,
            epoch: 0,
            unsent: 0,
            waiting: 0,
        };
        assert_eq!(
            printed(&serde_json::json!({ "devices": 1, "cells": [sync] })),
            "{\n  \"devices\": 1,\n  \"cells\": [\n    {\n      \"cell\": \"default\",\n      \"head\": 2,\n      \
             \"frontier\": 0,\n      \"pending\": 2,\n      \"epoch\": 0,\n      \"unsent\": 0,\n      \
             \"waiting\": 0\n    }\n  ]\n}\n",
            "`sync status --json`"
        );
        let policy = policy_json(&engramma_core::cell::policy::Policy::default());
        assert_eq!(
            printed(&serde_json::json!({ "cell": "default", "set": false, "policy": policy })),
            "{\n  \"cell\": \"default\",\n  \"set\": false,\n  \"policy\": {\n    \"write\": \"off\",\n    \
             \"reviewer\": null,\n    \"min_confidence\": 0.8,\n    \"kinds\": [],\n    \
             \"allow_supersede\": \"none\",\n    \"max_auto_per_hour\": 20\n  }\n}\n",
            "`policy show --json`"
        );
        let model = ModelOut {
            id: "granite-embedding-97m-multilingual-r2".into(),
            model_id: "granite-embedding-97m-multilingual-r2@835ad140".into(),
            dim: 384,
            max_tokens: 512,
            bytes: 420_640_101,
            downloaded: false,
            state: None,
        };
        assert_eq!(
            printed(&serde_json::json!({ "model_root": "/models", "models": [model] })),
            "{\n  \"model_root\": \"/models\",\n  \"models\": [\n    {\n      \
             \"id\": \"granite-embedding-97m-multilingual-r2\",\n      \"model_id\": \
             \"granite-embedding-97m-multilingual-r2@835ad140\",\n      \"dim\": 384,\n      \
             \"max_tokens\": 512,\n      \"bytes\": 420640101,\n      \"downloaded\": false,\n      \
             \"state\": null\n    }\n  ]\n}\n",
            "`model list --json`"
        );
    }

    /// A field of the policy is absent or `null` as the document holds
    /// it, and the two are not one: the engine's reading prints the
    /// reviewer as `null` when there is none, a document written a field
    /// at a time prints only the fields it holds — and both read back as
    /// they were written.
    #[test]
    fn a_policy_field_is_absent_or_null_as_the_document_holds_it() {
        use engramma_core::cell::policy::Policy;
        let doc: PolicyDoc = serde_json::from_value(serde_json::json!({
            "write": "propose", "reviewer": null, "min_confidence": 0.9,
            "kinds": ["fact"], "allow_supersede": "any", "max_auto_per_hour": 5,
        }))
        .unwrap(/* test-only */);
        assert_eq!(doc.write, Some(Some(WriteOut::Propose)));
        assert_eq!(
            doc.reviewer,
            Some(None),
            "`null` is held, and is not absent"
        );
        assert_eq!(doc.min_confidence, Some(Some(0.9)));
        assert_eq!(doc.kinds, Some(Some(vec!["fact".to_string()])));
        assert_eq!(doc.allow_supersede, Some(Some(AllowSupersedeOut::Any)));
        assert_eq!(doc.max_auto_per_hour, Some(Some(5)));

        // written back as read, in the order of the fields — whatever
        // order the document held them in
        let written = serde_json::to_value(&doc).unwrap(/* test-only */);
        let order: Vec<&str> = written
            .as_object()
            .unwrap(/* test-only */)
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(order, POLICY_FIELDS.to_vec(), "{written}");
        let stored: PolicyDoc = serde_json::from_value(serde_json::json!({
            "kinds": ["fact"], "write": "auto", "reviewer": "bravo",
        }))
        .unwrap(/* test-only */);
        assert_eq!(
            serde_json::to_value(&stored).unwrap(/* test-only */),
            serde_json::json!({ "write": "auto", "reviewer": "bravo", "kinds": ["fact"] })
        );
        // a document that holds no reviewer prints none: nothing held is
        // nothing written
        assert_eq!(
            serde_json::to_value(PolicyDoc::default()).unwrap(/* test-only */),
            serde_json::json!({})
        );

        // the engine's reading: all six, and no reviewer as `null`
        let read = policy_json(&Policy::default());
        assert_eq!(read.reviewer, Some(None));
        assert_eq!(read.write, Some(Some(WriteOut::Off)));
        assert_eq!(
            serde_json::to_value(&read).unwrap(/* test-only */),
            serde_json::json!({
                "write": "off", "reviewer": null, "min_confidence": 0.8, "kinds": [],
                "allow_supersede": "none", "max_auto_per_hour": 20,
            })
        );

        // what is not the engine's spelling does not read back — and the
        // engine refuses it before it is ever stored
        assert!(
            serde_json::from_value::<PolicyDoc>(serde_json::json!({ "write": "maybe" })).is_err(),
            "a word that is no policy"
        );
        assert!(policy_doc(&serde_json::json!("off")).is_err(), "no object");
    }

    /// `embed_with` brings a model left in `building` (downloaded and
    /// selected, never embedded) to `Ready` — what `setup` runs after
    /// selecting the model, so the search by meaning works without a
    /// separate `engramma embed`.
    #[test]
    fn embed_with_brings_a_building_model_to_ready() {
        struct Fake;
        impl engramma_core::embed::Embedder for Fake {
            fn model_id(&self) -> &str {
                "fake@1"
            }
            fn dim(&self) -> usize {
                8
            }
            fn max_tokens(&self) -> usize {
                8_192
            }
            fn embed(
                &self,
                texts: &[&str],
                _k: engramma_core::TextKind,
            ) -> Result<Vec<Vec<f32>>, engramma_core::EmbedError> {
                Ok(texts.iter().map(|_| vec![0.25_f32; 8]).collect())
            }
        }
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .unwrap(/* test-only */);
        let cell = Cell::create_unjudged(&dir.path().join("c.sqlite"), "default", "t").unwrap(/* test-only */);
        let now = At(time::OffsetDateTime::now_utc());
        let note = build_note(
            engramma_core::id::new_ulid().unwrap(/* test-only */),
            now,
            "a note".into(),
            NoteType::Fact,
            None,
            Vec::new(),
            None,
            None,
            "t",
            Confidence::Stated,
        );
        cell.put_note(&note, "t").unwrap(/* test-only */);
        cell.add_model("fake@1", 8).unwrap(/* test-only */);
        let (done, promoted) =
            embed_with(&cell, &Fake, false, &mut |_, _| {}).unwrap(/* test-only */);
        assert_eq!(done, 1);
        assert_eq!(promoted.as_deref(), Some("fake@1"));
        let models = cell.models().unwrap(/* test-only */);
        assert_eq!(models[0].state, engramma_core::ModelState::Ready);
    }
}
