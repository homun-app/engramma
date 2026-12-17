// SPDX-License-Identifier: Apache-2.0

//! v0.7.0: the OAuth grants of before become tools with their concessions
//! (DESIGN § 8.7, «La migrazione») — nobody re-does a connection. The
//! token keeps working; the concession says what the grant said; the
//! migration is idempotent; a dead grant brings nothing.

use engramma_core::cell::ops::Signer as _;
use engramma_core::grants::{Action, Judge};
use engramma_mcp::grants::{Grants, migrate_grants};
use engramma_mcp::oauth::{AuthRequest, OAuthStore, RequestStatus, SCOPE_PROPOSE};

fn request(client: &str, code: &str, cells: &[&str], write: &[&str], now: i64) -> AuthRequest {
    AuthRequest {
        handle: format!("handle-{code}"),
        approval_code: code.to_string(),
        client_id: client.to_string(),
        client_name: Some("Cursor".to_string()),
        redirect_uri: "https://cursor.sh/callback".to_string(),
        scopes: vec!["memory:read".to_string()],
        resource: None,
        code_challenge: "challenge".to_string(),
        state: None,
        offered_cells: cells.iter().map(|c| c.to_string()).collect(),
        offered_write: write.iter().map(|c| c.to_string()).collect(),
        status: RequestStatus::Pending,
        grant_id: None,
        created_at: now,
        expires_at: now + 600,
    }
}

#[test]
fn oauth_grants_become_tools_with_their_concessions() {
    let dir = tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .unwrap(/* t */);
    let root = dir.path();
    // the grants live ninety days from NOW: the registry ticks at the real clock
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let store = OAuthStore::open(&root.join("oauth.db")).unwrap(/* t */);
    // two live grants: one read-only on two cells, one with propose
    store
        .request_insert(&request("https://cursor.sh", "AAAA-2222", &["lavoro", "casa"], &[], now))
        .unwrap(/* t */);
    let read_only = store
        .request_approve("AAAA-2222", "cursor", &["lavoro".to_string(), "casa".to_string()], &["memory:read".to_string()], now)
        .unwrap(/* t */)
        .unwrap(/* t */);
    store
        .request_insert(&request("https://claude.ai", "BBBB-3333", &["progetti"], &["progetti"], now))
        .unwrap(/* t */);
    let proposing = store
        .request_approve("BBBB-3333", "claude", &["progetti".to_string()], &["memory:read".to_string(), SCOPE_PROPOSE.to_string()], now)
        .unwrap(/* t */)
        .unwrap(/* t */);
    // a revoked one brings nothing
    store
        .request_insert(&request("https://dead.app", "CCCC-4444", &["morto"], &[], now))
        .unwrap(/* t */);
    let dead = store
        .request_approve("CCCC-4444", "dead", &["morto".to_string()], &["memory:read".to_string()], now)
        .unwrap(/* t */)
        .unwrap(/* t */);
    store.grant_revoke(Some(&dead.id), now).unwrap(/* t */);

    let grants = Grants::open(root).unwrap(/* t */);
    let linked = {
        let mut reg = grants.registry.lock().unwrap(/* t */);
        migrate_grants(&store, &mut reg, grants.signer.as_ref(), now).unwrap(/* t */)
    };
    grants.handle.mark_dirty();
    {
        let reg = grants.registry.lock().unwrap();
        assert!(
            reg.matches_oauth("cursor", &read_only.client_id, &read_only.id)
                .unwrap()
        );
        assert!(
            !reg.matches_oauth("cursor", &proposing.client_id, &read_only.id)
                .unwrap()
        );
        assert!(
            !reg.matches_oauth("cursor", &read_only.client_id, &proposing.id)
                .unwrap()
        );
    }
    assert_eq!(linked.len(), 2, "the two live ones: {linked:?}");
    assert!(
        linked.iter().all(|l| l.tool.actor != "mcp:dead"),
        "{linked:?}"
    );

    let set = grants.registry.lock().unwrap(/* t */).set().unwrap(/* t */);
    // an instant after every act written (the registry ticks at the real clock)
    let now_ms = set.last_ms.unwrap(/* t */) + 1;
    // the read-only one: leggi on its two cells, nothing else
    let cursor = set
        .bindings
        .iter()
        .find(|b| b.actor == "mcp:cursor")
        .unwrap_or_else(|| panic!("cursor is bound: {:?}", set.bindings));
    let cursor_grants: Vec<_> = set
        .grants
        .iter()
        .filter(|g| g.subject.wire() == cursor.tool)
        .collect();
    assert_eq!(cursor_grants.len(), 2);
    for g in &cursor_grants {
        assert_eq!(
            g.actions_at(now_ms, g.cell.as_deref()).unwrap(/* t */),
            &[Action::Leggi]
        );
        assert_eq!(
            g.next_end_after(0, None),
            Some(read_only.absolute_expiry as u64 * 1000),
            "the grant's ninety days"
        );
        assert!(
            g.note.contains("migrated from the OAuth grant"),
            "{}",
            g.note
        );
    }
    // the proposing one: leggi and proponi, on its cell
    let claude = set.bindings.iter().find(|b| b.actor == "mcp:claude").unwrap(/* t */);
    let claude_grants: Vec<_> = set
        .grants
        .iter()
        .filter(|g| g.subject.wire() == claude.tool)
        .collect();
    assert_eq!(claude_grants.len(), 1);
    let mut actions =
        claude_grants[0].actions_at(now_ms, Some("progetti")).unwrap(/* t */).to_vec();
    actions.sort();
    assert_eq!(actions, [Action::Leggi, Action::Proponi]);
    assert_eq!(
        claude_grants[0].next_end_after(0, None),
        Some(proposing.absolute_expiry as u64 * 1000)
    );

    // the judge: the label reads what the grant let it read, nothing more
    let p = grants.handle.current().unwrap(/* t */);
    assert!(p.may_read("mcp:cursor", "lavoro", now_ms).unwrap(/* t */));
    assert!(p.may_read("mcp:cursor", "casa", now_ms).unwrap(/* t */));
    assert!(
        !p.may_read("mcp:cursor", "progetti", now_ms).unwrap(/* t */),
        "a cell outside the grant"
    );
    assert!(!p.judge("mcp:cursor", "lavoro", Action::Proponi, now_ms).unwrap(/* t */).permits());
    assert!(p.judge("mcp:claude", "progetti", Action::Proponi, now_ms).unwrap(/* t */).permits());
    assert!(!p.judge("mcp:claude", "progetti", Action::Scrivi, now_ms).unwrap(/* t */).permits());
    assert!(
        !p.may_read("mcp:dead", "morto", now_ms).unwrap(/* t */),
        "a dead grant is nobody"
    );
    // and when the ninety days are over, so is the concession
    let later = (proposing.absolute_expiry as u64 + 1) * 1000;
    assert!(!p.may_read("mcp:claude", "progetti", later).unwrap(/* t */));

    // idempotent: the second pass brings nothing
    let again = {
        let mut reg = grants.registry.lock().unwrap(/* t */);
        migrate_grants(&store, &mut reg, grants.signer.as_ref(), now).unwrap(/* t */)
    };
    assert!(again.is_empty(), "{again:?}");
    let set = grants.registry.lock().unwrap(/* t */).set().unwrap(/* t */);
    assert_eq!(
        set.grants
            .iter()
            .filter(|g| g.subject.wire() == cursor.tool)
            .count(),
        2
    );

    // the registry's chain verifies, and a peer with the device in its
    // list receives the whole set (the signatures were made by the device)
    grants.registry.lock().unwrap(/* t */).verify_chain().unwrap(/* t */);
    let peer_dir = tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .unwrap(/* t */);
    let mut peer = engramma_core::GrantRegistry::open(peer_dir.path()).unwrap(/* t */);
    // the device list of this root says who may sign: the device itself
    // (the sync crate answers `Members` from devices.db)
    let key = engramma_sync::device::DeviceKey::load_or_create(root).unwrap(/* t */);
    let devices = engramma_sync::registry::DeviceRegistry::open(root).unwrap(/* t */);
    if devices.live_members().unwrap(/* t */).is_empty() {
        devices.create_first(&key, "laptop").unwrap(/* t */);
    }
    assert_eq!(grants.signer.device_id(), key.device_id());
    let rows = grants.registry.lock().unwrap(/* t */).rows_json();
    assert_eq!(
        peer.arrive_rows(&rows, &devices).unwrap(/* t */),
        rows.len(),
        "every act arrives"
    );
    // and a stranger with the same words is refused: the signer is not a member
    let mut stranger = engramma_core::GrantRegistry::open(peer_dir.path()).unwrap(/* t */);
    let forged_dir = tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .unwrap(/* t */);
    let forged = engramma_mcp::grants::Grants::open(forged_dir.path()).unwrap(/* t */);
    let forged_rows = forged.registry.lock().unwrap(/* t */).rows_json();
    assert!(stranger.arrive_rows(&forged_rows, &devices).is_err());
    drop(stranger);
}

#[test]
fn stdio_cannot_adopt_an_oauth_identity() {
    let dir = tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let grants = Grants::open(root).unwrap();
    grants
        .registry
        .lock()
        .unwrap()
        .link_tool(
            "cursor",
            "oauth",
            Some("https://client.test"),
            Some("grant"),
            grants.signer.as_ref(),
        )
        .unwrap();
    assert!(
        engramma_mcp::MemoryServer::open(root, &[], &[], Some("cursor"), &root.join("missing.key"))
            .is_err()
    );
}

#[test]
fn failed_start_does_not_authorize_a_future_cell() {
    let dir = tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    let grants = Grants::open(root).unwrap();
    assert!(
        engramma_mcp::MemoryServer::open(
            root,
            &["missing".into()],
            &[],
            Some("cursor"),
            &root.join("missing.key")
        )
        .is_err()
    );
    assert!(grants.registry.lock().unwrap().tools().unwrap().is_empty());
}

#[test]
fn invalid_second_cell_leaves_no_partial_read_and_no_oauth_takeover() {
    let dir = tempfile::Builder::new()
        .prefix("engramma-test-")
        .tempdir()
        .unwrap();
    let grants = Grants::open(dir.path()).unwrap();
    let signer = grants.signer.as_ref();
    let mut reg = grants.registry.lock().unwrap();
    assert!(
        engramma_mcp::grants::link_stdio_tool(
            &mut reg,
            signer,
            "local",
            &["default".into(), "invalid/name".into()],
            &[],
            "test",
            "test"
        )
        .is_err()
    );
    assert!(
        !reg.set()
            .unwrap()
            .permits("mcp:local", "default", Action::Leggi, u64::MAX)
    );
    assert!(
        reg.link_tool("local", "oauth", Some("other"), None, signer)
            .is_err()
    );
}
