"""Reference metrics and real text search for independent engine copies."""

import json
import re
import statistics
from pathlib import Path

import ricevuta
from genera import rows
from motori import MODELS


def norm(s):
    return " ".join(s.split())


def numbers(s):
    return re.findall(r"\d+(?:[,/]\d+)*", s)


def queries(s):
    if s.startswith("Fattura"):
        return ["NUVOLA742", "Ginestra", "Quaderno", "13,90"]
    if s.startswith("Ricevuta"):
        return list(ricevuta.QUERIES)
    if s.startswith("Voce "):
        return [r.split()[0] for r in s.splitlines()]
    return [line for line in s.splitlines() if len(line) > 1]


def table(s, drafts):
    expected = (
        [r.split() for r in s.splitlines()]
        if s.startswith("Voce ")
        else ricevuta.TABLE
        if s.startswith("Ricevuta")
        else [r.split() for r in rows[3:6]]
        if s.startswith("Fattura")
        else []
    )
    actual = [
        [c.strip() for c in row.strip("|").split("|")]
        for t, _ in drafts
        for row in t.splitlines()
        if row.startswith("|") and "---" not in row
    ]
    return (
        sum(a == b for x, y in zip(actual, expected) for a, b in zip(x, y)),
        sum(map(len, expected)),
        bool(expected and actual == list(map(list, expected))),
    )


def iou(a, b):
    def area(box):
        return max(0, box[2] - box[0]) * max(0, box[3] - box[1])

    overlap = area([fn(x, y) for x, y, fn in zip(a, b, [max, max, min, min])])
    return overlap / (area(a) + area(b) - overlap)


def evaluate(folder, run, cli, ingest, seed, cer):
    from PIL import Image

    cases = json.loads((folder / "cases.json").read_text())
    sources = {Path(c[0]) for c in cases}
    originals = {p: ingest(p) for p in sorted(sources)}
    manifest = {}
    data = []
    pages = []
    for src, p, image, rot, s, group in cases:
        ink = None
        if (
            s
            and "\n" not in s
            and (
                (group == "Nuovi" and p % 2)
                or group in ("Collaudo", "Riserva")
                or group == "Griglie"
                or (group == "Prova" and p <= 6)
            )
        ):
            im = Image.open(image).convert("L")
            ink = [
                z / n
                for z, n in zip(
                    im.point(lambda v: 255 if v < (70 if group == "Griglie" else 128) else 0).getbbox(), im.size * 2
                )
            ]
        pages.append(
            {
                "name": Path(src).stem,
                "page": p,
                "expected": s,
                "group": group,
                "source": originals[Path(src)]["document"]["id"],
                "queries": ([r.split()[0] for r in s.splitlines()] if group in ("Matrici", "Regioni", "Unioni") or (group == "Sviluppo" and Path(src).stem == "Matrici") else queries(s)),
                "ink": ink,
            }
        )
    for model in MODELS:
        cold, *reads = map(
            json.loads, (folder / (model + ".jsonl")).read_text().splitlines()
        )
        assert len(reads) == len(cases)
        for path in sources:
            copy = Path("TSV-" + model + "-" + path.name)
            copy.write_bytes(path.read_bytes() + f"% {model}\n".encode())
            manifest[copy.name] = {}
        for page, r in zip(pages, reads):
            title = "TSV-" + model + "-" + page["name"] + ".pdf"
            manifest[title][page["page"]] = r["drafts"]
            r["title"] = title
        data.append(
            {
                "model": model,
                "cold": round(cold["startup"] * 1000),
                "warm": reads[0]["ms"],
                "median": statistics.median(r["ms"] for r in reads),
                "cpu": round(reads[-1]["cpu"], 2),
                "rss": round(reads[-1]["rss"]),
                "reads": reads,
            }
        )
    Path("drafts.json").write_text(json.dumps(manifest))
    import subprocess

    assert b"1 passed" in subprocess.check_output(
        [seed, "--ignored", "--exact", "docs::ingest::seed_ocr_lab"], timeout=180
    )
    docs = {d["title"]: d for d in cli("docs", "list")["documents"]}
    print(len(docs), flush=True)
    for name in manifest:
        assert (Path("root/blobs") / docs[name]["hash"]).read_bytes() == Path(
            name
        ).read_bytes()
    hits = {}
    def search(q):
        try:
            return cli("search", q, "--mode", "text", "--k", "300")["hits"]
        except subprocess.CalledProcessError as exc:
            # Italian stopword in Unioni. Keep the failed query in the denominator.
            if exc.returncode != 4 or b"query has no usable terms" not in (exc.stderr or b""):
                raise
            print("Rejected query", q, flush=True)
            return []

    for q in sorted({q for page in pages for q in page["queries"]}):
        for h in search(q):
            c = h.get("cite")
            if (
                c
                and q.casefold()
                in h["note"]["body"].split("## Relations")[0].casefold()
            ):
                hits[q, c["document_id"], c["page"]] = h["note"]["id"]
    for d in data:
        for page, r in zip(pages, d["reads"]):
            r["target"] = docs[r.pop("title")]["id"]
            r["cite"] = {
                q: hits[q, r["target"], page["page"]]
                for q in page["queries"]
                if (q, r["target"], page["page"]) in hits
            }
            r["cer"] = cer(page["expected"], r["raw"])
        d["stats"] = {
            g: summary(
                [
                    (p, r)
                    for p, r in zip(pages, d["reads"])
                    if g in ("Tutti", p["group"])
                ]
            )
            for g in dict.fromkeys(["Tutti", *(p["group"] for p in pages)])
        }
        print(d["model"], d["stats"]["Tutti"])
    for path in sources:
        doc = originals[path]["document"]
        assert (Path("root/blobs") / doc["hash"]).read_bytes() == path.read_bytes()
        assert originals[path]["passages"] == cli("docs", "show", doc["id"])["passages"]
    Path("metrics.json").write_text(json.dumps({"pages": pages, "engines": data}))
    for d in data:
        for r in d["reads"]:
            for k in ("cpu", "rss", "startup", "drafts"):
                del r[k]
    Path("results.json").write_text(
        json.dumps(
            {"pages": pages, "engines": data}, separators=(",", ":"), ensure_ascii=False
        )
    )


def summary(pairs):
    pos = [(p, r) for p, r in pairs if p["expected"]]
    neg = [r for p, r in pairs if not p["expected"]]
    nums = [(p, r) for p, r in pos if numbers(p["expected"])]
    boxes = [
        max([iou(p["ink"], b) for _, b in r["drafts"]], default=0)
        for p, r in pos
        if p["ink"]
    ]
    cells, total, full = map(
        sum, zip(*(table(p["expected"], r["drafts"]) for p, r in pos))
    )
    return {
        "n": len(pos),
        "neg": len(neg),
        "exact": sum(norm(p["expected"]) == norm(r["raw"]) for p, r in pos),
        "cer": round(statistics.mean(r["cer"] for p, r in pos), 1),
        "silent": sum(
            norm(p["expected"]) != norm(r["raw"]) and r["action"] == "mantieni"
            for p, r in pos
        ),
        "num": sum(numbers(p["expected"]) == numbers(r["raw"]) for p, r in nums),
        "nums": len(nums),
        "silentNum": sum(
            numbers(p["expected"]) != numbers(r["raw"]) and r["action"] == "mantieni"
            for p, r in nums
        ),
        "fp": sum(r["action"] == "mantieni" for r in neg),
        "noise": sum(bool(r["raw"]) for r in neg),
        "fn": sum(r["action"] == "astieni" for p, r in pos),
        "review": sum(r["action"] == "rivedi" for p, r in pairs),
        "hits": sum(len(r["cite"]) for p, r in pos),
        "queries": sum(len(p["queries"]) for p, r in pos),
        "cells": cells,
        "total": total,
        "full": full,
        "iou": round(100 * statistics.mean(boxes), 1) if boxes else None,
    }
