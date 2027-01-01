# Installs Residue from its setup file, uses the installed window, and uninstalls it. Only for throwaway machines.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Residue'
if (Test-Path $key) { throw 'Residue is already installed here' }
$p = Start-Process $Setup '/S' -PassThru -Wait
if ($p.ExitCode) { throw "the setup ended with $($p.ExitCode)" }
$entry = Get-ItemProperty $key
$place = $entry.InstallLocation.Trim('"')
"installed $($entry.DisplayName) $($entry.DisplayVersion) by $($entry.Publisher) in $place"
$link = @(Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'Residue.lnk')
if (-not $link.Count) { throw 'it is not in the Start menu' }
node "$PSScriptRoot\..\app\tests\window.mjs" "$place\residue-app.exe"
if ($LASTEXITCODE) { throw 'the installed window failed its tests' }
Start-Process $entry.UninstallString.Trim('"') '/S' -Wait
for ($i = 0; $i -lt 30 -and ((Test-Path $key) -or (Test-Path "$place\residue-app.exe")); $i++) { Start-Sleep 1 }
if ((Test-Path $key) -or (Test-Path "$place\residue-app.exe")) { throw 'the uninstaller left the program behind' }
if (@(Get-ChildItem "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" -Recurse -Filter 'Residue.lnk').Count) { throw 'the uninstaller left the Start menu entry' }
'SETUP TEST PASSED'
exit 0
