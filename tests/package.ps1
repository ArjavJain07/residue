# Builds the files of a release: powershell -File tests\package.ps1 -Out FOLDER
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
[void](New-Item -ItemType Directory $Out -Force); $Out = (Resolve-Path $Out).Path
$version = [regex]::Match([IO.File]::ReadAllText("$root\Cargo.toml"), '(?m)^version = "([\d.]+)"').Groups[1].Value
Push-Location "$root\app"
try {
    # Cargo writes its progress to the error stream, which is not a failure.
    $ErrorActionPreference = 'Continue'
    cargo build --release --locked -p residue-cli; if ($LASTEXITCODE) { throw 'the command line tool did not build' }
    cargo tauri build; if ($LASTEXITCODE) { throw 'the app did not build' }
} finally { Pop-Location; $ErrorActionPreference = 'Stop' }
Copy-Item "$root\target\release\bundle\nsis\Residue_${version}_x64-setup.exe" "$Out\residue-$version-setup.exe" -Force
$folder = Join-Path ([IO.Path]::GetTempPath()) "residue-package-$PID\residue-$version"
[void](New-Item -ItemType Directory $folder)
try {
    Copy-Item "$root\target\release\residue-app.exe" "$folder\Residue App.exe"
    Copy-Item "$root\target\release\residue.exe", "$root\README.md", "$root\LICENSE" $folder
    Compress-Archive $folder "$Out\residue-$version-portable.zip" -Force
} finally { Remove-Item (Split-Path $folder) -Recurse -Force }
Get-ChildItem $Out | ForEach-Object { "$((Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower())  $($_.Name)  $([Math]::Round($_.Length / 1MB, 1)) MB" }
