#!/bin/bash
# Optional online provisioning only. Weights never enter app/dist.
set -euo pipefail
cd "$(dirname "$0")/.."
src=$PWD/crates/engramma-docs/tests/ocr
mkdir -p target/motori
cd target/motori
if [[ ! -d .venv ]]; then uv venv --python 3.12; fi
uv pip install --python .venv/bin/python tesserocr==2.13.0 rapidocr==3.10.1 onnxruntime==1.32.0 \
  pillow==13.0.0 numpy==2.5.5 opencv-python-headless==5.1.0.95 psutil==7.2.2
while read -r hash file; do
  if [[ -f $file ]]; then continue; fi
  case "$file" in
    tess*) mkdir -p "${file%/*}"
      url="https://raw.githubusercontent.com/tesseract-ocr/${file%/*}/main/${file##*/}" ;;
    *.onnx)
      version=PP-OCRv6
      stage=rec
      if [[ $file == *v5* ]]; then version=PP-OCRv5; fi
      if [[ $file == *_det_* ]]; then stage=det; fi
      url="https://www.modelscope.cn/models/RapidAI/RapidOCR/resolve/v3.10.0/onnx/$version/$stage/$file" ;;
    *) exit 2 ;;
  esac
  curl -fsSL --retry 2 "$url" -o "$file.part"
  echo "$hash  $file.part" | shasum -a 256 -c -
  mv "$file.part" "$file"
done < "$src/models.sha256"
shasum -a 256 -c "$src/models.sha256"
