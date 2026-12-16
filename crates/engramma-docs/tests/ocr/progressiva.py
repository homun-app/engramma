"""Frozen one-line trials. No selection by reference or by split."""
import json
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor

from astensione import proposal
from diretto import parse, structure
from genera import pdf, scan
from recupero import decide

SETS = {
    "Sviluppo": ("Glicine", "582904", "Porto 318", "granite:"),
    "Verifica": ("Quercia", "736152", "Faro 926", "rose:"),
}
AXES = {
    "Risoluzione %": ([50, 25, 15, 8], lambda v: ["-resize", f"{v}%", "-resize", "1500x2100!"]),
    "Sfocatura σ px": ([1, 2, 4, 6], lambda v: ["-blur", f"0x{v}"]),
    "Contrasto residuo %": ([30, 10, 3, 1], lambda v: ["-fill", "white", "-colorize", f"{100-v}%"]),
    "Qualità JPEG": ([60, 25, 10, 2], lambda v: ["-quality", str(v)]),
}


def levels():
    yield "Base", 0, "Originale", []
    for axis, (values, options) in AXES.items():
        for i, v in enumerate(values, 1):
            yield axis, i, str(v), options(v)


def read(image, stem, psm, measure):
    costs = []
    if psm == 7:
        costs.append(measure("magick", image, "-auto-level", "-unsharp", "0x4+3+0", stem+".png"))
        image = stem+".png"
    costs.append(measure("tesseract", image, stem, "-l", "ita+eng", "--psm", str(psm), "tsv"))
    tokens = []
    lines = parse(Path(stem+".tsv").read_text(), tokens=tokens)
    raw = " ".join(w[0] for line in lines for w in line)
    return dict(raw=raw, ms=sum(t for t, _ in costs), rss=max(m for _, m in costs)), proposal(tokens), structure(lines, 0)


def evaluate_series(run, measure, ingest, cli, seed):
    groups, manifest = [], {}

    def process(job):
        path, page = job
        stem = f"{path.stem}-{page}"
        render = measure("pdftoppm", "-singlefile", "-scale-to", "2100", "-f", str(page), "-png", path, stem)
        first, evidence, a = read(stem+".png", stem+"a", 6, measure)
        second, _, b = read(stem+".png", stem+"b", 7, measure)
        action = decide(first["raw"], second["raw"])
        if action == "primo":
            action = evidence["action"]
        return dict(page=page, render=render, first=first, second=second, action=action,
                    both=evidence["both"], peak=evidence["peak"]), a, b

    for split, samples in SETS.items():
        for n, sample in enumerate(samples):
            path = Path(f"{split}-{n+1}.pdf")
            expected = "" if sample.endswith(":") else sample
            source = (["xc:white", "-font", "/System/Library/Fonts/Menlo.ttc", "-pointsize",
                       "38", "-annotate", "+200+800", sample] if expected else
                      [sample, "-resize", "1500x2100!"])
            grid = list(levels())
            images = [run("magick", "-size", "1500x2100", *source, "-colorspace", "Gray",
                          "-quality", "95", *opts, "jpg:-") for _, _, _, opts in grid]
            pdf(path.absolute(), [scan]*len(grid), images)
            doc = ingest(path)
            assert not doc["passages"]
            group = dict(split=split, expected=expected, label=sample, source=doc["document"]["id"], rows=[])
            groups.append(group)
            for key in ("first", "second"):
                title = f"TSV-{key}-{path.name}"
                Path(title).write_bytes(path.read_bytes()+f"% {key}\n".encode())
                group[key] = title
                manifest[title] = {}
            with ThreadPoolExecutor(max_workers=3) as pool:
                for level, (row, a, b) in zip(grid, pool.map(process, [(path, i+1) for i in range(len(grid))])):
                    row.update(axis=level[0], level=level[1], value=level[2])
                    group["rows"].append(row)
                    manifest[group["first"]][row["page"]] = a
                    manifest[group["second"]][row["page"]] = b
            print(path, flush=True)
    Path("drafts.json").write_text(json.dumps(manifest))
    assert b"1 passed" in run(seed, "--ignored", "--exact", "docs::ingest::seed_ocr_lab")
    citations(groups, ingest, cli)


def citations(groups, ingest, cli):
    for group in groups:
        path = Path(group["first"].removeprefix("TSV-first-"))
        assert not ingest(path)["passages"]
        query = group["expected"]
        hits = cli("search", query, "--mode", "text", "--k", "50")["hits"] if query else []
        for key in ("first", "second"):
            target = ingest(Path(group[key]))["document"]["id"]
            group[key] = target
            for row in group["rows"]:
                for hit in hits:
                    cite = hit.get("cite")
                    if (cite and cite["document_id"] == target and cite["page"] == row["page"]
                            and query.casefold() in hit["note"]["body"].split("## Relations")[0].casefold()):
                        row[key]["cite"] = hit["note"]["id"]
                        break
    Path("results.json").write_text(json.dumps({"series": groups}, ensure_ascii=False))


def counts(groups):
    from collections import Counter

    totals = Counter()
    for group in groups:
        expected = group["expected"]
        for row in group["rows"]:
            a, b = row["first"], row["second"]
            action = row["action"]
            totals[action] += 1
            if not expected:
                totals["negative"] += 1
                totals["noise1"] += bool(a["raw"])
                totals["noise2"] += bool(b["raw"])
                totals["new_noise"] += not a["raw"] and bool(b["raw"])
                totals["FP"] += action == "mantieni"
                totals["negative_reviews"] += action == "rivedi"
                continue
            totals["positive"] += 1
            x, y = a["raw"] == expected, b["raw"] == expected
            totals["first"] += x
            totals["second"] += y
            totals["empty"] += not a["raw"]
            totals["recover"] += not x and y
            totals["from_empty"] += not a["raw"] and y
            totals["damage"] += x and not y
            totals["FN"] += action == "astieni"
            totals["wrong_kept"] += action == "mantieni" and not x
            totals["cite1"] += bool(a.get("cite"))
            totals["cite2"] += bool(b.get("cite"))
    return dict(totals)


if __name__ == "__main__":
    from statistics import median
    import sys

    groups = json.load(sys.stdin)["series"]
    for split in SETS:
        subset = [g for g in groups if g["split"] == split]
        print(split, counts(subset))
        for axis in ["Base", *AXES]:
            rows = [r for g in subset for r in g["rows"] if r["axis"] == axis]
            print(axis, [sum(r["level"] == i and r["first"]["raw"] == g["expected"]
                             for g in subset if g["expected"] for r in g["rows"] if r["axis"] == axis)
                         for i in sorted({r["level"] for r in rows})])
        rows = [r for g in subset for r in g["rows"]]
        for key in ("first", "second"):
            print(key, median(r[key]["ms"] for r in rows), max(r[key]["rss"] for r in rows))
        print("render", median(r["render"][0] for r in rows), max(r["render"][1] for r in rows))
