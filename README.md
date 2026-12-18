# QuietWire

An ad-free, open-source WO Mic alternative for Windows 10/11 x64 and Android 8+. Use a USB data cable to stream your phone’s microphone to Windows. QuietWire uses Android’s **USB MIDI** mode. Leave USB debugging off.

**[Download QuietWire.exe for Windows](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.6.1/QuietWire.exe)** · [Android APK](https://github.com/drzsdrtfg/QuietWire/releases/download/v1.5.0/QuietWire.apk) · [Checksums and licenses](https://github.com/drzsdrtfg/QuietWire/releases/tag/v1.6.1) · [Security notes](SECURITY.md)

![QuietWire with automatic speech level, the DPDFNet2 HR model and headphone monitoring](docs/windows.png)

## First connection

1. **Open QuietWire.exe.** The offline DPDFNet2 HR speech model is built in. Windows starts looking for the phone immediately. No setup script or ADB tools are needed. Scan the QR code on the Windows screen to install or update the phone app. For offline setup, choose **Save APK**, copy it to the phone in File transfer mode, and open the file there.
2. **Plug in the phone.** Tap **Choose MIDI & pair** in QuietWire on Android. Select **USB → MIDI**, then return to the app. If your phone restricts the shortcut, tap its USB notification and select **MIDI** under **Use USB for**. Some phones reset this choice on unplug. Charging and file transfer modes won’t work.
3. **Pair on Android.** Tap **Pair with PC** if needed, and allow microphone access. Check the six digits on both screens. Only tap **Codes match** if they are identical. Otherwise tap **Stop**.
4. **Select CABLE Output (VB-Audio Virtual Cable)** as the microphone in your calling app. Keep your regular speakers or headphones as the playback device.

**New PC?** If the footer says **Meter only**, install [VB-CABLE](https://vb-audio.com/Cable/) once from its publisher as administrator and restart Windows. The driver makes the microphone available to other applications. QuietWire can test levels without it. [Setup and troubleshooting](Setup.txt)

## Updates

**Windows 1.6.1 works with Android 1.5.0.** The APK is unchanged for this Windows release. If you already have it, there is nothing to install on the phone.

**Already using 1.4 or newer?** Update directly in each app. For older versions, replace the EXE and install the new APK over the existing app once to keep your settings.

- **Windows** — Click **Updates** and confirm the GitHub check. With 1.6 or newer, approve the download and automatic restart in one step. The app reuses unchanged embedded files and shows the download size before you approve. It checks the complete EXE, ends any active mic session, keeps a versioned `.bak` beside the app and restarts. Pair again to resume. Keep the app in a writable folder.
- **Moving from Windows 1.4 or 1.5** — These versions download the full EXE once. Disconnect before approving the install and restart. Partial downloads apply to subsequent updates.
- **Android** — Stop the mic and tap **Check GitHub for updates**. If an update is available, Android may ask you to allow installs from QuietWire. Approve the download and confirm the system installer. You can turn off that permission afterwards.

Both apps verify the release signature and the downloaded file. Starting with 1.5, Android also checks the APK package name, version and signing certificate before requesting installation. Checks happen only on request. The public Windows EXE has no Authenticode signature and Windows may show a SmartScreen warning. [How update verification works](SECURITY.md#updates)

**If Play Protect flags the APK as harmful or blocks installation, stop and leave Play Protect enabled.** A user reported this on version 1.4.0. The cause is unconfirmed. See [how to report a warning](SECURITY.md#play-protect).

**Upgrading from 1.0?** Replace the EXE and update the APK in place. Turn off USB debugging and revoke old debugging authorizations if you no longer need them. Version 1.0 used a different protocol. The 1.6 EXE accepts 1.1 phones in Voice and Lossless modes.

## Controls

- Tap **AltGr** by itself or click the microphone to mute. A mute set on Android can only be released on the phone. Enable **Start muted** to join with capture off.
- Toggle **Mic overlay** to keep your status above other windows while minimized. Exclusive fullscreen games can cover it.
- Tap **Stop**, disconnect in Windows, or unplug the cable to end a session. Press Escape to stop waiting on Windows. Windows returns to listening for new pairing requests after the phone stops or the cable disconnects. A fresh confirmation is always required. Relaunch the EXE to resume detection after stopping on Windows.

### Customize your microphone status

Open **Mic overlay → Customize**. For a small crossed-out microphone that appears only while muted during a session, select **Icon → Muted only → Save overlay**. Leave the overlay switch on.

![QuietWire overlay editor showing an icon only while muted](docs/overlay.png)

- Choose **Badge**, **Icon**, **Dot** or **Text**. Use **Overlay size** to resize the entire indicator. In Icon or Dot mode, **Icon size** or **Dot size** changes just the symbol inside it. In Badge or Text mode, use **Custom labels**. Preview both states as you adjust the sliders.
- Select **Always**, **Connected** or **Muted only**. The first option also shows connection status while idle. The second keeps the overlay visible throughout a paired session.
- Drag the marker to position the overlay, or use the arrow keys while the map is focused. Click **Display** to cycle between monitors when more than one is available.
- **Save overlay** keeps the settings on this PC. **Cancel** or **Esc** restores the previous appearance. **Reset defaults** lets you preview the original style before saving.

## Hear yourself and troubleshoot gaps

Click **Listen to myself** and choose the output your headphones use. Use headphones to avoid feedback. Playback starts at 25% of the processed signal, before your Windows volume setting. Reopen the menu to change the level or choose Off. Monitoring turns off at disconnect. It works without VB-CABLE.

Click **Audio diagnostics**, **Why did it stop?** or the live counters to distinguish USB loss from a playback interruption. The counters and last stop reason stay in memory. QuietWire can restart a stalled model or recreate a lost Android recorder once per 30 seconds. Android holds a partial wake lock during the confirmed session so USB control messages can continue with the screen off. Windows discards individual duplicate, late, malformed or unauthenticated audio packets and continues with the next verified packet. Protected mode can recover the preceding block from that packet. If Windows receives no verified audio or heartbeat for 1.8 seconds it ends the session and listens for a new pairing request. Compare the new codes before resuming.

The **USB packets missed** counter measures gaps in the sequence of verified packets. The three rejection counters explain which packets Windows discarded. A damaged packet may also cause a gap, so these numbers can overlap. **Cable playback resets** count separate interruptions in Windows audio output.

| What you hear | What to try |
| --- | --- |
| Choppy speech, cable playback resets | Switch **Audio buffer** to **Stable** for a 120 ms target. **Auto** starts at 80 ms and adapts. **Fast** targets 30 ms for lower delay. Allow a brief pause when switching. |
| Missing USB packets | Before pairing, choose **Audio mode → Protected** on Android. Each 24 kHz ADPCM packet carries a backup of the preceding 10 ms. It can recover one missing block per gap. |
| Good local monitoring but clipped speech in a call | Check the calling app’s input, noise suppression and automatic speech threshold. |
| Quiet words disappear with no losses or resets | Try turning off noise suppression. If available, try **Use unprocessed phone mic** on Android. |

**Voice** sends 48 kHz mono IMA ADPCM. **Lossless** sends 16-bit 48 kHz PCM and needs more USB bandwidth. These describe the transport. Playback can include clock correction, resampling, gain and filters. Buffer targets exclude phone, driver and application latency.

## Make quiet speech louder

Choose **Voice model → Studio**, **Voice tone → Natural** and enable **Auto level**. Start at **−16 dB** and move the speech target towards **−12 dB** for more volume. Compare the sound through headphones at low volume. For the best source signal try Lossless on the phone with a steady USB connection.

- Auto level estimates the level of the enhanced voice and holds gain through quiet pauses. The slider sets a speech RMS target in dBFS. The actual level depends on the voice, noise floor and peaks.
- For a fixed boost, switch Auto level off. Manual gain spans −12 to +36 dB. Raising gain also raises any remaining noise.
- Peak guard looks ahead 10 ms and limits boosted samples to about −1.5 dBFS. If you see sustained reduction, lower the target. It cannot repair clipping that already happened at the phone.
- Voice tone uses a low cut, gentle EQ and a de-esser. Try **Warm** for a thin voice or **Clear** for more articulation. Choose Off to leave the tone alone. These controls work with every model.

## Voice models

The selected model processes speech on the Windows CPU before gain. Choose one under **Voice model**. Studio and Light work offline out of the box. Switching to Light or Off stops the DPDFNet2 worker.

| Mode | Engine | Use |
| --- | --- | --- |
| Off | No denoiser | Clean rooms or music |
| Light | [RNNoise](https://github.com/jneem/nnnoiseless) | Everyday speech, embedded in the EXE |
| Studio | [Ceva DPDFNet2 HR](https://huggingface.co/Ceva-IP/DPDFNet) | Built-in 48 kHz speech enhancement with about 50 ms model delay in local tests |
| Strong | [DeepFilterNet3 low latency](https://github.com/Rikorose/DeepFilterNet/releases/tag/v0.5.6) | Optional full-band speech enhancement for noisy spaces |

Select **Voice model → Strong** to get DeepFilterNet3. Approve the one-time GitHub download, then select Strong again. The verified plugin goes in `%LOCALAPPDATA%\Programs\QuietWire`. You can also use [Get-Strong.ps1](Get-Strong.ps1) next to QuietWire.exe. For manual setup, [download the plugin](https://github.com/Rikorose/DeepFilterNet/releases/download/v0.5.6/deep_filter_ladspa-0.5.6-x86_64-pc-windows-msvc.dll), verify SHA-256 `f97e34275eb884b6076a96d261683d2a43c6b2d97ddf9e346bc06f7c8057eb04`, and save it as `DeepFilter.dll` next to the EXE. The plugin needs the Microsoft Visual C++ x64 runtime. QuietWire checks the plugin hash before loading it in a separate worker. Remove the DLL with QuietWire closed to uninstall Strong mode.

When you switch between speech filters, the current one stays active while the next warms up. Starting from Off pauses capture until the selected model loads. Its model adds latency and can affect voice quality. Nearby voices may still come through with any model. No NVIDIA or cloud service is required.

## Privacy and limitations

- Streaming works offline. There is no account, analytics, audio recording to disk or scheduled update check. Android uses its internet permission for user-requested GitHub updates. The QR code is a static GitHub download link. The release EXE embeds the same signed APK for offline use.
- Audio and control frames are encrypted. The pairing code changes every session. Always verify it. This custom protocol has not had an independent audit.
- Use one phone that supports [USB MIDI peripheral mode](https://source.android.com/docs/core/audio/midi_test). QuietWire carries its encrypted data in MIDI system-exclusive messages. The phone does not become a standard USB audio device. Close competing MIDI applications and disconnect other MIDI gear.
- Only QuietWire’s own audio is muted. Other applications can capture or play audio through VB-CABLE. See [SECURITY.md](SECURITY.md) for what the shortcut, driver and optional filter can access.
- Tests cover Windows cable output, the voice models, the signed APK and simulated Java-to-Rust sessions including tampering, replay and packet loss. Hardware tests opened USB MIDI ports and played silent bursts through a Windows cable endpoint. Testing with synthetic speech is no substitute for listening to your own phone in your room. USB MIDI compatibility and performance depend on your device and drivers.

## Build from source

Use Windows x64, Visual Studio C++ Build Tools, a Windows 10/11 SDK, stable Rust MSVC (tested with Rust 1.98.1), and a JDK (tested with JDK 23). Set `JAVA_HOME` to the JDK folder. Review the [Android SDK terms](https://developer.android.com/studio/terms) before fetching the tools.

```powershell
.\build.ps1
```

The script downloads the pinned Android tools and [model assets](Get-ModelAssets.ps1), verifies their hashes and checks the Microsoft runtime signature. It builds and signs the Android app, embeds it in QuietWire.exe, runs tests and writes the release files to `dist`. The first Android build generates a local signing key under `%LOCALAPPDATA%\QuietWire-Signing`. Its password is protected by Windows DPAPI. Back up your signing credentials securely if you plan to issue updates. Builds signed with another key cannot update the official APK in place.

For official releases, use PowerShell 7.2+ and `.\build.ps1 -SignUpdate` on the signing account. It generates signed `QuietWire.qwu` and `QuietWire.qwi` files alongside the apps. For a Windows-only release, preserve the current signed APK in `dist`, keep its Android version and code, and run `cargo build --release --locked` followed by `.\package.ps1 -SignUpdate`. When changing Android, align the new APK version name with the release version and increment the Android version code. For a fork, change the repository URLs, use your own app ID and APK key, replace the public modulus with one created via `.\Sign-Update.ps1 -Initialize` after moving the existing **public** key out of the fork, and point the QR to your APK. Keep the two signing identities separate. [Release verification](SECURITY.md#updates)

For a Windows-only build, run `.\Get-ModelAssets.ps1` once, then `cargo build --release --locked`. Offline APK export requires `dist/QuietWire.apk` at build time. When distributing your own build, update `src/apk.qr` to point to your own signed APK. See [security details](SECURITY.md) for runtime caching and telemetry controls.

Run `cargo test --release --locked` for the core tests and `cargo audit` for RustSec advisories. For device-dependent tests, install VB-CABLE, run `.\Get-Tools.ps1`, and place the verified optional DLL in `target\release`. Then run `cargo test --release --locked -- --include-ignored --skip check_signed_release --skip check_published_release --skip github_redirects`. This opens the cable and a compatible monitor output for silence, probes for USB MIDI ports without sending data, and tests both speech workers and model switching with synthetic audio. The skipped tests check signed release files and GitHub downloads.

QuietWire uses six direct Rust crates. The two Microsoft Windows crates provide Win32 and COM bindings. The other four are ring for cryptography, nnnoiseless for RNNoise, rustfft for signal processing and ort-sys for the ONNX Runtime C API. Version 0.5.1 of nnnoiseless avoids the additional easyfft dependencies and uses the same RNNoise weights as 0.5.2. No WebView, Node runtime, Android support library or Gradle install is required.

## License and credits

QuietWire code is [MIT licensed](LICENSE). QuietWire includes Ceva DPDFNet2 HR weights under Apache 2.0 and Microsoft ONNX Runtime under MIT. The release includes the license texts and notices in ThirdParty.txt. VB-CABLE and the optional DeepFilter plugin are separate downloads under their respective licenses. QuietWire is independent of WO Mic and NVIDIA.

Project tagline supplied by the maintainer — “Ad-free and vibe-coded with Astra 6.3.”
