"""macOS lab. Measure native CLI steps without OCR or embeddings."""

import json
import os
import resource
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import psutil

from viewer import sandbox, src


def probe(binary):
    with tempfile.TemporaryDirectory(dir=Path.cwd().parent, prefix="lab.") as tmp:
        home = Path(tmp)
        env = dict(os.environ, HOME=tmp, ENGRAMMA_NO_UPDATE_CHECK="1")
        cmd = [*sandbox, binary, "--root", str(home / "root"), "--json"]

        def step(name, *args):
            before = resource.getrusage(-1)
            start = time.monotonic()
            peak = 0
            log = home / "response"
            with log.open("wb") as stream:
                proc = subprocess.Popen([*cmd, *args], env=env, stdout=stream)
                while proc.poll() is None:
                    try:
                        root = psutil.Process(proc.pid)
                        peak = max(
                            peak,
                            sum(
                                p.memory_info().rss
                                for p in [root, *root.children(recursive=True)]
                            ),
                        )
                    except psutil.NoSuchProcess:
                        pass
                    time.sleep(0.005)
            assert proc.returncode == 0
            after = resource.getrusage(-1)
            cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
            disk = sum(
                f.stat().st_size for f in (home / "root").rglob("*") if f.is_file()
            )
            print(
                name,
                round((time.monotonic() - start) * 1000),
                round(cpu, 3),
                round(peak / 2**20),
                disk,
                flush=True,
            )
            return json.loads(log.read_bytes())

        step("init", "init")
        step("import", "docs", "add", "--no-embed", src / "misto.pdf")
        for _ in range(2):
            assert step("search", "search", "Larice", "--mode", "text")["hits"]


if __name__ == "__main__":
    for _ in range(3):
        probe(sys.argv[1])
