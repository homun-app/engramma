"""Generate Distanze.pdf and Brevi.pdf. Score physical and reviewed grids."""
import json
from pathlib import Path
import sys

from conflitti import render as ruled
from parziali import CASES as PARTIAL
from vuoti import render

GAPS = [164, 132, 116, 98, 74, 56, 40]
# Pitch after each line, physical rows, indices to attach to the line above.
CASES = [
    ([164, 82], [("", "Punti"), ("Lince", ""), ("", "318"), ("Lontra", "726"),
                 ("Orso", "592"), ("Volpe", "847")], []),
    ([164, 96], [("Campo", ""), ("", "547"), ("Salice", ""), ("Pioppo", "639"),
                 ("Faggio", "825"), ("Pino", "372")], []),
    ([164, 78, 78], [("", "Sale"), ("Museo", "387"), ("del", ""), ("Mare", ""),
                     ("Villa", "624"), ("Duomo", "752"), ("Torre", "483")], [2, 3]),
    ([164, 88, 88], [("Numero", ""), ("735", "Olio"), ("", "di"), ("", "oliva"),
                     ("582", "Latte"), ("346", "Pane"), ("961", "Miele")], [2, 3]),
    (None, [("Orari di apertura", "←"), ("Sede", "Ore"), ("Milano", "642"),
            ("Roma", "389"), ("Genova", "527")], []),
    (None, [("Prove di laboratorio", "←"), ("Lotto", "Esito"), ("Rame", "732"),
            ("Ferro", "681"), ("Oro", "453")], []),
    # Same offset, opposite interpretations. Page 8 is one staggered pair.
    ([164, 44], [("Fiume", ""), ("", "513"), ("Tevere", ""), ("Po", "842"),
                 ("Arno", "391"), ("Adige", "675")], []),
    ([164, 44], [("Linea", ""), ("", "723"), ("Tram", ""), ("Bus", "491"),
                 ("Metro", "258"), ("Treno", "836")], [2]),
]


def save(path, pages):
    first, *rest = pages
    first.save(path, quality=96, title="", save_all=True, append_images=rest)


def score(check):
    seen = set()
    for r in map(json.loads, sys.stdin):
        name, page = r["pdf"], r["page"]
        if name not in ("Distanze.pdf", "Brevi.pdf"):
            continue
        _, rows, joins = PARTIAL[1] if name == "Distanze.pdf" else CASES[page - 1]
        expected = []
        for i, row in enumerate(rows):
            if i in joins:
                expected[-1] = [" ".join(filter(None, pair)) for pair in zip(expected[-1], row)]
            else:
                expected.append(list(row))
        grids = [g for g in (r["grid"], r["aligned_grid"]) if g]
        exact = expected in grids
        physical = list(map(list, rows)) in grids
        if check:
            if name == "Brevi.pdf" and page == 8:
                # A known abstention. Preserve all words for review.
                assert not grids and r["column_text"]
                assert all(v in r["text"] for row in rows for v in row if v)
            else:
                assert physical, (name, page, grids)
                if not joins:
                    assert exact
                if name == "Brevi.pdf" and page in (5, 6):
                    assert not r["aligned_grid"]
        print(name, page, r["box"][2], r["source"], exact, physical, grids)
        seen.add((name, page, tuple(r["box"])))
    assert seen == {(name, page, (78, 310, w, 1120))
                    for name, count in (("Distanze.pdf", len(GAPS)), ("Brevi.pdf", len(CASES)))
                    for page in range(1, count + 1) for w in (1210, 1282)}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv)
    else:
        folder = Path(sys.argv[1])
        save(folder / "Distanze.pdf", [render(g, PARTIAL[1][1]) for g in GAPS])
        save(folder / "Brevi.pdf", [render(0, rows, gaps) if gaps else ruled("heading", rows)
                                    for gaps, rows, _ in CASES])
