use crate::{
    audio::{Cable, Com},
    dsp::Voice,
    protocol::{Session, PACKET},
    usb::Bridge,
};
use std::{
    io::Read,
    net::{Shutdown, TcpStream},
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
                Some("2") => 2,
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
    pub cable: bool,
    pub live: bool,
    pub muted: bool,
    pub phone_muted: bool,
    pub info: &'static str,
    pub code: String,
    pub peak: u32,
}
impl View {
    pub fn new(cable: bool) -> Self {
        Self {
            settings: Settings::load(),
            busy: false,
            cable,
            live: false,
            muted: false,
            phone_muted: false,
            info: "Tap Prepare USB on your phone, then connect.",
            code: String::new(),
            peak: 0,
        }
    }
    pub fn status(&self) -> &'static str {
        if self.live {
            if self.muted {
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
            "Pairing"
        } else {
            "Offline"
        }
    }
}
pub struct Link {
    pub view: View,
    stop: bool,
    socket: Option<TcpStream>,
}
pub type Shared = Arc<Mutex<Link>>;
impl Link {
    pub fn create() -> Shared {
        let cable = Com::init().is_ok_and(|_com| matches!(Cable::open(), Ok(Some(_))));
        Arc::new(Mutex::new(Self {
            view: View::new(cable),
            stop: false,
            socket: None,
        }))
    }
    pub fn disconnect(&mut self) {
        self.stop = true;
        if let Some(sock) = self.socket.take() {
            let _ = sock.shutdown(Shutdown::Both);
        }
    }
    pub fn toggle(shared: &Shared) {
        let mut link = shared.lock().unwrap();
        if link.view.busy {
            link.disconnect();
            return;
        }
        link.stop = false;
        link.view.busy = true;
        link.view.info = "Starting the USB connection…";
        let shared = shared.clone();
        thread::spawn(move || {
            let result = run(&shared);
            let mut link = shared.lock().unwrap();
            link.socket = None;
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
const LOST: &str = "Phone disconnected. Tap Prepare USB to retry.";
fn run(shared: &Shared) -> Result<(), &'static str> {
    let _com = Com::init().map_err(|_| AUDIO)?;
    let mut cable = Cable::open().map_err(|_| AUDIO)?;
    shared.lock().unwrap().view.cable = cable.is_some();
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("adb")))
        .ok_or("Missing app folder.")?;
    let mut bridge = Bridge::start(&dir)?;
    let start = Instant::now();
    let mut stream = loop {
        if shared.lock().unwrap().stop {
            return Ok(());
        }
        if !bridge.alive() {
            return Err("USB helper stopped. Close other ADB tools and retry.");
        }
        match bridge.connect() {
            Ok(sock) => break sock,
            Err(info) => {
                if start.elapsed().as_secs() > 90 {
                    return Err("Timed out. Check the USB cable and retry.");
                }
                if start.elapsed().as_millis() > 600 {
                    shared.lock().unwrap().view.info = info;
                }
                thread::sleep(Duration::from_millis(450));
            }
        }
    };
    shared.lock().unwrap().socket = Some(stream.try_clone().map_err(|_| LOST)?);
    let mut session = Session::pair(&mut stream)?;
    {
        let mut link = shared.lock().unwrap();
        link.view.code = session.code.clone();
        link.view.info = "If both codes match, start the mic on your phone.";
    }
    let mut packet = [0u8; PACKET];
    let mut voice = Voice::default();
    let mut strong = None;
    let mut last = None;
    let mut sent = Instant::now();
    loop {
        let (muted, enhance) = {
            let link = shared.lock().unwrap();
            if link.stop {
                return Ok(());
            }
            (link.view.muted, link.view.settings.noise == 2)
        };
        if last != Some(muted) || sent.elapsed() >= Duration::from_secs(1) {
            if muted && last != Some(true) {
                if let Some(output) = cable.as_mut() {
                    output.mute().map_err(|_| AUDIO)?;
                }
                voice = Voice::default();
                strong = None;
            }
            session.command(&mut stream, muted)?;
            last = Some(muted);
            sent = Instant::now();
        }
        // Warm a fresh model during pairing or mute. No muted samples go to it.
        if !enhance {
            strong = None;
        } else if strong.is_none() {
            strong = Some(crate::strong::Strong::spawn()?);
        }
        stream.read_exact(&mut packet).map_err(|_| LOST)?;
        let frame = session.open(&mut packet)?;
        if frame[0] == 2 {
            continue;
        }
        if frame[0] > 1 {
            return Err("Unexpected audio format.");
        }
        let (settings, skip) = {
            let mut link = shared.lock().unwrap();
            let view = &mut link.view;
            view.live = true;
            view.code.clear();
            view.phone_muted = frame[0] == 0;
            view.info = if view.muted && view.phone_muted {
                "Capture stopped on your phone."
            } else if view.muted {
                "Muted on PC. Pausing phone capture…"
            } else if view.phone_muted {
                "Resuming microphone…"
            } else if view.cable {
                "Select CABLE Output in your voice app."
            } else {
                "Meter only. Install VB-CABLE to use the mic."
            };
            let skip = view.muted || view.phone_muted || muted;
            if skip {
                view.peak = 0;
            }
            (view.settings.clone(), skip)
        };
        if skip {
            continue;
        }
        let (audio, peak) = if settings.noise == 2 {
            let Some(processor) = strong.as_mut() else {
                continue;
            };
            let Some(filtered) = processor.process(&frame[1..])? else {
                shared.lock().unwrap().view.info = "Loading DeepFilterNet3…";
                continue;
            };
            voice.render(&filtered, false, settings.gain)
        } else {
            voice.render(&frame[1..], settings.noise == 1, settings.gain)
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
