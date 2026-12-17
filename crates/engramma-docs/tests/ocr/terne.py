"""One changing interval per series. Join indices are for scoring only."""
from pathlib import Path
import sys
from vicine import RESERVE, page_image, save, score

GAPS = (36, 40, 44, 48, 52, 82, 164)
SERIES = [([164, *pair], RESERVE[4][1], [], 0)
          for fixed_first in (True, False) for gap in GAPS
          for pair in [(44, gap) if fixed_first else (gap, 44)]]
CHECKS = [
    ([164, 43, 45], [("", "Notti"), ("Casa", ""), ("del", ""), ("Sole", ""),
                     ("Villa", "724"), ("Hotel", "583"), ("Baita", "369")], [2, 3], 0),
    ([164, 45, 43], [("", "Costo"), ("Vino", ""), ("rosso", ""), ("Birra", ""),
                     ("Latte", "643"), ("Succo", "298"), ("Acqua", "712")], [2], 3),
    ([164, 42, 44], [("", "Peso"), ("Sale", ""), ("Pepe", ""), ("nero", ""),
                     ("Cacao", "518"), ("Farina", "923"), ("Pane", "476")], [3], -3),
    ([164, 46, 42], [("Ore", ""), ("", "Timo"), ("", "Menta"), ("", "Salvia"),
                     ("357", "Aneto"), ("862", "Basilico"), ("493", "Alloro")], [], 3),
    ([164, 45], [("", "Metri"), ("Porto", ""), ("Cervo", ""), ("Bari", "826"),
                 ("Pisa", "471"), ("Roma", "359")], [2], -3),
    ([164, 44, 45], [("", "Nel prato"), ("Una vela", ""), ("corre", ""), ("sul lago", ""),
                     ("e saluta", "si sente"), ("le barche", "il canto"), ("in porto", "dei grilli")], None, 0),
    (None, [("Registro dei viaggi", "←"), ("Corsa", "Posti"), ("Como", "482"),
            ("Rieti", "679"), ("Pavia", "351")], [], 0),
    (None, [("Inventario dei libri", "←"), ("Tipo", "Copie"), ("Arte", "784"),
            ("Storia", "321"), ("Musica", "596")], [], 0),
]
# Follow-up control after inspecting the first results. Change only the heading.
PROSE = [(CHECKS[5][0], [("", title), *CHECKS[5][1][1:]], None, 0)
         for title in ("Nel prato", "Nel prato 7")]
SETS = {"Terne.pdf": SERIES, "Incroci.pdf": CHECKS, "Numerata.pdf": PROSE}


if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv, SETS, set())
    else:
        for name, cases in SETS.items():
            save(Path(sys.argv[1]) / name, [page_image(*case) for case in cases])
