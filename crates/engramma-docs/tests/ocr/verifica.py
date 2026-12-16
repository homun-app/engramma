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


RESERVE = [
    "Tè freddo 49,38",
    "Codice BOREA631",
    "007214",
    "Ritiro 17/09/28",
    "Voce Sacchi Netto\nPomice 4 15,28\nGrafite 13 76,54\nTalco 1 08,91\nOssidiana 26 54,03",
    "",
    "Cittadella 3845",
    "Più 58,07",
    "952406",
    "Scalo AURA295",
    "Voce Colli Costo\nFaggio 5 17,36\nAbete 21 86,93\nFrassino 7 04,82\nNoce 3 21,59",
    "",
]


BLIND = [
    "Santità 270,09",
    "Faro DUNA347",
    "041836",
    "Consegna 23/11/29",
    "Voce Pacchi Lire\nLino 3 55,61\nIuta 12 70,38\nSeta 7 04,69\nRafia 8 26,14\nCotone 46 95,83",
    "",
    "Oblò 031,78",
    "Porto NEMBO625",
    "631702",
    "Ora 15,47",
    "Voce Metri Spesa\nBronzo 6 07,83\nOttone 81 63,26\nFerro 1 11,24\nStagno 2 82,79\nPiombo 14 43,57",
    "",
]


def holdout(independent=False, blind=False):
    samples = RESERVE if independent else SAMPLES
    name = "Riserva" if independent else "Collaudo"
    prefix = "reserve" if independent else "hold"
    if blind:
        samples, name, prefix = BLIND, "Prova", "blind"
    folder = Path.home()
    path = folder / f"{name}.pdf"
    images = []
    for i, text in enumerate(samples):
        font = "Verdana" if i < 6 else "Trebuchet MS"
        if independent:
            font = "Times New Roman" if i < 6 else "Tahoma"
        if blind:
            font = "Courier New" if i < 6 else "Arial Narrow"
        cmd = [
            "magick",
            "-size",
            "1500x2100",
            "xc:white",
            "-font",
            f"/System/Library/Fonts/Supplemental/{font}.ttf",
            "-pointsize",
            "41" if independent else "45",
        ]
        if blind and not text:
            cmd += [
                "-fill",
                "none",
                "-stroke",
                "gray45",
                "-strokewidth",
                "8",
                "-draw",
                "arc 40,180 790,560 30,270"
                if i < 6
                else "polyline 111,311 870,812 450,425",
            ]
        elif not text:
            cmd += [
                "-stroke",
                "gray40",
                "-fill",
                "none",
                "-strokewidth",
                "6",
                "-draw",
                "polygon 215,410 940,380 950,920 305,890 215,410"
                if independent and i < 6
                else "line 110,140 1210,1320 line 115,175 1190,1350"
                if independent
                else "rectangle 320,510 1150,770 line 320,640 1150,640"
                if i < 6
                else "ellipse 650,750 250,160 0,360",
            ]
        for j, line in enumerate(text.splitlines()):
            for x, cell in zip(
                [8, 510, 890]
                if blind
                else [260, 690, 1010]
                if independent
                else [165, 710, 1110],
                line.split() if j or text.startswith("Voce ") else [line],
            ):
                cmd += [
                    "-annotate",
                    f"+{x}+{(405 + j * 87) if blind else (740 + j * 103) if independent else (510 + j * 155)}",
                    cell,
                ]
        if i >= 6:
            cmd += ["-resize", "24%", "-blur", "0x0.72", "-resize", "1500x2100!"]
        images.append(
            check_output(cmd + ["-colorspace", "Gray", "-quality", "75", "jpg:-"])
        )
    genera.pdf(path, [genera.scan] * len(images), images)
    check_output(["pdftoppm", "-scale-to", "2100", "-png", path, folder / prefix])
    return [
        [str(path), i, str(folder / f"{prefix}-{i:02}.png"), 0, s, name]
        for i, s in enumerate(samples, 1)
    ]
