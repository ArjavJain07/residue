# Installs a real program with Residue watching, then compares with an independent list of changes.
# Only for throwaway machines: it really installs the program.
param([Parameter(Mandatory)][string]$Url, [Parameter(Mandatory)][string]$File, [string]$Options = '')
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$dir = Join-Path $env:RUNNER_TEMP 'dl'; [void](New-Item -ItemType Directory $dir -Force)
$path = Join-Path $dir $File
Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $path
"downloaded $((Get-Item $path).Length) bytes, signature $((Get-AuthenticodeSignature $path).Status)"
function Get-Truth {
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
& "$PSScriptRoot\..\residue.ps1" watch $path $Options -Json -Name t -Folder $out > $null
"watch took $([int]$clock.Elapsed.TotalSeconds) seconds"
& "$PSScriptRoot\..\residue.ps1" compare "$out\t-before.json" "$out\t-after.json" -NoOpen -Folder $out
'=== LINKS'
$r = & "$PSScriptRoot\..\residue.ps1" compare "$out\t-before.json" "$out\t-after.json" -Json | Out-String | ConvertFrom-Json
$r.findings | ForEach-Object { "$($_.level) | $($_.area) $($_.change) | $($_.name) | link: $($_.link) | $(($_.fields | ForEach-Object { "$($_.field): $($_.before) -> $($_.after)" }) -join '; ')" }
'=== INDEPENDENT LIST OF CHANGES'
Compare-Object $before @(Get-Truth) | ForEach-Object { "$(if ($_.SideIndicator -eq '=>') { '+' } else { '-' }) $($_.InputObject)" }
