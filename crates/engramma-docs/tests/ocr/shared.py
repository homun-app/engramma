"""Common crop geometry for tract and ORT, one region per inference."""

import ctypes as c
from types import SimpleNamespace

import cv2
import numpy as np
from rapidocr.ch_ppocr_det.main import TextDetector
from rapidocr.ch_ppocr_det.utils import DBPostProcess, DetPreProcess
from rapidocr.ch_ppocr_rec.utils import CTCLabelDecode
from rapidocr.main import get_rotate_crop_image


def rust_backend(tiny):
    infer = c.CDLL("./runtime.dylib").infer
    infer.argtypes = [c.c_size_t] * 4 + [c.c_void_p] * 2 + [c.c_size_t]
    infer.restype = c.c_ssize_t

    def run(img, pad=None):
        img = np.ascontiguousarray(img, dtype=np.uint8)
        h, w, channels = img.shape
        assert channels == 3
        out = np.empty(4096 if pad else h * w, dtype=np.float32)
        n = infer(
            2 * int(tiny) + int(bool(pad)),
            h,
            w,
            pad or w,
            img.ctypes.data,
            out.ctypes.data,
            out.size,
        )
        if n < 0:
            raise RuntimeError(f"tract failed on {img.shape} width {pad}")
        if pad:
            return out[1:].tobytes()[:n].decode(), float(out[0])
        return out.reshape(1, 1, h, w)

    return run


def ort_backend(tiny):
    import onnxruntime as ort

    opts = ort.SessionOptions()
    opts.inter_op_num_threads = opts.intra_op_num_threads = 1
    det, rec = [
        ort.InferenceSession(path, opts, providers=["CPUExecutionProvider"])
        for path in (
            ["PP-OCRv6_det_tiny.onnx", "PP-OCRv6_rec_tiny.onnx"]
            if tiny
            else ["ch_PP-OCRv5_det_mobile.onnx", "latin_PP-OCRv5_rec_mobile.onnx"]
        )
    ]
    decode = CTCLabelDecode(
        rec.get_modelmeta().custom_metadata_map["character"].splitlines()
    )

    def run(img, pad=None):
        session = rec if pad else det
        arr = img.transpose(2, 0, 1).astype(np.float32)
        arr = ((arr / 255 if pad else arr * (1 / 255.0)) - 0.5) * 2
        if pad:
            arr = np.pad(arr, ((0, 0), (0, 0), (0, pad - img.shape[1])))
        output = session.run(None, {session.get_inputs()[0].name: arr[None]})[0]
        return decode(output)[0][0] if pad else output

    return run


def engine(model):
    cv2.setNumThreads(1)
    run = (rust_backend if model.startswith("tract") else ort_backend)(
        model.endswith("tiny")
    )
    detect = (
        rust_backend(True) if model in ("tract_mix", "tract_crop_tiny_det") else run
    )
    resize = DetPreProcess(960, "max").resize
    polygons = DBPostProcess(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)

    rust = model in ("tract_crop", "tract_retry", "tract_crop_tiny_det")
    if rust:
        from ritagli import crop as warp

    def read(path):
        image = cv2.imread(path)
        boxes, _ = polygons(detect(resize(image)), image.shape[:2])
        result = SimpleNamespace(boxes=[], txts=[], scores=[])
        for box in TextDetector.sorted_boxes(boxes):
            crop = (
                warp(image, box) if rust else get_rotate_crop_image(image, box.copy())
            )
            h, w = crop.shape[:2]
            width = (48 * w + h - 1) // h
            text, score = run(cv2.resize(crop, (width, 48)), max(320, width))
            if score >= 0.5 and text.strip():
                result.boxes.append(box)
                result.txts.append(text)
                result.scores.append(score)
        return result

    return read
