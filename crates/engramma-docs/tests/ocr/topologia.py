"""Score structure after indexing. Reference labels never enter predictions."""

import json
import statistics
import sys
from collections import Counter
from pathlib import Path

from confronto import iou, numbers
from risorse import advise, snapshot


def adjacency(rows):
    nodes = {}
    edges = set()
    for i, row in enumerate(rows):
        for j, c in enumerate(row):
            key = i, j
            nodes[key] = nodes[i, j - 1] if c == "*" else key
            for other in ((i - 1, j), (i, j - 1)):
                if other in nodes and nodes[other] != nodes[key]:
                    edges.add((nodes[other], nodes[key]))
    return edges


def score(ref, read):
    expected = [[c.replace("~", " ").replace("_", "") for c in r] for r in ref["rows"]]
    tables = [(t, b) for t, b in read["drafts"] if t.startswith("| ")]
    actual = [
        [v.strip() for v in r[1:-1].split("|")]
        for t, _ in tables
        for r in t.splitlines()
        if "---" not in r
    ]
    for i, j in read.get("spans", []):
        if not actual[i][j]:
            actual[i][j] = "*"
    if not expected:
        return {"tableFP": int(bool(actual)), "controls": 1}
    pairs = [(a, b) for x, y in zip(actual, expected) for a, b in zip(x, y)]
    edges, truth = adjacency(actual), adjacency(expected)

    def shape(rows):
        return [[v == "*" for v in row] for row in rows]

    def values(rows):
        return Counter(
            (row[0], j, v)
            for row in rows
            for j, v in enumerate(row)
            if j and numbers(v)
        )

    matches = values(actual) & values(expected)
    return {
        "tables": 1,
        "tableFN": int(not actual),
        "structure": int(len(tables) == 1 and shape(actual) == shape(expected)),
        "adj": len(edges & truth),
        "pred": len(edges),
        "edges": len(truth),
        "header": int(
            bool(actual) and actual[0] == expected[0] and read.get("heads", 1) == 1
        ),
        "cells": sum(a == b and b != "*" for a, b in pairs),
        "total": sum(c != "*" for r in expected for c in r),
        "full": int(len(tables) == 1 and actual == expected),
        "linked": sum(matches.values()),
        "values": sum(values(expected).values()),
        "blanks": sum(a == b == "" for a, b in pairs),
        "merged": sum(a == b == "*" for a, b in pairs),
        "overlap": 100 * iou(ref["box"], tables[0][1]) if ref["box"] and tables else 0,
    }


def decorate(batch, lab):
    data = json.loads((lab / "results.json").read_text())
    refs = json.loads((batch / "refs.json").read_text())
    trials = [r.split() for r in (batch / "quiet.log").read_text().splitlines()]
    peaks = {}
    for e in data["engines"]:
        model = e["model"]
        accepted = [
            list(map(float, r[1:6]))
            for r in trials
            if r[0] == model and float(r[6]) <= 50
        ]
        assert len(accepted) == 3 and min(r[0] for r in accepted) > 0
        e["controlled"] = [round(statistics.median(col), 3) for col in zip(*accepted)]
        peaks[model] = e["rss"]
        reads = list(
            map(json.loads, (batch / (model + ".jsonl")).read_text().splitlines())
        )[1:]
        scores = []
        for ref, p, r, raw, base in zip(
            refs,
            data["pages"],
            e["reads"],
            reads,
            data["engines"][0]["reads"],
            strict=True,
        ):
            if model != "tessdata_fast":
                assert (r["raw"], r["action"]) == (base["raw"], base["action"])
            scores.append(score(ref, raw))
            r.update(scores[-1], numeric=numbers(p["expected"]) == numbers(r["raw"]))
        for g, s in e["stats"].items():
            sums = Counter()
            for p, sc in zip(data["pages"], scores):
                if g in ("Tutti", p["group"]):
                    sums.update(sc)
            s.update(sums)
            s["iou"] = (
                round(sums["overlap"] / sums["tables"], 1) if g == "Matrici" else None
            )
            if g != "Tutti":
                print(model, g, s)
        print(e["controlled"], e["rss"], e["cpu"])
    sample = snapshot()
    data.update(sample=sample, advice=advise(sample, peaks))
    (lab / "results.json").write_text(json.dumps(data, ensure_ascii=False))


if __name__ == "__main__":
    decorate(*map(Path, sys.argv[1:]))
