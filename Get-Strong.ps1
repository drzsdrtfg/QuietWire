# Optional CPU speech enhancement. Run next to QuietWire.exe.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$uri = 'https://github.com/Rikorose/DeepFilterNet/releases/download/v0.5.6/deep_filter_ladspa-0.5.6-x86_64-pc-windows-msvc.dll'
$sha256 = 'F97E34275EB884B6076A96D261683D2A43C6B2D97DDF9E346BC06F7C8057EB04'
$file = Join-Path $PSScriptRoot 'DeepFilter.dll'
if (Test-Path -LiteralPath $file) {
    if ((Get-FileHash $file).Hash -ne $sha256) {throw 'Unexpected file already present. Check DeepFilter.dll.'}
    Write-Host 'DeepFilterNet3 is already installed.'
    return
}
$temp = Join-Path $PSScriptRoot ("DeepFilter-" + [guid]::NewGuid().ToString('N') + '.download')
Write-Host 'Downloading the DeepFilterNet3 plugin from its upstream GitHub release...'
& "$env:SystemRoot\System32\curl.exe" --proto '=https' --proto-redir '=https' --location --fail --retry 2 -o $temp $uri
if ($LASTEXITCODE -ne 0 -or (Get-FileHash $temp).Hash -ne $sha256) {throw 'Plugin verification failed. No plugin installed.'}
Move-Item -LiteralPath $temp -Destination $file
Write-Host 'Verified. Click Noise suppression in QuietWire until it reads Strong.'
