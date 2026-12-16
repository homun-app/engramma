#!/bin/bash
# macOS only. Run from a checkout with app dependencies and Cargo cache ready.
set -eu
cd "$(dirname "$0")/.."
mkdir -p target
lab=$(mktemp -d "$PWD/target/lab.XXXXXX")
echo "$lab"
bin="${CARGO_TARGET_DIR:-target}/debug/engramma"
build_normal() {
  npm --prefix app run build && cargo build --offline -p engramma-cli
}
build_normal
HOME="$lab" ENGRAMMA_NO_UPDATE_CHECK=1 PYTHONDONTWRITEBYTECODE=1 \
  sandbox-exec -p '(version 1)(allow default)(deny network*)' \
  python3 crates/engramma-docs/tests/ocr/valuta.py "$bin"
trap build_normal EXIT
VITE_OCR_LAB="$(cat "$lab/results.json")" npm --prefix app run build
cargo build --offline -p engramma-cli
cp "$bin" "$lab/engramma"
echo "HOME='$lab' ENGRAMMA_NO_UPDATE_CHECK=1 '$lab/engramma' --root '$lab/root' serve"
