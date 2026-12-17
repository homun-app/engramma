"""Generate controlled offsets and independent checks. Score worker JSONL."""
import json
from pathlib import Path
import sys
from PIL import Image
from brevi import CASES, render, ruled, save

# All following lines move together. Only the gap inside the pair changes.
OFFSETS = [([164, gap], rows, joins, 0)
           for _, rows, joins in CASES[-2:] for gap in (28, 36, 40, 44, 48, 52, 60)]
# Physical lines, joins and rotation are ground truth, never detector inputs.
CHECKS = [
    ([152, 41], [("Ferrovia", ""), ("", "382"), ("Rapido", ""), ("Locale", "621"),
                 ("Merci", "749"), ("Diretto", "835")], [2], 0),
    ([172, 46], [("", "Posti"), ("Palco", ""), ("", "528"), ("Sala", "473"),
                 ("Loggia", "861"), ("Arena", "295")], [2], 0),
    ([164, 43], [("Isola", ""), ("", "359"), ("Capri", ""), ("Elba", "482"),
                 ("Ponza", "736"), ("Giglio", "591")], [], 0),
    ([164, 42], [("", "Quota"), ("Monte", ""), ("Colle", ""), ("Piana", "851"),
                 ("Valle", "643"), ("Costa", "392")], [], 0),
    ([164], [("Merce", ""), ("Seta", "459"), ("Lana", "823"),
              ("Lino", "671"), ("Cotone", "352")], [], 3),
    ([164], [("", "Prezzo"), ("Pero", "387"), ("Melo", "254"),
              ("Pesco", "862"), ("Susino", "519")], [], -3),
    (None, [("Registro delle visite", "←"), ("Zona", "Ore"), ("Bari", "624"),
            ("Lecce", "387"), ("Prato", "951")], [], 0),
    (None, [("Materiali in magazzino", "←"), ("Tipo", "Peso"), ("Sabbia", "732"),
            ("Calce", "481"), ("Ghiaia", "359")], [], 0),
]
SETS = {"Scarti.pdf": OFFSETS, "Verifica.pdf": CHECKS}


def page_image(gaps, rows, joins, angle):
    if gaps is None:
        return ruled("heading", rows)
    return render(0, rows, gaps).rotate(angle, Image.Resampling.BICUBIC, fillcolor=255)


def score(check):
    seen = set()
    for r in map(json.loads, sys.stdin):
        if r["pdf"] not in SETS:
            continue
        _, rows, joins, _ = SETS[r["pdf"]][r["page"] - 1]
        physical = list(map(list, rows))
        expected = physical.copy()
        for i in joins:
            extra = expected.pop(i)
            expected[i-1] = [(a + " " + b).strip() for a, b in zip(expected[i-1], extra)]
        grids = list(filter(None, (r["grid"], r["aligned_grid"])))
        seen.add((r["pdf"], r["page"], tuple(r["box"])))
        if check:
            if r["pdf"] == "Verifica.pdf" and r["page"] == 4:
                assert expected in grids and "Monte\nColle" in r["text"] and r["column_text"]
            elif r["pdf"] == "Verifica.pdf":
                assert expected in grids
                if r["page"] >= 5:
                    assert not r["aligned_grid"]
            else:
                assert physical in grids, (r["page"], grids)
        print(r["pdf"], r["page"], r["box"][2], int(expected in grids),
              int(expected in grids or physical in grids), len(grids), grids)


    assert seen == {(name, page, (78, 310, w, 1120))
                    for name, cases in SETS.items()
                    for page in range(1, len(cases) + 1) for w in (1210, 1282)}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv)
    else:
        for name, cases in SETS.items():
            save(Path(sys.argv[1]) / name, [page_image(*case) for case in cases])
