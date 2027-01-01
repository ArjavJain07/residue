# Makes real changes and checks that Residue finds them, then takes them back. Only for throwaway machines.
param([Parameter(Mandatory)][string]$Residue)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$dir = Join-Path ([IO.Path]::GetTempPath()) "residue live $PID"; [void](New-Item -ItemType Directory $dir)
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'; $hosts = "$env:SystemRoot\System32\drivers\etc\hosts"; $saved = [IO.File]::ReadAllBytes($hosts)
$failed = 0
function Assert($ok, $what) { if ($ok) { "ok    $what" } else { "FAIL  $what"; $script:failed++ } }
try {
    if (-not (Test-Path $run)) { [void](New-Item $run) }
    # Something that arrives on its own.
    & $Residue before --folder $dir --name live --no-open | Out-Null
    try {
        Set-ItemProperty $run 'ResidueTest' 'cmd /c echo https://example.com'
        schtasks /create /f /tn ResidueTest /sc onlogon /tr notepad.exe | Out-Null
        Add-Content $hosts "`r`n127.0.0.1 residue.example"
        $r = & $Residue after --folder $dir --name live --json | Out-String | ConvertFrom-Json
    } finally {
        Remove-ItemProperty $run 'ResidueTest' -ErrorAction SilentlyContinue
        schtasks /delete /f /tn ResidueTest | Out-Null
        [IO.File]::WriteAllBytes($hosts, $saved)
    }
    $found = @($r.findings | Where-Object change -eq 'added' | ForEach-Object { "$($_.area):$($_.name)" })
    foreach ($wanted in 'startup:ResidueTest', 'task:ResidueTest', 'hosts:residue.example') { Assert ($found -contains $wanted) "found $wanted" }

    # An installer with an awkward name and an option.
    $setup = Join-Path $dir "it's a setup.cmd"
    [IO.File]::WriteAllText($setup, "@echo off`r`n>`"%~dp0ran.txt`" echo %1`r`nreg add HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v ResidueWatch /d notepad.exe /f`r`n")
    try { $r = & $Residue watch $setup "--args=/quiet" --json --no-prompt --folder $dir | Out-String | ConvertFrom-Json }
    finally { Remove-ItemProperty $run 'ResidueWatch' -ErrorAction SilentlyContinue }
    Assert ((Test-Path "$dir\ran.txt") -and [IO.File]::ReadAllText("$dir\ran.txt").Trim() -eq '/quiet') 'the installer ran with its option'
    Assert (@($r.findings | Where-Object { $_.change -eq 'added' -and $_.name -eq 'ResidueWatch' }).Count -eq 1) 'found what the installer added'
} finally { Remove-Item -LiteralPath $dir -Recurse -Force }
if ($failed) { "$failed failed"; exit 1 }
'All live tests passed'
exit 0
