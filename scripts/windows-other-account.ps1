# The reading half of windows-other-account.sh: a throwaway account tries
# to open every file of the memory. The control comes first: the account
# must be able to read an ordinary file of the same folder, or a refusal
# would prove nothing.
$ErrorActionPreference = 'Stop'
$name = 'engramma-probe'
$word = 'Pr0be!' + [guid]::NewGuid().ToString('N').Substring(0, 20)
$secure = ConvertTo-SecureString $word -AsPlainText -Force
New-LocalUser -Name $name -Password $secure -AccountNeverExpires | Out-Null
try {
    $who = New-Object System.Management.Automation.PSCredential("$env:COMPUTERNAME\$name", $secure)
    $answers = Join-Path $env:OPEN 'answers'
    New-Item -ItemType Directory $answers | Out-Null
    icacls $answers /grant '*S-1-1-0:(OI)(CI)M' | Out-Null
    Copy-Item $env:LIST (Join-Path $answers 'files.txt')
    $probe = Join-Path $answers 'probe.ps1'
    @'
param($open)
$out = "$open\answers\said.txt"
function Try-Read($path) {
    try {
        $f = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite,Delete'); $f.Close(); 'READ'
    } catch [UnauthorizedAccessException] { 'DENIED' } catch { 'OTHER ' + $_.Exception.InnerException.GetType().Name }
}
"WHO $([Security.Principal.WindowsIdentity]::GetCurrent().Name)" | Set-Content $out
"CONTROL $(Try-Read "$open\ordinary.txt")" | Add-Content $out
foreach ($file in Get-Content "$open\answers\files.txt") { "$(Try-Read $file) $file" | Add-Content $out }
'END' | Add-Content $out
'@ | Set-Content $probe
    $p = Start-Process powershell -Credential $who -WorkingDirectory $env:OPEN -PassThru `
        -ArgumentList '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', $probe, $env:OPEN
    if (-not $p.WaitForExit(120000)) { throw 'the other account did not finish in two minutes' }
    $said = Get-Content (Join-Path $answers 'said.txt')
    $said
    if ($said -notcontains 'CONTROL READ') { throw 'the other account cannot read even an ordinary file: nothing is proven' }
    if ($said -notcontains 'END') { throw 'the other account did not finish' }
    if (-not ($said | Where-Object { $_ -match "^WHO .*\\$name$" })) { throw 'the reader was not the other account' }
    $files = @(Get-Content $env:LIST)
    $denied = @($said | Where-Object { $_ -like 'DENIED *' })
    if ($denied.Count -ne $files.Count) { throw "FAIL: $($files.Count - $denied.Count) of $($files.Count) files were not refused to the other account" }
    "other account: refused all $($files.Count) files"
} finally {
    Remove-LocalUser -Name $name
}
