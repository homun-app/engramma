"""Run RTen separately on identical tensors. Executed from the models folder."""

import subprocess
import sys
from pathlib import Path

import numpy as np
from motori import worker


def main(binary):
    folder = Path.home() / "tensors"
    folder.mkdir()
    paths = []

    def dump(x, logits, boxes):
        path = folder / f"{len(paths):02}"
        paths.append(path)
        with path.open("wb") as f:
            np.float32(x.shape[-2:]).tofile(f)
            x.tofile(f)
        return logits, boxes

    worker("tatr", audit=dump)
    subprocess.run([binary, *paths], check=True)
    original = folder.parent / "tatr.jsonl"
    original.rename(folder / "ort.jsonl")
    queue = iter(paths)

    def decode(tensor, a, b):
        p = next(queue)
        assert np.array_equal(np.fromfile(p, dtype="f")[2:], tensor.ravel())
        x, y = [
            np.fromfile(str(p) + "." + str(i), dtype="f").reshape(r.shape)
            for i, r in enumerate([a, b])
        ]

        def above(z):
            v = np.exp(z - z.max(axis=-1, keepdims=True))
            return (v / v.sum(axis=-1, keepdims=True))[:, :, 1:6] > 0.5

        print(
            p.name,
            np.abs(x - a).max(),
            np.abs(y - b).max(),
            np.count_nonzero(above(x) != above(a)),
            np.abs(y - b)[above(a).any(axis=-1)].max(initial=0),
        )

        return x, y

    worker("tatr", audit=decode)
    import json

    for i, (ort, rust) in enumerate(
        zip(
            (folder / "ort.jsonl").read_text().splitlines(),
            original.read_text().splitlines(),
            strict=True,
        )
    ):
        aa, bb = json.loads(ort), json.loads(rust)
        if ([t for t, _ in aa["drafts"]], aa.get("spans"), aa.get("heads")) != (
            [t for t, _ in bb["drafts"]],
            bb.get("spans"),
            bb.get("heads"),
        ):
            print("changed", i)


if __name__ == "__main__":
    main(sys.argv[1])
