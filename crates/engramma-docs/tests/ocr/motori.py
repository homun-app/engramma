"""Offline comparison on frozen lab raster inputs. Run from the models directory."""

import json
import os
import resource
import sys
import time
from pathlib import Path
from subprocess import check_output

import genera
from astensione import proposal
from diretto import parse, structure

home = Path.home()
MODELS = [
    "tessdata_fast",
    "tessdata",
    "tessdata_best",
    "tiny960",
    "small",
    "medium",
    "tiny",
    "mobile",
]


if os.getenv("OCR_RUNTIME") == "1":
    MODELS = [
        "tract_tiny",
        "ort_tiny",
        "tessdata_fast",
        "ort_latin",
        "tract_latin",
        "tessdata_best",
    ]

    if os.getenv("OCR_HYBRID") == "1":
        MODELS = [
            "tract_mix",
            "tract_latin",
            "tract_tiny",
            "tessdata_fast",
            "tessdata_best",
        ]

    if os.getenv("OCR_CROP") == "1":
        MODELS = [
            "tract_latin",
            "tract_crop",
            "tract_retry",
            "tessdata_fast",
            "tessdata_best",
        ]

    if os.getenv("OCR_REPLAY") == "1":
        MODELS = [
            "frozen_" + mode
            for mode in ("crop", "float", "nearest", "linear", "white", "resize", "db")
        ]


if os.getenv("OCR_DB") == "1":
    MODELS = ["tract_direct", "tract_db", "tract_trunc", "tract_pca", "tract_rows", "tessdata_fast"]


if os.getenv("OCR_TABLES") == "1":
    MODELS = ["tract_rows", "separatori", "tatr", "tessdata_fast"]


if os.getenv("OCR_REGIONS") == "1":
    MODELS = ["tract_rows", "localized", "selected", "tessdata_fast"]


if os.getenv("OCR_SPANS") == "1":
    MODELS = ["tract_rows", "selected", "ruling", "sla", "localized", "auto_sla", "heron_sla", "tessdata_fast"]

STRUCTURE = ("separatori", "tatr", "selected", "localized", "ruling", "sla", "auto_sla", "heron_sla")


def inputs(old, progressive):
    cases = []
    for r in json.loads((old / "results.json").read_text()):
        if r["mode"] != 6 or "raw" not in r:
            continue
        name = Path(r["name"]).stem
        rot = r["direct"]["rotate"]
        p = r["page"]
        src = old / r["name"]
        if not src.exists():
            src = genera.base / r["name"]
        image = old / f"{'direct-' if rot else ''}6-{name}-{p}.png"
        cases.append([str(src), p, str(image), rot, r["expected"], "Documenti"])
    for i, g in enumerate(
        json.loads((progressive / "results.json").read_text())["series"]
    ):
        name = f"{g['split']}-{i % 4 + 1}"
        for row in g["rows"]:
            p = row["page"]
            cases.append(
                [
                    str(progressive / (name + ".pdf")),
                    p,
                    str(progressive / f"{name}-{p}.png"),
                    0,
                    g["expected"],
                    "Serie",
                ]
            )
    images = []
    for font in ["Georgia", "Arial"]:
        for text in [
            "Mirtillo",
            "851609",
            "Città 307",
            "",
            "Orzo 6 14,25\nRiso 3 28,90",
        ]:
            for blur in [False, True]:
                args = [
                    "magick",
                    "-size",
                    "1500x2100",
                    "xc:white",
                    "-font",
                    f"/System/Library/Fonts/Supplemental/{font}.ttf",
                    "-pointsize",
                    "46",
                ]
                if text:
                    for i, line in enumerate(text.splitlines()):
                        args += ["-annotate", f"+250+{800 + i * 120}", line]
                else:
                    args += [
                        "-fill",
                        "gray50",
                        "-draw",
                        "polygon 100,200 550,400 250,700"
                        if font == "Arial"
                        else "circle 730,840 810,920",
                    ]
                if blur:
                    args += [
                        "-resize",
                        "22%",
                        "-blur",
                        "0x0.9",
                        "-resize",
                        "1500x2100!",
                    ]
                images.append(
                    check_output(
                        args + ["-colorspace", "Gray", "-quality", "70", "jpg:-"]
                    )
                )
                p = len(images)
                cases.append(
                    [
                        str(home / "Nuovi.pdf"),
                        p,
                        str(home / f"Nuovi-{p}.png"),
                        0,
                        text,
                        "Nuovi",
                    ]
                )
    genera.pdf(home / "Nuovi.pdf", [genera.scan] * len(images), images)
    check_output(
        ["pdftoppm", "-scale-to", "2100", "-png", home / "Nuovi.pdf", home / "tmp"]
    )
    for i in range(1, len(images) + 1):
        (home / f"tmp-{i:02}.png").rename(home / f"Nuovi-{i}.png")
    assert len(cases) == 182 and all(
        Path(c[0]).exists() and Path(c[2]).exists() for c in cases
    )
    if os.getenv("OCR_RUNTIME") == "1":
        from verifica import holdout

        cases.extend(holdout())
        if "tract_mix" in MODELS or "tract_crop" in MODELS:
            cases.extend(holdout(independent=True))
        if "tract_crop" in MODELS:
            cases.extend(holdout(blind=True))
    (home / "cases.json").write_text(json.dumps(cases))


def words(out, w, h):
    for box, txt, score in zip(out.boxes, out.txts, out.scores):
        x, y = box.min(axis=0)
        a, b = box.max(axis=0)
        yield (
            (txt, float(x) / w, float(y) / h, float(a) / w, float(b) / h),
            float(score),
        )


def worker(model, replay=None, audit=None, started=None):
    from PIL import Image

    if model.startswith("tess"):
        import tesserocr as t

        api = t.PyTessBaseAPI(
            path=str(Path(model).resolve()), lang="ita+eng", psm=6, oem=1
        )
    else:
        if model in STRUCTURE:
            from db import engine as aligned
            from separatori import reconstruct, transformer, visual
            if model.endswith("sla"):
                from slanet import slanet
                infer = slanet()
            elif model == "ruling":
                infer = lambda crop: visual(crop)
            else:
                infer = visual if model == "separatori" else transformer(audit)
            if model not in ("separatori", "tatr"):
                from regioni import router
                reconstruct = router(model, home)
            api = aligned("tract_rows")
        elif model in ("tract_direct", "tract_db", "tract_pca", "tract_trunc", "tract_rows"):
            from db import engine
        elif model.startswith(("tract_", "ort_")):
            from shared import engine
        else:
            from pp import engine

        if model not in STRUCTURE:
            api = replay or engine(model)
        if model == "tract_retry":
            from ritagli import supplement

            second = engine("tract_crop_tiny_det")
    cases = json.loads((home / "cases.json").read_text())
    with (home / (model + ".jsonl")).open("w") as f:
        for _, _, image, rot, *_ in [cases[0], *cases] if len(cases) > 1 else cases:
            start = time.monotonic()
            tokens = []
            extra = {}
            if model.startswith("tess"):
                api.SetImageFile(image)
                lines = parse("header\n" + api.GetTSVText(0), tokens=tokens)
            else:
                w, h = Image.open(image).size
                out = api(image)
                lines = []
                if out.txts:
                    groups = getattr(out, "groups", None)
                    if groups:
                        lines = [[] for _ in range(max(groups) + 1)]
                    for idx, (word, score) in enumerate(words(out, w, h)):
                        tokens.append((word[0], score * 100, word[4] - word[2]))
                        if groups:
                            lines[groups[idx]].append(word)
                            continue
                        if (
                            not lines
                            or word[2] >= lines[-1][0][4]
                            or word[4] <= lines[-1][0][2]
                        ):
                            lines.append([])
                        lines[-1].append(word)
                for line in lines:
                    line.sort(key=lambda word: word[1])
                if model == "tract_retry":
                    added = supplement(
                        lines,
                        tokens,
                        lambda image=image, w=w, h=h: list(words(second(image), w, h)),
                    )
                    if added is not None:
                        extra = {"added": added}
            drafts = structure(lines, rot)
            layout = {}
            if model in STRUCTURE:
                assert not rot
                drafts, layout = reconstruct(image, lines, infer, drafts)
            raw = "\n".join(" ".join(t[0] for t in line) for line in lines)
            print(
                json.dumps(
                    {
                        "raw": raw,
                        "drafts": drafts,
                        **extra, **layout,
                        "action": "rivedi" if extra else proposal(tokens)["action"],
                        "ms": round(1000 * (time.monotonic() - start), 1),
                        "cpu": time.process_time(),
                        "rss": resource.getrusage(0).ru_maxrss / 2**20,
                        "startup": 0 if replay or audit else time.time() - (started or float(sys.argv[2])),
                    }
                ),
                file=f,
                flush=True,
            )


if __name__ == "__main__":
    assert home.name.startswith("lab.")
    if sys.argv[1] == "list":
        print(*MODELS)
    elif sys.argv[1] == "prepare":
        inputs(*map(Path, sys.argv[2:]))
    elif sys.argv[1] in MODELS:
        worker(sys.argv[1])
    else:
        sys.exit("Unknown model")
