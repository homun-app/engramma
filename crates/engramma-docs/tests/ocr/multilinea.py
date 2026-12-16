"""Independent raster tables for manual checks of wrapped labels and missing values."""
import sys
from PIL import Image, ImageDraw, ImageFont

TABLES = [
    [["Deposito", "Scorte", "Resi"], ["Ponte\nVerde", "672", "38"], ["Prato", "519", "24"]],
    [["Servizio", "Costo"], ["Pulizia", "415"], ["Trasporto\nlocale", "892"], ["Verifica", ""]],
]


def page(rows, ruled):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Verdana.ttf", 46)
    xs = [120, 680, 1040, 1360] if len(rows[0]) == 3 else [120, 850, 1360]
    y = 380
    for row in rows:
        height = 190 if "\n" in row[0] else 135
        for c, value in enumerate(row):
            if ruled:
                draw.rectangle((xs[c], y, xs[c+1], y+height), outline=72, width=4)
            draw.multiline_text((xs[c]+38, y+28), value, font=font, fill=0, spacing=20)
        y += height
    return image


if __name__ == "__main__":
    pages = [page(rows, True) for rows in TABLES] + [page(TABLES[1], False)]
    # Held back until after the line grouping adjustment.
    pages.append(page([["Percorso", "Metri", "Ore"], ["Valle", "743", "15"],
                       ["Lago\nAlto", "286", "32"], ["Monte", "597", "64"]], True))
    pages[0].save(sys.argv[1], save_all=True, append_images=pages[1:], quality=96, title="")
