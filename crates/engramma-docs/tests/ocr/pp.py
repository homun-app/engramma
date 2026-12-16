from pathlib import Path

import cv2
from rapidocr import ModelType, OCRVersion, RapidOCR


def engine(size):
    cv2.setNumThreads(1)
    params = {
        "Global.use_cls": False,
        "EngineConfig.onnxruntime.intra_op_num_threads": 1,
        "EngineConfig.onnxruntime.inter_op_num_threads": 1,
    }
    if size != "tiny":
        params.update({"Det.limit_type": "max", "Det.limit_side_len": 960})
        size = size.removesuffix("960")
    for step in ["Det", "Rec"]:
        if size == "mobile":
            prefix = "ch" if step == "Det" else "latin"
            params.update(
                {
                    step + ".ocr_version": OCRVersion.PPOCRV5,
                    step + ".model_type": ModelType.MOBILE,
                    step + ".model_path": str(
                        Path(f"{prefix}_PP-OCRv5_{step.lower()}_mobile.onnx").resolve()
                    ),
                }
            )
            continue
        params.update(
            {
                step + ".ocr_version": OCRVersion.PPOCRV6,
                step + ".model_type": ModelType(size),
                step + ".model_path": str(
                    Path(f"PP-OCRv6_{step.lower()}_{size}.onnx").resolve()
                ),
            }
        )
    return RapidOCR(params=params)
