"""Mixed boundaries within one group. Run with an output PDF path."""
import sys
from gruppi import page


if __name__ == "__main__":
    # Monte Rosa has a value, Etna does not.
    peaks = page("Trebuchet MS.ttf", [201, 947], [
        (0, "Cima", "Quota"), (160, "Stella", "725"),
        (160, "Monte", "438"), (82, "Rosa", ""), (82, "Etna", ""),
        (160, "Vetta", "296"), (160, "Corno", "513"),
    ])
    # The second title has neither a room nor a seat count.
    shows = page("Tahoma.ttf", [164, 604, 1104], [
        (0, "Titolo", "Sala", "Posti"), (150, "Vento", "Alfa", "376"),
        (150, "Sole", "Beta", "825"), (76, "Luna", "", ""),
        (76, "piena", "", ""), (150, "Neve", "Gamma", "641"),
        (150, "Pioggia", "Delta", "592"),
    ])
    # Two wrapped items. Only the first has a count.
    items = page("Arial.ttf", [188, 893], [
        (0, "Merce", "Pezzi"), (155, "Pane", "964"),
        (80, "nero", ""), (80, "Riso", ""), (80, "rosso", ""),
        (155, "Burro", "257"), (155, "Sale", "682"), (155, "Olio", "315"),
    ])
    peaks.save(sys.argv[1], save_all=True, append_images=[shows, items], quality=96, title="")
