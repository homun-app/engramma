"""Fresh validation set. Boxes sent to the simulated selector contain no text."""

import json
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image, ImageDraw, ImageFont

PAGES = [
    [("grid", "Porto Tonnellate;Savona 763;Ancona 214;Livorno 589")],
    [("form", "Pratica 518;Protocollo 964;Sportello 327;Interno 861")],
    [
        ("form", "Archivio Fano;Codice 624;Anno 2019"),
        ("grid", "Zona Casse Peso;Delta 39 127;Sigma 64 382"),
    ],
    [
        ("grid", "Mese Resi Ordini;Luglio 17 268;Agosto 45 693"),
        ("bare", "Colore Litri;Indaco 156;Ambra 783;Avorio 621"),
    ],
    [("complex", "Materia Misure *;^ Lordo Netto;Tiglio 814 762;Mogano 659 498")],
    [("grid", "Settore Via Ore;Est Iris 96;^ Giglio 52;Ovest Rosa 37")],
    [("bare", "Film Durata;Orione 142;Sirio 118;Vega 109")],
    [("plainform", "Fascicolo 187;Unita 725;Piano 14;Stanza 803")],
    [("tilt", "Frutto Kg Prezzo;Pera 86 13,75;Pesca 62 45,81;Mela 37 29,65")],
    [
        ("grid", "Lotto Pezzi;Giada 763;Corallo 469"),
        ("form", "Numero 269;Filiale Bari;Anno 2025"),
    ],
]


CHECK = [
    [("grid", "Museo Visite Incassi;Opale 357 6248;Onice 128 3751;Berillo 463 8136")],
    [("form", "Tessera 417;Ufficio Prato;Stato Attivo;Rinnovo 2028")],
    [("complex", "Reparto Turni *;^ Alba Sera;Taglio 37 26;Forno 82 59")],
    [("bare", "Tratta Minuti;Biella 175;Asti 284;Cuneo 391")],
    [
        ("grid", "Classe Voce Costo;Legni Acero 792;^ Pino 145;Metalli Rame 681"),
        ("plainform", "Socio 981;Sede Lodi;Piano 31"),
    ],
    [("plainform", "Autore Lucia;Opera Alba;Anno 1974")],
    [
        ("form", "Domanda 482;Revisore Luca;Unita 79"),
        ("bare", "Attrezzo Ore;Pinza 163;Lima 259"),
    ],
    [("grid", "Tipo Entrate Uscite;Cacao 71 _;Miele 43 12;Pepe 18 24")],
    [
        ("grid", "Corso Posti;Danza 48;Canto 67"),
        ("grid", "Sala File Sedie;Blu 25 391;Verde 18 254"),
    ],
    [("tilt", "Isola Ospiti Notti;Elba 173 528;Capri 142 695;Procida 267 781")],
]


def render(page, index, check=False):
    image = Image.new("RGB", (1500, 2100), "white")
    draw = ImageDraw.Draw(image)
    face = "Georgia" if check else "Verdana"
    font = ImageFont.truetype(f"/System/Library/Fonts/Supplemental/{face}.ttf", 43)
    origin = 95 if check else 150
    text = ["Bollettino annuale" if check else "Riepilogo del deposito"]
    draw.text((130, 120), text[0], font=font, fill="black")
    refs = []
    for y, (kind, content) in zip([520, 1340] if check else [380, 1220], page):
        rows = [r.split() for r in content.split(";")]
        width, height = 1200 // len(rows[0]), 127 if check else 158
        for i, row in enumerate(rows):
            text.append(" ".join(v for v in row if v not in ("*", "^", "_")))
            for j, v in enumerate(row):
                if v in ("*", "^"):
                    continue
                x, t = origin + width * j, y + height * i
                dx = width * (1 + (row[j + 1 : j + 2] == ["*"]))
                dy = height * (1 + (i + 1 < len(rows) and rows[i + 1][j] == "^"))
                if kind not in ("bare", "plainform"):
                    draw.rectangle(
                        (x, t, x + dx, t + dy),
                        outline="#638073" if check else "#304659",
                        width=4,
                    )
                draw.text(
                    (x + 38, t + dy // 2 - 28),
                    "" if v == "_" else v,
                    font=font,
                    fill="black",
                )
        end = y + height * len(rows)
        corners = np.float32([[150, y], [1350, y], [1350, end], [150, end]])
        corners[:, 0] += origin - 150
        if kind == "tilt":
            dest = corners + np.float32([[50, 70], [-18, -20], [-75, 49], [35, -26]])
            image = Image.fromarray(
                cv2.warpPerspective(
                    np.asarray(image),
                    cv2.getPerspectiveTransform(corners, dest),
                    image.size,
                    borderValue=(255,) * 3,
                )
            )
            corners = dest
        box = np.r_[corners.min(0), corners.max(0)] / [1500, 2100, 1500, 2100]
        refs.append(
            dict(
                rows=[] if kind.endswith("form") else rows,
                box=box.tolist(),
                heads=2 if kind == "complex" else 1,
            )
        )
    return image, refs, "\n".join(text)


def prepare(old, check=False):
    home = Path.home()
    assert home.name.startswith("lab.") and not (home / "Regioni.pdf").exists()
    cases, refs = [json.loads((old / f).read_text()) for f in ("cases.json", "refs.json")]
    if not check:
        cases = cases[4:]
        refs = [[r] for r in refs[4:]]
        for c in cases:
            c[-1] = "Sviluppo"
    images = []
    pdf = home / ("Unioni.pdf" if check else "Regioni.pdf")
    assert not pdf.exists()
    for i, page in enumerate(CHECK if check else PAGES, 1):
        image, labels, text = render(page, i, check)
        images.append(image)
        refs.append(labels)
        cases.append([str(pdf), i, str(home / f"r-{i:02}.png"), 0, text, pdf.stem])
    images[0].save(
        pdf,
        title="",
        save_all=True,
        append_images=images[1:],
        quality=92,
        resolution=180,
    )
    subprocess.check_call(["pdftoppm", "-scale-to", "2100", "-png", pdf, home / "r"])
    selection = {
        c[2]: [r["box"] for r in rs if r["rows"]]
        for c, rs in zip(cases, refs, strict=True)
    }
    for key, data in dict(cases=cases, refs=refs, selection=selection).items():
        (home / (key + ".json")).write_text(json.dumps(data))


if __name__ == "__main__":
    prepare(Path(sys.argv[1]), "--spans" in sys.argv)
