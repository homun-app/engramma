"""Optional explicit ROI trial on a generated Regioni or Unioni page, without labels."""

import json
import sys
import time
from pathlib import Path

import cv2


def select(image, choose=cv2.selectROIs):
    preview = cv2.resize(image, (500, 700), interpolation=cv2.INTER_AREA)
    rects = choose("Engramma - Spazio conferma, Esc termina", preview)
    return [
        [int(x) / 500, int(y) / 700, (int(x) + int(w)) / 500, (int(y) + int(h)) / 700]
        for x, y, w, h in rects
        if w and h
    ]


def trial(batch, page, choose=cv2.selectROIs):
    from motori import worker

    home = Path.home()
    assert home.name.startswith("lab.") and not (home / "cases.json").exists()
    assert batch.name.startswith("lab.") and 1 <= page <= 10
    pdf = batch / ("Unioni.pdf" if (batch / "Unioni.pdf").exists() else "Regioni.pdf")
    image = str(batch / f"r-{page:02}.png")
    boxes = select(cv2.imread(image), choose)
    cv2.destroyAllWindows()
    (home / "selection.json").write_text(json.dumps({image: boxes}))
    (home / "cases.json").write_text(json.dumps([[str(pdf), page, image, 0]]))
    for model in (
        ("selected", "ruling", "sla") if pdf.stem == "Unioni" else ("selected",)
    ):
        print(model)
        worker(model, started=time.time())
        for text, box in json.loads((home / (model + ".jsonl")).read_text())["drafts"]:
            print(text, box)


if __name__ == "__main__":
    trial(Path(sys.argv[1]), int(sys.argv[2]))
