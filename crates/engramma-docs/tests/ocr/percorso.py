"""One invoice, cold processes. Sample simultaneous RSS of the whole CLI pipeline."""

import json
import os
import resource
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from genera import base
from motori import MODELS, worker


def pipeline(model, binary, seed):
    home = Path.home()
    assert home.name.startswith("lab.") and not any(home.iterdir())

    def cli(*args):
        return json.loads(
            subprocess.check_output([binary, "--root", home / "root", "--json", *args])
        )

    src = base / "scansione.pdf"
    cli("init")
    cli("docs", "add", "--no-embed", src)
    subprocess.check_call(
        ["pdftoppm", "-singlefile", "-scale-to", "2100", "-png", src, home / "page"]
    )
    (home / "cases.json").write_text(
        json.dumps([[str(src), 1, str(home / "page.png"), 0]])
    )
    worker(model)
    os.chdir(home)
    name = "TSV-" + model + ".pdf"
    Path(name).write_bytes(src.read_bytes() + b"% test\n")
    drafts = json.loads(Path(model + ".jsonl").read_text().splitlines()[0])["drafts"]
    Path("drafts.json").write_text(json.dumps({name: {1: drafts}}))
    assert b"1 passed" in subprocess.check_output(
        [seed, "--ignored", "--exact", "docs::ingest::seed_ocr_lab"]
    )
    target = next(
        d["id"] for d in cli("docs", "list")["documents"] if d["title"] == name
    )
    assert any(
        h.get("cite") and h["cite"]["document_id"] == target and h["cite"]["page"] == 1
        for h in cli("search", "Quaderno", "--mode", "text")["hits"]
    )


def measure(binary, seed):
    import psutil

    limit = int(os.environ.get("OCR_MAX_MIB", "0"))
    for model in MODELS:
        with tempfile.TemporaryDirectory(dir=Path.cwd().parent, prefix="lab.") as tmp:
            start = time.monotonic()
            before = resource.getrusage(-1)
            proc = subprocess.Popen(
                [
                    "sandbox-exec",
                    "-p",
                    "(version 1)(allow default)(deny network*)",
                    sys.executable,
                    __file__,
                    model,
                    str(time.time()),
                    binary,
                    seed,
                ],
                start_new_session=True,
                env=dict(os.environ, HOME=tmp, ENGRAMMA_NO_UPDATE_CHECK="1"),
            )
            parent = psutil.Process(proc.pid)
            peak = 0
            while proc.poll() is None:
                try:
                    peak = max(
                        peak,
                        sum(
                            p.memory_info().rss
                            for p in [parent, *parent.children(recursive=True)]
                        ),
                    )
                except psutil.NoSuchProcess:
                    pass
                if limit and peak > limit * 2**20:
                    os.killpg(proc.pid, 9)
                    proc.wait()
                    print(model, "budget exceeded", round(peak / 2**20), flush=True)
                    break
                time.sleep(0.01)
            if limit and peak > limit * 2**20:
                continue
            assert proc.returncode == 0
            after = resource.getrusage(-1)
            print(
                model,
                round(time.monotonic() - start, 2),
                round(
                    after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime,
                    2,
                ),
                round(peak / 2**20),
                flush=True,
            )


if __name__ == "__main__":
    if len(sys.argv) == 3:
        measure(*sys.argv[1:])
    else:
        pipeline(sys.argv[1], *sys.argv[3:])
