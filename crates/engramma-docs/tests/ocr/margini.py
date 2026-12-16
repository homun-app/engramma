"""Held-out borderless crops. Pass the output PDF path on macOS."""
import sys
from gruppi import page


if __name__ == "__main__":
    # A two-line cultivar and a distinct tree with no count.
    trees = page("Verdana.ttf", [232, 1002], [
        (0, "Pianta", "Numero"), (143, "Faggio", "834"),
        (143, "Pino", "672"), (72, "marittimo", ""), (72, "Abete", ""),
        (143, "Tiglio", "359"), (143, "Acero", "421"),
    ])
    # The close line continues the right-hand cell.
    lakes = page("Georgia.ttf", [265, 872], [
        (0, "Metri", "Lago"), (172, "684", "Garda"),
        (172, "953", "Lago"), (86, "", "Maggiore"),
        (172, "276", "Como"), (172, "518", "Orta"),
    ])
    # Negative control. A single-column reading list with no table.
    books = page("Verdana.ttf", [232], [
        (0, "Letture"), (143, "Romanzi"), (143, "Storie"),
        (72, "brevi"), (143, "Poesie"), (143, "Racconti"),
    ])
    # Reserve for the check after discovering the displaced value on p. 2.
    teams = page("Arial.ttf", [183, 921], [
        (0, "Punti", "Squadra"), (152, "327", "Tigri"),
        (152, "461", "Aquile"), (77, "", "dorate"),
        (152, "893", "Falchi"), (152, "752", "Lupi"),
    ])
    trees.save(sys.argv[1], save_all=True, append_images=[lakes, books, teams],
               quality=96, title="")
