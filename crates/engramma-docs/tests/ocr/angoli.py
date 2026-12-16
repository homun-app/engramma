"""Rotate each Riscontro reference independently, then check unseen layouts."""
import sys
from pathlib import Path
from vicine import RESERVE, page_image, save, score

ANGLES = (-4, -3, -2, 0, 2, 3, 4)
SERIES = [(gaps, rows, joins, angle) for gaps, rows, joins, _ in RESERVE[2:4]
          for angle in ANGLES]
CHECKS = [
    ([164, 44], [("", "Punti"), ("Casa", ""), ("Alta", ""), ("Villa", "635"),
                 ("Baita", "712"), ("Torre", "483")], [2], -4),
    ([164, 42], [("", "Litri"), ("Orto", ""), ("Serra", ""), ("Prato", "518"),
                 ("Campo", "342"), ("Vigna", "769")], [], 4),
    # Level text with displaced heading, no actual rotation.
    ([211, 43], [("", "Costo"), ("Sedia", ""), ("Tavolo", ""), ("Letto", "537"),
                 ("Divano", "268"), ("Mobile", "914")], [], 0),
    ([117, 42], [("", "Peso"), ("Rame", ""), ("Ferro", ""), ("Piombo", "463"),
                 ("Zinco", "829"), ("Oro", "371")], [], 0),
    ([164, 43, 43], [("", "Ore"), ("Luce", ""), ("Aria", ""), ("Acqua", ""),
                     ("Fuoco", "652"), ("Terra", "543"), ("Sole", "897")], [], -3),
    ([164, 44], [("", "La notte"), ("Il sole", ""), ("sorge", ""),
                 ("sui monti", "si ritira"), ("e scalda", "dietro"), ("le case", "le colline")], None, 3),
    (None, [("Catalogo dei fiori", "←"), ("Fiore", "Costo"), ("Rosa", "482"),
            ("Viola", "679"), ("Giglio", "351")], [], 0),
    (None, [("Orario dei treni", "←"), ("Linea", "Posti"), ("Roma", "784"),
            ("Pisa", "321"), ("Como", "596")], [], 0),
]
SETS = {"Angoli.pdf": SERIES, "Pendenze.pdf": CHECKS}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv, SETS, {("Pendenze.pdf", i) for i in (3, 4, 5)})
    else:
        for name, cases in SETS.items():
            save(Path(sys.argv[1]) / name, [page_image(*case) for case in cases])
