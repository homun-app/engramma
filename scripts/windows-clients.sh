#!/usr/bin/env bash
# v0.8.0-beta.8: `engramma connect` on Windows with the REAL assistants
# (windows.yml installs them with npm): their own CLIs write the entry,
# Claude Code starts Engramma from it and runs its hooks' program, and
# `disconnect` takes it all away. No account, no model, no conversation.
#
# It works in the profile of whoever runs it, because Codex asks Windows
# for the profile and follows no variable: only on a runner, which is
# thrown away afterwards.
#
#   scripts/windows-clients.sh <path to the engramma binary>
set -euo pipefail

[ "${GITHUB_ACTIONS:-}" = true ] || {
	echo "only on a GitHub runner: it writes in the real profile" >&2
	exit 2
}

bin=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
work=$(mktemp -d)
trap 'rm -rf "$work" 2>/dev/null || true' EXIT
fail() {
	echo "FAIL: $*" >&2
	exit 1
}

profile=$(cygpath -u "$USERPROFILE")
export ENGRAMMA_NO_UPDATE_CHECK=1
unset ENGRAMMA_ROOT XDG_CONFIG_HOME
clients="claude-code codex gemini opencode"

# a space in the path of the binary: what a shim read twice would break
mkdir -p "$work/my apps"
cp "$bin" "$work/my apps/engramma.exe"
bin="$work/my apps/engramma.exe"

"$bin" init
printf 'Gaia drinks green tea, never coffee.\n' >"$work/tea.md"
"$bin" add --no-embed --source user --confidence stated --title "Gaia's tea" "$work/tea.md"

echo "--- their CLIs write the entry"
"$bin" connect --yes --client "${clients// /,}" --cells default --hooks >"$work/connect.out" 2>&1 || {
	cat "$work/connect.out" >&2
	fail "connect did not connect"
}
cat "$work/connect.out"
"$bin" connect --status --json >"$work/status.json"
node - "$work/status.json" $clients <<'JS'
const [, , file, ...ids] = process.argv;
const { clients } = JSON.parse(require("fs").readFileSync(file, "utf8"));
for (const id of ids) {
  const row = clients.find((c) => c.id === id);
  console.log(id, JSON.stringify(row));
  const { command, args } = row?.entry ?? {};
  const at = (args ?? []).indexOf("--agent-key");
  const key = args?.[at + 1];
  const right =
    /\\my apps\\engramma\.exe$/.test(command ?? "") &&
    args[0] === "mcp" &&
    args[args.indexOf("--cells") + 1] === "default" &&
    at > 0 &&
    require("fs").existsSync(key) &&
    args.at(-2) === "--actor" &&
    args.at(-1) === id;
  if (!right) {
    console.error(`FAIL: ${id} does not hold the entry of Engramma`);
    process.exit(1);
  }
}
JS

echo "--- Claude Code starts Engramma from it"
# it starts nothing in a folder nobody trusted: an empty one is trusted here,
# in the profile of the runner, the way its guide gives for no dialog
mkdir "$work/project"
node - "$profile/.claude.json" "$(cygpath -w "$work/project")" <<'JS'
const fs = require("fs");
const [, , file, short] = process.argv;
// by its long name: the runner's temporary folder comes as RUNNER~1
const folder = fs.realpathSync.native(short).replaceAll("\\", "/");
console.log("trusted for this run:", folder);
const said = JSON.parse(fs.readFileSync(file, "utf8"));
said.projects = { ...said.projects, [folder]: { hasTrustDialogAccepted: true } };
fs.writeFileSync(file, JSON.stringify(said, null, 2));
JS
(cd "$work/project" && claude mcp list) >"$work/list.out" 2>&1 || {
	cat "$work/list.out" >&2
	fail "claude mcp list"
}
cat "$work/list.out"
tr -d '\r' <"$work/list.out" | grep -E '^engramma:.*[^a-z]Connected *$' || fail "Claude Code did not reach Engramma"

echo "--- the hooks run as they are written, with no shell"
node - "$profile/.claude/settings.json" <<'JS'
const { spawnSync } = require("child_process");
const { hooks } = JSON.parse(require("fs").readFileSync(process.argv[2], "utf8"));
for (const event of ["SessionStart", "UserPromptSubmit"]) {
  const hook = hooks[event].at(-1).hooks[0];
  const prompt = "remember that Gaia drinks green tea";
  const out = spawnSync(hook.command, hook.args, {
    input: JSON.stringify({ hook_event_name: event, source: "startup", prompt, cwd: process.cwd() }),
    encoding: "utf8",
  });
  console.log(event, out.status, out.stdout, out.stderr);
  // the start of a session reads the memory: the rule alone is not enough
  const said = event === "SessionStart" ? "Gaia's tea" : "additionalContext";
  if (out.status !== 0 || !out.stdout.includes(said)) {
    console.error(`FAIL: the ${event} hook did not answer`);
    process.exit(1);
  }
}
JS

echo "--- and taken away"
for client in $clients; do
	"$bin" disconnect "$client"
done
"$bin" connect --status --json >"$work/status.json"
node - "$work/status.json" $clients <<'JS'
const [, , file, ...ids] = process.argv;
const said = JSON.parse(require("fs").readFileSync(file, "utf8"));
for (const id of ids) {
  const row = said.clients.find((c) => c.id === id);
  if (!row || row.connected !== false || row.error) {
    console.error(`FAIL: ${id} is not cleanly disconnected`, JSON.stringify(row));
    process.exit(1);
  }
}
if (said.hooks.error || said.hooks.events.length) {
  console.error("FAIL: a hook is still there", JSON.stringify(said.hooks));
  process.exit(1);
}
JS

echo "windows clients: ok"
