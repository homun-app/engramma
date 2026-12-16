#!/bin/bash
# Choose rectangles on one local synthetic raster. No index writes.
set -euo pipefail
cd "$(dirname "$0")/.."
batch=$(cd "$1" && pwd -P)
[[ "$batch" == "$PWD"/target/lab.* && ( -f "$batch/Regioni.pdf" || -f "$batch/Unioni.pdf" ) ]]
src=$PWD/crates/engramma-docs/tests/ocr
trial=$(mktemp -d "$PWD/target/lab.XXXXXX")
echo "Prova $trial. Trascina un rettangolo per tabella, Spazio conferma, Esc termina."
cd target/motori
export HOME=$trial RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OCR_REGIONS=1 OCR_RUNTIME=1
sandbox-exec -p '(version 1)(allow default)(deny network*)' .venv/bin/python -B "$src/seleziona.py" "$batch" "$2"
