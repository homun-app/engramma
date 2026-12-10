#!/usr/bin/env bash
# v0.7.2: the smoke test of Engramma inside WSL (ci.yml, job `wsl`): the
# Linux binary, as the release ships it, run where a Windows user runs it.
# It proves the binary starts, keeps a memory in the Linux home, finds by
# text, serves on 127.0.0.1, and warns when the memory is on a Windows
# drive. No model: the search is the text one.
#
#   scripts/wsl-smoke.sh <path to the engramma binary>
set -euo pipefail

bin=$(realpath "$1")
chmod +x "$bin"
work=$(mktemp -d)
trap 'kill "${server:-}" 2>/dev/null || true; rm -rf "$work"' EXIT

echo "kernel: $(cat /proc/sys/kernel/osrelease) distro: ${WSL_DISTRO_NAME:-?}"
"$bin" --version

export ENGRAMMA_NO_UPDATE_CHECK=1
root="$HOME/.engramma-smoke"
rm -rf "$root"
"$bin" --root "$root" init 2>"$work/init.err"
if grep -q "Windows drive" "$work/init.err"; then
	echo "FAIL: a memory in the Linux home was taken for a Windows drive" >&2
	exit 1
fi

printf 'Claudio lives in Milan, in the Isola district.\n' >"$work/home.md"
printf 'Gaia drinks green tea, never coffee.\n' >"$work/tea.md"
"$bin" --root "$root" add --no-embed --source user --confidence stated --title "Claudio's home" "$work/home.md"
"$bin" --root "$root" add --no-embed --source user --confidence stated --title "Gaia's tea" "$work/tea.md"
"$bin" --root "$root" search "green tea" | tee "$work/search.out"
grep -q "Gaia's tea" "$work/search.out"

"$bin" --root "$root" serve >"$work/serve.out" 2>"$work/serve.err" &
server=$!
entry=
for _ in $(seq 1 50); do
	entry=$(grep -o 'http://127\.0\.0\.1:[0-9]*/enter?token=[0-9a-f]*' "$work/serve.out" || true)
	[ -n "$entry" ] && break
	sleep 0.2
done
if [ -z "$entry" ]; then
	cat "$work/serve.err" >&2
	echo "FAIL: serve printed no way in" >&2
	exit 1
fi
# the way in gives the session; the API answers behind it (a binary built
# without the app has no page at /, the API it always has)
origin=${entry%%/enter*}
curl -s -o /dev/null -c "$work/jar" "$entry"
code=$(curl -s -o "$work/openapi.json" -w '%{http_code}' -b "$work/jar" "$origin/api/v1/openapi.json")
echo "serve answered $code at $origin/api/v1/openapi.json"
if [ "$code" != 200 ] || ! grep -q '"openapi"' "$work/openapi.json"; then
	echo "FAIL: the API did not answer behind the session" >&2
	exit 1
fi
kill "$server"
wait "$server" 2>/dev/null || true
server=

# on the Windows drive: it works, and it says so
windows="/mnt/c/engramma-smoke-$$"
"$bin" --root "$windows" init 2>"$work/drive.err"
cat "$work/drive.err"
rm -rf "$windows"
grep -q "warning: the memory is on a Windows drive" "$work/drive.err"

echo "wsl smoke: ok"
