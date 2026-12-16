"""Two ruled tables with actual row spans, then two columns of running prose."""
import sys
from PIL import Image, ImageDraw, ImageFont


def table(left):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/" +
                              ("Verdana.ttf" if left else "Georgia.ttf"), 44)
    middle = 680 if left else 900
    for x in (180, middle, 1300):
        draw.line((x, 390, x, 1350), fill=60, width=4)
    for i in range(7):
        y = 390 + i * 160
        partial = i in ((2, 4) if left else (3, 4))
        draw.line((middle if partial and left else 180, y,
                   middle if partial and not left else 1300, y), fill=60, width=4)
    columns = (["Zona", "Levante", "", "Centro", "", "Ponente"],
               ["Misura", "382", "647", "521", "", "839"]) if left else (
               ["Stazione", "Faro", "Argine", "Diga", "Molo", "Baia"],
               ["Quota", "415", "762", "", "", "398"])
    for col, entries in enumerate(columns):
        for i, text in enumerate(entries):
            shift = 80 if text in ("Levante", "Centro") else 160 if text == "762" else 0
            draw.text(((220, middle + 40)[col], 470 + i * 160 + shift),
                      text, font=face, anchor="lm", fill=0)
    return image


def prose(stagger):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/Arial.ttf", 37)
    for x, lines in [(185, ["Quando il sole", "scende sul mare", "i pescatori tornano",
                           "a casa.", "Le reti restano", "sulla sabbia."]),
                     (815, ["Al tramonto", "le barche sono", "tutte in porto.",
                            "", "Le luci brillano", "sulle onde."])]:
        for y, line in zip([430, 602, 774, 860, 1032, 1204], lines, strict=True):
            draw.text((x, y + (stagger if x == 815 else 0)), line, font=face, fill=0)
    return image


def reserve(ruled):
    image = Image.new("L", (1500, 2100), 255)
    draw = ImageDraw.Draw(image)
    face = ImageFont.truetype("/System/Library/Fonts/Supplemental/Tahoma.ttf", 39)
    if ruled:
        for x in (194, 820, 1250):
            draw.line((x, 400, x, 1300), fill=80, width=5)
        for y in range(400, 1301, 150):
            draw.line((820 if y in (850, 1000) else 194, y, 1250, y), fill=80, width=5)
        columns = [["Serra", "Gialla", "", "Viola", "", "Rosa"],
                   ["Lotto", "347", "725", "819", "526", "964"]]
    else:
        columns = [["Tra i rami", "del bosco", "il sentiero", "si perde.", "Dopo la curva", "torna la luce."],
                   ["Sul colle", "un vecchio", "mulino ruota", "", "e il vento", "porta i semi."]]
    for x, column in zip((235, 862), columns, strict=True):
        ys = range(475, 1300, 150) if ruled else (475, 625, 775, 850, 1000, 1150)
        for y, text in zip(ys, column, strict=True):
            draw.text((x, y), text, font=face, anchor="lm", fill=0)
    return image


if __name__ == "__main__":
    table(True).save(sys.argv[1], save_all=True, append_images=[
        table(False), prose(0), prose(62), reserve(True), reserve(False)], quality=96, title="")
