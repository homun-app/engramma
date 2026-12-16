"""Generate new table layouts and compare both proposals without editing."""
import json
import sys
from PIL import Image, ImageDraw, ImageFont

# Layout, labelled rows. Arrows mark real merged cells, "" a missing entry.
CASES = [
    ("heading", [("Calendario dei ritiri", "←"), ("Data", "Partita"),
                 ("7 luglio", "K81"), ("9 luglio", "M65"), ("14 luglio", "R47")]),
    ("vertical", [("Zona", "Campione"), ("Litorale", "S82"), ("↑", "F73"),
                  ("Collina", "D94"), ("Pianura", "G26")]),
    ("open", [("Registro", "Destinazione"), ("03 marzo V62", "Via delle Rose"),
              ("06 marzo L37", "Via del Lago"), ("11 marzo H53", "Villa Bianca"),
              ("20 marzo T84", "Parco Alto")]),
    ("open", [("Percorso", "Lotto"), ("Riva", "B29"), ("Bosco", ""),
              ("Selva", "P57"), ("Ponte", "C46")]),
    ("section", [("Giorno", "Attrezzo"), ("13 aprile", "Pala"), ("Turno serale", "←"),
                 ("16 aprile", "Scala"), ("19 aprile", "Pinza")]),
    ("open", [("Scalo", "Battello"), ("Livorno", "Nube 31"), ("", "Vela 72"),
              ("Genova", "Alba 53"), ("Savona", "Luna 64")]),
]


def render(kind, rows):
    im = Image.new("L", (1500, 2100), 255)
    pen = ImageDraw.Draw(im)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/Verdana.ttf", 35)
    for i, (a, b) in enumerate(rows):
        top = 384 + i * 184
        if kind != "open":
            pen.line((128 if a != "↑" else 678, top, 1240, top), 0, 4)
            if b != "←":
                pen.line((678, top, 678, top + 184), 0, 4)
        if b == "←":
            pen.text((684, top + 92), a, 0, face, anchor="mm")
        else:
            if a != "↑":
                y = top + (184 if kind == "vertical" and i == 1 else 92)
                pen.text((192, y), a, 0, face, anchor="lm")
            pen.text((780, top + 92), b, 0, face, anchor="lm")
    if kind != "open":
        pen.rectangle((128, 384, 1240, 1304), outline=0, width=4)
    return im


def score():
    seen = set()
    for r in map(json.loads, sys.stdin):
        if r["pdf"] != "Conflitti.pdf":
            continue
        kind, rows = CASES[r["page"] - 1]
        expected = list(map(list, rows))
        model, alternative = r["grid"], r["aligned_grid"]
        # Regression after the first independent run. Never invent
        # empty slots, split a real span or duplicate an identical grid.
        if kind != "open" or any("" in row for row in rows) or model == expected:
            assert alternative is None
        else:
            assert alternative == expected
        if kind != "open":
            assert model == expected
        seen.add((r["page"], tuple(r["box"])))
        print(r["page"], r["box"][2], kind, r["source"], model == expected,
              bool(alternative), alternative == expected, model if model != expected else "")
    assert seen == {(p, (78, 310, w, 1120)) for p in range(1, len(CASES) + 1) for w in (1210, 1282)}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score()
    else:
        first, *rest = [render(*case) for case in CASES]
        first.save(sys.argv[1], save_all=True, quality=96, title="", append_images=rest)
