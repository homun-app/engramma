"""macOS lab, synthetic fixtures only. Run via scripts/ocr-lab.sh."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

import ricevuta
from recupero import retries
from controlli import check
from diretto import recognize
from genera import base, pdf, rows, scan

if not Path.home().name.startswith("lab.") or any(Path.home().iterdir()):
    sys.exit("Run scripts/ocr-lab.sh with a fresh temporary HOME")
binary = sys.argv[1]
root = Path.home() / "root"
os.chdir(Path.home())


def run(*args, data=None):
    return subprocess.check_output(args, input=data, timeout=30)


def cli(*args):
    if args[0] == "search":
        return json.loads(subprocess.check_output([binary, "--root", root, "--json", *args], stderr=subprocess.PIPE, timeout=30))
    return json.loads(run(binary, "--root", root, "--json", *args))


def ingest(path):
    if not (root/"blobs").exists() or not any(d["title"] == path.name for d in cli("docs", "list")["documents"]):
        cli("docs", "add", "--no-embed", path)
    doc = next(d for d in cli("docs", "list")["documents"] if d["title"] == path.name)
    blob = root / "blobs" / doc["hash"]
    assert path.read_bytes() == blob.read_bytes()
    return cli("docs", "show", doc["id"])


def measure(*args):
    start = time.monotonic()
    proc = subprocess.run(["/usr/bin/time", "-l", *args],
                           stderr=subprocess.PIPE, timeout=30)
    stats = proc.stderr
    rss = int(re.search(rb"(\d+)\s+maximum resident", stats)[1])
    cost = round(1000 * (time.monotonic() - start)), round(rss / 2**20, 1)
    if proc.returncode:
        error = subprocess.CalledProcessError(proc.returncode, args, stderr=stats)
        error.cost = cost
        raise error
    return cost


def cer(expected, actual):
    """Levenshtein on case-sensitive characters after whitespace normalization."""
    a, b = (" ".join(t.split()) for t in (expected, actual))
    if not a:
        return None
    costs = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        prev, costs = costs, [i]
        for j, y in enumerate(b, 1):
            costs.append(min(prev[j]+1, costs[-1]+1, prev[j-1]+(x != y)))
    return round(100 * costs[-1] / len(a), 1)


# Label and rendering instructions are never passed to the TSV decision.
CONTROLS = {
    "bianca": ("", ["xc:white"]),
    "foto": ("", ["rose:", "-resize", "1500x2100!"]),
    "rosa-dettaglio": ("", ["rose:", "-crop", "32x32+14+6", "+repage", "-resize", "1500x2100!"]),
    "granito": ("", ["granite:", "-resize", "1500x2100!"]),
    "diagramma": ("", ["xc:white", "-stroke", "black", "-strokewidth", "6", "-fill", "none",
                       "-draw", "rectangle 200,400 1300,1600 circle 750,1000 750,600 line 200,400 1300,1600"]),
    "foglio-sporco": ("", ["gradient:white-gray85", "-fill", "gray45",
                           "-draw", "circle 400,500 405,505 circle 600,700 608,708 line 75,0 75,2000"]),
}
for name, text, size, effects in [
    ("parola", "Larice", 55, []),
    ("breve", "Saldo pagato", 42, []),
    ("numeri", "407215", 52, []),
    ("cifra", "7", 52, []),
    ("grande", "42", 420, []),
    ("sbiadita", "Larice", 38, ["-resize", "20%", "-blur", "0x1", "-resize", "1500x2100!",
                                  "-fill", "white", "-colorize", "75%", "-quality", "20"]),
    ("numeri-degradati", "407215", 45, ["-resize", "16%", "-blur", "0x1", "-resize", "1500x2100!", "-quality", "20"]),
]:
    CONTROLS[name] = (text, ["xc:white", "-font", "/System/Library/Fonts/Menlo.ttc",
                             "-pointsize", str(size), "-annotate", "+200+800", text, *effects])


def accounting(result):
    return bool(result.get("expected")) and Path(result["name"]).stem not in CONTROLS


def fixtures():
    for name, (_, options) in CONTROLS.items():
        jpg = run("magick", "-size", "1500x2100", *options, "-colorspace", "Gray", "jpg:-")
        pdf(Path.cwd()/f"{name}.pdf", [scan], jpg)
    ricevuta.generate(run)
    image = run("pdftoppm", "-singlefile", "-scale-to", "2100", "-png", base/"scansione.pdf")
    for name, options in {
        "ruotata": ["-rotate", "90", "-resize", "1500x2100", "-gravity", "center",
                    "-background", "white", "-extent", "1500x2100"],
        "capovolta": ["-rotate", "180"],
        "sinistra": ["-rotate", "270", "-resize", "1500x2100", "-gravity", "center",
                     "-background", "white", "-extent", "1500x2100"],
        "degradata": ["-resize", "24%", "-blur", "0x1", "-resize", "1500x2100!", "-quality", "25"],
        "prospettiva": ["-virtual-pixel", "gray", "-distort", "Perspective",
                        "0,0 170,120 1500,0 1420,0 0,2100 0,2060 1500,2100 1490,1980"],
    }.items():
        jpg = run("magick", "png:-", *options, "-colorspace", "Gray", "jpg:-", data=image)
        pdf(Path.cwd()/f"{name}.pdf", [scan], jpg)
    jpg = run("magick", "png:-", "-colorspace", "Gray", "jpg:-", data=image)
    pdf(Path.cwd()/"livello.pdf", [scan+b" BT /F 18 Tf 3 Tr 45 470 Td (Livello incompleto Cedro) Tj ET"], jpg)


def page_passages(detail, number):
    return [p for p in detail["passages"]
            if any(a["page"] == number for a in [p["anchor"]["primary"], *p["anchor"]["extra"]])]


def page_text(detail, number):
    return "\n".join(p["text"] for p in page_passages(detail, number))


def diagnose(result, doc, page):
    result["checks"] = check(page_passages(doc, page), result.pop("scores", None))


def evaluate(path, mode=6):
    before = ingest(path)
    kinds = before["document"]["page_kinds"]
    parts, results = [], []
    for n, kind in enumerate(kinds, 1):
        part = f"{mode}-{path.stem}-{n}"
        parts.append(part+".pdf")
        result = dict(mode=mode, name=path.name, page=n, kind=kind, source=before["document"]["id"],
                      before=page_text(before, n))
        results.append(result)
        if kind not in ("scan", "marginal") and path.stem not in ("livello", "ricevuta-livello"):
            run("pdfseparate", "-f", str(n), "-l", str(n), path, f"{mode}-{path.stem}-%d.pdf")
            continue
        render, render_mem = measure("pdftoppm", "-singlefile", "-scale-to", "2100",
                                     "-f", str(n), "-l", str(n), "-png", path, part)
        ms, rss = measure("tesseract", part+".png", part, "-l", "ita+eng", "--psm", str(mode), "txt", "pdf")
        raw = Path(part+".txt").read_text().strip()
        expected = CONTROLS[path.stem][0] if path.stem in CONTROLS else "\n".join(rows)
        if path.stem.startswith("ricevuta"):
            expected = ricevuta.EXPECTED
        if path.stem == "misto" and n == 4:
            expected += "\n4"
        result.update(raw=raw, expected=expected, error=cer(expected, raw), ms=ms,
                      rss=rss, render=render, renderMem=render_mem)
    after = before
    if any("raw" in r for r in results):
        copy = Path(f"OCR{mode}-"+path.name)
        if len(parts) == 1:
            copy.write_bytes(Path(parts[0]).read_bytes())
        else:
            run("pdfunite", *parts, copy)
        after = ingest(copy)
    for r in results:
        r.update(target=after["document"]["id"], after=page_text(after, r["page"]))
        if accounting(r):
            diagnose(r, after, r["page"])
    return results


def ink_score(part, words, degrees, receipt=False):
    """Compare TSV to ink in independent fixture cells, in source pixels."""
    pixels = run("magick", part+".png", "-threshold", "50%", "-depth", "8", "gray:-")
    assert len(pixels) == 1500*2100
    scores = []
    cells = [(i, m) for i, row in enumerate(rows) for m in re.finditer(r"\S+", row)]
    windows = [(100+30*m.start()-10, 125+i*120, 30*len(m[0])+20, 80) for i, m in cells]
    if receipt:
        windows = [(x-10, y-65, min(285 if len(row) == 4 else 450, 1510-x), 90)
                   for row, y in zip(ricevuta.LINES, ricevuta.BASELINES)
                   for x in ricevuta.positions(row)]
    assert len(windows) == len(words)
    for (x, y, w, h), (_, box) in zip(windows, words):
        if degrees == 180:
            x, y = 1500-x-w, 2100-y-h
        elif degrees in (90, 270):
            x, y, w, h = (2100-y-h, x, h, w) if degrees == 90 else (y, 1500-x-w, h, w)
            x, y, w, h = round(x*5/7), 514+round(y*5/7), round(w*5/7), round(h*5/7)
        ink = [(u, v) for v in range(y, y+h) for u in range(x, x+w) if not pixels[v*1500+u]]
        xs, ys = zip(*ink)
        a, b, c, d = min(xs), min(ys), max(xs)+1, max(ys)+1
        lft, top, right, bottom = [round(z*s) for z, s in zip(box, (1500, 2100, 1500, 2100))]
        area = max(0, min(c, right)-max(a, lft))*max(0, min(d, bottom)-max(b, top))
        scores.append(area / ((c-a)*(d-b)+(right-lft)*(bottom-top)-area))
    return [round(100*z, 1) for z in (min(scores), sum(scores)/len(scores))]


def cell_errors(text):
    actual = [[v.strip() for v in line.strip("|").split("|")]
              for line in text.splitlines() if line.startswith("|") and "---" not in line]
    if len(actual) != 3 or any(len(row) != 3 for row in actual):
        return ["Tabella assente o incompleta"]
    return [f"{expected.split()[0]} · {rows[3].split()[j]} · {got} invece di {want}"
            for expected, row in zip(rows[3:6], actual)
            for j, (want, got) in enumerate(zip(expected.split(), row)) if got != want]


def direct(paths, results):
    manifest = {}
    for path in paths:
        title = "TSV-"+path.name
        # Distinct blob identity without adding or moving any page content.
        Path(title).write_bytes(path.read_bytes()+b"% TSV lab\n")
        manifest[title] = {}
        for r in results:
            if r["name"] != path.name or "raw" not in r:
                continue
            data, drafts = recognize(f'6-{path.stem}-{r["page"]}', measure, run)
            data["error"] = cer(r["expected"], data["raw"])
            if path.stem in CONTROLS:
                data.pop("scores")
                data["retries"] = []
                for i, (retry, passages) in enumerate(retries(f"6-{path.stem}-1", data, measure)):
                    copy = Path(f"TSV-R{i+1}-" + path.name)
                    copy.write_bytes(path.read_bytes() + f"% retry {i+1}\n".encode())
                    manifest[copy.name] = {1: passages}
                    retry.update(copy=copy.name, error=cer(r["expected"], retry["raw"]))
                    data["retries"].append(retry)
            degrees = {"scansione": 0, "ruotata": 90, "capovolta": 180, "sinistra": 270}.get(path.stem)
            if degrees is not None:
                assert data["rotate"] == (-degrees) % 360
                data["ink"] = ink_score(f"6-{path.stem}-1", data["words"], degrees)
            if path.stem == "ricevuta":
                data["ink"] = ink_score("6-ricevuta-1", data["words"], 0, receipt=True)
            manifest[title][r["page"]] = drafts
            r["direct"] = data
    Path("drafts.json").write_text(json.dumps(manifest))
    seeded = run(sys.argv[2], "--ignored", "--exact", "docs::ingest::seed_ocr_lab")
    assert b"1 passed" in seeded
    for path in paths:
        title = "TSV-"+path.name
        doc = ingest(Path(title))
        for r in results:
            if r["name"] == path.name:
                r.setdefault("direct", {}).update(target=doc["document"]["id"],
                                                   after=page_text(doc, r["page"]))
                for retry in r["direct"].get("retries", []):
                    second = ingest(Path(retry["copy"]))
                    retry.update(target=second["document"]["id"], after=page_text(second, 1))
                if accounting(r):
                    diagnose(r["direct"], doc, r["page"])


def main():
    run(binary, "--root", root, "init")
    if sys.argv[3:4] == ["motori"]:
        from confronto import evaluate
        return evaluate(Path(sys.argv[4]), run, cli, ingest, sys.argv[2], cer)
    if sys.argv[3:] == ["progressiva"]:
        from progressiva import evaluate_series
        return evaluate_series(run, measure, ingest, cli, sys.argv[2])
    fixtures()
    paths = [base/"scansione.pdf", base/"misto.pdf", *sorted(Path.cwd().glob("*.pdf"))]
    results = [r for p in paths for r in evaluate(p)]
    direct(paths, results)
    for name in ("capovolta", "sinistra", "ruotata", "foto", "prospettiva", "ricevuta-foto", "ricevuta-obliqua"):
        results.extend(evaluate(Path(name+".pdf"), 1))
    for query in ("NUVOLA742", "Ginestra", "Quaderno", "13,90", "Larice", "407215", "hie", "ij", "Cedro", "23,00", *ricevuta.QUERIES, "Olmo"):
        hits = cli("search", query, "--mode", "text", "--k", "50")["hits"]
        for r in results:
            for variant in (r, r.get("direct", {}), *r.get("direct", {}).get("retries", [])):
                for h in hits:
                    cite = h.get("cite")
                    if (cite and cite["document_id"] == variant.get("target") and cite["page"] == r["page"]
                            and query.casefold() in h["note"]["body"].split("## Relations")[0].casefold()):
                        variant.setdefault("queries", {})[query] = h["note"]["id"]
                        break
    for r in results:
        if r["mode"] == 1:
            r["direct"] = next(t["direct"] for t in results if t["name"] == r["name"] and t["mode"] == 6)
        if accounting(r):
            for variant in (r, r["direct"]):
                if r["name"].startswith("ricevuta"):
                    variant.update(ricevuta.assess(variant["after"], r["name"] == "ricevuta-livello.pdf"))
                else:
                    variant["errors"] = cell_errors(variant["after"])
    Path("results.json").write_text(json.dumps(results, indent=2, ensure_ascii=False))
    assert all(any(r["name"] == name+".pdf" and "proposal" in r["direct"] for r in results)
               for name in CONTROLS)
    assert results[0]["error"] == 0 and "NUVOLA742" in results[0]["queries"]
    assert [r["page"] for r in results[1:6] if "raw" in r] == [2, 4]
    assert "Larice" in results[1]["queries"] and "23,00" in results[5]["after"]
    assert any(r["kind"] == "digital" and "Cedro" in r["direct"]["queries"] for r in results if r["name"] == "livello.pdf")
    for i in (0, 2, 4):
        assert len(results[i]["queries"]) == 4
        assert "| Quaderno | 2 | 12,40 |" in results[i]["after"]
        assert "| Matita | 1 | 1,50 |" in results[i]["after"]
    assert not next(r["raw"] for r in results if r["name"] == "bianca.pdf")
    for p in paths:
        original = ingest(p)
        assert all(r["before"] == page_text(original, r["page"])
                   for r in results if r["name"] == p.name)
    for r in results:
        t = r["direct"]
        if not accounting(r):
            continue
        if r["name"] == "ricevuta.pdf":
            assert not t["checks"]["alerts"] and not r["checks"]["alerts"]
            assert t["ink"][1] > 90 and not t["errors"], t
            assert set(ricevuta.QUERIES) <= t["queries"].keys()
        if r["name"] == "ricevuta-livello.pdf":
            assert "Olmo" in r["before"] and "Olmo" in t["queries"]
        if r["name"].startswith("ricevuta"):
            continue
        if "ink" in t:
            assert t["ink"][0] > 90
        assert {"NUVOLA742", "Ginestra", "Quaderno", "13,90"} <= t["queries"].keys()
        assert "codice: nuvola742" in t["after"].lower() and "totale: 13,90" in t["after"].lower()
        assert "cliente: ginestra" in t["after"].lower()
        if r["name"] not in ("livello.pdf", "capovolta.pdf"):
            assert not t["errors"], t["errors"]
    assert results[4]["direct"]["after"].endswith("4")
    assert "23,00" in results[5]["direct"]["queries"]
    assert cer("a b", "a  c") == 33.3


if __name__ == "__main__":
    main()
