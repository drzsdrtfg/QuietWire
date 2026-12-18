# QuietWire security notes

Use a trusted PC and a stock Android device. Disconnect and revoke debugging authorization if you see an unexpected prompt. To report a problem, use GitHub's private vulnerability reporting feature if available. Do not post personal device information, audio, pairing codes or keys in public issues.

## Trust boundaries

- USB debugging authorizes more than the audio application. A malicious program running on this PC may be able to access the phone through ADB. Loopback alone does not isolate software on one computer. Avoid permanent debugging authorization and disable USB and wireless debugging when finished.
- The Windows client starts its own copy of Google's ADB in a Windows job with termination on close. It requests a loopback listener on an ephemeral port with mDNS and emulator discovery disabled. It asks for `host:transport-usb` and `localabstract:app.quietwire.usb.v1`, without a forwarded audio port. The phone accepts the shell UID (2000) only. Root adbd and some vendor builds may be incompatible. This UID check cannot independently identify the physical transport. Keep wireless debugging disabled.
- Standard ADB keys and device authorization can persist after the helper exits. QuietWire never requests root, changes debugging settings or installs software on a phone.
- A capture session needs explicit confirmation on the phone. The Android service is unexported and stops with the task. Mute discards incoming audio on Windows, resets the cable buffer, clears the filter state and requests that Android release AudioRecord. Audio already handed to a calling app cannot be recalled.
- The client has no account, analytics, recording, crash upload or automatic update service. Preferences are stored in `%LOCALAPPDATA%\QuietWire\preferences.txt`. Android stores whether the optional notification prompt has been requested. RAM, OS diagnostics, paging and other applications are outside the application's control.

## Protocol

Protocol QW01 uses ephemeral P-256 ECDH with a phone-side SHA-256 public-key commitment before the PC sends its public key. Both endpoints derive separate audio, control and check values using HKDF-SHA-256 over the shared secret with a transcript-bound salt. The user compares the six-digit check value and starts capture on the phone. This is a custom protocol without an independent audit. A code mismatch means you should stop.

Audio frames contain a state byte and 480 little-endian signed 16-bit samples at 48 kHz. Pending and muted packets carry silence. Commands carry one byte. Both directions use AES-256-GCM with separate keys, implicit increasing nonces and 16-byte tags. Authentication failures, stale frames and broken connections terminate the stream. Session keys are never deliberately written to disk.

## Supply chain

The release contains a self-signed Android application and an unsigned Windows program. Verify the SHA-256 sums before installing. The QuietWire APK signing certificate SHA-256 fingerprint is `60614e795d54ab6dce31d1134b689d438e71dadd745a90a21e7931d61c7be1cb`. Compare that certificate on future releases.

Use only the official download links. The desktop app checks the pinned ADB binaries and optional DeepFilter DLL. A checksum identifies a particular file. It cannot prove the upstream binary is harmless. The optional plugin process receives unencrypted PCM over anonymous pipes and runs with your user privileges. Process separation is for lifetime and fault management. The plugin has no security sandbox. Store all app files in a folder writable only by trusted users.

Cargo.lock covers Rust dependencies built into QuietWire. RustSec does not cover the separately distributed Google tools, Microsoft system components, VB-CABLE, the DeepFilter plugin, or the QuietWire protocol. Recheck upstream advisories and review pinned versions before updating the release.
