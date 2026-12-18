# QuietWire

An ad-free, open-source WO Mic alternative for Windows 10/11 x64 and Android 8+. Use a USB data cable to stream your phone’s microphone to Windows. QuietWire 1.1 uses Android’s **USB MIDI** mode. Leave USB debugging off.

**[Download QuietWire.exe](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.1.0/QuietWire.exe)** · [Android APK](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.1.0/QuietWire.apk) · [Checksums and optional ZIP](https://github.com/drzsdrtfg/QuietWire/releases/tag/v1.1.0) · [Security notes](SECURITY.md)

![QuietWire waiting for a phone and showing the Android download QR code](docs/windows.png)

## First connection

1. **Open QuietWire.exe.** Windows starts looking for the phone immediately. No setup script or ADB tools are needed. Scan the QR code on the Windows screen to install or update the phone app. Use **1.1 on both devices**.
2. **Plug in the phone.** Unlock it, tap the USB notification and select **MIDI** under **Use USB for**. Some phones reset this choice on unplug. Charging and file transfer modes won’t work.
3. **Pair on Android.** Open QuietWire, tap **Pair with PC**, and allow microphone access. Check the six digits on both screens. Only tap **Codes match** if they are identical. Otherwise tap **Stop**.
4. **Select CABLE Output (VB-Audio Virtual Cable)** as the microphone in your calling app. Keep your regular speakers or headphones as the playback device.

**New PC?** If the footer says **Meter only**, install [VB-CABLE](https://vb-audio.com/Cable/) once from its publisher as administrator and restart Windows. The driver makes the microphone available to other applications. QuietWire can test levels without it. [Setup and troubleshooting](Setup.txt)

**Upgrading from 1.0?** Replace the EXE and update the APK in place. Turn off USB debugging and revoke old debugging authorizations if you no longer need them. The 1.0 and 1.1 apps use different protocols.

## Controls

- Tap **AltGr** by itself or click the microphone to mute. A mute set on Android can only be released on the phone. Enable **Start muted** to join with capture off.
- Toggle **Mic overlay** to keep your status above other windows while minimized. Exclusive fullscreen games can cover it.
- **Voice** uses 48 kHz mono with independently decodable IMA ADPCM frames. Enable **Lossless audio** on Android before pairing for 16-bit PCM transport. This needs more USB bandwidth. Switch back to Voice if you hear dropouts.
- Tap **Stop**, disconnect in Windows, or unplug the cable to end a session. Press Escape to stop waiting on Windows. Relaunch the EXE to resume detection.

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

- Streaming works offline. There is no account, analytics, recording, automatic updater or Android internet permission. The QR code is a static GitHub download link. Downloading software requires access to the publisher or a local copy.
- Audio and control frames are encrypted. The pairing code changes every session. Always verify it. This custom protocol has not had an independent audit.
- Use one phone that supports [USB MIDI peripheral mode](https://source.android.com/docs/core/audio/midi_test). QuietWire carries its encrypted data in MIDI system-exclusive messages. The phone does not become a standard USB audio device. Close competing MIDI applications and disconnect other MIDI gear.
- Only QuietWire’s own audio is muted. Other applications can capture or play audio through VB-CABLE. See [SECURITY.md](SECURITY.md) for what the shortcut, driver and optional filter can access.
- Tests cover Windows cable output, both filters, the signed APK and simulated Java-to-Rust sessions including tampering, replay and packet loss. A full stream from a physical Android phone still needs verification. USB MIDI compatibility and performance depend on your device and drivers.

## Build from source

Use Windows x64, Visual Studio C++ Build Tools, a Windows 10/11 SDK, stable Rust MSVC (tested with Rust 1.98.1), and a JDK (tested with JDK 23). Set `JAVA_HOME` to the JDK folder. Review the [Android SDK terms](https://developer.android.com/studio/terms) before fetching the tools.

```powershell
.\build.ps1
```

This downloads the pinned Android platform and build tools, verifies their hashes, builds and signs the Android app, builds the Rust application with Cargo.lock, runs portable tests, and writes the release files to `dist`. The first Android build generates a local signing key under `%LOCALAPPDATA%\QuietWire-Signing`. Its password is protected by Windows DPAPI. Back up your signing credentials securely if you plan to issue updates. Builds signed with another key cannot update the official APK in place.

Run `cargo test --release --locked` for the core tests and `cargo audit` for RustSec advisories. For device-dependent tests, install VB-CABLE, run `.\Get-Tools.ps1`, and place the verified optional DLL in `target\release`. Then run `cargo test --release --locked -- --include-ignored`. This opens the output device for silence, probes for USB MIDI ports without sending data, and tests the Strong worker on synthetic noise.

The native Windows client uses four direct crates. The two Microsoft Windows crates provide Win32 and COM bindings. The others are ring for cryptography and nnnoiseless for the lightweight filter. Version 0.5.1 of nnnoiseless avoids the additional easyfft dependencies and uses the same RNNoise weights as 0.5.2. No WebView, Node runtime, Android support library or Gradle install is required.

## License and credits

QuietWire code is [MIT licensed](LICENSE). Third-party licenses accompany the Windows download. VB-CABLE and the optional DeepFilter plugin are separate downloads under their respective licenses. QuietWire is independent of WO Mic and NVIDIA.

Project tagline supplied by the maintainer — “Ad-free and vibe-coded with Astra 6.3.”
