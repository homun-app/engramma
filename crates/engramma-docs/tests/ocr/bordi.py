"""Descriptive tables (closed, partial, unruled), numbered prose and a reserve pair."""
import sys
from PIL import Image, ImageDraw, ImageFont


def page(kind):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf", 39)
    columns = [
        ["Tipo di legno", "Abete bianco", "Pino nero", "Acero rosso", "Faggio comune", "Olmo campestre"],
        ["Uso prevalente", "Travi portanti", "Pali da esterno", "Mobili da sala", "Sedie da cucina", "Porte interne"],
    ]
    if kind in ("closed", "partial", "reserve"):
        for x in (160, 735, 1320):
            end = 825 if kind == "partial" and x == 1320 else 1320
            draw.line((x, 420, x, end), 65, 5)
        for y in range(420, 1321, 150):
            draw.line((160, y, 1320, y), 65, 5)
    if kind == "reserve":
        columns = [["Nome del prato", "Cima verde", "Piano alto", "Bosco fitto", "Costa lunga", "Valle stretta"],
                   ["Colore dei fiori", "Rosso vivo", "Blu chiaro", "Giallo oro", "Verde tenue", "Rosa antico"]]
    if kind == "numbered":
        columns = [["1. Al mattino", "si apre il cancello", "e si entra", "nel cortile.", "2. La sera", "si torna a casa."],
                   ["3. Dopo la cena", "si chiude la porta", "e si spengono", "le luci.", "4. Di notte", "tutto tace."]]
    if kind == "dates":
        columns = [["Nel 1840", "il piccolo borgo", "aveva un ponte", "di legno.", "Le piogge", "lo distrussero."],
                   ["Nel 1852", "i nuovi abitanti", "ne costruirono", "uno in pietra.", "Il ponte", "esiste ancora."]]
    for x, column in zip((205, 780), columns, strict=True):
        for i, text in enumerate(column):
            draw.text((x, 495 + i * 150), text, font=face, anchor="lm", fill=0)
    return image


if __name__ == "__main__":
    page("closed").save(sys.argv[1], save_all=True, quality=96, title="",
                        append_images=[page(k) for k in ("partial", "plain", "numbered", "reserve", "dates")])
