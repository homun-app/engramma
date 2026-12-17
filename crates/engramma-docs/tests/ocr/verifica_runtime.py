"""Audit an already scored run without reusing reference labels for inference."""

import json
import sys
from pathlib import Path

from confronto import summary


def audit(folder):
    data = json.loads((folder / "metrics.json").read_text())
    pages = data["pages"]
    hybrid = any(e["model"] == "tract_mix" for e in data["engines"])
    validation = "Riserva" if hybrid else "Collaudo"
    crop = "Prova" in data["engines"][0]["stats"]
    if crop:
        validation = "Prova"
    if "Griglie" in data["engines"][0]["stats"]:
        validation = "Griglie"
    assert len(pages) == {"Griglie": 230, "Prova": 218, "Riserva": 206, "Collaudo": 194}[validation]
    assert [p["group"] for p in pages if p["group"] == validation] == [validation] * 12
    assert all(p["group"] == validation for p in pages[-12:])
    models = {e["model"]: e for e in data["engines"]}
    for name, engine in models.items():
        pairs = list(zip(pages, engine["reads"], strict=True))
        for group, stats in engine["stats"].items():
            subset = [(p, r) for p, r in pairs if group in ("Tutti", p["group"])]
            assert summary(subset) == stats
        print(name, "regression", summary(pairs[:-12]))
        print(name, "holdout", engine["stats"][validation])
    if hybrid or crop:
        return
    for model in ["tiny", "latin"]:
        left, right = [models[prefix + model]["reads"] for prefix in ("tract_", "ort_")]
        for field in ("raw", "action", "drafts", "cite"):

            def value(r, field=field):
                return sorted(r["cite"]) if field == "cite" else r[field]

            differences = [
                (p["name"], p["page"])
                for p, a, b in zip(pages, left, right, strict=True)
                if value(a) != value(b)
            ]
            print(model, field, differences)


if __name__ == "__main__":
    audit(Path(sys.argv[1]))
