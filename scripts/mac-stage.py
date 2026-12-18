# SPDX-License-Identifier: Apache-2.0
"""Local checkpoint for retrying the JS contract on the same Mac."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def digest(path):
    if path.is_symlink() or not path.is_file():
        raise SystemExit(f"Invalid stage input {path}")
    with path.open("rb") as stream:
        h = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
        return h.hexdigest()


def inputs():
    tools = [
        ["git","rev-parse","HEAD"], ["sw_vers"], ["uname","-m"],
        ["rustc","-vV"], ["cargo","-V"], ["node","-v"], ["npm","-v"],
        ["xcrun","--sdk","macosx","--show-sdk-version"], ["clang","--version"],
    ]
    env = {k:v for k,v in os.environ.items() if k.startswith(
        ("CARGO_", "RUST", "PROPTEST_", "ENGRAMMA_", "NODE_", "npm_config_")
    ) or k in ("PATH","TMPDIR","CC","CFLAGS","CXX","SDKROOT","MACOSX_DEPLOYMENT_TARGET","DEVELOPER_DIR")}
    ui = Path("app/dist")
    files = [Path(os.environ["ENGRAMMA_BIN"]), ui / "index.html"]
    files.extend(p for p in ui.rglob("*") if not p.is_dir())
    return {
        "root":str(Path.cwd()),
        "tools":[subprocess.check_output(c, text=True) for c in tools],
        "environment":hashlib.sha256(json.dumps(env,sort_keys=True).encode()).hexdigest(),
        "files":{str(p):digest(p) for p in files},
    }


def main(action, path):
    state = inputs()
    if action == "record":
        tmp = path.parent / "running" / "stage"
        tmp.write_text(json.dumps({"time":time.time(),"inputs":state}))
        tmp.replace(path)
    elif action == "verify":
        if not path.is_file() or path.is_symlink():
            raise SystemExit("No completed Rust stage. Run the full check.")
        saved = json.loads(path.read_text())
        if saved["inputs"] != state or not 0 <= time.time()-saved["time"] <= 86400:
            raise SystemExit("Stage expired or inputs changed. Run the full check.")
    else:
        raise SystemExit("Expected record or verify")


if __name__ == "__main__":
    main(sys.argv[1], Path(sys.argv[2]))
