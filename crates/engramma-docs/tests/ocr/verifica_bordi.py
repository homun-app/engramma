"""Offline regression: CLI, model directory, Verticali.pdf. Only the right edge moves."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def check(binary, models, pdf, crop):
    env = dict(os.environ, RAYON_NUM_THREADS="1", RTEN_NUM_THREADS="1")
    for page in (1, 2):
        baseline = None
        for right in (1288, *range(1296, 1305), 1308, 1320, 1350):
            subprocess.run(["pdftoppm", "-gray", "-singlefile", "-scale-to", "2100",
                            "-f", str(page), "-x", "78", "-y", "310", "-W", str(right - 78),
                            "-H", "1120", pdf, crop], check=True)
            for engine in ("--grid", "--slanet"):
                result = subprocess.check_output(
                    [binary, "--latin-child", models, crop.with_suffix(".pgm"), engine], env=env)
                text, grid, source, hint, column_text, aligned_grid = json.loads(result)
                print(json.dumps(dict(page=page, right=right, engine=engine, text=text,
                                      grid=grid, aligned_grid=aligned_grid, column_text=column_text, source=source, open_border=hint)))
                if baseline is None:
                    baseline = text
                assert baseline and text == baseline
                assert hint == (right <= 1300)
                if right > 1300:
                    assert source == "lines" and len(grid) == 6
                    if page == 1:
                        assert grid[4] == ["↑", ""]
                    else:
                        assert grid[2:5] == [["Argine", "762"], ["Diga", "↑"], ["Molo", "↑"]]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(*sys.argv[1:], Path(tmp) / "crop")
