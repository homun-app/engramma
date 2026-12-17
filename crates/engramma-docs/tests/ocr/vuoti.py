"""Generate Vuoti.pdf or score the two crops from verifica_margini.py."""
import json
import sys
from PIL import Image, ImageDraw, ImageFont

# Physical lines. A positive offset marks a continuation after line two.
CASES = [
    (0, [("Punto", "Quota"), ("Faro", "381"), ("Torre", ""), ("Duna", "259"), ("Monte", "746")]),
    (0, [("Officina", "Serie"), ("Torino", "Cavo 56"), ("", "Tubo 23"), ("Milano", "Filo 47"), ("Parma", "Rete 85")]),
    (0, [("Deposito", "Carico"), ("Prato", "182"), ("Lucca", ""), ("", "463"), ("Siena", "735"), ("Pisa", "258")]),
    (74, [("Prodotto", "Peso"), ("Farina", "624"), ("integrale", ""), ("Orzo", "371"), ("Avena", "528")]),
    (74, [("Sala", "Evento"), ("Rosa 53", "Concerto"), ("", "serale"), ("Verde 28", "Teatro"), ("Blu 47", "Danza")]),
    (164, [("Zona", "Costo"), ("Costa", "429"), ("nord", ""), ("Centro", "716"), ("Sud", "358")]),
]


def render(offset, lines, gaps=()):
    im = Image.new("L", (1500, 2100), 255)
    pen = ImageDraw.Draw(im)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial.ttf", 42)
    y = 436
    for i, row in enumerate(lines):
        if i:
            y += gaps[i - 1] if i <= len(gaps) else (offset if offset and i == 2 else 164)
        for x, value in zip((211, 823), row):
            pen.text((x, y), value, 0, face, anchor="lm")
    return im


def score():
    seen = set()
    for r in map(json.loads, sys.stdin):
        if r["pdf"] != "Vuoti.pdf":
            continue
        page = r["page"]
        offset, lines = CASES[page - 1]
        expected = list(map(list, lines))
        if offset:
            extra = expected.pop(2)
            expected[1] = [(a + " " + b).strip() for a, b in zip(expected[1], extra)]
        proposals = [r["grid"], r["aligned_grid"]]
        exact = any([[v.replace("\n", " ") for v in row] for row in grid] == expected
                    for grid in proposals if grid)
        # Frozen after the first run. A regular continuation needs an
        # explicit join in the reader, even if its geometry looks ordinary.
        if page == 6:
            assert r["grid"] == list(map(list, lines)) and not r["aligned_grid"]
        else:
            assert exact, (page, r["box"], proposals)
        if offset:
            assert not r["aligned_grid"]
        print(page, r["box"][2], r["source"], exact, proposals)
        seen.add((page, tuple(r["box"])))
    assert seen == {(p, (78, 310, w, 1120)) for p in range(1, len(CASES) + 1) for w in (1210, 1282)}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score()
    else:
        first, *rest = [render(*case) for case in CASES]
        first.save(sys.argv[1], save_all=True, quality=96, title="", append_images=rest)
