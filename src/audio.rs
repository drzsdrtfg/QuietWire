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

unsafe fn devices_for(flow: EDataFlow) -> Result<Vec<IMMDevice>> {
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
        if interface != "VB-Audio Virtual Cable" {
            continue;
        }
        if name.to_ascii_lowercase().contains("16") {
            matches.push(dev)
        } else {
            matches.insert(0, dev)
        }
    }
    Ok(matches)
}

pub struct Cable {
    renderer: IAudioRenderClient,
    client: IAudioClient,
    size: u32,
    started: bool,
    primed: bool,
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
            if devices_for(eCapture)?.is_empty() {
                return Ok(None);
            }
            let mut last = None;
            for dev in devices_for(eRender)? {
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
    fn open_device(dev: IMMDevice) -> Result<Self> {
        unsafe {
            let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                800_000,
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
                primed: false,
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
        self.primed = false;
        Ok(())
    }
    pub fn write(&mut self, pcm: &[u8]) -> Result<()> {
        assert_eq!(pcm.len(), SAMPLES * 2);
        unsafe {
            let pad = self.client.GetCurrentPadding()?;
            if self.size.saturating_sub(pad) < SAMPLES as u32 || pad > 5 * SAMPLES as u32 {
                return Ok(());
            }
            let dst = self.renderer.GetBuffer(SAMPLES as u32)?;
            let stereo = std::slice::from_raw_parts_mut(dst, SAMPLES * 4);
            for (out, sample) in stereo
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(pcm.as_chunks::<2>().0)
            {
                out[..2].copy_from_slice(sample);
                out[2..].copy_from_slice(sample);
            }
            self.renderer.ReleaseBuffer(SAMPLES as u32, 0)?;
            if !self.started && (self.primed || self.size < 2 * SAMPLES as u32) {
                self.client.Start()?;
                self.started = true;
            }
            self.primed = true;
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
    #[ignore = "requires a real VB-CABLE device"]
    fn check_cable() -> Result<()> {
        let _com = Com::init()?;
        let mut cable = Cable::open()?.expect("VB-CABLE not found");
        for _ in 0..3 {
            for _ in 0..6 {
                cable.write(&[0; 960])?;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert!(cable.started);
            cable.mute()?;
            assert_eq!(unsafe { cable.client.GetCurrentPadding()? }, 0);
        }
        Ok(())
    }
}
