#Requires -Version 7.2
# Release signing is separate from Windows Authenticode and the Android app key.
param([switch]$Initialize)
$ErrorActionPreference='Stop'
Set-Location $PSScriptRoot
$folder=Join-Path $env:LOCALAPPDATA 'QuietWire-Signing'
$private=Join-Path $folder 'updates.dpapi'
$public=Join-Path $PSScriptRoot 'android\res\raw\update_key.bin'
$rsa=[Security.Cryptography.RSA]::Create()
try {
    if ($Initialize) {
        if ((Test-Path -LiteralPath $private) -or (Test-Path -LiteralPath $public)) {throw 'Update key exists. Refusing to replace it.'}
        New-Item -ItemType Directory -Force -Path $folder,(Split-Path $public) | Out-Null
        $rsa.KeySize=3072
        $key=$rsa.ExportPkcs8PrivateKey()
        try {
            $encrypted=[Security.Cryptography.ProtectedData]::Protect($key,$null,'CurrentUser')
            [IO.File]::WriteAllBytes($private,$encrypted)
        } finally { [Array]::Clear($key,0,$key.Length) }
        [IO.File]::WriteAllBytes($public,$rsa.ExportParameters($false).Modulus)
        return
    }
    $key=[Security.Cryptography.ProtectedData]::Unprotect([IO.File]::ReadAllBytes($private),$null,'CurrentUser')
    try {
        $used=0
        $rsa.ImportPkcs8PrivateKey($key,[ref]$used)
    } finally { [Array]::Clear($key,0,$key.Length) }
    $params=$rsa.ExportParameters($false)
    if ($rsa.KeySize -ne 3072 -or [Convert]::ToHexString($params.Exponent) -ne '010001' -or
        [Convert]::ToHexString($params.Modulus) -ne [Convert]::ToHexString([IO.File]::ReadAllBytes($public))) {
        throw 'Update signer does not match the public key in this release'
    }
    $manifest=([xml](Get-Content -Raw android\AndroidManifest.xml)).manifest
    $version=(Get-Content Cargo.toml | Select-String '^version = "(\d+\.\d+\.\d+)"$').Matches.Groups[1].Value
    # A Windows-only release reuses the already published APK and Android version code.
    if (!$version -or ([version]$manifest.versionName -gt [version]$version)) {throw 'Unexpected release version'}
    $text="QWU1 $version $($manifest.versionCode)"
    foreach ($name in 'QuietWire.exe','QuietWire.apk') {
        $asset=Get-Item -LiteralPath "dist\$name"
        $hash=(Get-FileHash -LiteralPath $asset.FullName).Hash.ToLowerInvariant()
        if ($name -eq 'QuietWire.exe') {$exeHash=$hash}
        $text+=" $($asset.Length) $hash"
    }
    $body=[Text.Encoding]::ASCII.GetBytes($text)
    $signature=$rsa.SignData($body,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
    [IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'dist\QuietWire.qwu'),[byte[]]($body+$signature))
    Write-Output $text
    # Keep QWU1 readable by older clients. QWI1 is an optional signed byte map,
    # bound to the exact EXE. Offsets may change on every link.
    $latin=[Text.Encoding]::Latin1
    $image=$latin.GetString([IO.File]::ReadAllBytes((Resolve-Path 'dist\QuietWire.exe')))
    $spans=foreach ($path in @(
        'dist\QuietWire.apk',
        '.build\studio\dpdfnet2_48khz_hr.onnx',
        '.build\studio\onnxruntime-win-x64-1.32.0\lib\onnxruntime.dll',
        '.build\studio\StudioNotices.txt'
    )) {
        $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $path))
        $offset=$image.IndexOf($latin.GetString($bytes),[StringComparison]::Ordinal)
        if ($offset -lt 0 -or !$bytes.Length) {throw "Missing embedded data for $path"}
        [pscustomobject]@{Offset=$offset; Length=$bytes.Length; Hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()}
    }
    $index="QWI1 $exeHash"
    $last=0
    foreach($span in ($spans | Sort-Object Offset)) {
        if ($span.Offset -lt $last) {throw 'Overlapping data in the update index'}
        $last=$span.Offset+$span.Length
        $index+=[char]10+"$($span.Offset) $($span.Length) $($span.Hash)"
    }
    $body=[Text.Encoding]::ASCII.GetBytes($index)
    $signature=$rsa.SignData($body,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
    [IO.File]::WriteAllBytes((Join-Path $PSScriptRoot 'dist\QuietWire.qwi'),[byte[]]($body+$signature))
} finally { $rsa.Dispose() }
