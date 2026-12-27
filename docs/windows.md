# Engramma on Windows

From 0.8.0-beta.8 Engramma runs on Windows itself, x86_64 (Windows 11 on
ARM runs the same program). It is new there: tell us what does not work. It
also runs inside WSL2, as before: see [the end of this page](#inside-wsl2).

## Install

In PowerShell, not as administrator:

```powershell
powershell -ExecutionPolicy ByPass -c "irm https://github.com/homun-app/engramma/releases/download/v0.8.0-beta.8/engramma-cli-installer.ps1 | iex"
```

Then open a **new** terminal, so it finds the program, and set it up:

```powershell
engramma setup
```

It makes the memory in `%USERPROFILE%\.engramma`, connects the assistants
it finds, offers the search model (~420 MB) and to stay on in the
background.

The installer puts two programs in `%USERPROFILE%\.cargo\bin` (or in the
`bin` of `CARGO_HOME`, when you set it):
`engramma.exe`, and `engramma-background.exe`, which keeps it on without a
black window. Leave them together.

### Who made them

After 0.8.0-beta.8 both programs carry the signature of the maintainer, by a
Certum certificate for open source developers: Properties > Digital
Signatures shows it. SmartScreen may still warn about a new version until
enough people have run it. 0.8.0-beta.8 is not signed: where Smart App Control
is on, Windows may refuse it.

Every archive has its sha256 beside it on the
[releases page](https://github.com/homun-app/engramma/releases), and says
which build of ours made it, for who has the GitHub CLI:

```powershell
gh attestation verify engramma-cli-x86_64-pc-windows-msvc.zip --repo homun-app/engramma
```

The PowerShell installer does not compare the sha256. `engramma self
update` does. Use the installer rather than the archive by hand: `self
update` and `self uninstall` change only the programs it installed.

## Every day

```powershell
engramma app                 # the app, in the browser
engramma connect --status    # which assistants are connected
engramma service status      # whether it is on in the background
engramma self update         # the next version
```

- **In the background.** `engramma service install` starts it when you sign
  in, with no administrator. It is listed in Settings > Apps > Startup. A
  terminal opened with "Run as administrator" is refused.
- **Updates** change both programs. If one cannot be changed, the old ones
  are put back; if the update is interrupted, run it again. The assistants may stay
  open: they go on with the version they started until you restart them. Do
  not run the installer again over an Engramma that is on: Windows does not
  let it write there.
- **Away.** `engramma self uninstall` takes away the programs, the startup
  entry and the connections. Your memory stays, unless you say otherwise.

## What it does not do there

- Text recognition in scanned PDFs and pictures.
- A memory on a FAT or exFAT drive, or on a share that does not keep who may
  read a file: Engramma refuses to make it there.

## Inside WSL2

The **Linux binary** runs inside WSL2, the Linux that Windows ships. The
memory stays on your computer, in the Linux home, apart from the one of
Engramma on Windows: use one of the two.

What is proved, and how:

- a weekly CI job builds the Linux binary as the release builds it and
  runs it inside WSL on a Windows runner (`scripts/wsl-smoke.sh`): it
  starts, keeps a memory, finds by text, serves on `127.0.0.1`, and warns
  on a Windows drive. GitHub's runners may not nest WSL2: the job prints
  the kernel it got;
- the rest — the app in the Windows browser, the assistants — is tried by
  hand. Tell us what does not work.

### 1. Install WSL2

In PowerShell, as administrator:

```powershell
wsl --install
```

It installs WSL2 with Ubuntu. Restart when it asks, then open **Ubuntu**
from the Start menu. Any distribution with glibc 2.35 or newer works
(Ubuntu 22.04+, Debian 12+).

### 2. Install Engramma inside WSL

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

### 3. Keep the memory in the Linux home

The memory lives in `~/.engramma`, the Linux home: leave it there. A
memory under `/mnt/c` (the Windows drive, as WSL shows it) works, but
the file locks it leans on are not reliable across that bridge, and
every read is slower. Engramma says so on stderr when it finds one:

```text
warning: the memory is on a Windows drive (/mnt/c/memories/claudio/.engramma): file locks are not reliable there; keep it in the Linux home (see docs/windows.md)
```

To back the memory up to Windows, copy it — do not work on it there.

### 4. The app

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

### 5. The assistants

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
