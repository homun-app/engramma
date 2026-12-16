"""Forced retries on single-page synthetic controls. No reference in the policy."""
from pathlib import Path

from astensione import proposal
from diretto import parse, structure


def decide(first, second):
    if first:
        return "primo"
    return "rivedi" if second else "astieni"


def retries(part, first, measure):
    rotate = first["rotate"]
    source = ("direct-" if rotate else "") + part + ".png"
    for label, psm, options in [
        ("Riga singola", 7, []),
        ("Contrasto", 6, ["-auto-level"]),
        ("Ingrandimento 2×", 6, ["-resize", "200%"]),
        ("Contrasto e nitidezza su riga", 7, ["-auto-level", "-unsharp", "0x4+3+0"]),
    ]:
        stem = f"retry-{label.split()[0]}-{psm}-{part}"
        image = source
        costs = []
        if options:
            image = stem + ".png"
            costs.append(measure("magick", source, *options, image))
        costs.append(measure("tesseract", image, stem, "-l", "ita+eng", "--psm", str(psm), "tsv"))
        tokens = []
        lines = parse(Path(stem + ".tsv").read_text(), tokens=tokens)
        raw = "\n".join(" ".join(w[0] for w in line) for line in lines)
        yield dict(label=f"{label} · PSM {psm}", raw=raw, proposal=proposal(tokens),
                   decision=decide(first["raw"], raw), ms=sum(t for t, _ in costs),
                   rss=max(m for _, m in costs)), structure(lines, rotate)


def compare(results):
    """Reference-only summary. Forced runs include non-empty controls."""
    from statistics import median

    groups = {}
    for page in results:
        if page["mode"] != 6:
            continue
        first = page["direct"]
        for retry in first.get("retries", []):
            groups.setdefault(retry["label"], []).append((page["expected"], first["raw"], retry))
    for label, rows in groups.items():
        negative = [r for expected, _, r in rows if not expected]
        missed = [r for expected, first, r in rows if expected and not first]
        clean = [r for expected, first, r in rows if expected and first]
        print(label, len(rows), "ms mediana", median(r["ms"] for _, _, r in rows),
              "MiB max", max(r["rss"] for _, _, r in rows))
        print("Recuperi esatti", sum(r["error"] == 0 for r in missed), "/", len(missed),
              "controlli positivi esatti", sum(r["error"] == 0 for r in clean), "/", len(clean))
        print("Negativi con rumore", sum(bool(r["raw"]) for r in negative), "/", len(negative),
              "di cui nuovi", sum(not e and not f and bool(r["raw"]) for e, f, r in rows),
              "sopra entrambe le soglie", sum(bool(r["proposal"]["both"]) for r in negative))
        for expected, first, retry in rows:
            if not first or not expected:
                print(retry["copy"], repr(retry["raw"]), retry["decision"],
                      retry["proposal"]["peak"], retry["proposal"]["both"],
                      retry["ms"], retry["rss"], list(retry.get("queries", {})))


if __name__ == "__main__":
    import json
    import sys

    compare(json.load(sys.stdin))
