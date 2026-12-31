# Builds the release ZIP from the last commit: powershell -File tests\package.ps1 residue.zip
param([Parameter(Mandatory)][string]$Path)
$root = (Resolve-Path "$PSScriptRoot\..").Path
$version = [regex]::Match([IO.File]::ReadAllText("$root\residue.ps1"), "ResidueVersion = '([\d.]+)'").Groups[1].Value
git -C $root archive --format=zip "--prefix=residue-$version/" -o $Path HEAD 'Residue App.cmd' app.ps1 residue.cmd residue.ps1 names.txt README.md LICENSE SECURITY.md CONTRIBUTING.md docs/app.png docs/example-report.html docs/example-report.png
if ($LASTEXITCODE) { throw 'git could not build the ZIP' }
"Built residue-$version"
