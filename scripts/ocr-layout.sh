#!/bin/bash
# Replay the hybrid lab after scripts/ocr-engines.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
src=$PWD/crates/engramma-docs/tests/ocr
batch=$(cd "$1" && pwd)
deps=${CARGO_TARGET_DIR:-"$PWD/target"}/debug/deps
lib=$(ls -t "$deps"/libserde_json-*.rlib | sed -n '1p')
rustc --edition 2021 -O "$src/layout.rs" -L dependency="$deps" --extern serde_json="$lib" -o target/motori/layout
export HOME=$(mktemp -d "$PWD/target/lab.XXXXXX")
cd target/motori
export RAYON_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
sandbox-exec -p '(version 1)(allow default)(deny network*)' .venv/bin/python -B "$src/replay.py" "$batch" "$PWD/layout"
