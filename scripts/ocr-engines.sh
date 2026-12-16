#!/bin/bash
# macOS. Run after the two fixture labs and model provisioning (docs/report/ocr-engines.md).
set -euo pipefail
cd "$(dirname "$0")/.."
src=$PWD/crates/engramma-docs/tests/ocr
models=$PWD/target/motori
python=$models/.venv/bin/python
bin=${CARGO_TARGET_DIR:-"$PWD/target"}/debug/engramma
offline() {
  sandbox-exec -p '(version 1)(allow default)(deny network*)' "$@"
}
normal() {
  npm --prefix app run build && cargo build --offline -p engramma-cli
}
preview() {
  trap normal EXIT
  VITE_OCR_ENGINES="$(cat "$lab/results.json")" npm --prefix app run build
  cargo build --offline -p engramma-cli
  cp "$bin" "$lab/engramma"
  echo "HOME='$lab' ENGRAMMA_NO_UPDATE_CHECK=1 '$lab/engramma' --root '$lab/root' serve"
}
if [[ $# != 2 ]]; then
  echo "Usage: $0 target/lab.documents target/lab.series | --preview target/lab.results" >&2
  exit 2
fi
if [[ $1 == --preview ]]; then
  lab=$(cd "$2" && pwd)
  [[ $lab == "$PWD"/target/lab.* && -s $lab/results.json && ! -e $lab/engramma ]]
  preview
  exit
fi
old=$(cd "$1" && pwd)
series=$(cd "$2" && pwd)
(cd "$models" && shasum -a 256 -c "$src/models.sha256")
if [[ ${OCR_CROP:-0} == 1 ]]; then export OCR_RUNTIME=1; fi
if [[ ${OCR_RUNTIME:-0} == 1 ]]; then
  scripts/ocr-tract.sh --runtime
  if [[ ${OCR_CROP:-0} == 1 ]]; then scripts/ocr-crop.sh; fi
fi
normal
batch=$(mktemp -d "$PWD/target/lab.XXXXXX")
lab=$(mktemp -d "$PWD/target/lab.XXXXXX")
echo "OCR $batch  App $lab"
cargo test --offline -p engramma-cli --bin engramma --no-run --message-format=json > "$batch/build"
seed=$(python3 -c 'import json,sys; print(next(m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == "engramma"))' < "$batch/build")
(
  cd "$models"
  export RAYON_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1 PYTHONDONTWRITEBYTECODE=1
  export ENGRAMMA_NO_UPDATE_CHECK=1 HOME="$batch"
  offline "$python" "$src/motori.py" prepare "$old" "$series"
  if [[ ${OCR_CROP:-0} == 1 ]]; then
    offline "$python" "$src/freeze.py"
  fi
  for model in $(offline "$python" "$src/motori.py" list); do
    echo "$model $(uptime)"
    offline "$python" "$src/motori.py" "$model" "$("$python" -c 'import time; print(time.time())')"
  done
  "$python" "$src/percorso.py" "$bin" "$seed" | tee "$batch/path.log"
  OCR_MAX_MIB=512 "$python" "$src/percorso.py" "$bin" "$seed" | tee "$batch/low.log"
  if [[ ${OCR_CROP:-0} == 1 ]]; then
    offline "$python" "$src/replay_crop.py" | tee "$batch/pixels.log"
    offline "$python" "$src/geometry.py" | tee "$batch/geometry.log"
    replay=$(mktemp -d "${batch%/*}/lab.XXXXXX")
    echo "Replay $replay"
    (export HOME="$replay" OCR_REPLAY=1
     offline "$python" "$src/valuta.py" "$bin" "$seed" motori "$batch")
  fi
  export HOME="$lab"
  offline "$python" "$src/valuta.py" "$bin" "$seed" motori "$batch"
  if [[ ${OCR_CROP:-0} == 1 ]]; then
    offline "$python" "$src/crop_summary.py" "$batch" "$lab"
  fi
)
preview
