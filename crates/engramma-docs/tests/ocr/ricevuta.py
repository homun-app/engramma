"""Known values and layout for the second family of synthetic pages."""
from pathlib import Path

from genera import pdf, scan

FIELDS = [("Ricevuta", "LAGUNA583"), ("Data", "17/09/2026"), ("Cassa", "Borea")]
TABLE = [
    ("Articolo", "Pezzi", "Prezzo", "Importo"),
    ("Tazza", "12", "3,25", "39,00"),
    ("Vaso", "7", "11,80", "82,60"),
    ("Piatto", "18", "2,05", "36,90"),
]
TOTAL = ("Totale", "158,50")
LINES = [*FIELDS, *TABLE, TOTAL]
EXPECTED = "\n".join(" ".join(row) for row in LINES)
QUERIES = ("LAGUNA583", "17/09/2026", "Borea", "Vaso", "Piatto", "158,50")
COLUMNS = (120, 575, 875, 1180)
BASELINES = (230, 365, 500, 760, 910, 1060, 1210, 1500)


def positions(row):
    return COLUMNS if len(row) == 4 else (120, 1180 if row == TOTAL else 875)


def generate(run):
    args = ["magick", "-size", "1500x2100", "xc:white", "-font",
            "/System/Library/Fonts/Supplemental/Arial.ttf", "-pointsize", "54"]
    for row, y in zip(LINES, BASELINES):
        for word, x in zip(row, positions(row)):
            args.extend(["-annotate", f"+{x}+{y}", word])
    image = run(*args, "-colorspace", "Gray", "png:-")
    jpg = run("magick", "png:-", "jpg:-", data=image)
    pdf(Path.cwd()/"ricevuta.pdf", [scan], jpg)
    # Invisible native layer repeats one visible field and adds unique metadata.
    layer = b" BT /F 21 Tf 3 Tr 48 748 Td (Ricevuta) Tj 302 0 Td (LAGUNA583) Tj ET" \
            b" BT /F 18 Tf 3 Tr 48 100 Td (Archivio Olmo) Tj ET"
    pdf(Path.cwd()/"ricevuta-livello.pdf", [scan+layer], jpg)
    for name, corners, scale in [
        ("foto", "120,140 1400,90 45,1990 1460,1960", "65%"),
        ("obliqua", "270,80 1340,245 20,1800 1450,2080", "42%"),
    ]:
        transform = " ".join(f"{a} {b}" for a, b in zip(
            ["0,0", "1500,0", "0,2100", "1500,2100"], corners.split()))
        photo = run("magick", "png:-", "-virtual-pixel", "background", "-background",
                    "gray55", "-distort", "Perspective", transform, "(", "-size",
                    "1500x2100", "gradient:gray65-white", ")", "-compose", "Multiply",
                    "-composite", "-resize", scale, "-blur", "0x0.8", "-resize",
                    "1500x2100!", "-colorspace", "Gray", "-quality", "55", "jpg:-", data=image)
        pdf(Path.cwd()/f"ricevuta-{name}.pdf", [scan], photo)


def assess(text, partial):
    """Score indexed content. Keep lost structure distinct from wrong values."""
    rows = [[cell.strip() for cell in line.strip("|").split("|")]
            for line in text.splitlines() if line.startswith("|") and "---" not in line]
    tokens = text.replace("|", " ").replace("---", " ").replace(":", " ").split()
    errors = []
    for key, value in [*FIELDS, TOTAL]:
        if not any(pair == (key, value) for pair in zip(tokens, tokens[1:])):
            errors.append(f"Campo atteso · {key} {value}")
    if len(rows) != len(TABLE) or any(len(row) != 4 for row in rows):
        errors.append("Tabella assente o incompleta")
        for row in TABLE[1:]:
            if not any(tuple(tokens[i:i+4]) == row for i in range(len(tokens))):
                if row[0] not in tokens:
                    errors.append("Articolo non trovato · " + row[0])
                errors.append("Riga attesa · " + " ".join(row))
    else:
        for expected, row in zip(TABLE, rows):
            for col, want, got in zip(TABLE[0], expected, row):
                if want != got:
                    errors.append(f"{expected[0]} · {col} · {got} invece di {want}")
    if partial:
        for word in ("LAGUNA583", "Olmo"):
            if tokens.count(word) != 1:
                errors.append(f"{word} · {tokens.count(word)} occorrenze invece di 1")
    labels = [r[0] for r in LINES]
    order = [t for t in tokens if t in labels] == labels
    if not order:
        errors.append("Etichette mancanti, ripetute o fuori ordine")
    # All nine numeric tokens in this fixture are distinct. Presence alone
    # does not establish row association, checked separately above.
    numbers = [value for row in TABLE[1:] for value in row[1:]]
    return dict(errors=errors, order=order, quantities=sum(tokens.count(row[1]) == 1 for row in TABLE[1:]),
                amounts=sum(tokens.count(value) == 1 for value in numbers if "," in value))
