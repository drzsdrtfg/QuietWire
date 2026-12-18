mod overlay;
use crate::{
    hotkey::AltGr,
    link::{Link, Shared, View},
    updates::{Job, Outcome, Request, Verified},
};
use overlay::Editor;
use std::{
    cell::{Cell, OnceCell, RefCell},
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
const W: i32 = 766;
const H: i32 = 614;
const BG: u32 = 0x101215;
const CARD: u32 = 0x1b1f24;
const TEXT: u32 = 0xf5f6f7;
const DIM: u32 = 0xadb5bd;
const MINT: u32 = 0xc0fa68;
const RED: u32 = 0xff858b;
const EDGE: u32 = 0x30363c;
const AMBER: u32 = 0xffd18c;
const TARGETS: [(i32, i32, i32, i32); 22] = [
    (52, 379, 280, 52),
    (391, 400, 344, 57),
    (391, 231, 344, 56),
    (390, 185, 34, 40),
    (703, 185, 34, 40),
    (678, 344, 59, 56),
    (561, 15, 76, 35),
    (655, 10, 46, 43),
    (706, 10, 46, 43),
    (423, 188, 279, 34),
    (142, 131, 100, 100),
    (25, 568, 391, 40),
    (24, 473, 336, 74),
    (395, 506, 112, 38),
    (507, 506, 112, 38),
    (619, 506, 112, 38),
    (79, 328, 226, 32),
    (268, 13, 197, 40),
    (391, 287, 344, 57),
    (512, 148, 140, 38),
    (466, 13, 94, 40),
    (391, 344, 287, 56),
];
const NONE: usize = 99;

struct App {
    shared: Shared,
    overlay: HWND,
    editor: Editor,
    dpi: i32,
    hover: Cell<usize>,
    pressed: Cell<usize>,
    focus: Cell<usize>,
    hot: RefCell<AltGr>,
    history: Cell<[u32; 48]>,
    last: RefCell<View>,
    job: RefCell<Option<Job>>,
    installing: RefCell<Option<(Verified, std::time::Instant, bool)>>,
    progress: Cell<usize>,
}
thread_local! {static APP:OnceCell<App>=const{OnceCell::new()};}
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
fn scale(n: i32, dpi: i32) -> i32 {
    (n * dpi + 48) / 96
}

struct Canvas {
    dc: HDC,
    dpi: i32,
}
impl Canvas {
    fn px(&self, n: i32) -> i32 {
        scale(n, self.dpi)
    }
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> RECT {
        RECT {
            left: self.px(x),
            top: self.px(y),
            right: self.px(x + w),
            bottom: self.px(y + h),
        }
    }
    unsafe fn box_(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        let area = self.rect(x, y, w, h);
        let brush = CreateSolidBrush(rgb(color));
        if r == 0 {
            FillRect(self.dc, &area, brush);
        } else {
            let old = SelectObject(self.dc, brush);
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            RoundRect(
                self.dc,
                area.left,
                area.top,
                area.right + 1,
                area.bottom + 1,
                self.px(r * 2),
                self.px(r * 2),
            );
            SelectObject(self.dc, pen);
            SelectObject(self.dc, old);
        }
        DeleteObject(brush);
    }
    #[allow(clippy::too_many_arguments)]
    unsafe fn label(
        &self,
        s: &str,
        x: i32,
        y: i32,
        width: i32,
        h: i32,
        sz: i32,
        bold: bool,
        c: u32,
        center: bool,
    ) {
        let mut area = self.rect(x, y, width, h);
        let font = CreateFontW(
            -self.px(sz),
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(self.dc, font);
        SetTextColor(self.dc, rgb(c));
        SetBkMode(self.dc, TRANSPARENT as i32);
        let chars: Vec<_> = s.encode_utf16().collect();
        DrawTextW(
            self.dc,
            chars.as_ptr(),
            chars.len() as i32,
            &mut area,
            DT_VCENTER
                | DT_SINGLELINE
                | DT_NOPREFIX
                | DT_END_ELLIPSIS
                | if center { DT_CENTER } else { 0 },
        );
        SelectObject(self.dc, old);
        DeleteObject(font);
    }
    unsafe fn line(&self, points: &[(i32, i32)], width: i32, c: u32) {
        let pen = CreatePen(PS_SOLID, self.px(width), rgb(c));
        let old = SelectObject(self.dc, pen);
        let mut p = [POINT::default(); 128];
        for (pt, (x, y)) in p.iter_mut().zip(points) {
            pt.x = self.px(*x);
            pt.y = self.px(*y);
        }
        Polyline(self.dc, p.as_ptr(), points.len() as i32);
        SelectObject(self.dc, old);
        DeleteObject(pen);
    }
    unsafe fn wave(&self, x: i32, mid: i32, color: u32) {
        for (i, h) in [10, 21, 30, 17, 8].into_iter().enumerate() {
            self.box_(x + i as i32 * 6, mid - h / 2, 4, h, 2, color);
        }
    }
    unsafe fn switch(&self, mid: i32, on: bool, hover: bool) {
        self.box_(
            689,
            mid - 12,
            44,
            24,
            12,
            if on {
                if hover {
                    0xe0ffad
                } else {
                    MINT
                }
            } else if hover {
                0x57616a
            } else {
                0x41494f
            },
        );
        self.box_(
            if on { 710 } else { 692 },
            mid - 9,
            18,
            18,
            9,
            if on { BG } else { TEXT },
        );
    }
    unsafe fn mic(&self, x: i32, y: i32, c: u32, off: bool) {
        self.mic_on(x, y, c, off, BG)
    }
    unsafe fn mic_on(&self, x: i32, y: i32, c: u32, off: bool, back: u32) {
        self.box_(x - 4, y - 10, 8, 13, 4, c);
        self.line(
            &[
                (x - 7, y - 2),
                (x - 7, y + 1),
                (x - 6, y + 4),
                (x - 3, y + 6),
                (x + 3, y + 6),
                (x + 6, y + 4),
                (x + 7, y + 1),
                (x + 7, y - 2),
            ],
            2,
            c,
        );
        self.line(&[(x, y + 6), (x, y + 10)], 2, c);
        self.line(&[(x - 4, y + 10), (x + 4, y + 10)], 2, c);
        if off {
            self.line(&[(x - 9, y - 9), (x + 9, y + 8)], 4, back);
            self.line(&[(x - 9, y - 9), (x + 9, y + 8)], 2, c);
        }
    }
    unsafe fn setup(&self, v: &View, hover: usize) {
        self.box_(
            24,
            75,
            336,
            382,
            22,
            if v.midi { 0x3c5143 } else { 0x31383e },
        );
        self.box_(25, 76, 334, 380, 21, 0x181e20);
        for i in 0..18 {
            let mut curve = [(0, 0); 100];
            for (j, pt) in curve.iter_mut().enumerate() {
                let x = j as f32 / 99.;
                let wave = (x * 9.0 + 0.07 * i as f32).sin() * 30.
                    + (x * 14. - 0.03 * i as f32).cos() * 12.;
                *pt = (26 + (332. * x) as i32, 197 + 4 * i + wave as i32);
            }
            self.line(&curve, 1, if v.midi { 0x34493a } else { 0x28373a });
        }
        self.label(
            "QuietWire for Android",
            34,
            80,
            316,
            37,
            20,
            true,
            TEXT,
            true,
        );
        self.label(
            "Scan for the signed APK on GitHub",
            34,
            112,
            316,
            24,
            14,
            false,
            0xb7bdb9,
            true,
        );
        self.box_(99, 139, 186, 186, 13, 0xffffff);
        // Precomputed 37 x 37 QR for the exact APK release on GitHub.
        let brush = CreateSolidBrush(rgb(0x0d100e));
        for (row, line) in include_str!("apk.qr").lines().enumerate() {
            for (col, dark) in line.bytes().enumerate() {
                if dark == b'1' {
                    FillRect(
                        self.dc,
                        &self.rect(118 + col as i32 * 4, 158 + row as i32 * 4, 4, 4),
                        brush,
                    );
                }
            }
        }
        DeleteObject(brush);
        if !APK.is_empty() {
            self.box_(
                98,
                331,
                188,
                28,
                10,
                if hover == 16 { 0x394837 } else { 0x273329 },
            );
            self.label(
                "Save APK to this PC   ↓",
                79,
                328,
                226,
                32,
                14,
                true,
                if hover == 16 { TEXT } else { MINT },
                true,
            );
        }
        let ready = v.midi;
        self.box_(26, 367, 332, 1, 0, 0x303a3b);
        self.box_(
            if ready { 110 } else { 106 },
            385,
            8,
            8,
            4,
            if ready { MINT } else { AMBER },
        );
        self.label(
            if ready {
                "USB MIDI ready"
            } else {
                "Waiting for USB"
            },
            36,
            374,
            312,
            29,
            17,
            true,
            if ready { MINT } else { TEXT },
            true,
        );
        let (one, two) = if !v.last_end.is_empty() && v.last_end != "Disconnected on this PC." {
            (
                if ready {
                    "Tap Pair with PC to reconnect."
                } else {
                    "Reconnect USB and select MIDI."
                },
                "Click “Why did it stop?” for details",
            )
        } else if ready {
            (
                "On the phone, tap Pair with PC.",
                "Check the code on both screens.",
            )
        } else if v.info == crate::usb::MISSING || v.info.starts_with("Starting") {
            (
                "On Android, tap Choose MIDI & pair.",
                "Select MIDI, then return to the app.",
            )
        } else {
            (v.info, "Open Setup for help.")
        };
        self.label(one, 30, 404, 324, 20, 14, false, DIM, true);
        self.label(two, 30, 424, 324, 20, 14, false, DIM, true);
    }
    unsafe fn hero(&self, a: &App, v: &View) {
        if v.busy && !v.live && v.code.is_empty() {
            self.setup(v, a.hover.get());
            return;
        }
        let hover = a.hover.get();
        let muted = v.muted || v.locked;
        let tint = if muted { RED } else { MINT };
        let base = if muted { 0x221b1d } else { 0x191e1b };
        self.box_(
            24,
            75,
            336,
            382,
            22,
            if muted { 0x483035 } else { 0x333b30 },
        );
        self.box_(25, 76, 334, 380, 21, base);
        let mix = |a: u32, b: u32, t: i32| -> u32 {
            let part = |shift: u32| {
                ((((a >> shift) & 255) * (100 - t) as u32 + ((b >> shift) & 255) * t as u32) / 100)
                    << shift
            };
            part(16) | part(8) | part(0)
        };
        let cx = 192;
        let cy = 185;
        for i in (0..32).rev() {
            let r = 47 + 2 * i;
            self.box_(
                cx - r,
                cy - r,
                2 * r,
                2 * r,
                r,
                mix(base, tint, 16 * (32 - i) * (32 - i) / 1024),
            );
        }
        // A ribbon around the mic. During capture its height follows the recent signal peaks.
        let mut path = [(0, 0); 112];
        for i in 0i32..24 {
            let p = i as f32 / 23.;
            for (j, pt) in path.iter_mut().enumerate() {
                let x = j as f32 / 111.;
                let strength = if v.live && !muted {
                    0.25 + 1.35 * (a.history.get()[j * 48 / 112] as f32 / 32768.).powf(0.35)
                } else {
                    1.
                };
                let y = (x * 12.7 - 0.8 + p * 2.7).sin() * (18. + 12. * (x * 8. + p).sin())
                    + (p - 0.5) * 39. * (x * 7. + 0.7).cos();
                *pt = (26 + j as i32 * 3, cy + (y * strength) as i32);
            }
            self.line(&path, 1, mix(base, tint, 12 + (i - 11).abs() * 3));
        }
        for r in [61, 53, 46] {
            let opacity = if r == 46 {
                100
            } else if r == 53 {
                28
            } else {
                12
            };
            self.box_(cx - r, cy - r, 2 * r, 2 * r, r, mix(base, tint, opacity));
            if r > 46 {
                self.box_(cx - r + 1, cy - r + 1, 2 * r - 2, 2 * r - 2, r - 1, base);
            }
        }
        if hover == 10 {
            self.box_(146, 139, 92, 92, 46, mix(tint, TEXT, 30));
        }
        let face = if hover == 10 {
            mix(tint, TEXT, 30)
        } else {
            tint
        };
        self.box_(182, 162, 20, 31, 10, BG);
        self.box_(186, 166, 12, 23, 6, face);
        self.line(
            &[
                (174, 178),
                (174, 184),
                (175, 189),
                (178, 194),
                (184, 198),
                (189, 199),
                (195, 199),
                (200, 198),
                (206, 194),
                (209, 189),
                (210, 184),
                (210, 178),
            ],
            4,
            BG,
        );
        self.box_(190, 198, 4, 10, 1, BG);
        self.box_(182, 206, 20, 4, 2, BG);
        if muted {
            self.line(&[(171, 161), (215, 205)], 9, face);
            self.line(&[(171, 161), (215, 205)], 4, BG);
        }
        let title = if !v.code.is_empty() {
            &v.code
        } else if v.live {
            if v.locked {
                "Phone muted"
            } else if v.muted {
                "Mic muted"
            } else if v.phone_muted {
                "Resuming…"
            } else if !v.cable {
                "Mic test"
            } else {
                "Mic live"
            }
        } else if v.busy {
            "Connecting…"
        } else {
            "Mic offline"
        };
        self.label(title, 36, 255, 312, 43, 30, true, TEXT, true);
        let mut rect = self.rect(53, 305, 278, 60);
        let font = CreateFontW(
            -self.px(16),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            4,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(self.dc, font);
        SetTextColor(self.dc, rgb(0xb7bdb9));
        let text: Vec<_> = v.info.encode_utf16().collect();
        DrawTextW(
            self.dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CENTER | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(self.dc, old);
        DeleteObject(font);
        let btn = if v.live {
            "Disconnect"
        } else if v.busy {
            "Cancel"
        } else {
            "Connect USB"
        };
        let fg = if v.busy { TEXT } else { BG };
        self.box_(
            52,
            379,
            280,
            52,
            14,
            if v.busy {
                if hover == 0 {
                    0x44484a
                } else {
                    0x323837
                }
            } else if hover == 0 {
                0xd6ff96
            } else {
                MINT
            },
        );
        if !v.busy {
            self.box_(127, 395, 10, 10, 1, fg);
            self.box_(129, 397, 6, 7, 0, MINT);
            self.box_(124, 402, 16, 8, 2, fg);
            self.box_(130, 409, 4, 6, 1, fg);
        }
        self.label(
            btn,
            if v.busy { 52 } else { 65 },
            379,
            280,
            52,
            17,
            true,
            fg,
            true,
        );
    }
    unsafe fn panel(&self, a: &App, v: &View) {
        let hover = a.hover.get();
        self.box_(0, 0, W, H, 0, BG);
        self.box_(0, 0, W, 62, 0, 0x15181c);
        self.box_(0, 61, W, 1, 0, 0x262b30);
        for id in [17, 20, 6] {
            let (x, y, w, h) = TARGETS[id];
            if hover == id || id == 20 {
                self.box_(
                    x + 4,
                    y + 1,
                    w - 8,
                    h - 3,
                    10,
                    if hover == id { 0x2d3539 } else { 0x20262b },
                );
            }
        }
        self.wave(27, 32, MINT);
        self.label("QuietWire", 65, 12, 128, 41, 23, true, TEXT, false);
        self.box_(190, 21, 73, 24, 9, 0x222b21);
        self.label(
            concat!("v", env!("CARGO_PKG_VERSION")),
            190,
            20,
            73,
            25,
            13,
            true,
            MINT,
            true,
        );
        let diagnostics = if v.live {
            format!(
                "{:02}:{:02}   ·   {} lost   ·   {} resets",
                v.seconds / 60,
                v.seconds % 60,
                v.dropped,
                v.glitches
            )
        } else {
            if v.last_end.is_empty() || v.last_end == "Disconnected on this PC." {
                "Audio diagnostics".to_string()
            } else {
                "Why did it stop?".to_string()
            }
        };
        self.label(
            &diagnostics,
            268,
            12,
            197,
            41,
            14,
            false,
            if hover == 17 {
                MINT
            } else if v.glitches > 0
                || v.dropped > v.recovered
                || (!v.live && !v.last_end.is_empty() && v.last_end != "Disconnected on this PC.")
            {
                AMBER
            } else {
                DIM
            },
            true,
        );
        let progress = if a.installing.borrow().is_some() {
            "Restart…".to_string()
        } else if a.job.borrow().is_some() {
            if a.progress.get() == 0 {
                "Working…".to_string()
            } else {
                format!("{}%", a.progress.get())
            }
        } else {
            "Updates".to_string()
        };
        self.label(
            &progress,
            466,
            12,
            94,
            41,
            14,
            true,
            if hover == 20 || a.job.borrow().is_some() {
                MINT
            } else {
                DIM
            },
            true,
        );
        self.label(
            "Setup",
            561,
            12,
            76,
            41,
            14,
            true,
            if hover == 6 { MINT } else { DIM },
            true,
        );
        self.box_(645, 22, 1, 21, 0, EDGE);
        if hover == 7 || hover == 8 {
            self.box_(
                TARGETS[hover].0 + 4,
                14,
                39,
                35,
                9,
                if hover == 7 { EDGE } else { 0xa63343 },
            );
        }
        self.line(&[(672, 32), (686, 32)], 2, DIM);
        self.line(&[(724, 26), (736, 38)], 2, TEXT);
        self.line(&[(736, 26), (724, 38)], 2, TEXT);
        self.hero(a, v);
        self.box_(376, 75, 366, 148, 18, 0x191e23);
        self.box_(376, 144, 366, 1, 0, 0x252b30);
        self.label("Output level", 393, 76, 128, 29, 16, true, TEXT, false);
        let live = v.live && !v.muted && !v.phone_muted;
        let (meter, color) = if live && v.reduction > 0 {
            (format!("Peak guard  −{} dB", v.reduction), AMBER)
        } else if live && v.settings.auto {
            (format!("Gain  {:+} dB", v.boost), MINT)
        } else if v.settings.auto || v.settings.gain > 0 || v.settings.tone > 0 {
            ("Peak guard on".into(), DIM)
        } else {
            (String::new(), DIM)
        };
        self.label(&meter, 515, 76, 142, 29, 13, false, color, true);
        let db = if !v.live || v.peak == 0 || v.muted {
            "−∞ dB".into()
        } else {
            format!("{:.0} dB", 20. * (v.peak as f32 / 32768.).log10())
        };
        self.label(&db, 663, 76, 74, 29, 14, true, DIM, true);
        let lit = if v.live && !v.muted {
            (43. * (v.peak as f32 / 32768.).powf(0.35)).ceil() as i32
        } else {
            0
        };
        for i in 0..43 {
            self.box_(
                394 + i * 8,
                116,
                5,
                21,
                2,
                if i >= lit {
                    EDGE
                } else if i > 39 {
                    AMBER
                } else {
                    MINT
                },
            );
        }
        let auto = v.settings.auto;
        self.label(
            if auto { "Speech target" } else { "Mic gain" },
            393,
            151,
            117,
            30,
            16,
            true,
            TEXT,
            false,
        );
        self.box_(
            518,
            151,
            129,
            30,
            9,
            if auto {
                0x283825
            } else if hover == 19 {
                0x353b3d
            } else {
                CARD
            },
        );
        self.label(
            "Auto level",
            522,
            151,
            79,
            30,
            14,
            true,
            if auto { MINT } else { DIM },
            true,
        );
        self.box_(606, 157, 33, 18, 9, if auto { MINT } else { EDGE });
        self.box_(
            if auto { 623 } else { 608 },
            159,
            14,
            14,
            7,
            if auto { BG } else { TEXT },
        );
        let gain = if auto {
            v.settings.target
        } else {
            v.settings.gain
        };
        let level = if gain == 0 {
            "0 dB".into()
        } else {
            format!("{gain:+} dB")
        };
        self.label(&level, 663, 151, 74, 30, 14, true, MINT, true);
        for (id, s) in [(3, "−"), (4, "+")] {
            let (x, y, w, h) = TARGETS[id];
            self.label(
                s,
                x,
                y - 2,
                w,
                h,
                22,
                true,
                if hover == id { MINT } else { TEXT },
                true,
            );
        }
        self.box_(432, 202, 261, 6, 3, EDGE);
        let extent = if auto {
            (gain + 24) * 261 / 12
        } else {
            (gain + 12) * 261 / 48
        };
        if extent > 0 {
            self.box_(432, 202, extent, 6, 3, MINT);
        }
        self.box_(
            423 + extent,
            196,
            18,
            18,
            9,
            if hover == 9 { MINT } else { TEXT },
        );
        for y in [230, 287, 344, 400] {
            if y != 230 {
                self.box_(393, y, 340, 1, 0, 0x272d32);
            }
        }
        for (id, y, title, sub) in [
            (
                2,
                259,
                "Voice model",
                match v.settings.noise {
                    3 => "DPDFNet2 HR  ·  48 kHz",
                    2 => "DeepFilterNet3",
                    1 => "RNNoise",
                    _ => "Unprocessed",
                },
            ),
            (
                18,
                316,
                "Voice tone",
                if v.settings.tone == 0 {
                    "No tone shaping"
                } else {
                    "EQ and de-esser"
                },
            ),
            (
                5,
                372,
                "Mic overlay",
                if v.settings.overlay {
                    "Always on top"
                } else {
                    "Hidden"
                },
            ),
            (
                1,
                429,
                if v.locked {
                    "Phone mute active"
                } else if v.muted {
                    "Unmute mic"
                } else {
                    "Mute mic"
                },
                if v.locked {
                    "Release on your phone"
                } else if v.live && !a.hot.borrow().active {
                    "Shortcut unavailable"
                } else {
                    "Tap right Alt to toggle"
                },
            ),
        ] {
            if hover == id || (id == 5 && hover == 21) {
                self.box_(378, y - 25, 364, 51, 13, 0x1b2227);
            }
            let col = if hover == id {
                MINT
            } else if id == 1 && (v.muted || v.locked) {
                RED
            } else {
                TEXT
            };
            if id == 2 {
                for (j, h) in [8, 17, 10, 22, 7].into_iter().enumerate() {
                    self.box_(395 + j as i32 * 5, y - h / 2, 2, h, 1, DIM);
                }
                self.line(&[(392, y + 10), (420, y - 10)], 4, BG);
                self.line(&[(392, y + 10), (420, y - 10)], 2, DIM);
            } else if id == 18 {
                for (i, offset) in [-6, 5, -2].into_iter().enumerate() {
                    let x = 398 + 8 * i as i32;
                    self.box_(x, y - 10, 2, 20, 1, DIM);
                    self.box_(
                        x - 2,
                        y + offset - 3,
                        6,
                        6,
                        3,
                        if v.settings.tone == 0 { DIM } else { MINT },
                    );
                }
            } else if id == 5 {
                self.box_(394, y - 9, 22, 17, 4, DIM);
                self.box_(396, y - 7, 18, 13, 3, BG);
                self.box_(403, y - 2, 16, 12, 3, BG);
                self.box_(405, y, 13, 10, 2, DIM);
            } else {
                self.mic(
                    406,
                    y,
                    if v.muted || v.locked { RED } else { DIM },
                    v.muted || v.locked,
                );
            }
            self.label(title, 435, y - 25, 244, 26, 16, true, col, false);
            self.label(
                sub,
                435,
                y + 1,
                if id == 5 { 122 } else { 232 },
                23,
                14,
                false,
                DIM,
                false,
            );
            if id == 2 || id == 18 {
                self.box_(
                    639,
                    y - 16,
                    95,
                    32,
                    9,
                    if hover == id { 0x41494f } else { EDGE },
                );
                self.label(
                    if id == 18 {
                        ["Off", "Natural", "Warm", "Clear"][v.settings.tone as usize]
                    } else {
                        match v.settings.noise {
                            3 => "Studio",
                            2 => "Strong",
                            1 => "Light",
                            _ => "Off",
                        }
                    },
                    641,
                    y - 16,
                    70,
                    32,
                    14,
                    true,
                    if (id == 2 && v.settings.noise == 0) || (id == 18 && v.settings.tone == 0) {
                        TEXT
                    } else {
                        MINT
                    },
                    true,
                );
                self.line(&[(715, y - 4), (719, y), (715, y + 4)], 2, DIM);
            } else if id == 5 {
                self.box_(
                    561,
                    y - 16,
                    109,
                    32,
                    10,
                    if hover == 21 { 0x3e5031 } else { 0x273125 },
                );
                self.label("Customize", 561, y - 16, 96, 32, 14, true, MINT, true);
                self.line(&[(653, y - 4), (657, y), (653, y + 4)], 2, MINT);
                self.switch(y, v.settings.overlay, hover == id);
            } else {
                self.box_(
                    675,
                    y - 15,
                    58,
                    30,
                    8,
                    if hover == 1 { 0x484e52 } else { EDGE },
                );
                self.box_(676, y - 14, 56, 28, 7, CARD);
                self.label("AltGr", 675, y - 15, 58, 30, 14, true, TEXT, true);
            }
        }
        self.box_(
            24,
            473,
            336,
            74,
            16,
            if hover == 12 { 0x28322b } else { CARD },
        );
        // Headphones and the currently selected endpoint.
        let accent = if v.monitor.is_some() { MINT } else { DIM };
        self.line(
            &[
                (44, 513),
                (44, 506),
                (47, 500),
                (52, 497),
                (58, 497),
                (63, 500),
                (66, 506),
                (66, 513),
            ],
            2,
            accent,
        );
        self.box_(43, 508, 7, 10, 3, accent);
        self.box_(60, 508, 7, 10, 3, accent);
        self.label("Listen to myself", 80, 483, 188, 26, 16, true, TEXT, false);
        let desc = if let Some(e) = &v.monitor {
            e.name.clone()
        } else if v.monitor_failed {
            "Output unavailable · choose again".into()
        } else {
            "Choose your headphones".into()
        };
        self.label(
            &desc,
            80,
            510,
            260,
            23,
            14,
            false,
            if v.monitor_failed { AMBER } else { DIM },
            false,
        );
        let state = if v.monitor.is_some() {
            format!("{}%", v.volume)
        } else {
            "Off".into()
        };
        self.label(&state, 268, 485, 53, 24, 14, true, accent, true);
        self.line(&[(327, 494), (331, 498), (335, 494)], 2, accent);
        self.label("Audio buffer", 393, 474, 180, 25, 16, true, TEXT, false);
        let annotation = if v.live && v.queued > 0 {
            format!("{} ms queued", v.queued)
        } else {
            match v.settings.buffer {
                1 => "Lower delay",
                2 => "For choppy audio",
                _ => "Adapts to delays",
            }
            .to_string()
        };
        self.label(&annotation, 531, 474, 202, 25, 14, false, DIM, true);
        self.box_(392, 506, 342, 38, 10, CARD);
        for (i, title) in ["Auto", "Fast", "Stable"].into_iter().enumerate() {
            let x = 395 + 112 * i as i32;
            let selected = v.settings.buffer == i as u8;
            if selected || hover == 13 + i {
                self.box_(x, 509, 112, 32, 8, if selected { 0x303f29 } else { EDGE });
            }
            self.label(
                title,
                x,
                509,
                112,
                32,
                14,
                true,
                if selected { MINT } else { DIM },
                true,
            );
        }
        self.box_(0, 563, W, 51, 0, 0x15181c);
        self.box_(0, 563, W, 1, 0, 0x272c31);
        self.box_(28, 585, 8, 8, 4, if v.cable { MINT } else { AMBER });
        self.label(
            if v.cable {
                "Windows mic    ·    CABLE Output"
            } else if v.cable_busy {
                "VB-CABLE unavailable     /     Close other audio apps"
            } else {
                "Meter only     /     Get VB-CABLE from vb-audio.com  ↗"
            },
            47,
            569,
            415,
            39,
            14,
            false,
            DIM,
            false,
        );
        self.label(
            if v.live {
                if v.protected {
                    "Protected   /   24 kHz"
                } else if v.lossless {
                    "Lossless   /   48 kHz"
                } else {
                    "Voice   /   48 kHz"
                }
            } else {
                "USB MIDI   ·   Local audio"
            },
            545,
            569,
            196,
            39,
            14,
            false,
            DIM,
            true,
        );
        if let Some(&(x, y, w, h)) = TARGETS.get(a.focus.get()) {
            DrawFocusRect(self.dc, &self.rect(x + 3, y + 3, w - 6, h - 6));
        }
    }
}
pub(crate) const APK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/QuietWire.apk"));

unsafe fn save_apk(h: HWND) {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    if APK.is_empty() {
        return;
    }
    let mut name = [0u16; 1024];
    for (dst, ch) in name.iter_mut().zip("QuietWire-1.5.apk".encode_utf16()) {
        *dst = ch;
    }
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: h,
        lpstrFilter: w!("Android application (*.apk)\0*.apk\0"),
        lpstrFile: name.as_mut_ptr(),
        nMaxFile: name.len() as u32,
        lpstrDefExt: w!("apk"),
        lpstrTitle: w!("Save the phone app for offline installation"),
        Flags: OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_OVERWRITEPROMPT
            | OFN_EXPLORER
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if GetSaveFileNameW(&mut dialog) == 0 {
        return;
    }
    let Some(end) = name.iter().position(|v| *v == 0) else {
        return;
    };
    let path = PathBuf::from(OsString::from_wide(&name[..end]));
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("apk"))
        || std::fs::write(&path, APK).is_err()
    {
        MessageBoxW(
            h,
            w!("Choose a writable folder and a file name ending in .apk."),
            w!("Could not save phone app"),
            MB_OK | MB_ICONWARNING,
        );
    } else {
        MessageBoxW(h,w!("Copy the APK to your phone using USB File transfer. Open the file on the phone to install it, then switch USB to MIDI."),w!("Phone app saved"),MB_OK);
    }
}

unsafe fn menu_item(menu: HMENU, id: usize, label: &str, selected: bool) {
    let label: Vec<_> = label.replace('&', "&&").encode_utf16().chain([0]).collect();
    AppendMenuW(
        menu,
        if id == 0 {
            MF_GRAYED
        } else if selected {
            MF_CHECKED
        } else {
            MF_STRING
        },
        id,
        label.as_ptr(),
    );
}

impl App {
    unsafe fn profile(&self, window: HWND, model: bool) {
        let snapshot = self.last.borrow().settings.clone();
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let current = if model { snapshot.noise } else { snapshot.tone };
        let items = if model {
            [
                "Off    ·    No noise suppression",
                "Light    ·    RNNoise",
                "Strong    ·    DeepFilterNet3",
                "Studio    ·    DPDFNet2 HR",
            ]
        } else {
            [
                "Off    ·    No tone shaping",
                "Natural    ·    Gentle presence",
                "Warm    ·    Fuller low mids",
                "Clear    ·    More articulation",
            ]
        };
        menu_item(
            menu,
            0,
            if model {
                "Clean speech before boosting"
            } else {
                "Voice EQ and sibilance control"
            },
            false,
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        for (i, name) in items.iter().enumerate() {
            let item = match (model, i) {
                (true, 2) if !crate::strong::installed() => "Strong    ·    Get DeepFilterNet3…",
                _ => name,
            };
            menu_item(menu, i + 1, item, current == i as u8);
        }
        let mut pt = POINT {
            x: scale(420, self.dpi),
            y: scale(if model { 283 } else { 342 }, self.dpi),
        };
        ClientToScreen(window, &mut pt);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            window,
            null(),
        ) as usize;
        DestroyMenu(menu);
        if !(1..=4).contains(&id) {
            return;
        }
        let value = (id - 1) as u8;
        if model && value == 2 && !crate::strong::installed() {
            if self.job.borrow().is_none() && self.notice(window,"Download the optional DeepFilterNet3 plugin from its GitHub release (51 MB)? QuietWire verifies its pinned SHA-256 before saving it in your local QuietWire folder.",true){
                self.start_job(window,Request::Plugin);
            }
            return;
        }
        let mut link = self.shared.lock().unwrap();
        let s = &mut link.view.settings;
        if model {
            s.noise = value;
        } else {
            s.tone = value;
        }
        s.save();
    }
    unsafe fn listen(&self, window: HWND) {
        let snapshot = self.last.borrow().clone();
        let endpoints = crate::audio::monitor_choices().unwrap_or_default();
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        menu_item(menu, 0, "Use headphones to prevent feedback", false);
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        menu_item(menu, 1, "Off", snapshot.monitor.is_none());
        if endpoints.is_empty() {
            menu_item(menu, 0, "No other playback devices found", false);
        }
        for (i, e) in endpoints.iter().enumerate() {
            menu_item(menu, 200 + i, &e.name, snapshot.monitor.as_ref() == Some(e));
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        menu_item(menu, 0, "Listening volume", false);
        for volume in [10u8, 25, 50, 75, 100] {
            menu_item(
                menu,
                volume as usize + 2,
                &format!("{volume}%"),
                snapshot.volume == volume,
            );
        }
        let mut pt = POINT {
            x: scale(30, self.dpi),
            y: scale(538, self.dpi),
        };
        ClientToScreen(window, &mut pt);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            0,
            window,
            null(),
        ) as usize;
        DestroyMenu(menu);
        let mut link = self.shared.lock().unwrap();
        let v = &mut link.view;
        match id {
            1 => {
                v.monitor = None;
                v.monitor_failed = false;
            }
            12 | 27 | 52 | 77 | 102 => v.volume = (id - 2) as u8,
            200.. => {
                v.monitor = endpoints.get(id - 200).cloned();
                v.monitor_failed = false;
            }
            _ => {}
        }
    }

    unsafe fn details(&self, window: HWND) {
        let v = self.last.borrow().clone();
        let status = if v.live || !v.code.is_empty() {
            format!("Current session     {}", v.status())
        } else {
            format!(
                "Last session end     {}",
                if v.last_end.is_empty() {
                    "None"
                } else {
                    v.last_end
                }
            )
        };
        let advice = if v.rejected.authentication > 0 || v.rejected.malformed > 0 {
            "Unverified packets were discarded. If this keeps happening, try a direct USB port and another data cable."
        } else if v.dropped > v.recovered {
            "For USB gaps, choose Protected on the phone before pairing."
        } else if v.rejected.stale > 0 {
            "Old or duplicate packets were discarded. They do not play twice."
        } else {
            "If audio cuts out only in your calling app, check its voice activation and noise settings."
        };
        let stats=format!(
            "{status}\n\nUSB packets missed     {}\nAudio blocks recovered     {}\nDuplicate or late packets     {}\nMalformed packets     {}\nFailed authentication checks     {}\n\nModel restarts     {}\nCable playback resets     {}\nAudio queued on cable     {} ms\n\n{advice}\n\nFor playback resets, try Stable. Auto adjusts the buffer after interruptions.",
            v.dropped,v.recovered,v.rejected.stale,v.rejected.malformed,v.rejected.authentication,v.restarts,v.glitches,v.queued
        );
        let wide: Vec<_> = stats.encode_utf16().chain([0]).collect();
        MessageBoxW(
            window,
            wide.as_ptr(),
            w!("Audio diagnostics   ·   Current or last session"),
            MB_OK,
        );
    }

    unsafe fn notice(&self, window: HWND, message: &str, question: bool) -> bool {
        let text: Vec<_> = message.encode_utf16().chain([0]).collect();
        let style = if question {
            MB_YESNO | MB_DEFBUTTON2
        } else {
            MB_OK
        };
        MessageBoxW(window, text.as_ptr(), w!("QuietWire updates"), style) == IDYES
    }
    unsafe fn start_job(&self, window: HWND, request: Request) {
        if self.job.borrow().is_some() {
            return;
        }
        self.job.replace(Some(Job::start(request)));
        InvalidateRect(window, null(), 0);
    }
    unsafe fn poll_job(&self, window: HWND) {
        if let Some((file, start, muted)) = {
            let mut state = self.installing.borrow_mut();
            state.take()
        } {
            if self.shared.lock().unwrap().view.busy {
                if start.elapsed().as_secs() < 15 {
                    self.installing.replace(Some((file, start, muted)));
                } else {
                    self.notice(window,"Windows is still releasing the microphone. The update was not installed. Try again once disconnected.",false);
                }
                return;
            }
            match file.install(muted) {
                Ok(()) => {
                    DestroyWindow(window);
                }
                Err(e) => {
                    self.notice(window, e, false);
                }
            }
            return;
        }
        let Some(result) = ({
            let job = self.job.borrow();
            let Some(job) = job.as_ref() else { return };
            let pct = job.percent();
            if pct != self.progress.replace(pct) {
                InvalidateRect(window, null(), 0);
            }
            job.poll()
        }) else {
            return;
        };
        self.job.replace(None);
        self.progress.set(0);
        InvalidateRect(window, null(), 0);
        match result {
            Err(message)=>{self.notice(window,message,false);}
            Ok(Outcome::Current)=>{self.notice(window,concat!("QuietWire ",env!("CARGO_PKG_VERSION")," is up to date.\n\nTo check the phone app, open QuietWire on Android and tap Check GitHub for updates."),false);}
            Ok(Outcome::Available(r))=>{
                let transfer=r.transfer_size();
                let info=if transfer<r.size {
                    format!("Download {:.1} MB of changes from GitHub and reuse {:.1} MB already on this PC.",transfer as f64/1e6,(r.size-transfer) as f64/1e6)
                }else{format!("Download the full {:.1} MB Windows app from GitHub.",r.size as f64/1e6)};
                if self.notice(window,&format!("Update to QuietWire {} and restart?\n\n{info}\n\nAfter verification, QuietWire will end any active mic session and restart automatically. You’ll need to pair again.",r.version),true){
                    self.start_job(window,Request::Download(r));
                }
            }
            Ok(Outcome::RetryFull(r))=>{
                if self.notice(window,&format!("Could not retrieve or verify the changed parts. Nothing was installed.\n\nDownload the full {:.1} MB update instead? After verification, QuietWire will disconnect and restart automatically.",r.size as f64/1e6),true){
                    self.start_job(window,Request::Download(r));
                }
            }
            Ok(Outcome::Ready(file))=>{
                let mut link=self.shared.lock().unwrap();
                let muted=link.view.muted || link.view.locked;
                link.disconnect();
                self.installing.replace(Some((file,std::time::Instant::now(),muted)));
            }
            Ok(Outcome::PluginInstalled)=>{
                self.notice(window,"DeepFilterNet3 was verified and installed. Choose Voice model → Strong to use it.",false);
            }
        }
    }
    fn hit(&self, l: LPARAM) -> usize {
        let px = (l as i16 as i32) * 96 / self.dpi;
        let py = ((l >> 16) as i16 as i32) * 96 / self.dpi;
        if self.editor.open() {
            if py < 64 && px >= 650 {
                return if px < 703 { 7 } else { 8 };
            }
            return self.editor.hit(px, py);
        }
        let showing_qr = self.showing_setup();
        let v = self.last.borrow();
        TARGETS
            .iter()
            .enumerate()
            .find(|&(id, &(x, y, w, h))| {
                let visible = match id {
                    0 | 10 => !showing_qr,
                    11 => !v.cable && !v.cable_busy,
                    16 => showing_qr && !APK.is_empty(),
                    _ => true,
                };
                visible && px >= x && px < x + w && py >= y && py < y + h
            })
            .map_or(NONE, |(id, _)| id)
    }
    fn showing_setup(&self) -> bool {
        let v = self.last.borrow();
        v.busy && !v.live && v.code.is_empty()
    }
    unsafe fn act(&self, id: usize, window: HWND) {
        if self.installing.borrow().is_some() && !matches!(id, 7 | 8) {
            return;
        }
        if id == 21 || (self.editor.open() && !matches!(id, 7 | 8 | 1)) {
            self.edit_action(window, id);
            return;
        }
        if id == 20 {
            if self.job.borrow().is_none() && self.notice(window,concat!("QuietWire ",env!("CARGO_PKG_VERSION")," for Windows\n\nCheck GitHub for updates now? This only sends a download request. No audio or settings are uploaded.\n\nOn Android, use Check GitHub for updates in the phone app."),true) {
                self.start_job(window,Request::Check);
            }
            return;
        }
        if id == 2 || id == 18 {
            self.profile(window, id == 2);
            self.update(window);
            return;
        }
        if id == 12 {
            self.listen(window);
            self.update(window);
            return;
        }
        if id == 16 {
            if self.showing_setup() {
                save_apk(window);
            }
            return;
        }
        if id == 17 {
            self.details(window);
            return;
        }
        if id == 11 {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                window,
                w!("open"),
                w!("https://vb-audio.com/Cable/"),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            return;
        }
        if id == 7 {
            ShowWindow(window, SW_MINIMIZE);
            return;
        }
        if id == 8 {
            PostMessageW(window, WM_CLOSE, 0, 0);
            return;
        }
        let id = if id == 10 { 1 } else { id };
        if id == 0 {
            Link::toggle(&self.shared);
        } else if id == 6 {
            MessageBoxW(window,w!("1. Scan the QR code to install or update QuietWire. For offline setup, click Save APK and copy it to the phone in File transfer mode.\n\n2. Open QuietWire on Android. Tap Choose MIDI & pair or tap the USB notification and select MIDI. Return to QuietWire. Leave USB debugging off.\n\n3. Tap Pair with PC if prompted. Allow microphone access. Confirm only if the codes match.\n\n4. Use CABLE Output in your calling app. To hear yourself, select your headphones under Listen to myself. Start at low volume.\n\nFor a louder voice, turn on Auto level. Start at −16 dB and move right to raise the speech target. Peak guard limits loud sounds. Use headphones at low volume.\n\nChoppy audio? Select Stable. For missing USB frames, try Protected on Android before pairing. Click Audio diagnostics for details."),w!("QuietWire  ·  Setup"),MB_OK);
        } else {
            let mut link = self.shared.lock().unwrap();
            let v = &mut link.view;
            match id {
                1 => {
                    if v.locked {
                        return;
                    }
                    v.muted = !v.muted;
                    v.peak = 0;
                }
                3 | 4 => {
                    let step = if id == 3 { -1 } else { 1 };
                    if v.settings.auto {
                        v.settings.target = (v.settings.target + step).clamp(-24, -12);
                    } else {
                        v.settings.gain = (v.settings.gain + 3 * step).clamp(-12, 36);
                    }
                }
                19 => v.settings.auto = !v.settings.auto,
                5 => v.settings.overlay = !v.settings.overlay,
                13..=15 => v.settings.buffer = (id - 13) as u8,
                _ => return,
            }
            if id != 1 {
                v.settings.save();
            }
        }
        self.update(window);
    }
    unsafe fn slider(&self, h: HWND, l: LPARAM, save: bool) {
        let x = (l as i16 as i32) * 96 / self.dpi;
        let mut link = self.shared.lock().unwrap();
        let s = &mut link.view.settings;
        let x = (x - 432).clamp(0, 261);
        if s.auto {
            s.target = (x * 12 + 130) / 261 - 24;
        } else {
            s.gain = (x * 48 + 130) / 261 - 12;
        }
        if save {
            link.view.settings.save();
        }
        drop(link);
        self.update(h);
    }
    unsafe fn update(&self, window: HWND) {
        let v = self.shared.lock().unwrap().view.clone();
        let mut last = self.last.borrow_mut();
        if *last == v {
            return;
        }
        self.hot.borrow_mut().register(window, v.live);
        let mut history = self.history.get();
        if v.live && !v.muted {
            history.rotate_left(1);
            history[47] = v.peak;
        } else {
            history.fill(0);
        }
        self.history.set(history);
        let show = v.settings.overlay;
        let changed = show != last.settings.overlay;
        let overlay_changed = changed || v.status() != last.status() || v.muted != last.muted;
        *last = v;
        drop(last);
        if overlay_changed {
            self.place_overlay(false);
        }
        InvalidateRect(window, null(), 0);
    }
    unsafe fn paint(&self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let mem = CreateCompatibleDC(screen);
        let (width, height, dpi) = if hwnd == self.overlay {
            self.editor.surface()
        } else {
            (r.right * 2, r.bottom * 2, self.dpi * 2)
        };
        let bmp = CreateCompatibleBitmap(screen, width, height);
        let prev = SelectObject(mem, bmp);
        let canvas = Canvas { dc: mem, dpi };
        let view = self.last.borrow();
        if hwnd == self.overlay {
            canvas.floating(&view, &self.editor)
        } else if self.editor.open() {
            canvas.editor_page(self);
        } else {
            canvas.panel(self, &view)
        }
        SetStretchBltMode(screen, HALFTONE);
        SetBrushOrgEx(screen, 0, 0, null_mut());
        StretchBlt(
            screen, 0, 0, r.right, r.bottom, mem, 0, 0, width, height, SRCCOPY,
        );
        SelectObject(mem, prev);
        DeleteObject(bmp);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn events(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_CTLCOLOREDIT {
        let dc = w as HDC;
        SetBkColor(dc, rgb(0x202427));
        SetTextColor(dc, rgb(TEXT));
        SetDCBrushColor(dc, rgb(0x202427));
        return GetStockObject(DC_BRUSH) as LRESULT;
    }
    let handled = APP.with(|cell| {
        let Some(a) = cell.get() else { return false };
        if msg == WM_PAINT {
            a.paint(h);
            return true;
        }
        if h == a.overlay {
            if msg == WM_CLOSE {
                return true;
            }
            return false;
        }
        match msg {
            WM_COMMAND
                if (200..=201).contains(&(w & 0xffff)) && (w >> 16) == EN_CHANGE as usize =>
            {
                if a.editor.open() {
                    a.editor.text_changed((w & 0xffff) - 200);
                    a.place_overlay(true);
                    InvalidateRect(h, null(), 0);
                }
            }
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                a.editor.rescan();
                a.place_overlay(true);
                InvalidateRect(h, null(), 0);
            }
            WM_APP => {
                let waiting = a.shared.lock().unwrap().view.busy;
                if !waiting && a.installing.borrow().is_none() {
                    Link::toggle(&a.shared);
                }
            }
            WM_TIMER => {
                a.update(h);
                a.poll_job(h);
            }
            WM_INPUT => {
                let toggle = a.hot.borrow_mut().input(l as _);
                if toggle {
                    a.act(1, h);
                }
                return false;
            }
            WM_LBUTTONDOWN => {
                SetFocus(h);
                a.focus.set(NONE);
                let id = a.hit(l);
                if id == NONE && (l >> 16) * 96 / (a.dpi as isize) < 70 {
                    SendMessageW(h, WM_NCLBUTTONDOWN, HTCAPTION as usize, 0);
                    return true;
                }
                a.pressed.set(id);
                if Editor::drag(id) {
                    a.focus.set(id);
                    a.edit_drag(h, id, l);
                } else if id == 9 {
                    a.slider(h, l, false);
                }
                SetCapture(h);
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                let id = a.hit(l);
                let was = a.pressed.replace(NONE);
                if Editor::drag(was) {
                    a.edit_drag(h, was, l);
                } else if was == 9 {
                    a.slider(h, l, true);
                } else if was == id && id != NONE {
                    a.act(id, h);
                }
            }
            WM_MOUSEMOVE => {
                if Editor::drag(a.pressed.get()) && w & 1 != 0 {
                    a.edit_drag(h, a.pressed.get(), l);
                } else if a.pressed.get() == 9 && w & 1 != 0 {
                    a.slider(h, l, false);
                }
                let id = a.hit(l);
                if a.hover.replace(id) != id {
                    InvalidateRect(h, null(), 0);
                }
                SetCursor(LoadCursorW(
                    null_mut(),
                    if id == NONE { IDC_ARROW } else { IDC_HAND },
                ));
                let mut e = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut e);
            }
            0x02A3 => {
                a.hover.set(NONE);
                InvalidateRect(h, null(), 0);
            }
            WM_KEYDOWN if a.editor.open() => a.edit_key(h, w as u16),
            WM_KEYDOWN if l & (1 << 30) == 0 => match w as u16 {
                VK_TAB => {
                    let mut order = vec![
                        17,
                        20,
                        6,
                        7,
                        8,
                        if a.showing_setup() { 16 } else { 0 },
                        19,
                        3,
                        4,
                        2,
                        18,
                        21,
                        5,
                        1,
                        12,
                        13,
                        14,
                        15,
                    ];
                    if a.showing_setup() && APK.is_empty() {
                        order.retain(|v| *v != 16);
                    }
                    if !a.last.borrow().cable && !a.last.borrow().cable_busy {
                        order.push(11);
                    }
                    if GetKeyState(VK_SHIFT.into()) < 0 {
                        order.reverse();
                    }
                    let next = order
                        .iter()
                        .position(|v| *v == a.focus.get())
                        .map_or(0, |i| (i + 1) % order.len());
                    a.focus.set(order[next]);
                    InvalidateRect(h, null(), 0);
                }
                VK_RETURN | VK_SPACE => a.act(
                    if a.focus.get() == NONE {
                        if a.showing_setup() {
                            6
                        } else {
                            0
                        }
                    } else {
                        a.focus.get()
                    },
                    h,
                ),
                VK_ESCAPE => {
                    if a.last.borrow().busy {
                        a.act(0, h);
                    }
                }
                _ => return false,
            },
            WM_DESTROY => {
                a.hot.borrow_mut().register(h, false);
                a.shared.lock().unwrap().disconnect();
                a.editor.destroy();
                DestroyWindow(a.overlay);
                PostQuitMessage(0);
            }
            _ => return false,
        }
        true
    });
    if handled {
        0
    } else {
        DefWindowProcW(h, msg, w, l)
    }
}

pub unsafe fn run() {
    let _com = crate::audio::Com::init().ok();
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
    let dpi = GetDpiForSystem() as i32;
    let px = |n| scale(n, dpi);
    let instance = GetModuleHandleW(null());
    let class = w!("QuietWireUsbMidi");
    let title = w!("QuietWire");
    let restart = std::env::args_os().nth(1);
    let muted = restart.as_ref().is_some_and(|s| s == "--updated-muted");
    if muted || restart.as_ref().is_some_and(|s| s == "--updated") {
        if let Some(pid) = std::env::args_os()
            .nth(2)
            .and_then(|v| v.to_str()?.parse().ok())
        {
            crate::updates::wait_for_exit(pid);
        }
        // Older versions pass no parent PID. Wait for their window to disappear.
        for _ in 0..200 {
            if FindWindowW(class, title).is_null() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    let previous = FindWindowW(class, title);
    if !previous.is_null() {
        ShowWindow(previous, SW_RESTORE);
        SetForegroundWindow(previous);
        PostMessageW(previous, WM_APP, 0, 0);
        return;
    }
    let wc = WNDCLASSW {
        lpfnWndProc: Some(events),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: LoadIconW(instance, 1 as _),
        lpszClassName: class,
        ..Default::default()
    };
    RegisterClassW(&wc);
    let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: px(W),
        bottom: px(H),
    };
    AdjustWindowRectExForDpi(&mut bounds, style, 0, 0, dpi as u32);
    let mut desk = RECT::default();
    SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut desk).cast(), 0);
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    let h = CreateWindowExW(
        0,
        class,
        title,
        style,
        (desk.right + desk.left - width) / 2,
        ((desk.bottom + desk.top - height) / 2).max(0),
        width,
        height,
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    if h.is_null() {
        return;
    }
    SetWindowRgn(
        h,
        CreateRoundRectRgn(0, 0, width + 1, height + 1, px(28), px(28)),
        1,
    );
    let dark = 1i32;
    DwmSetWindowAttribute(h, 20, (&raw const dark).cast(), 4);
    let overlay = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class,
        w!("QuietWire Status"),
        WS_POPUP,
        desk.right - px(106),
        desk.top + px(46),
        px(88),
        px(30),
        null_mut(),
        null_mut(),
        instance,
        null(),
    );
    let editor = Editor::new(h, dpi);
    let shared = Link::create();
    shared.lock().unwrap().view.muted = muted;
    Link::toggle(&shared);
    let v = shared.lock().unwrap().view.clone();
    APP.with(|app| {
        let _ = app.set(App {
            shared,
            editor,
            overlay,
            dpi,
            hover: Cell::new(NONE),
            pressed: Cell::new(NONE),
            focus: Cell::new(NONE),
            hot: RefCell::default(),
            history: Cell::new([0; 48]),
            last: RefCell::new(v),
            job: RefCell::default(),
            installing: RefCell::default(),
            progress: Cell::new(0),
        });
    });
    SetTimer(h, 1, 40, None);
    ShowWindow(h, SW_SHOW);
    APP.with(|a| a.get().unwrap().place_overlay(true));
    let mut msg = MSG::default();
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.hwnd != h
            && IsChild(h, msg.hwnd) != 0
            && msg.message == WM_KEYDOWN
            && matches!(msg.wParam as u16, VK_TAB | VK_ESCAPE | VK_RETURN)
        {
            SendMessageW(h, WM_KEYDOWN, msg.wParam, msg.lParam);
            continue;
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
}
