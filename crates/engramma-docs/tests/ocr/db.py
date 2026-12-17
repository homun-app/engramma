"""One map interface for offline replay and full CPU inference."""

import ctypes as c
import json
from pathlib import Path
from types import SimpleNamespace

import cv2
import numpy as np

from ritagli import crop, resize
from shared import DetPreProcess, TextDetector, rust_backend

lib = c.CDLL("./db.dylib")
lib.detect_db.argtypes = [c.c_void_p] + [c.c_size_t] * 4 + [c.c_uint, c.c_void_p]
lib.detect_db.restype = c.c_ssize_t
lib.group_rows.argtypes = [c.c_void_p, c.c_size_t, c.c_bool, c.c_void_p]
lib.group_rows.restype = c.c_bool


def detect(pred, size, mode):
    pred = np.ascontiguousarray(pred, np.float32)
    h, w = pred.shape
    boxes = np.empty((1000, 4, 2), np.float64)
    code = {"tract_pca": 1, "tract_trunc": 2}.get(mode, 0)
    n = lib.detect_db(pred.ctypes.data, w, h, *size[::-1], code, boxes.ctypes.data)
    if n < 0:
        raise ValueError((pred.shape, size))
    return boxes[:n].astype(np.float32)


def engine(model, frozen=False):
    cv2.setNumThreads(1)
    run = rust_backend(False)
    scale = DetPreProcess(960, "max").resize
    if model == "tract_direct":
        from replay_crop import RectangleDB
        db = RectangleDB(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)
    if frozen:
        folder = Path.home()
        paths = [r[2] for r in json.loads((folder / "cases.json").read_text())]
        indices = iter([0, *range(len(paths))])

    def read(path):
        image = cv2.imread(path)
        if frozen:
            i = next(indices)
            assert path == paths[i]
            with np.load(folder / "frozen" / f"{i}.npz") as data:
                pred = data["pred"]
        else:
            pred = run(scale(image))[0, 0]
        if model == "tract_direct":
            boxes = TextDetector.sorted_boxes(db(pred[None, None], image.shape[:2])[0])
        else:
            boxes = detect(pred, image.shape[:2], model)
        out = SimpleNamespace(boxes=[], txts=[], scores=[])
        for box in boxes:
            arr = resize(crop(image, box), box, "crop")
            text, score = run(arr, max(320, arr.shape[1]))
            if score >= 0.5 and text.strip():
                out.boxes.append(box)
                out.txts.append(text)
                out.scores.append(score)
        if model != "tract_direct" and out.boxes:
            q = np.ascontiguousarray(out.boxes, np.float64)
            groups = np.empty(len(q), np.uintp)
            if not lib.group_rows(q.ctypes.data, len(q), model == "tract_rows", groups.ctypes.data):
                raise ValueError(q.shape)
            out.groups = groups.tolist()
        return out

    return read


if __name__ == "__main__":
    import sys
    from motori import MODELS, worker

    assert Path.home().name.startswith("lab.") and sys.argv[1] in MODELS
    worker(sys.argv[1], engine(sys.argv[1], frozen=True))
