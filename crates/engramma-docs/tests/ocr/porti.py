"""Generate two independent table layouts, each twice under different PDF rotations."""
from io import BytesIO
from pathlib import Path
import sys
from PIL import Image, ImageDraw, ImageFont
from genera import pdf

TABLES = [
    [["Porto", "Navi", "Ore"], ["Savona", "431", "86"], ["Ancona", "257", "34"]],
    [["Linea", "Corse", "Km", "Min"], ["Rosa", "59", "164", "78"], ["Viola", "28", "317", "95"]],
]


def image(index):
    rows = TABLES[index]
    canvas = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(canvas)
    font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Times New Roman.ttf", 50)
    width = 1200 // len(rows[0])
    for r, row in enumerate(rows):
        for c, value in enumerate(row):
            x, y = 150 + c * width, 420 + r * 160
            if not index:
                draw.rectangle((x, y, x + width, y + 160), outline=40, width=4)
            draw.text((x + 42, y + 46), value, font=font, fill=0)
    out = BytesIO()
    canvas.save(out, "JPEG", quality=94)
    return out.getvalue()


if __name__ == "__main__":
    matrices = [b"400 0 0 560 20 85", b"0 400 -560 0 580 85",
                b"-400 0 0 -560 420 645", b"0 -400 560 0 20 485"]
    attrs = [b"/Rotate %d /CropBox [20 85 %d %d]" %
             (angle, 580 if angle % 180 else 420, 485 if angle % 180 else 645)
             for angle in (0, 90, 180, 270)]
    pdf(Path(sys.argv[1]).resolve(), [b"q "+m+b" cm /I Do Q" for m in matrices],
        [image(i % 2) for i in range(4)], attrs)
