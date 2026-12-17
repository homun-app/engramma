"""Generate fixed, nonblank graph inputs and ORT references for tract.rs."""

import sys
from pathlib import Path

import cv2
import numpy as np
import onnxruntime as ort

img = cv2.imread(sys.argv[1])
opts = ort.SessionOptions()
opts.intra_op_num_threads = 1
for path in sorted(Path().glob("PP-OCRv6_*.onnx")):
    det = "_det_" in path.name
    crop = (
        cv2.resize(img, (960, 640))
        if det
        else cv2.resize(img[130:200, 90:625], (320, 48))
    )
    x = np.ascontiguousarray(
        (crop.astype(np.float32) / 127.5 - 1).transpose(2, 0, 1)[None]
    )
    x.tofile("det.bin" if det else "rec.bin")
    session = ort.InferenceSession(str(path), opts, providers=["CPUExecutionProvider"])
    session.run(None, {"x": x})[0].tofile(str(path) + ".bin")
