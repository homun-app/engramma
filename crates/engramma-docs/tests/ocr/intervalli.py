"""Held-out raster checks. Generate with Pillow on macOS and an output PDF path."""
import sys
from PIL import Image, ImageDraw, ImageFont

ROWS = [
    ["Comune", "Sportello", "Posti"],
    ["Parma", "Anagrafe", "315"],
    ["Torino", "Ufficio\ncentrale", "824"],
    ["Rimini", "Archivio", ""],
]


def page(rows, framed=False):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial.ttf", 50)
    xs = [136, 586, 1100, 1340]
    y = 380
    for row in rows:
        height = 204 if any("\n" in value for value in row) else 142
        for c, value in enumerate(row):
            if value == "←":
                continue
            end = c + 2 if row[c+1:c+2] == ["←"] else c + 1
            if framed:
                draw.rectangle((xs[c], y, xs[end], y+height), outline=40, width=4)
            draw.multiline_text((xs[c]+23, y+30), value, font=font, fill=0, spacing=18)
        y += height
    return image


if __name__ == "__main__":
    pages = [
        page(ROWS),
        page([["", "←", ""]] + ROWS, True),
        page(ROWS[:2] + [["Porto\nSanto", "Sala\nverde", "159"], ROWS[3]]),
        page(ROWS[:2] + [["Lucca", "", ""], ["Asti", "Tributi", "741"]]),
    ]
    pages[0].save(sys.argv[1], save_all=True, append_images=pages[1:], quality=96, title="")
