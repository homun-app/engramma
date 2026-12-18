"""Offline v1 upgrade regression. Pass the new CLI and a v1 CLI."""
import hashlib
import http.server
import shutil
import threading
import os
from pathlib import Path
import pty
import select
import sqlite3
import subprocess as sp
import sys
import tempfile
import time

new, old = (Path(a).resolve(strict=True) for a in sys.argv[1:])


def cmd(binary, *args, data="", ok=True):
    p = sp.run([binary, *args], cwd=home, env=env, input=data, text=True,
               capture_output=True, timeout=30)
    assert (p.returncode == 0) == ok, p
    return p.stdout + p.stderr


def hashes(root):
    return {p.relative_to(root): hashlib.sha256(p.read_bytes()).digest()
            for p in root.rglob("*") if p.is_file()}


def session(args, consent, expect, change=None):
    master, slave = pty.openpty()
    try:
        p = sp.Popen([new, *args], stdin=slave, stdout=slave, stderr=slave, cwd=home, env=env)
        os.close(slave)
        out = b""
        sent = False
        end = time.monotonic() + 30
        while time.monotonic() < end:
            if select.select([master], [], [], 0.1)[0]:
                try:
                    chunk = os.read(master, 8192)
                except OSError:
                    break
                if not chunk:
                    break
                out += chunk
            if b"[y/N]" in out and not sent:
                assert consent is not None, out
                if change:
                    change()
                os.write(master, consent + b"\n")
                sent = True
            if expect in out:
                break
        assert sent == (consent is not None) and expect in out, out[-1200:]
    finally:
        if p.poll() is None:
            p.terminate()
        p.wait(5)
        os.close(master)


with tempfile.TemporaryDirectory(prefix="engramma-test-v1-auto-") as tmp:
    home = Path(tmp).resolve()
    env = dict(HOME=str(home), PATH="/usr/bin:/bin", ENGRAMMA_NO_UPDATE_CHECK="1")
    src = home / ".engramma"
    (home / ".cursor").mkdir()
    cmd(old, "init")
    cmd(old, "add", "--source", "user", "--confidence", "stated", "--no-embed", "-", data="Quarzo432 codice 87317")
    (home / "file.html").write_text("<p>Ginepro713 valore privato 4521.</p>")
    cmd(old, "docs", "add", "file.html", "--no-embed")
    cmd(old, "connect", "--client", "cursor", "--cells", "default,docs", "--yes")
    before = hashes(src)
    app = ["app", "--no-open"]
    for args in [app, ["update"], ["self", "update"]]:
        msg = cmd(new, *args, data="y\n", ok=False)
        assert "v1" in msg and "interactive terminal" in msg, msg
        assert hashes(src) == before
    print("PASS noninteractive app and update refuse before writes")
    session(app, b"n", b"cancelled")
    assert hashes(src) == before
    assert not list(home.glob(".engramma-upgrade-*"))
    with (src / "grants.db").open("rb"):
        session(app, None, b"closure uncertain")
    session(["--json", *app], None, b"interactive terminal")
    changed = src / "late-file"
    session(app, b"y", b"archive changed", lambda: changed.write_bytes(b"late"))
    changed.unlink()
    assert hashes(src) == before
    broken = home / "broken"
    shutil.copytree(src, broken)
    (broken / "grants.db").write_bytes(b"invalid" * 100)
    bad = hashes(broken)
    session(["--root", broken, *app], None, b"archive database")
    assert hashes(broken) == bad
    assert not list(home.glob(".engramma-upgrade-*"))
    print("PASS open file, JSON, changed source, invalid registry")
    second = home / "second"
    second.mkdir(mode=0o700)
    shutil.copytree(src, second / "memory")
    wal = src / "cells/default.sqlite-wal"
    shm = src / "cells/default.sqlite-shm"
    shm.write_bytes(bytes(32768))
    wal.write_bytes(b"pending")
    busy = hashes(src)
    session(app, None, b"checkpoint")
    assert hashes(src) == busy
    wal.write_bytes(b"")
    before = hashes(src)
    session(app, b"y", b"http://")
    container, = home.glob(".engramma-upgrade-*")
    backup = container / "backup"
    assert {Path(str(k)[6:]): v for k, v in hashes(backup).items() if str(k).startswith("saved-")} == before
    assert "87317" in cmd(new, "search", "Quarzo432")
    assert "4521" in cmd(new, "--cell", "docs", "search", "Ginepro713")
    assert "newer" in cmd(old, "grants", "list", ok=False)
    assert "retired" in cmd(new, "--root", container / "previous", "grants", "list", ok=False)
    assert not (src / ".agent-keys").exists()
    assert "87317" in cmd(new, "search", "Quarzo432")
    assert len(list(home.glob(".engramma-upgrade-*"))) == 1
    print("PASS cancel, app, original path, verified backup, notes, docs, retirement, repeat")

    assert container.stat().st_mode & 0o077 == 0
    with sqlite3.connect(src / "grants.db") as db:
        assert db.execute("SELECT COUNT(*) FROM acts WHERE kind='revoca'").fetchone()[0]
    cmd(new, "--root", home / "restored", "recover-archive", backup, "--apply")
    assert "87317" in cmd(new, "--root", home / "restored", "search", "Quarzo432")
    print("PASS private backup, revocation and independent restore")

    class Releases(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(b"[]")

    with http.server.HTTPServer(("127.0.0.1", 0), Releases) as server:
        env["ENGRAMMA_UPDATE_API_URL"] = f"http://127.0.0.1:{server.server_port}"
        threading.Thread(target=server.serve_forever, daemon=True).start()
        args = ["--root", second / "memory", "update"]
        assert "is the latest" in cmd(new, *args, "--check")
        assert not list(second.glob(".engramma-upgrade-*"))
        session(args, b"y", b"is the latest")
        assert "87317" in cmd(new, *args[:2], "search", "Quarzo432")
        assert "is the latest" in cmd(new, *args)
        assert len(list(second.glob(".engramma-upgrade-*"))) == 1
        server.shutdown()
    print("PASS check-only, explicit root, update and idempotence")
