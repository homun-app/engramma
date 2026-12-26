#!/usr/bin/env bash
# v0.8.0-beta.8: the smoke test of the NATIVE Windows binary (windows.yml),
# under Git Bash on a Windows runner. It proves the binary starts, keeps
# the memory in the profile and not where Git Bash's HOME points, writes
# and finds a note, serves on 127.0.0.1, speaks MCP on stdio, connects the
# assistants whose file it writes — and refuses, in words, what is not
# there yet: the background service. Synthetic notes, no model: text search.
#
# On a Unix machine it runs too, without the refusals: the script itself
# can be tried before a runner is asked.
#
#   scripts/windows-smoke.sh <path to the engramma binary>
set -euo pipefail

bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work=$(mktemp -d)
server=
trap 'kill "${server:-}" 2>/dev/null || true; rm -rf "$work" 2>/dev/null || true' EXIT

fail() {
	echo "FAIL: $*" >&2
	exit 1
}

profile="$work/profile"
mkdir -p "$profile"
export ENGRAMMA_NO_UPDATE_CHECK=1
unset ENGRAMMA_ROOT XDG_CONFIG_HOME
windows=
if command -v cygpath >/dev/null; then
	windows=1
	export USERPROFILE
	USERPROFILE=$(cygpath -w "$profile")
	# what Git Bash leaves behind, and the binary must not follow
	export HOME="$work/not-the-home"
else
	export HOME="$profile"
fi

"$bin" --version

echo "--- the memory is in the profile"
(cd "$work" && "$bin" init)
[ -d "$profile/.engramma" ] || fail "no memory in the profile"
[ ! -e "$work/.engramma" ] || fail "a memory was made where the command ran"
[ ! -e "$work/not-the-home" ] || fail "the HOME of Git Bash was followed"

echo "--- a note goes in and is found"
printf 'Claudio lives in Milan, in the Isola district.\n' >"$work/home.md"
printf 'Gaia drinks green tea, never coffee.\n' >"$work/tea.md"
"$bin" add --no-embed --source user --confidence stated --title "Claudio's home" "$work/home.md"
"$bin" add --no-embed --source user --confidence stated --title "Gaia's tea" "$work/tea.md"
"$bin" search "green tea" >"$work/search.out"
cat "$work/search.out"
grep -q "Gaia's tea" "$work/search.out" || fail "the note was not found"

echo "--- a document is read by a program apart, and found"
printf '<html><body><h1>Boiler</h1><p>The boiler warranty ends in March 2031.</p></body></html>\n' >"$work/boiler.html"
"$bin" docs add "$work/boiler.html"
"$bin" docs list >"$work/docs.out"
cat "$work/docs.out"
"$bin" docs show "$(awk '{print $1; exit}' "$work/docs.out")" >"$work/doc.out"
grep -q "ends in March 2031" "$work/doc.out" || fail "the document was not read"

echo "--- serve"
"$bin" serve >"$work/serve.out" 2>"$work/serve.err" &
server=$!
entry=
for _ in $(seq 1 100); do
	entry=$(grep -o 'http://127\.0\.0\.1:[0-9]*/enter?token=[0-9a-f]*' "$work/serve.out" || true)
	[ -n "$entry" ] && break
	sleep 0.2
done
if [ -z "$entry" ]; then
	cat "$work/serve.err" >&2
	fail "serve printed no way in"
fi
origin=${entry%%/enter*}
curl -s -o /dev/null -c "$work/jar" "$entry"
code=$(curl -s -o "$work/openapi.json" -w '%{http_code}' -b "$work/jar" "$origin/api/v1/openapi.json")
echo "serve answered $code"
[ "$code" = 200 ] || fail "the API did not answer behind the session"
grep -q '"openapi"' "$work/openapi.json" || fail "the API answered something else"
[ -f "$profile/.engramma/serve.json" ] || fail "serve left no serve.json"

echo "--- another process reads the memory while it is served"
"$bin" search "green tea" >"$work/beside.out"
grep -q "Gaia's tea" "$work/beside.out" || fail "the note was not found beside serve"

echo "--- the server is killed, the memory opens again"
kill -9 "$server"
wait "$server" 2>/dev/null || true
server=
"$bin" search "Isola" >"$work/after.out"
grep -q "Claudio's home" "$work/after.out" || fail "the memory did not open after the kill"

echo "--- an assistant with a key of its own reads the memory over MCP"
"$bin" grants tool add smoke
"$bin" grants concede --tool smoke --on default --actions read
key=$("$bin" agent-key smoke | tr -d '\r' | tail -1)
{
	printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}'
	printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
	printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_search","arguments":{"query":"What does Gaia drink?","cell":"default"}}}'
	sleep 5
} | "$bin" mcp --cells default --actor smoke --agent-key "$key" >"$work/mcp.out" 2>"$work/mcp.err" || true
if ! grep -q "Gaia's tea" "$work/mcp.out"; then
	cat "$work/mcp.out" "$work/mcp.err" >&2
	fail "the assistant did not find the note"
fi

if [ -n "$windows" ]; then
	echo "--- what is not there yet is refused in words"
	if "$bin" service install >"$work/service.out" 2>&1; then
		fail "the service was installed"
	fi
	cat "$work/service.out"
	grep -q "no background service on Windows yet" "$work/service.out" || fail "the service was refused in other words"

	echo "--- the assistants are connected in their own files"
	export APPDATA LOCALAPPDATA
	APPDATA=$(cygpath -w "$profile/AppData/Roaming")
	LOCALAPPDATA=$(cygpath -w "$profile/AppData/Local")
	# Claude Desktop, packaged: the folder of before is there too, and is
	# not the one the app reads
	desktop="$profile/AppData/Local/Claude-Data/Claude_pzs8sxrjxfjjc"
	mkdir -p "$profile/.cursor" "$profile/AppData/Roaming/Claude" "$profile/AppData/Roaming/Code" "$desktop"
	# Cursor's file is closed to everybody else, holds another server and
	# the lines of a Windows editor
	printf '{\r\n  "mcpServers": {\r\n    "other": { "command": "other.exe", "env": { "KEY": "secret" } }\r\n  }\r\n}\r\n' >"$profile/.cursor/mcp.json"
	cp "$profile/.cursor/mcp.json" "$work/cursor.before"
	me=$(whoami.exe | tr -d '\r')
	MSYS_NO_PATHCONV=1 icacls.exe "$(cygpath -w "$profile/.cursor/mcp.json")" /inheritance:r /grant:r "$me:F" >/dev/null
	acl() { MSYS_NO_PATHCONV=1 icacls.exe "$(cygpath -w "$1")" | tr -d '\r' | grep -o '[^ ]*:([^ ]*)$' | sort; }
	acl "$profile/.cursor/mcp.json" >"$work/acl.before"
	[ -s "$work/acl.before" ] || fail "the access list was not read"

	"$bin" connect --yes --client cursor,claude-desktop,vscode --cells default >"$work/connect.out" 2>&1 || {
		cat "$work/connect.out" >&2
		fail "connect did not connect"
	}
	cat "$work/connect.out"
	grep -q '"other"' "$profile/.cursor/mcp.json" || fail "the other server is gone"
	[ "$(grep -c $'\r$' "$profile/.cursor/mcp.json")" -eq "$(wc -l <"$profile/.cursor/mcp.json")" ] || fail "the lines changed their ends"
	cmp "$work/cursor.before" "$profile/.cursor/mcp.json.bak" || fail "the copy is not the file of before"
	acl "$profile/.cursor/mcp.json" >"$work/acl.after"
	diff "$work/acl.before" "$work/acl.after" || fail "the file changed who may read it"
	acl "$profile/.cursor/mcp.json.bak" >"$work/acl.copy"
	[ -s "$work/acl.copy" ] || fail "the access list of the copy was not read"
	if grep -viF -e "${me##*\\}:" -e 'SYSTEM:' "$work/acl.copy"; then
		fail "the copy is open to others"
	fi
	[ "$(find "$profile/.cursor" -type f | wc -l)" -eq 2 ] || fail "connect left a file beside the client's"
	[ -f "$desktop/claude_desktop_config.json" ] || fail "Claude Desktop was not written where it reads"
	[ ! -e "$profile/AppData/Roaming/Claude/claude_desktop_config.json" ] || fail "Claude Desktop was written where it does not read"
	[ -f "$profile/AppData/Roaming/Code/User/mcp.json" ] || fail "VS Code was not written"
	if grep -qF '\\\\?\\' "$profile/.cursor/mcp.json"; then
		fail "the entry names the binary in a form other programs refuse"
	fi
	"$bin" connect --status

	echo "--- the entry, started as the client would, reads the memory"
	cat >"$work/entry.ps1" <<'PS1'
param([string]$File, [string]$Under, [string]$Lines)
$entry = (Get-Content -Raw $File | ConvertFrom-Json).$Under.engramma
$list = $entry.args
& { Get-Content $Lines; Start-Sleep 5 } | & $entry.command @list
PS1
	{
		printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"smoke","version":"0"}}}'
		printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
		printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_search","arguments":{"query":"What does Gaia drink?","cell":"default"}}}'
	} >"$work/lines.txt"
	started() {
		powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(cygpath -w "$work/entry.ps1")" \
			"$(cygpath -w "$1")" "$2" "$(cygpath -w "$work/lines.txt")" >"$work/entry.out" 2>&1 || true
		grep -q "Gaia's tea" "$work/entry.out" || {
			cat "$work/entry.out" >&2
			fail "the entry in $1 did not read the memory"
		}
	}
	started "$profile/.cursor/mcp.json" mcpServers
	started "$desktop/claude_desktop_config.json" mcpServers
	started "$profile/AppData/Roaming/Code/User/mcp.json" servers

	echo "--- and taken away"
	"$bin" disconnect cursor
	if grep -q engramma "$profile/.cursor/mcp.json"; then
		fail "the entry is still there"
	fi
	grep -q '"other"' "$profile/.cursor/mcp.json" || fail "the other server went with it"
	acl "$profile/.cursor/mcp.json" | diff "$work/acl.before" - || fail "disconnect changed who may read the file"
fi

echo "windows smoke: ok"
