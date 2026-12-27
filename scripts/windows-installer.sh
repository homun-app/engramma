#!/usr/bin/env bash
# v0.8.0-beta.8: what a release gives to Windows, installed as a person does
# (windows.yml): the archive and the PowerShell installer cargo-dist made,
# served from the loopback. It writes the PATH and the startup entry of the
# account it runs in, so it runs on a GitHub runner alone.
#
#   scripts/windows-installer.sh <folder of the artifacts of dist>
set -euo pipefail

[ "${GITHUB_ACTIONS:-}" = true ] || {
	echo "this writes the PATH and a startup entry: it runs on a GitHub runner only" >&2
	exit 2
}

here=$(cd "$(dirname "$0")" && pwd)
served=$(cd "$1" && pwd)
work=$(mktemp -d)
bin="$work/the programs/bin"
exe="$bin/engramma.exe"
mkdir -p "$work/profile" "$work/local"
export USERPROFILE LOCALAPPDATA APPDATA CARGO_HOME
USERPROFILE=$(cygpath -w "$work/profile")
LOCALAPPDATA=$(cygpath -w "$work/local")
APPDATA="$LOCALAPPDATA"
export MSYS2_ARG_CONV_EXCL='*' PYTHONUTF8=1
export ENGRAMMA_MODEL_DIR="$LOCALAPPDATA\\models"
unset ENGRAMMA_ROOT XDG_CONFIG_HOME ENGRAMMA_SERVICE_DIR ENGRAMMA_NO_UPDATE_CHECK
run='HKCU\Software\Microsoft\Windows\CurrentVersion\Run'
receipt="$work/local/engramma-cli/engramma-cli-receipt.json"
py() { python "$(cygpath -w "$here/windows-update.py")" "$@"; }

fail() {
	echo "FAIL: $*" >&2
	ls -laR "$work/the programs" >&2 || true
	cat "$work"/*.out "$receipt" >&2 || true
	exit 1
}
clean() {
	taskkill /F /IM engramma-background.exe >/dev/null 2>&1 || true
	taskkill /F /IM engramma.exe >/dev/null 2>&1 || true
	reg delete "$run" /v app.homun.engramma /f >/dev/null 2>&1 || true
	[ -z "${server:-}" ] || kill "$server" 2>/dev/null || true
}
trap clean EXIT

archive="$served/engramma-cli-x86_64-pc-windows-msvc.zip"
(cd "$served" && sha256sum -c "$(basename "$archive").sha256") || fail "the checksum is of another archive"
python - "$(cygpath -w "$archive")" <<-'PY'
	import re, sys, zipfile
	with zipfile.ZipFile(sys.argv[1]) as z:
	    names = [n.replace("\\", "/").split("/")[-1] for n in z.namelist()]
	    print(names)
	    for name in ("engramma.exe", "engramma-background.exe"):
	        assert names.count(name) == 1, f"{name} is not there once"
	        program = z.read(next(n for n in z.namelist() if n.replace("\\", "/").split("/")[-1] == name))
	        # a new computer does not have the C++ runtime: the names of the
	        # libraries a program asks for are in it, each closed by a zero
	        asks = {n.lower() for n in re.findall(rb"([\w.-]+\.dll)\0", program, re.I)}
	        assert b"kernel32.dll" in asks, f"the libraries of {name} were not read"
	        wrong = [n for n in asks if re.match(rb"vcruntime|msvcp|concrt|ucrtbased", n)]
	        assert not wrong, f"{name} needs the C++ runtime: {wrong}"
PY

version=$(python -c 'import re; print(re.search(r"(?m)^version = \"(.*)\"$", open("Cargo.toml").read())[1])' | tr -d '\r')
py serve "$(cygpath -w "$served")" "$version" "$(cygpath -w "$work/port")" >"$work/serve.out" 2>&1 &
server=$!
for _ in $(seq 1 50); do
	[ -e "$work/port" ] && break
	sleep 0.2
done
base="http://127.0.0.1:$(cat "$work/port")"
export ENGRAMMA_UPDATE_API_URL="$base" ENGRAMMA_CLI_DOWNLOAD_URL="$base"

# Windows's own PowerShell, 5.1, is the one a person opens
install() {
	CARGO_HOME=$(cygpath -w "$work/the programs") env -u PSModulePath \
		powershell -NoProfile -ExecutionPolicy ByPass -c "irm $base/engramma-cli-installer.ps1 | iex"
}
echo "--- the installer"
install
[ -f "$exe" ] && [ -f "$bin/engramma-background.exe" ] || fail "a program was not installed"
said=$("$exe" --version)
echo "$said"
case "$said" in *dirty*) fail "built from sources that were touched" ;; "engramma $version "*) ;; *) fail "another version" ;; esac
reg query 'HKCU\Environment' /v Path | grep -qF 'the programs\bin' || fail "the PATH does not have it"
"$exe" --json self update --check >"$work/check.out" || fail "self update --check"
python - "$(cygpath -w "$work/check.out")" <<-'PY' || fail "the update does not know the installation"
	import json, sys
	said = json.load(open(sys.argv[1], encoding="utf-8"))
	print(said)
	assert said["receipt"] is True and said["installed_binary"] is True and said["outdated"] is False
PY

echo "--- it works, and stays on"
"$exe" init
printf 'the boiler is serviced in March' >"$work/note.md"
"$exe" add --source me --confidence stated "$(cygpath -w "$work/note.md")"
"$exe" search boiler | grep -q "serviced in March" || fail "the note is not found"
"$exe" service install
port=None
for _ in $(seq 1 75); do
	port=$("$exe" --json service status | python -c "import json,sys; print(json.load(sys.stdin)['port'])" | tr -d '\r')
	[ "$port" != None ] && break
	sleep 0.2
done
[ "$port" != None ] || fail "the service is not running"
# the interface is inside a program that is released
"$exe" app --no-open >"$work/app.out" 2>&1 || fail "engramma app"
way=$(grep -oE 'http://127\.0\.0\.1:[0-9]+/enter[^[:space:]]*' "$work/app.out" | head -1)
[ -n "$way" ] || fail "no way in"
curl -sfL -c "$work/cookies" -b "$work/cookies" "$way" >"$work/page" || fail "the app does not open"
grep -qi '<html' "$work/page" && grep -q '/assets/' "$work/page" || fail "the program has no interface"

echo "--- the installer again, with Engramma on: it cannot, and breaks nothing"
sha256sum "$exe" "$bin/engramma-background.exe" >"$work/before.sums"
asked=$(grep -c 'GET /engramma-cli-x86_64-pc-windows-msvc.zip ' "$work/serve.out")
if install >"$work/again.out" 2>&1; then fail "it wrote over a program in use"; fi
cat "$work/again.out"
[ "$(grep -c 'GET /engramma-cli-x86_64-pc-windows-msvc.zip ' "$work/serve.out")" -gt "$asked" ] || fail "it stopped before the archive"
grep -q 'installing to' "$work/again.out" || fail "it stopped before the programs"
sha256sum -c "$work/before.sums" || fail "a program was changed"
[ "$("$exe" --json service status | python -c "import json,sys; print(json.load(sys.stdin)['port'])" | tr -d '\r')" = "$port" ] || fail "the service was broken"

echo "--- away"
cp "$exe" "$work/aside.exe"
"$exe" self uninstall --yes
for _ in $(seq 1 50); do
	[ -z "$(ls -A "$bin")" ] && break
	sleep 0.2
done
[ -z "$(ls -A "$bin")" ] || fail "a program stayed"
[ ! -e "$receipt" ] || fail "the receipt stayed"
if reg query "$run" /v app.homun.engramma >/dev/null 2>&1; then fail "the startup entry stayed"; fi
"$work/aside.exe" search boiler | grep -q "serviced in March" || fail "the memory was not kept"
echo "windows installer: all passed"
