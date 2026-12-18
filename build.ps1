param([switch]$SignUpdate)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
& .\Get-Tools.ps1
& .\build-android.ps1
& .\Get-ModelAssets.ps1
$previous = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/local"
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) {throw 'Rust build failed'}
    cargo test --locked --release
    if ($LASTEXITCODE -ne 0) {throw 'Tests failed'}
} finally { $env:RUSTFLAGS=$previous }
& .\package.ps1 -SignUpdate:$SignUpdate
