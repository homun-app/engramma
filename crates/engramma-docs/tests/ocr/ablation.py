"""Cross detector input and crop resolution on known pages, ORT CPU only."""

import sys
from pathlib import Path

import cv2
import numpy as np

import pp
import shared


def probe(folder):
    rapid = pp.engine("mobile")
    direct = shared.ort_backend(False)
    for page in [10, 20]:
        path = str(folder / f"Nuovi-{page}.png")
        original = cv2.imread(path)
        assert np.array_equal(original, rapid.load_img(path))
        reference = rapid(path)
        scaled, _ = rapid.preprocess_img(original)
        print(page, original.shape, scaled.shape, reference.txts)
        detector = rapid.text_det
        for source in [original, scaled]:
            prep = detector.get_preprocess()
            resized = prep.resize(source)
            arr = resized.transpose(2, 0, 1).astype(np.float32)
            normalized = ((arr * (1 / 255.0)) - 0.5) * 2
            diff = np.max(np.abs(prep(source)[0] - normalized))
            output = direct(resized)
            for grid in [original, scaled]:
                boxes, _ = detector.postprocess_op(output, grid.shape[:2])
                boxes = detector.sorted_boxes(boxes)
                if grid is source:
                    np.testing.assert_array_equal(boxes, detector(source).boxes)
                crops = rapid.crop_text_regions(grid, boxes)
                singles = []
                for crop in crops:
                    h, w = crop.shape[:2]
                    width = (48 * w + h - 1) // h
                    singles.append(
                        direct(cv2.resize(crop, (width, 48)), max(320, width))[0]
                    )
                for batch in [1, 6]:
                    rapid.text_rec.rec_batch_num = batch
                    texts = rapid.recognize_txt(crops).txts
                    print(source.shape[0], grid.shape[0], diff, batch, texts, singles)
                    if source is scaled and grid is scaled and batch == 6:
                        assert texts == reference.txts


if __name__ == "__main__":
    probe(Path(sys.argv[1]))
