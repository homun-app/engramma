"""macOS lab, synthetic fixtures only. Run via scripts/ocr-lab.sh."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

from genera import base, pdf, rows, scan

if not Path.home().name.startswith("lab.") or any(Path.home().iterdir()):
    sys.exit("Run scripts/ocr-lab.sh with a fresh temporary HOME")
binary = sys.argv[1]
root = Path.home() / "root"
os.chdir(Path.home())


def run(*args, data=None):
    return subprocess.check_output(args, input=data, timeout=30)


def cli(*args):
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
    stats = subprocess.run(["/usr/bin/time", "-l", *args], check=True,
                           stderr=subprocess.PIPE, timeout=30).stderr
    rss = int(re.search(rb"(\d+)\s+maximum resident", stats)[1])
    return round(1000 * (time.monotonic() - start)), round(rss / 2**20, 1)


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


def fixtures():
    image = run("pdftoppm", "-singlefile", "-scale-to", "2100", "-png", base/"scansione.pdf")
    for name, options in {
        "bianca": ["-fill", "white", "-colorize", "100%"],
        "foto": ["rose:", "-delete", "0", "-resize", "1500x2100!"],
        "ruotata": ["-rotate", "90", "-resize", "1500x2100", "-gravity", "center",
                    "-background", "white", "-extent", "1500x2100"],
        "degradata": ["-resize", "24%", "-blur", "0x1", "-resize", "1500x2100!", "-quality", "25"],
        "prospettiva": ["-virtual-pixel", "gray", "-distort", "Perspective",
                        "0,0 170,120 1500,0 1420,0 0,2100 0,2060 1500,2100 1490,1980"],
    }.items():
        jpg = run("magick", "png:-", *options, "-colorspace", "Gray", "jpg:-", data=image)
        pdf(Path.cwd()/f"{name}.pdf", [scan], jpg)
    jpg = run("magick", "png:-", "-colorspace", "Gray", "jpg:-", data=image)
    pdf(Path.cwd()/"livello.pdf", [scan+b" BT /F 18 Tf 3 Tr 45 470 Td (Livello incompleto Cedro) Tj ET"], jpg)


def page_text(detail, number):
    return "\n".join(p["text"] for p in detail["passages"]
                     if any(a["page"] == number for a in
                            [p["anchor"]["primary"], *p["anchor"]["extra"]]))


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
        if kind not in ("scan", "marginal"):
            run("pdfseparate", "-f", str(n), "-l", str(n), path, f"{mode}-{path.stem}-%d.pdf")
            continue
        render, render_mem = measure("pdftoppm", "-singlefile", "-scale-to", "2100",
                                     "-f", str(n), "-l", str(n), "-png", path, part)
        ms, rss = measure("tesseract", part+".png", part, "-l", "ita+eng", "--psm", str(mode), "txt", "pdf")
        raw = Path(part+".txt").read_text().strip()
        expected = "" if path.stem in ("bianca", "foto") else "\n".join(rows)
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
    return results


def main():
    run(binary, "--root", root, "init")
    fixtures()
    paths = [base/"scansione.pdf", base/"misto.pdf", *sorted(Path.cwd().glob("*.pdf"))]
    results = [r for p in paths for r in evaluate(p)]
    for name in ("ruotata", "foto", "prospettiva"):
        results.extend(evaluate(Path(name+".pdf"), 1))
    for query in ("NUVOLA742", "Ginestra", "Quaderno", "13,90", "Larice", "Cedro"):
        hits = cli("search", query, "--mode", "text", "--k", "50")["hits"]
        for r in results:
            if any(h["cite"]["document_id"] == r["target"] and h["cite"]["page"] == r["page"]
                   for h in hits if h.get("cite")):
                r.setdefault("queries", []).append(query)
    Path("results.json").write_text(json.dumps(results, indent=2, ensure_ascii=False))
    assert results[0]["error"] == 0 and "NUVOLA742" in results[0]["queries"]
    assert [r["page"] for r in results[1:6] if "raw" in r] == [2, 4]
    assert "Larice" in results[1]["queries"] and "23,00" in results[5]["after"]
    assert any(r["kind"] == "digital" and "Cedro" in r["queries"] for r in results if r["name"] == "livello.pdf")
    for i in (0, 2, 4):
        assert len(results[i]["queries"]) == 4
        assert "| Quaderno | 2 | 12,40 |" in results[i]["after"]
        assert "| Matita | 1 | 1,50 |" in results[i]["after"]
    assert not next(r["raw"] for r in results if r["name"] == "bianca.pdf")
    for p in paths:
        original = ingest(p)
        assert all(r["before"] == page_text(original, r["page"])
                   for r in results if r["name"] == p.name)
    assert cer("a b", "a  c") == 33.3


if __name__ == "__main__":
    main()
