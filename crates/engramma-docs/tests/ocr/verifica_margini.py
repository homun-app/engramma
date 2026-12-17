"""Offline regression. Pass the CLI, model directory and folder with generated PDFs."""
import itertools
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def crops():
    # Keep opposite edges fixed when changing a single margin.
    for left, top, right, bottom in itertools.product(
        (145, 38), (350, 290), (1405, 1338), (1422, 1480)
    ):
        yield left, top, right - left, bottom - top


def readings(folder):
    for name, count in (("Prezzi", 16), ("Listini", 4), ("Terne", 14), ("Incroci", 8), ("Numerata", 2),
                        ("Angoli", 14), ("Pendenze", 8), ("Vicine", 18),
                        ("Riscontro", 8), ("Scarti", 14), ("Verifica", 8),
                        ("Distanze", 7), ("Brevi", 8)):
        pdf = folder / (name + ".pdf")
        if pdf.exists():
            for page in range(1, count + 1):
                for right in (1288, 1360):
                    yield pdf, page, (78, 310, right - 78, 1120)
    partial = folder / "Parziali.pdf"
    if partial.exists():
        for page in range(1, 7):
            for right in (1288, 1360):
                yield partial, page, (78, 310, right - 78, 1120)
    for name in ("Gruppi", "Confini"):
        for box in crops():
            yield folder / (name + ".pdf"), 1, box
    for page in range(1, 5):
        for box in [(145, 350, 1260, 1072), (38, 290, 1300, 1190),
                    (78, 310, 1210, 1120), (124, 220, 1240, 1240)]:
            yield folder / "Margini.pdf", page, box

    borders = folder / "Bordi.pdf"
    if borders.exists():
        for page in range(1, 7):
            for right in (1288, 1360):
                yield borders, page, (78, 310, right - 78, 1120)


    blanks = folder / "Vuoti.pdf"
    if blanks.exists():
        for page in range(1, 7):
            for right in (1288, 1360):
                yield blanks, page, (78, 310, right - 78, 1120)

    conflicts = folder / "Conflitti.pdf"
    if conflicts.exists():
        for page in range(1, 7):
            for right in (1288, 1360):
                yield conflicts, page, (78, 310, right - 78, 1120)

    columns = folder / "Colonne.pdf"
    if columns.exists():
        for page in range(1, 5):
            for right in (1288, 1360):
                yield columns, page, (78, 310, right - 78, 1120)

    vertical = folder / "Verticali.pdf"
    if vertical.exists():
        for page in range(1, 7):
            for box in [(145, 350, 1260, 1072), (38, 290, 1300, 1190),
                        (78, 310, 1210, 1120), (124, 220, 1240, 1240)]:
                yield vertical, page, box
        for name, page, edges in [("Gruppi", 1, (145, 290, 1338, 1422)),
                                  ("Margini", 2, (145, 350, 1405, 1422))]:
            for edge, change in itertools.product(range(4), (-1, 1)):
                adjusted = list(edges)
                adjusted[edge] += change
                x, y, right, bottom = adjusted
                yield folder / (name + ".pdf"), page, (x, y, right - x, bottom - y)


def check(binary, models, folder):
    env = dict(os.environ, RAYON_NUM_THREADS="1", RTEN_NUM_THREADS="1")
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp) / "crop"
        for pdf, page, box in readings(folder):
            x, y, w, h = map(str, box)
            subprocess.run(["pdftoppm", "-gray", "-singlefile", "-scale-to", "2100",
                            "-f", str(page), "-x", x, "-y", y, "-W", w, "-H", h,
                            pdf, base], check=True)
            result = subprocess.check_output(
                [binary, "--latin-child", models, base.with_suffix(".pgm"), "--slanet"],
                env=env,
            )
            text, grid, source, open_border, column_text, aligned_grid = json.loads(result)
            print(json.dumps(dict(pdf=pdf.name, page=page, box=box, text=text,
                                  grid=grid, aligned_grid=aligned_grid, column_text=column_text, open_border=open_border, source=source)))


if __name__ == "__main__":
    check(sys.argv[1], sys.argv[2], Path(sys.argv[3]))
