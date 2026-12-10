# Engramma on Windows — inside WSL2

Engramma does not build on Windows yet: parts of the sync and MCP layers
use APIs only Unix has. On Windows it runs as the **Linux binary inside
WSL2**, the Linux that Windows ships. The memory stays on your computer,
in the Linux home.

What is proved, and how:

- a weekly CI job builds the Linux binary as the release builds it and
  runs it inside WSL on a Windows runner (`scripts/wsl-smoke.sh`): it
  starts, keeps a memory, finds by text, serves on `127.0.0.1`, and warns
  on a Windows drive. GitHub's runners may not nest WSL2: the job prints
  the kernel it got;
- the rest — the app in the Windows browser, the assistants — is tried by
  hand. Tell us what does not work.

## 1. Install WSL2

In PowerShell, as administrator:

```powershell
wsl --install
```

It installs WSL2 with Ubuntu. Restart when it asks, then open **Ubuntu**
from the Start menu. Any distribution with glibc 2.35 or newer works
(Ubuntu 22.04+, Debian 12+).

## 2. Install Engramma inside WSL

In the Ubuntu terminal, the same line as on Linux (see the README), then:

```sh
engramma connect
```

## 3. Keep the memory in the Linux home

The memory lives in `~/.engramma`, the Linux home: leave it there. A
memory under `/mnt/c` (the Windows drive, as WSL shows it) works, but
the file locks it leans on are not reliable across that bridge, and
every read is slower. Engramma says so on stderr when it finds one:

```text
warning: the memory is on a Windows drive (/mnt/c/memories/claudio/.engramma): file locks are not reliable there; keep it in the Linux home (see docs/windows.md)
```

To back the memory up to Windows, copy it — do not work on it there.

## 4. The app

```sh
engramma app
```

Inside WSL it opens the **Windows** browser: with `wslview` when it is
installed (`sudo apt install wslu`), else with `explorer.exe`. It says so
on stderr. The server listens on `127.0.0.1` inside WSL, and WSL2
forwards that address to Windows, so the browser reaches it.

If the browser does not open, print the address and paste it in the
browser yourself:

```sh
engramma app --no-open
```

If the page does not load, WSL's forwarding is off. Turn on the mirrored
network in `%UserProfile%\.wslconfig`, then `wsl --shutdown` and open
Ubuntu again:

```ini
[wsl2]
networkingMode=mirrored
```

## 5. The assistants

**Inside WSL** — Claude Code, Codex, Gemini CLI, OpenCode run there —
`engramma connect` finds and connects them as on Linux.

**Installed on Windows** — Claude Desktop, Cursor, VS Code, the ChatGPT
app — `connect` does not reach them yet. Add the entry by hand: the
assistant starts Engramma inside WSL through `wsl.exe`. For Cursor, in
`%UserProfile%\.cursor\mcp.json`:

```json
{
  "mcpServers": {
    "engramma": {
      "command": "wsl.exe",
      "args": [
        "-d", "Ubuntu",
        "--exec", "/home/claudio/.cargo/bin/engramma",
        "mcp", "--cells", "default", "--write", "default", "--actor", "cursor"
      ]
    }
  }
}
```

- `-d` names your distribution: `wsl -l` in PowerShell lists them;
- the path after `--exec` is where the installer put Engramma: `which
  engramma` inside WSL prints it;
- `--exec` runs Engramma without a shell in between, so nothing but
  JSON-RPC goes over the line;
- `--actor` is the assistant's identity: one per assistant, as
  `engramma connect` would give it. Then grant it what it may do
  (`engramma grants`), as for any assistant.

Claude Desktop reads `%APPDATA%\Claude\claude_desktop_config.json`, with
the same `mcpServers` shape; restart it after the change.

## Native Windows

A Windows build is not planned for the next releases: it needs the sync
and MCP layers rewritten where they use Unix-only APIs.
