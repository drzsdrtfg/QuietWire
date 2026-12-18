param([switch]$Studio)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# Include license texts in the Windows ZIP. Never add keys, settings or build tools.
$features=@()
if ($Studio) {$features=@('--features','studio')}
$deps=(cargo metadata --locked @features --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json).packages
if (!$deps) {throw 'No dependencies found'}
$notices=foreach ($pkg in $deps) {
    if ($pkg.name -eq 'quietwire') { continue }
    $dir=Split-Path $pkg.manifest_path
    $licenses=Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match '^(license|copying)' | Where-Object Name -NotMatch 'apache'
    if (!$licenses) {throw "Missing license for $($pkg.name)"}
    "===== $($pkg.name) $($pkg.version) ====="
    foreach ($l in $licenses) { Get-Content -LiteralPath $l.FullName -Raw -Encoding UTF8 }
    if ($pkg.name -eq 'nnnoiseless') { Get-Content -LiteralPath (Join-Path $dir 'src\fft.rs') -TotalCount 17 }
    if ($pkg.name -eq 'ring') { Get-Content -LiteralPath (Join-Path $dir 'src\polyfill\once_cell\LICENSE-MIT') -Raw }
}
$notices | Set-Content dist\ThirdParty.txt -Encoding UTF8
Copy-Item target\release\quietwire.exe dist\QuietWire.exe -Force
# A single-byte mapping preserves all binary values for an exact substring check.
$latin=[Text.Encoding]::GetEncoding(28591)
$app=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path dist\QuietWire.exe)))
$apk=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path dist\QuietWire.apk)))
if (!$apk.StartsWith('PK') -or !$app.Contains($apk)) {throw 'Build Android first, then rebuild the Windows EXE to embed this APK.'}
$files='dist\QuietWire.exe','dist\ThirdParty.txt','Setup.txt','Get-Strong.ps1','LICENSE'
Compress-Archive -LiteralPath $files -DestinationPath dist\QuietWire-Windows-x64.zip -Force
$items='dist\QuietWire-Windows-x64.zip','dist\QuietWire.apk','dist\QuietWire.exe','dist\ThirdParty.txt'
if ($Studio) {
    $bundle=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path 'dist\QuietWire-Studio.exe')))
    if (!$bundle.Contains($apk) -or $bundle.Length -lt 31000000) { throw 'Studio EXE missing model or matching APK' }
    Copy-Item -LiteralPath '.build\studio\StudioNotices.txt' -Destination 'dist\StudioNotices.txt' -Force
    $items+='dist\QuietWire-Studio.exe','dist\StudioNotices.txt'
}
Get-FileHash -LiteralPath $items -Algorithm SHA256 | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $(Split-Path $_.Path -Leaf)" } | Set-Content dist\SHA256SUMS.txt -Encoding ASCII
Get-Content dist\SHA256SUMS.txt
