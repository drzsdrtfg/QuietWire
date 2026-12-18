# QuietWire

An ad-free, open-source WO Mic alternative for Windows 10/11 x64 and Android 8+. Use a USB data cable to stream your phone’s microphone to Windows. QuietWire uses Android’s **USB MIDI** mode. Leave USB debugging off.

**[Download QuietWire Studio](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.3.0/QuietWire-Studio.exe)** · [Lightweight Windows EXE](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.3.0/QuietWire.exe) · [Android APK](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.3.0/QuietWire.apk) · [Checksums and optional ZIP](https://github.com/drzsdrtfg/QuietWire/releases/tag/v1.3.0) · [Security notes](SECURITY.md)

![QuietWire Studio with automatic speech level, the DPDFNet2 HR model and headphone monitoring](docs/windows.png)

## First connection

1. **Open one Windows EXE.** Choose Studio for the bundled DPDFNet2 HR speech model. Windows starts looking for the phone immediately. No setup script or ADB tools are needed. Scan the QR code on the Windows screen to install or update the phone app. For offline setup, choose **Save APK**, copy it to the phone in File transfer mode, and open the file there. Windows 1.3 uses the same signed **Android 1.2** APK. If it’s already installed, you can skip this step.
2. **Plug in the phone.** Tap **Choose MIDI & pair** in QuietWire on Android. Select **USB → MIDI**, then return to the app. If your phone restricts the shortcut, tap its USB notification and select **MIDI** under **Use USB for**. Some phones reset this choice on unplug. Charging and file transfer modes won’t work.
3. **Pair on Android.** Tap **Pair with PC** if needed, and allow microphone access. Check the six digits on both screens. Only tap **Codes match** if they are identical. Otherwise tap **Stop**.
4. **Select CABLE Output (VB-Audio Virtual Cable)** as the microphone in your calling app. Keep your regular speakers or headphones as the playback device.

**New PC?** If the footer says **Meter only**, install [VB-CABLE](https://vb-audio.com/Cable/) once from its publisher as administrator and restart Windows. The driver makes the microphone available to other applications. QuietWire can test levels without it. [Setup and troubleshooting](Setup.txt)

**Upgrading from 1.0?** Replace the EXE and update the APK in place. Turn off USB debugging and revoke old debugging authorizations if you no longer need them. Version 1.0 used a different protocol. The 1.3 EXE accepts 1.1 phones in Voice and Lossless modes.

## Controls

- Tap **AltGr** by itself or click the microphone to mute. A mute set on Android can only be released on the phone. Enable **Start muted** to join with capture off.
- Toggle **Mic overlay** to keep your status above other windows while minimized. Exclusive fullscreen games can cover it.
- Tap **Stop**, disconnect in Windows, or unplug the cable to end a session. Press Escape to stop waiting on Windows. Windows returns to listening for new pairing requests after the phone stops or the cable disconnects. A fresh confirmation is always required. Relaunch the EXE to resume detection after stopping on Windows.

## Hear yourself and troubleshoot gaps

Click **Listen to myself** and choose the output your headphones use. Use headphones to avoid feedback. Playback starts at 25% of the processed signal, before your Windows volume setting. Reopen the menu to change the level or choose Off. Monitoring turns off at disconnect. It works without VB-CABLE.

Click **Audio diagnostics** or the live counters to distinguish USB loss from a playback interruption. The current or last session’s counts stay in memory.

| What you hear | What to try |
| --- | --- |
| Choppy speech, cable playback resets | Switch **Audio buffer** to **Stable** for a 120 ms target. **Auto** starts at 80 ms and adapts. **Fast** targets 30 ms for lower delay. Allow a brief pause when switching. |
| Missing USB packets | Before pairing, choose **Audio mode → Protected** on Android. Each 24 kHz ADPCM packet carries a backup of the preceding 10 ms. It can recover one missing block per gap. |
| Good local monitoring but clipped speech in a call | Check the calling app’s input, noise suppression and automatic speech threshold. |
| Quiet words disappear with no losses or resets | Try turning off noise suppression. If available, try **Use unprocessed phone mic** on Android. |

**Voice** sends 48 kHz mono IMA ADPCM. **Lossless** sends 16-bit 48 kHz PCM and needs more USB bandwidth. These describe the transport. Playback can include clock correction, resampling, gain and filters. Buffer targets exclude phone, driver and application latency.

## Make quiet speech louder

Choose **Voice model → Studio**, **Studio tone → Natural** and enable **Auto level**. Start at **−16 dB** and move the speech target towards **−12 dB** for more volume. Compare the sound through headphones at low volume. For the best source signal try Lossless on the phone with a steady USB connection.

- Auto level estimates the level of the enhanced voice and holds gain through quiet pauses. The slider sets a speech RMS target in dBFS. The actual level depends on the voice, noise floor and peaks.
- For a fixed boost, switch Auto level off. Manual gain spans −12 to +36 dB. Raising gain also raises any remaining noise.
- Peak guard looks ahead 10 ms and limits boosted samples to about −1.5 dBFS. If you see sustained reduction, lower the target. It cannot repair clipping that already happened at the phone.
- Studio tone uses a low cut, gentle EQ and a de-esser. Try **Warm** for a thin voice or **Clear** for more articulation. Choose Off to leave the tone alone. These controls work with every model.

## Voice models

The selected model processes speech on the Windows CPU before gain. The two neural models are alternatives. Try both on your voice. The name Studio describes a preset and build, without a guarantee of recording quality.

| Mode | Engine | Use |
| --- | --- | --- |
| Off | No denoiser | Clean rooms or music |
| Light | [RNNoise](https://github.com/jneem/nnnoiseless) | Everyday speech, embedded in the EXE |
| Studio | [Ceva DPDFNet2 HR](https://huggingface.co/Ceva-IP/DPDFNet) | Full-band 48 kHz enhancement in the Studio EXE, about 50 ms model delay in local tests |
| Strong | [DeepFilterNet3 low latency](https://github.com/Rikorose/DeepFilterNet/releases/tag/v0.5.6) | Optional full-band speech enhancement for noisy spaces |

For Strong mode run `Get-Strong.ps1` next to QuietWire.exe. It downloads the upstream Windows LADSPA plugin once. For manual setup, [download the plugin](https://github.com/Rikorose/DeepFilterNet/releases/download/v0.5.6/deep_filter_ladspa-0.5.6-x86_64-pc-windows-msvc.dll), verify SHA-256 `f97e34275eb884b6076a96d261683d2a43c6b2d97ddf9e346bc06f7c8057eb04`, and save it as `DeepFilter.dll` next to the EXE. The plugin needs the Microsoft Visual C++ x64 runtime. QuietWire checks the plugin hash before loading it in a separate worker. Remove the DLL with QuietWire closed to uninstall Strong mode.

Strong takes a moment to initialize. Its model adds latency and can affect voice quality. Neither mode guarantees removal of nearby voices. No NVIDIA or cloud service is required.

## Privacy and limitations

- Streaming works offline. There is no account, analytics, recording, automatic updater or Android internet permission. The QR code is a static GitHub download link. The release EXE embeds the same signed APK for offline use.
- Audio and control frames are encrypted. The pairing code changes every session. Always verify it. This custom protocol has not had an independent audit.
- Use one phone that supports [USB MIDI peripheral mode](https://source.android.com/docs/core/audio/midi_test). QuietWire carries its encrypted data in MIDI system-exclusive messages. The phone does not become a standard USB audio device. Close competing MIDI applications and disconnect other MIDI gear.
- Only QuietWire’s own audio is muted. Other applications can capture or play audio through VB-CABLE. See [SECURITY.md](SECURITY.md) for what the shortcut, driver and optional filter can access.
- Tests cover Windows cable output, both filters, the signed APK and simulated Java-to-Rust sessions including tampering, replay and packet loss. Hardware tests opened USB MIDI ports and played silent bursts through a Windows cable endpoint. Testing with synthetic speech is no substitute for listening to your own phone in your room. USB MIDI compatibility and performance depend on your device and drivers.

## Build from source

Use Windows x64, Visual Studio C++ Build Tools, a Windows 10/11 SDK, stable Rust MSVC (tested with Rust 1.98.1), and a JDK (tested with JDK 23). Set `JAVA_HOME` to the JDK folder. Review the [Android SDK terms](https://developer.android.com/studio/terms) before fetching the tools.

```powershell
.\build.ps1
```

To build both editions, run `.\build.ps1 -Studio`. The [Studio asset script](Get-Studio.ps1) fetches pinned Ceva weights and Microsoft ONNX Runtime. It checks SHA-256 and the DLL signature. You can run `cargo test --release --locked --features studio` after preparing those assets. The Studio worker caches the CPU runtime and license notices under `%LOCALAPPDATA%\QuietWire\Studio-1.32.0`. It sets the runtime telemetry opt-out before initialization. See [security details](SECURITY.md).

The release build embeds the APK in the EXE. A Rust-only build without `dist/QuietWire.apk` omits offline export. When distributing your own build, update `src/apk.qr` to point to your own signed APK.

This downloads the pinned Android platform and build tools, verifies their hashes, builds and signs the Android app, builds the Rust application with Cargo.lock, runs portable tests, and writes the release files to `dist`. The first Android build generates a local signing key under `%LOCALAPPDATA%\QuietWire-Signing`. Its password is protected by Windows DPAPI. Back up your signing credentials securely if you plan to issue updates. Builds signed with another key cannot update the official APK in place.

Run `cargo test --release --locked` for the core tests and `cargo audit` for RustSec advisories. For device-dependent tests, install VB-CABLE, run `.\Get-Tools.ps1`, and place the verified optional DLL in `target\release`. Then run `cargo test --release --locked -- --include-ignored`. This opens the cable and a compatible monitor output for silence, probes for USB MIDI ports without sending data, and tests the Strong worker on synthetic noise.

The lightweight client uses four direct crates. The Studio feature also uses the existing rustfft dependency directly and adds the ort-sys C API bindings. The two Microsoft Windows crates provide Win32 and COM bindings. The others are ring for cryptography and nnnoiseless for the lightweight filter. Version 0.5.1 of nnnoiseless avoids the additional easyfft dependencies and uses the same RNNoise weights as 0.5.2. No WebView, Node runtime, Android support library or Gradle install is required.

## License and credits

QuietWire code is [MIT licensed](LICENSE). Third-party licenses accompany the Windows download. Studio includes Ceva DPDFNet2 HR weights under Apache 2.0 and Microsoft ONNX Runtime under MIT. Additional notices are in StudioNotices.txt. VB-CABLE and the optional DeepFilter plugin are separate downloads under their respective licenses. QuietWire is independent of WO Mic and NVIDIA.

Project tagline supplied by the maintainer — “Ad-free and vibe-coded with Astra 6.3.”
