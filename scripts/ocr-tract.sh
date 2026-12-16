#!/bin/bash
# After building engramma-cli in debug mode.
set -euo pipefail
cd "$(dirname "$0")/.."
src=$PWD/crates/engramma-docs/tests/ocr
input=$(cd "$1" && pwd)/6-scansione-1.png
deps=${CARGO_TARGET_DIR:-"$PWD/target"}/debug/deps
lib=$(ls -t "$deps"/libtract_onnx-*.rlib | sed -n '1p')
rustc --edition 2021 "$src/tract.rs" -L dependency="$deps" --extern tract_onnx="$lib" -o target/motori/tract
cd target/motori
shasum -a 256 -c "$src/models.sha256"
sandbox-exec -p '(version 1)(allow default)(deny network*)' .venv/bin/python "$src/parita.py" "$input"
sandbox-exec -p '(version 1)(allow default)(deny network*)' ./tract PP-OCRv6_*.onnx
