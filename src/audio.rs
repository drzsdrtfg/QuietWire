use crate::protocol::SAMPLES;
use windows::{
    core::Result,
    Win32::{
        Devices::FunctionDiscovery::{PKEY_DeviceInterface_FriendlyName, PKEY_Device_FriendlyName},
        Media::Audio::*,
        System::Com::{
            StructuredStorage::{PropVariantClear, PropVariantToString},
            *,
        },
    },
};

pub struct Com;
impl Com {
    pub fn init() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoint {
    id: String,
    pub name: String,
}
pub fn monitor_choices() -> Result<Vec<Endpoint>> {
    let _com = Com::init()?;
    Ok(unsafe { devices_for(eRender, false)? }
        .into_iter()
        .map(|(endpoint, _)| endpoint)
        .collect())
}
unsafe fn devices_for(flow: EDataFlow, cable: bool) -> Result<Vec<(Endpoint, IMMDevice)>> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let devices = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
    let mut matches = Vec::new();
    for i in 0..devices.GetCount()? {
        let dev = devices.Item(i)?;
        let Ok(props) = dev.OpenPropertyStore(STGM_READ) else {
            continue;
        };
        let property = |key| -> Option<String> {
            let mut value = props.GetValue(key).ok()?;
            let mut buf = [0u16; 512];
            let ok = PropVariantToString(&value, &mut buf);
            let _ = PropVariantClear(&mut value);
            ok.ok()?;
            Some(String::from_utf16_lossy(
                &buf[..buf.iter().position(|v| *v == 0)?],
            ))
        };
        let interface = property(&PKEY_DeviceInterface_FriendlyName).unwrap_or_default();
        let name = property(&PKEY_Device_FriendlyName).unwrap_or_default();
        // Look up the actual interface, never the default endpoint or a renamed speaker.
        if interface.is_empty() || (interface == "VB-Audio Virtual Cable") != cable {
            continue;
        }
        let Ok(raw) = dev.GetId() else { continue };
        let id = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        let Ok(id) = id else { continue };
        let wide = name.contains("16");
        let entry = (Endpoint { id, name }, dev);
        if wide || !cable {
            matches.push(entry)
        } else {
            matches.insert(0, entry)
        }
    }
    Ok(matches)
}

pub struct Cable {
    renderer: IAudioRenderClient,
    client: IAudioClient,
    size: u32,
    started: bool,
    timing: Timing,
    pub glitches: u32,
    pub queued_ms: u32,
}
// The WASAPI shared buffer is the playback queue. Prefill before starting and
// adjust gradually for independent phone and PC clocks. Never discard normal bursts.
#[derive(Default)]
struct Timing {
    average: i64,
    count: i32,
    correction: i32,
}
impl Timing {
    fn frames(&mut self, padding: u32, target: u32) -> u32 {
        // Average over half a second so USB bursts do not modulate pitch.
        self.average += i64::from(padding);
        self.count += 1;
        if self.count >= 50 {
            let mean = (self.average / i64::from(self.count)) as i32;
            let error = target as i32 - SAMPLES as i32 - mean;
            self.correction = if error.abs() < 480 {
                0
            } else {
                (error / 360).clamp(-5, 5)
            };
            self.average = 0;
            self.count = 0;
        }
        (SAMPLES as i32 + self.correction) as u32
    }
}
fn stereo(pcm: &[u8], dst: &mut [u8], volume: u8) {
    let samples = pcm.as_chunks::<2>().0;
    let frames = dst.len() / 4;
    for (i, out) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let n = i * (SAMPLES - 1);
        let den = frames - 1;
        let j = n / den;
        let x = i16::from_le_bytes(samples[j]) as i32;
        let y = if frames == SAMPLES {
            x
        } else {
            let next = i16::from_le_bytes(samples[(j + 1).min(SAMPLES - 1)]) as i32;
            x + (next - x) * (n % den) as i32 / den as i32
        };
        let bytes = ((y * i32::from(volume.min(100)) / 100) as i16).to_le_bytes();
        out[..2].copy_from_slice(&bytes);
        out[2..].copy_from_slice(&bytes);
    }
}
fn format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 1,
        nChannels: 2,
        nSamplesPerSec: 48000,
        nAvgBytesPerSec: 192000,
        nBlockAlign: 4,
        wBitsPerSample: 16,
        cbSize: 0,
    }
}
impl Cable {
    pub fn open() -> Result<Option<Self>> {
        unsafe {
            if devices_for(eCapture, true)?.is_empty() {
                return Ok(None);
            }
            let mut last = None;
            for (_, dev) in devices_for(eRender, true)? {
                match Self::open_device(dev) {
                    Ok(cable) => return Ok(Some(cable)),
                    Err(err) => last = Some(err),
                }
            }
            if let Some(err) = last {
                return Err(err);
            }
            Ok(None)
        }
    }
    pub fn monitor(endpoint: &Endpoint) -> Result<Option<Self>> {
        let found = unsafe { devices_for(eRender, false)? }
            .into_iter()
            .find(|(e, _)| e.id == endpoint.id);
        found
            .map(|(_, device)| Self::open_device(device))
            .transpose()
    }
    fn open_device(dev: IMMDevice) -> Result<Self> {
        unsafe {
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                2_400_000,
                0,
                &format(),
                None,
            )?;
            let size = client.GetBufferSize()?;
            let renderer = client.GetService()?;
            Ok(Self {
                renderer,
                client,
                size,
                started: false,
                timing: Timing::default(),
                glitches: 0,
                queued_ms: 0,
            })
        }
    }
    pub fn mute(&mut self) -> Result<()> {
        unsafe {
            if self.started {
                self.client.Stop()?;
            }
            self.client.Reset()?;
        }
        self.started = false;
        self.timing = Timing::default();
        self.queued_ms = 0;
        Ok(())
    }
    pub fn write(&mut self, pcm: &[u8], delay_ms: u32, volume: u8) -> Result<()> {
        assert_eq!(pcm.len(), SAMPLES * 2);
        unsafe {
            let mut pad = self.client.GetCurrentPadding()?;
            let target =
                (delay_ms.clamp(20, 120) * 48).min(self.size.saturating_sub(SAMPLES as u32));
            if self.started && (pad == 0 || self.size.saturating_sub(pad) < SAMPLES as u32 + 5) {
                // A long stall or severe backlog needs a fresh prefill.
                self.glitches = self.glitches.saturating_add(1);
                self.mute()?;
                pad = 0;
            }
            let frames = if self.started {
                self.timing.frames(pad, target)
            } else {
                SAMPLES as u32
            };
            let ptr = self.renderer.GetBuffer(frames)?;
            stereo(
                pcm,
                std::slice::from_raw_parts_mut(ptr, frames as usize * 4),
                volume,
            );
            self.renderer.ReleaseBuffer(frames, 0)?;
            self.queued_ms = (pad + frames) / 48;
            if !self.started && pad + frames >= target {
                self.client.Start()?;
                self.started = true;
            }
        }
        Ok(())
    }
}
impl Drop for Cable {
    fn drop(&mut self) {
        let _ = self.mute();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_at_unity_and_monitor_attenuates() {
        let mut pcm = [0u8; 960];
        for (i, dst) in pcm.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            dst.copy_from_slice(&(i as i16 * 50 - 12000).to_le_bytes());
        }
        for volume in [0, 25, 100] {
            for n in [475, 480, 485] {
                let mut out = vec![0u8; 4 * n];
                stereo(&pcm, &mut out, volume);
                for (i, b) in out.as_chunks::<4>().0.iter().enumerate() {
                    assert_eq!(&b[..2], &b[2..]);
                    let y = i16::from_le_bytes([b[0], b[1]]) as i32;
                    let want =
                        (i as i32 * 479 * 50 / (n as i32 - 1) - 12000) * i32::from(volume) / 100;
                    assert_eq!(y, want);
                }
            }
        }
    }
    #[test]
    fn buffer_handles_bursts_and_clock_drift() {
        for rate in [479, 480, 481] {
            let mut t = Timing::default();
            let mut queued = 3840;
            for k in 0..60000 {
                if k % 6 == 0 {
                    queued -= rate * 6
                }
                assert!((1..8500).contains(&queued));
                queued += t.frames(queued, 3840);
            }
        }
    }
    #[test]
    #[ignore = "plays only silence on a real VB-CABLE"]
    fn burst_test() -> Result<()> {
        let _com = Com::init()?;
        let mut cable = Cable::open()?.expect("VB-CABLE");
        let start = std::time::Instant::now();
        for n in 0..40 {
            if let Some(wait) = (start + std::time::Duration::from_millis(n * 60))
                .checked_duration_since(std::time::Instant::now())
            {
                std::thread::sleep(wait);
            }
            for _ in 0..6 {
                cable.write(&[0; 960], 90, 100)?;
            }
        }
        println!(
            "60 ms bursts, {} ms queued, {} playback resets",
            cable.queued_ms, cable.glitches
        );
        assert!(cable.started);
        assert_eq!(cable.glitches, 0);
        Ok(())
    }
    #[test]
    #[ignore = "opens a selected non-cable endpoint for silence only"]
    fn monitor_silence() -> Result<()> {
        let _com = Com::init()?;
        let devices = monitor_choices()?;
        assert!(devices
            .iter()
            .all(|v| !v.name.contains("VB-Audio Virtual Cable")));
        let Some(endpoint) = devices
            .iter()
            .find(|v| v.name.contains("High Definition Audio Device") && !v.name.contains("AMD"))
        else {
            return Ok(());
        };
        let mut monitor = Cable::monitor(endpoint)?.expect("endpoint removed");
        for _ in 0..6 {
            monitor.write(&[0; 960], 30, 25)?;
        }
        assert!(monitor.started);
        monitor.mute()?;
        assert_eq!(monitor.queued_ms, 0);
        Ok(())
    }
    #[test]
    #[ignore = "requires a real VB-CABLE device"]
    fn check_cable() -> Result<()> {
        let _com = Com::init()?;
        let mut cable = Cable::open()?.expect("VB-CABLE not found");
        for _ in 0..3 {
            for _ in 0..6 {
                cable.write(&[0; 960], 50, 100)?;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(cable.started);
            cable.mute()?;
            assert_eq!(unsafe { cable.client.GetCurrentPadding()? }, 0);
        }
        Ok(())
    }
}
