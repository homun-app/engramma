#!/bin/bash
# macOS only. Run from a checkout with app dependencies and Cargo cache ready.
set -eu
if [[ $# -gt 1 || ( $# -eq 1 && $1 != progressiva ) ]]; then
  echo "Usage: $0 [progressiva]" >&2
  exit 2
fi
cd "$(dirname "$0")/.."
mkdir -p target
lab=$(mktemp -d "$PWD/target/lab.XXXXXX")
echo "$lab"
bin="${CARGO_TARGET_DIR:-target}/debug/engramma"
build_normal() {
  npm --prefix app run build && cargo build --offline -p engramma-cli
}
build_normal
cargo test --offline -p engramma-cli --bin engramma --no-run --message-format=json > "$lab.test-build"
seed=$(python3 -c 'import json,sys; print(next(m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == "engramma"))' < "$lab.test-build")
rm "$lab.test-build"
HOME="$lab" ENGRAMMA_NO_UPDATE_CHECK=1 PYTHONDONTWRITEBYTECODE=1 \
  sandbox-exec -p '(version 1)(allow default)(deny network*)' \
  python3 crates/engramma-docs/tests/ocr/valuta.py "$bin" "$seed" "$@"
trap build_normal EXIT
VITE_OCR_LAB="$(python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), separators=(",",":")))' < "$lab/results.json")" npm --prefix app run build
if [[ ${1:-} != progressiva ]]; then cp "$lab"/preview-*.png app/dist/; fi
cargo build --offline -p engramma-cli
cp "$bin" "$lab/engramma"
echo "HOME='$lab' ENGRAMMA_NO_UPDATE_CHECK=1 '$lab/engramma' --root '$lab/root' serve"
