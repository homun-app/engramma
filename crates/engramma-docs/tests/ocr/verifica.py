"""Frozen holdout. Never import from OCR adapters."""

from pathlib import Path
from subprocess import check_output

import genera

TABLE = "Voce Pezzi Euro\nSughero 17 81,60\nCanapa 23 90,85\nZinco 8 12,08"
SAMPLES = [
    "Salvia 908731",
    "Bignè 62,05",
    "680149",
    "Lotto PONTE516",
    TABLE,
    "",
    "Rame 503,19",
    "Caffè 0267",
    "319804",
    "Archivio ONDA842",
    "Voce Unità Peso\nBasalto 32 19,62\nArgilla 74 35,04\nGesso 9 10,79",
    "",
]


def holdout():
    folder = Path.home()
    path = folder / "Collaudo.pdf"
    images = []
    for i, text in enumerate(SAMPLES):
        font = "Verdana" if i < 6 else "Trebuchet MS"
        cmd = [
            "magick",
            "-size",
            "1500x2100",
            "xc:white",
            "-font",
            f"/System/Library/Fonts/Supplemental/{font}.ttf",
            "-pointsize",
            "45",
        ]
        if not text:
            cmd += [
                "-stroke",
                "gray40",
                "-fill",
                "none",
                "-strokewidth",
                "6",
                "-draw",
                "rectangle 320,510 1150,770 line 320,640 1150,640"
                if i < 6
                else "ellipse 650,750 250,160 0,360",
            ]
        for j, line in enumerate(text.splitlines()):
            for x, cell in zip(
                [165, 710, 1110],
                line.split() if j or text.startswith("Voce ") else [line],
            ):
                cmd += ["-annotate", f"+{x}+{510 + j * 155}", cell]
        if i >= 6:
            cmd += ["-resize", "24%", "-blur", "0x0.72", "-resize", "1500x2100!"]
        images.append(
            check_output(cmd + ["-colorspace", "Gray", "-quality", "75", "jpg:-"])
        )
    genera.pdf(path, [genera.scan] * len(images), images)
    check_output(["pdftoppm", "-scale-to", "2100", "-png", path, folder / "hold"])
    return [
        [str(path), i, str(folder / f"hold-{i:02}.png"), 0, s, "Collaudo"]
        for i, s in enumerate(SAMPLES, 1)
    ]
