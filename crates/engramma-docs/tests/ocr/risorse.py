"""Experimental, local macOS lab advice. No documents, downloads or engine launches."""

import json
import platform
import statistics
import subprocess
import sys
from datetime import datetime
from pathlib import Path

import psutil


def advise(sample, peaks):
    # Guard bands for experiments only, not hardware requirements.
    if not sample or sample["pressure"] != 1 or sample["swapOut"] > 0:
        return "Rimanda la prova. Pressione, scritture in swap o dati insufficienti."
    if sample["cpu"] > 50 or sample["disk"] < 1024:
        return "Rimanda la prova. CPU impegnata o poco spazio per le copie."
    for model, label in [("tract_rows", "Latin con righe allineate"), ("tessdata_fast", "Fast")]:
        if model in sample["installed"] and 2 * peaks[model] + 1024 <= sample["available"]:
            return f"Prova locale suggerita · {label}"
    return "Continua senza OCR. Margine insufficiente o componenti mancanti."


def snapshot():
    if platform.system() != "Darwin" or platform.machine() != "arm64":
        return None
    try:
        start = psutil.swap_memory()
        cpu = psutil.cpu_percent(1)
        swap = psutil.swap_memory()
        pressure = int(subprocess.check_output(
            ["sysctl", "-n", "kern.memorystatus_vm_pressure_level"], timeout=2))
        files = {
            "tract_rows": ["runtime.dylib", "crop.dylib", "db.dylib",
                           "ch_PP-OCRv5_det_mobile.onnx", "latin_PP-OCRv5_rec_mobile.onnx"],
            "tessdata_fast": ["tessdata_fast/ita.traineddata", "tessdata_fast/eng.traineddata"],
        }
        return dict(at=datetime.now().astimezone().isoformat(timespec="seconds"),
                    cpu=cpu, pressure=pressure, swap=swap.used // 2**20,
                    swapOut=max(0, swap.sout - start.sout),
                    available=psutil.virtual_memory().available // 2**20,
                    disk=psutil.disk_usage(".").free // 2**20,
                    installed=[m for m, paths in files.items() if all(Path(p).is_file() for p in paths)])
    except (OSError, ValueError, subprocess.SubprocessError, psutil.Error):
        return None


def decorate(batch, lab, full):
    results = json.loads((lab / "results.json").read_text())
    from confronto import numbers, table

    metrics = json.loads((lab / "metrics.json").read_text())
    for engine, source in zip(results["engines"], metrics["engines"], strict=True):
        assert engine["model"] == source["model"]
        for page, read, raw in zip(results["pages"], engine["reads"], source["reads"], strict=True):
            text = page["expected"]
            if numbers(text):
                read["numeric"] = numbers(text) == numbers(read["raw"])
            cells, total, exact = table(text, raw["drafts"])
            if total:
                read.update(cells=cells, total=total, full=exact)
    trials = [line.split() for line in (batch / "quiet.log").read_text().splitlines()]
    peaks = {}
    for e in results["engines"]:
        model = e["model"]
        accepted = [list(map(float, r[1:6])) for r in trials if r[0] == model and float(r[6]) <= 50]
        assert len(accepted) == 3
        e["controlled"] = [round(statistics.median(col), 3) for col in zip(*accepted)]
        if model in ("tract_db", "tract_rows", "tract_direct", "tessdata_fast"):
            src = batch if model == "tessdata_fast" else full
            records = list(map(json.loads, (src / (model + ".jsonl")).read_text().splitlines()))
            frozen = list(map(json.loads, (batch / (model + ".jsonl")).read_text().splitlines()))
            assert len(records) == 231
            for a, b in zip(records, frozen, strict=True):
                assert all(a[k] == b[k] for k in ("raw", "action", "drafts"))
            peaks[model] = round(records[-1]["rss"])
            e["rss"] = peaks[model]
            print(model, peaks[model], records[-1]["cpu"])
    sample = snapshot()
    results.update(sample=sample, advice=advise(sample, peaks))
    (lab / "results.json").write_text(json.dumps(results, ensure_ascii=False, separators=(",", ":")))


if __name__ == "__main__":
    if len(sys.argv) == 4:
        decorate(*map(Path, sys.argv[1:]))
    else:
        results = json.loads((Path(sys.argv[1]) / "results.json").read_text())
        sample = snapshot()
        print(sample)
        print(advise(sample, {e["model"]: e["rss"] for e in results["engines"]}))
