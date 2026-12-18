# QuietWire security notes

Use a trusted PC and phone. A mismatch between pairing codes means you should stop. Report vulnerabilities privately when possible. Keep audio, pairing codes, keys and personal device information out of public issues.

## Trust boundaries

- Version 1.3 does not use ADB, tethering, a network listener or a custom phone driver. Turn USB debugging off if you enabled it for version 1.0. QuietWire never installs software on a phone or changes its USB mode. The settings shortcut tries the system settings app. If you request pairing there, returning within two minutes can begin the handshake. Confirm the code on the phone to enable capture.
- Windows looks for one matching pair of USB MIDI ports. It can temporarily occupy an instrument’s ports while waiting. It waits for a QuietWire greeting before sending a handshake. Android looks for a USB MIDI peripheral with one input and output and excludes host-side USB instruments. Device enumeration cannot establish the identity of either peer. Other software with access to MIDI can observe traffic timing, inject packets or interrupt pairing.
- A capture session requires explicit confirmation on Android. The microphone service is unexported and stops with the task. The phone expects authenticated controls within 1.8 seconds and requests capture shutdown on timeout. USB and OS buffering can delay shutdown. The Windows client also ends a session when authenticated frames stop arriving.
- On PC mute the app discards audio, resets the cable and monitoring buffers, clears the filter state and requests that Android release its recorder. The phone mute lock takes priority over PC controls. Audio already handed to a calling app cannot be recalled.
- Windows registers for raw keyboard events during a live session to identify a right Alt tap without another key. It neither records nor transmits keystrokes. The desktop app targets active endpoints on the VB-Audio Virtual Cable interface. Other apps with access to those endpoints can send or receive unencrypted audio. QuietWire does not change Windows defaults.
- Listen to myself is off by default. It sends processed audio to a specific playback endpoint selected by the user. Choose a trusted output. A virtual or remote output may forward your voice. The app does not switch to a different endpoint if the selection disappears. The selection clears at disconnect.
- QuietWire makes no recordings and sends no analytics. Windows stores overlay, gain, buffer, model, tone and speech target preferences under `%LOCALAPPDATA%\QuietWire\preferences.txt`. Android stores Start muted, audio mode, the raw source preference and whether it asked for notifications. Operating system diagnostics, paging and other applications are outside the app’s control.

## Protocol

QW02 uses ephemeral P-256 ECDH. The phone sends a SHA-256 commitment to its public key before the PC sends its key. The PC checks the commitment. Both endpoints derive separate audio, control and check values using HKDF-SHA-256 with a transcript-bound salt. Compare the six-digit check value on the two devices for each session. There are no remembered device identities. This custom protocol has not been independently audited.

Messages use USB MIDI 1.0 SysEx with development identifier 0x7D, a QuietWire prefix, version, kind and seven-bit packing. Each 10 ms voice frame contains 480 mono samples at 48 kHz encoded as IMA ADPCM with a per-block predictor and index, or as signed little-endian 16-bit PCM. Protected mode sends two 24 kHz ADPCM blocks in one authenticated packet. The second is a backup of the prior block for isolated USB losses. The encoder clears its backup on pause. Pending and muted packets carry state only.

Each direction uses its own AES-256-GCM key. A transmitted increasing sequence number determines the 96-bit nonce. Authentication uses a 16-byte tag. Receivers permit gaps and reject replays. Malformed transport messages may be discarded. Failed authentication terminates the stream. Session keys are never deliberately written to disk.

## Supply chain

The release contains a self-signed Android application and an unsigned Windows program. The Windows release embeds a copy of the APK for offline export. Check its hash against the published APK. Verify the SHA-256 sums before installing. The QuietWire APK signing certificate SHA-256 fingerprint is `60614e795d54ab6dce31d1134b689d438e71dadd745a90a21e7931d61c7be1cb`. Compare that certificate on future releases.

Use only the official download links. The desktop app checks the optional DeepFilter DLL against a pinned SHA-256 before loading it. A checksum identifies a particular file. It cannot prove the upstream binary is harmless. The optional plugin process receives unencrypted PCM over anonymous pipes and runs with your user privileges. Process separation is for lifetime and fault management. The plugin has no security sandbox. Store all app files in a folder writable only by trusted users.

QuietWire.exe embeds the [Ceva DPDFNet2 48 kHz HR model](https://huggingface.co/Ceva-IP/DPDFNet) and Microsoft ONNX Runtime CPU 1.32.0. The worker verifies the model in memory. It caches the DLL and notices in `%LOCALAPPDATA%\QuietWire\Studio-1.32.0`. The worker checks the pinned DLL while holding a file lock, then loads it by absolute path with system-only dependency search. The cache can be removed with the application closed. An invalid runtime fails closed. It does not silently send unprocessed audio.

Microsoft ships telemetry in its prebuilt runtime. Following [Microsoft’s guidance](https://github.com/microsoft/onnxruntime/blob/main/docs/Privacy.md), QuietWire sets `ORT_DISABLE_TELEMETRY=1` in the worker environment before loading the DLL and calls DisableTelemetryEvents before creating a model session. The worker refuses to load the runtime if this opt-out is missing. This is a separate process running with user privileges. No OS network sandbox is applied. Use trusted builds and check the published digests. QuietWire loads ONNX Runtime only for the Studio voice model. Choose Light or Off to avoid loading it.

Cargo.lock covers Rust dependencies built into QuietWire. RustSec does not cover Android build tools, Microsoft system components, VB-CABLE, the DeepFilter plugin, ONNX Runtime, the model weights or the QuietWire protocol. Recheck upstream advisories and review pinned versions before updating the release.
