// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 2): the registry of the grants, the identity of the tools,
//! the judgment at creation (DESIGN § 8.7). Hand proofs — the properties
//! over generated sets are in `grants_props.rs`.

mod common;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engramma_core::cell::proposals::{ProposalInput, ProposalMode, ProposalStatus};
use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::grants::Judge;
use engramma_core::grants::{Act, ActBody, ActKind, Action, GrantsError, derive, policy_text};
use engramma_core::review::Reviewers;
use engramma_core::{
    Cell, CellError, Confidence, GrantRegistry, Policy, PolicyHandle, Status, Subject, ToolKey,
    Verdict,
};
use serde_json::json;
use time::OffsetDateTime;

use common::TestDevice;

/// The three tools of the example set (`tool:` and 64 hex digits).
const T1_ID: &str = "tool:a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1a1";
const T2_ID: &str = "tool:b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2";
const T3_ID: &str = "tool:c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3";

/// The wall clock of a test root, set by hand: the registry and the cell
/// read the same one, so an act and an operation share the instant.
const T0: u64 = 1_800_400_000_000;

struct Root {
    dir: tempfile::TempDir,
    wall: Arc<AtomicU64>,
    registry: Arc<Mutex<GrantRegistry>>,
    handle: Arc<PolicyHandle>,
    device: TestDevice,
}

impl Root {
    fn path(&self) -> &std::path::Path {
        self.dir.path()
    }

    fn at(&self, ms: u64) {
        self.wall.store(ms, Ordering::SeqCst);
    }

    fn now(&self) -> u64 {
        self.wall.load(Ordering::SeqCst)
    }

    fn with_registry<T>(&self, f: impl FnOnce(&mut GrantRegistry) -> T) -> T {
        let mut r = self.registry.lock().unwrap(/* t */);
        let out = f(&mut r);
        drop(r);
        self.handle.mark_dirty();
        out
    }

    fn set(&self) -> engramma_core::Set {
        self.with_registry(|r| r.set().unwrap(/* t */))
    }

    fn policy(&self) -> Arc<Policy> {
        self.handle.current().unwrap(/* t */)
    }

    /// A cell of this root, under the judge, with the root's clock.
    fn cell(&self, name: &str) -> Cell {
        let cell = Cell::open_bare(&self.dir.path().join(format!("{name}.sqlite"))).unwrap(/* t */);
        let w = Arc::clone(&self.wall);
        cell.inject_clock(engramma_core::hlc::HlcClock::new(format!("{name}000000000x"), move || {
            w.load(Ordering::SeqCst)
        }))
        .unwrap(/* t */);
        cell.set_judge(self.handle.as_judge()).unwrap(/* t */);
        cell
    }

    /// A fresh root: the registry, the era (the basic concession), nothing else.
    fn new() -> Self {
        Self::new_libero(true)
    }

    /// A root whose registry is empty (no era): the tests write the first act.
    fn empty() -> Self {
        Self::new_libero(false)
    }

    fn new_libero(era: bool) -> Self {
        let dir = common::test_dir();
        let wall = Arc::new(AtomicU64::new(T0));
        let device = TestDevice::new();
        let registry = Arc::new(Mutex::new(
            GrantRegistry::open_with_clock(dir.path(), {
                let w = Arc::clone(&wall);
                move || w.load(Ordering::SeqCst)
            })
            .unwrap(/* t */),
        ));
        if era {
            registry.lock().unwrap(/* t */).open_the_era(&device).unwrap(/* t */);
        }
        let load = {
            let registry = Arc::clone(&registry);
            move || registry.lock().unwrap(/* t */).policy()
        };
        let handle = Arc::new(
            PolicyHandle::with_clock(
                &dir.path().join("grants.db"),
                load,
                {
                    let w = Arc::clone(&wall);
                    move || w.load(Ordering::SeqCst)
                },
            )
            .unwrap(/* t */),
        );
        Self {
            dir,
            wall,
            registry,
            handle,
            device,
        }
    }
}

fn note(body: &str) -> Note {
    let t = At(OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */));
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Fact,
        title: None,
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::It),
        source: "test".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: t,
        updated_at: t,
        extensions: vec![],
    }
}

fn concedi(
    subject: &str,
    cell: Option<&str>,
    actions: &[Action],
    until_ms: Option<u64>,
) -> ActBody {
    ActBody::Concedi {
        subject: subject.to_string(),
        cell: cell.map(str::to_string),
        actions: actions.to_vec(),
        until_ms,
        seen: vec![],
        answers: None,
        note: String::new(),
    }
}

fn link(root: &Root, label: &str) -> ToolKey {
    root.with_registry(|r| r.link_tool(label, "stdio", None, None, &root.device).unwrap(/* t */))
}

// ---------------------------------------------------------------------------
// the example set
// ---------------------------------------------------------------------------

fn ms_of(s: &str) -> u64 {
    OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
        .unwrap(/* t */)
        .unix_timestamp() as u64
        * 1000
}

/// The seventeen decisions of the probe of tappa 1, as a test — and more:
/// the alias of a tool resolves in the tool, and the reverse order gives
/// the same text and the same decisions.
#[test]
fn the_example_set_decides_as_documented() {
    let acts = common::example_acts();
    let p = Policy::build(&acts).unwrap(/* t */);
    let t1 = T1_ID;
    let t2 = T2_ID;
    let t3 = T3_ID;
    let host = "homun:story";
    let dec = ms_of("2025-12-15T12:00:00Z");
    let feb3 = ms_of("2026-02-03T12:00:00Z");
    let mar1 = ms_of("2026-03-01T12:00:00Z");
    let jan15 = ms_of("2026-01-15T12:00:00Z");
    let yes = |a: &str, c: &str, act: Action, now: u64| {
        assert!(
            Judge::judge(&p, a, c, act, now).unwrap(/* t */).permits(),
            "{a} {act:?} {c} {now}"
        );
    };
    let no = |a: &str, c: &str, act: Action, now: u64| {
        assert!(
            !Judge::judge(&p, a, c, act, now).unwrap(/* t */).permits(),
            "{a} {act:?} {c} {now}"
        );
    };
    // 1–3: T1 reads and proposes on «famiglia», does not write
    yes(t1, "famiglia", Action::Leggi, dec);
    yes(t1, "famiglia", Action::Proponi, dec);
    no(t1, "famiglia", Action::Scrivi, dec);
    // 4: T1 does not read «lavoro»
    no(t1, "lavoro", Action::Leggi, dec);
    // 5–9: T2 on «lavoro»
    yes(t2, "lavoro", Action::Scrivi, dec);
    no(t2, "lavoro", Action::Scrivi, feb3);
    yes(t2, "lavoro", Action::Leggi, feb3);
    no(t2, "lavoro", Action::Leggi, mar1);
    yes(t2, "lavoro", Action::Scrivi, jan15);
    // 10: T3 never proposes (dominated, and forbidden)
    no(t3, "famiglia", Action::Proponi, dec);
    no(t3, "famiglia", Action::Leggi, ms_of("2025-12-20T00:00:00Z"));
    // 11–14: the host actor writes on every cell, never gestisci nor
    // condividi; nor does a tool
    yes(host, "p", Action::Scrivi, dec);
    no(host, "p", Action::Gestisci, dec);
    no(t1, "famiglia", Action::Gestisci, dec);
    no(t1, "famiglia", Action::Condividi, dec);
    // 15: the owner has everything
    assert_eq!(
        Judge::judge(&p, "homun:user", "p", Action::Gestisci, dec).unwrap(/* t */),
        Verdict::Owner
    );
    // 16: a tool never seen, and one before its linking
    no(
        "tool:0000000000000000000000000000000000000000000000000000000000000000",
        "p",
        Action::Leggi,
        dec,
    );
    no(t1, "famiglia", Action::Leggi, ms_of("2025-12-01T00:00:00Z"));
    // 17: a refusal that is not a fixed rule carries its words
    match Judge::judge(&p, t1, "lavoro", Action::Leggi, dec).unwrap(/* t */) {
        Verdict::Refused { words, has_proponi } => {
            assert!(words.contains("no concession covers it"), "{words}");
            assert!(!has_proponi);
        }
        other => panic!("{other:?}"),
    }
    // the alias resolves in the tool: `mcp:claude-desktop` IS T1
    yes("mcp:claude-desktop", "famiglia", Action::Leggi, dec);
    no("mcp:claude-desktop", "famiglia", Action::Scrivi, dec);
    no("mcp:claude-desktop", "lavoro", Action::Leggi, dec);
    // an `mcp:` alias nobody linked is nobody's: never the basic concession
    no("mcp:never-linked", "p", Action::Scrivi, dec);
    // and a tool's concession never covers a host actor, nor the other way
    no(
        "homun:bot-7",
        "lavoro",
        Action::Scrivi,
        dec - 1_000_000_000_000,
    );

    // the canonical text is the one in the spec (the file documents what
    // the engine generates; ENGRAMMA_UPDATE_SPEC=1 rewrites it)
    let text = policy_text(p.set());
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../spec/concessioni/esempio-policy-set.cedar");
    if std::env::var("ENGRAMMA_UPDATE_SPEC").is_ok() {
        let old = std::fs::read_to_string(&path).unwrap(/* t */);
        let header = old
            .split(engramma_core::grants::TEXT_HEADER)
            .next()
            .unwrap_or_default()
            .to_string();
        std::fs::write(&path, format!("{header}{text}")).unwrap(/* t */);
    }
    let documented = std::fs::read_to_string(&path).unwrap(/* t */);
    assert!(
        documented.ends_with(&text),
        "spec/concessioni/esempio-policy-set.cedar is not what the engine generates \
         (run with ENGRAMMA_UPDATE_SPEC=1 after a deliberate change of the text)"
    );
    // the two fixed forbids carry no id; the six generated policies do
    assert_eq!(
        documented.matches("@id(\"").count(),
        6,
        "six policies with an id"
    );

    // the reverse order: the same set, the same text, the same decisions
    let mut reversed = acts.clone();
    reversed.reverse();
    assert_eq!(policy_text(&derive(&reversed)), text);
    let p2 = Policy::build(&reversed).unwrap(/* t */);
    for (a, c, act, now) in [
        (t1, "famiglia", Action::Leggi, dec),
        (t2, "lavoro", Action::Scrivi, feb3),
        (t3, "famiglia", Action::Proponi, dec),
        (host, "p", Action::Scrivi, dec),
        ("mcp:cursor", "lavoro", Action::Leggi, jan15),
    ] {
        assert_eq!(
            Judge::judge(&p, a, c, act, now).unwrap(/* t */),
            Judge::judge(&p2, a, c, act, now).unwrap(/* t */)
        );
    }
    // the cache and Cedar agree on every question of the list
    for (a, c, act, now) in [
        (t1, "famiglia", Action::Leggi, dec),
        (t1, "famiglia", Action::Scrivi, dec),
        (t2, "lavoro", Action::Leggi, mar1),
        (t2, "lavoro", Action::Leggi, feb3),
        (t3, "famiglia", Action::Proponi, dec),
        (host, "p", Action::Cancella, dec),
        ("mcp:never-linked", "p", Action::Leggi, dec),
    ] {
        let direct = p.judge_direct(a, c, act, now).unwrap(/* t */).permits();
        assert_eq!(
            Judge::judge(&p, a, c, act, now).unwrap(/* t */).permits(),
            direct,
            "{a} {c}"
        );
    }
}

// ---------------------------------------------------------------------------
// the three gates of the first fixed rule
// ---------------------------------------------------------------------------

/// No agent ever holds `gestisci` (nor `condividi`): in the code, at the
/// gate of the acts, and in the schema.
#[test]
fn an_agent_never_holds_gestisci_at_the_three_gates() {
    let root = Root::new();
    let tool = link(&root, "t1");
    // the code: before Cedar, whatever the set says
    let p = root.policy();
    for actor in [tool.actor.as_str(), "homun:bot-7", "mcp:x"] {
        for action in [Action::Gestisci, Action::Condividi] {
            match Judge::judge(p.as_ref(), actor, "p", action, root.now()).unwrap(/* t */) {
                Verdict::Refused { words, .. } => assert!(words.contains("fixed rule"), "{words}"),
                other => panic!("{actor} {action:?}: {other:?}"),
            }
        }
    }
    // the gate: the act that would give it does not enter
    for subject in [tool.id.as_str(), "host:*", "homun:bot-7"] {
        for action in [Action::Gestisci, Action::Condividi] {
            let err = root
                .with_registry(|r| {
                    r.append(concedi(subject, Some("p"), &[action], None), &root.device)
                })
                .unwrap_err();
            assert!(
                matches!(err, GrantsError::Refused(ref w) if w.contains("never holds")),
                "{err}"
            );
        }
    }
    // nothing entered
    assert_eq!(
        root.with_registry(|r| r.acts().unwrap(/* t */).len()),
        2,
        "the era and the collega"
    );
    // the schema: a policy written by hand that gives it to an agent does
    // not pass the validation — three forms
    for text in [
        format!(
            "permit(principal == Engramma::Agent::\"{}\", action == Engramma::Action::\"gestisci\", resource == Engramma::Cell::\"p\");",
            tool.id
        ),
        "permit(principal in Engramma::Hosts::\"\", action == Engramma::Action::\"condividi\", resource);".to_string(),
        "permit(principal, action == Engramma::Action::\"gestisci\", resource);".to_string(),
    ] {
        let pset: cedar_policy::PolicySet = text.parse().unwrap(/* t: it parses */);
        match Policy::validate(&pset) {
            Err(GrantsError::Judge(w)) => assert!(
                w.contains("does not validate") || w.contains("not the owner"),
                "{w}"
            ),
            Ok(()) => panic!("the schema let it pass: {text}"),
            other => panic!("{other:?}"),
        }
    }
    // and the owner alone may: a permit whose SCOPE is the owner passes
    let ok: cedar_policy::PolicySet =
        "permit(principal is Engramma::Owner, action == Engramma::Action::\"gestisci\", resource);"
            .parse()
            .unwrap(/* t */);
    Policy::validate(&ok).unwrap(/* t */);
}

// ---------------------------------------------------------------------------
// the gate of the acts
// ---------------------------------------------------------------------------

#[test]
fn the_gate_refuses_what_is_not_valid_in_itself() {
    let root = Root::new();
    let tool = link(&root, "t1");
    let refused = |body: ActBody, what: &str| {
        let err = root
            .with_registry(|r| r.append(body, &root.device))
            .unwrap_err();
        match err {
            GrantsError::Refused(w) => assert!(w.contains(what), "«{w}» does not say «{what}»"),
            other => panic!("{other:?}"),
        }
    };
    // a person is not a subject: the owner has everything by rule
    refused(
        concedi("user@cli", Some("p"), &[Action::Leggi], None),
        "is not a subject",
    );
    refused(
        concedi("homun:user", None, &[Action::Leggi], None),
        "is not a subject",
    );
    // a tool is conceded by its id, never by its label
    refused(
        concedi(&tool.actor, Some("p"), &[Action::Leggi], None),
        "is not a subject",
    );
    refused(
        concedi("mcp:nobody", Some("p"), &[Action::Leggi], None),
        "is not a subject",
    );
    // the engine's names
    refused(
        concedi("engramma:repair", Some("p"), &[Action::Leggi], None),
        "is not a subject",
    );
    refused(
        concedi("reviewer:x", Some("p"), &[Action::Leggi], None),
        "is not a subject",
    );
    // no action, a bad cell, a bad expiry
    refused(
        concedi(&tool.id, Some("p"), &[], None),
        "at least one action",
    );
    refused(
        concedi(&tool.id, Some("Bad-Cell"), &[Action::Leggi], None),
        "not a cell name",
    );
    refused(concedi(&tool.id, None, &[Action::Leggi], Some(0)), "expiry");
    // a restringi never widens
    let g = root
        .with_registry(|r| r.append(concedi(&tool.id, Some("p"), &[Action::Leggi], Some(T0 + 100)), &root.device))
        .unwrap(/* t */);
    root.at(T0 + 1);
    refused(
        ActBody::Restringi {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(g.id.clone()),
            actions: vec![Action::Scrivi],
            until_ms: None,
            note: String::new(),
        },
        "never widens",
    );
    root.at(T0 + 2);
    refused(
        ActBody::Restringi {
            subject: tool.id.clone(),
            cell: Some("p".into()),
            grant: Some(g.id.clone()),
            actions: vec![Action::Leggi],
            until_ms: Some(T0 + 200),
            note: String::new(),
        },
        "never moves an expiry farther",
    );
    // a revoca and a nega name what exists
    root.at(T0 + 3);
    refused(
        ActBody::Revoca {
            subject: tool.id.clone(),
            cell: None,
            grant: Some("01JCQZ0000000000000000000Z".into()),
            note: String::new(),
        },
        "not in the set",
    );
    root.at(T0 + 4);
    refused(
        ActBody::Nega {
            grant: "01JCQZ0000000000000000000Z".into(),
            note: String::new(),
        },
        "not in the set",
    );
    // a collega says what a tool is
    refused(
        ActBody::Collega {
            tool: "tool:1234".into(),
            actor: "mcp:x".into(),
            label: "x".into(),
            source: "stdio".into(),
            oauth_grant: None,
        },
        "public key",
    );
    refused(
        ActBody::Collega {
            tool: tool.id.clone(),
            actor: "homun:x".into(),
            label: "x".into(),
            source: "stdio".into(),
            oauth_grant: None,
        },
        "mcp:<etichetta>",
    );
    refused(
        ActBody::Collega {
            tool: tool.id.clone(),
            actor: "mcp:X".into(),
            label: "x".into(),
            source: "stdio".into(),
            oauth_grant: None,
        },
        "not a label",
    );
    // a request names one cell
    refused(
        ActBody::Richiedi {
            subject: tool.id.clone(),
            cell: "p".into(),
            actions: vec![Action::Gestisci],
            until_ms: None,
            note: String::new(),
        },
        "never holds",
    );
    // and a restriction that restricts enters
    root.at(T0 + 5);
    let cut = root
        .with_registry(|r| {
            r.append(
                ActBody::Restringi {
                    subject: tool.id.clone(),
                    cell: Some("p".into()),
                    grant: Some(g.id.clone()),
                    actions: vec![],
                    until_ms: Some(T0 + 10),
                    note: String::new(),
                },
                &root.device,
            )
        })
        .unwrap(/* t */);
    assert_eq!(cut.body.kind(), ActKind::Restringi);
    let set = root.set();
    let grant = set.grants.iter().find(|x| x.id == g.id).unwrap(/* t */);
    assert!(grant.is_in_force_at(T0 + 4, Some("p")));
    assert!(
        !grant.is_in_force_at(T0 + 5, Some("p")),
        "cut from the restriction's HLC"
    );
}

// ---------------------------------------------------------------------------
// the registry: signatures, chain, members, order
// ---------------------------------------------------------------------------

#[test]
fn the_registry_signs_chains_and_refuses_the_forged() {
    let root = Root::empty();
    let device = root.device.clone();
    root.with_registry(|r| r.open_the_era(&device)).unwrap(/* t */);
    let tool = link(&root, "t1");
    root.at(T0 + 1);
    let g = root
        .with_registry(|r| r.append(concedi(&tool.id, Some("p"), &[Action::Scrivi], None), &device))
        .unwrap(/* t */);
    // the signature covers the content as the registry wrote it
    let content = engramma_core::grants::registry::content_of(&g.id, &g.hlc, &g.by, &g.body);
    assert!(TestDevice::verifies(&g.by, content.as_bytes(), &g.sig));
    assert_eq!(g.by, device.id);
    // the other device: a peer that is a live member receives the set, in
    // any order, and generates the same text
    let other = TestDevice::new();
    let peer_dir = common::test_dir();
    let mut peer = GrantRegistry::open_with_clock(peer_dir.path(), || T0 + 99).unwrap(/* t */);
    let members = common::LiveDevices(vec![device.id.clone(), other.id.clone()]);
    // the rows as they were BEFORE the tamper (the tampered one must be
    // refused by the peer too — it is, below)
    let mut rows = root.with_registry(|r| r.rows_json());
    assert_eq!(rows.len(), 3);
    rows.reverse();
    // a stranger's act is refused: the signer is not a live member
    let stranger = TestDevice::new();
    let forged = Act {
        id: "01JCQZ0000000000000000000Z".into(),
        hlc: g.hlc.clone(),
        body: concedi(&tool.id, Some("p"), &[Action::Cancella], None),
        by: stranger.id.clone(),
        sig: stranger.sign(b"whatever"),
    };
    match peer.arrive(&forged, &members) {
        Err(GrantsError::BadSignature(w)) => assert!(w.contains("not a live member"), "{w}"),
        other => panic!("{other:?}"),
    }
    // the chain verifies; a tampered row breaks it
    root.with_registry(|r| r.verify_chain().unwrap(/* t */));
    {
        // another handle on the same file (the registry holds no
        // transaction open): the tamper
        let conn = rusqlite::Connection::open(root.path().join("grants.db")).unwrap(/* t */);
        conn.execute("UPDATE acts SET sig = 'AAAA' WHERE id = ?1", [&g.id]).unwrap(/* t */);
    }
    match root.with_registry(|r| r.verify_chain()) {
        Err(GrantsError::Judge(w)) => assert!(w.contains("does not match"), "{w}"),
        other => panic!("{other:?}"),
    }
    // a live member's act with a wrong signature is refused
    assert_eq!(
        peer.arrive_rows(&rows, &members).unwrap(/* t */),
        3,
        "in any order"
    );
    assert_eq!(
        peer.arrive_rows(&rows, &members).unwrap(/* t */),
        0,
        "idempotent by id"
    );
    let tampered = Act {
        sig: other.sign(b"not the content"),
        ..forged.clone()
    };
    let tampered = Act {
        by: device.id.clone(),
        ..tampered
    };
    match peer.arrive(&tampered, &members) {
        Err(GrantsError::BadSignature(w)) => assert!(w.starts_with("act"), "{w}"),
        other => panic!("{other:?}"),
    }
    // an act that is not valid in itself is refused at the arrival too
    let bad = Act {
        id: "01JCQZ0000000000000000000Y".into(),
        hlc: g.hlc.clone(),
        body: concedi(&tool.id, Some("p"), &[Action::Gestisci], None),
        by: device.id.clone(),
        sig: String::new(),
    };
    let bad = Act {
        sig: device.sign(
            engramma_core::grants::registry::content_of(&bad.id, &bad.hlc, &bad.by, &bad.body)
                .as_bytes(),
        ),
        ..bad
    };
    match peer.arrive(&bad, &members) {
        Err(GrantsError::Refused(w)) => assert!(w.contains("never holds"), "{w}"),
        other => panic!("{other:?}"),
    }
    // the same set on both sides: the same canonical text
    let here = policy_text(&root.set());
    let there = policy_text(&peer.set().unwrap(/* t */));
    assert_eq!(here, there);
    peer.verify_chain().unwrap(/* t */);
    // and the era is the first act, on both
    assert_eq!(
        root.with_registry(|r| r.era_ms().unwrap(/* t */)),
        peer.era_ms().unwrap(/* t */)
    );
}

#[test]
fn the_file_is_created_with_tight_permissions_and_a_newer_schema_is_refused() {
    let dir = common::test_dir();
    let r = GrantRegistry::open(dir.path()).unwrap(/* t */);
    assert!(dir.path().join("grants.db").exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(r.path()).unwrap(/* t */).permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    assert!(r.era_ms().unwrap(/* t */).is_none());
    drop(r);
    let conn = rusqlite::Connection::open(dir.path().join("grants.db")).unwrap(/* t */);
    conn.execute("UPDATE meta SET value = '99' WHERE key = 'schema_version'", []).unwrap(/* t */);
    drop(conn);
    match GrantRegistry::open(dir.path()) {
        Err(GrantsError::SchemaTooNew {
            found: 99,
            supported: 2,
        }) => {}
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------
// the judgment at creation
// ---------------------------------------------------------------------------

/// `NOT_GRANTED` from the core, before anything is written; the words say
/// the way when the caller holds `proponi` (no conversion, D4).
#[test]
fn not_granted_at_creation() {
    let root = Root::new();
    let cell = root.cell("p");
    cell.put_note(&note("uno"), "user@cli").unwrap(/* t */);
    let tool = link(&root, "t1");
    root.at(T0 + 1);
    let g = root
        .with_registry(|r| r.append(concedi(&tool.id, Some("p"), &[Action::Proponi], None), &root.device))
        .unwrap(/* t */);
    let before = cell.ops().unwrap(/* t */).len();
    // the tool holds proponi, not scrivi: a write is refused, by name
    let err = cell.put_note(&note("due"), &tool.actor).unwrap_err();
    match &err {
        CellError::NotGranted {
            actor,
            cell: c,
            action,
            words,
            has_proponi,
        } => {
            assert_eq!(actor, &tool.actor);
            assert_eq!(c, "p");
            assert_eq!(action, "write");
            assert!(has_proponi, "the caller holds proponi");
            assert!(words.contains("does not hold"), "{words}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        err.to_string().contains("use `propose`"),
        "the words say the way: {err}"
    );
    assert_eq!(
        cell.ops().unwrap(/* t */).len(),
        before,
        "nothing was written"
    );
    // a delete, a patch, a status: the same refusal, without the pointer
    cell.put_note(&note("tre"), "user@cli").unwrap(/* t */);
    let last = cell.ops().unwrap(/* t */).last().unwrap(/* t */).note_id.unwrap(/* t */);
    for err in [
        cell.delete_note(&last, &tool.actor).unwrap_err(),
        cell.set_status(&last, Status::Superseded, &tool.actor)
            .unwrap_err(),
        cell.confirm(&last, &tool.actor).unwrap_err(),
        cell.set_policy(json!({"write": "propose"}), &tool.actor)
            .unwrap_err(),
    ] {
        assert!(
            matches!(
                &err,
                CellError::NotGranted {
                    has_proponi: false,
                    ..
                }
            ),
            "{err:?}"
        );
    }
    // the lot refuses whole
    assert!(matches!(
        cell.put_notes(&[note("a"), note("b")], &tool.actor)
            .unwrap_err(),
        CellError::NotGranted { .. }
    ));
    // and its proposal lands, as a proposal (the cell open to proposals)
    cell.set_policy(json!({"write": "propose"}), "user@cli").unwrap(/* t */);
    let out = cell
        .propose(
            &ProposalInput {
                note: note("proposta"),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            &tool.actor,
            &engramma_core::cell::proposals::ProposeContext::default(),
        )
        .unwrap(/* t */);
    assert!(matches!(out.status, ProposalStatus::Pending));
    let _ = g;
    // scrivi granted: the write lands, with the tool's actor
    root.at(T0 + 2);
    root.with_registry(|r| r.append(concedi(&tool.id, Some("p"), &[Action::Scrivi], None), &root.device))
        .unwrap(/* t */);
    cell.put_note(&note("quattro"), &tool.actor).unwrap(/* t */);
    assert_eq!(
        cell.ops().unwrap(/* t */).last().unwrap(/* t */).actor,
        tool.actor
    );
    // the owner never asks
    cell.put_note(&note("cinque"), "user@cli").unwrap(/* t */);
}

/// The two presets are the state of one act: revoke the basic concession
/// and a host actor is refused; concede it again and it writes.
#[test]
fn the_presets_are_the_state_of_one_act() {
    let root = Root::new();
    let cell = root.cell("p");
    cell.put_note(&note("uno"), "homun:bot-7").unwrap(/* t */);
    let basic = root
        .set()
        .grants
        .iter()
        .find(|g| g.subject == Subject::HostAll)
        .map(|g| g.id.clone())
        .expect(/* the era */ "the basic concession");
    // «gestisci i permessi»: the revoca of the basic act
    root.at(T0 + 1);
    root.with_registry(|r| {
        r.append(
            ActBody::Revoca {
                subject: "host:*".into(),
                cell: None,
                grant: Some(basic.clone()),
                note: String::new(),
            },
            &root.device,
        )
    })
    .unwrap(/* t */);
    assert!(!root.policy().set().is_libero_at(T0 + 1));
    let err = cell.put_note(&note("due"), "homun:bot-7").unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    // a NEW host actor, never seen, holds nothing either — and a cell it
    // would create is refused before the file exists
    let err = cell.put_note(&note("tre"), "homun:bot-9").unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    let path = root.path().join("nuova.sqlite");
    // through the factory (tappa 3): the judge comes with the creation
    let cells = engramma_core::RootCells::new(root.path(), root.handle.as_judge());
    let err = cells.create(&path, "nuova", "homun:bot-9").err().expect(
        /* refused */ "a host actor that holds nothing does not create a cell",
    );
    assert!(
        matches!(&err, CellError::NotGranted { action, .. } if action == "write"),
        "{err:?}"
    );
    assert!(!path.exists(), "nothing was written");
    // the owner creates it
    cells.create(&path, "nuova", "user@cli").unwrap(/* t */);
    assert!(path.exists());
    // back to «libero»: a concedi that SAW the revoca is a new basic act
    root.at(T0 + 2);
    root.with_registry(|r| r.append(concedi("host:*", None, &[Action::Leggi, Action::Proponi, Action::Scrivi, Action::Cancella], None), &root.device))
        .unwrap(/* t */);
    assert!(root.policy().set().is_libero_at(T0 + 2));
    cell.put_note(&note("quattro"), "homun:bot-7").unwrap(/* t */);
    // the past did not change: the revoca held between its HLC and the new act
    let set = root.set();
    assert!(!set.is_libero_at(T0 + 1));
}

/// The «now» of an operation is born from the segnaposto: a clock set back
/// behind the registry's last act cannot put an operation before it.
#[test]
fn the_hlc_is_born_from_the_watermark() {
    let root = Root::new();
    let cell = root.cell("p");
    let tool = link(&root, "t1");
    let until = T0 + 3;
    root.with_registry(|r| r.append(concedi(&tool.id, Some("p"), &[Action::Scrivi], Some(until)), &root.device))
        .unwrap(/* t */);
    // time passes (the registry's clock too): the concession expires
    root.at(T0 + 10);
    assert!(matches!(
        cell.put_note(&note("scaduta"), &tool.actor).unwrap_err(),
        CellError::NotGranted { .. }
    ));
    // the clock goes back a month: the judgment stays at the segnaposto
    root.at(T0 - 30 * 86_400_000);
    let err = cell
        .put_note(&note("ancora scaduta"), &tool.actor)
        .unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    // the owner writes, and its operation is not before the watermark
    cell.put_note(&note("del proprietario"), "user@cli").unwrap(/* t */);
    let ops = cell.ops().unwrap(/* t */);
    let last = ops.last().unwrap(/* t */);
    assert!(last.hlc.physical_ms >= T0 + 10, "{last:?}");
    // v0.7.0 (the fine fase): the cell above had already ticked at T0+10 —
    // its refused write coined an instant — and an HLC never goes back by
    // itself, so it said nothing of the segnaposto. A cell that NEVER
    // ticked (a copy on a device whose clock is behind the registry's last
    // instant) is born after it all the same: the segnaposto is the root's
    let other = root.cell("q");
    other.put_note(&note("su un'altra cella"), "user@cli").unwrap(/* t */);
    let ops = other.ops().unwrap(/* t */);
    let last = ops.last().unwrap(/* t */);
    assert!(
        last.hlc.physical_ms >= T0 + 10,
        "a cell that never ticked: {last:?}"
    );
}

/// `engramma:` and `reviewer:` are the engine's: a surface that declares
/// them is refused as a usage error (never `NOT_GRANTED`), and the
/// reviewer's own decision still lands under `write: auto`.
#[test]
#[cfg_attr(windows, ignore = "the reviewer of this case is a shell script")]
fn reserved_actors_are_refused_at_every_surface() {
    let root = Root::new();
    let cell = root.cell("p");
    for actor in ["engramma:repair", "reviewer:r", "engramma:", "reviewer:"] {
        let err = cell.put_note(&note("x"), actor).unwrap_err();
        assert!(
            matches!(err, CellError::ReservedActor(ref a) if a == actor),
            "{err:?}"
        );
    }
    cell.put_note(&note("y"), "user@cli").unwrap(/* t */);
    // without a judge the rule holds the same: it is the engine's name
    let bare =
        Cell::create_unjudged(&root.dir.path().join("bare.sqlite"), "bare", "user").unwrap(/* t */);
    assert!(matches!(
        bare.put_note(&note("x"), "reviewer:r").unwrap_err(),
        CellError::ReservedActor(_)
    ));
    // v0.7.0 (tappa 3, decision 10): `user:x` LOOKS like a person and is
    // not one — the human class is `user`, `<x>:user`, `user@<x>`. A
    // surface that declares it is refused as a usage error, with the three
    // forms in the words; never NOT_GRANTED (it is not a permission)
    for actor in ["user:fabio", "user:", "user:x:user:y"] {
        let err = cell.put_note(&note("x"), actor).unwrap_err();
        match &err {
            CellError::NotHumanClass(a) => {
                assert_eq!(a, actor);
                let words = err.to_string();
                assert!(
                    words.contains("`user`")
                        && words.contains("<something>:user")
                        && words.contains("user@<something>"),
                    "{words}"
                );
            }
            other => panic!("{actor}: {other:?}"),
        }
    }
    // the three forms of the class are the owner's
    for actor in ["user", "homun:user", "user@cli", "user:mcp:claude:user"] {
        cell.put_note(&note("della persona"), actor).unwrap(/* t */);
    }
    // the reviewer's decision under `write: auto` is the engine's hand
    let script = root.dir.path().join("acc.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\ncat > /dev/null\necho '{\"decision\":\"accept\",\"reason\":\"detto\",\"confidence\":0.95}'\n",
    )
    .unwrap(/* t */);
    #[cfg(unix)]
    #[allow(clippy::permissions_set_readonly_false)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap(/* t */);
    }
    let reviewers = Reviewers::from_yaml_str(&format!(
        "reviewers:\n  r:\n    command:\n      argv: [\"{}\"]\n      timeout_secs: 10\n",
        script.display()
    ))
    .unwrap(/* t */);
    cell.set_policy(json!({"write": "auto", "reviewer": "r"}), "user@cli").unwrap(/* t */);
    // the proposer is a linked tool that holds proponi
    let claude = link(&root, "claude");
    root.at(T0 + 1);
    root.with_registry(|r| r.append(concedi(&claude.id, Some("p"), &[Action::Proponi], None), &root.device))
        .unwrap(/* t */);
    let out = cell
        .propose(
            &ProposalInput {
                note: note("proposta"),
                mode: ProposalMode::New,
                client: None,
                reason: None,
            },
            &claude.actor,
            &engramma_core::cell::proposals::ProposeContext {
                embedder: None,
                reviewers: Some(&reviewers),
            },
        )
        .unwrap(/* t */);
    assert!(matches!(out.status, ProposalStatus::Accepted), "{out:?}");
    assert_eq!(out.decided_by.as_deref(), Some("reviewer:r"));
    assert_eq!(
        cell.ops().unwrap(/* t */).last().unwrap(/* t */).actor,
        "reviewer:r"
    );
    // and a surface cannot decide in that name
    let err = cell
        .decide(
            &out.id.unwrap(/* t */),
            &engramma_core::cell::proposals::DecisionInput {
                action: engramma_core::cell::proposals::DecisionAction::Reject,
                reason: None,
                review: None,
            },
            "reviewer:r",
        )
        .unwrap_err();
    assert!(matches!(err, CellError::ReservedActor(_)), "{err:?}");
}

// ---------------------------------------------------------------------------
// the tools: the key is the identity, the alias is a name
// ---------------------------------------------------------------------------

#[test]
fn the_tool_is_a_key_and_the_alias_a_name() {
    let root = Root::new();
    let t1 = link(&root, "claude-desktop");
    assert!(engramma_core::grants::is_tool_id(&t1.id));
    assert_eq!(t1.actor, "mcp:claude-desktop");
    assert_eq!(t1.id.len(), "tool:".len() + 64);
    // the public key IS the id
    let pair = ed25519_dalek::SigningKey::from_bytes(&t1.seed);
    assert_eq!(
        pair.verifying_key()
            .to_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>(),
        &t1.id["tool:".len()..]
    );
    // the registry keeps the seed; the acts carry the public key alone
    let kept = root.with_registry(|r| r.tool(&t1.id).unwrap(/* t */)).unwrap(/* t */);
    assert_eq!(kept.seed, t1.seed);
    let acts = root.with_registry(|r| r.acts().unwrap(/* t */));
    let collega = acts.iter().find(|a| a.body.kind() == ActKind::Collega).unwrap(/* t */);
    assert!(serde_json::to_string(&collega.body).unwrap(/* t */).contains(&t1.id));
    // the binding resolves, both ways
    let set = root.set();
    assert_eq!(
        set.tool_of("mcp:claude-desktop", root.now())
            .map(|b| b.tool.clone()),
        Some(t1.id.clone())
    );
    assert_eq!(set.tool_of("mcp:nobody", root.now()), None);
    // the same label finds the same tool again (no second identity)
    let again = root.with_registry(
        |r| r.link_tool("claude-desktop", "stdio", None, None, &root.device).unwrap(/* t */),
    );
    assert_eq!(again.id, t1.id);
    assert_eq!(root.with_registry(|r| r.tools().unwrap(/* t */).len()), 1);
    // another tool under the same label while this one holds something:
    // refused
    root.at(T0 + 1);
    root.with_registry(|r| r.append(concedi(&t1.id, Some("p"), &[Action::Scrivi], None), &root.device))
        .unwrap(/* t */);
    let err = root.with_registry(|r| {
        r.link_tool(
            "claude-desktop",
            "oauth",
            Some("https://other"),
            None,
            &root.device,
        )
        .unwrap_err()
    });
    assert!(
        matches!(err, GrantsError::Refused(ref w) if w.contains("bound to another tool")),
        "{err}"
    );
}

#[test]
fn the_queue_round_trip() {
    let root = Root::new();
    let t1 = link(&root, "t1");
    let ask = root
        .with_registry(|r| {
            r.append(
                ActBody::Richiedi {
                    subject: t1.id.clone(),
                    cell: "lavoro".into(),
                    actions: vec![Action::Leggi, Action::Scrivi],
                    until_ms: None,
                    note: "per il progetto".into(),
                },
                &root.device,
            )
        })
        .unwrap(/* t */);
    let set = root.set();
    assert_eq!(set.open_asks().len(), 1);
    assert_eq!(set.open_asks()[0].id, ask.id);
    assert_eq!(set.open_asks()[0].note, "per il progetto");
    // a nega closes it
    root.at(T0 + 1);
    root.with_registry(|r| {
        r.append(
            ActBody::Nega {
                grant: ask.id.clone(),
                note: "non ora".into(),
            },
            &root.device,
        )
    })
    .unwrap(/* t */);
    assert!(root.set().open_asks().is_empty());
    // a second ask, answered by a concession
    root.at(T0 + 2);
    let ask2 = root
        .with_registry(|r| {
            r.append(
                ActBody::Richiedi {
                    subject: t1.id.clone(),
                    cell: "lavoro".into(),
                    actions: vec![Action::Scrivi],
                    until_ms: None,
                    note: String::new(),
                },
                &root.device,
            )
        })
        .unwrap(/* t */);
    root.at(T0 + 3);
    root.with_registry(|r| {
        r.append(
            ActBody::Concedi {
                subject: t1.id.clone(),
                cell: Some("lavoro".into()),
                actions: vec![Action::Scrivi],
                until_ms: None,
                seen: vec![],
                answers: Some(ask2.id.clone()),
                note: "ecco".into(),
            },
            &root.device,
        )
    })
    .unwrap(/* t */);
    assert_eq!(
        root.set()
            .grants
            .iter()
            .find(|g| g.answers.is_some())
            .map(|g| g.note.clone()),
        Some("ecco".into())
    );
    let set = root.set();
    assert!(set.open_asks().is_empty(), "the concession closed it");
    assert_eq!(set.asks[1].closed, Some(true));
    assert_eq!(set.asks[0].closed, Some(false));
    assert!(
        set.in_force_at(
            &Subject::Tool(t1.id["tool:".len()..].to_string()),
            Some("lavoro"),
            T0 + 3
        )
        .len()
            == 1
    );
}

/// The list is sensitive: the owner sees everything, an agent sees its own
/// concessions and its own asks, nothing of the others.
#[test]
fn the_list_is_seen_only_with_gestisci() {
    let root = Root::new();
    let t1 = link(&root, "t1");
    let t2 = link(&root, "t2");
    root.at(T0 + 1);
    for t in [&t1, &t2] {
        root.with_registry(|r| r.append(concedi(&t.id, Some("p"), &[Action::Leggi], None), &root.device))
            .unwrap(/* t */);
    }
    root.with_registry(|r| {
        r.append(
            ActBody::Richiedi {
                subject: t1.id.clone(),
                cell: "q".into(),
                actions: vec![Action::Leggi],
                until_ms: None,
                note: String::new(),
            },
            &root.device,
        )
    })
    .unwrap(/* t */);
    let p = root.policy();
    let (all, asks) = p.visible_to("user@cli", root.now()).unwrap(/* t */);
    assert_eq!(all.len(), 3, "the era and the two tools");
    assert_eq!(asks.len(), 1);
    let (mine, my_asks) = p.visible_to(&t1.actor, root.now()).unwrap(/* t */);
    assert_eq!(mine.len(), 1);
    assert_eq!(
        mine[0].subject,
        Subject::Tool(t1.id["tool:".len()..].to_string())
    );
    assert_eq!(my_asks.len(), 1);
    let (other, _) = p.visible_to(&t2.actor, root.now()).unwrap(/* t */);
    assert_eq!(other.len(), 1);
    assert!(other.iter().all(|g| g.subject != mine[0].subject));
    // a host actor sees the basic concession of the host — and no ask
    let (host, host_asks) = p.visible_to("homun:bot-7", root.now()).unwrap(/* t */);
    assert_eq!(host.len(), 1);
    assert!(host_asks.is_empty());
    // the read: the owner reads, a tool with leggi reads, one without does not
    let cell = root.cell("p");
    cell.put_note(&note("x"), "user@cli").unwrap(/* t */);
    cell.may_read("user@cli").unwrap(/* t */);
    cell.may_read(&t1.actor).unwrap(/* t */);
    cell.may_read(&t2.actor).unwrap(/* t */);
    cell.may_read("homun:bot-7").unwrap(/* t */);
    let err = cell.may_read("mcp:nobody").unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
}

/// v0.7.0 (tappa 3): the FACTORY. Every cell a root's factory opens comes
/// with the root's judge — opened, created, or the bare file of a copy that
/// joins — and the naked roads say what they are: `open_unjudged` and
/// `create_unjudged` judge nothing.
#[test]
fn the_factory_arms_every_cell_it_opens() {
    let root = Root::new();
    // «gestisci i permessi»: the basic concession is revoked
    let basic = root
        .set()
        .grants
        .iter()
        .find(|g| g.subject == Subject::HostAll)
        .map(|g| g.id.clone())
        .expect(/* the era */ "the basic concession");
    root.at(T0 + 1);
    root.with_registry(|r| {
        r.append(
            ActBody::Revoca {
                subject: "host:*".into(),
                cell: None,
                grant: Some(basic),
                note: String::new(),
            },
            &root.device,
        )
    })
    .unwrap(/* t */);
    let agent = "homun:bot-7";
    // the naked roads judge nothing — their name says so
    let naked = Cell::create_unjudged(&root.dir.path().join("nuda.sqlite"), "nuda", "user")
        .unwrap(/* t */);
    naked.put_note(&note("nessuno giudica"), agent).unwrap(/* t */);
    let opened_naked = Cell::open_unjudged(&root.dir.path().join("nuda.sqlite")).unwrap(/* t */);
    opened_naked.put_note(&note("ancora"), agent).unwrap(/* t */);
    // the factory: the creation asks `init`
    let cells = engramma_core::RootCells::new(root.path(), root.handle.as_judge());
    let path = cells.path("aperta");
    let err = cells.create(&path, "aperta", agent).err().expect(
        /* refused */ "a host actor that holds nothing does not create a cell",
    );
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    assert!(!path.exists(), "a refused creation leaves no file");
    let cell = cells.create(&path, "aperta", "user@cli").unwrap(/* t */);
    assert!(path.exists());
    // …and the open arms the judge on a cell that already exists
    drop(cell);
    let cell = cells.open_name("aperta").unwrap(/* t */);
    let err = cell.put_note(&note("rifiutata"), agent).unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    cell.put_note(&note("dalla persona"), "homun:user").unwrap(/* t */);
    // the bare file of a copy that joins: armed too
    let bare = cells.open_bare(&cells.path("copia")).unwrap(/* t */);
    let err = bare.put_note(&note("rifiutata"), agent).unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    // a name that is not a cell's is refused before any file is touched
    let err = cells
        .open_name("Non")
        .err()
        .expect(/* refused */ "a name that is not a cell's");
    assert!(matches!(err, CellError::Invalid(_)), "{err:?}");
    // the names of the root: the two cells of its folder, not a snapshot
    // (`nuda` lives at the root's top, outside `cells/`: not one of them)
    std::fs::write(
        root.path().join("cells").join("aperta-snap-7.sqlite"),
        b"not a cell",
    )
    .unwrap(/* t */);
    assert_eq!(
        cells.names().unwrap(/* t */),
        vec!["aperta".to_string(), "copia".to_string()]
    );
}

/// The judge reloads when the registry moves — from this process and from
/// another — and the file's stamp is what it watches.
#[test]
fn the_judge_follows_the_registry() {
    let root = Root::new();
    let cell = root.cell("p");
    cell.put_note(&note("uno"), "homun:bot-7").unwrap(/* t */);
    // another process revokes the basic concession: same file, other handle
    let basic = root
        .set()
        .grants
        .iter()
        .find(|g| g.subject == Subject::HostAll)
        .map(|g| g.id.clone())
        .unwrap(/* t */);
    let other_device = TestDevice::new();
    let mut other = GrantRegistry::open_with_clock(root.path(), || T0 + 50).unwrap(/* t */);
    // the other device must be able to sign: here it appends directly (a
    // local write of the same root — the CLI against the binding)
    other
        .append(
            ActBody::Revoca {
                subject: "host:*".into(),
                cell: None,
                grant: Some(basic),
                note: String::new(),
            },
            &other_device,
        )
        .unwrap(/* t */);
    // the stamp moved: the next write of the open cell sees the revoca
    let err = cell.put_note(&note("due"), "homun:bot-7").unwrap_err();
    assert!(matches!(err, CellError::NotGranted { .. }), "{err:?}");
    // the owner still writes; and the stamp moved again (this process
    // appended): the next judgment reloads without a stat
    cell.put_note(&note("tre"), "user@cli").unwrap(/* t */);
    let _ = other_device;
}

/// v0.7.0 (tappa 3): the reading of the tracts — `Set::permits`, what the
/// cells' derivation judges with at arrival — keeps the fixed rule BY
/// ITSELF: an agent never holds `gestisci` nor `condividi`, whatever a
/// tract says. No gate lets such a tract be born (`concedi` refuses the
/// two for an agent at the append and at the arrival); this one is built
/// by hand, the way a bug elsewhere would make it.
#[test]
fn the_tracts_reading_keeps_the_fixed_rule() {
    use engramma_core::grants::{Grant, Scope, Segment, Set};
    let impossible = Set {
        grants: vec![Grant {
            id: "01ARK0V2T9K3G5J7J2M9X1C4QE".to_string(),
            subject: Subject::Host("homun:story".into()),
            cell: None,
            segments: vec![Segment {
                start: 0,
                end: None,
                actions: vec![Action::Gestisci, Action::Condividi, Action::Scrivi],
                scope: Scope::All,
            }],
            answers: None,
            note: String::new(),
            until_ms: None,
        }],
        ..Set::default()
    };
    let actor = "homun:story";
    assert!(
        !impossible.permits(actor, "mem", Action::Gestisci, T0),
        "no tract gives an agent `gestisci`"
    );
    assert!(
        !impossible.permits(actor, "mem", Action::Condividi, T0),
        "nor `condividi`"
    );
    assert!(
        impossible.permits(actor, "mem", Action::Scrivi, T0),
        "the rest of the tract is read as it is"
    );
    assert!(
        impossible.permits("user", "mem", Action::Gestisci, T0),
        "the owner never asks"
    );
}

/// v0.7.0-beta.1, found by the CI's lock test: the file's freshness was
/// read from `path.exists()` BEFORE the schema's transaction, so a second
/// opener arriving between the creation of the empty file and the commit
/// read `meta` from a file without tables («no such table: meta») — and a
/// process killed in that window left an empty `grants.db` that no later
/// open could read. Freshness is now decided inside the write transaction.
#[test]
fn an_empty_grants_file_is_born_again_and_concurrent_opens_all_succeed() {
    // the empty file a killed first opener leaves behind
    let dir = common::test_dir();
    std::fs::write(dir.path().join("grants.db"), b"").unwrap(/* t */);
    let r = GrantRegistry::open(dir.path()).unwrap(/* t */);
    assert!(r.era_ms().unwrap(/* t */).is_none());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(r.path()).unwrap(/* t */).permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    drop(r);

    // many first openers on one fresh root, at once
    for _round in 0..20 {
        let dir = common::test_dir();
        let root = dir.path().to_path_buf();
        let barrier = Arc::new(std::sync::Barrier::new(8));
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let root = root.clone();
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    GrantRegistry::open(&root).map(|r| r.era_ms().is_ok())
                })
            })
            .collect();
        for h in handles {
            let opened = h.join().unwrap(/* t */);
            assert!(
                matches!(opened, Ok(true)),
                "a concurrent first open failed: {opened:?}"
            );
        }
    }
}

/// v0.7.0-beta.1, found by an outside review: the 0600 of `grants.db` (the
/// tool seeds live there) was set only by the opener that created the
/// tables, after the commit. A process killed in between, or a failed
/// chmod, left the file readable by others for good: no later open set it
/// again. Every open now tightens a file that is looser than 0600.
#[cfg(unix)]
#[test]
fn a_loose_grants_file_is_tightened_at_the_next_open() {
    use std::os::unix::fs::PermissionsExt;
    let dir = common::test_dir();
    let r = GrantRegistry::open(dir.path()).unwrap(/* t */);
    let path = r.path().to_path_buf();
    drop(r);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap(/* t */);
    let r = GrantRegistry::open(dir.path()).unwrap(/* t */);
    let mode = std::fs::metadata(r.path()).unwrap(/* t */).permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "the next open tightens a loose grants.db");
}

#[test]
fn legacy_retirement_rolls_back_revocations_if_the_last_write_fails() {
    let dir = common::test_dir();
    let signer = TestDevice::new();
    let mut reg = GrantRegistry::open(dir.path()).unwrap(/* t */);
    reg.open_the_era(&signer).unwrap(/* t */);
    let path = reg.path().to_owned();
    drop(reg);
    let db = rusqlite::Connection::open(&path).unwrap(/* t */);
    db.execute_batch("UPDATE meta SET value='1' WHERE key='schema_version';
        CREATE TRIGGER interrupt BEFORE INSERT ON meta WHEN NEW.key='retired'
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap(/* t */);
    drop(db);
    let before = engramma_core::blobs::hash_file(&path).unwrap(/* t */).0;
    assert!(matches!(
        GrantRegistry::open(dir.path()),
        Err(GrantsError::Refused(_))
    ));
    assert!(GrantRegistry::retire_legacy(dir.path(), "wrong", &signer, || Ok(())).is_err());
    let err = GrantRegistry::retire_legacy(dir.path(), &before, &signer, || Ok(())).unwrap_err();
    assert!(err.to_string().contains("interrupted"), "{err}");
    assert_eq!(
        before,
        engramma_core::blobs::hash_file(&path).unwrap(/* t */).0
    );
}

#[test]
fn pending_migration_and_missing_registry_do_not_bootstrap_existing_cells() {
    let dir = common::test_dir();
    let marker = dir.path().join(".migration-pending");
    std::fs::write(&marker, b"pending").unwrap(/* t */);
    assert!(matches!(
        GrantRegistry::open(dir.path()),
        Err(GrantsError::Refused(_))
    ));
    std::fs::remove_file(marker).unwrap(/* t */);
    std::fs::create_dir(dir.path().join("cells")).unwrap(/* t */);
    std::fs::write(dir.path().join("cells/default.sqlite"), b"existing").unwrap(/* t */);
    assert!(matches!(
        GrantRegistry::open(dir.path()),
        Err(GrantsError::Refused(_))
    ));
}

/// A version that does not load is asked again: the old one never passes
/// for the new one after the first refusal.
#[test]
fn a_failed_reload_is_tried_again_and_never_forgotten() {
    let w = Root::new();
    let broken = Arc::new(AtomicU64::new(0));
    let handle = PolicyHandle::with_clock(
        &w.dir.path().join("grants.db"),
        {
            let (registry, broken) = (Arc::clone(&w.registry), Arc::clone(&broken));
            move || {
                if broken.load(Ordering::SeqCst) == 1 {
                    return Err(engramma_core::GrantsError::Judge("broken".into()));
                }
                registry.lock().unwrap(/* t */).policy()
            }
        },
        || T0,
    )
    .unwrap(/* t */);
    handle.current().unwrap(/* t */);
    broken.store(1, Ordering::SeqCst);
    handle.mark_dirty();
    assert!(handle.current().is_err());
    assert!(handle.current().is_err(), "the second call refuses as well");
    broken.store(0, Ordering::SeqCst);
    handle.current().unwrap(/* t */);
}

/// Two calls reload at once and the older version arrives last: the newer
/// one, with its revocation, stays in force.
#[test]
fn a_slow_reload_never_puts_an_older_version_back() {
    let w = Root::new();
    let (started, wait_start) = std::sync::mpsc::channel::<()>();
    let (go, wait_go) = std::sync::mpsc::channel::<()>();
    let gate = Mutex::new(Some((started, wait_go)));
    let armed = Arc::new(AtomicU64::new(0));
    let handle = Arc::new(
        PolicyHandle::with_clock(
            &w.dir.path().join("grants.db"),
            {
                let (registry, armed) = (Arc::clone(&w.registry), Arc::clone(&armed));
                move || {
                    let policy = registry.lock().unwrap(/* t */).policy();
                    if armed.load(Ordering::SeqCst) == 1 {
                        // out of the lock before waiting: the other call
                        // passes by here too
                        let first = gate.lock().unwrap(/* t */).take();
                        if let Some((started, wait_go)) = first {
                            started.send(()).unwrap(/* t */);
                            wait_go
                                .recv_timeout(std::time::Duration::from_secs(30))
                                .unwrap(/* t */);
                        }
                    }
                    policy
                }
            },
            || T0,
        )
        .unwrap(/* t */),
    );
    handle.current().unwrap(/* t */);
    let old = handle.current().unwrap(/* t */).set().grants.len();
    armed.store(1, Ordering::SeqCst);
    handle.mark_dirty();
    let slow = {
        let handle = Arc::clone(&handle);
        std::thread::spawn(move || handle.current().unwrap(/* t */).set().grants.len())
    };
    wait_start.recv().unwrap(/* t */);
    let key = link(&w, "reader");
    w.with_registry(|r| {
        r.append(
            concedi(&key.id, Some("lavoro"), &[Action::Leggi], None),
            &w.device,
        )
        .unwrap(/* t */)
    });
    handle.mark_dirty();
    let new = handle.current().unwrap(/* t */).set().grants.len();
    assert_ne!(new, old);
    // marked again: the stamp is the one the slow call saw at its start
    handle.mark_dirty();
    go.send(()).unwrap(/* t */);
    assert_eq!(
        slow.join().unwrap(/* t */),
        new,
        "the slow call answers with the new one"
    );
    assert_eq!(handle.current().unwrap(/* t */).set().grants.len(), new);
}
