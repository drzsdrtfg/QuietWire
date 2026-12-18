# QuietWire

An ad-free, open-source WO Mic alternative for Windows 10/11 x64 and Android 8+. Connect an Android phone by USB, confirm a six-digit code, and choose **CABLE Output** as your microphone.

[Download the Windows ZIP and Android APK](https://github.com/drzsdrtfg/QuietWire/releases/latest) · [Setup guide](Setup.txt) · [Security notes](SECURITY.md)

![QuietWire desktop controls showing Strong noise suppression](docs/windows.png)

## First connection

1. **Windows** — Extract the ZIP. Run `Setup USB.cmd` once to fetch Google's [Android Platform Tools](https://developer.android.com/tools/releases/platform-tools) from Google. The script checks the download's SHA-256. For a manual install, see [Setup.txt](Setup.txt).
2. **Audio routing** — Install [VB-CABLE](https://vb-audio.com/Cable/) from its publisher as administrator and reboot. Keep your normal speakers or headphones as the Windows playback device. Without a cable driver, the level meter still works.
3. **Android** — Install `QuietWire.apk` from the same release. Enable USB debugging in Developer options, keep wireless debugging off, and connect one phone with a USB data cable. Close other ADB tools.
4. **Pair** — Tap **Prepare USB** on Android and allow microphone access. Click **Connect USB** in Windows. Approve USB debugging only for a trusted PC. If the two codes match, tap **Codes match · Start mic**. Otherwise tap **Stop**.
5. **Use your mic** — Choose **CABLE Output (VB-Audio Virtual Cable)** as the input in your calling app. Tap **AltGr** by itself or click the large microphone to mute. The optional click-through overlay stays visible when QuietWire is minimized. Exclusive fullscreen applications can cover it.

Stop from either device or unplug USB. Turn off USB debugging afterwards. ADB authorization gives other software on the PC broad access to the phone. [Read about ADB authorization](https://developer.android.com/tools/adb).

## Noise suppression

Click the **Noise suppression** row to change modes. Processing happens on the Windows CPU. Start at 0 dB gain. If the voice sounds too soft, raise gain a few dB at a time.

| Mode | Engine | Use |
| --- | --- | --- |
| Off | No denoiser | Clean rooms or music |
| Light | [RNNoise](https://github.com/jneem/nnnoiseless) | Everyday speech, embedded in the EXE |
| Strong | [DeepFilterNet3 low latency](https://github.com/Rikorose/DeepFilterNet/releases/tag/v0.5.6) | Optional full-band speech enhancement for noisy spaces |

For Strong mode run `Get-Strong.ps1` next to QuietWire.exe. It downloads the upstream Windows LADSPA plugin once. For manual setup, [download the plugin](https://github.com/Rikorose/DeepFilterNet/releases/download/v0.5.6/deep_filter_ladspa-0.5.6-x86_64-pc-windows-msvc.dll), verify SHA-256 `f97e34275eb884b6076a96d261683d2a43c6b2d97ddf9e346bc06f7c8057eb04`, and save it as `DeepFilter.dll` next to the EXE. The plugin needs the Microsoft Visual C++ x64 runtime. QuietWire checks the plugin hash before loading it in a separate worker. Remove the DLL with QuietWire closed to uninstall Strong mode.

Strong takes a moment to initialize. Its model adds latency and can affect voice quality. Neither mode guarantees removal of nearby voices. No NVIDIA or cloud service is required.

## Privacy and limitations

- The Android app uses platform APIs and has no internet or storage permission. Capture requires foreground confirmation for each session. The ongoing notification includes Stop if notifications are allowed.
- QuietWire makes no audio recordings, sends no analytics and has no updater or account system. The app keeps three Windows preferences for the overlay, gain and denoising. Android debugging has its own authorization keys.
- The USB path uses a dedicated loopback ADB server. Audio and control frames use separate AES-GCM keys. Always compare both codes. See [SECURITY.md](SECURITY.md) for what this protects.
- The mute shortcut only controls QuietWire. The app registers for raw keyboard events during connection and streaming, tracks right Alt and whether another key was pressed, and never saves or transmits key events.
- Windows routes playback to the VB-Audio Virtual Cable interface only. Other apps can send sound to that cable or capture its output. Check your selected devices before a call.
- Initial validation covered Windows audio, the Java/Rust protocol, both noise filters, the UI and the signed APK. The complete path through a physical Android phone still needs device testing. This is an early release without an independent security audit.

## Build from source

Use Windows x64, Visual Studio C++ Build Tools, a Windows 10/11 SDK, stable Rust MSVC (tested with Rust 1.98.1), and a JDK (tested with JDK 23). Set `JAVA_HOME` to the JDK folder. Review the [Android SDK terms](https://developer.android.com/studio/terms) before fetching the tools.

```powershell
.\build.ps1
```

This downloads the pinned Android platform, build tools and platform tools, verifies their hashes, builds and signs the Android app, builds the Rust application with Cargo.lock, runs portable tests, and writes the release files to `dist`. The first Android build generates a local signing key under `%LOCALAPPDATA%\QuietWire-Signing`. Its password is protected by Windows DPAPI. Back up your signing credentials securely if you plan to issue updates. Builds signed with another key cannot update the official APK in place.

Run `cargo test --release --locked` for the core tests and `cargo audit` for RustSec advisories. For device-dependent tests, install VB-CABLE, run `.\Get-Tools.ps1 -Android`, and place the verified optional DLL in `target\release`. Then run `cargo test --release --locked -- --include-ignored`. This opens the output device for silence, starts a temporary ADB helper, and tests the Strong worker on synthetic noise.

The native Windows client uses four direct crates. The two Microsoft Windows crates provide Win32 and COM bindings. The others are ring for cryptography and nnnoiseless for the lightweight filter. Version 0.5.1 of nnnoiseless avoids the additional easyfft dependencies and uses the same RNNoise weights as 0.5.2. No WebView, Node runtime, Android support library or Gradle install is required.

## License and credits

QuietWire code is [MIT licensed](LICENSE). Third-party licenses accompany the Windows download. Google Platform Tools, VB-CABLE and the optional DeepFilter plugin are separate downloads under their respective licenses. QuietWire is independent of WO Mic and NVIDIA.

Project tagline supplied by the maintainer — “Ad-free and vibe-coded with Astra 6.3.”
