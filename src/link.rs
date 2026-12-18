use crate::{
    audio::{Cable, Com, Endpoint},
    dsp::Voice,
    framing::{Channel, AUDIO as VOICE, HELLO},
    protocol::{AudioReceiver, Rejected, Session, LOST},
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
    pub buffer: u8,
    pub auto: bool,
    pub target: i32,
    pub tone: u8,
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
                Some("3") | None => 3,
                Some("2") if crate::strong::installed() => 2,
                _ => 1,
            },
            gain: parts
                .next()
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(0)
                .clamp(-12, 36),
            buffer: parts
                .next()
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(0)
                .min(2),
            auto: parts.next().is_none_or(|n| n == "1"),
            target: parts
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(-16i32)
                .clamp(-24, -12),
            tone: parts
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or(1)
                .min(3),
        }
    }
    pub fn save(&self) {
        if let Some(path) = Self::path() {
            let _ = std::fs::write(
                path,
                format!(
                    "{} {} {} {} {} {} {}",
                    self.overlay as u8,
                    self.noise,
                    self.gain,
                    self.buffer,
                    self.auto as u8,
                    self.target,
                    self.tone
                ),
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
    pub protected: bool,
    pub monitor: Option<Endpoint>,
    pub monitor_failed: bool,
    pub volume: u8,
    pub recovered: u32,
    pub glitches: u32,
    pub restarts: u32,
    pub last_end: &'static str,
    pub queued: u32,
    pub seconds: u64,
    pub dropped: u32,
    pub rejected: Rejected,
    pub info: &'static str,
    pub code: String,
    pub peak: u32,
    pub boost: i32,
    pub reduction: u32,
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
            protected: false,
            monitor: None,
            monitor_failed: false,
            volume: 25,
            recovered: 0,
            glitches: 0,
            restarts: 0,
            last_end: "",
            queued: 0,
            seconds: 0,
            dropped: 0,
            rejected: Rejected::default(),
            info: "Starting the USB connection…",
            code: String::new(),
            peak: 0,
            boost: 0,
            reduction: 0,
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
                "Ready"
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
        link.view.queued = 0;
        link.view.protected = false;
        link.view.monitor_failed = false;
        link.view.seconds = 0;
        link.view.lossless = false;
        link.view.info = "Starting the USB connection…";
        Self::listen(shared.clone());
    }

    fn listen(shared: Shared) {
        thread::spawn(move || {
            let result = run(&shared);
            let mut link = shared.lock().unwrap();
            let again = !link.stop && matches!(result, Err(LOST | crate::usb::LOST));
            if link.view.live || !link.view.code.is_empty() {
                link.view.last_end = if link.stop {
                    "Disconnected on this PC."
                } else {
                    result.err().unwrap_or("Phone stopped.")
                };
            }
            if again && !link.view.live && link.view.code.is_empty() {
                drop(link);
                thread::sleep(Duration::from_millis(650));
                link = shared.lock().unwrap();
            }
            let again = again && !link.stop;
            link.view.midi = false;
            link.view.monitor = None;
            link.view.monitor_failed = false;
            link.view.queued = 0;
            link.view.locked = false;
            link.view.busy = again;
            link.view.live = false;
            link.view.phone_muted = false;
            link.view.code.clear();
            link.view.peak = 0;
            link.view.info = if again {
                "Starting the USB connection…"
            } else if link.stop {
                "Disconnected. Your microphone is off."
            } else {
                result.err().unwrap_or("Phone disconnected.")
            };
            if again {
                // Discard the old WinMM callback queue. Pairing and confirmation
                // start from scratch. Never resume monitoring or capture on our own.
                drop(link);
                Self::listen(shared);
            }
        });
    }
}
const AUDIO: &str = "Cannot open VB-CABLE. Check Windows sound settings.";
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
        link.view.dropped = 0;
        link.view.rejected = Rejected::default();
        link.view.glitches = 0;
        link.view.restarts = 0;
        link.view.recovered = 0;
        link.view.protected = false;
        link.view.lossless = false;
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
    let mut monitor: Option<(Endpoint, Cable)> = None;
    let mut auto_ms = 80;
    let mut listen_ms = 30;
    let mut continuous = false;
    let mut applied = None;
    let mut recovered = 0u32;
    let mut output_errors = 0u32;
    let mut models = crate::strong::Models::default();
    let mut last_recovery = None;
    let mut recovering = false;
    let mut last = None;
    let mut sent = Instant::now();
    let mut receiver = AudioReceiver::new(Instant::now());
    let mut started = None;
    let mut paused = false;
    let mut gaps = 0;
    let mut checked_audio = Instant::now();
    'stream: loop {
        let (muted, enhance, listen, buffer) = {
            let link = shared.lock().unwrap();
            if link.stop {
                return Ok(());
            }
            (
                link.view.muted,
                link.view.settings.noise,
                link.view.monitor.clone(),
                link.view.settings.buffer,
            )
        };
        if applied != Some(buffer) {
            if applied.is_some() {
                if let Some((_, out)) = monitor.as_mut() {
                    if out.mute().is_err() {
                        monitor = None;
                    }
                }
                if let Some(output) = cable.as_mut() {
                    output.mute().map_err(|_| AUDIO)?;
                }
            }
            applied = Some(buffer);
            auto_ms = 80;
            listen_ms = 30;
        }
        if monitor.as_ref().map(|(e, _)| e) != listen.as_ref() {
            monitor = None;
            listen_ms = 30;
            if let Some(e) = listen {
                match Cable::monitor(&e) {
                    Ok(Some(out)) => monitor = Some((e, out)),
                    _ => {
                        let mut link = shared.lock().unwrap();
                        if link.view.monitor.as_ref() == Some(&e) {
                            link.view.monitor = None;
                            link.view.monitor_failed = true;
                        }
                    }
                }
            }
        }
        if muted {
            models.clear_audio();
        }
        let ready = models.prepare(enhance)?;
        let pause = muted || !ready || recovering;
        recovering = false;
        if last != Some(pause) || sent.elapsed() >= Duration::from_millis(200) {
            session.command(bridge, u8::from(!pause))?;
            if pause && last != Some(true) {
                continuous = false;
                if let Some((_, out)) = monitor.as_mut() {
                    if out.mute().is_err() {
                        monitor = None;
                    }
                }
                if let Some(output) = cable.as_mut() {
                    output.mute().map_err(|_| AUDIO)?;
                }
                voice = Voice::default();
            }
            last = Some(pause);
            sent = Instant::now();
        }
        if cable.is_none() && checked_audio.elapsed() >= Duration::from_secs(3) {
            *cable = connect_cable(shared);
            checked_audio = Instant::now();
        }
        let wait = receiver
            .remaining(Instant::now())?
            .min(Duration::from_millis(40));
        let Some(mut message) = bridge.next(wait)? else {
            continue;
        };
        if message.kind != VOICE {
            continue;
        }
        let Some((frame, gap)) = receiver.receive(session, &mut message.body, Instant::now())?
        else {
            shared.lock().unwrap().view.rejected = receiver.rejected;
            continue;
        };
        gaps = u32::saturating_add(gaps, gap);
        if frame == [2] && started.is_none() {
            continue;
        }
        if !matches!(
            (frame[0], frame.len()),
            (0 | 3, 1) | (1, 244) | (4, 961) | (5, 248)
        ) {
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
                view.protected = frame[0] == 5;
            }
            view.info = if view.locked {
                "Muted on the phone. Only the phone can release it."
            } else if view.muted && view.phone_muted {
                "Capture stopped on your phone."
            } else if view.muted {
                "Muted on PC. Pausing phone capture…"
            } else if models.active() != Some(enhance) {
                if enhance == 2 {
                    "Loading DeepFilterNet3…"
                } else {
                    "Loading DPDFNet2 HR…"
                }
            } else if view.phone_muted {
                "Resuming microphone…"
            } else if view.cable_busy {
                "VB-CABLE unavailable. Retrying automatically."
            } else if !view.cable {
                "Meter only. Install VB-CABLE to use the mic."
            } else if gaps.saturating_sub(recovered) > 5 && !view.protected {
                "USB gaps detected. Try Protected mode on Android."
            } else if view.glitches > 2 && view.settings.buffer != 2 {
                "Audio running late. Try the Stable buffer."
            } else {
                "Select CABLE Output in your voice app."
            };
            let skip = view.muted || view.phone_muted || pause;
            if skip {
                view.peak = 0;
                view.queued = 0;
            }
            (view.settings.clone(), skip)
        };
        if skip {
            continuous = false;
            if !paused {
                if let Some((_, out)) = monitor.as_mut() {
                    if out.mute().is_err() {
                        monitor = None;
                    }
                }
                if let Some(out) = cable.as_mut() {
                    out.mute().map_err(|_| AUDIO)?;
                }
                voice = Voice::default();
                models.clear_audio();
            }
            paused = true;
            continue;
        }
        paused = false;
        let blocks = crate::codec::blocks(frame, gap, continuous)?;
        if blocks[0].is_some() {
            recovered = recovered.saturating_add(1);
        }
        continuous = true;
        for block in blocks.into_iter().flatten() {
            let pcm = crate::codec::decode(block)?;
            // Complete this 10 ms block on the previous filtered path if the
            // selection changed while awaiting MIDI. Never forward a raw block
            // when the user has just enabled a filter.
            if settings.noise != enhance && enhance == 0 {
                continue;
            }
            let cleaned = match models.process(pcm) {
                Ok(filtered) => filtered,
                Err(reason) => {
                    // A blocked or crashed filter must never pass raw audio.
                    // Keep the authenticated USB session alive while replacing it.
                    let now = Instant::now();
                    if !allow_restart(last_recovery, now) {
                        return Err(reason);
                    }
                    last_recovery = Some(now);
                    models = crate::strong::Models::default();
                    voice = Voice::default();
                    continuous = false;
                    recovering = true;
                    let mut link = shared.lock().unwrap();
                    link.view.restarts = link.view.restarts.saturating_add(1);
                    link.view.info = "Restarting the voice model…";
                    continue 'stream;
                }
            };
            let (audio, peak) = voice.render(
                &cleaned,
                models.active() == Some(1),
                settings.gain,
                settings.auto.then_some(settings.target),
                settings.tone,
            );
            let mut link = shared.lock().unwrap();
            if !link.view.muted && !link.stop {
                if let Some(output) = cable.as_mut() {
                    let delay = match buffer {
                        1 => 30,
                        2 => 120,
                        _ => auto_ms,
                    };
                    let before = output.glitches;
                    if output.write(&audio, delay, 100).is_err() {
                        output_errors = output_errors
                            .saturating_add(output.glitches)
                            .saturating_add(1);
                        *cable = None;
                        link.view.cable = false;
                        link.view.cable_busy = true;
                        link.view.queued = 0;
                        link.view.glitches = output_errors;
                    } else {
                        if output.glitches != before && buffer == 0 {
                            auto_ms = (auto_ms + 20).min(120);
                        }
                        link.view.glitches = output_errors.saturating_add(output.glitches);
                        link.view.queued = output.queued_ms;
                    }
                }
                // Never route a monitor to a fallback device, even if the default changes.
                if let Some((endpoint, out)) = monitor.as_mut() {
                    let before = out.glitches;
                    if link.view.monitor.as_ref() == Some(endpoint)
                        && out
                            .write(
                                &audio,
                                if buffer == 2 { 90 } else { listen_ms },
                                link.view.volume,
                            )
                            .is_err()
                    {
                        monitor = None;
                        link.view.monitor = None;
                        link.view.monitor_failed = true;
                    } else if buffer == 0 && before != out.glitches {
                        listen_ms = (listen_ms + 20).min(90);
                    }
                }
                link.view.recovered = recovered;
                link.view.boost = voice.level.boost;
                link.view.reduction = voice
                    .level
                    .reduction
                    .max(link.view.reduction.saturating_sub(1));
                link.view.peak = peak.max(link.view.peak * 92 / 100);
            }
        }
    }
}
fn allow_restart(last: Option<Instant>, now: Instant) -> bool {
    last.is_none_or(|t| now.saturating_duration_since(t) >= Duration::from_secs(30))
}
#[test]
fn filter_recovery_is_rate_limited() {
    let now = Instant::now();
    assert!(allow_restart(None, now));
    assert!(!allow_restart(Some(now), now + Duration::from_secs(29)));
    assert!(allow_restart(Some(now), now + Duration::from_secs(30)));
}
