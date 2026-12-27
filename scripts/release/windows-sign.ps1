# SPDX-License-Identifier: Apache-2.0
# Sign the Windows programs with the maintainer's Certum certificate, on a
# GitHub runner. The key stays in Certum's cloud: SimplySign Desktop shows it
# to Windows after a login that has no command line, so the window is driven
# by its keys. This repository is public: no screenshot is ever kept, it
# would show the account.
#
#   scripts/release/windows-sign.ps1 <program.exe> [<program.exe> ...]
#
# Reads SIMPLYSIGN_LOGIN and SIMPLYSIGN_TOTP_SEED from the environment.
param([Parameter(Mandatory, ValueFromRemainingArguments)][string[]]$Programs)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'It installs a program and types on the desktop: a GitHub runner only' }
$login = $env:SIMPLYSIGN_LOGIN
$seed = $env:SIMPLYSIGN_TOTP_SEED
if (-not $login -or -not $seed) { throw 'SIMPLYSIGN_LOGIN and SIMPLYSIGN_TOTP_SEED are not set' }
$programs = $Programs | ForEach-Object { (Resolve-Path $_).Path }

# --- SimplySign Desktop, the build that was checked
$url = 'https://files.certum.eu/software/SimplySignDesktop/Windows/9.4.4.92/SimplySignDesktop-9.4.4.92-64-bit-en.msi'
$sha256 = '8ec420fc27798b86078b7bd02fe7152097e1b3005bab51820eaca8e57df84da3'
$msi = Join-Path $env:RUNNER_TEMP 'simplysign.msi'
curl.exe -fsSL --retry 3 -o $msi $url
if ($LASTEXITCODE) { throw 'SimplySign Desktop was not downloaded' }
if ((Get-FileHash $msi -Algorithm SHA256).Hash -ne $sha256) { throw 'SimplySign Desktop is not the file that was checked' }
$setup = Start-Process msiexec.exe -ArgumentList '/i', "`"$msi`"", '/quiet', '/norestart' -PassThru
if (-not $setup.WaitForExit(180000)) { $setup.Kill(); throw 'The installation of SimplySign Desktop did not end' }
if ($setup.ExitCode) { throw "The installation of SimplySign Desktop failed: $($setup.ExitCode)" }
$desktop = 'C:\Program Files\Certum\SimplySign Desktop\SimplySignDesktop.exe'
if (-not (Test-Path $desktop)) { throw 'SimplySign Desktop is not where it was' }

# RFC 6238 with Certum's parameters: SHA-256, 6 digits, 30 seconds
function Get-Code([string]$secret, [long]$seconds) {
    $bits = -join ($secret.Trim().TrimEnd('=').ToUpper().ToCharArray() | ForEach-Object {
        $value = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.IndexOf($_)
        if ($value -lt 0) { throw 'SIMPLYSIGN_TOTP_SEED is not Base32' }
        [Convert]::ToString($value, 2).PadLeft(5, '0')
    })
    [byte[]]$key = for ($i = 0; $i + 8 -le $bits.Length; $i += 8) { [Convert]::ToByte($bits.Substring($i, 8), 2) }
    $counter = [BitConverter]::GetBytes([long][Math]::Floor($seconds / 30))
    [Array]::Reverse($counter)
    $hash = [Security.Cryptography.HMACSHA256]::new($key).ComputeHash($counter)
    $at = $hash[-1] -band 15
    $number = (([int]$hash[$at] -band 127) -shl 24) -bor ([int]$hash[$at + 1] -shl 16) -bor ([int]$hash[$at + 2] -shl 8) -bor [int]$hash[$at + 3]
    ($number % 1000000).ToString('D6')
}
# the example of RFC 6238, appendix B
if ((Get-Code 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA====' 59) -ne '119246') { throw 'The one-time code is computed wrong' }
# What the window says, never what was typed in it
function Show-Window([string]$when) {
    Write-Host "Window ${when}:"
    foreach ($process in Get-Process SimplySignDesktop -ErrorAction SilentlyContinue) {
        $of = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, $process.Id)
        foreach ($window in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $of)) {
            Write-Host "  [$($window.Current.Name)] $($window.Current.ClassName)"
            foreach ($part in $window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)) {
                $now = $part.Current
                $name = if ($now.ControlType.ProgrammaticName -match 'Edit|Document|ComboBox') { '(a field)' } else { $now.Name }
                Write-Host "    $($now.ControlType.ProgrammaticName) '$name' focus=$($now.HasKeyboardFocus) enabled=$($now.IsEnabled)"
            }
        }
    }
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Get-Certificate {
    Get-ChildItem Cert:\CurrentUser\My | Where-Object {
        $_.HasPrivateKey -and $_.Subject -match 'O=Open Source Developer' -and $_.Issuer -match 'Certum' -and $_.NotAfter -gt (Get-Date)
    } | Select-Object -First 1
}

# --- the login. Nothing is typed unless its window is in front.
$shell = New-Object -ComObject WScript.Shell
$certificate = $null
foreach ($attempt in 1..3) {
    Get-Process SimplySignDesktop -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
    # it lives in the tray: started a second time, it shows its window
    Start-Process $desktop
    Start-Sleep -Seconds 6
    Start-Process $desktop
    $front = $false
    foreach ($second in 1..20) {
        Start-Sleep -Seconds 1
        if ($shell.AppActivate('SimplySign Desktop')) { $front = $true; break }
    }
    if (-not $front) { Write-Host "Login ${attempt}: the window did not open"; continue }
    Start-Sleep -Seconds 6
    # a code about to expire could be refused: wait for the next
    $left = 30 - [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() % 30
    if ($left -lt 10) { Start-Sleep -Seconds ($left + 1) }
    $code = Get-Code $seed ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
    Write-Host "::add-mask::$code"
    Show-Window 'before the login'
    if (-not $shell.AppActivate('SimplySign Desktop')) { Write-Host "Login ${attempt}: the window went away"; continue }
    Start-Sleep -Milliseconds 500
    $shell.SendKeys(($login -replace '[+^%~(){}\[\]]', '{$0}'))
    Start-Sleep -Milliseconds 500
    $shell.SendKeys('{TAB}')
    Start-Sleep -Milliseconds 500
    $shell.SendKeys($code)
    Start-Sleep -Milliseconds 500
    $shell.SendKeys('{ENTER}')
    foreach ($second in 1..40) {
        Start-Sleep -Seconds 1
        $certificate = Get-Certificate
        if ($certificate) { break }
    }
    if ($certificate) { Write-Host "Login ${attempt}: the certificate is here"; break }
    Write-Host "Login ${attempt}: no certificate"
    Show-Window 'after the login'
    Get-ChildItem Cert:\CurrentUser\My | ForEach-Object { Write-Host "  in the store: issued by $($_.Issuer), key $($_.HasPrivateKey), until $($_.NotAfter)" }
}
if (-not $certificate) { throw 'SimplySign Desktop did not give the certificate' }
Write-Host "Certificate $($certificate.Thumbprint), valid until $($certificate.NotAfter.ToString('yyyy-MM-dd'))"
if ($certificate.NotAfter -lt (Get-Date).AddDays(30)) { Write-Host '::warning::The Certum certificate expires within 30 days' }

# --- the signature, with a time that outlives the certificate
$signtool = Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe' | Sort-Object FullName | Select-Object -Last 1
foreach ($program in $programs) {
    foreach ($attempt in 1..3) {
        & $signtool.FullName sign /sha1 $certificate.Thumbprint /fd sha256 /tr http://time.certum.pl /td sha256 /d Engramma /du https://homun.app/engramma/ $program
        if ($LASTEXITCODE -eq 0) { break }
        Start-Sleep -Seconds 10
    }
    & $signtool.FullName verify /pa /tw $program
    if ($LASTEXITCODE) { throw "$program is not signed" }
    $signature = Get-AuthenticodeSignature $program
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Thumbprint -ne $certificate.Thumbprint -or -not $signature.TimeStamperCertificate) {
        throw "The signature of $program is not the expected one"
    }
    Write-Host "Signed $program"
}
Get-Process SimplySignDesktop -ErrorAction SilentlyContinue | Stop-Process -Force
