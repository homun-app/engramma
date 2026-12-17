"""One-to-one matches by descending polygon IoU. Include missing regions."""

import json
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

from db import detect
from geometry import overlap
from replay_crop import RectangleDB


def matches(ref, boxes):
    pairs = sorted(((overlap(a, b), i, j) for i, a in enumerate(ref)
                    for j, b in enumerate(boxes)), reverse=True)
    left, right = set(), set()
    for score, i, j in pairs:
        if score >= 0.5 and i not in left and j not in right:
            left.add(i)
            right.add(j)
            yield score, np.linalg.norm(ref[i] - boxes[j], axis=1).max()


def audit(folder):
    db = RectangleDB(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)
    cases = json.loads((folder / "cases.json").read_text())
    for indices in (range(218), range(218, len(cases))):
        models = {k: [] for k in ("tract_db", "tract_trunc", "tract_pca")}
        counts = dict.fromkeys(models, 0)
        total = 0
        for i in indices:
            with np.load(folder / "frozen" / f"{i}.npz") as data:
                pred = data["pred"]
            with Image.open(cases[i][2]) as image:
                size = image.height, image.width
            ref, _ = db(pred[None, None], size)
            total += len(ref)
            for mode, rows in models.items():
                boxes = detect(pred, size, mode)
                counts[mode] += len(boxes)
                rows.extend(matches(ref, boxes))
        for mode, rows in models.items():
            scores, shifts = np.array(rows).T
            print(mode, total, counts[mode], len(rows), int(sum(shifts == 0)),
                  scores.mean(), scores.min(), np.percentile(shifts, [50, 95, 100]))


if __name__ == "__main__":
    cv2.setNumThreads(1)
    audit(Path.home())
