"""Freeze detector outputs before varying the sampler. Run in a fresh batch."""

import json
from pathlib import Path

import cv2
import numpy as np

from shared import DBPostProcess, DetPreProcess, TextDetector, rust_backend

if __name__ == "__main__":
    cv2.setNumThreads(1)
    home = Path.home()
    assert home.name.startswith("lab.")
    folder = home / "frozen"
    folder.mkdir()
    detect = rust_backend(False)
    resize = DetPreProcess(960, "max").resize
    polygons = DBPostProcess(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)
    for i, (_, _, path, *_) in enumerate(json.loads((home / "cases.json").read_text())):
        img = cv2.imread(path)
        pred = detect(resize(img))
        boxes, _ = polygons(pred, img.shape[:2])
        np.savez_compressed(
            folder / str(i),
            pred=pred[0, 0],
            boxes=np.asarray(TextDetector.sorted_boxes(boxes), np.float32),
        )
