"""Fresh worker, same invoice three times. Run from target/motori after the main lab."""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import psutil

os.environ["OCR_RUNTIME"] = "1"
from motori import MODELS


def repeat(folder):
    case = json.loads((folder / "cases.json").read_text())[0]
    assert Path(case[0]).name == "scansione.pdf"
    for order in [MODELS, MODELS[::-1], MODELS[3:] + MODELS[:3]]:
        for model in order:
            spans = os.getenv("OCR_SPANS") == "1"
            for attempt in range(20 if spans else 6):
                if spans:
                    for _ in range(3):
                        if psutil.cpu_percent(0.5) < 46:
                            break
                with tempfile.TemporaryDirectory(dir=folder.parent, prefix="lab.") as tmp:
                    home = Path(tmp)
                    (home / "cases.json").write_text(json.dumps([case, case]))
                    env = dict(os.environ, HOME=tmp, PYTHONDONTWRITEBYTECODE="1")
                    for key in [
                        "RAYON_NUM_THREADS",
                        "OMP_THREAD_LIMIT",
                        "OMP_NUM_THREADS",
                        "OPENBLAS_NUM_THREADS",
                        "VECLIB_MAXIMUM_THREADS",
                    ]:
                        env[key] = "1"
                    psutil.cpu_percent()
                    subprocess.run(
                        [
                            "sandbox-exec",
                            "-p",
                            "(version 1)(allow default)(deny network*)",
                            sys.executable,
                            Path(__file__).with_name("motori.py"),
                            model,
                            str(time.time()),
                        ],
                        env=env,
                        check=True,
                    )
                    load = psutil.cpu_percent()
                    first, second, third = map(
                        json.loads, (home / (model + ".jsonl")).read_text().splitlines()
                    )
                    assert first["drafts"] == second["drafts"] == third["drafts"]
                    print(
                        model,
                        round(first["startup"] * 1000),
                        second["ms"],
                        third["ms"],
                        round(third["cpu"], 3),
                        round(third["rss"]),
                        load,
                        flush=True,
                    )
                    if load <= 50:
                        break
                    time.sleep(1)
                # Print all trials, including any above the utilization target.
            else:
                raise RuntimeError(f"No controlled trial for {model}")


if __name__ == "__main__":
    repeat(Path(sys.argv[1]))
