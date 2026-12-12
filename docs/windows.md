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

In the Ubuntu terminal, the same line as on Linux — it installs the
binary and ends in the guided setup (the memory, the assistants, the
search model):

```sh
curl -LsSf https://homun.app/engramma/install.sh | sh
```

Installed with the release installer of the README instead, run the
setup yourself:

```sh
engramma setup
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

The setup of step 2 connects them. To connect one installed later, or to
see what is connected:

```sh
engramma connect
engramma connect --status
```

Inside WSL, `connect` (and the setup, which runs it) finds two kinds of assistant:

- **the ones inside WSL** — Claude Code, Codex, Gemini CLI, OpenCode run
  there — connected as on Linux;
- **the apps installed on Windows** — Claude Desktop, Cursor, VS Code,
  Codex / the ChatGPT app, Gemini CLI — shown as `Cursor (Windows)` and
  so on. connect asks Windows where your profile is (`cmd.exe`, then
  `wslpath`), finds each app by its folder there, and writes its entry in
  its file, with a copy beside it (`.bak`). A file an editor on Windows
  wrote with `\r\n` lines or a BOM keeps them.

The entry of an app on Windows starts Engramma inside WSL:

```json
"engramma": {
  "type": "stdio",
  "command": "wsl.exe",
  "args": [
    "-d", "Ubuntu",
    "--exec", "/home/claudio/.cargo/bin/engramma",
    "mcp", "--cells", "default", "--write", "default", "--actor", "cursor-windows"
  ]
}
```

- `-d` names the distribution connect ran in;
- `--exec` runs Engramma without a shell in between, so nothing but
  JSON-RPC goes over the line;
- `--actor cursor-windows` is its identity: its own, apart from a Cursor
  inside WSL. Grant it what it may do (`engramma grants`) as any other.

Restart Claude Desktop and the ChatGPT app after connecting: they read
their configuration when they start.

When connect cannot see the Windows side — `cmd.exe` is not reachable
(`appendWindowsPath=false` in `/etc/wsl.conf`), or the profile is on an
unusual mount — name the two folders, as WSL sees them:

```sh
ENGRAMMA_WINDOWS_PROFILE=/mnt/c/Users/<you> \
ENGRAMMA_WINDOWS_APPDATA=/mnt/c/Users/<you>/AppData/Roaming \
engramma connect
```

Another app on Windows connects by hand, with the entry above in its
configuration file.

## Native Windows

A Windows build is not planned for the next releases: it needs the sync
and MCP layers rewritten where they use Unix-only APIs.
