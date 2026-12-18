param([switch]$Android)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$cache = Join-Path $PSScriptRoot '.build'
New-Item $cache -ItemType Directory -Force | Out-Null
function Get-SdkArchive($name,$hash) {
    $file = Join-Path $cache $name
    if (!(Test-Path -LiteralPath $file)) {
        Write-Host "Downloading $name from Google..."
        & "$env:SystemRoot\System32\curl.exe" --proto '=https' --proto-redir '=https' --fail --location --retry 2 -o $file "https://dl.google.com/android/repository/$name"
        if ($LASTEXITCODE -ne 0) {throw 'Download failed'}
    }
    if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $hash) { throw "Checksum mismatch for $name. Do not use this download." }
    & "$env:SystemRoot\System32\tar.exe" -xf $file -C $cache
    if ($LASTEXITCODE -ne 0) {throw 'Extraction failed'}
}
Get-SdkArchive 'platform-tools_r37.0.4-win.zip' '03970B47FA3FA4115287C1ED1A47226BBEE4D7AF467ABF42B31DDCDBAC02722A'
if ($Android) {
    Get-SdkArchive 'platform-36_r02.zip' '37607369A28C5B640B3A7998868D45898EBCB777565A0E85F9ACF36F29631D2E'
    Get-SdkArchive 'build-tools_r36_windows.zip' 'AA1095CB14D83E483818A748A2C06FAAEB8E601561B06A356A119A1B2CA280D3'
} else {
    New-Item 'adb' -ItemType Directory -Force | Out-Null
    foreach ($name in 'adb.exe','AdbWinApi.dll','AdbWinUsbApi.dll','NOTICE.txt') {
        Copy-Item -LiteralPath (Join-Path $cache "platform-tools\$name") -Destination adb
    }
    Write-Host 'USB tools are ready. Open QuietWire.exe to connect.'
}
