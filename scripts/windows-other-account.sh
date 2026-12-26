#!/usr/bin/env bash
# v0.8.0-beta.8: another account of the computer cannot read the keys
# (windows.yml). It makes a throwaway local account, so it runs on a
# GitHub runner alone. The memory is in a folder everyone may read: what
# keeps the keys private is Engramma, not the profile.
#
#   scripts/windows-other-account.sh <path to the engramma binary>
set -euo pipefail

[ "${GITHUB_ACTIONS:-}" = true ] || {
	echo "this makes a local account: it runs on a GitHub runner only" >&2
	exit 2
}

fail() {
	echo "FAIL: $*" >&2
	exit 1
}

bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
export ENGRAMMA_NO_UPDATE_CHECK=1 MSYS2_ARG_CONV_EXCL='*'
open='C:\engramma-open'
mkdir -p "$(cygpath -u "$open")"
icacls "$open" /grant '*S-1-1-0:(OI)(CI)RX' >/dev/null

# the control: an ordinary file here, and an ordinary folder
printf 'anyone\n' >"$(cygpath -u "$open")/ordinary.txt"

root="$open\\memory"
"$bin" --root "$root" init
"$bin" --root "$root" grants tool add smoke
"$bin" --root "$root" agent-key smoke >/dev/null
"$bin" --root "$root" serve >serve.out 2>serve.err &
server=$!
trap 'kill "$server" 2>/dev/null || true' EXIT
for _ in $(seq 1 100); do
	[ -f "$(cygpath -u "$root")/serve.json" ] && break
	sleep 0.2
done
[ -f "$(cygpath -u "$root")/serve.json" ] || fail "serve left no serve.json"

find "$(cygpath -u "$root")" -type f | while read -r file; do cygpath -w "$file"; done >files.txt
for needed in device.key grants.db serve.json .agent-keys; do
	grep -qF "$needed" files.txt || fail "$needed is not there: nothing would be proven of it"
done

export OPEN="$open" LIST
LIST=$(cygpath -w "$PWD/files.txt")
powershell -NoProfile -NonInteractive -File "$(cygpath -w "$(dirname "$0")/windows-other-account.ps1")"
