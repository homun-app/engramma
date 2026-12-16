"""Measure server, dedicated Chrome tree and optional OCR worker together on macOS."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import psutil

src = Path(__file__).resolve().parent
sandbox = ["sandbox-exec", "-p", "(version 1)(allow default)(deny network*)"]


def rss(pid):
    process = psutil.Process(pid)
    return sum(
        p.memory_info().rss for p in [process, *process.children(recursive=True)]
    )


def measure(binary, batch, model):
    with tempfile.TemporaryDirectory(dir=Path.cwd().parent, prefix="lab.") as tmp:
        h = Path(tmp)
        env = dict(os.environ, HOME=tmp, ENGRAMMA_NO_UPDATE_CHECK="1")
        cmd = [binary, "--root", str(h / "root")]
        for args in [
            ["init"],
            ["docs", "add", "--no-embed", src / "misto.pdf"],
            ["search", "Larice", "--mode", "text"],
        ]:
            subprocess.run(
                [*sandbox, *cmd, *args], env=env, check=True, stdout=subprocess.DEVNULL
            )
        case = json.loads((batch / "cases.json").read_text())[0]
        (h / "cases.json").write_text(json.dumps([case]))
        log = h / "log"
        with log.open("w") as f:
            server = subprocess.Popen(cmd + ["serve"], env=env, stdout=f, stderr=f)
        children = [server]
        try:
            for _ in range(100):
                if "serve: http" in log.read_text():
                    break
                time.sleep(0.05)
            node = subprocess.Popen(["node", src / "viewer.cjs", log], env=env, cwd=h)
            children.append(node)
            peak = [0] * 4
            worker = None
            deadline = time.monotonic() + 70
            while node.poll() is None:
                if time.monotonic() > deadline:
                    raise TimeoutError()
                if (h / "ready").exists():
                    if model and worker is None:
                        worker = subprocess.Popen(
                            [
                                *sandbox,
                                sys.executable,
                                "-B",
                                src / "motori.py",
                                model,
                                str(time.time()),
                            ],
                            env=env,
                        )
                        children.append(worker)
                    if not model or worker.poll() is not None:
                        (h / "done").touch()
                try:
                    a = rss(server.pid)
                    b = sum(
                        p.memory_info().rss
                        for p in psutil.Process(node.pid).children(recursive=True)
                    )
                    c = rss(worker.pid) if worker and worker.poll() is None else 0
                    peak = list(map(max, peak, [a, b, c, a + b + c]))
                except psutil.NoSuchProcess:
                    pass
                time.sleep(0.02)
            assert node.returncode == 0 and (h / "done").exists()
            if model:
                assert worker.returncode == 0
            print(model or "base", [round(v / 2**20) for v in peak], flush=True)
        finally:
            for child in reversed(children):
                if child.poll() is None:
                    child.terminate()
                child.wait()


if __name__ == "__main__":
    os.environ.update(OCR_RUNTIME="1", OCR_HYBRID="1")
    from motori import MODELS

    for model in [None, *MODELS]:
        measure(Path(sys.argv[1]).resolve(), Path(sys.argv[2]), model)
