"""Compare DB expansion on saved maps, in original oriented pixel coordinates."""

import json
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

from replay_crop import RectangleDB


def overlap(a, b):
    area, _ = cv2.intersectConvexConvex(a, b)
    return area / (cv2.contourArea(a) + cv2.contourArea(b) - area)


def check():
    cv2.setNumThreads(1)
    folder = Path.home()
    cases = json.loads((folder / "cases.json").read_text())
    db = RectangleDB(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)
    stats = []
    for i, (_, _, path, *_) in enumerate(cases):
        with Image.open(path) as img:
            size = img.height, img.width
        with np.load(folder / "frozen" / f"{i}.npz") as data:
            boxes = data["boxes"]
            alt, _ = db(data["pred"][None, None], size)
        # Reject ambiguous matching rather than using text or reference labels.
        assert len(alt) == len(boxes)
        used = set()
        for box in boxes:
            score, j = max((overlap(box, b), j) for j, b in enumerate(alt))
            assert score > 0 and j not in used
            used.add(j)
            stats.append((i, score, np.linalg.norm(box - alt[j], axis=1).max()))
    for split in (stats, [r for r in stats if r[0] >= len(cases) - 12]):
        _, scores, shifts = np.array(split).T
        print(
            len(scores),
            "same",
            sum(shifts == 0),
            "IoU mean/min",
            scores.mean(),
            scores.min(),
            "worst corner px p50/p95/max",
            np.percentile(shifts, [50, 95, 100]),
        )


if __name__ == "__main__":
    check()
