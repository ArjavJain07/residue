# Installs a real program with Residue watching, then compares with an independent list of changes.
# Only for throwaway machines: it really installs the program.
param([Parameter(Mandatory)][string]$Url, [Parameter(Mandatory)][string]$File, [string]$Options = '', [string]$OlderUrl = '', [string]$Residue = "$PSScriptRoot\..\target\debug\residue.exe")
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$dir = Join-Path $env:RUNNER_TEMP 'dl'; [void](New-Item -ItemType Directory $dir -Force)
$path = Join-Path $dir $File
Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $path
"downloaded $((Get-Item $path).Length) bytes, signature $((Get-AuthenticodeSignature $path).Status)"
if ($OlderUrl) {
    # Install an older version first, so that Residue watches a real update.
    $older = Join-Path $dir "older$([IO.Path]::GetExtension($File))"
    Invoke-WebRequest -UseBasicParsing -Uri $OlderUrl -OutFile $older
    if ($older -like '*.msi') { Start-Process msiexec "/i `"$older`" $Options" -Wait } else { Start-Process $older $Options -Wait }
}
function Get-Truth {
    foreach ($class in '*', 'Directory', 'Folder', 'Drive', 'Directory\Background', 'AllFilesystemObjects') {
        foreach ($part in 'shellex\ContextMenuHandlers', 'shellex\DragDropHandlers', 'shellex\PropertySheetHandlers', 'shell') {
            cmd /c "reg query `"HKLM\Software\Classes\$class\$part`" 2>nul" | Where-Object { $_ -match "\\$([regex]::Escape($part))\\" } | ForEach-Object { "explorer $_" }
        }
    }
    Get-CimInstance Win32_Service | ForEach-Object { "service $($_.Name)" }
    Get-CimInstance Win32_SystemDriver | ForEach-Object { "driver $($_.Name)" }
    Get-ScheduledTask | ForEach-Object { "task $($_.TaskPath)$($_.TaskName)" }
    Get-CimInstance Win32_StartupCommand | ForEach-Object { "startup $($_.Name)" }
    Get-NetFirewallRule -Direction Inbound -Action Allow -Enabled True | ForEach-Object { "firewall $($_.DisplayName)" }
    Get-ChildItem Cert:\LocalMachine\Root | ForEach-Object { "cert $($_.Thumbprint)" }
}
$before = @(Get-Truth)
$out = Join-Path $env:RUNNER_TEMP 'out'
$clock = [Diagnostics.Stopwatch]::StartNew()
& $Residue watch $path "--args=$Options" --json --no-prompt --name t --folder $out > $null
"watch took $([int]$clock.Elapsed.TotalSeconds) seconds"
& $Residue compare "$out\t-before.json" "$out\t-after.json" --no-open --folder $out
'=== LINKS'
$r = & $Residue compare "$out\t-before.json" "$out\t-after.json" --json | Out-String | ConvertFrom-Json
$r.findings | ForEach-Object { "$($_.level) | $($_.area) $($_.change) | $($_.name) | link: $($_.link) | $(($_.fields | ForEach-Object { "$($_.field): $($_.before) -> $($_.after)" }) -join '; ')" }
'=== INDEPENDENT LIST OF CHANGES'
Compare-Object $before @(Get-Truth) | ForEach-Object { "$(if ($_.SideIndicator -eq '=>') { '+' } else { '-' }) $($_.InputObject)" }

'=== UNINSTALL'
$names = @($r.findings | Where-Object { $_.area -eq 'program' } | ForEach-Object name)
$keys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
$entries = @(Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.PSObject.Properties['DisplayName'] -and $names -contains $_.DisplayName })
foreach ($entry in $entries) {
    if ($entry.PSChildName -match '^\{.+\}$' -and $entry.UninstallString -match 'msiexec') { Start-Process msiexec "/x $($entry.PSChildName) /qn /norestart" -Wait }
    else {
        $line = $entry.UninstallString
        if ($line -match '^"([^"]+)"\s*(.*)$') { $exe = $Matches[1]; $rest = $Matches[2] } elseif ($line -match '^(.+?\.exe)\s*(.*)$') { $exe = $Matches[1]; $rest = $Matches[2] }
        Start-Process $exe "$rest $(if ($rest -match '--uninstall') { '--force-uninstall' } else { '/S' })".Trim()
    }
    # Many uninstallers hand over to a copy of themselves, so wait for the entry to go away.
    for ($i = 0; $i -lt 45 -and (Test-Path -LiteralPath $entry.PSPath); $i++) { Start-Sleep 1 }
    "$($entry.DisplayName): $(if (Test-Path -LiteralPath $entry.PSPath) { 'STILL INSTALLED' } else { 'uninstalled' })"
}
Start-Sleep 5
& $Residue leftovers --name t --folder $out --no-open
'=== LEFTOVERS'
$l = & $Residue leftovers --name t --folder $out --json | Out-String | ConvertFrom-Json
$l.findings | ForEach-Object { "$($_.level) | $($_.area) $($_.status) | $($_.name) | link: $($_.link) | $($_.note)" }
'=== INDEPENDENT LIST OF WHAT IS LEFT'
Compare-Object $before @(Get-Truth) | ForEach-Object { "$(if ($_.SideIndicator -eq '=>') { '+' } else { '-' }) $($_.InputObject)" }
exit 0  # A missing registry key above is not a failure.
