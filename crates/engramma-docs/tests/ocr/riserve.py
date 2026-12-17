"""Fresh layout and tight independent row control for spacing-based proposals."""
import sys
from PIL import Image, ImageDraw, ImageFont


def page(wrapped):
    im = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(im)
    font = ImageFont.truetype("/System/Library/Fonts/Supplemental/Tahoma.ttf", 44)
    # First page has a wrapped final column. Second has an independent
    # compact row (Aceri) with missing values at the same line pitch.
    rows = [(400, "Riserva", "Area", "Comune"),
            (552, "Ginepri", "482", "Latina"),
            (704, "Pini", "613", "Castel" if wrapped else "Pisa"),
            (782, "", "", "Forte") if wrapped else (782, "Aceri", "", ""),
            (934, "Faggi", "726", "Trento")]
    for y, *values in rows:
        for x, value in zip([165, 664, 1012], values):
            draw.text((x, y), value, font=font, fill=0)
    return im


if __name__ == "__main__":
    page(True).save(sys.argv[1], save_all=True, append_images=[page(False)], quality=96, title="")
