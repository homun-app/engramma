"""Controlled pitch sweep and independent same-column checks."""
import json
from pathlib import Path
import sys
from scarti import CHECKS, page_image, save

GAPS = (32, 36, 40, 42, 46, 50, 56, 82, 164)
ROWS = CHECKS[3][1]
SERIES = [([164, gap], rows, joins, 0)
          for rows, joins in [(ROWS, []), ([ROWS[0], ("Monte", ""), ("Bianco", ""), *ROWS[3:]], [2])]
          for gap in GAPS]
RESERVE = [
    ([164, 44], [("", "Costo"), ("Pane", ""), ("nero", ""), ("Pasta", "348"),
                 ("Sale", "579"), ("Riso", "612")], [2], 0),
    ([164, 41], [("Peso", ""), ("", "Pera"), ("", "Mela"), ("375", "Uva"),
                 ("628", "Pesca"), ("942", "Kiwi")], [], 0),
    ([164, 45], [("", "Ore"), ("Lago", ""), ("Verde", ""), ("Bosco", "627"),
                 ("Prato", "491"), ("Parco", "852")], [2], 3),
    ([164, 43], [("", "Metri"), ("Riva", ""), ("Foce", ""), ("Ansa", "537"),
                 ("Ponte", "719"), ("Porto", "246")], [], -3),
    ([164, 44, 44], [("", "Voti"), ("Alba", ""), ("Duna", ""), ("Onda", ""),
                     ("Luna", "784"), ("Sole", "529"), ("Neve", "631")], [], 0),
    ([164, 44], [("", "Una mattina"), ("Il vento", ""), ("si alza", ""),
                 ("sul mare", "La barca"), ("e porta", "si muove"), ("le nuvole", "verso casa")], None, 0),
    (None, [("Elenco dei viaggi", "←"), ("Meta", "Costo"), ("Rimini", "635"),
            ("Torino", "842"), ("Pisa", "319")], [], 0),
    (None, [("Registro dei pesi", "←"), ("Frutto", "Grammi"), ("Mora", "721"),
            ("Pera", "458"), ("Mela", "932")], [], 0),
]
SETS = {"Vicine.pdf": SERIES, "Riscontro.pdf": RESERVE}


def score(check, sets, abstentions):
    seen = set()
    for r in map(json.loads, sys.stdin):
        name, page = r["pdf"], r["page"]
        if name not in sets:
            continue
        gaps, rows, joins, _ = sets[name][page - 1]
        physical = list(map(list, rows))
        expected = []
        for i, row in enumerate(physical):
            if joins and i in joins:
                expected[-1] = [" ".join(filter(None, pair)) for pair in zip(expected[-1], row)]
            else:
                expected.append(row)
        grids = list(filter(None, (r["grid"], r["aligned_grid"])))
        seen.add((name, page, tuple(r["box"])))
        exact = expected in grids
        reviewed = exact or (bool(joins) and physical in grids)
        if check:
            if gaps is not None:
                assert r["text"] == "\n".join(" ".join(filter(None, row)) for row in rows)
            if joins is None or (name, page) in abstentions:
                assert not grids
            else:
                assert reviewed and len(grids) == 1, (name, page, grids)
                if gaps and len(gaps) == 3:
                    assert r["source"] == "aligned" and r["grid"] == physical
                    assert r["column_text"] == "\n\n".join(
                        "\n".join(filter(None, column)) for column in zip(*rows)
                    )
        print(name, page, r["box"][2], int(exact), int(reviewed), len(grids))

    assert seen == {(name, page, (78, 310, w, 1120))
                    for name, cases in sets.items()
                    for page in range(1, len(cases) + 1) for w in (1210, 1282)}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv, SETS, set())
    else:
        for name, cases in SETS.items():
            save(Path(sys.argv[1]) / name, [page_image(*case) for case in cases])
