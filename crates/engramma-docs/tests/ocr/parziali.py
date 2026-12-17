"""Generate Parziali.pdf and compare raw proposals with explicit review."""
import json
import sys
from conflitti import render as ruled
from vuoti import render

# Physical rows and the indices to attach to the preceding row in review.
CASES = [
    ("open", [("Magazzino", ""), ("Brescia", "342"), ("Pavia", "819"),
              ("Verona", "573"), ("Varese", "291")], []),
    ("open", [("", "Valore"), ("Cervo", ""), ("", "256"), ("Tasso", "731"),
              ("Falco", "428"), ("Lepre", "693")], []),
    ("open", [("Luogo", "Posti"), ("Palazzo", "391"), ("della", ""),
              ("Musica", ""), ("Arena", "572"), ("Teatro", "827")], [2, 3]),
    ("open", [("Codice", "Materiale"), ("374", "Carta"), ("", "da"),
              ("", "disegno"), ("612", "Pelle"), ("845", "Seta")], [2, 3]),
    ("vertical", [("Parco", "Visite"), ("Pineta", "821"), ("↑", "357"),
                  ("Giardino", "482"), ("Riserva", "946")], []),
    ("heading", [("Archivio storico", "←"), ("Fondo", "Volumi"),
                 ("Mappe", "629"), ("Libri", "358"), ("Atti", "741")], []),
]


def score(check):
    seen = set()
    for r in map(json.loads, sys.stdin):
        if r["pdf"] != "Parziali.pdf":
            continue
        page = r["page"]
        _, lines, joins = CASES[page - 1]
        physical = list(map(list, lines))
        expected = []
        for i, row in enumerate(physical):
            if i in joins:
                expected[-1] = [" ".join(filter(None, pair)) for pair in zip(expected[-1], row)]
            else:
                expected.append(row)
        grids = [r["grid"], r["aligned_grid"]]
        exact = any([[v.replace("\n", " ") for v in row] for row in g] == expected
                    for g in grids if g)
        if check:
            assert physical in grids, (page, r["box"], grids)
            if not joins:
                assert exact
            if page in (5, 6):
                assert not r["aligned_grid"]
        print(page, r["box"][2], r["source"], exact, physical in grids, grids)
        seen.add((page, tuple(r["box"])))
    assert seen == {(p, (78, 310, w, 1120)) for p in range(1, 7) for w in (1210, 1282)}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv)
    else:
        first, *rest = [render(0, rows) if k == "open" else ruled(k, rows)
                        for k, rows, _ in CASES]
        first.save(sys.argv[1], save_all=True, quality=96, title="", append_images=rest)
