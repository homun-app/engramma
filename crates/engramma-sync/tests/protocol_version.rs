// SPDX-License-Identifier: Apache-2.0

//! v0.6.4 (D4): the rules version rides the ALPN. A peer that speaks
//! other materialization rules is refused BEFORE a single operation
//! moves, and the dialer says it plainly: `PeerOutdated`, the device to
//! upgrade — `PEER_OUTDATED` on the JS side.
//!
//! v0.6.11 (K1): the rules are 6 now — the purge takes the purged note,
//! its family and every REFERENCE to it, never another note's own
//! content (the v0.6.10 rule let the purge of an old note take away the
//! new one a supersede had created). A derivation change: rules 5
//! against rules 6 derive different states from the same operations,
//! and must refuse each other.
//!
//! v0.6.12 (L1): the rules are 7 now — **the frozen prefix is
//! immutable**: a rematerialization never deletes or rewrites a version
//! row born at or below the cut, a purge-dominated half still records
//! the photograph of the pre-state it observed (another note's history
//! is that note's own content), the rematerialization anchor is the
//! first above-cut operation in TOTAL order that photographed the note,
//! and a shared cell refuses an arrival that falls inside the frozen
//! prefix. Rules 7 against rules 8 derive different states from the
//! same operations, and must refuse each other.
//!
//! v0.6.14 (N1, N2): the rules are 9 now — the `restore` brings the
//! CONTENT of a version back and leaves the state (rules 8 wrote the
//! state too: a note closed with no closing row), and a compaction cut
//! only goes forward (above a cut that went back, the reconstruction
//! derived another state). Rules 8 against rules 9 derive different
//! states from the same operations, and must refuse each other.
//!
//! v0.6.22: the rules are 10 now — an operation that arrives loses only
//! the effect the context does not allow (never the text), and the rule
//! of the lapide in the total order holds for a header-only patch and a
//! `set_status` too. Rules 9 against rules 10 derive different states
//! from the same operations, and must refuse each other. The number is
//! the engine's (`engramma_core::DERIVED_RULES`): the ALPN carries it.
//!
//! v0.6.23: the rules are 11 now — the winner among the heads of a note
//! is the strongest line (a write that leans on the human's word carries
//! it: an agent's rewrite over the visible human text no longer loses to
//! a hand that text had beaten), and a refusal that stands is the lapide
//! of its proposal whatever lapide came after it. Rules 10 against rules
//! 11 derive different states from the same operations, and must refuse
//! each other.
//!
//! v0.7.0: the rules are 13 now — the state of a cell is a function of
//! its operations AND of the acts of the grants that touch it (DESIGN
//! § 8.7): the grants reconcile in the session BEFORE the cells, and a
//! peer of before the v0.7.0 sends none. Rules 12 against rules 13 must
//! refuse each other.
//!
//! v0.6.24: the rules are 12 now — the state of the target of an annulled
//! decision is what its own operations give (never the photograph the
//! decision took: a proposal that went back to the queue stayed
//! `active`, with no decision after its entry); a cancel of a decision
//! that lost the total order moves nothing; a closing written over a
//! lapide does not reopen it; and a note comes back from the bin to the
//! state it had before the lapide. Rules 11 against rules 12 derive
//! different states from the same operations, and must refuse each other.

use engramma_sync::device::DeviceKey;
use engramma_sync::protocol::{self, PROTOCOL_VERSION, connect};
use engramma_sync::relay::RelayChoice;
use engramma_sync::serve::PeerAddr;

/// The old rules' ALPN — what a v0.6.24 device still speaks (it holds no
/// projection of the grants and derives every operation as written: rules
/// 12 against rules 13 derive different states from the same operations,
/// and must refuse each other).
const V12_ALPN: &[u8] = b"engramma/sync/12";

fn unhex32(s: &str) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (i, chunk) in s.as_bytes().chunks(2).enumerate() {
        let hi = (chunk[0] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (chunk[1] as char).to_digit(16).unwrap_or(0) as u8;
        out[i] = (hi << 4) | lo;
    }
    out
}

/// Two endpoints on loopback, one per rules version: the v13 dialer
/// against a v12 answerer. The handshake dies at the ALPN, the error is
/// `PeerOutdated` naming the device, and not one frame moved.
#[tokio::test]
async fn a_peer_of_the_old_rules_is_refused_before_any_exchange() {
    assert_eq!(
        protocol::ALPN,
        b"engramma/sync/13",
        "this build speaks rules 13"
    );
    assert_eq!(PROTOCOL_VERSION, 13);

    let key_old = DeviceKey::from_seed([7_u8; 32]);
    let key_new = DeviceKey::from_seed([9_u8; 32]);
    // the OLD rules' endpoint: the ALPN of the v0.6.23 era, nothing else
    let ep_old = engramma_sync::relay::bind(
        &key_old,
        "127.0.0.1:0",
        V12_ALPN,
        &RelayChoice::Disabled,
    )
    .await
    .unwrap(/* test-only */);
    let ep_new = engramma_sync::relay::bind(
        &key_new,
        "127.0.0.1:0",
        protocol::ALPN,
        &RelayChoice::Disabled,
    )
    .await
    .unwrap(/* test-only */);

    // the OLD side answers its own era's handshakes: the refusal below
    // is about the rules, not about a dead endpoint
    let accept_old = {
        let ep = ep_old.clone();
        tokio::spawn(async move {
            while let Some(incoming) = ep.accept().await {
                // the handshake itself dies on the ALPN mismatch — the
                // error lands on BOTH sides
                let _ = incoming.await;
            }
        })
    };
    let old_addr = ep_old.addr();

    // the protocol's own connect: the handshake dies at the ALPN
    let refused = connect(&ep_new, old_addr.clone()).await;
    assert!(refused.is_err(), "a v12 answerer refuses a v13 dialer");

    // the service's dial says WHO: PeerOutdated names the device
    let peer = PeerAddr {
        device: "il-mac-del-2026".into(),
        node_id: *old_addr.id.as_bytes(),
        relay: String::new(),
        addrs: old_addr
            .addrs
            .iter()
            .map(|sa| sa.to_string())
            .collect::<Vec<_>>(),
    };
    let err = peer.dial(&ep_new).await.unwrap_err(/* test-only: must fail */);
    match &err {
        engramma_sync::Error::PeerOutdated(who) => {
            assert_eq!(who, "il-mac-del-2026", "the device to upgrade is named");
        }
        other => panic!("the ALPN refusal must be PeerOutdated, got {other:?}"),
    }
    // and the same text the JS side will see
    assert!(err.to_string().contains("peer outdated"));
    accept_old.abort();
}

/// A v13 answerer receives a v13 dialer and the session proceeds past the
/// hello: the version check holds when the rules agree (the full
/// exchange is e2e's own; here the handshake itself is the point).
#[tokio::test]
async fn the_same_rules_still_shake_hands() {
    let key_a = DeviceKey::from_seed([1_u8; 32]);
    let key_b = DeviceKey::from_seed([2_u8; 32]);
    let ep_a = engramma_sync::relay::bind(
        &key_a,
        "127.0.0.1:0",
        protocol::ALPN,
        &RelayChoice::Disabled,
    )
    .await
    .unwrap(/* test-only */);
    let ep_b = engramma_sync::relay::bind(
        &key_b,
        "127.0.0.1:0",
        protocol::ALPN,
        &RelayChoice::Disabled,
    )
    .await
    .unwrap(/* test-only */);
    let addr_a = ep_a.addr();
    let accept_a = {
        let ep = ep_a.clone();
        tokio::spawn(async move {
            while let Some(incoming) = ep.accept().await {
                // hold the connection; the exchange is e2e's own business
                let _ = incoming.await;
            }
        })
    };
    // B connects to A: the handshake succeeds — same rules
    let conn = connect(&ep_b, addr_a).await;
    assert!(
        conn.is_ok(),
        "two endpoints of today's rules shake hands: {conn:?}"
    );
    let _ = unhex32("00");
    accept_a.abort();
}

/// v0.6.22 (D4): the ALPN carries the number the ENGINE holds — the
/// version of the rules the derived state is a projection of
/// (`engramma_core::DERIVED_RULES`; the row of `meta` that says under
/// which rules a cell was derived carries it too). Bumping one without
/// the other falls here: the sync, the mailbox and the hello speak the
/// same number.
#[test]
fn the_alpn_carries_the_rules_the_engine_derives_under() {
    let n = engramma_core::DERIVED_RULES;
    assert_eq!(protocol::ALPN, format!("engramma/sync/{n}").as_bytes());
    assert_eq!(
        engramma_sync::mailbox::MAILBOX_ALPN,
        format!("engramma/mailbox/{n}").as_bytes()
    );
    assert_eq!(
        engramma_sync::mailbox_net::MAILBOX_NET_ALPN,
        format!("engramma/mailbox/{n}").as_bytes()
    );
    assert_eq!(PROTOCOL_VERSION, u64::from(n));
}
