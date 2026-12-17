"""Re-run the hybrid on frozen raster inputs and compare both layout implementations."""

import json
import subprocess
import sys
import time
from pathlib import Path

import motori


def replay(batch, binary):
    home = Path.home()
    assert home.name.startswith("lab.") and not any(home.iterdir())
    (home / "cases.json").write_bytes((batch / "cases.json").read_bytes())
    trace = []

    def capture(lines, rotation):
        trace.append(json.dumps([lines, rotation]))
        return structure_python(lines, rotation)

    structure_python = motori.structure
    motori.structure = capture
    model = "tract_mix"
    sys.argv = [model, model, str(time.time())]
    motori.worker(model)
    result = subprocess.check_output([binary], input="\n".join(trace), text=True)
    reference = (batch / (model + ".jsonl")).read_text().splitlines()
    for expected, actual in zip(reference, result.splitlines(), strict=True):
        assert json.loads(expected)["drafts"] == json.loads(actual), (expected, actual)
    print(len(trace), "identical layouts including warmup")


if __name__ == "__main__":
    replay(Path(sys.argv[1]), sys.argv[2])
