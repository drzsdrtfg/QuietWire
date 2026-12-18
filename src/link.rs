use crate::{
    audio::{Cable, Com},
    dsp::Voice,
    framing::{Channel, AUDIO as VOICE, HELLO},
    protocol::Session,
    usb::Bridge,
};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, PartialEq, Eq)]
pub struct Settings {
    pub overlay: bool,
    pub noise: u8,
    pub gain: i32,
}
impl Settings {
    fn path() -> Option<std::path::PathBuf> {
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("QuietWire");
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir.join("preferences.txt"))
    }
    pub fn load() -> Self {
        let data = Self::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let mut parts = data.split_whitespace();
        Self {
            overlay: parts.next() != Some("0"),
            noise: match parts.next() {
                Some("0") => 0,
                Some("2") if crate::strong::installed() => 2,
                _ => 1,
            },
            gain: parts
                .next()
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(0)
                .clamp(-12, 18),
        }
    }
    pub fn save(&self) {
        if let Some(path) = Self::path() {
            let _ = std::fs::write(
                path,
                format!("{} {} {}", self.overlay as u8, self.noise, self.gain),
            );
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct View {
    pub settings: Settings,
    pub busy: bool,
    pub midi: bool,
    pub cable: bool,
    pub cable_busy: bool,
    pub live: bool,
    pub muted: bool,
    pub phone_muted: bool,
    pub locked: bool,
    pub lossless: bool,
    pub seconds: u64,
    pub dropped: u32,
    pub info: &'static str,
    pub code: String,
    pub peak: u32,
}
impl View {
    pub fn new() -> Self {
        Self {
            settings: Settings::load(),
            busy: false,
            midi: false,
            cable: false,
            cable_busy: false,
            live: false,
            muted: false,
            phone_muted: false,
            locked: false,
            lossless: false,
            seconds: 0,
            dropped: 0,
            info: "Starting the USB connection…",
            code: String::new(),
            peak: 0,
        }
    }
    pub fn status(&self) -> &'static str {
        if self.live {
            if self.muted || self.locked {
                "Muted"
            } else if self.phone_muted {
                "Resuming"
            } else if self.cable {
                "Live"
            } else {
                "Test only"
            }
        } else if !self.code.is_empty() {
            "Verify"
        } else if self.busy {
            if self.midi {
                "Pairing"
            } else {
                "Offline"
            }
        } else {
            "Offline"
        }
    }
}
pub struct Link {
    pub view: View,
    stop: bool,
}
pub type Shared = Arc<Mutex<Link>>;
impl Link {
    pub fn create() -> Shared {
        Arc::new(Mutex::new(Self {
            view: View::new(),
            stop: false,
        }))
    }
    pub fn disconnect(&mut self) {
        self.stop = true;
    }
    pub fn toggle(shared: &Shared) {
        let mut link = shared.lock().unwrap();
        if link.view.busy {
            link.disconnect();
            return;
        }
        link.stop = false;
        link.view.busy = true;
        link.view.dropped = 0;
        link.view.seconds = 0;
        link.view.lossless = false;
        link.view.info = "Starting the USB connection…";
        let shared = shared.clone();
        thread::spawn(move || {
            let result = run(&shared);
            let mut link = shared.lock().unwrap();
            link.view.midi = false;
            link.view.locked = false;
            link.view.busy = false;
            link.view.live = false;
            link.view.phone_muted = false;
            link.view.code.clear();
            link.view.peak = 0;
            link.view.info = if link.stop {
                "Disconnected. Your microphone is off."
            } else {
                result.err().unwrap_or("Phone disconnected.")
            };
        });
    }
}
const AUDIO: &str = "Cannot open VB-CABLE. Check Windows sound settings.";
const LOST: &str = "USB disconnected. Check MIDI and tap Pair with PC.";
fn connect_cable(shared: &Shared) -> Option<Cable> {
    let result = Cable::open();
    let mut link = shared.lock().unwrap();
    link.view.cable_busy = result.is_err();
    let cable = result.ok().flatten();
    link.view.cable = cable.is_some();
    cable
}
fn run(shared: &Shared) -> Result<(), &'static str> {
    let _com = Com::init().map_err(|_| AUDIO)?;
    let mut missing = connect_cable(shared).is_none();
    let mut checked_audio = Instant::now();
    let mut port: Option<Bridge> = None;
    let mut checked = Instant::now();
    let (mut bridge, hello) = loop {
        if shared.lock().unwrap().stop {
            return Ok(());
        }
        if missing && checked_audio.elapsed() >= Duration::from_secs(3) {
            missing = connect_cable(shared).is_none();
            checked_audio = Instant::now();
        }

        if let Some(dev) = port.as_mut() {
            if checked.elapsed().as_secs() >= 2 {
                checked = Instant::now();
                if !dev.present() {
                    port = None;
                    continue;
                }
            }
            if let Some(m) = dev.next(Duration::from_millis(100))? {
                if m.kind == HELLO && m.body.len() == 36 && m.body.starts_with(b"QW02") {
                    break (port.take().unwrap(), m.body);
                }
            }
        } else {
            match Bridge::open() {
                Ok(dev) => {
                    port = Some(dev);
                    let mut link = shared.lock().unwrap();
                    link.view.midi = true;
                    link.view.info = "USB MIDI ready. Tap Pair with PC on the phone.";
                }
                Err(info) => {
                    {
                        let mut link = shared.lock().unwrap();
                        link.view.midi = false;
                        link.view.info = info;
                    }
                    thread::sleep(Duration::from_millis(750));
                }
            }
        }
    };
    let mut session = Session::pair(&mut bridge, &hello)?;
    let mut cable = connect_cable(shared);
    {
        let mut link = shared.lock().unwrap();
        link.view.code = session.code.clone();
        link.view.info = "Confirm on your phone only if both codes match.";
    }
    let result = stream(shared, &mut cable, &mut bridge, &mut session);
    let _ = session.command(&mut bridge, 2);
    result
}

fn stream(
    shared: &Shared,
    cable: &mut Option<Cable>,
    bridge: &mut impl Channel,
    session: &mut Session,
) -> Result<(), &'static str> {
    let mut voice = Voice::default();
    let mut strong = None;
    let mut last = None;
    let mut sent = Instant::now();
    let mut received = Instant::now();
    let mut started = None;
    let mut paused = false;
    let mut gaps = 0;
    let mut checked_audio = Instant::now();
    loop {
        let (muted, enhance) = {
            let link = shared.lock().unwrap();
            if link.stop {
                return Ok(());
            }
            (link.view.muted, link.view.settings.noise == 2)
        };
        if last != Some(muted) || sent.elapsed() >= Duration::from_millis(350) {
            session.command(bridge, u8::from(!muted))?;
            if muted && last != Some(true) {
                if let Some(output) = cable.as_mut() {
                    output.mute().map_err(|_| AUDIO)?;
                }
                voice = Voice::default();
                strong = None;
            }
            last = Some(muted);
            sent = Instant::now();
        }
        if !enhance {
            strong = None
        } else if strong.is_none() {
            strong = Some(crate::strong::Strong::spawn()?);
        }
        if received.elapsed() >= Duration::from_millis(1800) {
            return Err(LOST);
        }
        if cable.is_none() && checked_audio.elapsed() >= Duration::from_secs(3) {
            *cable = connect_cable(shared);
            checked_audio = Instant::now();
        }
        let Some(mut message) = bridge.next(Duration::from_millis(40))? else {
            continue;
        };
        if message.kind != VOICE {
            continue;
        }
        let (frame, gap) = session.open(&mut message.body)?;
        received = Instant::now();
        gaps = u32::saturating_add(gaps, gap);
        if frame == [2] && started.is_none() {
            continue;
        }
        if !matches!((frame[0], frame.len()), (0 | 3, 1) | (1, 244) | (4, 961)) {
            return Err("Invalid voice frame.");
        }
        let (settings, skip) = {
            let mut link = shared.lock().unwrap();
            let view = &mut link.view;
            view.live = true;
            view.seconds = started.get_or_insert_with(Instant::now).elapsed().as_secs();
            view.dropped = gaps;
            view.code.clear();
            view.locked = frame[0] == 3;
            view.phone_muted = frame[0] == 0 || view.locked;
            if !view.phone_muted {
                view.lossless = frame[0] == 4;
            }
            view.info = if view.locked {
                "Muted on the phone. Only the phone can release it."
            } else if view.muted && view.phone_muted {
                "Capture stopped on your phone."
            } else if view.muted {
                "Muted on PC. Pausing phone capture…"
            } else if view.phone_muted {
                "Resuming microphone…"
            } else if view.cable_busy {
                "VB-CABLE unavailable. Retrying automatically."
            } else if !view.cable {
                "Meter only. Install VB-CABLE to use the mic."
            } else if gaps > 5 && view.lossless {
                "USB frames lost. Reconnect with Lossless off."
            } else {
                "Select CABLE Output in your voice app."
            };
            let skip = view.muted || view.phone_muted || muted;
            if skip {
                view.peak = 0;
            }
            (view.settings.clone(), skip)
        };
        if skip {
            if !paused {
                if let Some(out) = cable.as_mut() {
                    out.mute().map_err(|_| AUDIO)?;
                }
                voice = Voice::default();
                strong = None;
            }
            paused = true;
            continue;
        }
        paused = false;
        let pcm = crate::codec::decode(frame)?;
        let (audio, peak) = if settings.noise == 2 {
            let Some(processor) = strong.as_mut() else {
                continue;
            };
            let Some(filtered) = processor.process(&pcm)? else {
                shared.lock().unwrap().view.info = "Loading DeepFilterNet3…";
                continue;
            };
            voice.render(&filtered, false, settings.gain)
        } else {
            voice.render(&pcm, settings.noise == 1, settings.gain)
        };
        let mut link = shared.lock().unwrap();
        if !link.view.muted && !link.stop {
            if let Some(output) = cable.as_mut() {
                output.write(&audio).map_err(|_| AUDIO)?;
            }
            link.view.peak = peak.max(link.view.peak * 92 / 100);
        }
    }
}
