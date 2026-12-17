"""Experimental page decision. Only per-occurrence TSV evidence, after rotation."""


def proposal(tokens):
    candidates = [(score, height) for text, score, height in tokens
                  if any(c.isalnum() for c in text)]
    strong = sum(score >= 70 for score, _ in candidates)
    small = sum(height <= .10 for _, height in candidates)
    both = sum(score >= 70 and height <= .10 for score, height in candidates)
    action = "mantieni" if both else "rivedi" if strong or small else "astieni"
    return dict(action=action, eligible=len(candidates), strong=strong, small=small, both=both,
                peak=round(max((s for s, _ in candidates), default=0), 1),
                minHeight=round(100*min((h for _, h in candidates), default=0), 2))


def compare(results):
    """Reference-only evaluation. Count each TSV page once across PDF modes."""
    pages = {(r["name"], r["page"]): r for r in results if "proposal" in r["direct"]}
    for present in (False, True):
        group = [r for r in pages.values() if bool(r["expected"]) == present]
        decisions = [r["direct"]["proposal"] for r in group]
        print("Con testo" if present else "Senza testo", len(group))
        for key in ("strong", "small", "both"):
            print(key, sum(bool(d[key]) for d in decisions))
        for action in ("mantieni", "rivedi", "astieni"):
            print(action, [r["name"] + "#" + str(r["page"]) for r in group
                           if r["direct"]["proposal"]["action"] == action])


if __name__ == "__main__":
    import json
    import sys

    compare(json.load(sys.stdin))
