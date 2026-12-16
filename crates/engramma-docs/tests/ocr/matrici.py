"""Generate held-out pages and separate reference annotations."""

import json
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

# ~ separates lines within one cell. * extends the preceding cell.
CASES = [
    ("full", "Prodotto Prezzo;Menta 32,81;Malva 16,94;Salvia 29,53;Ruta 47,08"),
    ("full", "Magazzino Entrate Uscite;Cuneo 73 _;Biella _ 45;Asti 63 18"),
    ("full", "Reparto Scorte *;Ponte 52 43;Torre 87 69;Porto 21 38"),
    ("full", "Servizio~locale Costo~netto Ore~mese;Cucito 25,03 37;Ricamo 17,84 65"),
    ("partial", "Tratta Minuti Corse;Como 58 16;Lecco 29 73;Varese 49 15"),
    ("none", "Legno Peso;Frassino 318;Acero 562;Teak 894"),
    ("tilt", "Miscela Grammi Euro;Zenzero 135 21,46;Pepe 826 35,71;Cumino 746 15,28"),
    ("tilt", "Tessuto Metri;Seta 184;Lino 395;Denim 726"),
    ("form", "Numero 90538;Zona Trento;Anno 2021;Cliente Bosco"),
    ("boxed", "Ordine 61734;Sede Genova;Piano 23;Referente Serra"),
]


def render(mode, text, i):
    rows = [r.split() for r in text.split(";")]
    image = Image.new("RGB", (1500, 2100), "white")
    d = ImageDraw.Draw(image)
    font = ImageFont.truetype(
        "/System/Library/Fonts/Supplemental/"
        + ("Arial" if i % 2 else "Georgia")
        + ".ttf",
        42,
    )
    n = len(rows[0])
    x, y = 105, 390 + i * 27
    width, height = 1260 // n, 150 if i % 2 else 162
    for a, row in enumerate(rows):
        assert len(row) == n
        t = y + a * height
        for b, word in enumerate(row):
            l = x + b * width
            if mode not in ("form", "none"):
                d.line((l, t, l + width, t), "#626981", 5)
                d.line((l, t + height, l + width, t + height), "#626981", 5)
                if mode != "partial":
                    if word != "*":
                        d.line((l, t, l, t + height), "#626981", 5)
                    d.line((x + 1260, t, x + 1260, t + height), "#626981", 5)
            if word not in ("*", "_"):
                d.multiline_text(
                    (l + 42, t + (20 if "~" in word else 52)),
                    word.replace("~", "\n"),
                    font=font,
                    fill="black",
                )
    corners = np.float32(
        [[x, y], [x + 1260, y], [x + 1260, t + height], [x, t + height]]
    )
    if mode == "tilt":
        target = corners + np.float32([[72, 113], [0, -36], [-85, 49], [9, -25]])
        image = Image.fromarray(
            cv2.warpPerspective(
                np.asarray(image),
                cv2.getPerspectiveTransform(corners, target),
                image.size,
                borderValue=(255, 255, 255),
            )
        )
        corners = target
    box = np.r_[corners.min(0), corners.max(0)] / [1500, 2100, 1500, 2100]
    return image, {
        "rows": [] if mode in ("form", "boxed") else rows,
        "box": box.tolist(),
        "mode": mode,
    }


def prepare(old):
    home = Path.home()
    assert home.name.startswith("lab.") and not (home / "Matrici.pdf").exists()
    cases = json.loads((old / "cases.json").read_text())[218:222]
    refs = [
        {"rows": [r.split() for r in c[4].splitlines()], "box": None, "mode": "dev"}
        for c in cases
    ]
    for c in cases:
        c[5] = "Sviluppo"
    images = []
    pdf = home / "Matrici.pdf"
    for i, (mode, s) in enumerate(CASES, 1):
        image, ref = render(mode, s, i)
        images.append(image)
        refs.append(ref)
        text = s.replace(";", "\n").replace("~", " ").replace("*", "").replace("_", "")
        cases.append([str(pdf), i, str(home / f"m-{i:02}.png"), 0, text, "Matrici"])
    images[0].save(
        pdf,
        title="",
        save_all=True,
        append_images=images[1:],
        quality=92,
        resolution=180,
    )
    subprocess.check_call(["pdftoppm", "-scale-to", "2100", "-png", pdf, home / "m"])
    (home / "cases.json").write_text(json.dumps(cases))
    (home / "refs.json").write_text(json.dumps(refs))


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
