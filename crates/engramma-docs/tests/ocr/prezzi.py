"""Fixed layout, then unseen controls. Expected values are for scoring only."""
from pathlib import Path
import sys
from vicine import page_image, save, score

FORMATS = [
    ("748", "369", "521"),
    ("7,48", "3,69", "5,21"),
    ("7.48", "3.69", "5.21"),
    ("7.480,00", "3.690,00", "5.210,00"),
    ("7,480.00", "3,690.00", "5,210.00"),
    ("7.480", "3.690", "5.210"),
    ("€7,48", "€3,69", "€5,21"),
    ("7,48€", "3,69€", "5,21€"),
    ("07/04/26", "03/06/26", "05/02/26"),
    ("A748", "B369", "C521"),
    ("1.", "2.", "3."),
    ("7,48", "3.69", "5,21"),
    ("7,48", "369", "5,21"),
    ("7,48", "3,6", "5,21"),
    ("7,48", "3,69", "5,21€"),
    ("7.4.8", "3.6.9", "5.2.1"),
]
SERIES = [([164, 44, 43], [("", "Euro"), ("Cedro", ""), ("Olmo", ""), ("Pino", ""),
                           *zip(("Abete", "Faggio", "Larice"), values)], [], 0)
          for values in FORMATS]
CHECKS = [
    ([164, 42, 44], [("", "EUR"), ("Riso", ""), ("nero", ""), ("Mais", ""),
                     ("Farro", "2,75"), ("Orzo", "1,64"), ("Sale", "0,85")], [2], 3),
    ([164, 45, 42], [("Euro", ""), ("", "Telo"), ("", "Vaso"), ("", "Filo"),
                     ("8.92", "Piatto"), ("4.35", "Borsa"), ("6.27", "Cesto")], [], -3),
    ([164, 43, 45], [("", "Capitolo 8"), ("La sera", ""), ("scende", ""), ("sul mare", ""),
                     ("nel buio", "1.01"), ("si vede", "1.02"), ("una nave", "1.03")], None, 0),
    ([164, 44, 42], [("", "Codice"), ("Arco", ""), ("Ponte", ""), ("Riva", ""),
                     ("Porto", "12.03"), ("Lido", "13.04"), ("Molo", "14.05")], [], 0),
]
SETS = {"Prezzi.pdf": SERIES, "Listini.pdf": CHECKS}

if __name__ == "__main__":
    if sys.argv[1] == "score":
        score("--check" in sys.argv, SETS, {("Prezzi.pdf", i) for i in (6, *range(9, 17))}
              | {("Listini.pdf", 4)})
    else:
        for name, cases in SETS.items():
            save(Path(sys.argv[1]) / name, [page_image(*case) for case in cases])
