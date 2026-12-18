param([switch]$SignUpdate)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# One Windows application and one combined set of license notices.
$deps=(cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json).packages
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
@(
    (Get-Content -Raw -Encoding UTF8 -LiteralPath 'LICENSE')
    $notices
    (Get-Content -Raw -Encoding UTF8 -LiteralPath '.build\studio\StudioNotices.txt')
) | Set-Content dist\ThirdParty.txt -Encoding UTF8
Copy-Item target\release\quietwire.exe dist\QuietWire.exe -Force
# A single-byte mapping preserves all binary values for an exact substring check.
$latin=[Text.Encoding]::GetEncoding(28591)
$app=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path dist\QuietWire.exe)))
$apk=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path dist\QuietWire.apk)))
if (!$apk.StartsWith('PK') -or !$app.Contains($apk)) {throw 'Build Android first, then rebuild the Windows EXE to embed this APK.'}
foreach ($asset in @(
    '.build\studio\dpdfnet2_48khz_hr.onnx',
    '.build\studio\onnxruntime-win-x64-1.32.0\lib\onnxruntime.dll',
    '.build\studio\StudioNotices.txt'
)) {
    $data=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $asset)))
    if (!$data.Length -or !$app.Contains($data)) {throw "QuietWire.exe is missing $asset"}
}
$items='dist\QuietWire.exe','dist\QuietWire.apk','dist\ThirdParty.txt'
if ($SignUpdate) {
    & .\Sign-Update.ps1
    $items+='dist\QuietWire.qwu','dist\QuietWire.qwi'
}
Get-FileHash -LiteralPath $items -Algorithm SHA256 | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $(Split-Path $_.Path -Leaf)" } | Set-Content dist\SHA256SUMS.txt -Encoding ASCII
Get-Content dist\SHA256SUMS.txt
