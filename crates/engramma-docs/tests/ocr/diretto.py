"""Direct TSV experiment on the lab fixtures only."""
from astensione import proposal
from pathlib import Path
import re
import subprocess


def original(box, rotate):
    """Undo clockwise correction on normalized top-left coordinates."""
    a, b, c, d = box
    for _ in range(rotate // 90):
        a, b, c, d = b, 1-c, d, 1-a
    assert 0 <= a < c <= 1 and 0 <= b < d <= 1
    return [round(x, 4) for x in (a, b, c, d)]


def parse(tsv, scores=None, tokens=None):
    lines = {}
    for row in tsv.splitlines()[1:]:
        level, page, block, para, line, _, x, y, w, h, score, text = row.split("\t", 11)
        if level == "1":
            width, height = int(w), int(h)
        if level != "5" or not text.strip():
            continue
        x, y, w, h = map(int, (x, y, w, h))
        if tokens is not None:
            tokens.append((text.strip(), float(score), h/height))
        if scores is not None:
            token = text.strip()
            scores[token] = float(score) if token not in scores else None
        lines.setdefault((page, block, para, line), []).append(
            (text.strip(), x/width, y/height, (x+w)/width, (y+h)/height))
    return list(lines.values())


def bounds(words):
    return [fn(w[i] for w in words) for i, fn in enumerate((min, min, max, max), 1)]


def structure(lines, rotate):
    # Large horizontal gaps mark cells. Require three consecutive rows
    # with aligned columns before interpreting a header and data.
    rows = []
    for line in lines:
        cells = []
        for i, word in enumerate(line):
            if not i or word[1] - line[i-1][3] > .04:
                cells.append([word[1], word[0]])
            else:
                cells[-1][1] += " " + word[0]
        rows.append(cells)
    drafts = []
    i = 0
    while i < len(rows):
        cells = rows[i]
        end = i+1
        if len(cells) >= 3:
            while end < len(rows) and len(rows[end]) == len(cells) and all(
                    abs(a[0]-b[0]) < .05 for a, b in zip(cells, rows[end])):
                end += 1
        if end-i >= 3:
            table = ["| " + " | ".join(c[1] for c in r) + " |" for r in rows[i:end]]
            table.insert(1, "| " + " | ".join(["---"] * len(cells)) + " |")
            text = "\n".join(table)
        else:
            end = i+1
            text = (": " if len(cells) == 2 else " ").join(c[1] for c in cells)
        drafts.append((text, original(bounds(sum(lines[i:end], [])), rotate)))
        i = end
    return drafts


def recognize(part, measure, run):
    image = part+".png"
    preview = "preview-"+part+".png"
    run("magick", image, "-resize", "900", preview)
    stem = "direct-"+part
    costs = []
    try:
        costs.append(measure("tesseract", image, stem, "-l", "osd", "--psm", "0"))
        osd = Path(stem+".osd").read_text()
        rotate = int(re.search(r"Rotate: (\d+)", osd)[1])
        confidence = float(re.search(r"Orientation confidence: ([\d.]+)", osd)[1])
    except subprocess.CalledProcessError as error:
        if b"Too few characters" not in error.stderr:
            raise
        rotate, confidence = 0, None
        costs.append(error.cost)
    assert rotate in (0, 90, 180, 270)
    if rotate:
        costs.append(measure("magick", image, "-rotate", str(rotate), stem+".png"))
        image = stem+".png"
    costs.append(measure("tesseract", image, stem, "-l", "ita+eng", "--psm", "6", "tsv"))
    scores = {}
    tokens = []
    lines = parse(Path(stem+".tsv").read_text(), scores, tokens)
    words = [(w[0], original(w[1:], rotate)) for line in lines for w in line]
    return dict(raw="\n".join(" ".join(w[0] for w in line) for line in lines),
                proposal=proposal(tokens), scores=scores, words=words, preview=preview, rotate=rotate, confidence=confidence,
                ms=sum(c[0] for c in costs), rss=max(c[1] for c in costs)), structure(lines, rotate)
