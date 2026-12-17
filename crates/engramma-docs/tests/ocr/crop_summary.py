"""Attach sampler comparisons to the static lab preview. No document data."""

import ast
import json
import sys
from pathlib import Path

from confronto import numbers


def compare(batch):
    def reads(model):
        rows = (batch / f"{model}.jsonl").read_text().splitlines()
        return [json.loads(row) for row in rows[1:]]

    base = reads("tract_crop")
    result = []
    for line in (batch / "pixels.log").read_text().splitlines():
        mode, values = line.split(" ", 1)
        stats = ast.literal_eval(values)
        variant = reads("frozen_" + mode)
        if mode == "crop":
            assert all(
                a[k] == b[k]
                for a, b in zip(base, variant, strict=True)
                for k in ("raw", "action", "drafts")
            )
        ref = reads("tract_latin") if mode == "crop" else base
        pairs = list(zip(ref, variant, strict=True))
        result.append(
            dict(
                mode=mode,
                **stats,
                text=sum(a["raw"] != b["raw"] for a, b in pairs),
                numeric=sum(numbers(a["raw"]) != numbers(b["raw"]) for a, b in pairs),
                passages=sum(a["drafts"] != b["drafts"] for a, b in pairs),
            )
        )
    return result


if __name__ == "__main__":
    batch, app = map(Path, sys.argv[1:])
    path = app / "results.json"
    data = json.loads(path.read_text())
    data["sampling"] = compare(batch)
    path.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")))
