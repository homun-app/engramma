#!/bin/bash
# macOS, with the OCR crop lab and local models already provisioned.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
src=$repo/crates/engramma-docs/tests/ocr
models=$repo/target/motori
old=$(cd "${1:-target/lab.AwRZBw}" && pwd -P)
[[ -d "$old/frozen" && -s "$old/cases.json" ]]
bin=${CARGO_TARGET_DIR:-"$repo/target"}/debug/engramma
batch=$(mktemp -d "$repo/target/lab.XXXXXX")
audit=$(mktemp -d "$repo/target/lab.XXXXXX")
lab=$(mktemp -d "$repo/target/lab.XXXXXX")
echo "Batch $batch  RTen $audit  App $lab"
(cd "$models" && shasum -a 256 -c "$src/models.sha256")
(cd "$models" && echo 'c11f4033da75e9c4d41c403ef356e89caa0a37a7d111b55461e7d5ba856bb6b6  structure.onnx' | shasum -a 256 -c -)
if [[ ${OCR_SPANS:-0} == 1 ]]; then
  export OCR_REGIONS=1
  regions=$(cd "${2:-target/lab.VvEWbr}" && pwd -P)
  (cd "$models" && shasum -a 256 -c - <<'EOF'
7790c0c13ce064782c9d22ebeb16b4da8216f83d3ba576da962c106ef58386da  sla.onnx
59c81a3a2923042d85034ffc487f8f47e4854117e879aef89b2b9f728fb4922a  heron.onnx
EOF
  )
fi
if [[ ${OCR_REGIONS:-0} == 1 ]]; then
  matrices=$(cd "${2:-target/lab.GVHeK9}" && pwd -P)
  (cd "$models" && echo 'ffb22794497a7092ad949bca248f22ff860fb457e6402986e09f6023b6e91c88  detection.onnx' | shasum -a 256 -c -)
fi
mkdir -p "$audit/probe/src"
cp "$src/tatr.rs" "$audit/probe/src/main.rs"
cat >"$audit/probe/Cargo.toml" <<'EOF'
[workspace]
[package]
name="engramma-tatr-probe"
version="0.1.0"
edition="2021"
[dependencies]
rten="=0.28.0"
rten-tensor="=0.28.0"
EOF
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-"$repo/target"}
cargo build --offline --release --manifest-path "$audit/probe/Cargo.toml"
cargo build --offline -p engramma-cli
cargo test --offline -p engramma-cli --bin engramma --no-run --message-format=json >"$batch/build"
seed=$(python3 -c 'import json,sys; print(next(m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["target"]["name"] == "engramma"))' <"$batch/build")
(
  cd "$models"
  export OCR_RUNTIME=1 OCR_TABLES=1 RTEN_NUM_THREADS=1 ENGRAMMA_NO_UPDATE_CHECK=1 PYTHONDONTWRITEBYTECODE=1
  export RAYON_NUM_THREADS=1 OMP_THREAD_LIMIT=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
  py=$models/.venv/bin/python
  offline() {
    HOME="$1" sandbox-exec -p '(version 1)(allow default)(deny network*)' "$py" "${@:2}"
  }
  if [[ ${OCR_SPANS:-0} == 1 ]]; then
    offline "$batch" "$src/pagine_regioni.py" "$regions" --spans
    engines=(tract_rows selected ruling sla localized auto_sla heron_sla tessdata_fast)
  elif [[ ${OCR_REGIONS:-0} == 1 ]]; then
    offline "$batch" "$src/pagine_regioni.py" "$matrices"
    engines=(tract_rows localized selected tessdata_fast)
  else
    offline "$batch" "$src/matrici.py" "$old"
    engines=(tract_rows separatori tatr tessdata_fast)
  fi
  for m in "${engines[@]}"; do
    offline "$batch" "$src/motori.py" "$m" "$("$py" -c 'import time;print(time.time())')"
  done
  if [[ ${OCR_SPANS:-0} == 1 ]]; then
    roi=$batch/lab.roi
    mkdir "$roi"
    cp "$batch/selection.json" "$roi"
    "$py" -c 'import json,sys; print(json.dumps([c for c in json.load(open(sys.argv[1])) if c[-1]=="Unioni"]))' "$batch/cases.json" >"$roi/cases.json"
    for m in selected ruling sla auto_sla heron_sla; do
      OCR_ROI_CROP=1 offline "$roi" "$src/motori.py" "$m" "$(date +%s)"
    done
  fi
  offline "$lab" "$src/valuta.py" "$bin" "$seed" motori "$batch"
  "$py" "$src/ripeti.py" "$old" | tee "$batch/quiet.log"
  offline "$batch" "$src/topologia.py" "$batch" "$lab" | tee "$batch/report.log"
  cp "$batch/cases.json" "$audit"
  if [[ ${OCR_REGIONS:-0} == 1 ]]; then
    offline "$audit" "$src/audit_regioni.py" "$CARGO_TARGET_DIR/release/engramma-tatr-probe" "$batch" | tee "$audit/log"
  else
    offline "$audit" "$src/verifica_tatr.py" "$CARGO_TARGET_DIR/release/engramma-tatr-probe" | tee "$audit/log"
  fi
  "$py" "$src/viewer.py" "$bin" "$old" | tee "$batch/viewer.log"
  "$py" "$src/percorso.py" "$bin" "$seed" | tee "$batch/path.log"
  for n in 200 320 400 512; do
    OCR_MAX_MIB=$n "$py" "$src/percorso.py" "$bin" "$seed" | tee "$batch/limit$n.log"
  done
)
scripts/ocr-engines.sh --preview "$lab"
