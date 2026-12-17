"""Generate only the new split. Preserve the previous batch byte for byte."""

import json
import shutil
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

from shared import DBPostProcess, DetPreProcess, TextDetector, rust_backend

# Independent content. Projective offsets and labels never enter the OCR.
SAMPLES = [
    "Voce Saldo\nAlba 40,26\nDalia 08,41\nTulipano 72,19",
    "Voce Nord Centro Sud\nRovere 14 28 51\nCirmolo 89 73 42\nPino 38 57 16",
    "Voce Anno Lotto Costo Netto\nTimo 2023 307 91,06 78,10\nAneto 2026 106 54,12 40,09",
    "Voce Tara Lordo\nQuarzo 31 204,62\nSelce 12 86,45\nOnice 56 107,04\nGiada 26 44,83",
    "Lacca 603,58", "Aquila 009183", "482657", "Vallata 18/12/31",
    "Ortica 5,83", "Scala VETTA394", "", "",
]


def render(i, text):
    image = Image.new("RGB", (1500, 2100), "white")
    draw = ImageDraw.Draw(image)
    face = "Verdana" if i % 2 else "Trebuchet MS"
    font = ImageFont.truetype(f"/System/Library/Fonts/Supplemental/{face}.ttf", 44)
    color = "#3399b8" if i % 2 else "#da7748"
    draw.rectangle((0, 0, 1499, 2099), outline=color, width=16)
    if "\n" in text or not text:
        rows = text.splitlines() or [""] * 4
        n = len(rows[0].split()) or 4
        for j, row in enumerate(rows):
            y = 520 + j * 138
            for k, token in enumerate(row.split()):
                draw.text((64 + k * 1400 // n, y), token, font=font, fill="black")
            if i != 4:
                draw.line((28, y - 42, 1472, y - 42), color, 4)
        draw.line((28, y + 96, 1472, y + 96), color, 4)
        if i != 2:
            for k in range(n + 1):
                x = 28 + k * 1400 // n
                draw.line((x, 478, x, y + 96), color, 4)
    else:
        draw.text((18, 780), text, font=font, fill="black")
    if i in (2, 4, 6, 8, 10, 12):
        src = np.float32([[0, 0], [1499, 0], [1499, 2099], [0, 2099]])
        dst = np.float32([[120, 0], [1499, 195], [1375, 2099], [0, 1810]])
        image = Image.fromarray(cv2.warpPerspective(
            np.asarray(image), cv2.getPerspectiveTransform(src, dst),
            image.size, borderValue=(255, 255, 255)))
    return image


def prepare(old):
    cv2.setNumThreads(1)
    home = Path.home()
    assert home.name.startswith("lab.") and home != old
    cases = json.loads((old / "cases.json").read_text())
    assert len(cases) == 218
    folder = home / "frozen"
    shutil.copytree(old / "frozen", folder)
    images = [render(i, s) for i, s in enumerate(SAMPLES, 1)]
    pdf = home / "Griglie.pdf"
    images[0].save(pdf, title="", save_all=True, append_images=images[1:], quality=92, resolution=180)
    subprocess.check_call(["pdftoppm", "-scale-to", "2100", "-png", pdf, home / "grid"])
    detect = rust_backend(False)
    resize = DetPreProcess(960, "max").resize
    db = DBPostProcess(box_thresh=0.5, unclip_ratio=1.6, use_dilation=True)
    for i, s in enumerate(SAMPLES, 1):
        path = home / f"grid-{i:02}.png"
        img = cv2.imread(str(path))
        pred = detect(resize(img))
        boxes, _ = db(pred, img.shape[:2])
        np.savez_compressed(folder / str(len(cases)), pred=pred[0, 0],
                            boxes=np.asarray(TextDetector.sorted_boxes(boxes), np.float32))
        cases.append([str(pdf), i, str(path), 0, s, "Griglie"])
    (home / "cases.json").write_text(json.dumps(cases))


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
