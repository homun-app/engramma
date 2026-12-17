"""Route OCR tokens once, preserving unmatched text on the page."""

import json
import os

import cv2
from diretto import structure
from separatori import assemble, transformer


def router(model, home):
    if model == "heron_sla":
        from slanet import heron

        detect = heron()
    elif model in ("localized", "auto_sla"):
        detect = transformer(detect=True)
    else:
        path = home / "selection.json"
        selection = json.loads(path.read_text()) if path.exists() else None

    def route(image, lines, infer, fallback):
        img = cv2.imread(image, cv2.IMREAD_GRAYSCALE)
        if model in ("localized", "auto_sla", "heron_sla"):
            boxes = detect(img)
        elif selection is not None:
            boxes = selection[image]
        else:
            # Standard invoice used by the resource probes.
            assert len(json.loads((home / "cases.json").read_text())) <= 2
            boxes = [[0, 0, 1, 1]]
        return split(
            img,
            lines,
            boxes,
            infer,
            model.endswith("sla"),
            os.getenv("OCR_ROI_CROP") == "1",
        )

    return route


def split(img, lines, boxes, infer, direct=False, roi=False):
    drafts, tables = [], []
    for box in boxes:
        inside, rest = [], []
        a, b, c, d = box
        for line in lines:
            take, leave = [], []
            for token in line:
                _, l, t, r, bottom = token
                ok = a <= (l + r) / 2 <= c and b <= (t + bottom) / 2 <= d
                (take if ok else leave).append(token)
            if take:
                inside.append(take)
            if leave:
                rest.append(leave)
        lines = rest
        parts, meta = assemble(img, inside, infer, [], direct, box if roi else None)
        drafts.extend(parts)
        if meta:
            tables.append(dict(meta, drafts=parts, region=box))
    drafts.extend(structure([line], 0)[0] for line in lines)
    return sorted(drafts, key=lambda p: p[1][1]), dict(regions=boxes, grids=tables)
