"""Offline laboratory only. Pass output directory, binary, Latin models Unioni batch and --grid or --slanet."""
import json
from pathlib import Path
import subprocess
import sys
from PIL import Image, ImageDraw, ImageFont

SAMPLES = [
    [["Bacino", "Portata", "←"], ["↑", "Nord", "Sud"],
     ["Faro", "708", ""], ["Riva", "314", "862"]],
    [["Lotto", "Peso", "Prezzo"], ["Zolfo", "84", "12,78"],
     ["Iodio", "", "93,15"], ["Cloro", "63", "47,20"]],
]


def examples(path):
    pages = []
    font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial.ttf", 46)
    xs, ys = [130, 620, 960, 1370], [390, 510, 645, 795, 910]
    for rows in SAMPLES:
        page = Image.new("RGB", (1500, 2100), "white")
        draw = ImageDraw.Draw(page)
        draw.rectangle((130, 390, 1370, 910), outline="navy", width=4)
        for r, row in enumerate(rows):
            for c, value in enumerate(row):
                x, y = xs[c], ys[r]
                if value != "←":
                    draw.line((x, y, x, ys[r+1]), fill="navy", width=4)
                if value != "↑":
                    draw.line((x, y, xs[c+1], y), fill="navy", width=4)
                if value not in ("←", "↑"):
                    draw.text((x+44, y+31), value, font=font, fill="black")
        pages.append(page)
    pages[0].save(path, save_all=True, append_images=pages[1:], quality=96, title="")
    return [[dict(rows=rows, box=[130/1500, 390/2100, 1370/1500, 910/2100],
                  heads=2-i)] for i, rows in enumerate(SAMPLES)]


def score(expected, grid):
    def structure(rows):
        return [[v if v in ("↑", "←") else "" for v in row] for row in rows]

    rows = grid or []
    numbers = [(r, c, v) for r, row in enumerate(expected)
               for c, v in enumerate(row) if v[:1].isdigit()]
    return dict(shape=structure(rows) == structure(expected), complete=rows == expected,
                exact=sum(r < len(rows) and c < len(rows[r]) and rows[r][c] == v
                          for r, c, v in numbers), total=len(numbers))


def check(pdf, refs, out, binary, models, engine):
    for n, items in enumerate(refs, 1):
        for item in items:
            if not item["rows"]:
                continue
            expected = [[{"*": "←", "^": "↑", "_": ""}.get(v, v) for v in row]
                        for row in item["rows"]]
            for margin in (0, 40, -16):
                x, y, a, b = [round(v*d) for v, d in zip(item["box"], [1500, 2100]*2)]
                base = out / f"{pdf.stem}-{n}-{y}-{margin}"
                subprocess.run(["pdftoppm", "-gray", "-singlefile", "-scale-to", "2100",
                                "-f", str(n), "-x", str(x-margin), "-y", str(y-margin),
                                "-W", str(a-x+2*margin), "-H", str(b-y+2*margin), pdf, base], check=True)
                result = subprocess.run([binary, "--latin-child", models, base.with_suffix(".pgm"),
                                         engine], capture_output=True, check=True)
                text, grid, source, open_border, column_text, aligned_grid = json.loads(result.stdout)
                print(json.dumps(dict(case=base.name, margin=margin, expected=expected,
                                      headers=item["heads"], text=text, grid=grid, aligned_grid=aligned_grid, column_text=column_text, open_border=open_border, source=source,
                                      metrics=score(expected, grid),
                                      time=result.stderr.decode().strip()), ensure_ascii=False), flush=True)


if __name__ == "__main__":
    out, binary, models, batch = map(Path, sys.argv[1:5])
    engine = sys.argv[5]
    if engine not in ("--grid", "--slanet"):
        raise ValueError(engine)
    out.mkdir()
    pdf = out / "Bacini.pdf"
    refs = examples(pdf)
    check(batch / "Unioni.pdf", json.loads((batch / "refs.json").read_text())[-10:], out, binary, models, engine)
    check(pdf, refs, out, binary, models, engine)
