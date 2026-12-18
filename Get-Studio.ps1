# Build-time assets only. The finished Studio EXE works offline.
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$assets=Join-Path $PSScriptRoot '.build\studio'
New-Item -ItemType Directory -Force $assets | Out-Null
function Get-StudioFile($name,$url,$sha) {
    $file=Join-Path $assets $name
    if (!(Test-Path -LiteralPath $file)) {
        & "$env:SystemRoot\System32\curl.exe" --proto '=https' --proto-redir '=https' --retry 2 -fsSL $url -o $file
        if ($LASTEXITCODE) {throw "Could not download $name"}
    }
    if ((Get-FileHash -LiteralPath $file).Hash -ne $sha){throw "Unexpected file for $name"}
}
Get-StudioFile 'dpdfnet2_48khz_hr.onnx' 'https://huggingface.co/Ceva-IP/DPDFNet/resolve/dd6818d00f50c836fed43a6243ebe49116de5964/onnx/dpdfnet2_48khz_hr.onnx' '7f0575a5cec0ba4ffd8f8bd657e06d007e4ccdd955d76faab922b9d3291dc14b'
Get-StudioFile 'ceva-license' 'https://raw.githubusercontent.com/ceva-ip/DPDFNet/9bd9844a227bb6aa57e55588d8d0e961fcff1c46/LICENSE' 'C71D239DF91726FC519C6EB72D318EC65820627232B2F796219E87DCF35D0AB4'
Get-StudioFile 'ort132.zip' 'https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-win-x64-1.32.0.zip' 'aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127'
$base='onnxruntime-win-x64-1.32.0'
& "$env:SystemRoot\System32\tar.exe" -xf "$assets\ort132.zip" -C $assets "$base/lib/onnxruntime.dll" "$base/LICENSE" "$base/ThirdPartyNotices.txt" "$base/Privacy.md"
if ($LASTEXITCODE) {throw 'Cannot extract Microsoft runtime'}
$dll=Join-Path $assets "$base\lib\onnxruntime.dll"
if ((Get-FileHash $dll).Hash -ne '348C3D29D6995EEE37E3451825EADDB7EA7400BE3AFDA6CA2286B12BC775F042'){throw 'Runtime checksum mismatch'}
$signature=Get-AuthenticodeSignature -LiteralPath $dll
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notlike 'CN=Microsoft Corporation,*'){throw 'Cannot verify Microsoft signature'}
$notices=@(
  'DPDFNet2 48 kHz HR, Ceva Inc. Model from https://huggingface.co/Ceva-IP/DPDFNet'
  (Get-Content -Raw -Encoding UTF8 "$assets\ceva-license")
  'Microsoft ONNX Runtime 1.32.0, Windows x64 CPU'
  (Get-Content -Raw -Encoding UTF8 "$assets\$base\LICENSE")
  (Get-Content -Raw -Encoding UTF8 "$assets\$base\Privacy.md")
  (Get-Content -Raw -Encoding UTF8 "$assets\$base\ThirdPartyNotices.txt")
)
$notices |Set-Content "$assets\StudioNotices.txt" -Encoding UTF8
