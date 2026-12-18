#!/bin/bash
# Local Apple Silicon release checks. No publish, push or tag operations.
set -euo pipefail
cd "$(dirname "$0")/.."
fail() { echo "$*" >&2; exit 1; }
[[ $(uname -s) == Darwin && $(uname -m) == arm64 ]] || fail "Use an Apple Silicon Mac."
sha=$(git rev-parse HEAD)
clean() {
  local status
  status=$(git status --porcelain --untracked-files=normal) || exit 1
  [[ -z "$status" && $(git rev-parse HEAD) == "$sha" ]] || fail "Expected a clean checkout at $sha."
}
clean
export CARGO_TARGET_DIR="$PWD/target"
dir="$CARGO_TARGET_DIR/macos-check"
proof="$dir/passed"
case ${1:-run} in
  --check)
    [[ -s "$proof" && $(head -1 "$proof") == "$sha" ]] || fail "No passing macOS run for $sha."
    cat "$proof"
    exit 0 ;;
  run|--retry-js) ;;
  *) fail "Usage: scripts/check-macos.sh [--check|--retry-js]" ;;
esac
mkdir -p "$dir"
mkdir "$dir/running" || fail "A macOS check is in progress. Inspect $dir/running."
trap 'rmdir "$dir/running"' EXIT
stage="$dir/$sha.stage"
log="$dir/$sha.log"
if [[ ${1:-run} == --retry-js ]]; then
  log="$dir/$sha.retry-$(date +%s).log"
fi
exec > >(tee "$log") 2>&1
[[ $(node -v) == "v$(cat app/.nvmrc)" ]] || fail "Select the Node version in app/.nvmrc."
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_PROFILE_TEST_DEBUG=0
export PROPTEST_CASES=128 PROPTEST_RNG_SEED=20261124 ENGRAMMA_SKIP_MODEL_TESTS=1
export ENGRAMMA_REQUIRE_APP_UI=1
# napi always supplies --target, even on the host. Share Cargo's release
# artifacts between the CLI and the binding instead of compiling twice.
triple=aarch64-apple-darwin
export ENGRAMMA_BIN="$CARGO_TARGET_DIR/$triple/release/engramma"
unset ENGRAMMA_TEST_ADDON
start=$SECONDS
run() {
  echo "[$((SECONDS-start))s] $*"
  local begin=$SECONDS
  nice -n 19 "$@"
  echo "Completed in $((SECONDS-begin))s"
}
echo "macOS arm64 $sha · $(sw_vers -productVersion) · $(rustc -V) · $(node -v)"
echo "Model-dependent cases skipped as in hosted CI."
if [[ ${1:-run} == --retry-js ]]; then
  python3 -B scripts/mac-stage.py verify "$stage"
  echo "Verified previous Rust stage at $sha. Rebuilding the addon and running all JS tests."
else
  rm -f "$proof" "$stage"
  run cargo fmt --all -- --check
  (
    cd app
    run npm ci --no-audit --no-fund
    run npm run build
  )
  run cargo clippy --all-targets --locked -- -D warnings
  run cargo test --workspace --locked
  run cargo build -p engramma-cli --target "$triple" --release --locked
  [[ $("$ENGRAMMA_BIN" --version) == *"commit ${sha:0:7},"* ]] || fail "CLI commit mismatch."
  clean
  python3 -B scripts/mac-stage.py record "$stage"
fi
(
  cd crates/engramma-node
  run npm ci --no-audit --no-fund
  run npm run build
  run npm test --ignore-scripts
)
clean
python3 -B scripts/mac-stage.py verify "$stage"
printf '%s\nmacOS arm64 · %s · %ss (%s) · clippy, workspace, JS contract passed (CI model skips)\n' \
  "$sha" "$(date -u +%FT%TZ)" "$((SECONDS-start))" "${1:-run}" > "$dir/running/result"
rm -f "$stage"
mv "$dir/running/result" "$proof"
cat "$proof"
