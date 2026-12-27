#!/usr/bin/env bash
# v0.8.0-beta.8: Engramma in the background on Windows (windows.yml). It
# writes the startup entry of the account it runs in and makes a throwaway
# account, so it runs on a GitHub runner alone.
#
# What it proves: on, status, a server that falls comes back, no window, the
# line of the registry starts it, off in Windows's own settings is said, off
# stops it clean, self uninstall takes it away, and an account that is no
# administrator can do it. What it does not: a real sign-in. The line is
# read back from the registry and started as Windows would.
#
#   scripts/windows-background.sh <path to engramma.exe>
set -euo pipefail

[ "${GITHUB_ACTIONS:-}" = true ] || {
	echo "this writes a startup entry and makes an account: it runs on a GitHub runner only" >&2
	exit 2
}

here=$(cd "$(dirname "$0")" && pwd)
from=$(cd "$(dirname "$1")" && pwd)
work=$(mktemp -d)
# a path with a space, as most profiles of people have
bin="$work/the programs/engramma.exe"
mkdir -p "$work/the programs" "$work/profile" "$work/local"
cp "$from/engramma.exe" "$from/engramma-background.exe" "$work/the programs/"
export USERPROFILE LOCALAPPDATA APPDATA
USERPROFILE=$(cygpath -w "$work/profile")
LOCALAPPDATA=$(cygpath -w "$work/local")
APPDATA="$LOCALAPPDATA"
export ENGRAMMA_NO_UPDATE_CHECK=1 MSYS2_ARG_CONV_EXCL='*'
export ENGRAMMA_MODEL_DIR="$LOCALAPPDATA\\models"
unset ENGRAMMA_ROOT XDG_CONFIG_HOME ENGRAMMA_SERVICE_DIR
label=app.homun.engramma
run='HKCU\Software\Microsoft\Windows\CurrentVersion\Run'
approved='HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run'
log="$work/local/Engramma/Logs/serve.log"

tell() {
	"$bin" service status >&2 || true
	reg query "$run" >&2 || true
	tasklist | grep -i engramma >&2 || true
	cat "$log" >&2 || true
}
fail() {
	echo "FAIL: $*" >&2
	tell
	exit 1
}
trap 'taskkill /F /IM engramma-background.exe >/dev/null 2>&1 || true; reg delete "$run" /v "$label" /f >/dev/null 2>&1 || true' EXIT

field() { "$bin" --json service status | python -c "import json,sys; print(json.load(sys.stdin)['$1'])" | tr -d '\r'; }
count() {
	local list
	list=$(tasklist /FO CSV /NH) || return 1
	# itself a proof that the list was read
	grep -qi 'bash.exe' <<<"$list" || return 1
	grep -ci "^\"$1\"" <<<"$list" || true
}
# running again, with a server other than $1
running() {
	for _ in $(seq 1 75); do
		pid=$(field pid)
		[ "$pid" != None ] && [ "$pid" != "${1:-}" ] && [ "$(field port)" != None ] && return
		sleep 0.2
	done
	fail "the service is not running"
}
none_left() {
	for _ in $(seq 1 50); do
		[ "$(count engramma-background.exe)" = 0 ] && [ "$(count engramma.exe)" = 0 ] && return
		sleep 0.2
	done
	fail "a process stayed"
}

"$bin" init

echo "--- on"
# through a pipe: a background program that held it would keep `cat` waiting
timeout 60 bash -c '"$1" service install | cat' _ "$bin" >"$work/install.out" || fail "install did not come back"
cat "$work/install.out"
grep -q "service: running" "$work/install.out" || fail "the service is not said to be running"
running
first=$pid
reg query "$run" /v "$label"
"$bin" service status
[ "$(field off_at_login)" = False ] || fail "said to be off at sign-in"
"$bin" app --no-open >"$work/app.out" 2>&1 || fail "app did not find the service"
[ "$(field pid)" = "$first" ] || fail "app started another server"

echo "--- no window"
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(cygpath -w "$here/windows-background.ps1")" windows "$(cygpath -w "$bin")" ||
	fail "a window is open"

echo "--- a server that falls comes back"
taskkill /F /PID "$first" >/dev/null
running "$first"
grep -q "starts again in 1 s" "$log" || fail "the fall is not in the log"
echo "fell as $first, back as $pid"

echo "--- the background program is killed: its server goes too"
taskkill /F /IM engramma-background.exe >/dev/null
none_left
[ "$(field state)" = stopped ] || fail "not said to be stopped"

echo "--- the line of the registry, started as at sign-in"
# with a variable that names another memory, where there is none: the line wins
ENGRAMMA_ROOT=$(cygpath -w "$work/another") powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(cygpath -w "$here/windows-background.ps1")" signin "$label"
running
again=$pid
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(cygpath -w "$here/windows-background.ps1")" signin "$label"
sleep 2
[ "$(count engramma-background.exe)" = 1 ] || fail "two background programs for one memory"
[ "$(field pid)" = "$again" ] || fail "the second one took the place of the first"

echo "--- turned off in Windows's own settings"
reg add "$approved" /v "$label" /t REG_BINARY /d 030000000000000000000000 /f >/dev/null
"$bin" service status | grep "Settings > Apps > Startup" || fail "off in Settings is not said"
reg delete "$approved" /v "$label" /f >/dev/null

echo "--- off"
"$bin" service uninstall
none_left
# a server that stops well takes its file away; a killed one leaves it
[ ! -e "$work/profile/.engramma/serve.json" ] || fail "the server did not stop clean"
if reg query "$run" /v "$label" >/dev/null 2>&1; then fail "the startup entry stayed"; fi
[ "$(field installed)" = False ] || fail "still said to be installed"

echo "--- self uninstall takes it away"
"$bin" service install
running
code=0
"$bin" self uninstall --yes >"$work/gone.out" 2>&1 || code=$?
cat "$work/gone.out"
# 3: no install receipt, so the program itself stays
[ "$code" = 3 ] || fail "self uninstall ended with $code"
grep -q "Removed the background service" "$work/gone.out" || fail "the service was not removed"
none_left
if reg query "$run" /v "$label" >/dev/null 2>&1; then fail "the startup entry stayed"; fi
[ ! -e "$work/local/Engramma/Logs" ] || fail "the log stayed"

echo "--- an account that is no administrator"
powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$(cygpath -w "$here/windows-background.ps1")" account "$(cygpath -w "$work/the programs")" ||
	fail "a plain account could not"

echo "windows background: ok"
