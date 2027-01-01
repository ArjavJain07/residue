# Installs a real program through the Residue window, clicking through the installer's own pages, then uninstalls it.
# Only for throwaway machines. -App is the program to test, -Residue the command line tool.
param([Parameter(Mandatory)][string]$Url, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$App, [Parameter(Mandatory)][string]$Residue)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$dir = Join-Path $env:RUNNER_TEMP 'dl'; [void](New-Item -ItemType Directory $dir -Force)
$setup = Join-Path $dir $File; $data = Join-Path $env:RUNNER_TEMP 'window'; [void](New-Item -ItemType Directory $data -Force)
Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $setup
"Windows: $((Get-CimInstance Win32_OperatingSystem).Caption) $env:PROCESSOR_ARCHITECTURE"
Add-Type -Namespace Native -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'

$log = Join-Path $env:RUNNER_TEMP 'window.txt'
$test = Start-Process node "`"$PSScriptRoot\..\app\tests\window.mjs`" `"$App`" --folder `"$data`" --installer `"$setup`"" -PassThru -NoNewWindow -RedirectStandardOutput $log
[void]$test.Handle  # Without this, PowerShell loses the exit code.
$titles = @(); $end = (Get-Date).AddMinutes(7)
while (-not $test.HasExited -and (Get-Date) -lt $end) {
    # These installers give their Next, Install and Finish buttons number 1.
    foreach ($p in @(Get-Process -Name ([IO.Path]::GetFileNameWithoutExtension($File)) -ErrorAction SilentlyContinue)) {
        if ($p.MainWindowHandle -ne 0) { $titles += $p.MainWindowTitle; [void][Native.Win]::PostMessage($p.MainWindowHandle, 0x111, [IntPtr]1, [IntPtr]::Zero) }
    }
    Start-Sleep 2
}
Get-Content $log -Encoding UTF8
"clicked $($titles.Count) times: $(($titles | Select-Object -Unique) -join ' | ')"
if (-not $test.HasExited) { $test.Kill(); throw 'the window test did not finish' }
if ($test.ExitCode) { throw 'the window test failed' }

$name = (Get-ChildItem "$data\*-before.json")[0].Name -replace '-before\.json$'
$r = & $Residue compare "$data\$name-before.json" "$data\$name-after.json" --json | Out-String | ConvertFrom-Json
$programs = @($r.findings | Where-Object { $_.area -eq 'program' } | ForEach-Object name)
if (-not $programs.Count) { throw 'the installed program is not in the result' }
'=== RESULT'; $r.findings | ForEach-Object { "$($_.level) | $($_.label), $($_.status) | $($_.name) | link: $($_.link) | $($_.clues -join ' ')" }

'=== UNINSTALL'
$keys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
foreach ($entry in @(Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.PSObject.Properties['DisplayName'] -and $programs -contains $_.DisplayName })) {
    # Finish pages often start the program, which would block the uninstaller.
    $exe = $(if ($entry.UninstallString -match '^"([^"]+)"') { $Matches[1] } else { $entry.UninstallString })
    $place = Split-Path $exe
    Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith("$place\", [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force
    Start-Process $exe '/S'
    for ($i = 0; $i -lt 45 -and (Test-Path -LiteralPath $entry.PSPath); $i++) { Start-Sleep 1 }
    "$($entry.DisplayName): $(if (Test-Path -LiteralPath $entry.PSPath) { 'STILL INSTALLED' } else { 'uninstalled' })"
}
Start-Sleep 5
'=== LEFTOVERS'
$l = & $Residue leftovers --name $name --folder $data --json | Out-String | ConvertFrom-Json
$l.findings | ForEach-Object { "$($_.level) | $($_.label), $($_.status) | $($_.name)" }
'WINDOW TEST PASSED'
exit 0
