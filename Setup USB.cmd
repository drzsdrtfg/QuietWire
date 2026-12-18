@echo off
echo QuietWire needs three Android Platform Tools files from Google.
echo This downloads and verifies Google's package without installing a system service.
echo Review the Android SDK terms at https://developer.android.com/studio/terms
echo Close this window to cancel, or press a key to continue.
pause >nul
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -ExecutionPolicy RemoteSigned -File "%~dp0Get-Tools.ps1"
if errorlevel 1 echo Setup failed. See Setup.txt for manual setup.
pause
