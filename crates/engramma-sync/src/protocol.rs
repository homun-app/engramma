// SPDX-License-Identifier: Apache-2.0

//! The sync protocol over iroh (v0.6, P5; rules v2 in v0.6.4, D4). ALPN
//! `engramma/sync/2`: the ALPN IS the version of the MATERIALIZATION
//! RULES — a v0.6.4 device and a v0.6.3 one derive different states from
//! the same set of operations, so they must not exchange a single one.
//! The ALPN refuses the handshake before any frame, and the dialer maps
//! the refusal to `PEER_OUTDATED` (the device to upgrade is named). At
//! acceptance the caller's iroh id must be the TRANSPORT key of a live
//! device of the list — otherwise the connection closes before any
//! exchange. A session: protocol version, the device list reconciled
//! FIRST, then per shared cell a negentropy (RBSR) reconciliation over
//! `(hlc.physical_ms, id32)` and the missing envelopes in both
//! directions, and the ack that moves the stable frontier (P1.6).
//!
//! The wire is length-prefixed JSON frames over iroh bidirectional
//! streams: small, debuggable, and inside QUIC's own encryption — the
//! envelopes' seal exists for the RELAY and the blind mailbox, not for
//! the peer.

use iroh::endpoint::Connection;
use iroh::{Endpoint, EndpointAddr};
use serde_json::{Value, json};

use engramma_core::GrantRegistry;

use crate::device::DeviceKey;
use crate::keystore::KeyStore;
use crate::registry::DeviceRegistry;
use crate::{Error, Result};

/// The ALPN of the sync protocol — and the version of the
/// materialization rules (v0.6.4, D4; v0.6.5 brings the 3, v0.6.7 the
/// 4, v0.6.10 the 5, v0.6.11 the 6, v0.6.12 the 7): every change of
/// the derivation bumps it, and peers on different versions refuse
/// each other before a single operation moves. The v0.6.13 changes
/// (M1): **the anchor is the whole object** — a reconstruction restores
/// the queue row, the registry rows and the new side's `supersedes`
/// rows at the state the cut left before replaying the tail (the
/// v0.6.12 rules deleted them whole, and a row born at or below the
/// cut never came back: a cancelled agent correction could turn
/// `Active` again), and the purge of a closer reopens the old side the
/// same way the whole-log replay leaves it. Rules 7 against rules 8
/// derive different states from the same operations, and must refuse
/// each other.
///
/// v0.6.14: the rules are 9 now — the `restore` brings the CONTENT of a
/// version back and leaves the state (rules 8 wrote the state too), and
/// the cut of a compaction only goes forward (the reconstruction above a
/// cut that went back derived another state). Rules 8 against rules 9
/// derive different states from the same operations, and must refuse
/// each other.
///
/// v0.6.22: the rules are 10 now — an operation that arrives loses only
/// the effect the context does not allow (never the text), and the rule
/// of the lapide in the total order holds for a header-only patch and a
/// `set_status` too. Rules 9 against rules 10 derive different states
/// from the same operations, and must refuse each other. The number is
/// the engine's (`engramma_core::DERIVED_RULES`, the version of the rules
/// the derived state is a projection of): `tests/protocol_version.rs`
/// holds the two together.
///
/// v0.6.23: the rules are 11 now — the winner among the heads of a note
/// is the strongest line (a write that leans on the human's word carries
/// it), and a refusal that stands is the lapide of its proposal whatever
/// lapide came after. Rules 10 against rules 11 derive different states
/// from the same operations, and must refuse each other.
///
/// v0.6.24: the rules are 12 now — the state of a target is what its own
/// operations give, never the photograph a decision took of it (an
/// annulled closing is a dominated half, and a cancel writes nothing on
/// the target); a cancel of a decision that lost the total order moves
/// nothing; a closing written over a lapide does not reopen it; and a
/// note comes back from the bin to the state it had before the lapide.
/// Rules 11 against rules 12 derive different states from the same
/// operations, and must refuse each other.
///
/// v0.7.0: the rules are 13 now — the state of a cell is a function of
/// its operations AND of the acts of the grants that touch it: an
/// operation of an agent, from the era on, is judged at its HLC (DESIGN
/// § 8.7). The grants reconcile in the session BEFORE the cells, and a
/// peer of before the v0.7.0 sends none — it must not receive a single
/// operation, or it would derive a state of its own. Rules 12 against
/// rules 13 must refuse each other.
/// v0.7.7: the rules are 14 now — `document` and `passage` note types and
/// `Documents` cells (`init.cell_kind`). A peer on rules 13 cannot parse
/// `document` or `passage` notes and derives different edges, so rules 13
/// against rules 14 must refuse each other before a single operation moves.
pub const ALPN: &[u8] = b"engramma/sync/14";
/// The protocol version this build speaks (kept in the hello as a
/// belt-and-braces check: the ALPN already gates the rules).
pub const PROTOCOL_VERSION: u64 = 14;
/// A message is at most 1 MiB.
pub const MAX_MESSAGE: usize = 1024 * 1024;

fn b64(data: &[u8]) -> String {
    use base64ct::{Base64UrlUnpadded as B64, Encoding};
    B64::encode_string(data)
}

fn unb64(text: &str) -> Result<Vec<u8>> {
    use base64ct::{Base64UrlUnpadded as B64, Encoding};
    B64::decode_vec(text).map_err(|e| Error::Malformed(format!("bad base64: {e}")))
}

fn sync_id_json(id: &[u8]) -> Value {
    Value::Array(id.iter().map(|b| Value::from(*b)).collect())
}

fn sync_id_of(v: &Value) -> Result<Vec<u8>> {
    v.get("sync_id")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .map(|b| b as u8)
                .collect()
        })
        .ok_or_else(|| Error::Malformed("message misses sync_id".into()))
}

/// One cell this device shares: the driver's hooks. `ids` are
/// `(hlc_ms, content_hash)` — the immutable wire identity.
pub trait SyncedCell: Send + Sync {
    /// The cell's opaque sync id.
    fn sync_id(&self) -> Vec<u8>;
    /// The local head seq (the frontier's ack).
    fn head_seq(&self) -> i64;
    /// Every local operation identity.
    fn ids(&self) -> Vec<(u64, [u8; 32])>;
    /// The sealed envelope of an id the peer needs: (epoch, nonce, ct).
    fn envelope_of(&self, id32: &[u8; 32]) -> Option<(u64, Vec<u8>, Vec<u8>)>;
    /// Ingest a received envelope. `id32` is the operation id the frame
    /// named — the seal's AAD bound envelope and id together, and the
    /// identity inside must be that very id.
    fn ingest(&self, epoch: u64, id32: &[u8; 32], nonce: &[u8], ct: &[u8]) -> Result<()>;
    /// v0.7.0 (DESIGN § 8.7): the grants of the root have just reconciled
    /// — BEFORE the cells exchange — and the cell brings its projection of
    /// the acts to the new version: every operation this session delivers
    /// is judged under the set in force. A cell that cannot follow fails
    /// the session before a single operation moves.
    fn grants_arrived(&self) -> Result<()> {
        Ok(())
    }
}

/// A session's per-cell summary.
#[derive(Debug, Clone, Default)]
pub struct CellReport {
    /// The cell's sync id.
    pub sync_id: Vec<u8>,
    /// Envelopes sent.
    pub sent: usize,
    /// Envelopes received and ingested.
    pub received: usize,
    /// Envelopes refused at the gate (a refusal is an event, not an error:
    /// the session goes on).
    pub refused: usize,
    /// Operations this side could NOT seal or prove (R4): they never left,
    /// and each is an event — never silence.
    pub unsent: usize,
    /// The frontier head after the session.
    pub head: i64,
}

/// What a session did.
#[derive(Debug, Clone, Default)]
pub struct SessionReport {
    /// One row per shared cell.
    pub cells: Vec<CellReport>,
}

/// Everything a session needs.
pub struct SessionCtx<'a> {
    /// The registry (devices.db).
    pub registry: &'a DeviceRegistry,
    /// v0.7.0 (DESIGN § 8.7): the grants (grants.db). They reconcile in
    /// the session AFTER the devices — who may sign an act is current
    /// then — and BEFORE the cells.
    pub grants: &'a std::sync::Mutex<GrantRegistry>,
    /// The epoch keys.
    pub keys: KeyStore<'a>,
    /// This device's key.
    pub device: &'a DeviceKey,
    /// The shared cells.
    pub cells: Vec<&'a dyn SyncedCell>,
}

/// Bind the sync endpoint: our TRANSPORT key and the one relay-aware
/// builder of the sync road (R2) — see [`crate::relay`].
///
/// # Errors
/// [`Error::Io`] when iroh cannot bind.
pub async fn bind_endpoint(
    key: &DeviceKey,
    bind: &str,
    choice: &crate::relay::RelayChoice,
) -> Result<Endpoint> {
    crate::relay::bind(key, bind, ALPN, choice).await
}

/// Connect to a peer.
///
/// # Errors
/// [`Error::Io`] on connection failure.
pub async fn connect(endpoint: &Endpoint, addr: EndpointAddr) -> Result<Connection> {
    endpoint
        .connect(addr, ALPN)
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e.to_string())))
}

/// The gate every accepted connection passes FIRST (minaccia 3): the
/// caller's iroh id must be a live device's transport key.
///
/// # Errors
/// [`Error::Registry`] when the caller is unknown or removed.
pub fn authorize(caller_transport: &[u8; 32], registry: &DeviceRegistry) -> Result<String> {
    let caller_hex = crate::device::hex(caller_transport);
    registry
        .live_members()?
        .iter()
        .find_map(|m| {
            if m.transport == caller_hex {
                Some(m.device.clone())
            } else {
                None
            }
        })
        .ok_or_else(|| Error::Registry("the caller's transport key is not a live device's".into()))
}

async fn send_frame(conn: &Connection, msg: &Value) -> Result<()> {
    if std::env::var("ENGRAMMA_TRACE").is_ok() {
        eprintln!("> {:?}", msg.get("kind").and_then(Value::as_str));
    }
    let bytes = msg.to_string();
    let body = bytes.as_bytes();
    if body.len() > MAX_MESSAGE {
        return Err(Error::Malformed("message too large".into()));
    }
    let mut frame = (body.len() as u32).to_be_bytes().to_vec();
    frame.extend_from_slice(body);
    // one UNIDIRECTIONAL stream per frame, finished at once: the frame
    // travels with its FIN (the transport flushes the data with it), and
    // no unused halves exist to reset in-flight data
    let mut send = conn.open_uni().await.map_err(io_err)?;
    send.write_all(&frame)
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    send.finish()
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    Ok(())
}

async fn recv_frame(conn: &Connection) -> Result<Value> {
    let mut recv = conn.accept_uni().await.map_err(io_err)?;
    if std::env::var("ENGRAMMA_TRACE").is_ok() {
        eprintln!("< (uni)");
    }
    let mut len_buf = [0_u8; 4];
    recv.read_exact(&mut len_buf)
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len > MAX_MESSAGE {
        return Err(Error::Malformed("message too large".into()));
    }
    let mut buf = vec![0_u8; len];
    recv.read_exact(&mut buf)
        .await
        .map_err(|e| Error::Io(std::io::Error::other(e)))?;
    // consume the FIN: only a stream the receiver saw closed frees the
    // sender's open-stream budget — without this the second session of a
    // daemon wedges forever on `accept` (found by the C4 measure, which
    // waits for the SECOND write)
    let _ = recv.read_to_end(1).await;
    serde_json::from_slice(&buf).map_err(|e| Error::Malformed(format!("bad frame: {e}")))
}

fn trace() -> bool {
    std::env::var("ENGRAMMA_TRACE").is_ok()
}

fn io_err(e: impl std::fmt::Display) -> Error {
    Error::Io(std::io::Error::other(e.to_string()))
}

/// v0.7.0: our grants as they travel (each act carries its signature).
fn grants_rows(grants: &std::sync::Mutex<GrantRegistry>) -> Vec<Value> {
    grants.lock().map(|g| g.rows_json()).unwrap_or_default()
}

/// v0.7.0: their grants, verified against the device list — which has
/// just reconciled, so a removed device's act is refused here.
fn arrive_grants(ctx: &SessionCtx<'_>, rows: Option<&Value>) -> Result<()> {
    let Some(rows) = rows.and_then(Value::as_array) else {
        return Ok(());
    };
    let mut grants = ctx
        .grants
        .lock()
        .map_err(|_| Error::Malformed("grants lock poisoned".into()))?;
    grants
        .arrive_rows(rows, ctx.registry)
        .map_err(|e| Error::Registry(e.to_string()))?;
    Ok(())
}

/// Run one full session as the INITIATOR (we connected out).
///
/// # Errors
/// Any protocol error.
pub async fn run_initiator(conn: Connection, ctx: &SessionCtx<'_>) -> Result<SessionReport> {
    let mut report = SessionReport::default();
    run_initiator_into(conn, ctx, &mut report).await?;
    Ok(report)
}

/// The initiator's session, counted IN PLACE (the twin of
/// [`run_answerer_into`]): `report` holds what landed even when the
/// session fails after it.
///
/// # Errors
/// Any protocol error — `report` holds what happened before it.
pub async fn run_initiator_into(
    conn: Connection,
    ctx: &SessionCtx<'_>,
    report: &mut SessionReport,
) -> Result<()> {
    // 1. hello: version, device, our registry rows
    send_frame(
        &conn,
        &json!({
            "kind": "hello", "version": PROTOCOL_VERSION,
            "device": ctx.device.device_id(),
            "registry": ctx.registry.rows_json(),
            "grants": grants_rows(ctx.grants),
        }),
    )
    .await?;
    if trace() {
        eprintln!("I: hello sent");
    }
    // 2. their registry rows (the answerer validates nothing of ours: every
    //    row carries its signature) and their device id
    let answer = recv_frame(&conn).await?;
    if trace() {
        eprintln!("I: registry received");
    }
    if answer.get("kind").and_then(Value::as_str) != Some("registry") {
        return Err(Error::Malformed("expected the registry answer".into()));
    }
    ctx.registry
        .arrive_rows(answer["ops"].as_array().unwrap_or(&Vec::new()))?;
    // v0.7.0: their grants, after their devices (a peer of before the
    // v0.7.0 sends none: nothing arrives) — and BEFORE the cells, which
    // follow the new version of the set (tappa 3)
    arrive_grants(ctx, answer.get("grants"))?;
    for cell in ctx.cells.iter() {
        cell.grants_arrived()?;
    }
    // the epoch-key wraps addressed to US (a rotation reaches everyone
    // through the sessions: the remover wraps for every live device)
    if let Some(peer) = answer.get("device").and_then(Value::as_str) {
        send_wraps(&conn, ctx, peer).await?;
        if trace() {
            eprintln!("I: wraps sent");
        }
        recv_wraps(&conn, ctx).await?;
        if trace() {
            eprintln!("I: wraps received");
        }
    }
    // 3. every shared cell: offer, reconcile, exchange envelopes
    for cell in ctx.cells.iter().copied() {
        report.cells.push(CellReport {
            sync_id: cell.sync_id(),
            ..CellReport::default()
        });
        let row = report.cells.last_mut().expect(/* just pushed */ "the row");
        let exchanged = cell_exchange_initiator(&conn, cell, row).await;
        row.head = cell.head_seq();
        exchanged?;
    }
    // 4. ack: the heads we now hold (the frontier's ack)
    send_frame(
        &conn,
        &json!({
            "kind": "ack",
            "cells": ctx.cells.iter().map(|c| json!({
                "sync_id": sync_id_json(&c.sync_id()),
                "head": c.head_seq(),
            })).collect::<Vec<_>>(),
        }),
    )
    .await?;
    let _ = recv_frame(&conn).await; // their ack, or the stream's end
    Ok(())
}

/// Run one full session as the ANSWERER: the caller was authorized at
/// acceptance.
///
/// # Errors
/// Any protocol error.
pub async fn run_answerer(conn: Connection, ctx: &SessionCtx<'_>) -> Result<SessionReport> {
    let mut report = SessionReport::default();
    run_answerer_into(conn, ctx, &mut report).await?;
    Ok(report)
}

/// The answerer's session, counted IN PLACE: what was ingested is in
/// `report` the moment it is on disk, so a session that fails AFTER the
/// envelopes landed (a receipt or the ack that cannot leave, the peer
/// gone mid-exchange) still says what it brought. The caller reads the
/// report whatever the result: the rows are on disk either way, and the
/// arrivals a UI waits for must not vanish with the error.
///
/// # Errors
/// Any protocol error — `report` holds what happened before it.
pub async fn run_answerer_into(
    conn: Connection,
    ctx: &SessionCtx<'_>,
    report: &mut SessionReport,
) -> Result<()> {
    let hello = recv_frame(&conn).await?;
    if hello.get("kind").and_then(Value::as_str) != Some("hello") {
        return Err(Error::Malformed("expected hello first".into()));
    }
    let version = hello.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version != PROTOCOL_VERSION {
        return Err(Error::Malformed(format!(
            "protocol version {version} is not {PROTOCOL_VERSION}"
        )));
    }
    if trace() {
        eprintln!("A: hello ricevuto");
    }
    ctx.registry
        .arrive_rows(hello["registry"].as_array().unwrap_or(&Vec::new()))?;
    // v0.7.0: their grants, after their devices — and before the cells
    // follow the new version of the set (tappa 3)
    arrive_grants(ctx, hello.get("grants"))?;
    for cell in ctx.cells.iter() {
        cell.grants_arrived()?;
    }
    send_frame(
        &conn,
        &json!({"kind": "registry", "device": ctx.device.device_id(),
                "ops": ctx.registry.rows_json(),
                "grants": grants_rows(ctx.grants)}),
    )
    .await?;
    // the epoch-key wraps addressed to US
    if let Some(peer) = hello.get("device").and_then(Value::as_str) {
        send_wraps(&conn, ctx, peer).await?;
        recv_wraps(&conn, ctx).await?;
    }
    for cell in ctx.cells.iter().copied() {
        report.cells.push(CellReport {
            sync_id: cell.sync_id(),
            ..CellReport::default()
        });
        let row = report.cells.last_mut().expect(/* just pushed */ "the row");
        let exchanged = cell_exchange_answerer(&conn, cell, row).await;
        row.head = cell.head_seq();
        exchanged?;
    }
    // our ack closes the session; theirs closes ours
    send_frame(
        &conn,
        &json!({
            "kind": "ack",
            "cells": ctx.cells.iter().map(|c| json!({
                "sync_id": sync_id_json(&c.sync_id()),
                "head": c.head_seq(),
            })).collect::<Vec<_>>(),
        }),
    )
    .await?;
    let _ = recv_frame(&conn).await; // their ack, or the stream's end
    Ok(())
}

async fn cell_exchange_initiator(
    conn: &Connection,
    cell: &dyn SyncedCell,
    row: &mut CellReport,
) -> Result<()> {
    let mut_cell = cell; // one exchange, one driver
    if trace() {
        eprintln!("I: my ids {}", mut_cell.ids().len());
    }
    let mut neg = Reconciler::initiator(mut_cell.ids())?;
    let query = neg.initiate()?;
    send_frame(
        conn,
        &json!({"kind": "cell_offer", "sync_id": sync_id_json(&mut_cell.sync_id()),
                 "epoch": 0, "query": b64(&query)}),
    )
    .await?;
    let answer = recv_frame(conn).await?;
    if trace() {
        eprintln!("I: cell_answer received");
    }
    let reply = unb64(answer["reply"].as_str().unwrap_or(""))?;
    let outcome = neg.reconcile_as_initiator(&reply)?;
    if trace() {
        eprintln!(
            "I: reconciliation — have {} need {}",
            outcome.have.len(),
            outcome.need.len()
        );
    }
    let mut result = outcome;
    let limit = round_limit(&answer);
    for _ in 1..limit {
        // Preserve the two-frame bulk budget. Continue narrowing sparse
        // differences instead of restarting their comparison every pass.
        let Some(query) = result.next_query() else {
            break;
        };
        send_frame(
            conn,
            &json!({"kind": "cell_query", "sync_id": sync_id_json(&mut_cell.sync_id()),
                     "query": b64(&query)}),
        )
        .await?;
        let answer = recv_frame(conn).await?;
        let reply = unb64(answer["reply"].as_str().unwrap_or(""))?;
        result.extend(neg.reconcile_as_initiator(&reply)?);
    }
    finish_initiator_exchange(conn, mut_cell, result.have, result.need, row).await
}

/// The initiator's tail after the RBSR math: ask for what we lack, send
/// what they lack, one lot at a time with a receipt each.
async fn finish_initiator_exchange(
    conn: &Connection,
    mut_cell: &dyn SyncedCell,
    have: Vec<[u8; 32]>,
    my_need: Vec<[u8; 32]>,
    row: &mut CellReport,
) -> Result<()> {
    for chunk in my_need.chunks(64) {
        send_frame(
            conn,
            &json!({"kind": "need", "sync_id": sync_id_json(&mut_cell.sync_id()),
                     "ids": chunk.iter().map(|id| b64(id)).collect::<Vec<_>>()}),
        )
        .await?;
        let lot = recv_frame(conn).await?;
        if trace() {
            eprintln!("I: lot received");
        }
        if let Some(envs) = lot["envs"].as_array() {
            for env in envs {
                let epoch = env["epoch"].as_u64().unwrap_or(0);
                let Some(id) = unb64(env["id"].as_str().unwrap_or(""))
                    .ok()
                    .and_then(|v| <[u8; 32]>::try_from(v).ok())
                else {
                    row.refused += 1;
                    continue;
                };
                let nonce = unb64(env["nonce"].as_str().unwrap_or(""))?;
                let ct = unb64(env["ct"].as_str().unwrap_or(""))?;
                match mut_cell.ingest(epoch, &id, &nonce, &ct) {
                    Ok(()) => row.received += 1,
                    // a refusal is an event, not an error: the session goes
                    // on and the summary carries it
                    Err(e) if refusal(&e) => row.refused += 1,
                    Err(e) => return Err(e),
                }
            }
        }
    }
    for chunk in have.chunks(64) {
        let envs: Vec<Value> = chunk
            .iter()
            .filter_map(|id| {
                mut_cell.envelope_of(id).map(|(epoch, nonce, ct)| {
                    json!({"id": b64(id), "epoch": epoch,
                               "nonce": b64(&nonce), "ct": b64(&ct)})
                })
            })
            .collect();
        // R4: what did not seal is counted, never dropped in silence
        row.unsent += chunk.len() - envs.len();
        let count = envs.len();
        send_frame(
            conn,
            &json!({"kind": "envelopes", "sync_id": sync_id_json(&mut_cell.sync_id()),
                     "envs": envs}),
        )
        .await?;
        row.sent += count;
        let _ = recv_frame(conn).await; // the receipt
    }
    Ok(())
}

/// Is this error a gate refusal (count and go on) rather than a failure
/// (abort the session)? The gate refuses without note text; a broken
/// envelope, an unknown epoch and a stranger's signature are all refusals.
fn refusal(e: &Error) -> bool {
    matches!(
        e,
        Error::Registry(_) | Error::Malformed(_) | Error::BadKey | Error::BadSignature
    )
}

/// One cell's exchange as the answerer, counted into `row` as it goes.
async fn cell_exchange_answerer(
    conn: &Connection,
    cell: &dyn SyncedCell,
    row: &mut CellReport,
) -> Result<()> {
    let mut_cell = cell;
    let offer = recv_frame(conn).await?;
    if offer.get("kind").and_then(Value::as_str) != Some("cell_offer") {
        return Err(Error::Malformed("expected a cell offer".into()));
    }
    if trace() {
        eprintln!("A: cell_offer ricevuto");
    }
    let query = unb64(offer["query"].as_str().unwrap_or(""))?;
    // the honest RBSR answer: negentropy's reply over OUR items — the
    // initiator's math on it decides who sends what
    let mut neg = Reconciler::responder(mut_cell.ids())?;
    if trace() {
        eprintln!("A: ids letti ({})", mut_cell.ids().len());
    }
    let mut reply = neg.reconcile_as_responder(&query)?;
    for round in 1..=MAX_ROUNDS {
        send_frame(
            conn,
            &json!({"kind": "cell_answer", "sync_id": sync_id_of(&offer)?,
                     "multi_round": true, "reply": b64(&reply)}),
        )
        .await?;
        let next = recv_frame(conn).await?;
        match next.get("kind").and_then(Value::as_str) {
            Some("cell_query") if round < MAX_ROUNDS => {
                let query = unb64(next["query"].as_str().unwrap_or(""))?;
                reply = neg.reconcile_as_responder(&query)?;
                continue;
            }
            Some("cell_query") => {
                return Err(Error::Malformed("too many reconciliation rounds".into()));
            }
            Some("need") => serve_need(conn, mut_cell, &next, row).await?,
            Some("envelopes") => ingest_envelopes(conn, mut_cell, &next, row).await?,
            // The final ack can arrive immediately on an identical set.
            _ => return Ok(()),
        }
        break;
    }
    while let Ok(msg) = recv_frame(conn).await {
        match msg.get("kind").and_then(Value::as_str) {
            Some("need") => serve_need(conn, mut_cell, &msg, row).await?,
            Some("envelopes") => ingest_envelopes(conn, mut_cell, &msg, row).await?,
            _ => break,
        }
    }
    Ok(())
}

/// Serve one need lot: the envelopes of the ids we hold, and the count of
/// what could not be sealed (R4 — never silence).
async fn serve_need(
    conn: &Connection,
    cell: &dyn SyncedCell,
    msg: &Value,
    row: &mut CellReport,
) -> Result<()> {
    let ids: Vec<[u8; 32]> = msg["ids"]
        .as_array()
        .unwrap_or(&Vec::new())
        .iter()
        .filter_map(|x| unb64(x.as_str()?).ok())
        .filter_map(|v| <[u8; 32]>::try_from(v).ok())
        .collect();
    let envs: Vec<Value> = ids
        .iter()
        .filter_map(|id| {
            cell.envelope_of(id).map(|(epoch, nonce, ct)| {
                json!({"id": b64(id), "epoch": epoch,
                           "nonce": b64(&nonce), "ct": b64(&ct)})
            })
        })
        .collect();
    // what could not be sealed never leaves, whatever the send does
    row.unsent += ids.len() - envs.len();
    let count = envs.len();
    send_frame(
        conn,
        &json!({"kind": "envelopes", "sync_id": msg["sync_id"].clone(), "envs": envs}),
    )
    .await?;
    row.sent += count;
    Ok(())
}

/// Ingest one envelope lot, with the receipt. Each ingested or refused
/// envelope is counted into `row` AS IT HAPPENS: the rows are on disk
/// before the receipt is sent, and a receipt that cannot leave must not
/// erase them from the report.
async fn ingest_envelopes(
    conn: &Connection,
    cell: &dyn SyncedCell,
    msg: &Value,
    row: &mut CellReport,
) -> Result<()> {
    if let Some(envs) = msg["envs"].as_array() {
        for env in envs {
            let epoch = env["epoch"].as_u64().unwrap_or(0);
            let Some(id) = unb64(env["id"].as_str().unwrap_or(""))
                .ok()
                .and_then(|v| <[u8; 32]>::try_from(v).ok())
            else {
                row.refused += 1;
                continue;
            };
            let nonce = unb64(env["nonce"].as_str().unwrap_or(""))?;
            let ct = unb64(env["ct"].as_str().unwrap_or(""))?;
            match cell.ingest(epoch, &id, &nonce, &ct) {
                Ok(()) => row.received += 1,
                Err(e) if refusal(&e) => row.refused += 1,
                Err(e) => return Err(e),
            }
        }
    }
    send_frame(conn, &json!({"kind": "receipt"})).await?;
    Ok(())
}

/// Send every epoch-key wrap this root holds FOR one peer device (each wrap
/// carries its own epoch; a rotation reaches everyone through the sessions).
async fn send_wraps(conn: &Connection, ctx: &SessionCtx<'_>, peer: &str) -> Result<()> {
    let mut frames: Vec<Value> = Vec::new();
    for cell in &ctx.cells {
        let sync_id = cell.sync_id();
        let Ok(id) = <[u8; 32]>::try_from(sync_id.as_slice()) else {
            continue;
        };
        // every epoch's wraps for this peer
        let mut pairs = Vec::new();
        for epoch in ctx.keys.epochs_of(&id)?.into_iter().rev() {
            for (for_device, wrapped) in ctx.keys.wraps_for(&id, epoch)? {
                if for_device == peer {
                    pairs.push(json!({"epoch": epoch, "wrapped": b64(&wrapped)}));
                }
            }
        }
        if !pairs.is_empty() {
            frames.push(json!({"sync_id": sync_id_json(&sync_id), "wraps": pairs}));
        }
    }
    send_frame(conn, &json!({"kind": "keys", "for": peer, "cells": frames})).await
}

/// Receive and apply the peer's wraps: each opens with THIS device's HPKE
/// secret and lands in the keystore.
async fn recv_wraps(conn: &Connection, ctx: &SessionCtx<'_>) -> Result<()> {
    let Ok(msg) = recv_frame(conn).await else {
        return Ok(());
    };
    if msg.get("kind").and_then(Value::as_str) != Some("keys") {
        return Ok(()); // an old peer sends none: not an error
    }
    let secret = ctx.device.hpke_secret();
    for cell in msg["cells"].as_array().unwrap_or(&Vec::new()) {
        let Some(id_vec) = sync_id_of(cell).ok() else {
            continue;
        };
        let Ok(sync_id) = <[u8; 32]>::try_from(id_vec) else {
            continue;
        };
        for wrap in cell["wraps"].as_array().unwrap_or(&Vec::new()) {
            let epoch = wrap["epoch"].as_u64().unwrap_or(0);
            let Ok(wrapped) = unb64(wrap["wrapped"].as_str().unwrap_or("")) else {
                continue;
            };
            if let Ok(key) = crate::crypto::unwrap_key(&wrapped, &sync_id, epoch, &secret) {
                ctx.keys
                    .store_wrap(&sync_id, epoch, &ctx.device.device_id(), &wrapped)?;
                ctx.keys.store_key(&sync_id, epoch, &key)?;
            }
        }
    }
    Ok(())
}

/// negentropy (RBSR) over `(hlc_ms, id32)` items, frame limit 64 KiB.
pub struct Reconciler {
    inner: negentropy::Negentropy<'static, negentropy::NegentropyStorageVector>,
}

impl Reconciler {
    /// The initiator's side.
    ///
    /// # Errors
    /// [`Error::Malformed`] on storage failure.
    pub fn initiator(items: Vec<(u64, [u8; 32])>) -> Result<Self> {
        let mut storage = negentropy::NegentropyStorageVector::new();
        for (ts, id) in items {
            storage
                .insert(ts, negentropy::Id::from_byte_array(id))
                .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        }
        storage
            .seal()
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        let inner = negentropy::Negentropy::owned(storage, 64 * 1024)
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        Ok(Self { inner })
    }

    /// The responder's side.
    ///
    /// # Errors
    /// [`Error::Malformed`] on storage failure.
    pub fn responder(items: Vec<(u64, [u8; 32])>) -> Result<Self> {
        let mut storage = negentropy::NegentropyStorageVector::new();
        for (ts, id) in items {
            storage
                .insert(ts, negentropy::Id::from_byte_array(id))
                .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        }
        storage
            .seal()
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        let inner = negentropy::Negentropy::owned(storage, 64 * 1024)
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        Ok(Self { inner })
    }

    /// The initial message.
    ///
    /// # Errors
    /// [`Error::Malformed`] on protocol failure.
    pub fn initiate(&mut self) -> Result<Vec<u8>> {
        self.inner
            .initiate()
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))
    }

    /// The responder's answer.
    ///
    /// # Errors
    /// [`Error::Malformed`] on protocol failure.
    pub fn reconcile_as_responder(&mut self, query: &[u8]) -> Result<Vec<u8>> {
        self.inner
            .reconcile(query)
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))
    }

    /// The initiator's math over the responder's reply: which ids do I
    /// HAVE that the responder needs (send them) and which do I NEED (ask).
    ///
    /// # Errors
    /// [`Error::Malformed`] on protocol failure.
    pub fn reconcile_as_initiator(&mut self, reply: &[u8]) -> Result<ReconcileOutcome> {
        let mut have: Vec<negentropy::Id> = Vec::new();
        let mut need: Vec<negentropy::Id> = Vec::new();
        let out = self
            .inner
            .reconcile_with_ids(reply, &mut have, &mut need)
            .map_err(|e| Error::Malformed(format!("negentropy: {e}")))?;
        let to32 = |v: Vec<negentropy::Id>| -> Vec<[u8; 32]> {
            v.into_iter()
                .filter_map(|id| <[u8; 32]>::try_from(id.as_ref().to_vec()).ok())
                .collect()
        };
        Ok(ReconcileOutcome {
            second: out,
            have: to32(have),
            need: to32(need),
        })
    }
}

// A beta.3 answerer only understands one follow-up query. Unknown fields
// in a cell_answer are ignored by older initiators.
const MAX_ROUNDS: usize = 16;

fn round_limit(answer: &Value) -> usize {
    if answer["multi_round"].as_bool() == Some(true) {
        MAX_ROUNDS
    } else {
        2
    }
}

impl ReconcileOutcome {
    fn next_query(&mut self) -> Option<Vec<u8>> {
        if self.have.len() + self.need.len() >= 2048 {
            return None;
        }
        self.second.take()
    }

    fn extend(&mut self, more: Self) {
        self.have.extend(more.have);
        self.need.extend(more.need);
        self.second = more.second;
    }
}

/// What the initiator's RBSR math produced: the optional second-round
/// query, the ids the responder needs (we send them), the ids we need.
pub struct ReconcileOutcome {
    /// The second-round query, when one round did not settle it.
    pub second: Option<Vec<u8>>,
    /// The ids the responder lacks: we send these envelopes.
    pub have: Vec<[u8; 32]>,
    /// The ids we lack: we ask for these.
    pub need: Vec<[u8; 32]>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sparse_differences_continue_only_with_a_capable_answerer() -> Result<()> {
        let items: Vec<_> = (0..20_000_u64)
            .map(|i| {
                let mut id = [0; 32];
                id[..8].copy_from_slice(&i.to_be_bytes());
                (i, id)
            })
            .collect();
        let subset: Vec<_> = items.iter().copied().filter(|(i, _)| i % 10 != 0).collect();
        let missing: Vec<_> = items
            .iter()
            .filter(|(i, _)| i % 10 == 0)
            .map(|(_, id)| *id)
            .collect();
        let compare = |limit: usize| -> Result<Vec<[u8; 32]>> {
            let mut a = Reconciler::initiator(subset.clone())?;
            let mut b = Reconciler::responder(items.clone())?;
            let answer = b.reconcile_as_responder(&a.initiate()?)?;
            let mut result = a.reconcile_as_initiator(&answer)?;
            for _ in 1..limit {
                let Some(query) = result.next_query() else {
                    break;
                };
                result.extend(a.reconcile_as_initiator(&b.reconcile_as_responder(&query)?)?);
            }
            result.need.sort_unstable();
            Ok(result.need)
        };
        let legacy = round_limit(&json!({"kind":"cell_answer"}));
        assert_eq!(legacy, 2);
        assert!(compare(legacy)?.len() < missing.len());
        assert_eq!(compare(round_limit(&json!({"multi_round":true})))?, missing);
        Ok(())
    }

    /// A cell that takes every envelope: the gate is not under test here,
    /// the COUNT is.
    struct Takes;

    impl SyncedCell for Takes {
        fn sync_id(&self) -> Vec<u8> {
            vec![7; 32]
        }
        fn head_seq(&self) -> i64 {
            0
        }
        fn ids(&self) -> Vec<(u64, [u8; 32])> {
            Vec::new()
        }
        fn envelope_of(&self, _: &[u8; 32]) -> Option<(u64, Vec<u8>, Vec<u8>)> {
            None
        }
        fn ingest(&self, _: u64, _: &[u8; 32], _: &[u8], _: &[u8]) -> Result<()> {
            Ok(())
        }
    }

    /// The envelopes land, THEN the receipt cannot leave (the connection is
    /// gone): the row still says what landed. Before, the count lived in a
    /// local returned only on success — the session's error erased the
    /// arrivals the rows on disk had already made true, and the service
    /// never announced them (the macOS CI's `B never said the arrival`).
    #[tokio::test]
    async fn a_receipt_that_cannot_leave_keeps_the_count_of_what_landed() {
        let dir = || tempfile::Builder::new().prefix("engramma-test-").tempdir();
        let dir_a = dir().unwrap(/* t */);
        let dir_b = dir().unwrap(/* t */);
        let key_a = DeviceKey::load_or_create(dir_a.path()).unwrap(/* t */);
        let key_b = DeviceKey::load_or_create(dir_b.path()).unwrap(/* t */);
        let off = crate::relay::RelayChoice::Disabled;
        let ep_a = bind_endpoint(&key_a, "127.0.0.1:0", &off).await.unwrap(/* t */);
        let ep_b = bind_endpoint(&key_b, "127.0.0.1:0", &off).await.unwrap(/* t */);
        let addr_a = ep_a.addr();
        let accept = tokio::spawn(async move {
            let incoming = ep_a.accept().await.expect(/* one */ "a caller");
            (incoming.await.unwrap(/* t */), ep_a)
        });
        let _dialer = connect(&ep_b, addr_a).await.unwrap(/* t */);
        let (conn, _ep_a) = accept.await.unwrap(/* t */);
        // the answerer's side is gone before the receipt
        conn.close(0_u32.into(), b"gone");
        let env = json!({"id": b64(&[1; 32]), "epoch": 0, "nonce": b64(&[0; 24]), "ct": b64(b"x")});
        let lot = json!({"kind": "envelopes", "envs": [env.clone(), env]});
        let mut row = CellReport::default();
        let out = ingest_envelopes(&conn, &Takes, &lot, &mut row).await;
        assert!(out.is_err(), "the receipt cannot leave a closed connection");
        assert_eq!(row.received, 2, "what landed is counted all the same");
    }
}
