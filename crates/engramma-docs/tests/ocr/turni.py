"""Final independent layout, after freezing line spacing and review choices."""
import sys
from PIL import Image, ImageDraw, ImageFont


def page(compact):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf", 52)
    # A two-line name on p. 1 versus two shifts, one with no count, on p. 2.
    for y, label, count in [(416, "Turno", "Presenze"), (580, "Mattina", "871"),
                            (744, "Sera" if compact else "Notte", "352"),
                            (831, "Alba" if compact else "festiva", ""),
                            (981, "Sabato", "476")]:
        draw.text((212, y), label, font=font, fill=0)
        draw.text((916, y), count, font=font, fill=0)
    return image


if __name__ == "__main__":
    page(False).save(sys.argv[1], save_all=True, append_images=[page(True)], quality=96, title="")
