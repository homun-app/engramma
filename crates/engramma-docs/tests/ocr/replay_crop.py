"""Replay Latin recognition on stored DB outputs. Timing excludes detection."""

import json
from collections import Counter
from pathlib import Path
from types import SimpleNamespace

import cv2
import numpy as np

from motori import worker
from ritagli import crop, resize
from shared import DBPostProcess, TextDetector, get_rotate_crop_image, rust_backend


class RectangleDB(DBPostProcess):
    """Expand the minimum rectangle directly, skipping polygon offset quantization."""

    def unclip(self, box):
        u, v = box[1] - box[0], box[3] - box[0]
        w, h = np.linalg.norm(u), np.linalg.norm(v)
        margin = self.unclip_ratio * w * h / (2 * (w + h))
        a, b = margin * u / w, margin * v / h
        return (
            (box + np.array([-a - b, a - b, a + b, b - a]))
            .astype(np.float32)
            .reshape(-1, 1, 2)
        )


def compare(stats, a, b, stage):
    stats[stage] += 1
    if a.shape != b.shape:
        stats[stage + "_shape"] += 1
        return
    delta = cv2.absdiff(a, b).max(axis=2)
    stats[stage + "_different"] += int(delta.any())
    stats[stage + "_changed"] += int(np.count_nonzero(delta))
    stats[stage + "_pixels"] += delta.size
    stats[stage + "_sum"] += int(delta.sum())
    stats[stage + "_max"] = max(stats[stage + "_max"], int(delta.max()))


def replay(mode):
    run = rust_backend(False)
    folder = Path.home()
    cases = json.loads((folder / "cases.json").read_text())
    indices = iter([0, *range(len(cases))])
    db = RectangleDB(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)
    stats = Counter()
    cold = True

    def read(path):
        nonlocal cold
        i = next(indices)
        assert path == cases[i][2]
        image = cv2.imread(path)
        with np.load(folder / "frozen" / f"{i}.npz") as data:
            boxes = data["boxes"]
            if mode == "db":
                alt, _ = db(data["pred"][None, None], image.shape[:2])
                alt = TextDetector.sorted_boxes(alt)
                if not cold:
                    stats["changed_pages"] += int(not np.array_equal(boxes, alt))
                    stats["count_changes"] += int(len(boxes) != len(alt))
                boxes = alt
        out = SimpleNamespace(boxes=[], txts=[], scores=[])
        for box in boxes:
            img = crop(image, box, mode)
            arr = resize(img, box, mode)
            if not cold and mode != "db":
                ref = (
                    get_rotate_crop_image(image, box.copy())
                    if mode == "crop"
                    else crop(image, box)
                )
                compare(stats, ref, img, "warp")
                compare(stats, resize(ref, box, "crop"), arr, "input")
            text, score = run(arr, max(320, arr.shape[1]))
            if score >= 0.5 and text.strip():
                out.boxes.append(box)
                out.txts.append(text)
                out.scores.append(score)
        cold = False
        return out

    worker("frozen_" + mode, read)
    print(mode, dict(stats), flush=True)


if __name__ == "__main__":
    cv2.setNumThreads(1)
    for mode in ("crop", "float", "nearest", "linear", "white", "resize", "db"):
        replay(mode)
