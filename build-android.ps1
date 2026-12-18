# Run in Windows PowerShell or pwsh with a JDK (tested with JDK 23).
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$jdk = if ($env:JAVA_HOME) { "$env:JAVA_HOME\bin" } else { Split-Path (Get-Command keytool.exe).Source }
$tools = "$PSScriptRoot\.build\android-16"
$jar = "$PSScriptRoot\.build\android-36\android.jar"
$out = "$PSScriptRoot\.build\apk-$([guid]::NewGuid().ToString('N'))"
$keys = "$env:LOCALAPPDATA\QuietWire-Signing"
New-Item -ItemType Directory -Force $out,"$out\gen","$out\classes",$keys,dist | Out-Null
function Invoke-BuildTool($file) {
    & $file @args
    if ($LASTEXITCODE -ne 0) { throw "$file failed ($LASTEXITCODE)" }
}
Invoke-BuildTool "$tools\aapt2.exe" compile --dir android\res -o "$out\res.zip"
Invoke-BuildTool "$tools\aapt2.exe" link -I $jar --manifest android\AndroidManifest.xml --java "$out\gen" -o "$out\base.apk" "$out\res.zip"
$src = (Get-ChildItem android\src,"$out\gen" -Recurse -Filter *.java).FullName
Invoke-BuildTool "$jdk\javac.exe" -encoding UTF-8 -source 8 -target 8 '-Xlint:-options' -bootclasspath "$jar;$tools\core-lambda-stubs.jar" -d "$out\classes" @src
Invoke-BuildTool "$jdk\jar.exe" cf "$out\app.jar" -C "$out\classes" .
Invoke-BuildTool "$jdk\java.exe" -cp "$tools\lib\d8.jar" com.android.tools.r8.D8 --min-api 26 --release --lib $jar --output $out "$out\app.jar"
Invoke-BuildTool "$jdk\jar.exe" uf "$out\base.apk" -C $out classes.dex
Invoke-BuildTool "$tools\zipalign.exe" 4 "$out\base.apk" "$out\aligned.apk"
$key = "$keys\release.p12"
$dpapi = "$keys\pass.dpapi"
try {
    if (!(Test-Path $dpapi)) {
        if (Test-Path $key) { throw "Missing DPAPI password for existing key" }
        $bytes = New-Object byte[] 32
        [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
        ConvertTo-SecureString ([Convert]::ToBase64String($bytes)) -AsPlainText -Force | ConvertFrom-SecureString | Set-Content $dpapi
    }
    $secure = ConvertTo-SecureString (Get-Content $dpapi -Raw).Trim()
    $env:QW_KS_PASSWORD = [System.Net.NetworkCredential]::new('', $secure).Password
    if (!(Test-Path $key)) {
        Invoke-BuildTool "$jdk\keytool.exe" -genkeypair -keystore $key -storetype PKCS12 '-storepass:env' QW_KS_PASSWORD -keyalg RSA -keysize 3072 -validity 10000 -alias quietwire -dname 'CN=QuietWire'
    }
    Invoke-BuildTool "$jdk\java.exe" -jar "$tools\lib\apksigner.jar" sign --ks $key --ks-pass env:QW_KS_PASSWORD --v4-signing-enabled false --out dist\QuietWire.apk "$out\aligned.apk"
} finally { Remove-Item Env:\QW_KS_PASSWORD -ErrorAction SilentlyContinue }
Invoke-BuildTool "$jdk\java.exe" -jar "$tools\lib\apksigner.jar" verify --verbose --print-certs dist\QuietWire.apk
Invoke-BuildTool "$tools\aapt2.exe" dump permissions dist\QuietWire.apk
