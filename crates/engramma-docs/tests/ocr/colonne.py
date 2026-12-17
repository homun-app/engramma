"""Generate independent unruled selections and score the same two right edges."""
import json
from pathlib import Path
import sys

from PIL import Image, ImageDraw, ImageFont

# Left, right, vertical offset, intended reading.
CASES = [
    (["Data e codice", "12 marzo A72", "15 aprile B54", "18 maggio C36", "22 giugno D28"],
     ["Esito della visita", "La casa resta chiusa.", "Il cancello si apre.", "La scala richiede cura.", "Il tetto resta asciutto."], 0, "grid"),
    (["Il 17 agosto", "la nave parte", "con il carico", "di pietre verdi", "verso ponente."],
     ["Il 24 agosto", "la nave rientra", "con una vela", "del tutto nuova."], 64, "columns"),
    (["Percorso previsto", "Il fiume sale.", "La strada gira.", "Il vento cala.", "La valle si apre."],
     ["Avviso locale", "Il ponte chiude.", "La curva stringe.", "Il mare torna calmo.", "La cima appare."], 0, "grid"),
    (["Sul treno R45", "una ragazza", "cerca il posto", "vicino alla porta."],
     ["Alla fermata", "del rapido T38", "sale un uomo", "con una borsa.", "Poi tutti partono."], -48, "columns"),
]


def page(left, right, offset, _):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial.ttf", 37)
    for x, y, lines in [(171, 495, left), (748, 495 + offset, right)]:
        for i, line in enumerate(lines):
            draw.text((x, y + i * 165), line, font=face, anchor="lm", fill=0)
    return image


def score(record):
    left, right, _, mode = CASES[record["page"] - 1]
    expected = "\n".join(left) + "\n\n" + "\n".join(right)
    initial = record["text"].split()
    grid = record["grid"] or []
    print(record["page"], record["box"], mode, end=" ")
    if mode == "grid":
        pairs = list(map(list, zip(left, right, strict=True)))
        assert (record["aligned_grid"] or grid) == pairs
        assert bool(record["aligned_grid"]) == (grid != pairs)
        print("initial_rows", record["text"].splitlines() == [" ".join(r) for r in pairs],
              "exact_grid", grid == pairs, "data_pairs", sum(row in grid for row in pairs[1:]))
    else:
        assert record["aligned_grid"] is None
        print("initial_order", initial == expected.split(), "false_grid_available", bool(grid))
    assert record["column_text"] == expected, "missing or reordered OCR fragment"


if __name__ == "__main__":
    if sys.argv[1] == "score":
        seen = set()
        for line in sys.stdin:
            record = json.loads(line)
            if record["pdf"] == "Colonne.pdf":
                score(record)
                seen.add((record["page"], tuple(record["box"])))
        assert seen == {(p, (78, 310, w, 1120)) for p in range(1, 5) for w in (1210, 1282)}
    else:
        first, *rest = [page(*case) for case in CASES]
        first.save(Path(sys.argv[1]), save_all=True, quality=96, title="", append_images=rest)
