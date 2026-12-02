// SPDX-License-Identifier: Apache-2.0

//! v0.7.0 (tappa 2): the properties of the grants (DESIGN § 8.7), on
//! generated sets of acts.
//!
//! 1. **an agent never holds `gestisci`** — in the code, at the gate, and
//!    the schema refuses the text that would give it;
//! 2. **the judgment is a function of the set** — two registries receive
//!    the same acts in different orders: the same text, the same decisions;
//! 3. **restricting wins** over a concurrent grant — the oracle below,
//!    written from the acts, against the derivation and against Cedar;
//! 4. **the expiry does not come back with the clock** — through the
//!    segnaposto of a real cell;
//! 5. **the cache equals Cedar** — and both equal the oracle.
//!
//! The oracle is a second reading of the rule of § 8.7, written from the
//! raw acts: a concession W grants `a` at `t` when `t ≥ W.hlc`, `t` is
//! under its expiry, and every restriction that reaches it — named, or
//! key-wide and not seen — either has not started, or is a `restringi`
//! that keeps `a` and has not expired. It never looks at the segments the
//! derivation computes.

mod common;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::grants::Judge;
use engramma_core::grants::{
    Act, ActBody, ActKind, Action, GrantsError, Policy, derive, policy_text,
};
use engramma_core::{
    Cell, CellError, Confidence, GrantRegistry, PolicyHandle, Status, Subject, Verdict,
};
use proptest::prelude::*;
use time::OffsetDateTime;

use common::TestDevice;

/// A tiny deterministic generator (SplitMix64).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n as u64)).unwrap_or(0)
    }
    fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

const T0: u64 = 1_760_000_000_000;
const DAY: u64 = 86_400_000;
const CELLS: [&str; 2] = ["p", "q"];
const HOSTS: [&str; 3] = ["homun:bot-7", "homun:story", "cli-x"];
const AGENT_ACTIONS: [Action; 4] = [
    Action::Leggi,
    Action::Proponi,
    Action::Scrivi,
    Action::Cancella,
];

/// `tool:` and 64 hex digits: `aa…` for the tool 0, `bb…` for the tool 1.
fn tool_id(i: usize) -> String {
    let d = char::from(b'a' + u8::try_from(i).unwrap_or(0));
    format!("tool:{}", format!("{d}{d}").repeat(32))
}

fn ulid_at(ms: u64, n: u128) -> String {
    ulid::Ulid::from_parts(ms, n & 0x0000_0000_00FF_FFFF_FFFF_FFFF_FFFF).to_string()
}

fn hlc(ms: u64) -> engramma_core::hlc::Hlc {
    engramma_core::hlc::Hlc {
        physical_ms: ms,
        counter: 0,
        node: "prop".into(),
    }
}

/// A generated scenario: the acts, in a random order, signed by one device.
struct Scenario {
    acts: Vec<Act>,
}

#[allow(clippy::too_many_lines)]
fn scenario(seed: u64, forbidden_attempts: bool) -> Scenario {
    let mut r = Rng(seed | 1);
    let device = TestDevice::from_seed([u8::try_from(seed % 251).unwrap_or(1); 32]);
    let mut acts: Vec<(u64, u128, ActBody)> = Vec::new();
    // every tool is linked first, early
    for i in 0..3 {
        let ms = T0 + u64::try_from(r.below(3)).unwrap_or(0) * 1_000;
        acts.push((
            ms,
            u128::try_from(i).unwrap_or(0),
            ActBody::Collega {
                tool: tool_id(i),
                actor: format!("mcp:t{i}"),
                label: format!("tool {i}"),
                source: "stdio".into(),
                oauth_grant: None,
            },
        ));
    }
    let n = 1 + r.below(14);
    let mut concedi_ids: Vec<String> = Vec::new();
    let mut ask_ids: Vec<String> = Vec::new();
    for k in 0..n {
        let ms =
            T0 + u64::try_from(r.below(100)).unwrap_or(0) * DAY / 2 + u64::try_from(k).unwrap_or(0);
        let tag = u128::try_from(10 + k).unwrap_or(0);
        let subject = match r.below(8) {
            0..=4 => tool_id(r.below(3)),
            5..=6 => HOSTS[r.below(HOSTS.len())].to_string(),
            _ => "host:*".to_string(),
        };
        let cell = r.chance(40).then(|| CELLS[r.below(2)].to_string());
        let until = r
            .chance(40)
            .then(|| T0 + u64::try_from(5 + r.below(60)).unwrap_or(0) * DAY);
        let mut actions: Vec<Action> = AGENT_ACTIONS
            .iter()
            .copied()
            .filter(|_| r.chance(50))
            .collect();
        if actions.is_empty() {
            actions.push(AGENT_ACTIONS[r.below(4)]);
        }
        // some acts try to give what an agent never holds
        if forbidden_attempts && r.chance(25) {
            actions.push(if r.chance(50) {
                Action::Gestisci
            } else {
                Action::Condividi
            });
        }
        let kind = r.below(100);
        let body = match kind {
            0..=49 => ActBody::Concedi {
                subject,
                cell,
                actions,
                until_ms: until,
                seen: vec![],
                answers: None,
                note: String::new(),
            },
            50..=69 => {
                let grant = r.chance(50).then(|| {
                    concedi_ids
                        .get(r.below(concedi_ids.len().max(1)))
                        .cloned()
                        .unwrap_or_else(|| ulid_at(T0, u128::try_from(1_000 + k).unwrap_or(0)))
                });
                ActBody::Restringi {
                    subject,
                    cell,
                    grant,
                    actions: actions.into_iter().filter(|_| r.chance(60)).collect(),
                    until_ms: until,
                    note: String::new(),
                }
            }
            70..=84 => ActBody::Revoca {
                subject,
                cell,
                grant: r.chance(40).then(|| {
                    concedi_ids
                        .get(r.below(concedi_ids.len().max(1)))
                        .cloned()
                        .unwrap_or_else(|| ulid_at(T0, u128::try_from(2_000 + k).unwrap_or(0)))
                }),
                note: String::new(),
            },
            85..=92 => ActBody::Richiedi {
                subject,
                cell: CELLS[r.below(2)].to_string(),
                actions,
                until_ms: until,
                note: String::new(),
            },
            93..=96 => ActBody::Nega {
                grant: ask_ids
                    .get(r.below(ask_ids.len().max(1)))
                    .cloned()
                    .unwrap_or_else(|| ulid_at(T0, u128::try_from(3_000 + k).unwrap_or(0))),
                note: String::new(),
            },
            _ => {
                let i = r.below(3);
                ActBody::Collega {
                    tool: tool_id(i),
                    actor: format!("mcp:again-{i}"),
                    label: format!("tool {i} again"),
                    source: "manual".into(),
                    oauth_grant: None,
                }
            }
        };
        let id = ulid_at(ms, tag);
        if matches!(body, ActBody::Concedi { .. }) {
            concedi_ids.push(id.clone());
        }
        if matches!(body, ActBody::Richiedi { .. }) {
            ask_ids.push(id.clone());
        }
        acts.push((ms, tag, body));
    }
    // `seen`: every concession names a random subset of the other acts of
    // the same key — the concurrent model (a revoca the author had not
    // applied is a concurrent one)
    // the keys, with the instant: `seen` names what the author had APPLIED,
    // which the registry guarantees to be earlier in the total order
    let keys: Vec<(u64, String, String, Option<String>, ActKind)> = acts
        .iter()
        .map(|(ms, tag, b)| {
            (
                *ms,
                ulid_at(*ms, *tag),
                b.subject().unwrap_or_default().to_string(),
                b.cell().map(str::to_string),
                b.kind(),
            )
        })
        .collect();
    let mut out = Vec::with_capacity(acts.len());
    for (i, (ms, tag, mut body)) in acts.into_iter().enumerate() {
        if let ActBody::Concedi {
            subject,
            cell,
            seen,
            ..
        } = &mut body
        {
            let me = ulid_at(ms, tag);
            *seen = keys
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .filter(|(_, (kms, kid, _, _, _))| (*kms, kid.as_str()) < (ms, me.as_str()))
                .filter(|(_, (_, _, ks, kc, kind))| {
                    kind.is_a_grant_act()
                        && *ks == *subject
                        && (kc.is_none() || cell.is_none() || *kc == *cell)
                })
                .map(|(_, (_, kid, _, _, _))| kid.clone())
                .filter(|_| r.chance(50))
                .collect();
            seen.sort();
        }
        let id = ulid_at(ms, tag);
        let content = engramma_core::grants::registry::content_of(&id, &hlc(ms), &device.id, &body);
        out.push(Act {
            id,
            hlc: hlc(ms),
            body,
            by: device.id.clone(),
            sig: device.sign(content.as_bytes()),
        });
    }
    let mut acts = out;
    // a random order of arrival
    let len = acts.len();
    for i in (1..len).rev() {
        let j = r.below(i + 1);
        acts.swap(i, j);
    }
    Scenario { acts }
}

// ---------------------------------------------------------------------------
// the oracle
// ---------------------------------------------------------------------------

/// Does a restriction reach a concession and apply to it?
fn applies(w: &Act, r: &Act) -> bool {
    let (
        ActBody::Concedi {
            subject,
            cell,
            seen,
            ..
        },
        ActBody::Restringi {
            subject: rs,
            cell: rc,
            grant,
            ..
        }
        | ActBody::Revoca {
            subject: rs,
            cell: rc,
            grant,
            ..
        },
    ) = (&w.body, &r.body)
    else {
        return false;
    };
    let reaches = rs == subject && (rc.is_none() || cell.is_none() || rc == cell);
    reaches
        && (grant.as_deref() == Some(w.id.as_str()) || (grant.is_none() && !seen.contains(&r.id)))
}

/// The concession `w` grants `a` at `t` on `cell` (its own, when it has
/// one; any of its cells otherwise).
fn oracle_grants(w: &Act, a: Action, t: u64, cell: &str, all: &[Act]) -> bool {
    let ActBody::Concedi {
        actions, until_ms, ..
    } = &w.body
    else {
        return false;
    };
    if !actions.contains(&a) || t < w.ms() || until_ms.is_some_and(|u| t >= u) {
        return false;
    }
    all.iter().filter(|r| applies(w, r)).all(|r| {
        // a restriction on ANOTHER cell of an every-cell concession does
        // not reach this cell
        if r.body.cell().is_some_and(|rc| rc != cell) {
            return true;
        }
        if t < r.ms() {
            return true;
        }
        match &r.body {
            ActBody::Restringi {
                actions: keep,
                until_ms,
                ..
            } => keep.contains(&a) && until_ms.is_none_or(|u| t < u),
            _ => false,
        }
    })
}

fn oracle(acts: &[Act], actor: &str, cell: &str, a: Action, t: u64) -> bool {
    let subject = if let Some(id) = actor.strip_prefix("tool:") {
        Subject::Tool(id.to_string())
    } else if let Some(binding) = derive(acts).tool_of(actor, t) {
        Subject::Tool(
            binding
                .tool
                .strip_prefix("tool:")
                .unwrap_or_default()
                .to_string(),
        )
    } else if actor.starts_with("mcp:") {
        return false;
    } else {
        Subject::Host(actor.to_string())
    };
    if oracle_forbids(acts, &subject, cell, t) {
        return false;
    }
    // a host actor is covered by its own concessions and by the basic one
    let covers = |w: &Act| {
        let Some(s) = w.body.subject() else {
            return false;
        };
        let basic = matches!(&subject, Subject::Host(_)) && s == "host:*";
        s == subject.wire() || basic
    };
    acts.iter().any(|w| {
        covers(w) && w.body.cell().is_none_or(|c| c == cell) && oracle_grants(w, a, t, cell, acts)
    })
}

/// A revoca that names no concession of ONE actor forbids that actor on
/// its cell (every cell) from its HLC until the first later concession of
/// the key that saw it — over the basic concession of the host too: that is
/// how one host actor is removed alone. A revoca of `host:*` forbids no
/// single actor (it takes the basic concession away, nothing else).
fn oracle_forbids(acts: &[Act], subject: &Subject, cell: &str, t: u64) -> bool {
    acts.iter()
        .filter(|r| matches!(r.body, ActBody::Revoca { grant: None, .. }))
        .any(|r| {
            let (Some(rs), rc) = (r.body.subject(), r.body.cell()) else {
                return false;
            };
            if Subject::parse(rs).as_ref() != Some(subject)
                || rc.is_some_and(|c| c != cell)
                || t < r.ms()
            {
                return false;
            }
            let end = acts
                .iter()
                .filter(|w| {
                    matches!(w.body, ActBody::Concedi { .. })
                        && w.body.subject() == Some(rs)
                        && (rc.is_none() || w.body.cell().is_none() || w.body.cell() == rc)
                        && matches!(&w.body, ActBody::Concedi { seen, .. } if seen.contains(&r.id))
                        && w.ms() >= r.ms()
                })
                .map(|w| w.ms())
                .min();
            end.is_none_or(|e| t < e)
        })
}

fn is_agent(actor: &str) -> bool {
    !actor.ends_with(":user") && !actor.starts_with("user@") && actor != "user"
}

proptest! {
    /// **An agent never holds `gestisci`** (nor `condividi`), however the
    /// set is written: the gate refuses the act that tries, the schema
    /// refuses the text, and no agent — a tool by its id, by its alias, a
    /// host actor, one never seen — is ever permitted, at any instant.
    #[test]
    fn an_agent_never_holds_gestisci(seed in any::<u64>()) {
        an_agent_never_holds_gestisci_body(seed)
    }

    /// **The judgment is a function of the set**: two registries receive
    /// the same acts in two different orders of arrival — same text, same
    /// derived state, same decisions on a list of probes, whatever the
    /// order.
    #[test]
    fn the_judgment_is_a_function_of_the_set(seed in any::<u64>()) {
        the_judgment_is_a_function_of_the_set_body(seed)?;
    }

    /// **Restricting wins** over a concurrent grant: the oracle, written
    /// from the raw acts, against the derivation (the segments) and
    /// against Cedar.
    #[test]
    fn restricting_wins_over_a_concurrent_grant(seed in any::<u64>()) {
        restricting_wins_over_a_concurrent_grant_body(seed)?;
    }

    /// **The expiry does not come back with the clock**: a real cell, a
    /// tool with a concession that expires, a clock that walks at random
    /// (back too). Once a write is refused because the concession
    /// expired, no later write lands — the segnaposto holds it.
    #[test]
    fn expiry_does_not_come_back_with_the_clock(seed in any::<u64>()) {
        expiry_does_not_come_back_with_the_clock_body(seed)?;
    }

    /// **The cache equals Cedar**, and both equal the oracle: on
    /// generated sets, for every probe.
    #[test]
    fn the_cache_equals_cedar(seed in any::<u64>()) {
        the_cache_equals_cedar_body(seed)?;
    }
}

fn probes(r: &mut Rng) -> Vec<(String, String, Action, u64)> {
    let mut actors: Vec<String> = (0..3)
        .flat_map(|i| [tool_id(i), format!("mcp:t{i}"), format!("mcp:again-{i}")])
        .collect();
    actors.extend(HOSTS.iter().map(|h| h.to_string()));
    actors.push("mcp:never-linked".into());
    (0..40)
        .map(|_| {
            let t = T0 + u64::try_from(r.below(120)).unwrap_or(0) * DAY / 2;
            (
                r.pick(&actors).clone(),
                CELLS[r.below(2)].to_string(),
                Action::from_index(r.below(6)),
                t,
            )
        })
        .collect()
}

fn an_agent_never_holds_gestisci_body(seed: u64) {
    let sc = scenario(seed, true);
    let mut r = Rng(seed ^ 0xABCD);
    // the gate: every act that tries is refused in itself; the others enter
    let dir = common::test_dir();
    let mut reg = GrantRegistry::open_with_clock(dir.path(), || T0).unwrap(/* t */);
    // the signer of the scenario is a live member; nobody else is
    let members = common::LiveDevices(vec![sc.acts[0].by.clone()]);
    let mut entered = 0;
    for a in &sc.acts {
        match reg.arrive(a, &members) {
            Ok(_) => entered += 1,
            Err(GrantsError::Refused(w)) => assert!(w.contains("never holds"), "{w}"),
            Err(e) => panic!("{e}"),
        }
    }
    assert!(entered >= 3, "the three colleghe enter");
    // the text the set generates carries the two fixed forbids, validates,
    // and never gives gestisci or condividi to anyone but by the forbids
    let text = policy_text(&reg.set().unwrap(/* t */));
    assert!(text.contains("action == Engramma::Action::\"gestisci\""));
    assert!(text.contains("action == Engramma::Action::\"condividi\""));
    let p = Policy::build(&reg.acts().unwrap(/* t */)).unwrap(/* t */);
    // a hand-written policy that gives it does not pass
    for bad in [
        "permit(principal, action == Engramma::Action::\"gestisci\", resource);",
        "permit(principal in Engramma::Hosts::\"\", action == Engramma::Action::\"condividi\", resource);",
        "permit(principal == Engramma::Agent::\"homun:bot-7\", action == Engramma::Action::\"gestisci\", resource);",
    ] {
        let pset: cedar_policy::PolicySet = bad.parse().unwrap(/* t */);
        assert!(
            Policy::validate(&pset).is_err(),
            "the schema let it pass: {bad}"
        );
    }
    // the code: no agent, ever
    for (actor, cell, action, now) in probes(&mut r) {
        if matches!(action, Action::Gestisci | Action::Condividi) && is_agent(&actor) {
            match Judge::judge(&p, &actor, &cell, action, now).unwrap(/* t */) {
                Verdict::Refused { words, .. } => {
                    assert!(words.contains("fixed rule"), "{}", words)
                }
                other => panic!("{} {} {:?} {}: {:?}", actor, cell, action, now, other),
            }
        }
    }
}

fn the_judgment_is_a_function_of_the_set_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let sc = scenario(seed, false);
    let mut r = Rng(seed ^ 0x1234);
    let device = TestDevice::new();
    let members = common::LiveDevices(vec![sc.acts[0].by.clone(), device.id.clone()]);
    // two registries, two orders
    let a_dir = common::test_dir();
    let b_dir = common::test_dir();
    let mut a = GrantRegistry::open_with_clock(a_dir.path(), || T0).unwrap(/* t */);
    let mut b = GrantRegistry::open_with_clock(b_dir.path(), || T0).unwrap(/* t */);
    let rows: Vec<serde_json::Value> = sc.acts.iter().map(act_row).collect();
    a.arrive_rows(&rows, &members).unwrap(/* t */);
    let mut reversed = rows.clone();
    reversed.reverse();
    b.arrive_rows(&reversed, &members).unwrap(/* t */);
    let pa = a.policy().unwrap(/* t */);
    let pb = b.policy().unwrap(/* t */);
    prop_assert_eq!(pa.text(), pb.text());
    prop_assert_eq!(
        derive(&a.acts().unwrap(/* t */)),
        derive(&b.acts().unwrap(/* t */))
    );
    for (actor, cell, action, now) in probes(&mut r) {
        prop_assert_eq!(
            Judge::judge(pa.as_ref(), &actor, &cell, action, now).unwrap(/* t */),
            Judge::judge(pb.as_ref(), &actor, &cell, action, now).unwrap(/* t */),
            "{} {} {:?} {}",
            actor,
            cell,
            action,
            now
        );
    }
    prop_assert_eq!(reg_fingerprint(&a), reg_fingerprint(&b));
    Ok(())
}

fn act_row(a: &Act) -> serde_json::Value {
    serde_json::json!({
        "id": a.id,
        "hlc": a.hlc.to_string(),
        "body": serde_json::to_value(&a.body).unwrap(/* t */),
        "by": a.by,
        "sig": a.sig,
    })
}

fn reg_fingerprint(r: &GrantRegistry) -> String {
    r.acts().unwrap(/* t */).iter().map(|a| format!("{}:{}:{}", a.id, a.hlc, a.sig)).collect()
}

fn restricting_wins_over_a_concurrent_grant_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let sc = scenario(seed, false);
    let mut r = Rng(seed ^ 0x9876);
    let set = derive(&sc.acts);
    let p = Policy::build(&sc.acts).unwrap(/* t */);
    for (actor, cell, action, now) in probes(&mut r) {
        if matches!(action, Action::Gestisci | Action::Condividi) {
            continue;
        }
        let expected = oracle(&sc.acts, &actor, &cell, action, now);
        // Cedar says what the oracle says
        let got = p.judge_direct(&actor, &cell, action, now).unwrap(/* t */).permits();
        prop_assert_eq!(
            got,
            expected,
            "Cedar: {} {} {:?} {}",
            actor,
            cell,
            action,
            now
        );
        // and the segments say the same
        let subject = subject_of(&sc.acts, &actor, now);
        // the segments alone permit what the forbids may still refuse: a
        // permitted probe is always covered by a tract, and a refused one
        // is either covered by none or inside a forbid's window
        let by_segments = subject.clone().is_some_and(|s| {
            set.grants.iter().any(|g| {
                let mine = g.subject == s
                    || (matches!(&s, Subject::Host(_)) && g.subject == Subject::HostAll);
                mine && g.cell.as_deref().is_none_or(|c| c == cell)
                    && g.actions_at(now, Some(cell.as_str()))
                        .is_some_and(|acts| acts.contains(&action))
            })
        });
        let in_a_forbid = subject.clone().is_some_and(|s| {
            set.forbids.iter().any(|f| {
                f.subject == s
                    && f.cell.as_deref().is_none_or(|c| c == cell)
                    && f.start <= now
                    && f.end.is_none_or(|e| now < e)
            })
        });
        if expected {
            prop_assert!(
                by_segments && !in_a_forbid,
                "permitted without a tract, or inside a forbid: {} {} {:?} {}",
                actor,
                cell,
                action,
                now
            );
        } else {
            prop_assert!(
                !by_segments || in_a_forbid,
                "refused with a tract and no forbid: {} {} {:?} {}",
                actor,
                cell,
                action,
                now
            );
        }
    }
    // the tracts of a concession are disjoint in time AND cells: on a cell,
    // at an instant, at most one tract speaks
    for g in &set.grants {
        for (i, a) in g.segments.iter().enumerate() {
            for b in g.segments.iter().skip(i + 1) {
                let overlap =
                    a.start < b.end.unwrap_or(u64::MAX) && b.start < a.end.unwrap_or(u64::MAX);
                if overlap {
                    prop_assert!(
                        scopes_disjoint(&a.scope, &b.scope),
                        "two tracts of {} overlap: {:?} {:?} / {:?} {:?}",
                        g.id,
                        a.start,
                        a.scope,
                        b.start,
                        b.scope
                    );
                }
            }
        }
    }
    Ok(())
}

fn scopes_disjoint(a: &engramma_core::grants::Scope, b: &engramma_core::grants::Scope) -> bool {
    use engramma_core::grants::Scope;
    match (a, b) {
        (Scope::Only(x), Scope::Only(y)) => x != y,
        (Scope::Only(x), Scope::AllExcept(e)) | (Scope::AllExcept(e), Scope::Only(x)) => {
            e.contains(x)
        }
        _ => false,
    }
}

fn subject_of(acts: &[Act], actor: &str, now: u64) -> Option<Subject> {
    if let Some(id) = actor.strip_prefix("tool:") {
        return Some(Subject::Tool(id.to_string()));
    }
    if let Some(b) = derive(acts).tool_of(actor, now) {
        return Some(Subject::Tool(
            b.tool.strip_prefix("tool:").unwrap_or_default().to_string(),
        ));
    }
    if actor.starts_with("mcp:") {
        return None;
    }
    Some(Subject::Host(actor.to_string()))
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

fn expiry_does_not_come_back_with_the_clock_body(
    seed: u64,
) -> Result<(), proptest::test_runner::TestCaseError> {
    let mut r = Rng(seed ^ 0x5555);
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
    registry.lock().unwrap(/* t */).open_the_era(&device).unwrap(/* t */);
    let tool = registry.lock().unwrap(/* t */).link_tool("t1", "stdio", None, None, &device).unwrap(/* t */);
    // a concession that expires in 5–20 days
    let days = 5 + r.below(16);
    registry
        .lock()
        .unwrap(/* t */)
        .append(
            ActBody::Concedi {
                subject: tool.id.clone(),
                cell: Some("p".into()),
                actions: vec![Action::Scrivi],
                until_ms: Some(T0 + u64::try_from(days).unwrap_or(0) * DAY),
                seen: vec![],
                answers: None,
                note: String::new(),
            },
            &device,
        )
        .unwrap(/* t */);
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
    let cell = Cell::open_bare(&dir.path().join("p.sqlite")).unwrap(/* t */);
    let w = Arc::clone(&wall);
    cell.inject_clock(engramma_core::hlc::HlcClock::new("p000000000x", move || w.load(Ordering::SeqCst)))
        .unwrap(/* t */);
    cell.set_judge(handle.as_judge()).unwrap(/* t */);
    // the clock walks at random, back too; half-way it is set past the
    // expiry (the walk alone might never get there), then walks again
    let mut expired_seen = false;
    let mut now = T0;
    let until = T0 + u64::try_from(days).unwrap_or(0) * DAY;
    for step_i in 0..60 {
        if step_i == 30 {
            now = until + 1;
        } else {
            let step: i64 = (r.below(30 * 86_400) as i64 - 15 * 86_400) * 1_000;
            now = u64::try_from(i64::try_from(now).unwrap_or(0) + step).unwrap_or(T0);
        }
        wall.store(now, Ordering::SeqCst);
        match cell.put_note(&note("x"), &tool.actor) {
            Ok(()) if expired_seen => {
                panic!("a concession read expired came back with the clock (now {now})")
            }
            Ok(()) => {}
            Err(CellError::NotGranted { words, .. }) => {
                if words.contains("expired") {
                    expired_seen = true;
                }
            }
            Err(other) => panic!("{other:?}"),
        }
    }
    prop_assert!(
        expired_seen,
        "the walk never reached the expiry: the seed says little"
    );
    Ok(())
}

fn the_cache_equals_cedar_body(seed: u64) -> Result<(), proptest::test_runner::TestCaseError> {
    let sc = scenario(seed, false);
    let mut r = Rng(seed ^ 0xF00D);
    let p = Policy::build(&sc.acts).unwrap(/* t */);
    for (actor, cell, action, now) in probes(&mut r) {
        if matches!(action, Action::Gestisci | Action::Condividi) {
            continue;
        }
        let direct = p.judge_direct(&actor, &cell, action, now).unwrap(/* t */).permits();
        let cached = Judge::judge(&p, &actor, &cell, action, now).unwrap(/* t */).permits();
        let expected = oracle(&sc.acts, &actor, &cell, action, now);
        prop_assert_eq!(
            cached,
            direct,
            "cache vs Cedar: {} {} {:?} {}",
            actor,
            cell,
            action,
            now
        );
        prop_assert_eq!(
            direct,
            expected,
            "Cedar vs oracle: {} {} {:?} {}",
            actor,
            cell,
            action,
            now
        );
    }
    Ok(())
}
