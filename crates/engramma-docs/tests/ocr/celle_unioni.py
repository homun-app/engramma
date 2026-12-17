"""Cell IoU on the exploratory ideal crops, using known Unioni print geometry."""

import json
import sys
from pathlib import Path
from statistics import mean

import cv2
import numpy as np
from confronto import iou
from pagine_regioni import CHECK
from topologia import score


def expected(kind, rows, y):
    width = 1200 // len(rows[0])
    bottom = y + 127 * len(rows)
    src = np.float32([[95, y], [1295, y], [1295, bottom], [95, bottom]])
    dst = src + np.float32([[50, 70], [-18, -20], [-75, 49], [35, -26]])
    transform = cv2.getPerspectiveTransform(src, dst)
    for i, row in enumerate(rows):
        for j, v in enumerate(row):
            if v in ("*", "^"):
                continue
            l, t = 95 + width * j, y + 127 * i
            r = l + width * (1 + (row[j + 1 : j + 2] == ["*"]))
            b = t + 127 * (1 + (i + 1 < len(rows) and rows[i + 1][j] == "^"))
            points = np.float32([[l, t], [r, t], [r, b], [l, b]])
            if kind == "tilt":
                points = cv2.perspectiveTransform(points[None], transform)[0]
            yield (
                np.r_[points.min(0), points.max(0)] / [1500, 2100, 1500, 2100]
            ).tolist()


def measure(batch):
    refs = json.loads((batch / "refs.json").read_text())[-len(CHECK) :]
    reads = (batch / "lab.roi" / "sla.jsonl").read_text().splitlines()[1:]
    values = []
    for page, labels, read in zip(CHECK, refs, map(json.loads, reads), strict=True):
        for (kind, _), ref, y in zip(page, labels, [520, 1340]):
            if not ref["rows"]:
                continue
            grid = next(g for g in read["grids"] if g["region"] == ref["box"])
            assert score(ref, grid)["structure"]
            values.extend(
                iou(a, b)
                for a, b in zip(
                    expected(kind, ref["rows"], y), grid["cellBoxes"], strict=True
                )
            )
    print(len(values), mean(values), min(values), sum(v >= 0.5 for v in values))


if __name__ == "__main__":
    measure(Path(sys.argv[1]))
