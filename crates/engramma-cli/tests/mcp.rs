// SPDX-License-Identifier: Apache-2.0

//! Integration test for `engramma mcp`: spawn the real binary and speak
//! JSON-RPC over stdio (initialize → tools/list → tools/call), including the
//! check that a cell not named in `--cells` is unreachable even when the tool
//! is called with its name.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};

use engramma_core::format::{At, Lang, Note, NoteType};
use engramma_core::{Cell, Confidence, Status};

struct Mcp {
    child: Child,
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Mcp {
    fn send(&mut self, line: &str) {
        let stdin = self
            .child
            .stdin
            .as_mut()
            .expect(/* test-only */ "stdin open");
        stdin.write_all(line.as_bytes()).unwrap(/* test-only */);
        stdin.write_all(b"\n").unwrap(/* test-only */);
        stdin.flush().unwrap(/* test-only */);
    }

    /// Read one JSON-RPC response with the given id (skipping notifications).
    fn read_response(&mut self, id: i64) -> serde_json::Value {
        let stdout = self.child.stdout.as_mut().expect(/* test-only */ "stdout");
        let mut reader = BufReader::new(stdout);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for response {id}"
            );
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap(/* test-only */);
            assert!(n > 0, "server closed stdout");
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: serde_json::Value = serde_json::from_str(trimmed).unwrap(/* test-only */);
            if v.get("id").and_then(serde_json::Value::as_i64) == Some(id) {
                return v;
            }
        }
    }
}

fn plain_note(title: &str, body: &str) -> Note {
    let t = time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap(/* t */);
    Note {
        id: engramma_core::id::new_ulid().unwrap(/* t */),
        note_type: NoteType::Person,
        title: Some(title.to_string()),
        body: body.to_string(),
        tags: vec![],
        scope: None,
        lang: Some(Lang::It),
        source: "user".into(),
        confidence: Confidence::Stated,
        status: Status::Active,
        valid_from: None,
        valid_to: None,
        supersedes: vec![],
        created_at: At(t),
        updated_at: At(t),
        extensions: vec![],
    }
}

fn make_cell(dir: &std::path::Path, name: &str, body: &str) -> Note {
    let cell =
        Cell::create_unjudged(&dir.join(format!("{name}.sqlite")), name, "test").unwrap(/* t */);
    let note = plain_note(name, body);
    cell.put_note(&note, "test").unwrap(/* t */);
    note
}

fn spawn(root: &std::path::Path, cells: &str) -> Mcp {
    let child = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .args(["mcp", "--root"])
        .arg(root)
        .args(["--cells", cells])
        .args(["--actor","reader"]).arg("--agent-key").arg(common::provision(root,"reader",cells,""))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap(/* test-only */);
    Mcp { child }
}

/// v0.6.18 (F4): the write surface — `--write <cell> --actor <name>` — for
/// the tests of the auto reviewer.
impl Mcp {
    fn spawn_with_write(root: &std::path::Path, cells: &str, actor: &str) -> Mcp {
        let child = Command::new(env!("CARGO_BIN_EXE_engramma"))
            .args(["mcp", "--root"])
            .arg(root)
            .args(["--cells", cells, "--write", cells, "--actor", actor])
            .arg("--agent-key").arg(common::provision(root,actor,cells,cells))
        .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(/* test-only */);
        Mcp { child }
    }
}

fn cell_root(root: &std::path::Path) -> std::path::PathBuf {
    std::fs::create_dir_all(root.join("cells")).unwrap(/* t */);
    root.join("cells")
}

#[test]
fn mcp_stdio_roundtrip_and_isolation() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    let note = make_cell(
        &cells,
        "famiglia",
        "Fabio ha traslocato a [[Milano]] con [[Giulia]].",
    );
    // a quarantined web rumour about Fabio: invisible to the whole server
    let rumour = {
        let cell = Cell::open_unjudged(&cells.join("famiglia.sqlite")).unwrap(/* t */);
        let mut n = plain_note(
            "voce dal web",
            "Si dice che [[Fabio]] sia campione di crossfit.",
        );
        n.confidence = Confidence::External;
        n.status = Status::Quarantined;
        n.source = "import:web".into();
        cell.put_note(&n, "test").unwrap(/* t */);
        n
    };
    // a second cell that is NOT exposed
    make_cell(&cells, "segreta", "Nota riservata su [[Torino]].");

    let mut mcp = spawn(dir.path(), "famiglia");

    // initialize
    mcp.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0.0"}}}"#);
    let init = mcp.read_response(1);
    assert!(
        init["result"]["serverInfo"]["name"]
            .as_str()
            .is_some_and(|n| n == "engramma"),
        "{init}"
    );
    // read-only: the instructions say nothing of proposing, not even where
    // a «remember» goes — that is for the servers that accept proposals
    let instructions = init["result"]["instructions"].as_str().unwrap_or_default();
    assert!(
        instructions.starts_with("Read-only access"),
        "{instructions}"
    );
    assert!(
        !instructions.contains("When you propose a memory")
            && !instructions.contains("asks you to remember something"),
        "{instructions}"
    );
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    // tools/list: exactly the five read-only tools
    mcp.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#);
    let list = mcp.read_response(2);
    let tools: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|t| t["name"].as_str().unwrap(/* t */).to_string())
        .collect();
    // tools/list returns them in the router's (alphabetical) order
    let mut sorted = tools.clone();
    sorted.sort();
    assert_eq!(tools, sorted);
    assert_eq!(
        sorted,
        vec![
            "memory_get",
            "memory_grants",
            "memory_neighbors",
            "memory_request_grant",
            "memory_search",
            "memory_tags",
            "memory_timeline"
        ]
    );

    // tools/call memory_search
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"cell": "famiglia", "query": "traslocato"}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(3);
    let text = res["result"]["content"][0]["text"]
        .as_str()
        .unwrap(/* t */);
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap(/* t */);
    let hits = parsed["hits"].as_array().unwrap(/* t */);
    assert!(!hits.is_empty(), "{parsed}");
    assert_eq!(
        hits[0]["note"]["id"].as_str().unwrap(/* t */),
        note.id.to_string()
    );
    assert!(hits[0]["explain"]["source"].as_str().is_some());
    // v0.2.1: every search hit carries support ("strong" here: a text match
    // confirms it); the tool description tells the model what "weak" means
    assert_eq!(hits[0]["explain"]["support"].as_str(), Some("strong"));
    let search_desc = list["result"]["tools"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .find(|t| t["name"] == "memory_search")
        .and_then(|t| t["description"].as_str())
        .unwrap_or_default()
        .to_string();
    assert!(
        search_desc.contains("weak") && search_desc.contains("verify"),
        "the description must explain the weak signal: {search_desc}"
    );

    // an unexposed cell is unreachable even when named explicitly
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"cell": "segreta", "query": "Torino"}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(4);
    assert!(
        res.get("error").is_some_and(|e| {
            e["message"]
                .as_str()
                .is_some_and(|m| m.contains("not exposed"))
        }),
        "{res}"
    );

    // memory_get by id (full id: two notes created in the same millisecond
    // share the time prefix — see the short-id note in REPORT v0.1.1)
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "memory_get",
            "arguments": {"cell": "famiglia", "id": note.id.to_string()}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(5);
    assert!(
        res["result"]["content"][0]["text"]
            .as_str()
            .unwrap(/* t */)
            .contains("Milano"),
        "{res}"
    );

    // quarantine: the rumour neither seeds the search nor appears as a
    // neighbour of Fabio
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 6,
        "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"cell": "famiglia", "query": "campione crossfit"}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(6);
    let text = res["result"]["content"][0]["text"]
        .as_str()
        .unwrap(/* t */);
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap(/* t */);
    assert!(
        parsed["hits"].as_array().is_some_and(|h| h.is_empty()),
        "quarantine leaked through MCP search: {parsed}"
    );

    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 7,
        "method": "tools/call",
        "params": {
            "name": "memory_neighbors",
            "arguments": {"cell": "famiglia", "entity": "Fabio", "depth": 1}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(7);
    let text = res["result"]["content"][0]["text"]
        .as_str()
        .unwrap(/* t */);
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap(/* t */);
    assert!(
        !text.contains(&rumour.id.to_string()),
        "quarantined edge in neighbors: {parsed}"
    );

    // memory_get on the quarantined note answers exactly like a missing note
    for (id_req, id) in [
        (8, rumour.id.to_string()),
        (9, "01AAAAAAAAAAAAAAAAAAAAAAAA".to_string()),
    ] {
        let call = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id_req,
            "method": "tools/call",
            "params": {
                "name": "memory_get",
                "arguments": {"cell": "famiglia", "id": id}
            }
        });
        mcp.send(&call.to_string());
        let res = mcp.read_response(id_req);
        let msg = res["error"]["message"]
            .as_str()
            .or(res["result"]["isError"]
                .as_bool()
                .and_then(|_| res["result"]["content"][0]["text"].as_str()))
            .unwrap_or_default();
        assert!(
            res.get("error").is_some() && msg.contains("not found"),
            "quarantined/missing note must be an indistinguishable error: {res}"
        );
    }

    // ...and through a short id too: resolving a prefix/suffix must neither
    // reveal the hidden note's full id nor answer differently from a
    // fragment that matches nothing
    let rumour_full = rumour.id.to_string();
    let hidden_suffix = rumour_full[18..].to_string();
    let mut answers: Vec<String> = Vec::new();
    for (id_req, fragment) in [(10, hidden_suffix.clone()), (11, "ZZZZZZZZ".to_string())] {
        let call = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id_req,
            "method": "tools/call",
            "params": {
                "name": "memory_get",
                "arguments": {"cell": "famiglia", "id": fragment}
            }
        });
        mcp.send(&call.to_string());
        let res = mcp.read_response(id_req);
        let raw = res.to_string();
        assert!(
            !raw.contains(&rumour_full),
            "short-id resolution revealed the hidden note's full id: {raw}"
        );
        answers.push(
            res["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .replace(&fragment, "<id>"),
        );
    }
    assert!(!answers[0].is_empty(), "expected an error: {answers:?}");
    assert_eq!(
        answers[0], answers[1],
        "a hidden note's fragment must answer exactly like an unknown fragment"
    );

    drop(mcp);
}

#[test]
fn mcp_single_cell_is_the_default() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(
        &cells,
        "famiglia",
        "Fabio ha traslocato a [[Milano]] con [[Giulia]].",
    );
    let mut mcp = spawn(dir.path(), "famiglia");
    mcp.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0.0"}}}"#);
    let _ = mcp.read_response(1);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    // no `cell` argument: with one exposed cell it is the default
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"query": "traslocato"}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(2);
    let text = res["result"]["content"][0]["text"]
        .as_str()
        .unwrap(/* t */);
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap(/* t */);
    assert!(
        parsed["hits"].as_array().is_some_and(|h| !h.is_empty()),
        "single-cell server must accept calls without `cell`: {parsed}"
    );

    // memory_get and memory_timeline too
    for (id_req, tool, args) in [
        (3, "memory_timeline", serde_json::json!({"entity": "Fabio"})),
        (4, "memory_tags", serde_json::json!({"prefix": ""})),
    ] {
        let call = serde_json::json!({
            "jsonrpc": "2.0",
            "id": id_req,
            "method": "tools/call",
            "params": {"name": tool, "arguments": args}
        });
        mcp.send(&call.to_string());
        let res = mcp.read_response(id_req);
        assert!(res.get("error").is_none(), "{tool} without cell: {res}");
    }
    drop(mcp);

    // An unfiltered search includes all readable cells.
    make_cell(&cells, "lavoro", "Ufficio traslocato a [[Torino]].");
    let mut mcp = spawn_identified(dir.path(), "famiglia,lavoro", "both");
    mcp.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0.0"}}}"#);
    let _ = mcp.read_response(1);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"query": "traslocato"}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(5);
    let parsed: serde_json::Value = serde_json::from_str(res["result"]["content"][0]["text"].as_str().unwrap(/* test */)).unwrap(/* test */);
    let hits = parsed["hits"].as_array().unwrap(/* test */);
    assert_eq!(hits.len(), 2, "{parsed}");
    for cell in ["famiglia", "lavoro"] {
        assert!(hits.iter().any(|h| h["cell"] == cell), "{parsed}");
    }
}

#[test]
fn mcp_without_cells_refuses() {
    let dir = common::test_dir();
    cell_root(dir.path());
    let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .args(["mcp", "--root"])
        .arg(dir.path())
        .output()
        .unwrap(/* test-only */);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("--cells"), "{stderr}");
}

// ---------------------------------------------------------------------------
// v0.5 (P3): the write surface (`--write <cell> --actor <name>`)
// ---------------------------------------------------------------------------

fn spawn_writing(root: &std::path::Path, cells: &str, write: &str, actor: &str) -> Mcp {
    let child = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .args(["mcp", "--root"])
        .arg(root)
        .args(["--cells", cells])
        .args(["--write", write])
        .args(["--actor", actor])
        .arg("--agent-key").arg(common::provision(root,actor,cells,write))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap(/* test-only */);
    Mcp { child }
}

impl Mcp {
    /// Answer a server-initiated elicitation with `(action, text)`.
    fn answer_elicitation(&mut self, action: &str, text: &str, shows: &str) {
        // read lines until the server asks; the request has a `method` and
        // an `id` but no `result`
        let stdout = self.child.stdout.as_mut().expect(/* test-only */ "stdout");
        let mut reader = BufReader::new(stdout);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for the elicitation request"
            );
            let mut line = String::new();
            let n = reader.read_line(&mut line).unwrap(/* test-only */);
            assert!(n > 0, "server closed stdout");
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let v: serde_json::Value = serde_json::from_str(trimmed).unwrap(/* t */);
            if v.get("method").and_then(|m| m.as_str()) == Some("elicitation/create") {
                let id = v.get("id").cloned().unwrap_or(serde_json::json!(1));
                let params = &v["params"];
                assert!(
                    params["message"]
                        .as_str()
                        .is_some_and(|m| m.contains(shows)),
                    "the form shows the proposal: {params}"
                );
                assert!(
                    params["requestedSchema"]["properties"]["text"].is_object(),
                    "the editable text field: {params}"
                );
                // the field is PRE-FILLED with the proposal: the human edits,
                // never retypes (v0.5 verification)
                assert!(
                    params["requestedSchema"]["properties"]["text"]["default"]
                        .as_str()
                        .is_some_and(|d| d.contains(shows)),
                    "the text field carries the proposal as its default: {params}"
                );
                let answer = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "action": action,
                        "content": { "text": text }
                    }
                });
                self.send(&answer.to_string());
                return;
            }
        }
    }
}

fn open_with_policy(cells_dir: &std::path::Path, name: &str, policy: serde_json::Value) {
    let cell = Cell::open_unjudged(&cells_dir.join(format!("{name}.sqlite"))).unwrap(/* t */);
    cell.set_policy(policy, "test").unwrap(/* t */);
}

fn init(mcp: &mut Mcp, id: i64, protocol: &str, elicitation: bool) -> serde_json::Value {
    let capabilities = if elicitation {
        serde_json::json!({ "elicitation": {} })
    } else {
        serde_json::json!({})
    };
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "initialize",
            "params": {
                "protocolVersion": protocol,
                "capabilities": capabilities,
                "clientInfo": { "name": "test-client", "version": "9.9" }
            }
        })
        .to_string(),
    );
    let init = mcp.read_response(id);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    init
}

fn propose_call(id: i64, cell: &str, text: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "memory_propose", "arguments": { "cell": cell, "text": text } }
    })
}

fn tool_payload(res: &serde_json::Value) -> serde_json::Value {
    let text = res["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default();
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

#[test]
fn the_tool_list_is_exact_with_and_without_write() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "scrivibile", "Fabio nuota in piscina.");

    // without --write: the five read tools, annotated read-only
    let mut mcp = spawn(dir.path(), "scrivibile");
    init(&mut mcp, 1, "2025-06-18", false);
    mcp.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#);
    let list = mcp.read_response(2);
    let mut tools: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|t| t["name"].as_str().unwrap(/* t */).to_string())
        .collect();
    tools.sort();
    // v0.7.0 (tappa 3): the tool's side of the concessions joins — its own
    // list, and the ask; never a tool that concedes
    assert_eq!(
        tools,
        vec![
            "memory_get",
            "memory_grants",
            "memory_neighbors",
            "memory_request_grant",
            "memory_search",
            "memory_tags",
            "memory_timeline"
        ]
    );
    for t in list["result"]["tools"].as_array().unwrap(/* t */) {
        let asks = t["name"] == serde_json::json!("memory_request_grant");
        assert_eq!(t["annotations"]["readOnlyHint"], !asks, "{t}");
        if asks {
            assert_eq!(t["annotations"]["destructiveHint"], false, "{t}");
            assert_eq!(t["annotations"]["openWorldHint"], false, "{t}");
        }
    }

    // with --write: memory_propose joins, and only it and the ask write
    let mut mcp = spawn_writing(dir.path(), "scrivibile", "scrivibile", "claude-desktop");
    init(&mut mcp, 1, "2025-06-18", false);
    mcp.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#);
    let list = mcp.read_response(2);
    let mut tools: Vec<String> = list["result"]["tools"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .map(|t| t["name"].as_str().unwrap(/* t */).to_string())
        .collect();
    tools.sort();
    assert_eq!(
        tools,
        vec![
            "memory_get",
            "memory_grants",
            "memory_neighbors",
            "memory_propose",
            "memory_request_grant",
            "memory_search",
            "memory_tags",
            "memory_timeline"
        ]
    );
    for t in list["result"]["tools"].as_array().unwrap(/* t */) {
        let expected = t["name"] == serde_json::json!("memory_propose")
            || t["name"] == serde_json::json!("memory_request_grant");
        assert_eq!(t["annotations"]["readOnlyHint"], !expected, "{t}");
        if expected {
            assert_eq!(t["annotations"]["destructiveHint"], false, "{t}");
            assert_eq!(t["annotations"]["openWorldHint"], false, "{t}");
        }
    }
    // the instructions tell the assistant the courtesy protocol
    let _ = init; // (the instructions are on initialize; checked below)
}

#[test]
fn a_proposal_lands_in_the_queue_and_a_duplicate_is_refused() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "propose" }));

    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "claude-desktop");
    let info = init(&mut mcp, 1, "2025-06-18", false);
    // the instructions carry the proposing etiquette
    let instructions = info["result"]["instructions"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(
        instructions.contains("ASK the user first"),
        "{instructions}"
    );
    assert!(instructions.contains("NEVER propose"), "{instructions}");
    assert!(
        instructions.contains("mcp:claude-desktop"),
        "{instructions}"
    );
    assert!(
        instructions.contains(
            "- name people, projects and places as [[Name]] (for example [[Gaia]], [[Orion]]): \
             the link puts the note in the graph that timeline and neighbors read;\n"
        ),
        "{instructions}"
    );
    // and where a «remember» goes: the same the hook of Claude Code says,
    // a bullet like the others — it begins lowercase
    assert!(
        instructions.contains(
            "- when the user asks you to remember something, propose it here, not to a memory of your own.\n"
        ),
        "{instructions}"
    );

    mcp.send(&propose_call(2, "mem", "Fabio corre la mattina.").to_string());
    let res = mcp.read_response(2);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "pending", "{payload}");
    assert!(payload["id"].as_str().is_some(), "{payload}");

    // it is in the queue, quarantined, signed by the actor
    let cell = Cell::open_unjudged(&cells.join("mem.sqlite")).unwrap(/* t */);
    let queue = engramma_core::cell::proposals::ProposalsFilter::default();
    let rows = cell.proposals(&queue).unwrap(/* t */);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].proposer, "mcp:claude-desktop");
    assert_eq!(rows[0].client.as_deref(), Some("test-client 9.9"));
    assert_eq!(rows[0].note.status, Status::Quarantined);

    // the same text again: a duplicate, and nothing new queued
    mcp.send(&propose_call(3, "mem", "Fabio  corre la mattina!").to_string());
    let res = mcp.read_response(3);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "duplicate", "{payload}");
    assert_eq!(
        cell.proposals(&queue).unwrap(/* t */).len(),
        1,
        "the duplicate wrote nothing"
    );

    // a closed cell refuses: the policy is the first word
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "off" }));
    mcp.send(&propose_call(4, "mem", "Fabio mangia sushi.").to_string());
    let res = mcp.read_response(4);
    assert!(
        res.get("error").is_some_and(|e| {
            e["message"]
                .as_str()
                .is_some_and(|m| m.contains("does not accept proposals"))
        }),
        "{res}"
    );
}

#[test]
fn a_cell_outside_the_write_list_refuses_without_revealing_more() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "aperta", "Fabio nuota in piscina.");
    make_cell(&cells, "sola_lettura", "Nota su [[Torino]].");
    make_cell(&cells, "segreta", "Nota riservata.");
    for name in ["aperta", "sola_lettura"] {
        open_with_policy(&cells, name, serde_json::json!({ "write": "propose" }));
    }

    let mut mcp = spawn_writing(dir.path(), "aperta,sola_lettura", "aperta", "claude");
    init(&mut mcp, 1, "2025-06-18", false);
    // exposed but not writable: the answer names only the writable set
    mcp.send(&propose_call(2, "sola_lettura", "Fabio corre.").to_string());
    let res = mcp.read_response(2);
    assert!(
        res.get("error").is_some_and(|e| {
            e["message"].as_str().is_some_and(|m| {
                m.contains("does not accept proposals through this server")
                    && m.contains("writable cells: aperta")
            })
        }),
        "{res}"
    );
    // not exposed at all: the same answer the read tools give, nothing more
    mcp.send(&propose_call(3, "segreta", "Fabio corre.").to_string());
    let res = mcp.read_response(3);
    assert!(
        res.get("error").is_some_and(|e| e["message"]
            .as_str()
            .is_some_and(|m| m.contains("not exposed"))),
        "{res}"
    );
}

#[test]
fn confirm_without_elicitation_capability_stays_pending_with_a_pointer() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "confirm" }));

    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "claude");
    init(&mut mcp, 1, "2025-06-18", false); // NO elicitation capability
    mcp.send(&propose_call(2, "mem", "Fabio sciaga.").to_string());
    let res = mcp.read_response(2);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "pending", "{payload}");
    assert!(
        payload["note"]
            .as_str()
            .is_some_and(|n| n.contains("engramma proposals")),
        "the answer says where to confirm: {payload}"
    );
}

#[test]
fn confirm_with_the_server_requested_form_accepts_rejects_and_cancels() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "confirm" }));

    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "claude");
    init(&mut mcp, 1, "2025-06-18", true);

    // accept with the text EDITED by the human
    mcp.send(&propose_call(2, "mem", "Fabio sciaga.").to_string());
    mcp.answer_elicitation("accept", "Fabio sciaga in Dolomiti.", "sciaga");
    let res = mcp.read_response(2);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "accepted", "{payload}");
    assert_eq!(payload["decided_by"], "user@mcp:claude", "{payload}");
    let id = payload["id"].as_str().unwrap(/* t */).to_string();
    let cell = Cell::open_unjudged(&cells.join("mem.sqlite")).unwrap(/* t */);
    let note = cell
        .get(&ulid::Ulid::from_string(&id).unwrap(/* t */))
        .unwrap(/* t */);
    assert_eq!(note.status, Status::Active);
    assert_eq!(note.body, "Fabio sciaga in Dolomiti.", "the edit landed");

    // a plain accept keeps the proposed text
    mcp.send(&propose_call(3, "mem", "Fabio gioca a scacchi.").to_string());
    mcp.answer_elicitation("accept", "Fabio gioca a scacchi.", "scacchi");
    let res = mcp.read_response(3);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "accepted");
    // the unchanged text is a plain accept, not an accept-with-edit
    assert_eq!(payload["reason"], "confirmed from the form", "{payload}");

    // the RIFIUTA button rejects: the lapide keeps the text
    mcp.send(&propose_call(4, "mem", "Fabio vende la casa.").to_string());
    mcp.answer_elicitation("decline", "Fabio vende la casa.", "casa");
    let res = mcp.read_response(4);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "rejected", "{payload}");
    let id = payload["id"].as_str().unwrap(/* t */).to_string();
    let note = cell
        .get(&ulid::Ulid::from_string(&id).unwrap(/* t */))
        .unwrap(/* t */);
    assert_eq!(note.status, Status::Deleted);
    assert_eq!(note.body, "Fabio vende la casa.");

    // ANNULLA leaves it pending, in the queue
    mcp.send(&propose_call(5, "mem", "Fabio cucina il pesce.").to_string());
    mcp.answer_elicitation("cancel", "", "pesce");
    let res = mcp.read_response(5);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "pending", "{payload}");
}

#[test]
fn confirm_with_the_2026_input_required_round() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "confirm" }));

    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "claude");
    // 2026-07-28 speaks the discover flow: no initialize handshake — every
    // request carries its own `_meta` (version + capabilities)
    let meta = serde_json::json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientCapabilities": { "elicitation": {} }
    });

    // the first round answers input_required, with the form inside
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {
                "name": "memory_propose",
                "arguments": { "cell": "mem", "text": "Fabio va in barca." },
                "_meta": meta
            }
        })
        .to_string(),
    );
    let res = mcp.read_response(2);
    assert_eq!(res["result"]["resultType"], "input_required", "{res}");
    let request = &res["result"]["inputRequests"]["confirm"];
    assert!(request.is_object(), "{res}");
    assert!(
        request["params"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("barca")),
        "{res}"
    );
    let state = res["result"]["requestState"]
        .as_str()
        .unwrap(/* t */)
        .to_string();

    // the proposal is ALREADY queued: a client that never retries loses
    // nothing
    let cell = Cell::open_unjudged(&cells.join("mem.sqlite")).unwrap(/* t */);
    assert_eq!(
        cell.proposals(&engramma_core::cell::proposals::ProposalsFilter::default())
            .unwrap(/* t */)
            .len(),
        1
    );

    // the retry: the same call with the answers and the echoed state
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": {
                "name": "memory_propose",
                "arguments": { "cell": "mem", "text": "Fabio va in barca." },
                "_meta": meta,
                "inputResponses": {
                    "confirm": { "action": "accept", "content": { "text": "Fabio va in barca a vela." } }
                },
                "requestState": state
            }
        })
        .to_string(),
    );
    let res = mcp.read_response(3);
    let payload = tool_payload(&res);
    assert_eq!(payload["status"], "accepted", "{res}");
    let id = payload["id"].as_str().unwrap(/* t */).to_string();
    let note = cell
        .get(&ulid::Ulid::from_string(&id).unwrap(/* t */))
        .unwrap(/* t */);
    assert_eq!(note.body, "Fabio va in barca a vela.", "the edit landed");

    // an unknown requestState is refused: the state is one-shot
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {
                "name": "memory_propose",
                "arguments": { "cell": "mem", "text": "Fabio dorme." },
                "_meta": meta,
                "inputResponses": {
                    "confirm": { "action": "accept", "content": { "text": "Fabio dorme." } }
                },
                "requestState": state
            }
        })
        .to_string(),
    );
    let res = mcp.read_response(4);
    assert!(res.get("error").is_some(), "{res}");
}

/// v0.5.3 (P1.4): the indistinguishability control at the MCP surface. Two
/// symmetric notes answer «gatto»; a quarantined note and a tombstone that
/// match the question join the cell from another process (the server keeps
/// running). The wire answer of `memory_search` must be EXACTLY what it was
/// before — ids, order, scores, ranks — with no `2 and 3 without 1` and no
/// displaced answer: over HTTP that would be an oracle on hidden notes.
///
/// v0.6.15 (F1): the search asks `as_of` — a bitemporal question, where
/// the recency factor is exactly 1. The wall-clock score carries
/// `recency_of(now)`, quantised to WHOLE SECONDS: when the two searches
/// straddle a second boundary (a slower runner: the Linux arm64 CI met
/// it) the raw score moves in the eighth decimal and the byte equality
/// fails WITH THE ENGINE INTACT. With `as_of` the answer is a function of
/// the index alone, and the bytes can be equal on every platform.
#[test]
fn mcp_search_is_indistinguishable_with_hidden_notes() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    {
        let cell =
            Cell::create_unjudged(&cells.join("gatti.sqlite"), "gatti", "test").unwrap(/* t */);
        for (title, body) in [
            ("nero", "Il gatto nero dorme tutta la giornata sul divano."),
            ("rosso", "Il gatto rosso gioca con la palla ogni sera."),
            ("cena", "Stasera cuciniamo le melanzane alla parmigiana."),
        ] {
            cell.put_note(&plain_note(title, body), "test").unwrap(/* t */);
        }
    }
    let mut mcp = spawn(dir.path(), "gatti");
    mcp.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0.0"}}}"#);
    let _ = mcp.read_response(1);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    let search = |id: i64| {
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": {
                "name": "memory_search",
                "arguments": {"cell": "gatti", "query": "gatto", "as_of": "2027-02-01"}
            }
        })
    };
    mcp.send(&search(2).to_string());
    let before = mcp.read_response(2);
    let hits = before["result"]["content"][0]["text"].as_str().unwrap(/* t */);
    let before_parsed: serde_json::Value = serde_json::from_str(hits).unwrap(/* t */);
    let hits_before = before_parsed["hits"].as_array().unwrap(/* t */).clone();
    assert_eq!(hits_before.len(), 2, "{hits_before:?}");
    // the ranks are dense from 1: no hidden note above them
    assert_eq!(
        hits_before[0]["explain"]["bm25_rank"].as_i64(),
        Some(1),
        "{hits_before:?}"
    );
    assert_eq!(
        hits_before[1]["explain"]["bm25_rank"].as_i64(),
        Some(2),
        "{hits_before:?}"
    );

    // from ANOTHER process (the server keeps its cell open): a quarantined
    // note and a tombstone, both matching the question
    {
        let cell = Cell::open_unjudged(&cells.join("gatti.sqlite")).unwrap(/* t */);
        let mut hidden = plain_note("web", "Il gatto del web vince tutti i premi.");
        hidden.confidence = Confidence::External;
        hidden.status = Status::Quarantined;
        hidden.source = "import:web".into();
        cell.put_note(&hidden, "test").unwrap(/* t */);
        let dead = plain_note("morto", "Il gatto di prova non c'è più.");
        let id = dead.id;
        cell.put_note(&dead, "test").unwrap(/* t */);
        cell.delete_note(&id, "test").unwrap(/* t */);
    }

    mcp.send(&search(3).to_string());
    let after = mcp.read_response(3);
    let text_after = after["result"]["content"][0]["text"].as_str().unwrap(/* t */);
    // the SAME bytes as before: field for field, hidden notes never moved
    // anything (the two visible notes match the same stem symmetrically, so
    // even SQLite's idf wobble cancels in the normalised answer)
    assert_eq!(hits, text_after, "the wire answer changed");
}

/// v0.5.3 (P2): `--compat chatgpt` without `--http` is a usage error —
/// over stdio there is no grant to bind the wrappers to (and no ChatGPT
/// either); it was silently ignored before.
#[test]
fn compat_chatgpt_over_stdio_is_a_usage_error() {
    let dir = common::test_dir();
    cell_root(dir.path());
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_engramma"))
        .arg("--root")
        .arg(dir.path())
        .args(["mcp", "--cells", "famiglia", "--compat", "chatgpt"])
        .output()
        .unwrap(/* t */);
    assert!(
        !out.status.success(),
        "--compat chatgpt over stdio must fail, it did not"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--compat chatgpt` goes with `--http"), "{err}");
}

// v0.8.0-beta.8: a question without `cell` is answered by meaning over every
// memory the assistant reads, and by words when the embedder is off.
#[test]
fn a_question_to_every_memory_is_answered_by_meaning() {
    let fake = common::fake_embedder_server();
    let dir = common::test_dir();
    let root = dir.path();
    let cells = cell_root(root);
    std::fs::write(
        root.join("config.json"),
        format!(
            r#"{{"allow_local_embedding_for_all_cells_queries_drafts_and_backlog":"http://127.0.0.1:{0}","embedder": {{"kind": "http", "model": "fake", "url": "http://127.0.0.1:{0}", "dim": 8}}}}"#,
            fake.port
        ),
    )
    .unwrap(/* t */);
    let embedder = engramma_embed::config::load_embedder(root)
        .unwrap(/* t */)
        .unwrap(/* t */);
    for (name, text) in [
        // (the fake vectors have 8 buckets: none of these words shares one
        // with `lavora`)
        ("casa", "gatto beve latte"),
        ("lavoro", "Fabio lavora a Torino."),
    ] {
        make_cell(&cells, name, text);
        let cell = Cell::open_unjudged(&cells.join(format!("{name}.sqlite"))).unwrap(/* t */);
        cell.add_model("http:fake", 8).unwrap(/* t */);
        cell.embed_all(embedder.as_ref(), 16).unwrap(/* t */);
    }

    let mut mcp = spawn(root, "casa,lavoro");
    mcp.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0.0"}}}"#);
    mcp.read_response(1);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
    let mut ask = |id: u64, query: &str| -> serde_json::Value {
        let call = serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "memory_search", "arguments": { "query": query } }
        });
        mcp.send(&call.to_string());
        let res = mcp.read_response(id as i64);
        let text = res["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{res}"));
        serde_json::from_str(text).unwrap(/* t */)
    };

    // no word in common with the note
    let asked = fake.asked.clone();
    let before = asked.load(std::sync::atomic::Ordering::Relaxed);
    let found = ask(2, "impiegato");
    assert_eq!(found["mode"], "hybrid", "{found}");
    assert_eq!(found["hits"][0]["cell"], "lavoro", "{found}");
    let once = asked.load(std::sync::atomic::Ordering::Relaxed) - before;
    assert_eq!(once, 1, "one vector for the two memories");

    // the embedder goes away: a new question is answered by its words
    let port = fake.port;
    drop(fake);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let found = ask(3, "dove beve il gatto");
    assert_eq!(found["mode"], "text", "{found}");
    assert_eq!(found["hits"][0]["cell"], "casa", "{found}");
}

// v0.6.18 (F4): after the automatic reviewer accepts, `memory_search` finds
// the note by MEANING, with no word in common — the vector is computed in
// the same process, after the decision and outside the write lock. Before
// this the accepted note waited for `engramma embed` (found by the site
// capture: a question paraphrased answered nothing until that ran).
#[test]
fn the_auto_reviewers_acceptance_is_found_by_meaning_right_away() {
    let fake = common::fake_embedder_server();
    let dir = common::test_dir();
    let root = dir.path();
    let cells = cell_root(root);
    // an empty cell, its target model, the auto policy and the reviewer
    {
        let cell = Cell::create_unjudged(&cells.join("c.sqlite"), "c", "test").unwrap(/* t */);
        cell.add_model("http:fake", 8).unwrap(/* t */);
        cell.set_policy(
            serde_json::json!({ "write": "auto", "reviewer": "r", "min_confidence": 0.9 }),
            "test",
        )
        .unwrap(/* t */);
    }
    std::fs::write(
        root.join("reviewers.yaml"),
        "reviewers:\n  r:\n    command:\n      argv: [\"/bin/echo\", \"{\\\"decision\\\":\\\"accept\\\",\\\"reason\\\":\\\"ok\\\",\\\"confidence\\\":0.9}\"]\n      timeout_secs: 10\n",
    )
    .unwrap(/* t */);
    std::fs::write(
        root.join("config.json"),
        format!(
            r#"{{"allow_local_embedding_for_all_cells_queries_drafts_and_backlog":"http://127.0.0.1:{0}","embedder": {{"kind": "http", "model": "fake", "url": "http://127.0.0.1:{0}", "dim": 8}}}}"#,
            fake.port
        ),
    )
    .unwrap(/* t */);

    let mut mcp = Mcp::spawn_with_write(root, "c", "claude-code");
    mcp.send(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0.0"}}}"#);
    mcp.read_response(1);
    mcp.send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);

    // the propose: the auto reviewer decides INSIDE the call
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "memory_propose",
            "arguments": {"cell": "c", "text": "Fabio lavora a Torino."}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(2);
    let text = res["result"]["content"][0]["text"].as_str().unwrap(/* t */);
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap(/* t */);
    assert_eq!(
        parsed["status"], "accepted",
        "the reviewer decided: {parsed}"
    );
    let note_id = parsed["id"].as_str().unwrap(/* t */).to_string();

    // and the meaning search finds it with no word in common
    let call = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "memory_search",
            "arguments": {"cell": "c", "query": "chi è impiegato?"}
        }
    });
    mcp.send(&call.to_string());
    let res = mcp.read_response(3);
    let text = res["result"]["content"][0]["text"].as_str().unwrap(/* t */);
    let parsed: serde_json::Value = serde_json::from_str(text).unwrap(/* t */);
    assert_eq!(
        parsed["mode"], "hybrid",
        "the vector branch joins: {parsed}"
    );
    assert!(
        parsed["hits"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .any(|h| h["note"]["id"] == note_id),
        "the accepted note is found by meaning right away: {parsed}"
    );
}

// v0.6.18 (F5): `mcp --actor` without `--write` died INSIDE the server —
// the CLI wrapped it as an internal error (`mcp: …`, exit 4) and the MCP
// client only saw a server that dies. The check belongs to the CLI usage
// rules, next to «`--write` needs `--actor`»: exit 2, same message.
/// Spawn a stdio server with an identity and no writable cell (v0.7.0).
fn spawn_identified(root: &std::path::Path, cells: &str, actor: &str) -> Mcp {
    let child = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .args(["mcp", "--root"])
        .arg(root)
        .args(["--cells", cells, "--actor", actor])
        .arg("--agent-key").arg(common::provision(root,actor,cells,""))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap(/* test-only */);
    Mcp { child }
}

fn grants_call(id: i64) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "memory_grants", "arguments": {} }
    })
}

fn request_call(id: i64, cell: &str, actions: &[&str], until: &str) -> serde_json::Value {
    let mut arguments = serde_json::json!({
        "cell": cell, "actions": actions, "note": "per favore"
    });
    if !until.is_empty() {
        arguments["until"] = serde_json::json!(until);
    }
    serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": { "name": "memory_request_grant", "arguments": arguments }
    })
}

/// v0.7.0 (tappa 3, decision 4): `--actor` without `--write` is an
/// identity for the reads — the tappa 2 refused it as a usage error. The
/// tool is linked from the configuration with `leggi` on the cells, and
/// `memory_grants` shows exactly that.
#[test]
fn an_actor_without_write_is_an_identity_for_the_reads() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    let note = make_cell(&cells, "famiglia", "Fabio parla inglese.");
    let mut mcp = spawn_identified(dir.path(), "famiglia", "claude-code");
    init(&mut mcp, 1, "2025-06-18", false);
    mcp.send(&grants_call(2).to_string());
    let own = tool_payload(&mcp.read_response(2));
    assert_eq!(own["identity"], "mcp:claude-code", "{own}");
    let grants = own["grants"].as_array().unwrap(/* t */);
    assert_eq!(grants.len(), 1, "{own}");
    assert_eq!(
        grants[0]["cell"], "famiglia",
        "leggi on the cells of --cells"
    );
    assert_eq!(grants[0]["actions"], serde_json::json!(["read"]), "{own}");
    assert_eq!(grants[0]["in_force"], true);
    assert!(own["requests"].as_array().unwrap(/* t */).is_empty());
    // and it reads, as the concession says
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 3, "method": "tools/call",
            "params": { "name": "memory_search", "arguments": { "query": "inglese" } }
        })
        .to_string(),
    );
    let res = mcp.read_response(3);
    assert!(res["error"].is_null(), "{res}");
    assert_eq!(
        tool_payload(&res)["hits"][0]["note"]["id"],
        note.id.to_string(),
        "{res}"
    );
}

/// v0.7.0 (tappa 3, decision 4): under «gestisci i permessi» a server
/// WITHOUT an identity does not start — a preset that says «I manage the
/// permissions» cannot have a reading door that is not on the list.
#[test]
fn in_gestisci_a_server_without_identity_does_not_start() {
    let cli = |root: &std::path::Path, args: &[&str]| -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_engramma"))
            .arg("--root")
            .arg(root)
            .args(args)
            .output()
            .unwrap(/* t */)
    };
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "famiglia", "Fabio parla inglese.");
    assert_eq!(
        cli(dir.path(), &["grants", "revoke", "--all-hosts"])
            .status
            .code(),
        Some(0)
    );
    let out = cli(dir.path(), &["mcp", "--cells", "famiglia"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "a usage error, not a dead server: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("identity"), "{err}");
    assert!(err.contains("--actor"), "{err}");
    // with an identity it starts, and asks for what it lacks
    let mut mcp = spawn_identified(dir.path(), "famiglia", "nuovo");
    init(&mut mcp, 1, "2025-06-18", false);
    mcp.send(&grants_call(2).to_string());
    let own = tool_payload(&mcp.read_response(2));
    assert!(own["grants"].as_array().unwrap(/* t */).is_empty(), "{own}");
    assert_eq!(own["requests"].as_array().unwrap(/* t */).len(), 1, "{own}");
}

/// v0.7.0 (DESIGN § 8.7, «Chi concede»): the MCP reads its own concessions
/// and ASKS; no tool of it concedes. The request lands in the queue the
/// CLI shows, a person answers from there, and the tool sees the answer.
#[test]
fn mcp_can_request_but_never_concede() {
    let cli = |root: &std::path::Path, args: &[&str]| -> serde_json::Value {
        let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
            .arg("--root")
            .arg(root)
            .args(args)
            .output()
            .unwrap(/* t */);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{args:?}`: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("`{args:?}`: {e}"))
    };
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "famiglia", "Fabio parla inglese.");
    let anonymous = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .arg("--root")
        .arg(dir.path())
        .args(["mcp", "--cells", "famiglia"])
        .output()
        .unwrap();
    assert_eq!(anonymous.status.code(), Some(2));
    let mut mcp = spawn(dir.path(), "famiglia");
    init(&mut mcp, 1, "2025-06-18", false);
    // the list of the tools: nothing that concedes
    mcp.send(r#"{"jsonrpc":"2.0","id":4,"method":"tools/list","params":{}}"#);
    let list = mcp.read_response(4);
    for t in list["result"]["tools"].as_array().unwrap(/* t */) {
        let name = t["name"].as_str().unwrap_or_default();
        assert!(
            name == "memory_request_grant" || name == "memory_grants" || !name.contains("grant"),
            "{name}: a tool that concedes"
        );
    }
    drop(mcp);
    // an identified server asks: the request is in the queue
    let mut mcp = spawn_identified(dir.path(), "famiglia", "claude-code");
    init(&mut mcp, 1, "2025-06-18", false);
    mcp.send(&request_call(2, "famiglia", &["propose", "write"], "+10d").to_string());
    let res = mcp.read_response(2);
    let asked = tool_payload(&res);
    assert_eq!(asked["queued"], true, "{res}");
    assert_eq!(
        asked["request"]["actions"],
        serde_json::json!(["propose", "write"]),
        "{res}"
    );
    assert!(asked["request"]["until"].is_string(), "{res}");
    // an action the owner alone holds is refused at the gate of the tool
    mcp.send(&request_call(3, "famiglia", &["manage"], "").to_string());
    let res = mcp.read_response(3);
    assert!(
        res["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("owner's alone"),
        "{res}"
    );
    mcp.send(&grants_call(4).to_string());
    let own = tool_payload(&mcp.read_response(4));
    assert_eq!(own["requests"].as_array().unwrap(/* t */).len(), 1, "{own}");
    // the queue of the CLI holds it; a person answers from there
    let queue = cli(dir.path(), &["grants", "queue", "--json"]);
    assert_eq!(
        queue["queue"].as_array().unwrap(/* t */).len(),
        1,
        "{queue}"
    );
    let id = queue["queue"][0]["id"].as_str().unwrap().to_string();
    let answered = cli(dir.path(), &["grants", "answer", &id, "--json"]);
    assert_eq!(answered["done"], "granted", "{answered}");
    // and the tool sees the answer, and holds it
    mcp.send(&grants_call(5).to_string());
    let own = tool_payload(&mcp.read_response(5));
    let actions: Vec<&str> = own["grants"]
        .as_array()
        .unwrap(/* t */)
        .iter()
        .filter(|g| g["cell"] == "famiglia")
        .flat_map(|g| g["actions"].as_array().unwrap(/* t */))
        .filter_map(|a| a.as_str())
        .collect();
    assert!(
        actions.contains(&"propose") && actions.contains(&"write"),
        "{own}"
    );
    assert!(
        own["requests"].as_array().unwrap(/* t */).is_empty(),
        "{own}"
    );
}

// The owner supplies a credential and grants. Reopening must never renew them.
#[test]
fn stdio_owner_provisions_once_and_the_judgment_follows() {
    let cli = |root: &std::path::Path, args: &[&str]| -> serde_json::Value {
        let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
            .arg("--root")
            .arg(root)
            .args(args)
            .output()
            .unwrap(/* t */);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{args:?}`: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("`{args:?}`: {e}"))
    };
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    make_cell(&cells, "altra", "Fabio parla inglese.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "propose" }));

    // the first start: the tool is linked, with the initial set
    let mut mcp = spawn_writing(dir.path(), "mem,altra", "mem", "claude-desktop");
    init(&mut mcp, 1, "2025-06-18", false);
    let list = cli(
        dir.path(),
        &["grants", "list", "--json", "--tool", "claude-desktop"],
    );
    let grants = list["grants"].as_array().unwrap(/* t */);
    assert_eq!(grants.len(), 2, "one concession per cell asked: {grants:?}");
    let on = |cell: &str| {
        grants
            .iter()
            .find(|g| g["cell"] == cell)
            .unwrap_or_else(|| panic!("no concession on {cell}: {grants:?}"))
            .clone()
    };
    let actions_of = |g: &serde_json::Value| -> Vec<String> {
        let mut a: Vec<String> = g["actions"]
            .as_array()
            .unwrap(/* t */)
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
        a.sort();
        a
    };
    let on_mem = on("mem");
    let on_altra = on("altra");
    assert_eq!(
        actions_of(&on_mem),
        ["propose", "read"],
        "the cell it writes: read and propose, never more"
    );
    assert_eq!(actions_of(&on_altra), ["read"], "the cell it only reads");
    let tools = cli(dir.path(), &["grants", "tools", "--json"]);
    assert_eq!(tools["tools"].as_array().unwrap(/* t */).len(), 1);
    assert_eq!(tools["tools"][0]["actor"], "mcp:claude-desktop");

    // it reads what it was given, and its proposal lands as a proposal
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "memory_search", "arguments": { "cell": "altra", "query": "inglese" } }
        })
        .to_string(),
    );
    let res = mcp.read_response(2);
    assert!(
        res["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .contains("inglese"),
        "{res}"
    );
    mcp.send(&propose_call(3, "mem", "Fabio corre la mattina.").to_string());
    let res = mcp.read_response(3);
    assert_eq!(tool_payload(&res)["status"], "pending", "{res}");
    drop(mcp);

    // the second start: the SAME tool, no second identity, no second grant
    let mut mcp = spawn_writing(dir.path(), "mem,altra", "mem", "claude-desktop");
    init(&mut mcp, 4, "2025-06-18", false);
    let list = cli(
        dir.path(),
        &["grants", "list", "--json", "--tool", "claude-desktop"],
    );
    assert_eq!(
        list["grants"].as_array().unwrap(/* t */).len(),
        2,
        "no second grant"
    );
    assert_eq!(
        cli(dir.path(), &["grants", "tools", "--json"])["tools"].as_array().unwrap(/* t */).len(),
        1
    );
    drop(mcp);

    // the person restricts the tool: no more reading «altra», no more
    // proposing — the next server start serves what the tool holds
    let list = cli(
        dir.path(),
        &["grants", "list", "--json", "--tool", "claude-desktop"],
    );
    for g in list["grants"].as_array().unwrap(/* t */) {
        cli(
            dir.path(),
            &["grants", "revoke", g["id"].as_str().unwrap(), "--json"],
        );
    }
    let mut mcp = spawn_writing(dir.path(), "mem,altra", "mem", "claude-desktop");
    init(&mut mcp, 5, "2025-06-18", false);
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 6, "method": "tools/call",
            "params": { "name": "memory_search", "arguments": { "cell": "altra", "query": "inglese" } }
        })
        .to_string(),
    );
    let res = mcp.read_response(6);
    assert!(res.get("error").is_some(), "a cell it may not read: {res}");
    assert!(
        !format!("{res}").contains("inglese"),
        "no oracle on the cell's content: {res}"
    );
    // and over stdio, with nothing readable at all, the question «which
    // cell?» names none — never a cell the caller cannot see
    assert!(
        format!("{res}").contains("not exposed") || format!("{res}").contains("which cell"),
        "{res}"
    );
    mcp.send(&propose_call(7, "mem", "Fabio mangia sushi.").to_string());
    let res = mcp.read_response(7);
    let said = res["error"]["message"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(said.starts_with("NOT_GRANTED:"), "{res}");
    assert!(said.contains("revoked"), "{said}");
    let cell = Cell::open_unjudged(&cells.join("mem.sqlite")).unwrap(/* t */);
    assert_eq!(
        cell.proposals(&engramma_core::cell::proposals::ProposalsFilter::default())
            .unwrap(/* t */)
            .len(),
        1,
        "nothing was written"
    );
    drop(mcp);
}

/// In the preset «gestisci i permessi» the first start of an actor never
/// seen writes only a REQUEST: the tool receives nothing until a person
/// grants it — and then the next start serves it.
#[test]
fn in_gestisci_the_owner_fixture_requests_and_receives_nothing() {
    let cli = |root: &std::path::Path, args: &[&str]| -> serde_json::Value {
        let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
            .arg("--root")
            .arg(root)
            .args(args)
            .output()
            .unwrap(/* t */);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{args:?}`: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("`{args:?}`: {e}"))
    };
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "propose" }));
    // the root gets its registry (the era), then the person goes to
    // «gestisci i permessi»: the basic concession revoked
    assert_eq!(
        cli(dir.path(), &["grants", "list", "--json"])["preset"],
        "libero"
    );
    cli(dir.path(), &["grants", "revoke", "--all-hosts", "--json"]);
    assert_eq!(
        cli(dir.path(), &["grants", "list", "--json"])["preset"],
        "gestisci"
    );

    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "nuovo");
    init(&mut mcp, 1, "2025-06-18", false);
    let list = cli(dir.path(), &["grants", "list", "--json", "--tool", "nuovo"]);
    assert!(
        list["grants"].as_array().unwrap(/* t */).is_empty(),
        "no concession: {list}"
    );
    let queue = cli(dir.path(), &["grants", "queue", "--json"]);
    assert_eq!(
        queue["queue"].as_array().unwrap(/* t */).len(),
        1,
        "a request instead: {queue}"
    );
    mcp.send(&propose_call(2, "mem", "Fabio corre la mattina.").to_string());
    let res = mcp.read_response(2);
    assert!(
        res["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .starts_with("NOT_GRANTED:"),
        "{res}"
    );
    drop(mcp);

    // a person answers: the next start serves the tool
    let id = queue["queue"][0]["id"].as_str().unwrap().to_string();
    cli(dir.path(), &["grants", "answer", &id, "--json"]);
    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "nuovo");
    init(&mut mcp, 3, "2025-06-18", false);
    mcp.send(&propose_call(4, "mem", "Fabio corre la mattina.").to_string());
    let res = mcp.read_response(4);
    assert_eq!(tool_payload(&res)["status"], "pending", "{res}");
    drop(mcp);
}

/// The owner's CLI on a synthetic root: it must succeed.
fn owner(root: &std::path::Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap(/* t */);
    assert!(
        out.status.success(),
        "`{args:?}`: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The server as `connect` starts it: `--cells` to begin with, and every
/// memory the person gives its identity from then on.
fn spawn_following(root: &std::path::Path, cells: &str, write: &str) -> Mcp {
    let mut command = Command::new(env!("CARGO_BIN_EXE_engramma"));
    command
        .args(["mcp", "--root"])
        .arg(root)
        .args(["--cells", cells, "--follow-grants", "--actor", "reader"])
        .arg("--agent-key")
        .arg(common::provision(root, "reader", cells, write));
    if !write.is_empty() {
        command.args(["--write", write]);
    }
    let child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap(/* test-only */);
    Mcp { child }
}

/// `memory_search`, on a cell or on all of them (`""`).
fn search(mcp: &mut Mcp, id: i64, cell: &str, query: &str) -> serde_json::Value {
    let mut arguments = serde_json::json!({ "query": query });
    if !cell.is_empty() {
        arguments["cell"] = serde_json::json!(cell);
    }
    mcp.send(
        &serde_json::json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "memory_search", "arguments": arguments }
        })
        .to_string(),
    );
    mcp.read_response(id)
}

/// Whether a search that ANSWERED holds the note: an error is no absence.
fn finds(res: &serde_json::Value, note: &Note) -> bool {
    let payload = tool_payload(res);
    let hits = payload["hits"]
        .as_array()
        .unwrap_or_else(|| panic!("the search did not answer: {res}"));
    hits.iter().any(|h| h["note"]["id"] == note.id.to_string())
}

/// The person gives a connected assistant a memory: it reads it, and
/// proposes to it, in the SAME process. A revocation closes it as fast.
#[test]
fn a_memory_given_while_connected_needs_no_restart() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    let home = make_cell(&cells, "famiglia", "Fabio parla inglese.");
    let work = make_cell(&cells, "lavoro", "Il progetto Orione usa Rust.");
    make_cell(&cells, "segreta", "Nota riservata su Torino.");
    open_with_policy(&cells, "lavoro", serde_json::json!({ "write": "propose" }));
    let mut mcp = spawn_following(dir.path(), "famiglia", "");
    let said = init(&mut mcp, 1, "2025-06-18", false);
    let words = said["result"]["instructions"].as_str().unwrap_or_default();
    assert!(words.contains("memory_grants"), "{words}");
    assert!(
        !words.contains("lavoro") && !words.contains("segreta"),
        "{words}"
    );

    // not given yet: the answer of a cell that does not exist
    let closed = search(&mut mcp, 2, "lavoro", "Orione");
    let unknown = search(&mut mcp, 3, "inventata", "Orione");
    let message = |v: &serde_json::Value| {
        v["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    };
    assert!(!message(&closed).is_empty(), "{closed}");
    assert_eq!(
        message(&closed).replace("lavoro", "inventata"),
        message(&unknown)
    );
    assert!(!message(&closed).contains("segreta"), "{closed}");

    // reading, given now
    let give = [
        "grants",
        "concede",
        "--tool",
        "reader",
        "--on",
        "lavoro",
        "--actions",
    ];
    owner(dir.path(), &[&give[..], &["read"]].concat());
    let res = search(&mut mcp, 4, "lavoro", "Orione");
    assert!(finds(&res, &work), "{res}");
    // and it joins the search over everything
    let res = search(&mut mcp, 5, "", "Orione");
    assert!(finds(&res, &work), "{res}");
    let res = search(&mut mcp, 6, "segreta", "Torino");
    assert!(!message(&res).is_empty(), "never given: {res}");

    // proposing is another permission, and follows as well
    mcp.send(&propose_call(7, "lavoro", "Orione esce a marzo.").to_string());
    let res = mcp.read_response(7);
    assert!(!message(&res).is_empty(), "reading is not proposing: {res}");
    owner(dir.path(), &[&give[..], &["propose"]].concat());
    mcp.send(&propose_call(8, "lavoro", "Orione esce a marzo.").to_string());
    let res = mcp.read_response(8);
    assert_eq!(tool_payload(&res)["status"], "pending", "{res}");

    // taken back: closed at the next call, the rest untouched
    owner(
        dir.path(),
        &["grants", "revoke", "--tool", "reader", "--on", "lavoro"],
    );
    let res = search(&mut mcp, 9, "lavoro", "Orione");
    assert!(!message(&res).is_empty(), "revoked: {res}");
    mcp.send(&propose_call(10, "lavoro", "Orione esce ad aprile.").to_string());
    let res = mcp.read_response(10);
    assert!(!message(&res).is_empty(), "revoked: {res}");
    let res = search(&mut mcp, 11, "", "Orione");
    assert!(!finds(&res, &work), "{res}");
    let res = search(&mut mcp, 12, "famiglia", "inglese");
    assert!(finds(&res, &home), "{res}");
}

/// Without `--follow-grants` the list of `--cells` stays a limit: an entry
/// a person wrote by hand does not grow with the grants.
#[test]
fn a_server_that_does_not_follow_stays_inside_its_cells() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "famiglia", "Fabio parla inglese.");
    make_cell(&cells, "lavoro", "Il progetto Orione usa Rust.");
    let mut mcp = spawn(dir.path(), "famiglia");
    init(&mut mcp, 1, "2025-06-18", false);
    owner(
        dir.path(),
        &[
            "grants",
            "concede",
            "--tool",
            "reader",
            "--on",
            "lavoro",
            "--actions",
            "read",
        ],
    );
    let res = search(&mut mcp, 2, "lavoro", "Orione");
    assert!(
        res["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("not exposed")),
        "{res}"
    );
}

/// A memory born after the start is reached too, and one made again under
/// the same name is read as it is now, never from the file of before.
#[test]
fn a_memory_born_or_made_again_after_the_start_is_the_one_read() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "famiglia", "Fabio parla inglese.");
    let mut mcp = spawn_following(dir.path(), "famiglia", "");
    init(&mut mcp, 1, "2025-06-18", false);
    // the permission may come before the memory
    owner(
        dir.path(),
        &[
            "grants",
            "concede",
            "--tool",
            "reader",
            "--on",
            "nuova",
            "--actions",
            "read",
        ],
    );
    let res = search(&mut mcp, 2, "nuova", "Orione");
    assert!(res.get("error").is_some(), "{res}");
    let first = make_cell(&cells, "nuova", "Il progetto Orione usa Rust.");
    let res = search(&mut mcp, 3, "nuova", "Orione");
    assert!(finds(&res, &first), "{res}");
    // Windows does not let go of a file somebody holds
    #[cfg(unix)]
    {
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(cells.join(format!("nuova.sqlite{end}")));
        }
        let second = make_cell(&cells, "nuova", "Il progetto Orione ora usa Zig.");
        let res = search(&mut mcp, 4, "nuova", "Orione");
        assert!(finds(&res, &second) && !finds(&res, &first), "{res}");
        // the cell of the start is no exception, gone or made again
        let remove = || {
            for end in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(cells.join(format!("famiglia.sqlite{end}")));
            }
        };
        remove();
        let res = search(&mut mcp, 5, "famiglia", "inglese");
        assert!(res.get("error").is_some(), "{res}");
        let again = make_cell(&cells, "famiglia", "Fabio parla anche inglese antico.");
        let res = search(&mut mcp, 6, "famiglia", "inglese");
        assert!(finds(&res, &again), "{res}");
        remove();
        let last = make_cell(&cells, "famiglia", "Fabio studia inglese.");
        let res = search(&mut mcp, 7, "famiglia", "inglese");
        assert!(finds(&res, &last) && !finds(&res, &again), "{res}");
    }
}

/// `user` is the person, whom no grant limits: its key must not open the
/// whole root through a server that follows.
#[test]
fn a_following_server_is_never_the_person() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "famiglia", "Fabio parla inglese.");
    let out = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args([
            "--cells",
            "famiglia",
            "--follow-grants",
            "--actor",
            "user",
            "--agent-key",
        ])
        .arg(common::provision(dir.path(), "user", "famiglia", ""))
        .stdin(Stdio::null())
        .output()
        .unwrap(/* t */);
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("--follow-grants needs"), "{said}");
}

/// A direct connection follows as well: it writes where it is allowed to
/// now, never proposes, and a cell left out of «all of them» stays closed.
#[test]
fn a_direct_connection_follows_and_never_proposes() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "famiglia", "Fabio parla inglese.");
    make_cell(&cells, "lavoro", "Il progetto Orione usa Rust.");
    let key = common::provision(dir.path(), "reader", "famiglia", "");
    let child = Command::new(env!("CARGO_BIN_EXE_engramma"))
        .args(["mcp", "--root"])
        .arg(dir.path())
        .args(["--cells", "famiglia", "--follow-grants", "--direct"])
        .args(["--actor", "reader", "--agent-key"])
        .arg(key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap(/* t */);
    let mut mcp = Mcp { child };
    init(&mut mcp, 1, "2025-06-18", false);
    mcp.send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#);
    let tools = mcp.read_response(2).to_string();
    assert!(!tools.contains(r#""name":"memory_propose""#), "{tools}");
    let write = |mcp: &mut Mcp, id: i64| {
        mcp.send(
            &serde_json::json!({
                "jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": { "name": "memory_write", "arguments": {
                    "cell": "lavoro", "body": "Orione esce a marzo." } }
            })
            .to_string(),
        );
        mcp.read_response(id)
    };
    assert!(write(&mut mcp, 3).get("error").is_some());
    owner(
        dir.path(),
        &[
            "grants",
            "concede",
            "--tool",
            "reader",
            "--on",
            "lavoro",
            "--actions",
            "read,add",
        ],
    );
    let res = write(&mut mcp, 4);
    assert!(res.get("error").is_none(), "{res}");
    let res = search(&mut mcp, 5, "lavoro", "marzo");
    assert_eq!(
        tool_payload(&res)["hits"].as_array().map(Vec::len),
        Some(1),
        "{res}"
    );
    owner(
        dir.path(),
        &["grants", "revoke", "--tool", "reader", "--on", "lavoro"],
    );
    assert!(write(&mut mcp, 6).get("error").is_some());
}

/// The answer of a confirmation form comes back through the assistant: a
/// permission taken back between the two rounds refuses it, and the
/// proposal waits for the person.
#[test]
fn a_confirmation_after_the_revocation_is_refused() {
    let dir = common::test_dir();
    let cells = cell_root(dir.path());
    make_cell(&cells, "mem", "Fabio nuota in piscina.");
    open_with_policy(&cells, "mem", serde_json::json!({ "write": "confirm" }));
    let mut mcp = spawn_writing(dir.path(), "mem", "mem", "claude");
    let round = |id: i64, more: serde_json::Value| {
        let mut call = propose_call(id, "mem", "Fabio va in barca.");
        call["params"]["_meta"] = serde_json::json!({
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientCapabilities": { "elicitation": {} }
        });
        for (k, v) in more.as_object().unwrap(/* t */) {
            call["params"][k] = v.clone();
        }
        call.to_string()
    };
    mcp.send(&round(2, serde_json::json!({})));
    let res = mcp.read_response(2);
    let state = res["result"]["requestState"].clone();
    assert!(state.is_string(), "{res}");
    owner(
        dir.path(),
        &["grants", "revoke", "--tool", "claude", "--on", "mem"],
    );
    mcp.send(&round(
        3,
        serde_json::json!({
            "inputResponses": { "confirm": {
                "action": "accept", "content": { "text": "Fabio va in barca." } } },
            "requestState": state
        }),
    ));
    let res = mcp.read_response(3);
    assert!(
        res["error"]["message"]
            .as_str()
            .is_some_and(|m| m.starts_with("NOT_GRANTED:")),
        "{res}"
    );
    let cell = Cell::open_unjudged(&cells.join("mem.sqlite")).unwrap(/* t */);
    let queue = cell
        .proposals(&engramma_core::cell::proposals::ProposalsFilter::default())
        .unwrap(/* t */);
    assert_eq!(queue.len(), 1, "it waits for the person");
}
