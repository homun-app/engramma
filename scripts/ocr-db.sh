#!/bin/bash
# macOS, with the OCR crop lab and local models already provisioned.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
src=$repo/crates/engramma-docs/tests/ocr
models=$repo/target/motori
old=$(cd "${1:-target/lab.aEJ0g0}" && pwd -P)
[[ -d "$old/frozen" && -s "$old/cases.json" ]]
bin=${CARGO_TARGET_DIR:-"$repo/target"}/debug/engramma
batch=$(mktemp -d "$repo/target/lab.XXXXXX")
full=$(mktemp -d "$repo/target/lab.XXXXXX")
lab=$(mktemp -d "$repo/target/lab.XXXXXX")
echo "Replay $batch  Full $full  App $lab"
(cd "$models" && shasum -a 256 -c "$src/models.sha256")
scripts/ocr-crop.sh
rustc --edition 2021 --test "$src/db.rs" -o "$batch/db-test"
"$batch/db-test"
rustc --edition 2021 -O --crate-type cdylib -C strip=symbols "$src/db.rs" -o "$models/db.dylib"
cargo build --offline -p engramma-cli
cargo test --offline -p engramma-cli --bin engramma --no-run --message-format=json >"$batch/build"
seed=$(python3 -c 'import json,sys; print(next(m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == "engramma"))' <"$batch/build")
(
  cd "$models"
  export OCR_RUNTIME=1 OCR_DB=1 ENGRAMMA_NO_UPDATE_CHECK=1 PYTHONDONTWRITEBYTECODE=1
  export RAYON_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
  py=$models/.venv/bin/python
  offline() {
    HOME="$1" sandbox-exec -p '(version 1)(allow default)(deny network*)' "$py" "${@:2}"
  }
  offline "$batch" "$src/griglie.py" "$old"
  offline "$batch" "$src/db_audit.py" | tee "$batch/coords.log"
  for m in tract_direct tract_db tract_rows tract_pca tract_trunc; do
    offline "$batch" "$src/db.py" "$m"
  done
  cp "$batch/cases.json" "$full"
  for m in tessdata_fast tract_db tract_rows tract_direct; do
    dest=$full
    if [[ $m == tessdata_fast ]]; then dest=$batch; fi
    offline "$dest" "$src/motori.py" "$m" "$("$py" -c 'import time;print(time.time())')"
  done
  offline "$lab" "$src/valuta.py" "$bin" "$seed" motori "$batch"
  "$py" "$src/verifica_runtime.py" "$lab" | tee "$batch/audit.log"
  "$py" "$src/ripeti.py" "$batch" | tee "$batch/quiet.log"
  "$py" "$src/percorso.py" "$bin" "$seed" | tee "$batch/path.log"
  OCR_MAX_MIB=200 "$py" "$src/percorso.py" "$bin" "$seed" | tee "$batch/limit.log"
  "$py" "$src/viewer.py" "$bin" "$batch" | tee "$batch/viewer.log"
  offline "$batch" "$src/risorse.py" "$batch" "$lab" "$full"
)
scripts/ocr-engines.sh --preview "$lab"
