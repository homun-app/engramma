"""Regressione B1 su macOS. Solo archivi nuovi e file Cursor simulati."""

import http.server
import json
import subprocess as sp
import sys
import tempfile
import threading
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path
from shutil import copytree

binary = Path(sys.argv[1]).resolve(strict=True)
cmd = ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)", str(binary)]


@contextmanager
def archive():
    global home, env
    with tempfile.TemporaryDirectory(prefix="b1-") as d:
        home = Path(d).resolve()
        env = {
            "HOME": str(home),
            "PATH": "/usr/bin:/bin",
            "ENGRAMMA_NO_UPDATE_CHECK": "1",
        }
        (home / ".cursor").mkdir()
        (home / "prova.html").write_text("<p>Ginepro713 valore privato 4521.</p>")
        cli("init")
        cli(
            "add",
            "--source",
            "user",
            "--confidence",
            "stated",
            "--no-embed",
            "-",
            body="Quarzo432",
        )
        cli("docs", "add", "prova.html", "--no-embed")
        yield


def cli(*args, body=""):
    return sp.check_output(
        cmd + ["--root", str(home / "db"), *args],
        cwd=home,
        env=env,
        input=body,
        text=True,
        timeout=10,
    )


def connect(*args):
    if "--cells" not in args:
        args = ("--cells", "default", *args)
    cli("connect", "--client", "cursor", "--yes", *args)
    config = json.loads((home / ".cursor/mcp.json").read_text())["mcpServers"][
        "engramma"
    ]
    assert (
        Path(config["command"]).resolve() == binary
        and str(home / "db") in config["args"]
    )
    return config["args"]


def refused(args):
    response = sp.run(
        cmd + args,
        check=False,
        env=env,
        cwd=home,
        input="",
        text=True,
        capture_output=True,
        timeout=5,
    )
    assert response.returncode != 0 and not response.stdout, response


class Client:
    def __init__(self, args):
        self.p = sp.Popen(cmd + args, env=env, cwd=home, stdin=-1, stdout=-1, text=True)
        self.n = 0
        self.rpc(
            "initialize",
            {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "local", "version": "1"},
            },
        )
        self.rpc("notifications/initialized", {}, True)

    def rpc(self, m, params=None, notify=False):
        if params is None:
            params = {}
        self.n += 1
        msg = {"jsonrpc": "2.0", "method": m, "params": params}
        if not notify:
            msg["id"] = self.n
        print(json.dumps(msg), file=self.p.stdin, flush=True)
        if not notify:
            while True:
                s = self.p.stdout.readline()
                if not s:
                    raise RuntimeError("closed")
                r = json.loads(s)
                if r.get("id") == self.n:
                    return r.get("result", r)

    def call(self, name, **a):
        r = self.rpc("tools/call", {"name": "memory_" + name, "arguments": a})
        out = r.get("content", [{"text": r}])[0]["text"]
        return out

    def close(self):
        self.p.stdin.close()
        self.p.wait(4)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def found(self, q):
        return bool(json.loads(self.call("search", query=q))["hits"])


with archive():
    args = connect("--cells", "default,docs")
    db = home / "db"
    key = args.index("--agent-key")
    refused(args[:key] + args[key + 2 :])
    refused(args[:key])
    refused(args[:key] + ["--actor", "unknown"])
    with Client(args) as c:
        assert c.found("Quarzo432")
        new = cli("agent-key", "cursor", "--rotate").strip()
        assert "error" in c.call("search", query="Quarzo432")
    refused(args)
    args[key + 1] = new
    with Client(args) as c:
        assert c.found("Quarzo432")
    print("OK anonymous, legacy, missing and rotated key")
    cli(
        "grants",
        "profile",
        "consultation",
        "--tool",
        "cursor",
        "--on",
        "default",
        "--except",
        "default=addonce",
        "--apply",
    )
    direct = args + ["--direct"]
    with Client(direct) as c:
        assert "id" in json.loads(c.call("write", cell="default", body="Agente222"))
    cli(
        "grants",
        "profile",
        "consultation",
        "--tool",
        "cursor",
        "--on",
        "default",
        "--except",
        "default=addonce",
        "--apply",
    )
    backup = home / "backup"
    copytree(db, backup)
    for name in (
        "config.json",
        "local-source-inbox.json",
        "oauth.db",
        "reviewers.yaml",
        "devices.db",
    ):
        (backup / name).write_text("never copy")
    with Client(direct) as c:
        assert "id" in json.loads(c.call("write", cell="default", body="Dopo333"))
    cli("grants", "revoke", "--tool", "cursor")

    def files():
        return {
            p: sha256(p.read_bytes()).digest() for p in backup.rglob("*") if p.is_file()
        }

    before = files()
    dest = home / "recovered"

    def recover(*opts, fail=False):
        result = sp.run(
            cmd
            + ["--json", "--root", str(dest), "recover-archive", str(backup), *opts],
            check=False,
            env=env,
            cwd=home,
            capture_output=True,
            text=True,
            timeout=10,
        )
        assert (result.returncode != 0) == fail, result
        if not fail:
            return json.loads(result.stdout)

    assert not recover()["restored"] and not dest.exists()
    fake = backup / "grants.db-wal"
    fake.touch()
    recover("--apply", fail=True)
    fake.unlink()
    assert not dest.exists()
    blob = next((backup / "blobs").iterdir())
    blob.rename(home / "missing")
    recover("--apply", fail=True)
    assert not dest.exists() and not list(home.glob(".recover-*"))
    (home / "missing").rename(blob)
    assert recover("--apply")["restored"]
    recover("--apply", fail=True)
    assert before == files()
    assert (dest / "device.key").read_bytes() != (backup / "device.key").read_bytes()
    assert (dest / "blobs" / blob.name).read_bytes() == blob.read_bytes()
    assert all(
        not (dest / p).exists()
        for p in (
            ".agent-keys",
            "oauth.db",
            "config.json",
            "local-source-inbox.json",
            "reviewers.yaml",
            "devices.db",
        )
    )
    db.rename(home / "live")
    dest.rename(db)
    refused(args)
    args[key + 1] = cli("agent-key", "cursor").strip()
    with Client(args + ["--direct"]) as c:
        assert "error" in c.call("write", cell="default", body="No456")
        assert "error" in c.call("search", cell="docs", query="Ginepro713")
        assert "error" in c.call("search", cell="default", query="Agente222")
    assert "Agente222" in cli("search", "Agente222")
    assert "Dopo333" not in cli("search", "Dopo333", "--json").split('"hits"')[-1]
    assert json.loads(cli("grants", "list", "--json"))["preset"] == "gestisci"
    for cell in ["default", "docs"]:
        cli("--cell", cell, "verify")
    cli(
        "grants",
        "profile",
        "consultation",
        "--tool",
        "cursor",
        "--on",
        "docs",
        "--except",
        "docs=consultation",
        "--apply",
    )
    with Client(args) as c:
        assert c.found("Ginepro713") and not c.found("Agente222")
    print(
        "OK offline recovery, signed history, original, old grant and credential denied, explicit docs only"
    )

with archive():
    args = connect() + ["--direct"]

    def mode(option):
        cli(
            "grants",
            "profile",
            "consultation",
            "--tool",
            "cursor",
            "--on",
            "default",
            "--except",
            "default=" + option,
            "--apply",
        )

    def save(client, text, **kw):
        return client.call("write", cell="default", body=text, **kw)

    def saved(answer):
        return isinstance(answer, str) and len(json.loads(answer)["id"]) == 26

    # Restore a single cell, keeping the root ledger. A full rollback of
    # every local copy is a distinct trust boundary, exercised separately.

    mode("addonce")
    copytree(home / "db/cells", home / "before")
    with Client(args) as c:
        assert saved(save(c, "Una123"))
    copytree(home / "db", home / "after")
    (home / "db").rename(home / "original")
    (home / "after").rename(home / "db")
    with Client(args) as c:
        assert "error" in save(c, "No123")
    (home / "db/cells").rename(home / "used")
    (home / "before").rename(home / "db/cells")
    with Client(args) as c:
        assert "error" in save(c, "No123")
    cli("verify")
    print("OK post-use root and pre-use cell restore")

    def profile(tool):
        return json.loads(
            cli(
                "--json",
                "grants",
                "profile",
                "consultation",
                "--tool",
                tool,
                "--on",
                "default",
                "--apply",
            )
        )

    mode("consultation")
    with Client(args) as c:
        nid = json.loads(c.call("search", query="Quarzo432"))["hits"][0]["note"]["id"]
        version = json.loads(c.call("get", id=nid))["note"]["version"]
    cli("grants", "tool", "add", "claude-code")
    other = args.copy()
    other[other.index("--actor") + 1] = "claude-code"
    refused(other)
    other[other.index("--agent-key") + 1] = cli("agent-key", "claude-code").strip()
    mode("readonce")
    cli(
        "grants",
        "profile",
        "consultation",
        "--tool",
        "claude-code",
        "--on",
        "default",
        "--except",
        "default=readonce",
        "--apply",
    )
    assert profile("cursor")["tool"] != profile("claude-code")["tool"]
    assert "Quarzo432" not in cli("hook", "claude-code", "session-start", body="{}")
    with Client(args) as c, Client(args) as rival, Client(other) as bot:
        assert "error" in c.call("tags", cell="default")
        with ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [
                pool.submit(c.call, "search", query="Quarzo432"),
                pool.submit(rival.call, "get", id=nid, cell="default"),
            ]
            answers = [j.result() for j in jobs]
            assert (
                sum(
                    "Quarzo432" in str(a) and "error" not in a and ('"body"' in str(a))
                    for a in answers
                )
                == 1
            ), answers
        assert "error" in c.call("get", id=nid)
        assert not rival.found("Quarzo432")
        answers = json.loads(
            cli("--json", "grants", "explain", "mcp:cursor", "default")
        )["answers"]
        assert not any(a["allowed"] for a in answers)
        assert not any(g["in_force"] for g in json.loads(c.call("grants"))["grants"])
        assert profile("cursor")["planned"]["default"] == "deny"
        cli("grants", "revoke", "--tool", "cursor", "--on", "default")
        assert "Quarzo432" in bot.call("get", id=nid)
        assert not bot.found("Quarzo432")
    with Client(other) as bot:
        assert "error" in bot.call("get", id=nid)
    print("OK two keys, hook, concurrent implicit search/get, profile, revoke, restart")

    with Client(args) as c:
        mode("autonomous")

        def trash(v):
            return c.call("trash", cell="default", id=nid, version=v)

        assert "error" in trash(version)
        assert "error" in c.call("create_cell", cell="nuova")
        mode("trash")
        assert "error" in trash(version + 1)
        assert "trashed" in trash(version)
        assert not c.found("Quarzo432")
        try:
            cli("recover", nid, str(version + 1))
        except sp.CalledProcessError:
            pass
        else:
            raise AssertionError("recovery accepted wrong version")
        cli("recover", nid, str(version))
        assert c.found("Quarzo432")
        cli(
            "grants",
            "concede",
            "--tool",
            "cursor",
            "--on",
            "nuova",
            "--actions",
            "createcell",
        )
        for bad in ("../x", "default", "nuova-snap-1", "altra"):
            assert "error" in c.call("create_cell", cell=bad)
        result = c.call("create_cell", cell="nuova")
        assert "created" in result, result
        assert "error" in c.call("create_cell", cell="nuova")
        assert "error" in c.call("search", cell="nuova", query="Quarzo432")
    cli("verify")
    cli("--cell", "nuova", "verify")
    mode("consultation")
    cli("grants", "concede", "--tool", "cursor", "--on", "default", "--actions", "add")
    with Client(args) as c:
        assert saved(save(c, "SoloAggiunta222"))
        assert "error" in save(c, "No123", id=nid, version=version + 2)
        assert "error" in trash(version + 2)
    cli("verify")
    print("OK versioned trash, restore, create exact name, no automatic exposure")

with archive():
    args = connect() + ["--direct"]

    cli("policy", "set", "write=propose")
    mode("proposeonce")
    for first in (True, False):
        with Client(args[:-1] + ["--write", "default"]) as c:
            response = c.call("propose", text="Proposta712" if first else "Proposta842")
            assert "pending" in response if first else "error" in response, response
    with Client(args) as c:
        assert "error" in save(c, "No123")
        original = json.loads(c.call("search", query="Quarzo432"))["hits"][0]["note"][
            "id"
        ]
        v = json.loads(c.call("get", id=original))["note"]["version"]
        mode("addonce")
        cli(
            "grants",
            "profile",
            "autonomous",
            "--tool",
            "cursor",
            "--on",
            "default",
            "--apply",
        )
        assert "error" in save(c, "No123", id=original, version=v)
        result = save(c, "Rovere884")
        assert saved(result), result
        assert "error" in save(c, "No123")
    with Client(args) as c:
        assert "error" in save(c, "No123")
        assert c.found("Rovere884")
        cli(
            "grants",
            "profile",
            "autonomous",
            "--tool",
            "cursor",
            "--on",
            "default",
            "--apply",
        )
        assert "error" in save(c, "No123")
        mode("updateonce")
        assert "error" in save(c, "No123")
        assert "error" in save(c, "No123", id=original, version=v + 1)
        result = save(c, "Platano987", id=original, version=v)
        assert saved(result), result
        assert "error" in save(c, "No123", id=original, version=v + 1)
        note = json.loads(c.call("get", id=original))["note"]
        assert note["version"] == v + 1 and note["body"] == "Platano987", note
        mode("addonce")
        other = args.copy()
        other[other.index("--actor") + 1] = "second-bot"
        refused(other[:-1])
        refused(other)
        cli("grants", "tool", "add", "second-bot")
        other[other.index("--agent-key") + 1] = cli("agent-key", "second-bot").strip()
        with Client(other) as bot:
            assert "error" in save(bot, "No123")
        with Client(args) as rival, ThreadPoolExecutor(max_workers=2) as pool:
            jobs = [
                pool.submit(save, client, "Concorrenza" + str(i))
                for i, client in enumerate((c, rival))
            ]
            answers = [job.result() for job in jobs]
            assert sum(saved(answer) for answer in answers) == 1, answers
        mode("autonomous")
        assert "error" in save(c, "No123", id=original, version=v)
        assert saved(save(c, "Noce555", id=original, version=v + 1))
        assert saved(save(c, "Abete777"))
        versions = json.loads(cli("--json", "history", original))["versions"]
        assert [x["note"]["body"].strip() for x in versions] == [
            "Quarzo432",
            "Platano987",
        ]
        current = json.loads(c.call("get", id=original))["note"]
        assert current["body"] == "Noce555" and current["version"] == v + 2
        assert current["source"] == "mcp:cursor"
        assert versions[-1]["op"]["actor"] == "mcp:cursor"
        cli("grants", "revoke", "--tool", "cursor", "--on", "default")
        assert "error" in save(c, "No123")
    print(
        "OK direct add, update another author's note, stale version, single use, restart, revoke"
    )

with archive():
    args = connect("--cells", "default,docs")

    def single_docs():
        cli(
            "grants",
            "profile",
            "autonomous",
            "--tool",
            "cursor",
            "--on",
            "docs",
            "--except",
            "docs=readonce",
            "--apply",
        )

    single_docs()
    with Client(args) as c:
        assert c.found("Ginepro713")
        assert not c.found("Ginepro713") and c.found("Quarzo432")
        assert "error" in c.call("search", cell="docs", query="Ginepro713")
        single_docs()
        assert not c.found("Assente997")
        assert not c.found("Ginepro713")
        single_docs()
        cli("grants", "revoke", "--tool", "cursor", "--on", "docs")
        assert not c.found("Ginepro713") and c.found("Quarzo432")
    print(
        "OK mixed search, document read once, miss, explicit renewal and live revocation"
    )

with archive():
    args = connect("--cells", "default,docs", "--propose")
    cli("policy", "set", "write=propose")
    with Client(args) as old:
        assert old.found("Ginepro713")
        connect("--cells", "default", "--no-propose")
        assert not old.found("Ginepro713") and old.found("Quarzo432")
        assert "error" in old.call("propose", text="Prova123")
        cli("disconnect", "cursor")
        with Client(connect()) as new:
            assert "error" in new.call("search", cell="default", query="Quarzo432")
        assert "error" in old.call("search", cell="default", query="Quarzo432")
    print("OK live restriction, disconnect and no implicit restoration")
with archive():
    with Client(connect()) as c:
        assert not c.found("Ginepro713") and c.found("Quarzo432")
        assert "--write" not in connect()
        assert "error" in c.call("search", cell="docs", query="Ginepro713")
    print("OK noninteractive minimum")
with archive():
    (home / ".claude").mkdir()
    tool = home / "claude"
    tool.write_text("#!/bin/sh\nexit 1\n")
    tool.chmod(0o700)
    env["PATH"] = str(home) + ":" + env["PATH"]
    p = sp.run(
        cmd
        + ["--root", str(home / "db"), "connect", "--client", "claude-code", "--yes"],
        env=env,
        cwd=home,
        check=False,
        capture_output=True,
        timeout=10,
    )
    assert p.returncode != 0
    refused(
        [
            "--root",
            str(home / "db"),
            "mcp",
            "--actor",
            "claude-code",
            "--cells",
            "default",
        ]
    )
    assert "read" not in [
        a["action"]
        for a in json.loads(
            cli("--json", "grants", "explain", "mcp:claude-code", "default")
        )["answers"]
        if a["allowed"]
    ]
    print("OK failed client, no access on stdio restart")
with archive():
    for i in range(30):
        cli("cell", "create", f"p{i}")
    connect()

    def rights(cell):
        answers = json.loads(cli("--json", "grants", "explain", "mcp:cursor", cell))[
            "answers"
        ]
        return {a["action"] for a in answers if a["allowed"]}

    plan = [
        "grants",
        "profile",
        "--tool",
        "cursor",
        "autonomous",
        "--all-future",
        "--except",
        "p1=consultation",
        "--except",
        "p2=collaborative",
        "--except",
        "docs=deny",
    ]
    cli(*plan)
    assert not rights("p3")
    cli(*plan, "--apply")
    cli("cell", "create", "future")
    assert (
        rights("p1") == {"read"}
        and rights("p2") == {"read", "propose"}
        and not rights("docs")
    )
    assert rights("future") == {"read", "propose", "add", "update", "importpdf"}
    cli("grants", "revoke", "--tool", "cursor", "--on", "p3")
    for i in range(30):
        if i not in (1, 2):
            assert rights(f"p{i}") == (
                set() if i == 3 else {"read", "propose", "add", "update", "importpdf"}
            )
    switch = plan[:6]
    switch[4] = "consultation"
    cli(*switch, "--apply")
    assert not rights("p3") and not rights("docs")
    assert rights("p2") == {"read", "propose"}
    assert rights("p4") == {"read"}
    switch[4] = "autonomous"
    cli(*switch, "--apply")
    assert rights("p1") == {"read"} and not rights("p3")
    assert rights("p4") == {"read", "propose", "add", "update", "importpdf"}
    print("OK 30 cells, three profiles, preview, future cell and selective revocation")

with archive():
    folder = home / "inbox"
    folder.mkdir()
    pdf = Path("crates/engramma-docs/tests/ocr/misto.pdf").read_bytes()
    args = connect("--cells", "default,docs") + ["--import-source", "inbox"]

    def permit():
        cli(
            "grants",
            "profile",
            "autonomous",
            "--tool",
            "cursor",
            "--on",
            "docs",
            "--apply",
        )

    def approve(*more):
        cli(
            "local-source",
            "allow",
            "inbox",
            "cursor",
            "docs",
            str(folder),
            "--approve-indexing",
            *more,
        )

    def deliver(c, name, rid):
        return c.call(
            "import",
            cell="docs",
            input={"kind": "local_file", "source_id": "inbox", "relative_path": name},
            request_id=rid,
        )

    permit()
    approve("--once", "one.pdf")
    (folder / "one.pdf").write_bytes(pdf)
    (folder / "two.pdf").write_bytes(pdf)
    with Client(args) as c:
        assert "access_denied" == deliver(c, "two.pdf", "bad")
        receipt = deliver(c, "one.pdf", "r1")
        assert "stored" in receipt, receipt
    with Client(args) as c:
        assert receipt == deliver(c, "one.pdf", "r1")
        assert "access_denied" == deliver(c, "one.pdf", "r2")
    cli("local-source", "revoke", "inbox")
    approve()
    (folder / "later.pdf").write_bytes(pdf)
    with Client(args) as c:
        assert "origin_added" in deliver(c, "later.pdf", "r3")
        cli("disconnect", "cursor")
        permit()
        assert "error" in deliver(c, "later.pdf", "r4")
    print("OK one attempt, receipt, permanent source, new file and disconnect")

# Solo loopback, nessuna chiave o modello reale.

received = []
ready = threading.Event()


class Receiver(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        received.append("POST")
        ready.set()
        data = json.loads(self.rfile.read(int(self.headers["content-length"])))
        received.extend(data["input"])
        v = json.dumps(
            {
                "data": [
                    {"index": i, "embedding": [1.0] + [0.0] * 7}
                    for i in range(len(data["input"]))
                ]
            }
        ).encode()
        self.send_response(200)
        self.send_header("Content-Length", str(len(v)))
        self.end_headers()
        self.wfile.write(v)
        if "Segreto877" in str(received):
            ready.set()


cmd[2] = (
    '(version 1)(allow default)(deny network-outbound)(allow network-outbound (remote ip "localhost:*"))'
)
with archive(), http.server.HTTPServer(("127.0.0.1", 0), Receiver) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        model = {
            "kind": "http",
            "url": "http://127.0.0.1:" + str(server.server_port),
            "model": "fake",
            "dim": 8,
        }
        (home / "db/config.json").write_text(json.dumps({"embedder": model}))
        cli("policy", "set", "write=propose")
        (home / "nuovo.html").write_text("<p>Corallo882</p>")
        cli("docs", "add", "nuovo.html")
        assert not received
        with Client(connect("--cells", "default,docs", "--propose")) as c:
            assert c.found("Ginepro713") and not received
            assert (
                json.loads(c.call("propose", text="Sospesa628"))["status"] == "pending"
            )
            assert not received
        (home / "fine.html").write_text("<p>Segreto877</p>")
        cli("docs", "add", "fine.html", "--no-embed")
        assert not ready.is_set()
        p = sp.Popen(
            cmd + ["--root", str(home / "db"), "serve"],
            env=env,
            cwd=home,
            stdout=sp.DEVNULL,
            stderr=sp.DEVNULL,
        )
        try:
            assert not ready.wait(2) and p.poll() is None and not received
        finally:
            p.terminate()
            p.wait(5)
        print("OK zero POST, arretrati, query, proposta e riavvio")
        # A silent receiver is meaningful only if it can receive the same
        # workload with explicit consent. Then revoke on the live server.
        config = home / "db/config.json"
        consent = "allow_local_embedding_for_all_cells_queries_drafts_and_backlog"
        config.write_text(json.dumps({"embedder": model, consent: model["url"]}))
        (home / "controllo.html").write_text("<p>Positivo932</p>")
        cli("docs", "add", "controllo.html")
        assert "Positivo932" in str(received) and "Segreto877" in str(received)
        with Client(connect("--cells", "docs")) as c:
            received.clear()
            assert c.found("Positivo932") and received
            config.write_text(json.dumps({"embedder": model}))
            received.clear()
            assert c.found("Positivo932") and not received
        print("OK loopback positive control, live consent withdrawal, text fallback")
    finally:
        server.shutdown()


def inspect_sessions():
    import http.client
    import re
    import time
    from urllib.parse import urlsplit

    with archive():
        args = connect()
        file = home / ".cursor/mcp.json"
        config = json.loads(file.read_text())
        rows = config["mcpServers"]
        row = rows["engramma"]
        log = home / "log"
        with log.open("w") as stream:
            proc = sp.Popen(
                [
                    "sandbox-exec",
                    "-p",
                    (
                        "(version 1)(allow default)(deny network-outbound)"
                        '(allow network-outbound (remote ip "localhost:*"))'
                    ),
                    str(binary),
                    "--root",
                    str(home / "db"),
                    "serve",
                ],
                cwd=home,
                env=env,
                stdout=stream,
                stderr=sp.STDOUT,
            )
            try:
                for _ in range(100):
                    entry = re.search(
                        r"serve: (http://127\.0\.0\.1:\S+)", log.read_text()
                    )
                    if entry:
                        break
                    time.sleep(0.05)
                assert entry
                url = urlsplit(entry[1])
                con = http.client.HTTPConnection("127.0.0.1", url.port, timeout=8)
                con.request("GET", url.path + "?" + url.query)
                res = con.getresponse()
                cookie = res.getheader("set-cookie").split(";")[0]
                res.read()

                def inspect():
                    con.request("GET", "/api/v1/grants", headers={"Cookie": cookie})
                    res = con.getresponse()
                    assert res.status == 200
                    raw = res.read()
                    for value in (
                        ".agent-keys",
                        "--agent-key",
                        str(home),
                        "Quarzo432",
                        "SECRET",
                    ):
                        assert value.encode() not in raw
                    return json.loads(raw)["access"]["agents"][0]

                assert not inspect()["sessions"]
                cli("policy", "set", "write=propose")
                cli(
                    "grants",
                    "profile",
                    "collaborative",
                    "--tool",
                    "cursor",
                    "--on",
                    "default",
                    "--apply",
                )
                with Client(args) as reader:
                    assert reader.found("Quarzo432")
                    assert inspect()["sessions"][0]["matches_saved"]
                    original = json.loads(file.read_text())
                    old = original["mcpServers"]["engramma"]["args"]
                    old[old.index("--root") + 1] = str(home / "retired")
                    file.write_text(json.dumps(original))
                    other = inspect()
                    assert other["saved"][0]["state"] == "other"
                    assert not other["sessions"][0]["matches_saved"]
                    record = next((home / "db/.agent-keys").glob("session-*"))
                    raw = record.read_bytes()
                    data = json.loads(raw)
                    data[0]["direct"] = True
                    record.write_text(json.dumps(data))
                    modified = inspect()
                    assert modified["unverified"] and not modified["sessions"]
                    record.write_bytes(raw)
                    row["env"] = {"TOKEN": "SECRET"}
                    rows["copy"] = dict(row, args=args + ["--write", "default"])
                    file.write_text(json.dumps(config))
                    with Client(rows["copy"]["args"]) as writer:
                        writer.rpc("tools/list")
                        view = inspect()
                        assert len(view["saved"]) == len(view["sessions"]) == 2, view
                        assert sorted(
                            s["available"][0]["actions"] for s in view["sessions"]
                        ) == [["read"], ["read", "propose"]], view
                        del rows["copy"]
                        file.write_text(json.dumps(config))
                        assert (
                            sum(s["matches_saved"] for s in inspect()["sessions"]) == 1
                        )
                        cli("policy", "set", "write=off")
                        assert any(
                            "off" in s["available"][0]["limits"]
                            for s in inspect()["sessions"]
                        )
                    mode("readonce")
                    for _ in range(2):
                        assert inspect()["sessions"][0]["available"][0]["actions"] == [
                            "readonce"
                        ]
                    assert reader.found("Quarzo432")
                    assert inspect()["sessions"][0]["available"][0]["actions"] == []
                    mode("addonce")
                    with Client(args + ["--direct"]) as direct:
                        direct.rpc("tools/list")
                        assert any(
                            "addonce" in s["available"][0]["actions"]
                            for s in inspect()["sessions"]
                        )
                        assert saved(save(direct, "B17"))
                        assert all(
                            "addonce" not in s["available"][0]["actions"]
                            for s in inspect()["sessions"]
                        )
                    cli("grants", "revoke", "--tool", "cursor", "--on", "default")
                    assert not inspect()["sessions"][0]["available"][0]["actions"]
                    assert not reader.found("Quarzo432")
                    cli("agent-key", "cursor", "--rotate")
                    view = inspect()
                    assert not view["sessions"] and view["unverified"]
                    assert view["saved"][0]["state"] == "obsolete"
                args[args.index("--agent-key") + 1] = cli("agent-key", "cursor").strip()
                with Client(args) as abrupt:
                    abrupt.rpc("tools/list")
                    assert inspect()["sessions"]
                    abrupt.p.kill()
                    abrupt.p.wait(4)
                    assert not inspect()["sessions"]
                folder = home / "pdf"
                folder.mkdir()
                cli(
                    "grants",
                    "profile",
                    "autonomous",
                    "--tool",
                    "cursor",
                    "--on",
                    "docs",
                    "--apply",
                )
                cli(
                    "local-source",
                    "allow",
                    "inbox",
                    "cursor",
                    "docs",
                    str(folder),
                    "--approve-indexing",
                    "--once",
                    "one.pdf",
                )
                args[args.index("--cells") + 1] = "docs"
                with Client(args + ["--import-source", "inbox"]) as importer:
                    importer.rpc("tools/list")
                    assert inspect()["sessions"][0]["available"][0]["actions"] == [
                        "read",
                        "pdfonce",
                    ]
                    cli("local-source", "revoke", "inbox")
                    assert inspect()["sessions"][0]["available"][0]["actions"] == [
                        "read"
                    ]
                file.write_text("invalid")
                assert not inspect()["saved"]
                con.close()
                print(
                    "OK B1.7 separate sessions, shared identity, drift, policy, once, revoke, rotate, crash"
                )
            finally:
                proc.terminate()
                proc.wait(5)


inspect_sessions()
