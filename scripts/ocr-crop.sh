#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
src=crates/engramma-docs/tests/ocr/crop.rs
rustc --edition 2021 --test "$src" -o target/motori/crop-test
target/motori/crop-test
rustc --edition 2021 -O --crate-type cdylib -C strip=symbols "$src" -o target/motori/crop.dylib
