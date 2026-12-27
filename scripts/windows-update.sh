#!/usr/bin/env bash
# v0.8.0-beta.8: `self update` and `self uninstall` on Windows (windows.yml).
# It writes the startup entry of the account it runs in, so it runs on a
# GitHub runner alone. The release is served from the loopback.
#
# What it proves: from one version to the next with notes, permissions, an
# assistant connected and the background service on; an update that cannot
# go, or is killed, leaves the version of before; uninstalling takes both
# programs away, and the memory only when asked and never by half.
#
#   scripts/windows-update.sh <folder of the old programs> <folder of the new>
set -euo pipefail

[ "${GITHUB_ACTIONS:-}" = true ] || {
	echo "this writes a startup entry: it runs on a GitHub runner only" >&2
	exit 2
}

here=$(cd "$(dirname "$0")" && pwd)
old=$(cd "$1" && pwd)
new=$(cd "$2" && pwd)
work=$(mktemp -d)
bin="$work/the programs/bin"
exe="$bin/engramma.exe"
served="$work/served"
mkdir -p "$bin" "$work/profile" "$work/local/engramma-cli" "$served"
export USERPROFILE LOCALAPPDATA APPDATA
USERPROFILE=$(cygpath -w "$work/profile")
LOCALAPPDATA=$(cygpath -w "$work/local")
APPDATA="$LOCALAPPDATA"
export MSYS2_ARG_CONV_EXCL='*' PYTHONUTF8=1
export ENGRAMMA_MODEL_DIR="$LOCALAPPDATA\\models"
unset ENGRAMMA_ROOT XDG_CONFIG_HOME ENGRAMMA_SERVICE_DIR ENGRAMMA_NO_UPDATE_CHECK
label=app.homun.engramma
run='HKCU\Software\Microsoft\Windows\CurrentVersion\Run'
receipt="$work/local/engramma-cli/engramma-cli-receipt.json"
memory="$work/profile/.engramma"
py() { python "$(cygpath -w "$here/windows-update.py")" "$@"; }

fail() {
	echo "FAIL: $*" >&2
	ls -laR "$work/the programs" >&2 || true
	tasklist | grep -i engramma >&2 || true
	cat "$work"/*.out "$work/local/Engramma/Logs/serve.log" >&2 || true
	exit 1
}
clean() {
	touch "$work/end" "$work/end2"
	taskkill /F /IM engramma-background.exe >/dev/null 2>&1 || true
	taskkill /F /IM engramma.exe >/dev/null 2>&1 || true
	reg delete "$run" /v "$label" /f >/dev/null 2>&1 || true
	[ -z "${server:-}" ] || kill "$server" 2>/dev/null || true
}
trap clean EXIT

version() { "$1" --version | awk '{print $2}'; }
field() { "$exe" --json service status | python -c "import json,sys; print(json.load(sys.stdin)['$1'])" | tr -d '\r'; }
until_there() {
	for _ in $(seq 1 100); do
		[ -e "$1" ] && return
		sleep 0.2
	done
	fail "$1 did not come"
}
running() {
	for _ in $(seq 1 75); do
		pid=$(field pid)
		[ "$pid" != None ] && [ "$pid" != "${1:-}" ] && [ "$(field port)" != None ] && return
		sleep 0.2
	done
	fail "the service is not running"
}
put_old() {
	cp "$old/engramma.exe" "$old/engramma-background.exe" "$bin/"
	python - "$(cygpath -w "$receipt")" "$(cygpath -w "$work/the programs")" "$from" <<-'PY'
		import json, sys
		file, prefix, version = sys.argv[1:]
		source = {"app_name": "engramma-cli", "name": "engramma", "owner": "homun-app", "release_type": "github"}
		json.dump({"binaries": ["engramma.exe", "engramma-background.exe"], "cdylibs": [],
		           "install_layout": "cargo-home", "install_prefix": prefix, "modify_path": False,
		           "provider": {"source": "cargo-dist", "version": "0.34.0"},
		           "source": source, "version": version}, open(file, "w"))
	PY
}
# both programs are the ones of $1, and nothing else is in their folder
only() {
	cmp "$1/engramma.exe" "$exe" || fail "engramma.exe is not the one expected"
	cmp "$1/engramma-background.exe" "$bin/engramma-background.exe" || fail "engramma-background.exe is not the one expected"
	for _ in $(seq 1 50); do
		[ "$(ls -A "$bin" | wc -l)" -eq 2 ] && return
		sleep 0.2
	done
	fail "something was left beside the programs"
}
none_left() {
	for _ in $(seq 1 50); do
		[ -z "$(ls -A "$bin")" ] && return
		sleep 0.2
	done
	fail "a program stayed"
}
kept() {
	"$exe" --json get "$note" >"$work/note.$1"
	"$exe" --json grants list >"$work/grants.$1"
}

from=$(version "$old/engramma.exe")
to=$(version "$new/engramma.exe")
echo "from $from to $to"
[ "$from" != "$to" ] || fail "the two are one version"

archive=engramma-cli-x86_64-pc-windows-msvc.zip
py zip "$(cygpath -w "$work/right.zip")" "$(cygpath -w "$new/engramma.exe")" "$(cygpath -w "$new/engramma-background.exe")"
py zip "$(cygpath -w "$work/one.zip")" "$(cygpath -w "$new/engramma.exe")"
offer() {
	cp "$1" "$served/$archive"
	(cd "$served" && sha256sum "$archive" >"$archive.sha256")
}
py serve "$(cygpath -w "$served")" "$to" "$(cygpath -w "$work/port")" >"$work/serve.out" 2>&1 &
server=$!
until_there "$work/port"
export ENGRAMMA_UPDATE_API_URL
ENGRAMMA_UPDATE_API_URL="http://127.0.0.1:$(cat "$work/port")"

put_old
"$exe" init
printf 'the boiler is serviced in March' >"$work/note.md"
note=$("$exe" add --source me --confidence stated "$(cygpath -w "$work/note.md")" | awk '{print $NF}' | tr -d '\r')
mkdir "$work/profile/.cursor"
"$exe" connect --client cursor --propose --yes
grep -q engramma "$work/profile/.cursor/mcp.json" || fail "Cursor is not connected"
cp "$work/profile/.cursor/mcp.json" "$work/cursor.before"
"$exe" grants concede --tool cursor --actions read --on default
kept before
grep -q "serviced in March" "$work/note.before" || fail "the note is not there"
"$exe" service install
running
first=$pid

refused() { # what is wrong, words of the answer
	local code=0
	"$exe" self update >"$work/update.out" 2>&1 || code=$?
	cat "$work/update.out"
	[ "$code" != 0 ] || fail "$1: the update went"
	grep -q "$2" "$work/update.out" || fail "$1: said in other words"
	only "$old"
	[ "$(field pid)" = "$first" ] || fail "$1: the service was touched"
}
echo "--- a release without an archive"
refused "no archive" "404"
echo "--- an archive that is not the one of the release"
offer "$work/right.zip"
printf x >>"$served/$archive"
refused "another archive" "its sha256 is"
echo "--- a release without the background program"
offer "$work/one.zip"
refused "one program" "engramma-background.exe is not in the archive"

echo "--- killed while it downloads"
offer "$work/right.zip"
touch "$served/slow"
"$exe" self update >"$work/killed.out" 2>&1 &
until_there "$served/half"
sleep 1
powershell -NoProfile -NonInteractive -Command 'Get-CimInstance Win32_Process | Where-Object { $_.Name -eq "engramma.exe" -and $_.CommandLine -match "self update" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force; "killed $($_.ProcessId)" }' | tee "$work/killed.txt"
grep -q killed "$work/killed.txt" || fail "no update to kill"
mv "$served/slow" "$work/was-slow"
[ "$(version "$exe")" = "$from" ] || fail "the version of before does not start"
[ "$(field pid)" = "$first" ] || fail "the service fell with the update"

echo "--- the update, with an assistant connected"
py mcp "$(cygpath -w "$work/profile/.cursor/mcp.json")" "$(cygpath -w "$work/answers")" "$(cygpath -w "$work/end")" >"$work/mcp.out" 2>&1 &
mcp=$!
until_there "$work/answers"
"$exe" self update >"$work/update.out" 2>&1 || fail "the update did not go"
cat "$work/update.out"
grep -q "service: restarted" "$work/update.out" || fail "the service was not restarted"
[ "$(version "$exe")" = "$to" ] || fail "the new version is not there"
running "$first"
only "$new"
grep -q "\"version\":\"$to\"" "$receipt" || fail "the receipt says another version"
kept after
cmp "$work/note.before" "$work/note.after" || fail "the note changed"
cmp "$work/grants.before" "$work/grants.after" || fail "the permissions changed"
cmp "$work/cursor.before" "$work/profile/.cursor/mcp.json" || fail "the assistant's entry changed"
touch "$work/end"
wait "$mcp" || fail "the assistant's Engramma fell"
cat "$work/mcp.out"
"$exe" self update | grep "is the latest" || fail "not said to be the latest"

echo "--- the memory in use is not deleted by half"
"$exe" service uninstall
py hold "$(cygpath -w "$memory/cells/default.sqlite")" "$(cygpath -w "$work/held")" "$(cygpath -w "$work/end2")" &
hold=$!
until_there "$work/held"
(cd "$memory" && find . -type f | LC_ALL=C sort) >"$work/files.before"
if "$exe" self uninstall --yes --delete-memory >"$work/gone.out" 2>&1; then fail "a memory in use was deleted"; fi
cat "$work/gone.out"
grep -q "nothing in it was removed" "$work/gone.out" || fail "refused in other words"
(cd "$memory" && find . -type f | LC_ALL=C sort) >"$work/files.after"
# counting the other devices may have made a file: none may be missing
[ -z "$(LC_ALL=C comm -23 "$work/files.before" "$work/files.after")" ] || fail "a file of the memory is gone"
only "$new"
touch "$work/end2"
wait "$hold"

echo "--- uninstall keeps the memory"
"$exe" connect --client cursor --propose --yes
"$exe" service install
running
"$exe" self uninstall --yes >"$work/gone.out" 2>&1 || fail "uninstall did not go"
cat "$work/gone.out"
none_left
[ ! -e "$receipt" ] || fail "the receipt stayed"
if reg query "$run" /v "$label" >/dev/null 2>&1; then fail "the startup entry stayed"; fi
if grep -q engramma "$work/profile/.cursor/mcp.json"; then fail "Cursor is still connected"; fi
put_old
kept again
cmp "$work/note.before" "$work/note.again" || fail "the note did not stay"

echo "--- and takes it when asked"
"$exe" self uninstall --yes --delete-memory >"$work/gone.out" 2>&1 || fail "uninstall did not go"
cat "$work/gone.out"
none_left
[ -z "$(ls -Ad "$memory"* 2>/dev/null)" ] || fail "the memory stayed"
echo "windows update: all passed"
