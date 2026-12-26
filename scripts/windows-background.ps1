# The parts of windows-background.sh that Git Bash cannot do.
param([string]$What, [string]$Arg)
$ErrorActionPreference = 'Stop'

if ($What -eq 'signin') {
    # the line as the registry holds it, whole, through the shell
    $line = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run').$Arg
    if (-not $line) { throw 'no startup entry' }
    "starting $line"
    (New-Object -ComObject WScript.Shell).Run($line, 1, $false) | Out-Null
    exit 0
}

if ($What -eq 'windows') {
    Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Seen {
    delegate bool Each(IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
    public static HashSet<uint> Owners() {
        var all = new HashSet<uint>();
        EnumWindows((w, l) => { uint p; GetWindowThreadProcessId(w, out p); if (IsWindowVisible(w)) all.Add(p); return true; }, IntPtr.Zero);
        return all;
    }
}
'@
    # what decides it: 2 is a program with windows of its own, for which no
    # console is opened; 3 is a console one
    function Subsystem($path) {
        $bytes = [IO.File]::ReadAllBytes($path)
        [BitConverter]::ToUInt16($bytes, [BitConverter]::ToInt32($bytes, 0x3c) + 0x5c)
    }
    $background = Join-Path (Split-Path $Arg) 'engramma-background.exe'
    if ((Subsystem $Arg) -ne 3) { throw 'engramma.exe is not read as a console program: nothing is proven' }
    if ((Subsystem $background) -ne 2) { throw 'engramma-background.exe is a console program' }
    # the control: a console program started bare must be seen
    $control = Start-Process cmd.exe -ArgumentList '/k' -PassThru
    Start-Sleep 3
    $all = Get-CimInstance Win32_Process
    $family = { param($id) $id; $all | Where-Object { $_.ParentProcessId -eq $id } | ForEach-Object { & $family $_.ProcessId } }
    $owners = [Seen]::Owners()
    $seen = @(& $family $control.Id | Where-Object { $owners.Contains([uint32]$_) }).Count -gt 0
    Stop-Process -Id $control.Id -Force
    $ours = @($all | Where-Object { $_.Name -eq 'engramma-background.exe' } | ForEach-Object { & $family $_.ProcessId })
    if ($ours.Count -lt 2) { throw 'the background program and its server were not found' }
    $open = @($ours | Where-Object { $owners.Contains([uint32]$_) })
    if ($open.Count) { throw "a window is open for $open" }
    if ($seen) { "no window for $($ours.Count) processes; the control's was seen" }
    else { "::warning::this session shows no window, not even the control's: only the kind of program is proven" }
    exit 0
}

if ($What -ne 'account') { throw "unknown: $What" }
$name = 'engramma-plain'
$word = 'Pl4in!' + [guid]::NewGuid().ToString('N').Substring(0, 20)
$secure = ConvertTo-SecureString $word -AsPlainText -Force
$open = 'C:\engramma-plain'
New-Item -ItemType Directory $open | Out-Null
icacls $open /grant '*S-1-1-0:(OI)(CI)M' | Out-Null
Copy-Item "$Arg\*.exe" $open
New-LocalUser -Name $name -Password $secure -AccountNeverExpires | Out-Null
try {
    # S-1-5-32-545: Users, whatever the language names it
    Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $name
    $who = New-Object System.Management.Automation.PSCredential("$env:COMPUTERNAME\$name", $secure)
    $probe = "$open\probe.ps1"
    @'
$open = 'C:\engramma-plain'
$me = [Security.Principal.WindowsIdentity]::GetCurrent()
$out = "$open\said.txt"
$admin = ([Security.Principal.WindowsPrincipal]$me).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
"WHO $($me.Name) ADMIN $admin" | Set-Content $out
$env:USERPROFILE = "$open\profile"; $env:LOCALAPPDATA = "$open\local"
New-Item -ItemType Directory $env:USERPROFILE, $env:LOCALAPPDATA | Out-Null
$env:ENGRAMMA_NO_UPDATE_CHECK = '1'
foreach ($name in 'ENGRAMMA_ROOT', 'ENGRAMMA_SERVICE_DIR', 'ENGRAMMA_MODEL_DIR') { Remove-Item "env:$name" -ErrorAction SilentlyContinue }
foreach ($words in 'init', 'service install', 'service status', 'service uninstall', 'service status') {
    $said = & "$open\engramma.exe" ($words -split ' ') 2>&1 | ForEach-Object { "$_" }
    "$words > $LASTEXITCODE", $said | Add-Content $out
}
'END' | Add-Content $out
'@ | Set-Content $probe
    $p = Start-Process powershell -Credential $who -LoadUserProfile -WorkingDirectory $open -PassThru `
        -ArgumentList '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $probe
    if (-not $p.WaitForExit(120000)) { Get-Content "$open\said.txt"; throw 'the plain account did not finish' }
    $said = Get-Content "$open\said.txt"
    $said
    $text = $said -join "`n"
    foreach ($wanted in "WHO .*\\$name ADMIN False", 'init > 0', 'service install > 0\nservice: running', 'state: running',
        'service uninstall > 0\nservice: uninstalled', 'service status > 0\nservice: not installed', 'END') {
        if ($text -notmatch $wanted) { throw "not said: $wanted" }
    }
} finally {
    Remove-LocalUser -Name $name
}
