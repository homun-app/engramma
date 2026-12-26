"""Prova di due client MCP stdio sintetici e dell'app locale. Nessun servizio
esterno. Su macOS la rete e' negata (resta il loopback della prova dell'app);
gira anche su Linux e su Windows, senza quel divieto."""

import hashlib
import json
import os
import signal
import sqlite3
import stat
import subprocess as sp
import sys
import tempfile
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path

binary = Path(sys.argv[1]).resolve(strict=True)
windows = sys.platform == "win32"
cmd = [str(binary)]
if sys.platform == "darwin":
    cmd = ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)", *cmd]


@contextmanager
def archive():
    global home, env
    with tempfile.TemporaryDirectory(prefix="local-import-") as d:
        home = Path(d).resolve()
        env = {
            "HOME": str(home),
            "TMPDIR": str(home),
            "PATH": "/usr/bin:/bin",
            "ENGRAMMA_NO_UPDATE_CHECK": "1",
        }
        if windows:
            env = {
                "USERPROFILE": str(home),
                "TEMP": str(home),
                "TMP": str(home),
                "SYSTEMROOT": os.environ["SYSTEMROOT"],
                "PATH": os.environ["PATH"],
                "ENGRAMMA_NO_UPDATE_CHECK": "1",
            }
        cli("init")
        cli("cell", "create", "docs", "--documents")
        yield


def cli(*args, body=""):
    return sp.check_output(
        cmd + ["--root", str(home / "db"), *args],
        cwd=home,
        env=env,
        input=body,
        encoding="utf-8",
        timeout=60 if windows else 10,
    )


def leaks(text):
    """The path of the archive, plain or as JSON writes it."""
    return str(home) in text or json.dumps(str(home))[1:-1] in text


@contextmanager
def client(args):
    with tempfile.TemporaryFile("w+t", encoding="utf-8") as log, Client(args, log) as session:
        yield session


class Client:
    def __init__(self, args, log):
        self.log = log
        self.p = sp.Popen(
            cmd + args,
            env=env,
            cwd=home,
            stdin=-1,
            stdout=-1,
            stderr=self.log,
            encoding="utf-8",
        )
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
                    raise EOFError("stdio closed")
                assert "Segreto499" not in s and not leaks(s)
                r = json.loads(s)
                if r.get("id") == self.n:
                    return r.get("result", r)

    def call(self, name, **a):
        r = self.rpc("tools/call", {"name": "memory_" + name, "arguments": a})
        if r.get("isError"):
            return {"error": r["content"]}
        out = r.get("content", [{"text": r}])[0]["text"]
        return out

    def close(self):
        self.p.stdin.close()
        try:
            self.p.wait(30 if windows else 4)
        finally:
            if self.p.poll() is None:
                self.p.kill()
                self.p.wait()
            self.log.seek(0)
            log = self.log.read()
            assert not leaks(log)
            assert all(
                x not in log
                for x in [
                    "Segreto499",
                    "Larice",
                    "Consegne",
                    "marzo.pdf",
                    "copia.pdf",
                ]
            )

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def found(self, q):
        return bool(json.loads(self.call("search", query=q))["hits"])


def args(actor, cells):
    if not (home / "db/.agent-keys" / (actor + ".id")).exists():
        cli("grants", "tool", "add", actor)
        for cell in cells.split(","):
            cli("grants", "concede", "--tool", actor, "--on", cell, "--actions", "read")
    key = cli("agent-key", actor).strip()
    return [
        "--root",
        str(home / "db"),
        "mcp",
        "--actor",
        actor,
        "--agent-key",
        key,
        "--cells",
        cells,
    ]


pdf = Path("crates/engramma-docs/tests/ocr/misto.pdf").read_bytes()


def sha(data):
    return hashlib.sha256(data).hexdigest()


with binary.open("rb") as exe:
    digest = hashlib.sha256()
    for block in iter(lambda: exe.read(65536), b""):
        digest.update(block)
print("SHA256 binario e PDF", digest.hexdigest(), sha(pdf))
with archive():
    for cell in ["lavoro", "riservata", "fatture"]:
        cli("cell", "create", cell, *(["--documents"] if cell == "fatture" else []))
    for cell in ["default", "lavoro", "riservata"]:
        cli(
            "--cell",
            cell,
            "add",
            "--source",
            "user",
            "--confidence",
            "stated",
            "--no-embed",
            "-",
            body="Larice nota " + cell + (" Segreto499" if cell == "riservata" else ""),
        )
    folder = home / "Consegne"
    folder.mkdir()
    first = folder / "marzo.pdf"
    second = folder / "copia.pdf"
    first.write_bytes(pdf)
    second.write_bytes(pdf)
    reader = args("lettore", "default,lavoro,fatture,riservata")
    with client(reader) as b:
        cli("grants", "revoke", "--tool", "lettore", "--on", "riservata")
        assert "error" in b.call("search", cell="riservata", query="Larice")
    sender = args("mittente", "fatture") + ["--import-source", "consegne"]

    def send(a, path="marzo.pdf", request="r1", **extra):
        r = a.call(
            "import",
            cell="fatture",
            input={
                "kind": "local_file",
                "source_id": "consegne",
                "relative_path": path,
            },
            request_id=request,
            **extra,
        )
        assert not leaks(r if isinstance(r, str) else str(r))
        return r if isinstance(r, dict) else json.loads(r)

    def hits(b):
        result = b.call("search", query="Larice")
        assert "riservata" not in str(result) and "Consegne" not in str(result)
        return json.loads(result)["hits"]

    with client(reader) as b:
        assert {h["cell"] for h in hits(b)} == {"default", "lavoro"}
    with client(args("mittente", "fatture")):
        pass
    cli(
        "local-source",
        "allow",
        "consegne",
        "mittente",
        "fatture",
        str(folder),
        "--approve-indexing",
    )
    with client(sender) as a, client(reader) as b:
        assert "memory_import" not in [t["name"] for t in b.rpc("tools/list")["tools"]]
        assert "error" in send(a)
        cli(
            "grants",
            "concede",
            "--tool",
            "mittente",
            "--on",
            "fatture",
            "--actions",
            "write",
        )
        assert "error" in send(a)
        cli(
            "grants",
            "concede",
            "--tool",
            "mittente",
            "--on",
            "fatture",
            "--actions",
            "importpdf",
        )
        (folder / "link.pdf").symlink_to(first)
        if not windows:
            os.mkfifo(folder / "pipe.pdf")
        os.link(second, folder / "hard.pdf")
        for path in (
            "../marzo.pdf",
            str(first),
            "link.pdf",
            "hard.pdf",
            "pipe.pdf",
            ".env.pdf",
            "",
        ):
            assert "error" in send(a, path)
        (folder / "hard.pdf").unlink()
        assert "error" in send(a, actor="user")
        assert "error" in send(b)
        assert not a.found("Larice")
        receipt = send(a)
        print(receipt)
        assert receipt["status"] == "stored" and receipt["passages"] == 3, receipt
        assert send(a) == receipt
        assert "error" in send(a, "copia.pdf")
        assert send(a, request="r2")["status"] == "already_present"
        other = send(a, "copia.pdf", "r3")
        assert (
            other["status"] == "origin_added"
            and other["document_id"] == receipt["document_id"]
        )
        assert other["origin_id"] != receipt["origin_id"]
        first.unlink()
        second.unlink()
    with client(sender) as a, client(reader) as b:
        assert send(a) == receipt
        results = hits(b)
        assert len(results) == 3 and {h["cell"] for h in results} == {
            "default",
            "lavoro",
            "fatture",
        }
        h = next(h for h in results if h["cell"] == "fatture")
        print(h["citation"], h["cite"])
        assert h["cite"]["page"] == 1 and len(h["cite"]["bbox"]) == 4
        assert (
            h["note"]["confidence"] == "external"
            and h["note"]["source"] == "file:marzo.pdf"
        )
        assert h["cite"]["document_id"] == receipt["document_id"]
        key = h["note"]["id"]
        detail = b.call("get", id=key, cell="fatture")
        assert (
            "Larice" in detail
            and "Consegne" not in detail
            and "copia.pdf" not in detail
        )
        assert json.loads(detail)["cite"] == h["cite"]
        cli("local-source", "revoke", "consegne")
        assert "error" in send(a) and len(hits(b)) == 3
        first.write_bytes(pdf)
        assert "error" in send(a, request="after-revoke")
        first.unlink()
        cli("grants", "revoke", "--tool", "lettore", "--on", "fatture")
        assert "error" in b.call("get", id=key, cell="fatture")
        assert "error" in b.call("search", cell="fatture", query="Larice")
        assert len(hits(b)) == 2 and a.found("Larice")
    with client(sender) as a, client(reader) as b:
        assert "error" in send(a) and len(hits(b)) == 2 and a.found("Larice")
        assert "error" in b.call("get", id=key, cell="fatture")
    with sqlite3.connect(home / "db/cells/fatture.sqlite") as db:
        ops = db.execute(
            "SELECT kind,actor,count(*) FROM ops WHERE kind in ('put_note','confirm') GROUP BY kind,actor ORDER BY kind"
        ).fetchall()
        print(ops)
        assert ops == [
            ("confirm", "user@local-source", 4),
            ("put_note", "mcp:mittente", 4),
        ]
        assert db.execute("SELECT count(*) FROM notes").fetchone() == (4,)
        assert db.execute("SELECT count(*) FROM local_receipts").fetchone() == (3,)
    db.close()
    origins = json.loads(cli("local-source", "origins", "fatture"))
    assert len(origins) == 2 and {o["label"] for o in origins} == {
        "marzo.pdf",
        "copia.pdf",
    }
    assert all(o["actor"] == "mcp:mittente" for o in origins)
    assert [
        sha(f.read_bytes()) for f in (home / "db/blobs").iterdir() if f.is_file()
    ] == [sha(pdf)]
    for cell in ["default", "lavoro", "fatture", "riservata", "docs"]:
        print(cell, cli("--cell", cell, "verify").strip())

# Freeze only our synthetic sender while its private copy is incomplete.
# Windows has no signal that freezes a process.
for _ in range(0 if windows else 1):
  with archive():
      cli("cell", "create", "fatture", "--documents")
      folder = home / "Consegne"
      folder.mkdir()
      with client(args("mittente", "fatture")):
          pass
      cli(
          "grants",
          "concede",
          "--tool",
          "mittente",
          "--on",
          "fatture",
          "--actions",
          "importpdf",
      )
      cli(
          "local-source",
          "allow",
          "consegne",
          "mittente",
          "fatture",
          str(folder),
          "--approve-indexing",
      )
      large = folder / "marzo.pdf"
      large.write_bytes(pdf + b" " * (18 * 1024 * 1024))
      sender = args("mittente", "fatture") + ["--import-source", "consegne"]
      with client(sender) as a, ThreadPoolExecutor(1) as pool:
          future = pool.submit(send, a)
          start = time.monotonic()
          while not future.done() and time.monotonic() - start < 5:
              files = list((home / "db").glob(".tmp*"))
              if files and files[0].stat().st_size > 0:
                  a.p.send_signal(signal.SIGSTOP)
                  try:
                      time.sleep(0.02)
                      size = files[0].stat().st_size
                      assert 0 < size < large.stat().st_size, size
                      print("revoca durante copia", size)
                      cli("local-source", "revoke", "consegne")
                  finally:
                      a.p.send_signal(signal.SIGCONT)
                  break
          else:
              raise AssertionError("no snapshot")
          outcome = future.result(timeout=10)
          print(outcome)
          assert "access_denied" in str(outcome)
          assert not a.found("Larice")
      assert not list((home / "db/blobs").glob("*"))
      assert not list((home / "db").glob(".tmp*"))
      assert json.loads(cli("local-source", "origins", "fatture")) == []

# A receipt must not make an unavailable or forgotten original reappear.
with archive():
    cli("cell", "create", "fatture", "--documents")
    folder = home / "Consegne"
    folder.mkdir()
    with client(args("mittente", "fatture")):
        pass
    cli(
        "grants",
        "concede",
        "--tool",
        "mittente",
        "--on",
        "fatture",
        "--actions",
        "importpdf",
    )
    permission = [
        "local-source",
        "allow",
        "consegne",
        "mittente",
        "fatture",
        str(folder),
    ]
    refused = sp.run(
        # The owner must explicitly approve indexing.
        cmd + ["--root", str(home / "db"), *permission],
        cwd=home,
        env=env,
        capture_output=True,
        check=False,
    )
    assert (
        refused.returncode != 0
        and not (home / "db/local-source-consegne.json").exists()
    )
    cli(*permission, "--approve-indexing")
    sender = args("mittente", "fatture") + ["--import-source", "consegne"]
    (folder / "marzo.pdf").write_bytes(pdf)
    with client(sender) as a:
        receipt = send(a)
        (blob,) = (home / "db/blobs").iterdir()
        blob.chmod(stat.S_IWRITE | stat.S_IREAD)
        blob.unlink()
        assert "original_missing" in str(send(a))
        assert send(a, request="fresh")["status"] == "already_present"
        assert sha(blob.read_bytes()) == sha(pdf)
        cli("--cell", "fatture", "docs", "forget", receipt["document_id"], "--yes")
        assert "conflict" in str(send(a))
        assert not a.found("Larice")
        assert json.loads(cli("local-source", "origins", "fatture")) == []
        assert not blob.exists()
        print("oblio e ricevute", cli("--cell", "fatture", "verify").strip())

# A fresh request changes the current version. A retry of an old receipt
# must never change it, even when the file has been restored on disk.
with archive():
    cli("cell", "create", "fatture", "--documents")
    folder = home / "Consegne"
    folder.mkdir()
    sender = args("mittente", "fatture") + ["--import-source", "consegne"]
    cli("grants", "concede", "--tool", "mittente", "--on", "fatture", "--actions", "importpdf")
    cli("local-source", "allow", "consegne", "mittente", "fatture", str(folder), "--approve-indexing")
    path = folder / "marzo.pdf"
    path.write_bytes(pdf)
    with client(sender) as a:
        initial = send(a)
        path.write_bytes(pdf + b"\n% second version\n")
        changed = send(a, request="change")
        assert changed["document_id"] != initial["document_id"]
        assert send(a) == initial
    with client(sender) as a:
        path.write_bytes(pdf)
        assert send(a, request="restore")["document_id"] == initial["document_id"]
        assert send(a, request="same")["document_id"] == initial["document_id"]
        assert send(a, request="change") == changed
    with sqlite3.connect(home / "db/cells/fatture.sqlite") as db:
        events = db.execute(
            "SELECT o.document FROM local_versions v JOIN local_origins o "
            "ON o.id=v.origin ORDER BY seq"
        ).fetchall()
        assert events == [(r["document_id"],) for r in (initial, changed, initial)]
    db.close()
    with client(args("lettore", "fatture")) as reader:
        result = json.loads(reader.call("search", query="Larice"))["hits"]
        assert result[0]["cite"]["document_id"] == initial["document_id"]
        assert [h["saved_version"] for h in result] == ["latest", "historical"]
        detail = json.loads(reader.call("get", cell="fatture", id=result[1]["note"]["id"]))
        assert detail["saved_version"] == "historical"
        assert [h["linked_folders"] for h in result] == [1, 0]
        assert [h["origin_status"] for h in result] == ["linked", "retained"]
        assert detail["citation"] == result[1]["citation"]
        assert detail["origin_status"] == "retained" and detail["linked_folders"] == 0
        assert all(h["citation"].endswith("[" + h["cite"]["document_id"] + "]") for h in result)
    (folder / "copia.pdf").write_bytes(pdf + b"\n% second version\n")
    with client(sender) as a:
        assert send(a, "copia.pdf", "second-origin")["status"] == "origin_added"
    with client(args("lettore", "fatture")) as reader:
        result = json.loads(reader.call("search", query="Larice"))["hits"]
        assert [h["saved_version"] for h in result] == ["divergent", "divergent"]
        assert "Consegne" not in str(result) and "copia.pdf" not in str(result)
        assert len({h["citation"] for h in result}) == 2
        assert all(h["linked_folders"] == 1 for h in result)
        cli("local-source", "revoke", "consegne")
        retained = json.loads(reader.call("search", query="Larice"))["hits"]
        assert all(h["linked_folders"] == 0 and h["origin_status"] == "retained" for h in retained)
        assert {h["citation"] for h in retained} == {h["citation"] for h in result}
        cli("local-source", "allow", "consegne", "mittente", "fatture", str(folder), "--approve-indexing")
        for h in retained:
            data = json.loads(reader.call("get", cell="fatture", id=h["note"]["id"]))
            assert data["linked_folders"] == 0 and data["citation"] == h["citation"]
    print("A-B-A, ripetizioni e citazione", cli("--cell", "fatture", "verify").strip())

# Folder catalog on a live reader. Reusing the source label must not revive
# the saved folder id, even when the new folder has the same path.
with archive():
    sender = args("mittente", "docs")
    cli("grants", "concede", "--tool", "mittente", "--on", "docs", "--actions", "importpdf")

    def connect(source, files):
        directory = home / source
        directory.mkdir(exist_ok=True)
        cli("local-source", "allow", source, "mittente", "docs", str(directory), "--approve-indexing")
        with client(sender + ["--import-source", source]) as writer:
            for name, data in files:
                (directory / name).write_bytes(data)
                result = writer.call(
                    "import", cell="docs", request_id=source + "-" + name.replace(".", "-"),
                    input={"kind": "local_file", "source_id": source, "relative_path": name},
                )
                assert json.loads(result)["document_id"]

    connect("internaa", [("Comune.pdf", pdf), ("Alias.pdf", pdf), ("Solo.pdf", pdf + b"\n% extra\n")])
    connect("internab", [("Comune.pdf", pdf)])
    with client(args("lettore", "docs")) as reader:
        def browse(**params):
            result = reader.call("search", **params)
            assert "internaa" not in result and "internab" not in result
            return json.loads(result)

        def filtered(key):
            return browse(list_documents=True, cell="docs", folder_id=key)

        first = browse(list_folders=True, limit=1)
        assert first["total"] == 2 and first["next_offset"] == 1
        last = browse(list_folders=True, document_offset=first["next_offset"])
        assert last["next_offset"] is None and not last["origins_incomplete"]
        keys = {f["document_count"]: f["folder_id"] for f in first["folders"] + last["folders"]}
        a, b = keys[2], keys[1]
        assert filtered(a)["total"] == 2 and filtered(b)["total"] == 1
        shared = filtered(b)["documents"][0]
        assert shared in filtered(a)["documents"] and set(shared["folder_ids"]) == {a, b}
        assert shared["linked_folders"] == 2 and browse(list_documents=True)["total"] == 2
        def search(key, query="Larice"):
            return browse(query=query, cell="docs", folder_id=key)

        matches = search(b)
        assert matches["mode"] == "text" and matches["folder_status"] == "linked"
        passages = [h for h in matches["hits"] if h["kind"] == "passage"]
        assert passages and all(h["cite"]["document_id"] == shared["document_id"] for h in passages)
        assert search(b, "inesistentezz")["hits"] == []
        assert "error" in reader.call("search", query="Larice", folder_id=b)
        assert "error" in reader.call("search", query="Larice", cell="docs", folder_id=None)
        cli("local-source", "revoke", "internaa")
        assert filtered(a)["total"] == 0 and browse(list_folders=True)["total"] == 1
        assert search(a)["folder_status"] == "unavailable" and not search(a)["hits"]
        assert any(h.get("citation") == passages[0]["citation"] for h in search(b)["hits"])
        remaining = filtered(b)["documents"][0]
        assert remaining["folder_ids"] == [b] and remaining["linked_folders"] == 1
        assert remaining["citation"] == shared["citation"]
        cli("local-source", "revoke", "internab")
        assert filtered(b)["total"] == 0 and browse(list_folders=True)["total"] == 0
        assert not search(b)["hits"] and browse(query="Larice", cell="docs")["hits"]
        saved = browse(list_documents=True)["documents"]
        assert len(saved) == 2 and all(r["origin_status"] == "retained" for r in saved)
        connect("internaa", [("Nuovo.pdf", pdf)])
        assert filtered(a)["total"] == 0 and browse(list_folders=True)["total"] == 1
        cli("grants", "revoke", "--tool", "lettore", "--on", "docs")
        assert browse(list_folders=True)["total"] == 0
        assert "error" in reader.call("search", list_documents=True, cell="docs", folder_id=b)
        assert "error" in reader.call("search", query="Larice", cell="docs", folder_id=b)
    print("Catalogo per cartella, copia condivisa, scollegamento, nuovo collegamento e revoca OK")

def office_examples(folder):
    """Minimal OOXML packages for the isolated document readers."""
    import zipfile
    def package(name, entries):
        with zipfile.ZipFile(folder / name, "w") as archive:
            for path, data in entries.items():
                archive.writestr(path, data)

    ns = "http://schemas.openxmlformats.org"
    package("Lettera.docx", {
        "word/document.xml": f'<w:document xmlns:w="{ns}/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Girasole estivo</w:t></w:r></w:p></w:body></w:document>'
    })
    package("Piano.pptx", {
        "ppt/presentation.xml": f'<p:presentation xmlns:p="{ns}/presentationml/2006/main" xmlns:r="{ns}/officeDocument/2006/relationships"><p:sldIdLst><p:sldId id="256" r:id="rId1"/></p:sldIdLst></p:presentation>',
        "ppt/_rels/presentation.xml.rels": f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" Type="{ns}/officeDocument/2006/relationships/slide" Target="slides/slide1.xml"/></Relationships>',
        "ppt/slides/slide1.xml": f'<p:sld xmlns:p="{ns}/presentationml/2006/main" xmlns:a="{ns}/drawingml/2006/main"><p:cSld><p:spTree><p:sp><p:txBody><a:p><a:r><a:t>Rondine migratrice</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>',
    })
    package("Budget.xlsx", {
        "[Content_Types].xml": f'<Types xmlns="{ns}/package/2006/content-types"><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" Type="{ns}/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        "xl/workbook.xml": f'<workbook xmlns="{ns}/spreadsheetml/2006/main" xmlns:r="{ns}/officeDocument/2006/relationships"><sheets><sheet name="Orto" sheetId="1" r:id="rId1"/></sheets></workbook>',
        "xl/_rels/workbook.xml.rels": f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" Type="{ns}/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
        "xl/worksheets/sheet1.xml": f'<worksheet xmlns="{ns}/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Lavanda viola</t></is></c></row></sheetData></worksheet>',
    })


# The folder and the tool must both explicitly allow non-PDF imports.
with archive():
    folder = home / "Formati"
    folder.mkdir()
    office_examples(folder)
    (folder/"firma.pdf").write_bytes(pdf)
    sender = args("formati", "docs") + ["--import-source", "formati"]
    for name, body in [("Piano.md", "# Vela\nLibeccio"), ("Costi.csv", "nome;prezzo\nVela;12,50"), ("note.txt", "Brezza"), ("sito.html", "<html><body><p>Maestrale</p></body></html>"), ("altro.exe", "rifiutare")]:
        (folder / name).write_text(body, encoding="utf-8")

    def profile(mode):
        cli("grants", "profile", "consultation", "--tool", "formati", "--on", "docs", "--except", "docs=" + mode, "--apply")

    def upload(writer, name):
        return writer.call("import", cell="docs", request_id=name.replace(".", "-"),
                           input={"kind": "local_file", "source_id": "formati", "relative_path": name})

    allow = ["local-source", "allow", "formati", "formati", "docs", str(folder), "--approve-indexing"]
    profile("importdocs")
    cli(*allow)
    with client(sender) as writer:
        assert "error" in upload(writer, "Piano.md")
    cli("local-source", "revoke", "formati")
    cli(*allow, "--all-formats")
    profile("importpdf")
    with client(sender) as writer:
        assert "error" in upload(writer, "Piano.md")
        profile("importdocs")
        for name in ("Piano.md", "Costi.csv", "note.txt", "sito.html","Lettera.docx","Piano.pptx","Budget.xlsx","firma.pdf"):
            result = upload(writer, name)
            assert isinstance(result,str) and json.loads(result)["document_id"], (name,result)
            assert upload(writer, name) == result
        assert "error" in upload(writer, "altro.exe")
        for term in ("Libeccio", "Brezza", "Vela", "Maestrale", "Girasole", "Rondine", "Lavanda", "Larice"):
            assert writer.found(term), term
        profile("consultation")
        assert "error" in upload(writer, "Piano.md")
        assert writer.found("Libeccio")
    print("PASS importdocs, PDF-only source/profile, replay, revocation")


# What the source remembers is WHICH folder it is, not where it was.
with archive():
    folder = home / "Consegne"
    folder.mkdir()
    (folder / "marzo.pdf").write_bytes(pdf)
    sender = args("mittente", "docs") + ["--import-source", "consegne"]
    cli("grants", "concede", "--tool", "mittente", "--on", "docs", "--actions", "importpdf")
    cli("local-source", "allow", "consegne", "mittente", "docs", str(folder), "--approve-indexing")

    def take(writer, name="marzo.pdf", request="r1"):
        return str(writer.call(
            "import", cell="docs", request_id=request,
            input={"kind": "local_file", "source_id": "consegne", "relative_path": name},
        ))

    with client(sender) as writer:
        folder.rename(home / "Spostata")
        folder.mkdir()
        (folder / "marzo.pdf").write_bytes(pdf)
        assert "access_denied" in take(writer)
        (folder / "marzo.pdf").unlink()
        folder.rmdir()
        folder.symlink_to(home / "Spostata", target_is_directory=True)
        assert "access_denied" in take(writer)
        folder.rmdir() if windows else folder.unlink()
        if windows:
            sp.check_call(["cmd.exe", "/c", "mklink", "/J", str(folder), str(home / "Spostata")])
            assert "access_denied" in take(writer)
            folder.rmdir()
        (home / "Spostata").rename(folder)
        if windows:
            with open(folder / "marzo.pdf", "ab"):
                assert "busy" in take(writer)
        assert "stored" in take(writer)
    cli("local-source", "revoke", "consegne")
    cli("local-source", "allow", "consegne", "mittente", "docs", str(folder), "--approve-indexing", "--once", "aprile.pdf")
    (folder / "aprile.pdf").write_bytes(pdf + b"\n% april\n")
    with client(sender) as writer:
        assert "access_denied" in take(writer, request="other")
        receipt = take(writer, "aprile.pdf", "once")
        assert "stored" in receipt and take(writer, "aprile.pdf", "once") == receipt
        assert "access_denied" in take(writer, "aprile.pdf", "twice")
    print("PASS cartella scambiata, collegamento, uso singolo")


# The person's own folder, from the app: the list, one import, the link,
# what changed since, and the end of it.
with archive():
    folder = home / "Perché così"
    folder.mkdir()
    (folder / "marzo.pdf").write_bytes(pdf)
    (folder / "note.txt").write_text("Brezza", encoding="utf-8")
    (folder / "altro.exe").write_bytes(b"no")
    (folder / "dentro.pdf").mkdir()
    os.link(folder / "note.txt", home / "note-bis.txt")
    (folder / "libero.txt").write_text("Libeccio", encoding="utf-8")
    server = sp.Popen(
        [str(binary), "--root", str(home / "db"), "serve"],
        cwd=home, env=env, stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.DEVNULL, encoding="utf-8",
    )
    try:
        for line in server.stdout:
            if "/enter?token=" in line:
                entry = next(word for word in line.split() if "/enter?token=" in word)
                break
        else:
            raise AssertionError("no way in")
        base = entry.split("/enter")[0]

        class Stay(urllib.request.HTTPRedirectHandler):
            def redirect_request(self, *_):
                return None

        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), Stay)
        try:
            opener.open(entry, timeout=30)
            raise AssertionError("no session")
        except urllib.error.HTTPError as e:
            assert e.code == 303, e.code
            cookie = e.headers["Set-Cookie"].split(";")[0]

        def api(path, body=None, **headers):
            request = urllib.request.Request(
                base + "/api/v1" + path,
                None if body is None else json.dumps(body).encode(),
                {"Cookie": cookie, "Origin": base, "Content-Type": "application/json", **headers},
            )
            try:
                with opener.open(request, timeout=60) as answer:
                    return json.loads(answer.read())
            except urllib.error.HTTPError as e:
                return {"refused": e.code, "body": e.read().decode()}

        csrf = {"X-Engramma-CSRF": api("/session")["csrf"]}

        def do(action, **body):
            return api("/cells/docs/documents/folders", {"action": action, **body}, **csrf)

        typed = '"' + str(folder) + '"' if windows else str(folder)
        for wrong in (str(home / "db"), str(home), str(home / "manca"), "relativa", str(folder / "marzo.pdf")):
            assert do("preview", directory=wrong)["refused"] == 400, wrong
        seen = do("preview", directory=typed)
        assert seen["files"] == ["marzo.pdf"] and seen["skipped"] == 4, seen
        seen = do("preview", directory=typed, all_formats=True)
        assert seen["files"] == ["libero.txt", "marzo.pdf"], seen
        assert do("link", directory=typed, all_formats=True, preview="0" * 64)["refused"] == 400
        done = do("link", directory=typed, all_formats=True, preview=seen["preview"])
        assert done["stored"] == 2 and not done["errors"], done
        (link,) = api("/cells/docs/documents")["folders"]
        assert Path(link["directory"]).samefile(folder) and not link["directory"].startswith("\\\\?"), link
        (folder / "libero.txt").write_text("Libeccio forte", encoding="utf-8")
        (folder / "marzo.pdf").unlink()
        again = do("refresh", source=link["source"], preview=link["generation"])
        assert again["stored"] == 1 and again["missing"] == ["marzo.pdf"], again
        do("revoke", source=link["source"], preview=link["generation"])
        assert api("/cells/docs/documents")["folders"] == []
    finally:
        server.kill()
        server.wait()
        server.stdout.close()
    print("PASS cartella dall'app: elenco, collegamento, aggiornamento, scollegamento")
print("local import: ok")
