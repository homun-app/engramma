"""Replay only the detector on identical inputs with the existing RTen probe."""

import json
from pathlib import Path
import subprocess
import sys

import cv2
import numpy as np
from separatori import transformer


def run(binary, batch):
    home = Path.home()
    assert home.name.startswith("lab.")
    (home / "structure.onnx").symlink_to(Path("detection.onnx").resolve())
    tensors = []

    def save(x, logits, boxes):
        path = home / str(len(tensors))
        with path.open("wb") as stream:
            np.float32(x.shape[-2:]).tofile(stream)
            x.tofile(stream)
        tensors.append(path)
        return logits, boxes

    images = [c[2] for c in json.loads((batch / "cases.json").read_text())]
    ort = transformer(save, detect=True)
    expected = [ort(cv2.imread(p, 0)) for p in images]
    subprocess.run([binary, *tensors], cwd=home, check=True)
    queue = iter(tensors)

    def replay(x, logits, boxes):
        path = next(queue)
        assert np.array_equal(np.fromfile(path, dtype="f")[2:], x.ravel())
        return [
            np.fromfile(str(path) + "." + str(i), dtype="f").reshape(a.shape)
            for i, a in enumerate((logits, boxes))
        ]

    rust = transformer(replay, detect=True)
    actual = [rust(cv2.imread(p, 0)) for p in images]
    for i, (a, b) in enumerate(zip(expected, actual, strict=True)):
        print(
            i,
            len(a),
            len(b),
            np.abs(np.array(a) - b).max(initial=0) if len(a) == len(b) else "changed",
        )
    (home / "boxes.json").write_text(json.dumps([expected, actual]))


if __name__ == "__main__":
    run(sys.argv[1], Path(sys.argv[2]))
