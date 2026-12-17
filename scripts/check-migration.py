"""macOS: python3 scripts/check-migration.py NEW V1 [V1 ...]. Isolated synthetic archives."""

import json
import sqlite3
import subprocess as sp
import sys
import tempfile
import time
from hashlib import sha256
from pathlib import Path

new = Path(sys.argv[1]).resolve(strict=True)
sandbox = ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)"]


def run(binary, root, *args, ok=True, body=""):
    p = sp.run(
        [*sandbox, binary, "--root", root, *args],
        check=False,
        cwd=home,
        env=env,
        input=body,
        text=True,
        capture_output=True,
        timeout=30,
    )
    assert (p.returncode == 0) == ok, p
    return p.stdout if ok else p.stderr


def hashes(root):
    return {
        f.relative_to(root): sha256(f.read_bytes()).digest()
        for f in root.rglob("*")
        if f.is_file()
    }


def test(old):
    (home / ".cursor").mkdir()
    src, dst, bak = home / "src", home / "nuovà memoria", home / "copia"
    run(old, src, "init")
    run(
        old,
        src,
        "add",
        "--source",
        "user",
        "--confidence",
        "stated",
        "--no-embed",
        "-",
        body="Quarzo432 codice 87317",
    )
    (home / "file.html").write_text("<p>Ginepro713 valore privato 4521.</p>")
    run(old, src, "docs", "add", "file.html", "--no-embed")
    run(old, src, "connect", "--client", "cursor", "--cells", "default,docs", "--yes")
    cfg = home / ".cursor/mcp.json"
    initial = cfg.read_bytes()
    args = json.loads(initial)["mcpServers"]["engramma"]["args"]
    assert "--agent-key" not in args
    before = hashes(src)
    plan = ["migrate-archive", src, "--backup", bak]
    apply = [*plan, "--apply-and-retire"]
    assert "Nothing written" in run(new, dst, *plan)
    assert not dst.exists() and not bak.exists() and before == hashes(src)
    assert "migrate-archive" in run(new, src, "grants", "list", ok=False)
    with sp.Popen(
        [*sandbox, old, *args],
        cwd=home,
        env=env,
        stdin=sp.PIPE,
        stdout=sp.PIPE,
        text=True,
    ) as p:

        def rpc(method, params, n):
            request = {"jsonrpc": "2.0", "method": method, "params": params}
            if n:
                request["id"] = n
            print(json.dumps(request), file=p.stdin, flush=True)
            if n:
                return json.loads(p.stdout.readline())

        rpc(
            "initialize",
            {
                "protocolVersion": "2025-03-26",
                "capabilities": {},
                "clientInfo": {"name": "offline", "version": "1"},
            },
            1,
        )
        rpc("notifications/initialized", {}, None)
        assert "87317" in str(
            rpc(
                "tools/call",
                {"name": "memory_search", "arguments": {"query": "Quarzo432"}},
                2,
            )
        )
        error = run(new, dst, *apply, ok=False)
        assert "closure uncertain" in error or "checkpointed" in error, error
        assert not dst.exists() and not bak.exists()
        p.stdin.close()
        p.wait(5)
    print("OK preview, incompatible opening, live session blocks migration")
    blob = next((src / "blobs").iterdir())
    data = blob.read_bytes()
    blob.chmod(0o600)
    blob.write_bytes(b"damaged")
    damaged = hashes(src)
    error = run(new, dst, *apply, ok=False)
    assert "damaged original" in error, error
    assert damaged == hashes(src) and not dst.exists() and not bak.exists()
    blob.write_bytes(data)
    before = hashes(src)
    for fault in ("kill", "backup", "destination"):
        partial, copy = home / f"partial-{fault}", home / f"copy-{fault}"
        with sp.Popen(
            [
                *sandbox,
                new,
                "--root",
                partial,
                "migrate-archive",
                src,
                "--backup",
                copy,
                "--apply-and-retire",
            ],
            cwd=home,
            env=env,
            stdout=sp.PIPE,
            stderr=sp.PIPE,
            text=True,
        ) as proc:
            deadline = time.monotonic() + 15
            while not (partial / ".migration-pending").exists():
                assert proc.poll() is None and time.monotonic() < deadline
                time.sleep(0.002)
            if fault == "kill":
                proc.kill()
            elif fault == "backup":
                (copy / "saved-device.key").write_bytes(b"damaged")
            else:
                (partial / "device.key").write_bytes(b"x" * 32)
            _, err = proc.communicate(timeout=10)
            assert proc.returncode != 0, err
            if fault != "kill":
                assert "verification failed" in err, err
        assert hashes(src) == before
        error = run(new, partial, "grants", "list", ok=False)
        assert "migration incomplete" in error, (fault, error)
    print(
        "OK interrupted before retirement, damaged backup and destination block retirement"
    )
    print(run(new, dst, *apply))
    assert cfg.read_bytes() == initial
    assert {
        Path(str(k).removeprefix("saved-")): v
        for k, v in hashes(bak).items()
        if str(k).startswith("saved-")
    } == before
    for root in (src, dst):
        assert "newer" in run(
            old, root, "mcp", "--actor", "cursor", "--cells", "default", ok=False
        )
        for extra in ([], ["--actor", "another"]):
            assert "newer" in run(
                old, root, "mcp", "--cells", "default", *extra, ok=False
            )
    assert "retired" in run(new, src, "grants", "list", ok=False)
    assert not (dst / ".agent-keys").exists()
    assert "87317" in run(new, dst, "search", "Quarzo432")
    with sqlite3.connect(src / "grants.db") as db:
        assert db.execute("SELECT value FROM meta WHERE key='retired'").fetchone() == (
            "1",
        )
        assert db.execute("SELECT COUNT(*) FROM acts WHERE kind='revoca'").fetchone()[0]
    run(new, home / "restored", "recover-archive", bak, "--apply")
    assert "87317" in run(new, home / "restored", "search", "Quarzo432")
    (bak / "saved-device.key").write_bytes(b"bad")
    assert "verification failed" in run(
        new, home / "bad", "recover-archive", bak, "--apply", ok=False
    )
    print(
        "OK damaged original, exact backup, retirement, both roots blocked, restore, damaged backup"
    )


assert len(sys.argv) > 2
for path in sys.argv[2:]:
    with tempfile.TemporaryDirectory(prefix="b16-") as tmp:
        home = Path(tmp).resolve()
        env = {
            "HOME": str(home),
            "PATH": "/usr/bin:/bin",
            "ENGRAMMA_NO_UPDATE_CHECK": "1",
        }
        test(Path(path).resolve(strict=True))
