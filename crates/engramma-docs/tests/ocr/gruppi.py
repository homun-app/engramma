"""Three independent layouts. Keep line breaks in names, blanks in distinct rows."""
import sys
from PIL import Image, ImageDraw, ImageFont


def page(font, xs, rows):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/" + font, 48)
    y = 410
    for gap, *cells in rows:
        y += gap
        for x, text in zip(xs, cells, strict=True):
            draw.text((x, y), text, font=face, fill=0)
    return image


if __name__ == "__main__":
    # One three-line destination, then two towns with only one measured distance.
    routes = page("Trebuchet MS.ttf", [201, 947], [
        (0, "Meta", "Distanza"), (160, "Milano", "725"),
        (160, "San", "438"), (82, "Pietro", ""), (82, "Terme", ""),
        (160, "Bari", "296"), (82, "Lecce", ""), (160, "Roma", "513"),
    ])
    # Two distinct events, then a single venue in the second column.
    events = page("Tahoma.ttf", [164, 604, 1104], [
        (0, "Evento", "Sede", "Posti"), (150, "Danza", "Teatro", "376"),
        (150, "Musica", "Arena", "825"), (76, "Canto", "", ""),
        (150, "Mostra", "Palazzo", "641"), (76, "", "delle", ""),
        (76, "", "Arti", ""), (150, "Yoga", "Parco", "592"),
    ])
    # The first data row doubles as the spacing anchor and wraps twice.
    stock = page("Arial.ttf", [188, 893], [
        (0, "Articolo", "Pezzi"), (155, "Carta", "964"),
        (80, "da", ""), (80, "forno", ""), (155, "Latte", "257"),
        (80, "Pane", ""), (155, "Sale", "682"), (155, "Olio", "315"),
    ])
    routes.save(sys.argv[1], save_all=True, append_images=[events, stock], quality=96, title="")
