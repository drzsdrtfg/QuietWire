param([switch]$Studio)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
& .\Get-Tools.ps1
& .\build-android.ps1
$previous = $env:RUSTFLAGS
try {
    $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/local"
    if ($Studio) {
        & .\Get-Studio.ps1
        cargo test --features studio --locked --release
        if ($LASTEXITCODE -ne 0) {throw 'Studio tests failed'}
        cargo build --features studio --locked --release
        if ($LASTEXITCODE -ne 0) {throw 'Studio build failed'}
        Copy-Item -LiteralPath 'target\release\quietwire.exe' -Destination 'dist\QuietWire-Studio.exe' -Force
    }
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) {throw 'Rust build failed'}
    cargo test --locked --release
    if ($LASTEXITCODE -ne 0) {throw 'Tests failed'}
} finally { $env:RUSTFLAGS=$previous }
& .\package.ps1 -Studio:$Studio
