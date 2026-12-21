// SPDX-License-Identifier: Apache-2.0

//! v0.7.0: attori e concessioni (DESIGN § 8.7). **Chi** può fare che cosa su
//! quale cella — lo strumento collegato, l'agente dell'host, la persona. Il
//! **come** si decidono le proposte resta quello della v0.5 (`set_policy`,
//! § 8.5): qui si aggiunge il chi, non si sostituisce il come.
//!
//! Le concessioni sono un **insieme di atti firmati**, non un documento:
//! `collega` (lo strumento e la sua etichetta), `concedi`, `restringi`,
//! `revoca`, e i due della coda — `richiedi` e `nega` — che non toccano lo
//! stato. Lo stato è **funzione dell'insieme**, uguale su ogni copia
//! qualunque sia l'ordine d'arrivo: ogni concessione W è in vigore
//! esattamente su `[W.hlc, min(W.scadenza, taglio(W)))`, dove `taglio(W)`
//! è l'HLC più basso fra le restrizioni della stessa chiave che W **non ha
//! visto** (`seen`). Una restrizione vista precede W per causalità e non
//! taglia: W è una ri-concessione deliberata (il rinnovo dopo una revoca).
//! Una restrizione non vista con HLC sotto W taglia da prima della nascita:
//! W non è mai in vigore. È così che **restringere vince** sui concorrenti.
//!
//! Cedar (`cedar-policy` 4.15) è il **linguaggio di valutazione**: l'insieme
//! genera, in modo deterministico, un `PolicySet` che lo schema valida a
//! ogni versione; le tre regole fisse stanno nel codice (il giudice risponde
//! prima di Cedar), nello schema (una politica che dà `gestisci` a un agente
//! non passa) e al cancello degli atti (l'atto che le contraddice non entra).

pub mod registry;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

use cedar_policy::{
    Authorizer, Context, Decision, Entities, Entity, EntityUid, PolicySet, Request, Schema,
};
use serde::{Deserialize, Serialize};

use crate::cell::conflicts::{ActorClass, classify_actor};
use crate::cell::ops::OpKind;

/// The schema every generated set is validated against (`spec/concessioni/`).
pub const SCHEMA: &str = include_str!("../../../../spec/concessioni/schema.cedar-schema");

/// The six actions of the v0.7.0, in the fixed order the canonical text uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Leggi,
    Proponi,
    Scrivi,
    Cancella,
    Condividi,
    Gestisci,
    Aggiungi,
    Aggiorna,
    Importapdf,
    Leggiuna,
    Cestina,
    Creacella,
    Importadocumenti,
}

impl Action {
    /// Every action, in the canonical order.
    pub const ALL: [Action; 13] = [
        Action::Leggi,
        Action::Proponi,
        Action::Scrivi,
        Action::Cancella,
        Action::Condividi,
        Action::Gestisci,
        Action::Aggiungi,
        Action::Aggiorna,
        Action::Importapdf,
        Action::Leggiuna,
        Action::Cestina,
        Action::Creacella,
        Action::Importadocumenti,
    ];

    /// The wire name (the words of the user).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Action::Leggi => "leggi",
            Action::Proponi => "proponi",
            Action::Scrivi => "scrivi",
            Action::Cancella => "cancella",
            Action::Condividi => "condividi",
            Action::Gestisci => "gestisci",
            Action::Aggiungi => "aggiungi",
            Action::Aggiorna => "aggiorna",
            Action::Importapdf => "importapdf",
            Action::Leggiuna => "leggiuna",
            Action::Cestina => "cestina",
            Action::Creacella => "creacella",
            Action::Importadocumenti => "importadocumenti",
        }
    }

    /// The action of index `i` in [`Action::ALL`].
    #[must_use]
    pub fn from_index(i: usize) -> Action {
        Self::ALL[i]
    }

    /// The bit of the action in a tract's mask.
    #[must_use]
    pub fn bit(self) -> u64 {
        1 << (self as u8)
    }

    /// The name the SURFACES speak (English, as every surface); the acts
    /// and the audit text keep the user's words.
    #[must_use]
    pub fn english(self) -> &'static str {
        match self {
            Action::Leggi => "read",
            Action::Proponi => "propose",
            Action::Scrivi => "write",
            Action::Cancella => "delete",
            Action::Condividi => "share",
            Action::Gestisci => "manage",
            Action::Aggiungi => "add",
            Action::Aggiorna => "update",
            Action::Importapdf => "importpdf",
            Action::Leggiuna => "readonce",
            Action::Cestina => "trash",
            Action::Creacella => "createcell",
            Action::Importadocumenti => "importdocs",
        }
    }

    /// Parse the wire name, in either language.
    #[must_use]
    pub fn parse(s: &str) -> Option<Action> {
        Self::ALL
            .into_iter()
            .find(|a| a.name() == s || a.english() == s)
    }

    /// The actions an agent may ever hold. `condividi` and `gestisci` apply to
    /// the owner alone (the schema says so, and the code says it first).
    #[must_use]
    pub fn an_agent_may_hold(self) -> bool {
        matches!(
            self,
            Action::Leggi
                | Action::Proponi
                | Action::Scrivi
                | Action::Cancella
                | Action::Aggiungi
                | Action::Aggiorna
                | Action::Importapdf
                | Action::Leggiuna
                | Action::Cestina
                | Action::Creacella
                | Action::Importadocumenti
        )
    }
}

/// The action an operation of the log asks for (the DESIGN's table).
#[must_use]
pub fn action_of(kind: OpKind) -> Action {
    match kind {
        OpKind::SetStatus
        | OpKind::Decide
        | OpKind::RevertDecision
        | OpKind::SetPolicy
        | OpKind::Confirm => Action::Gestisci,
        OpKind::Propose => Action::Proponi,
        OpKind::Init
        | OpKind::PutNote
        | OpKind::PatchNote
        | OpKind::Supersede
        | OpKind::Restore
        | OpKind::Link
        | OpKind::Unlink => Action::Scrivi,
        OpKind::DeleteNote | OpKind::Purge => Action::Cancella,
        OpKind::Adopt => Action::Condividi,
    }
}

// ---------------------------------------------------------------------------
// the acts
// ---------------------------------------------------------------------------

/// Every act kind. The first three change the grants; `collega` gives a tool
/// its actor; the last two fill the queue and touch nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActKind {
    Collega,
    Concedi,
    Restringi,
    Revoca,
    Richiedi,
    Nega,
}

impl ActKind {
    /// The wire name.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            ActKind::Collega => "collega",
            ActKind::Concedi => "concedi",
            ActKind::Restringi => "restringi",
            ActKind::Revoca => "revoca",
            ActKind::Richiedi => "richiedi",
            ActKind::Nega => "nega",
        }
    }

    /// Parse the wire name.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "collega" => ActKind::Collega,
            "concedi" => ActKind::Concedi,
            "restringi" => ActKind::Restringi,
            "revoca" => ActKind::Revoca,
            "richiedi" => ActKind::Richiedi,
            "nega" => ActKind::Nega,
            _ => return None,
        })
    }

    /// Whether the act changes what is in force.
    #[must_use]
    pub fn is_a_grant_act(self) -> bool {
        matches!(
            self,
            ActKind::Concedi | ActKind::Restringi | ActKind::Revoca
        )
    }
}

/// What an act says, without its envelope. The tag is the kind; the
/// signature covers the canonical JSON of this body with the envelope
/// ([`registry::content_of`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ActBody {
    /// A tool enters the set: its id (`tool:<chiave pubblica>`), the actor
    /// its operations sign (`mcp:<etichetta>` — the format of the operations
    /// does not change), its label, where it was linked. The private key
    /// never travels: it stays in `grants.db` ([`registry::ToolKey`]).
    Collega {
        tool: String,
        actor: String,
        label: String,
        source: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        oauth_grant: Option<String>,
    },
    /// A concession is born: its id is the act's. `seen` names the acts of
    /// the same key its author had applied; `answers` the request it closes.
    Concedi {
        subject: String,
        cell: Option<String>,
        actions: Vec<Action>,
        until_ms: Option<u64>,
        #[serde(default)]
        seen: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answers: Option<String>,
        #[serde(default)]
        note: String,
    },
    /// The named concession (or every one of the key) loses actions and
    /// brings its expiry near, from the act's HLC. Never widens: the
    /// intersection, the nearest expiry.
    Restringi {
        subject: String,
        cell: Option<String>,
        grant: Option<String>,
        actions: Vec<Action>,
        until_ms: Option<u64>,
        #[serde(default)]
        note: String,
    },
    /// The named concession, or everything the subject holds on the cell
    /// (on every cell when `cell` is `None`), is without effect from the
    /// act's HLC.
    Revoca {
        subject: String,
        cell: Option<String>,
        grant: Option<String>,
        #[serde(default)]
        note: String,
    },
    /// A tool asks: it changes nothing, it fills the queue.
    Richiedi {
        subject: String,
        cell: String,
        actions: Vec<Action>,
        until_ms: Option<u64>,
        #[serde(default)]
        note: String,
    },
    /// A person says no to a request: the queue closes it.
    Nega {
        grant: String,
        #[serde(default)]
        note: String,
    },
}

impl ActBody {
    /// The kind of this body.
    #[must_use]
    pub fn kind(&self) -> ActKind {
        match self {
            ActBody::Collega { .. } => ActKind::Collega,
            ActBody::Concedi { .. } => ActKind::Concedi,
            ActBody::Restringi { .. } => ActKind::Restringi,
            ActBody::Revoca { .. } => ActKind::Revoca,
            ActBody::Richiedi { .. } => ActKind::Richiedi,
            ActBody::Nega { .. } => ActKind::Nega,
        }
    }

    /// The subject the act is about, when it has one.
    #[must_use]
    pub fn subject(&self) -> Option<&str> {
        match self {
            ActBody::Collega { .. } | ActBody::Nega { .. } => None,
            ActBody::Concedi { subject, .. }
            | ActBody::Restringi { subject, .. }
            | ActBody::Revoca { subject, .. }
            | ActBody::Richiedi { subject, .. } => Some(subject),
        }
    }

    /// The cell the act names: `None` means every cell (a request names one).
    #[must_use]
    pub fn cell(&self) -> Option<&str> {
        match self {
            ActBody::Collega { .. } | ActBody::Nega { .. } => None,
            ActBody::Concedi { cell, .. }
            | ActBody::Restringi { cell, .. }
            | ActBody::Revoca { cell, .. } => cell.as_deref(),
            ActBody::Richiedi { cell, .. } => Some(cell),
        }
    }

    /// The note the person (or the tool) left.
    #[must_use]
    pub fn note(&self) -> &str {
        match self {
            ActBody::Collega { .. } => "",
            ActBody::Concedi { note, .. }
            | ActBody::Restringi { note, .. }
            | ActBody::Revoca { note, .. }
            | ActBody::Richiedi { note, .. }
            | ActBody::Nega { note, .. } => note,
        }
    }
}

/// One signed act, as it travels between devices and as the registry holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Act {
    /// The act's id: a concession's id is its `concedi`'s.
    pub id: String,
    /// The registry's own HLC.
    pub hlc: crate::hlc::Hlc,
    /// What it says.
    pub body: ActBody,
    /// The device that signed it (its id is its signing public key, hex).
    pub by: String,
    /// The Ed25519 signature over the canonical content, base64url.
    pub sig: String,
}

impl Act {
    /// The instant of the act: the physical part of its HLC, in ms.
    #[must_use]
    pub fn ms(&self) -> u64 {
        self.hlc.physical_ms
    }
}

// ---------------------------------------------------------------------------
// the forms of a subject, an actor, a cell
// ---------------------------------------------------------------------------

/// The prefix of a tool's id and actor: `tool:<chiave pubblica in esadecimale>`.
pub const TOOL_PREFIX: &str = "tool:";
/// The prefix of the actor a linked tool signs with: `mcp:<etichetta>`.
pub const MCP_PREFIX: &str = "mcp:";
/// Every host actor at once: the basic concession of «personale libero».
pub const HOST_ALL: &str = "host:*";
/// The prefixes the ENGINE signs with, never a surface: `engramma:repair`
/// and `reviewer:<x>`.
pub const RESERVED_PREFIXES: [&str; 2] = ["engramma:", "reviewer:"];

/// Is this a tool id? `tool:` and 64 lowercase hex digits.
#[must_use]
pub fn is_tool_id(s: &str) -> bool {
    match s.strip_prefix(TOOL_PREFIX) {
        Some(hex) => {
            hex.len() == 64
                && hex
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        }
        None => false,
    }
}

/// Is this a cell name? The surfaces' rule: lowercase letters, digits,
/// `-` and `_`, never a leading `-`.
#[must_use]
pub fn is_cell_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('-')
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Is this a label (a tool's, as the CLI's `oauth approve` accepts it)?
#[must_use]
pub fn is_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Is the actor one the ENGINE signs with? A surface that declares it is
/// refused as a usage error — never `NOT_GRANTED`.
#[must_use]
pub fn is_reserved_actor(actor: &str) -> bool {
    RESERVED_PREFIXES.iter().any(|p| actor.starts_with(p))
}

/// The form of a subject, as the acts and the Cedar text know it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Subject {
    /// A tool, by its id.
    Tool(String),
    /// Every host actor.
    HostAll,
    /// One host actor, by its label.
    Host(String),
}

impl Subject {
    /// Parse a subject; `None` when it is not a form the set knows.
    #[must_use]
    pub fn parse(s: &str) -> Option<Subject> {
        if s == HOST_ALL {
            Some(Subject::HostAll)
        } else if is_tool_id(s) {
            Some(Subject::Tool(
                s.strip_prefix(TOOL_PREFIX).unwrap_or("").to_string(),
            ))
        } else if is_host_label(s) {
            Some(Subject::Host(s.to_string()))
        } else {
            None
        }
    }

    /// The wire form.
    #[must_use]
    pub fn wire(&self) -> String {
        match self {
            Subject::Tool(id) => format!("{TOOL_PREFIX}{id}"),
            Subject::HostAll => HOST_ALL.to_string(),
            Subject::Host(label) => label.clone(),
        }
    }
}

/// A host actor's label: of class agent, not a tool, not a tool's alias
/// (a tool is conceded by its id, never by its label), not the engine's.
#[must_use]
pub fn is_host_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && !s.starts_with(TOOL_PREFIX)
        && !s.starts_with(MCP_PREFIX)
        && !is_reserved_actor(s)
        && s != HOST_ALL
        && classify_actor(s) == ActorClass::Agent
        && !s.chars().any(char::is_control)
}

/// Whether an act is valid IN ITSELF, whatever the set holds: the gate every
/// act passes at the append and again at the arrival. The rules the set
/// decides (a `restringi` that would widen) are checked where the set is
/// known — [`Set::check_against`] — and, in the derivation, hold anyway.
///
/// # Errors
/// [`GrantsError::Refused`] with the words a person reads.
pub fn check_in_itself(body: &ActBody) -> Result<(), GrantsError> {
    let refused = |what: &str| GrantsError::Refused(what.to_string());
    let subject_ok = |s: &str| {
        Subject::parse(s).ok_or_else(|| {
            refused(&format!(
                "`{s}` is not a subject: a tool is `tool:<chiave pubblica>`, the host actors are \
                 `host:*` or their label"
            ))
        })
    };
    let actions_ok = |actions: &[Action], empty: bool| {
        if actions.is_empty() {
            return if empty {
                Ok(())
            } else {
                Err(refused("an act needs at least one action"))
            };
        }
        for a in actions {
            if !a.an_agent_may_hold() {
                return Err(refused(&format!(
                    "an agent never holds `{}`: the owner has it by rule, and no act gives it",
                    a.english()
                )));
            }
        }
        Ok(())
    };
    let until_ok = |until: &Option<u64>| {
        if until.is_some_and(|u| u == 0) {
            Err(refused("an expiry is a instant after the epoch, or none"))
        } else {
            Ok(())
        }
    };
    let cell_ok = |cell: &Option<String>| {
        if let Some(c) = cell
            && !is_cell_name(c)
        {
            return Err(refused(&format!("`{c}` is not a cell name")));
        }
        Ok(())
    };
    match body {
        ActBody::Collega {
            tool,
            actor,
            label,
            source,
            ..
        } => {
            if !is_tool_id(tool) {
                return Err(refused(
                    "a tool's id is its public key: `tool:<64 hex digits>`",
                ));
            }
            let Some(label_part) = actor.strip_prefix(MCP_PREFIX) else {
                return Err(refused("a linked tool signs as `mcp:<etichetta>`"));
            };
            if !is_label(label_part) {
                return Err(refused(&format!(
                    "`{label_part}` is not a label (lowercase letters, digits and `-`, 1–32)"
                )));
            }
            if label.trim().is_empty() || label.chars().any(char::is_control) || label.len() > 64 {
                return Err(refused(
                    "a tool needs a name to show (at most 64 characters)",
                ));
            }
            if !matches!(source.as_str(), "stdio" | "oauth" | "manual") {
                return Err(refused(
                    "a tool is linked from `stdio`, `oauth` or `manual`",
                ));
            }
            Ok(())
        }
        ActBody::Concedi {
            subject,
            cell,
            actions,
            until_ms,
            answers,
            ..
        } => {
            subject_ok(subject)?;
            cell_ok(cell)?;
            actions_ok(actions, false)?;
            if cell.is_none()
                && actions
                    .iter()
                    .any(|a| matches!(a, Action::Creacella | Action::Leggiuna))
            {
                return Err(refused(
                    "createcell and readonce require an exact cell name",
                ));
            }
            until_ok(until_ms)?;
            if answers
                .as_deref()
                .is_some_and(|a| ulid::Ulid::from_string(a).is_err())
            {
                return Err(refused("`answers` names a request by its id"));
            }
            Ok(())
        }
        ActBody::Restringi {
            subject,
            cell,
            grant,
            actions,
            until_ms,
            ..
        } => {
            subject_ok(subject)?;
            cell_ok(cell)?;
            actions_ok(actions, true)?;
            until_ok(until_ms)?;
            if grant
                .as_deref()
                .is_some_and(|g| ulid::Ulid::from_string(g).is_err())
            {
                return Err(refused("`grant` names a concession by its id"));
            }
            Ok(())
        }
        ActBody::Revoca {
            subject,
            cell,
            grant,
            ..
        } => {
            subject_ok(subject)?;
            cell_ok(cell)?;
            if grant
                .as_deref()
                .is_some_and(|g| ulid::Ulid::from_string(g).is_err())
            {
                return Err(refused("`grant` names a concession by its id"));
            }
            Ok(())
        }
        ActBody::Richiedi {
            subject,
            cell,
            actions,
            until_ms,
            ..
        } => {
            subject_ok(subject)?;
            if !is_cell_name(cell) {
                return Err(refused("a request names one cell"));
            }
            actions_ok(actions, false)?;
            until_ok(until_ms)?;
            Ok(())
        }
        ActBody::Nega { grant, .. } => {
            if ulid::Ulid::from_string(grant).is_err() {
                return Err(refused("`nega` names a request by its id"));
            }
            Ok(())
        }
    }
}

/// What the registry and the judge can fail with.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GrantsError {
    /// The act is not valid: the words say why (a usage error, not a refusal of a write).
    #[error("{0}")]
    Refused(String),
    /// The signature does not verify, or the signer is not a live member.
    #[error("the act does not verify: {0}")]
    BadSignature(String),
    /// The registry's schema is newer than this binary.
    #[error(
        "the grants registry is newer than this binary: schema version {found}, \
         this binary supports up to {supported} — upgrade Engramma first"
    )]
    SchemaTooNew {
        /// Version found.
        found: i64,
        /// Version supported.
        supported: i64,
    },
    /// SQLite or I/O.
    #[error("grants registry: {0}")]
    Db(String),
    /// The judge could not build or evaluate: an error of the engine, never a refusal.
    #[error("the grants judge failed: {0}")]
    Judge(String),
}

// ---------------------------------------------------------------------------
// the derivation: the state is a function of the set
// ---------------------------------------------------------------------------

/// Which cells a tract covers. A concession on every cell that a
/// restriction names one cell of splits: that cell takes the restriction,
/// the others keep what they had.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    /// Every cell.
    All,
    /// Every cell but these.
    AllExcept(std::collections::BTreeSet<String>),
    /// One cell.
    Only(String),
}

impl Scope {
    /// Does the scope cover `cell`?
    #[must_use]
    pub fn covers(&self, cell: &str) -> bool {
        match self {
            Scope::All => true,
            Scope::AllExcept(except) => !except.contains(cell),
            Scope::Only(c) => c == cell,
        }
    }

    /// The scope without `cell`; `None` when nothing is left.
    #[must_use]
    pub fn without(&self, cell: &str) -> Option<Scope> {
        match self {
            Scope::All => Some(Scope::AllExcept(std::collections::BTreeSet::from([
                cell.to_string()
            ]))),
            Scope::AllExcept(except) => {
                let mut except = except.clone();
                except.insert(cell.to_string());
                Some(Scope::AllExcept(except))
            }
            Scope::Only(c) => (c != cell).then(|| self.clone()),
        }
    }
}

/// One tract of a concession: in force on `[start, end)`, on its cells,
/// with its actions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// First instant, inclusive (the `concedi`'s HLC, or a restriction's).
    pub start: u64,
    /// First instant after, exclusive; `None`: for ever.
    pub end: Option<u64>,
    /// The actions in force on the tract, in the canonical order.
    pub actions: Vec<Action>,
    /// The cells the tract covers: every cell for a concession on every
    /// cell, until a restriction names one.
    pub scope: Scope,
}

/// A concession, in the tracts the restrictions cut it into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    /// The `concedi`'s id.
    pub id: String,
    /// Who holds it.
    pub subject: Subject,
    /// `None`: every cell.
    pub cell: Option<String>,
    /// The tracts, by start; empty when the concession is dominated.
    pub segments: Vec<Segment>,
    /// The request it answers, when it does.
    pub answers: Option<String>,
    /// The note of its `concedi`.
    pub note: String,
    /// The expiry the `concedi` chose: a tract that ends there expired;
    /// one that ends elsewhere was cut by a restriction.
    pub until_ms: Option<u64>,
}

impl Grant {
    /// Local profile mode, only on the owner's signed B1.2 grants.
    #[must_use]
    pub fn local_mode(&self) -> Option<&str> {
        self.note.strip_prefix("b12 ")?.split_whitespace().nth(2)
    }

    /// The action whose local use is limited, including legacy B1.2 grants.
    #[must_use]
    pub fn single_action(&self, now: u64) -> Option<Action> {
        let actions = self.actions_at(now, self.cell.as_deref())?;
        if actions.contains(&Action::Leggiuna) {
            return Some(Action::Leggiuna);
        }
        let action = match self.local_mode()? {
            "proposeonce" => Action::Proponi,
            "addonce" | "updateonce" if actions.contains(&Action::Scrivi) => Action::Scrivi,
            "addonce" => Action::Aggiungi,
            "updateonce" => Action::Aggiorna,
            _ => return None,
        };
        actions.contains(&action).then_some(action)
    }

    /// Keep a pending single use bound to its first grant across profile edits.
    #[must_use]
    pub fn use_id(&self) -> &str {
        self.note
            .strip_prefix("b12 ")
            .and_then(|s| s.split_whitespace().nth(3))
            .unwrap_or(&self.id)
    }

    /// The actions in force at `now` on `cell` (the concession's own cell
    /// when it has one), if any.
    #[must_use]
    pub fn actions_at(&self, now_ms: u64, cell: Option<&str>) -> Option<&[Action]> {
        // no cell said: the concession's own, or «any cell» for one that
        // holds on every cell
        let cell = cell.or(self.cell.as_deref());
        self.segments
            .iter()
            .find(|s| {
                s.start <= now_ms
                    && s.end.is_none_or(|e| e > now_ms)
                    && match cell {
                        Some(c) => s.scope.covers(c),
                        None => !matches!(s.scope, Scope::Only(_)),
                    }
            })
            .map(|s| s.actions.as_slice())
    }

    /// Whether it is in force at `now` on `cell`.
    #[must_use]
    pub fn is_in_force_at(&self, now_ms: u64, cell: Option<&str>) -> bool {
        self.actions_at(now_ms, cell).is_some()
    }

    /// The nearest end among the tracts from `now` on, on `cell`.
    #[must_use]
    pub fn next_end_after(&self, now_ms: u64, cell: Option<&str>) -> Option<u64> {
        let cell = cell.or(self.cell.as_deref());
        self.segments
            .iter()
            .filter(|s| s.end.is_none_or(|e| e > now_ms))
            .filter(|s| match cell {
                Some(c) => s.scope.covers(c),
                None => !matches!(s.scope, Scope::Only(_)),
            })
            .filter_map(|s| s.end)
            .min()
    }
}

/// A revoca that names no concession: a prohibition with its window, from
/// the revoca's HLC to the first later concession that SAW it (a deliberate
/// re-concession closes it; none: for ever).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forbid {
    /// The revoca's id.
    pub id: String,
    /// Who it forbids.
    pub subject: Subject,
    /// `None`: every cell.
    pub cell: Option<String>,
    /// From when.
    pub start: u64,
    /// Until when; `None`: for ever.
    pub end: Option<u64>,
}

/// A tool's binding: which tool an actor (`mcp:<etichetta>`) signs for, from
/// when. The latest one with `hlc <= now` is the one in force.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    /// `tool:<hex>`.
    pub tool: String,
    /// `mcp:<etichetta>`.
    pub actor: String,
    /// The name to show.
    pub label: String,
    /// From when.
    pub start: u64,
}

/// One request of the queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    /// The `richiedi`'s id.
    pub id: String,
    /// Who asks.
    pub subject: Subject,
    /// The cell.
    pub cell: String,
    /// What it asks.
    pub actions: Vec<Action>,
    /// Until when it asks it.
    pub until_ms: Option<u64>,
    /// Why.
    pub note: String,
    /// When it was asked.
    pub at_ms: u64,
    /// `None` while it is open; `Some(false)` when a `nega` closed it,
    /// `Some(true)` when a `concedi` answered it.
    pub closed: Option<bool>,
}

/// The state of the grants, a pure function of the set of acts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// The concessions, in the total order of their `concedi` (dominated ones too, with no tract).
    pub grants: Vec<Grant>,
    /// (concession, the restriction that killed it): never in force.
    pub dominated: Vec<(String, String)>,
    /// The prohibitions, in the total order of their revoca.
    pub forbids: Vec<Forbid>,
    /// The tools' bindings, in the total order of their `collega`.
    pub bindings: Vec<Binding>,
    /// The queue, in the total order of its asks.
    pub asks: Vec<Ask>,
    /// The era: the first act's instant.
    pub era_ms: Option<u64>,
    /// The latest act's instant.
    pub last_ms: Option<u64>,
}

/// Does a restriction reach a concession? Same subject, and the
/// restriction is on every cell, or on the concession's cell — or on one
/// cell of a concession that holds on every cell (found by the property
/// `restricting_wins_over_a_concurrent_grant`: the tappa 1 derivation
/// skipped that case).
fn reaches(r_subject: &str, r_cell: Option<&str>, g: &Grant) -> bool {
    Subject::parse(r_subject) == Some(g.subject.clone())
        && r_cell.is_none_or(|c| g.cell.as_deref().is_none_or(|gc| gc == c))
}

/// Apply a restriction at `t`: what lives before `t` stays as it was (a
/// restriction never changes the past); what lives from `t` keeps only the
/// actions in `keep` and the nearest expiry — on the restriction's cell
/// when it names one and the concession covers every cell, on the whole
/// concession otherwise. A revoca keeps nothing.
fn restrict(g: &mut Grant, t: u64, on_cell: Option<&str>, keep: &[Action], until: Option<u64>) {
    let mut next = Vec::new();
    for seg in std::mem::take(&mut g.segments) {
        let kept: Vec<Action> = seg
            .actions
            .iter()
            .copied()
            .filter(|a| keep.contains(a))
            .collect();
        // before t: as it was — a restriction never changes the past
        if seg.start < t {
            next.push(Segment {
                start: seg.start,
                end: Some(seg.end.unwrap_or(t).min(t)),
                actions: seg.actions.clone(),
                scope: seg.scope.clone(),
            });
        }
        if seg.end.is_some_and(|e| e <= t) {
            continue;
        }
        // the cells of an every-cell concession the restriction does NOT
        // name keep what they had, from t on
        if let Some(c) = on_cell
            && let Some(rest) = seg.scope.without(c)
        {
            next.push(Segment {
                start: seg.start.max(t),
                end: seg.end,
                actions: seg.actions.clone(),
                scope: rest,
            });
        }
        // the part the restriction names (the whole tract when it names no
        // cell): only `keep`, until the nearest expiry; nothing, for a revoca
        let end = match (seg.end, until) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, b) => b,
        };
        if kept.is_empty() || end.is_some_and(|e| e <= t) {
            continue;
        }
        // …and of the cells THIS tract covers: a restriction gives nothing
        // back. A cell an earlier restriction took out of the tract
        // (`AllExcept`) is not in it to be kept, and a later restriction on
        // that cell must not put it there (found by the property
        // `restricting_wins_over_a_concurrent_grant` in the gate of the
        // v0.7.0, tappa 3: the second restriction on `p` gave back what the
        // first had taken — Cedar and the tracts agreed, and were wrong)
        let named = match (on_cell, &seg.scope) {
            (None, scope) => Some(scope.clone()),
            (Some(c), scope) => scope.covers(c).then(|| match scope {
                Scope::All | Scope::AllExcept(_) => Scope::Only(c.to_string()),
                Scope::Only(_) => scope.clone(),
            }),
        };
        let Some(scope) = named else {
            continue;
        };
        next.push(Segment {
            start: seg.start.max(t),
            end,
            actions: kept,
            scope,
        });
    }
    next.sort_by(|a, b| (a.start, &a.scope).cmp(&(b.start, &b.scope)));
    g.segments = next;
}

/// The state of the grants, from the set of the acts, in any order.
#[must_use]
pub fn derive(acts: &[Act]) -> Set {
    let mut sorted: Vec<&Act> = acts.iter().collect();
    sorted.sort_by(|a, b| (&a.hlc, &a.id).cmp(&(&b.hlc, &b.id)));
    let mut out = Set {
        era_ms: sorted.first().map(|a| a.ms()),
        last_ms: sorted.last().map(|a| a.ms()),
        ..Set::default()
    };
    let mut seen_of: HashMap<String, Vec<String>> = HashMap::new();
    for w in sorted
        .iter()
        .filter(|a| matches!(a.body, ActBody::Concedi { .. }))
    {
        let ActBody::Concedi {
            subject,
            cell,
            actions,
            until_ms,
            seen,
            answers,
            note,
        } = &w.body
        else {
            unreachable!("filtered above")
        };
        seen_of.insert(w.id.clone(), seen.clone());
        out.grants.push(Grant {
            id: w.id.clone(),
            subject: Subject::parse(subject).unwrap_or(Subject::Host(subject.clone())),
            cell: cell.clone(),
            segments: vec![Segment {
                start: w.ms(),
                end: *until_ms,
                actions: actions.clone(),
                // a concession on one cell is a tract on that cell alone
                scope: match cell {
                    Some(c) => Scope::Only(c.clone()),
                    None => Scope::All,
                },
            }],
            answers: answers.clone(),
            note: note.clone(),
            until_ms: *until_ms,
        });
    }
    for r in sorted
        .iter()
        .filter(|a| matches!(a.body, ActBody::Restringi { .. } | ActBody::Revoca { .. }))
    {
        let (subject, cell, named, keep, until) = match &r.body {
            ActBody::Restringi {
                subject,
                cell,
                grant,
                actions,
                until_ms,
                ..
            } => (
                subject.as_str(),
                cell.as_deref(),
                grant.as_deref(),
                actions.as_slice(),
                *until_ms,
            ),
            ActBody::Revoca {
                subject,
                cell,
                grant,
                ..
            } => (
                subject.as_str(),
                cell.as_deref(),
                grant.as_deref(),
                &[][..],
                None,
            ),
            _ => unreachable!("filtered above"),
        };
        for g in out.grants.iter_mut() {
            if !reaches(subject, cell, g) {
                continue;
            }
            let is_named = named == Some(g.id.as_str());
            let key_wide = named.is_none();
            let saw_it = seen_of.get(&g.id).is_some_and(|s| s.contains(&r.id));
            if !(is_named || (key_wide && !saw_it)) {
                continue;
            }
            restrict(g, r.ms(), cell, keep, until);
            if g.segments.is_empty() && !out.dominated.iter().any(|(id, _)| id == &g.id) {
                out.dominated.push((g.id.clone(), r.id.clone()));
            }
        }
    }
    // the prohibitions: a revoca that names no concession forbids the KEY
    // — for ONE actor. For `host:*` the cuts of the tracts already say it
    // (a later concession that did not see the revoca is dominated), and a
    // `forbid` on the whole group would reach every host actor, including
    // the ones whose own concessions have nothing to do with `host:*`
    // (found by the property `restricting_wins_over_a_concurrent_grant`).
    for r in sorted
        .iter()
        .filter(|a| matches!(a.body, ActBody::Revoca { grant: None, .. }))
    {
        let ActBody::Revoca { subject, cell, .. } = &r.body else {
            unreachable!("filtered above")
        };
        if Subject::parse(subject) == Some(Subject::HostAll) {
            continue;
        }
        // the window closes at the first LATER concession of the key that
        // saw the revoca — on that cell, or on every cell (a deliberate
        // re-concession on every cell re-grants that cell too)
        let end = sorted
            .iter()
            .filter(|a| {
                matches!(a.body, ActBody::Concedi { .. })
                    && a.body.subject() == Some(subject.as_str())
                    && (cell.is_none()
                        || a.body.cell().is_none()
                        || a.body.cell() == cell.as_deref())
                    && matches!(&a.body, ActBody::Concedi { seen, .. } if seen.contains(&r.id))
                    && a.ms() >= r.ms()
            })
            .map(|a| a.ms())
            .min();
        out.forbids.push(Forbid {
            id: r.id.clone(),
            subject: Subject::parse(subject).unwrap_or(Subject::Host(subject.clone())),
            cell: cell.clone(),
            start: r.ms(),
            end,
        });
    }
    // (a concession with no tract is a dominated one: it stays in the list,
    // where the person reads why it was never in force)
    for a in sorted
        .iter()
        .filter(|a| matches!(a.body, ActBody::Collega { .. }))
    {
        let ActBody::Collega {
            tool, actor, label, ..
        } = &a.body
        else {
            unreachable!("filtered above")
        };
        out.bindings.push(Binding {
            tool: tool.clone(),
            actor: actor.clone(),
            label: label.clone(),
            start: a.ms(),
        });
    }
    for a in sorted
        .iter()
        .filter(|a| matches!(a.body, ActBody::Richiedi { .. }))
    {
        let ActBody::Richiedi {
            subject,
            cell,
            actions,
            until_ms,
            note,
        } = &a.body
        else {
            unreachable!("filtered above")
        };
        out.asks.push(Ask {
            id: a.id.clone(),
            subject: Subject::parse(subject).unwrap_or(Subject::Host(subject.clone())),
            cell: cell.clone(),
            actions: actions.clone(),
            until_ms: *until_ms,
            note: note.clone(),
            at_ms: a.ms(),
            closed: None,
        });
    }
    for a in sorted.iter().filter(|a| {
        matches!(
            a.body,
            ActBody::Nega { .. }
                | ActBody::Concedi {
                    answers: Some(_),
                    ..
                }
        )
    }) {
        match &a.body {
            ActBody::Nega { grant, .. } => {
                if let Some(q) = out.asks.iter_mut().find(|q| &q.id == grant) {
                    q.closed = Some(false);
                }
            }
            ActBody::Concedi {
                answers: Some(q), ..
            } => {
                if let Some(q) = out.asks.iter_mut().find(|r| &r.id == q) {
                    q.closed = Some(true);
                }
            }
            _ => {}
        }
    }
    out
}

impl Set {
    /// The rules an act obeys only against the set (the gate at the append,
    /// where the set is known): a `restringi` never widens.
    ///
    /// # Errors
    /// [`GrantsError::Refused`] with the words a person reads.
    pub fn check_against(&self, body: &ActBody) -> Result<(), GrantsError> {
        match body {
            ActBody::Restringi {
                subject,
                cell,
                grant,
                actions,
                until_ms,
                ..
            } => {
                let named: Vec<&Grant> = self
                    .grants
                    .iter()
                    .filter(|g| reaches(subject, cell.as_deref(), g))
                    .filter(|g| grant.as_deref().is_none_or(|id| id == g.id))
                    .collect();
                for g in named {
                    match g.actions_at(self.last_ms.unwrap_or(u64::MAX), cell.as_deref()) {
                        Some(held) => {
                            for a in actions {
                                if !held.contains(a) {
                                    return Err(GrantsError::Refused(format!(
                                        "restringing `{}` on `{}` would give `{}`: a restriction never widens",
                                        g.subject.wire(),
                                        g.cell.as_deref().unwrap_or("*"),
                                        a.name()
                                    )));
                                }
                            }
                        }
                        // v0.7.0 (tappa 3, the gate of the phase): the
                        // concession holds NOTHING on that cell — a
                        // restriction that names an action would give it
                        // there. The derivation gives nothing back; the
                        // person reads why
                        None if !actions.is_empty() => {
                            return Err(GrantsError::Refused(format!(
                                "restringing `{}` on `{}` would give `{}`: the concession holds \
                                 nothing there, and a restriction never widens",
                                g.subject.wire(),
                                g.cell.as_deref().unwrap_or("*"),
                                actions[0].name()
                            )));
                        }
                        None => {}
                    }
                    let end = g.next_end_after(self.last_ms.unwrap_or(0), cell.as_deref());
                    if let (Some(now_end), Some(new_end)) = (end, *until_ms)
                        && new_end > now_end
                    {
                        return Err(GrantsError::Refused(
                            "a restriction never moves an expiry farther".to_string(),
                        ));
                    }
                }
                Ok(())
            }
            ActBody::Revoca {
                subject,
                cell,
                grant,
                ..
            } => {
                if grant.is_some()
                    && !self.grants.iter().any(|g| {
                        reaches(subject, cell.as_deref(), g)
                            && grant.as_deref() == Some(g.id.as_str())
                    })
                {
                    return Err(GrantsError::Refused(
                        "the named concession is not in the set (on that cell)".to_string(),
                    ));
                }
                Ok(())
            }
            ActBody::Nega { grant, .. } => {
                if !self.asks.iter().any(|q| &q.id == grant) {
                    return Err(GrantsError::Refused(
                        "the named request is not in the set".to_string(),
                    ));
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// The tool an actor signs for at `now`: the latest binding from then on.
    #[must_use]
    pub fn tool_of(&self, actor: &str, now_ms: u64) -> Option<&Binding> {
        self.bindings
            .iter()
            .rev()
            .find(|b| b.actor == actor && b.start <= now_ms)
    }

    /// The concessions in force at `now` for a subject (every cell, or one).
    #[must_use]
    pub fn in_force_at(&self, subject: &Subject, cell: Option<&str>, now_ms: u64) -> Vec<&Grant> {
        self.grants
            .iter()
            .filter(|g| &g.subject == subject)
            .filter(|g| cell.is_none_or(|c| g.cell.as_deref().is_none_or(|gc| gc == c)))
            .filter(|g| g.is_in_force_at(now_ms, cell))
            .collect()
    }

    /// The requests still open.
    #[must_use]
    pub fn open_asks(&self) -> Vec<&Ask> {
        self.asks.iter().filter(|q| q.closed.is_none()).collect()
    }

    /// The principal an actor evaluates as: a tool's alias resolves in the
    /// tool (the latest binding), a `tool:` id is the tool, an unlinked
    /// `mcp:` alias is nobody's. An owner never gets here.
    #[must_use]
    pub fn subject_of(&self, actor: &str, now_ms: u64) -> Option<Subject> {
        if let Some(id) = actor.strip_prefix(TOOL_PREFIX) {
            return is_tool_id(actor).then(|| Subject::Tool(id.to_string()));
        }
        if let Some(binding) = self.tool_of(actor, now_ms) {
            return Some(Subject::Tool(
                binding
                    .tool
                    .strip_prefix(TOOL_PREFIX)
                    .unwrap_or("")
                    .to_string(),
            ));
        }
        if actor.starts_with(MCP_PREFIX) {
            return None;
        }
        Some(Subject::Host(actor.to_string()))
    }

    /// Does the set permit `(actor, cell, action)` at `now`? The reading of
    /// the tracts — what the cells' derivation judges with (tappa 3), and
    /// the same answer the `PolicySet` gives: the property
    /// `the_cache_equals_cedar` holds the two together with the oracle.
    /// The owner has everything; no agent holds `gestisci` nor `condividi`.
    #[must_use]
    pub fn permits(&self, actor: &str, cell: &str, action: Action, now_ms: u64) -> bool {
        if classify_actor(actor) == ActorClass::Human {
            return true;
        }
        if !action.an_agent_may_hold() {
            return false;
        }
        let Some(subject) = self.subject_of(actor, now_ms) else {
            return false;
        };
        // a host actor is covered by its own concessions and by the basic one
        let covers = |s: &Subject| {
            *s == subject || (matches!(subject, Subject::Host(_)) && *s == Subject::HostAll)
        };
        let granted = self.grants.iter().any(|g| {
            covers(&g.subject)
                && g.cell.as_deref().is_none_or(|c| c == cell)
                && g.actions_at(now_ms, Some(cell))
                    .is_some_and(|a| a.contains(&action))
        });
        let forbidden = self.forbids.iter().any(|f| {
            f.subject == subject
                && f.cell.as_deref().is_none_or(|c| c == cell)
                && f.start <= now_ms
                && f.end.is_none_or(|e| now_ms < e)
        });
        granted && !forbidden
    }

    /// Whether the basic concession of «personale libero» is in force at
    /// `now`: the preset is nothing but the state of that act.
    #[must_use]
    pub fn is_libero_at(&self, now_ms: u64) -> bool {
        self.grants.iter().any(|g| {
            g.subject == Subject::HostAll && g.cell.is_none() && g.is_in_force_at(now_ms, None)
        })
    }
}

// ---------------------------------------------------------------------------
// the projection a cell keeps
// ---------------------------------------------------------------------------

/// The acts a cell keeps of the set (DESIGN § 8.7, «la proiezione»): those
/// that [`touch`] it — and the concessions that CLOSE THE WINDOW of a revoca
/// among them. The window of a revoca that names no concession, on every
/// cell, closes at the first later concession of the same key that saw it,
/// on ANY cell (the key is forgiven again): that concession is not on this
/// cell, and still decides here. Without it the judge at creation — the
/// whole set — said permitted, and the projection said forbidden, on the
/// same operation (found by the property `the_past_keeps_its_effect` in the
/// gate of the v0.7.0, tappa 3). The property
/// `the_projection_says_what_the_set_says` holds the two together.
#[must_use]
pub fn projection_of(cell: &str, all: &[Act]) -> Vec<Act> {
    all.iter()
        .filter(|a| {
            if touches(&a.body, cell) {
                return true;
            }
            let ActBody::Concedi { subject, seen, .. } = &a.body else {
                return false;
            };
            all.iter().any(|r| {
                matches!(
                    &r.body,
                    ActBody::Revoca {
                        subject: rs,
                        cell: None,
                        grant: None,
                        ..
                    } if rs == subject
                        && Subject::parse(rs) != Some(Subject::HostAll)
                        && r.ms() <= a.ms()
                        && seen.contains(&r.id)
                )
            })
        })
        .cloned()
        .collect()
}

/// Does an act touch `cell`? The concessions and the restrictions on every
/// cell or on that one; every `collega` (a tool's alias resolves on any
/// cell). The two acts of the queue touch nothing a cell derives.
#[must_use]
pub fn touches(body: &ActBody, cell: &str) -> bool {
    match body {
        ActBody::Collega { .. } => true,
        ActBody::Concedi { cell: c, .. }
        | ActBody::Restringi { cell: c, .. }
        | ActBody::Revoca { cell: c, .. } => c.as_deref().is_none_or(|c| c == cell),
        ActBody::Richiedi { .. } | ActBody::Nega { .. } => false,
    }
}

/// What a cell keeps of the grants (DESIGN § 8.7, «la proiezione»): the acts
/// that touch it, the era, and the fingerprint of the set. The state of the
/// cell is a function of its operations and of THIS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Projection {
    /// The cell's name as the grants know it.
    pub cell: String,
    /// The first act of the registry: below it nothing is judged.
    pub era_ms: Option<u64>,
    /// The acts that touch the cell, in the total order.
    pub acts: Vec<Act>,
    /// The fingerprint: the same set of acts, the same value, on every copy.
    pub fingerprint: String,
}

impl Projection {
    /// The fingerprint of a set of touching acts: over the whole rows — an
    /// act is signed, and a row that changes under the recorded fingerprint
    /// is a tampered projection, which `verify` names.
    #[must_use]
    pub fn fingerprint(cell: &str, era_ms: Option<u64>, acts: &[Act]) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(cell.as_bytes());
        hasher.update(&[0]);
        hasher.update(era_ms.map_or([0xFF; 8], |e| e.to_be_bytes()).as_slice());
        let mut sorted: Vec<&Act> = acts.iter().collect();
        sorted.sort_by(|a, b| a.id.cmp(&b.id));
        for a in sorted {
            hasher.update(a.id.as_bytes());
            hasher.update(&[0]);
            hasher.update(a.hlc.to_string().as_bytes());
            hasher.update(&[0]);
            hasher.update(
                crate::cell::ops::canonical_json(
                    &serde_json::to_value(&a.body).unwrap_or(serde_json::Value::Null),
                )
                .as_bytes(),
            );
            hasher.update(&[0]);
            hasher.update(a.by.as_bytes());
            hasher.update(&[0]);
            hasher.update(a.sig.as_bytes());
            hasher.update(&[0]);
        }
        hasher.finalize().to_hex().to_string()
    }
}

// ---------------------------------------------------------------------------
// the canonical text of the PolicySet
// ---------------------------------------------------------------------------

/// `2025-12-09T09:00:00.000Z`: the `datetime` of Cedar, at the millisecond.
#[must_use]
pub fn iso(ms: u64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        t.year(),
        t.month() as u8,
        t.day(),
        t.hour(),
        t.minute(),
        t.second(),
        t.millisecond()
    )
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            _ => o.push(c),
        }
    }
    o
}

fn cedar_str(s: &str) -> String {
    format!("\"{}\"", esc(s))
}

/// The principal and the resource of a policy, for a subject and a cell
/// (`None`: every cell).
fn principal_resource(subject: &Subject, cell: Option<&str>) -> (String, String) {
    let resource = match cell {
        Some(c) => format!("resource == Engramma::Cell::{}", cedar_str(c)),
        None => "resource in Engramma::Cells::\"\"".to_string(),
    };
    let principal = match subject {
        Subject::Tool(id) => format!(
            "principal == Engramma::Agent::{}",
            cedar_str(&format!("{TOOL_PREFIX}{id}"))
        ),
        Subject::HostAll => "principal in Engramma::Hosts::\"\"".to_string(),
        Subject::Host(label) => format!("principal == Engramma::Agent::{}", cedar_str(label)),
    };
    (principal, resource)
}

fn action_list(actions: &[Action]) -> String {
    Action::ALL
        .iter()
        .filter(|a| actions.contains(a))
        .map(|a| format!("Engramma::Action::\"{}\"", a.name()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn when(start: u64, end: Option<u64>) -> String {
    match end {
        Some(e) => format!(
            " when {{ datetime(\"{}\") <= context.now && context.now < datetime(\"{}\") }}",
            iso(start),
            iso(e)
        ),
        None => format!(" when {{ datetime(\"{}\") <= context.now }}", iso(start)),
    }
}

/// The header of every generated text.
pub const TEXT_HEADER: &str = "// Generato dall'insieme degli atti: non si scrive a mano (DESIGN § 8.7).\n\
                               // Le regole fisse di base: valgono comunque sia scritto l'insieme.\n";

/// The `PolicySet` the set generates: canonical, the same text on every copy
/// of the same set (concessions in the total order of their `concedi`, tracts
/// by start, actions in the fixed order of [`Action::ALL`]).
#[must_use]
pub fn policy_text(s: &Set) -> String {
    let mut out = String::from(TEXT_HEADER);
    out.push_str("forbid(principal, action == Engramma::Action::\"condividi\", resource);\n");
    out.push_str("forbid(principal, action == Engramma::Action::\"gestisci\", resource);\n");
    let mut grants: Vec<&Grant> = s.grants.iter().collect();
    grants.sort_by(|a, b| a.id.cmp(&b.id));
    for g in grants {
        if g.segments.is_empty() {
            continue;
        }
        for (k, seg) in g.segments.iter().enumerate() {
            let mut actions = seg.actions.clone();
            actions.sort();
            let (principal, resource) = match &seg.scope {
                Scope::All | Scope::AllExcept(_) => principal_resource(&g.subject, None),
                Scope::Only(c) => principal_resource(&g.subject, Some(c)),
            };
            let mut condition = when(seg.start, seg.end);
            if let Scope::AllExcept(except) = &seg.scope {
                // `when { … }` → `when { … && resource != Cell… }`
                let cuts: Vec<String> = except
                    .iter()
                    .map(|c| format!("resource != Engramma::Cell::{}", cedar_str(c)))
                    .collect();
                condition = condition.replace(" }", &format!(" && {} }}", cuts.join(" && ")));
            }
            out.push_str(&format!(
                "// {}: in vigore dal {} al {}{}\n@id(\"g-{}-{k}\")\npermit({principal}, action in [{}], {resource}){};\n",
                g.id,
                iso(seg.start),
                seg.end.map_or("mai".to_string(), iso),
                match &seg.scope {
                    Scope::AllExcept(except) => format!(", su ogni cella tranne {}", except.iter().cloned().collect::<Vec<_>>().join(", ")),
                    Scope::Only(c) => format!(", su «{c}»"),
                    Scope::All => String::new(),
                },
                g.id,
                action_list(&actions),
                condition,
            ));
        }
    }
    for (id, by) in &s.dominated {
        out.push_str(&format!(
            "// {id}: dominato da {by} (concorrente, non visto): mai in vigore\n"
        ));
    }
    for f in &s.forbids {
        let (principal, resource) = principal_resource(&f.subject, f.cell.as_deref());
        out.push_str(&format!(
            "// {}: vietato dal {} al {}\n@id(\"v-{}-0\")\nforbid({principal}, action in [{}], {resource}){};\n",
            f.id,
            iso(f.start),
            f.end.map_or("mai".to_string(), iso),
            f.id,
            action_list(&Action::ALL.iter().copied().filter(|a| a.an_agent_may_hold()).collect::<Vec<_>>()),
            when(f.start, f.end),
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// the judge
// ---------------------------------------------------------------------------

/// What the judge says of (actor, cell, action, now).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The owner: the human class has everything, before Cedar.
    Owner,
    /// A concession in force covers it.
    Permitted,
    /// Refused, with the words that say why.
    Refused {
        /// Why: a fixed rule, nothing in force, an expired concession, a revoked one…
        words: String,
        /// The caller holds `proponi` on the cell: its write is a proposal.
        has_proponi: bool,
    },
}

impl Verdict {
    /// Whether the operation may land.
    #[must_use]
    pub fn permits(&self) -> bool {
        matches!(self, Verdict::Owner | Verdict::Permitted)
    }
}

/// v0.7.0 (the fine fase): what a cell gets from the judge when it follows
/// the registry — ONCE per local write, before its transaction: the
/// projection of its cell on the version the judge holds now, and the
/// segnaposto of that version. The operation's HLC is coined from that
/// segnaposto (`max(orologio, segnaposto)`): the registry is looked at once,
/// and what the write is judged with and the instant it is born from are
/// read from the same version.
#[derive(Clone, Debug)]
pub struct Followed {
    /// The projection of the cell on the current version.
    pub projection: Arc<Projection>,
    /// The segnaposto of that version — the latest act's instant, the
    /// root's «now» floor (`Policy::watermark_ms`).
    pub watermark_ms: u64,
}

/// The judgment of one root, as a cell asks it at every local write: the
/// segnaposto («now» never goes back) and the verdict at an instant.
pub trait Judge: Send + Sync {
    /// The root's «now»: `max(orologio, segnaposto)` — what a read is
    /// judged at (the reads are not operations and have no HLC of their own).
    fn now_ms(&self) -> u64;
    /// The judgment at `now_ms`.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the judge could not evaluate — an error
    /// of the engine, never a refusal.
    fn judge(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<Verdict, GrantsError>;
    /// The era: the first act's instant; `None` when the set is empty.
    fn era_ms(&self) -> Option<u64>;
    /// v0.7.0 (tappa 3): the cell follows the registry — the projection of
    /// the grants it keeps on the version the judge holds NOW (reloaded
    /// when the registry moved: ONE `stat` of it), with that version's
    /// segnaposto ([`Followed`]). A local write asks this once, BEFORE its
    /// transaction, and coins the HLC of its operation from the segnaposto
    /// it read here: an act that arrived a moment ago is seen before the
    /// instant is born, and the registry is not looked at again inside the
    /// write (the fine fase: it was looked at twice, and the second look
    /// cost a `stat` on every write of every day).
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the current version does not build.
    fn follow(&self, cell: &str) -> Result<Followed, GrantsError>;
}

/// The words of a fixed rule.
pub const NEVER_GESTISCI: &str = "a fixed rule: an agent never holds `manage` or `share`";

/// The Cedar type of the owner (the only principal `gestisci` and
/// `condividi` apply to).
const OWNER_TYPE: &str = "Engramma::Owner";

/// The name of an action uid, when it is one of the two the owner alone holds.
fn action_name(uid: &EntityUid) -> Option<String> {
    let name = uid.id().unescaped().to_string();
    (uid.type_name().to_string() == "Engramma::Action"
        && (name == Action::Gestisci.name() || name == Action::Condividi.name()))
    .then_some(name)
}

fn is_owner(uid: &EntityUid) -> bool {
    uid.type_name().to_string() == OWNER_TYPE
}

/// One version of the set, ready to judge: the derived state, the canonical
/// text, the `PolicySet` validated by the schema, and the cache.
pub struct Policy {
    /// The acts the policy was built from, in the total order `(hlc, id)` —
    /// what the cells' projection of the grants is cut from (tappa 3).
    acts: Vec<Act>,
    set: Set,
    text: String,
    schema: Schema,
    pset: PolicySet,
    authorizer: Authorizer,
    actions: [EntityUid; 13],
    /// The entities the evaluations run with: the two groups, every actor
    /// and every cell seen so far. Rebuilt when one more enters.
    universe: RwLock<Universe>,
    /// Every instant a time condition of the set turns at: the decisions are
    /// constant between two of them.
    breakpoints: Vec<u64>,
    cache: Mutex<Cache>,
    watermark: std::sync::atomic::AtomicU64,
    /// v0.7.0 (tappa 3, the measure of the phase): the projection of a
    /// cell, by name — a function of the acts alone, so it is cut once per
    /// version. Every local write asks for it (`Cell::follow_grants`):
    /// recomputed, it cost the clone of every touching act and the
    /// fingerprint of the set at each put.
    projections: Mutex<HashMap<String, Arc<Projection>>>,
}

/// The cache: actor → cell → per tract `[judged, granted]`, two masks
/// over the four actions an agent may hold.
type Cache = HashMap<String, HashMap<String, Vec<[u64; 2]>>>;

struct Universe {
    actors: std::collections::BTreeSet<String>,
    cells: std::collections::BTreeSet<String>,
    entities: Entities,
}

fn schema() -> Result<&'static Schema, GrantsError> {
    static PARSED: OnceLock<Result<Schema, String>> = OnceLock::new();
    PARSED
        .get_or_init(|| {
            Schema::from_cedarschema_str(SCHEMA)
                .map(|(schema, _warnings)| schema)
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| GrantsError::Judge(format!("the schema does not parse: {e}")))
}

fn euid(s: &str) -> Result<EntityUid, GrantsError> {
    s.parse()
        .map_err(|e: cedar_policy::ParseErrors| GrantsError::Judge(format!("`{s}`: {e}")))
}

impl Policy {
    /// Derive, generate, parse, validate: what a new version of the set pays, once.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the text does not parse or does not
    /// validate against the schema (every evaluation stops: nothing is
    /// judged with a set that does not pass).
    pub fn build(acts: &[Act]) -> Result<Self, GrantsError> {
        let mut sorted: Vec<Act> = acts.to_vec();
        sorted.sort_by(|a, b| (&a.hlc, &a.id).cmp(&(&b.hlc, &b.id)));
        Self::from_set(derive(&sorted), sorted)
    }

    /// The same, from a derived set and the acts it came from, in the total
    /// order.
    ///
    /// # Errors
    /// As [`Policy::build`].
    pub fn from_set(set: Set, acts: Vec<Act>) -> Result<Self, GrantsError> {
        let text = policy_text(&set);
        let pset: PolicySet = text
            .parse()
            .map_err(|e| GrantsError::Judge(format!("the generated set does not parse: {e}")))?;
        Self::validate(&pset)?;
        let schema = schema()?.clone();
        let mut breakpoints: Vec<u64> = Vec::new();
        for g in &set.grants {
            for seg in &g.segments {
                breakpoints.push(seg.start);
                if let Some(e) = seg.end {
                    breakpoints.push(e);
                }
            }
        }
        for f in &set.forbids {
            breakpoints.push(f.start);
            if let Some(e) = f.end {
                breakpoints.push(e);
            }
        }
        for b in &set.bindings {
            breakpoints.push(b.start);
        }
        breakpoints.sort_unstable();
        breakpoints.dedup();
        let actions = Action::ALL
            .iter()
            .map(|a| euid(&format!("Engramma::Action::\"{}\"", a.name())))
            .collect::<Result<Vec<_>, _>>()?;
        let Ok(actions) = <[EntityUid; 13]>::try_from(actions) else {
            return Err(GrantsError::Judge("six actions".into()));
        };
        let watermark = set.last_ms.unwrap_or(0);
        let entities = Self::entities_of(&[], &[], &schema)?;
        Ok(Self {
            acts,
            set,
            text,
            schema,
            pset,
            authorizer: Authorizer::new(),
            actions,
            universe: RwLock::new(Universe {
                actors: Default::default(),
                cells: Default::default(),
                entities,
            }),
            breakpoints,
            cache: Mutex::new(HashMap::new()),
            watermark: std::sync::atomic::AtomicU64::new(watermark),
            projections: Mutex::new(HashMap::new()),
        })
    }

    /// The validation: D8 — always on, red in the tests. A `PolicySet` that
    /// gives `gestisci` or `condividi` to a principal that is not the owner
    /// does not pass: Cedar's validator refuses the typed scopes (`is`, `in`
    /// on a group — found in tappa 2: an `==` scope on ONE entity is not
    /// typed for the validator, and it let it pass), so the gate reads the
    /// parsed constraints and refuses that form too.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] with every validation error.
    pub fn validate(pset: &PolicySet) -> Result<(), GrantsError> {
        let validator = cedar_policy::Validator::new(schema()?.clone());
        let result = validator.validate(pset, cedar_policy::ValidationMode::Strict);
        let errors: Vec<String> = result.validation_errors().map(|e| e.to_string()).collect();
        if !errors.is_empty() {
            return Err(GrantsError::Judge(format!(
                "the generated set does not validate: {} error(s): {}",
                errors.len(),
                errors
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" | ")
            )));
        }
        for policy in pset.policies() {
            if policy.effect() != cedar_policy::Effect::Permit {
                continue;
            }
            let gives: Vec<String> = match policy.action_constraint() {
                cedar_policy::ActionConstraint::Any => vec!["any action".to_string()],
                cedar_policy::ActionConstraint::Eq(uid) => action_name(&uid).into_iter().collect(),
                cedar_policy::ActionConstraint::In(uids) => {
                    uids.iter().filter_map(action_name).collect()
                }
            };
            if gives.is_empty() {
                continue;
            }
            let owner_only = match policy.principal_constraint() {
                cedar_policy::PrincipalConstraint::Eq(uid)
                | cedar_policy::PrincipalConstraint::In(uid) => is_owner(&uid),
                cedar_policy::PrincipalConstraint::IsIn(type_name, _) => {
                    type_name.to_string() == OWNER_TYPE
                }
                cedar_policy::PrincipalConstraint::Is(type_name) => {
                    type_name.to_string() == OWNER_TYPE
                }
                cedar_policy::PrincipalConstraint::Any => false,
            };
            if !owner_only {
                return Err(GrantsError::Judge(format!(
                    "a permit gives `{}` to a principal that is not the owner (`{}`): no act, no text",
                    gives.join("`, `"),
                    policy.to_cedar().unwrap_or_default()
                )));
            }
        }
        Ok(())
    }

    fn entities_of(
        actors: &[String],
        cells: &[String],
        schema: &Schema,
    ) -> Result<Entities, GrantsError> {
        let mut all: Vec<Entity> = Vec::with_capacity(actors.len() + cells.len() + 2);
        all.push(Self::entity(
            r#"Engramma::Hosts::"""#,
            HashMap::new(),
            vec![],
        )?);
        all.push(Self::entity(
            r#"Engramma::Cells::"""#,
            HashMap::new(),
            vec![],
        )?);
        for a in actors {
            let is_tool = a.starts_with(TOOL_PREFIX);
            let mut attrs = HashMap::new();
            attrs.insert(
                "kind".to_string(),
                cedar_policy::RestrictedExpression::new_string(
                    if is_tool { "tool" } else { "host" }.to_string(),
                ),
            );
            attrs.insert(
                "label".to_string(),
                cedar_policy::RestrictedExpression::new_string(a.clone()),
            );
            let parents: Vec<String> = if is_tool {
                vec![]
            } else {
                vec!["Engramma::Hosts::\"\"".to_string()]
            };
            all.push(Self::entity(
                &format!("Engramma::Agent::{}", cedar_str(a)),
                attrs,
                parents,
            )?);
        }
        for c in cells {
            let mut attrs = HashMap::new();
            attrs.insert(
                "name".to_string(),
                cedar_policy::RestrictedExpression::new_string(c.clone()),
            );
            all.push(Self::entity(
                &format!("Engramma::Cell::{}", cedar_str(c)),
                attrs,
                vec!["Engramma::Cells::\"\"".to_string()],
            )?);
        }
        Entities::from_entities(all, Some(schema))
            .map_err(|e| GrantsError::Judge(format!("entities: {e}")))
    }

    fn entity(
        uid: &str,
        attrs: HashMap<String, cedar_policy::RestrictedExpression>,
        parents: Vec<String>,
    ) -> Result<Entity, GrantsError> {
        let parents: std::collections::HashSet<EntityUid> =
            parents.iter().map(|p| euid(p)).collect::<Result<_, _>>()?;
        Entity::new(euid(uid)?, attrs, parents)
            .map_err(|e| GrantsError::Judge(format!("entity {uid}: {e}")))
    }

    /// The derived state.
    #[must_use]
    pub fn set(&self) -> &Set {
        &self.set
    }

    /// The canonical text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The segnaposto of this version (the latest act).
    #[must_use]
    pub fn watermark_ms(&self) -> u64 {
        self.watermark.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The index of the time tract that holds `now`.
    fn tract(&self, now_ms: u64) -> usize {
        self.breakpoints.partition_point(|b| *b <= now_ms)
    }

    /// The subject an actor evaluates as ([`Set::subject_of`]).
    fn subject_of(&self, actor: &str, now_ms: u64) -> Option<Subject> {
        self.set.subject_of(actor, now_ms)
    }

    /// The acts the policy was built from, in the total order.
    #[must_use]
    pub fn acts(&self) -> &[Act] {
        &self.acts
    }

    /// v0.7.0 (tappa 3): the projection of the grants a cell keeps — the
    /// acts that touch `cell` ([`projection_of`]: the concessions and the
    /// restrictions on every cell or on that one, every `collega` — the
    /// bindings resolve an alias on any cell — and the concessions that
    /// close the window of a revoca among them), the era, and the
    /// fingerprint of the set: a function of the acts alone, so every copy
    /// of the same set computes the same value and the cell knows when its
    /// state owes a re-derivation.
    #[must_use]
    pub fn projection(&self, cell: &str) -> Arc<Projection> {
        if let Ok(c) = self.projections.lock()
            && let Some(p) = c.get(cell)
        {
            return Arc::clone(p);
        }
        let acts = projection_of(cell, &self.acts);
        let made = Arc::new(Projection {
            cell: cell.to_string(),
            era_ms: self.set.era_ms,
            fingerprint: Projection::fingerprint(cell, self.set.era_ms, &acts),
            acts,
        });
        // a root has a few cells; a test binary may open a thousand: the
        // map never grows past a bound, and starts over
        if let Ok(mut c) = self.projections.lock() {
            if c.len() >= 256 {
                c.clear();
            }
            c.insert(cell.to_string(), Arc::clone(&made));
        }
        made
    }

    /// The entities to evaluate with, grown to hold `actor` and `cell`.
    fn entities_for(&self, actor: &str, cell: &str) -> Result<Entities, GrantsError> {
        {
            let u = self
                .universe
                .read()
                .map_err(|_| GrantsError::Judge("universe poisoned".into()))?;
            if u.actors.contains(actor) && u.cells.contains(cell) {
                return Ok(u.entities.clone());
            }
        }
        let mut u = self
            .universe
            .write()
            .map_err(|_| GrantsError::Judge("universe poisoned".into()))?;
        if !(u.actors.contains(actor) && u.cells.contains(cell)) {
            let mut actors: Vec<String> = u.actors.iter().cloned().collect();
            if u.actors.insert(actor.to_string()) {
                actors.push(actor.to_string());
            }
            let mut cells: Vec<String> = u.cells.iter().cloned().collect();
            if u.cells.insert(cell.to_string()) {
                cells.push(cell.to_string());
            }
            u.entities = Self::entities_of(&actors, &cells, &self.schema)?;
        }
        Ok(u.entities.clone())
    }

    /// The judgment, every time through Cedar.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the request does not build or Cedar fails:
    /// a judge that cannot evaluate must never look like a closed door.
    pub fn judge_direct(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<Verdict, GrantsError> {
        if classify_actor(actor) == ActorClass::Human {
            return Ok(Verdict::Owner);
        }
        if !action.an_agent_may_hold() {
            return Ok(Verdict::Refused {
                words: NEVER_GESTISCI.to_string(),
                has_proponi: false,
            });
        }
        let Some(subject) = self.subject_of(actor, now_ms) else {
            return Ok(Verdict::Refused {
                words: format!("`{actor}` is not a linked tool: nothing names it"),
                has_proponi: false,
            });
        };
        let principal_uid = match &subject {
            Subject::Tool(id) => format!("Engramma::Agent::\"{TOOL_PREFIX}{id}\""),
            Subject::Host(label) => format!("Engramma::Agent::{}", cedar_str(label)),
            Subject::HostAll => return Err(GrantsError::Judge("`host:*` is not an actor".into())),
        };
        let principal = euid(&principal_uid)?;
        let resource = euid(&format!("Engramma::Cell::{}", cedar_str(cell)))?;
        let ctx = Context::from_json_value(
            serde_json::json!({ "now": { "__extn": { "fn": "datetime", "arg": iso(now_ms) } } }),
            Some((&self.schema, &self.actions[action as usize])),
        )
        .map_err(|e| GrantsError::Judge(format!("the context does not build: {e}")))?;
        let request = Request::new(
            principal,
            self.actions[action as usize].clone(),
            resource,
            ctx,
            Some(&self.schema),
        )
        .map_err(|e| GrantsError::Judge(format!("the request does not build: {e}")))?;
        let principal_key = match &subject {
            Subject::Tool(id) => format!("{TOOL_PREFIX}{id}"),
            Subject::Host(label) => label.clone(),
            Subject::HostAll => unreachable!("returned above"),
        };
        let entities = self.entities_for(&principal_key, cell)?;
        let resp = self
            .authorizer
            .is_authorized(&request, &self.pset, &entities);
        let errors: Vec<String> = resp.diagnostics().errors().map(|e| e.to_string()).collect();
        if !errors.is_empty() {
            return Err(GrantsError::Judge(format!(
                "Cedar failed: {}",
                errors.join(" | ")
            )));
        }
        Ok(if resp.decision() == Decision::Allow {
            Verdict::Permitted
        } else {
            Verdict::Refused {
                words: self.words_of_refusal(&subject, cell, action, now_ms),
                has_proponi: false,
            }
        })
    }

    /// Why nothing is in force: read from the set, for the person.
    fn words_of_refusal(
        &self,
        subject: &Subject,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> String {
        let mine: Vec<&Grant> = self
            .set
            .grants
            .iter()
            .filter(|g| &g.subject == subject)
            .filter(|g| g.cell.as_deref().is_none_or(|c| c == cell))
            .collect();
        if mine.is_empty() {
            let forbidden = self.set.forbids.iter().any(|f| {
                &f.subject == subject && f.start <= now_ms && f.end.is_none_or(|e| now_ms < e)
            });
            return if forbidden {
                "revoked: a revoca forbids it from that instant on".to_string()
            } else {
                "no concession covers it: the actor was never granted that on the cell".to_string()
            };
        }
        let mut reasons: Vec<String> = Vec::new();
        for g in &mine {
            if g.segments.is_empty() {
                reasons.push(format!(
                    "`{}` was never in force (dominated by a concurrent restriction)",
                    g.id
                ));
            } else if let Some(end) = g.next_end_after(0, Some(cell))
                && end <= now_ms
                && g.segments.iter().all(|s| s.actions.contains(&action))
            {
                if g.until_ms == Some(end) {
                    reasons.push(format!("`{}` expired the {}", g.id, iso(end)));
                } else {
                    reasons.push(format!(
                        "`{}` was revoked: a revoca (or a restringi) ended it the {}",
                        g.id,
                        iso(end)
                    ));
                }
            } else if g.actions_at(now_ms, Some(cell)).is_none() {
                reasons.push(format!("`{}` was cut before that instant", g.id));
            } else {
                reasons.push(format!("`{}` does not hold `{}`", g.id, action.name()));
            }
        }
        reasons.join("; ")
    }

    /// The judgment with the cache (actor × cell × tract). A tract's entry
    /// holds two masks: what was JUDGED and what was GRANTED — a refusal
    /// must not be confused with a question never asked.
    ///
    /// # Errors
    /// As [`Policy::judge_direct`].
    pub fn judge_cached(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<Verdict, GrantsError> {
        if classify_actor(actor) == ActorClass::Human {
            return Ok(Verdict::Owner);
        }
        if !action.an_agent_may_hold() {
            return Ok(Verdict::Refused {
                words: NEVER_GESTISCI.to_string(),
                has_proponi: false,
            });
        }
        let tract = self.tract(now_ms);
        let bit = action.bit();
        let cached = self.cache.lock().ok().and_then(|c| {
            c.get(actor)
                .and_then(|cells| cells.get(cell))
                .and_then(|m| m.get(tract))
                .and_then(|[known, granted]| (known & bit != 0).then_some(granted & bit != 0))
        });
        let permitted = match cached {
            Some(p) => p,
            None => {
                let v = self.judge_direct(actor, cell, action, now_ms)?;
                if let Ok(mut c) = self.cache.lock()
                    && c.len() < 4096
                {
                    let masks = c
                        .entry(actor.to_string())
                        .or_default()
                        .entry(cell.to_string())
                        .or_default();
                    if masks.len() <= tract {
                        masks.resize(tract + 1, [0, 0]);
                    }
                    masks[tract][0] |= bit;
                    if v.permits() {
                        masks[tract][1] |= bit;
                    } else {
                        masks[tract][1] &= !bit;
                    }
                }
                return Ok(v);
            }
        };
        Ok(if permitted {
            Verdict::Permitted
        } else {
            Verdict::Refused {
                words: String::new(),
                has_proponi: false,
            }
        })
    }

    /// The judgment as a cell asks it: the refusal carries its words and,
    /// when the caller holds `proponi`, the pointer to `propose` (D4: no
    /// conversion at creation — the message says the way).
    ///
    /// # Errors
    /// As [`Policy::judge_direct`].
    pub fn judge_with_words(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<Verdict, GrantsError> {
        self.watermark
            .fetch_max(now_ms, std::sync::atomic::Ordering::Relaxed);
        let v = self.judge_cached(actor, cell, action, now_ms)?;
        match v {
            Verdict::Refused { words, .. } => {
                let words = if words.is_empty() {
                    self.words_for(actor, cell, action, now_ms)?
                } else {
                    words
                };
                // D4: the pointer is for a WRITE the caller cannot land —
                // it holds `proponi` there, and `propose` is the way
                let has_proponi = action == Action::Scrivi
                    && self
                        .judge_cached(actor, cell, Action::Proponi, now_ms)?
                        .permits();
                Ok(Verdict::Refused { words, has_proponi })
            }
            other => Ok(other),
        }
    }

    fn words_for(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<String, GrantsError> {
        match self.subject_of(actor, now_ms) {
            Some(subject) => Ok(self.words_of_refusal(&subject, cell, action, now_ms)),
            None => Ok(format!("`{actor}` is not a linked tool: nothing names it")),
        }
    }

    /// The actions an actor holds on a cell at `now` (the list, the MCP's
    /// visibility).
    ///
    /// # Errors
    /// As [`Policy::judge_direct`].
    pub fn holds(&self, actor: &str, cell: &str, now_ms: u64) -> Result<Vec<Action>, GrantsError> {
        let mut held = Vec::new();
        for a in Action::ALL.iter().filter(|a| a.an_agent_may_hold()) {
            if self.judge_cached(actor, cell, *a, now_ms)?.permits() {
                held.push(*a);
            }
        }
        Ok(held)
    }

    /// Whether an actor may read a cell now (`leggi`).
    ///
    /// # Errors
    /// As [`Policy::judge_direct`].
    pub fn may_read(&self, actor: &str, cell: &str, now_ms: u64) -> Result<bool, GrantsError> {
        Ok(self
            .judge_cached(actor, cell, Action::Leggi, now_ms)?
            .permits())
    }

    /// The concessions a viewer may see: everything for the owner; for an
    /// agent, only its own (its tool's), and its own requests. The list is
    /// sensitive — it says which cells exist and who uses them.
    ///
    /// # Errors
    /// [`GrantsError::Judge`] when the viewer's subject cannot be resolved.
    pub fn visible_to(
        &self,
        viewer: &str,
        now_ms: u64,
    ) -> Result<(Vec<&Grant>, Vec<&Ask>), GrantsError> {
        if classify_actor(viewer) == ActorClass::Human {
            return Ok((
                self.set.grants.iter().collect(),
                self.set.asks.iter().collect(),
            ));
        }
        let subject = self.subject_of(viewer, now_ms);
        // a host actor sees what covers it: its own concessions and the
        // basic one of the host; a tool sees its own alone
        let covers = |g: &Grant| match &subject {
            Some(Subject::Host(label)) => {
                g.subject == Subject::Host(label.clone()) || g.subject == Subject::HostAll
            }
            Some(s) => &g.subject == s,
            None => false,
        };
        let grants = self.set.grants.iter().filter(|g| covers(g)).collect();
        let requests = self
            .set
            .asks
            .iter()
            .filter(|q| subject.as_ref() == Some(&q.subject))
            .collect();
        Ok((grants, requests))
    }
}

impl Judge for Policy {
    fn now_ms(&self) -> u64 {
        Policy::watermark_ms(self)
    }
    fn judge(
        &self,
        actor: &str,
        cell: &str,
        action: Action,
        now_ms: u64,
    ) -> Result<Verdict, GrantsError> {
        self.judge_with_words(actor, cell, action, now_ms)
    }
    fn era_ms(&self) -> Option<u64> {
        self.set.era_ms
    }
    fn follow(&self, cell: &str) -> Result<Followed, GrantsError> {
        Ok(Followed {
            projection: self.projection(cell),
            watermark_ms: Policy::watermark_ms(self),
        })
    }
}
