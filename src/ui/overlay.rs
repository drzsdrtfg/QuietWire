//! Local overlay appearance and visibility. Independent from stream and mute controls.
use super::*;
use std::path::PathBuf;
use windows_sys::Win32::UI::Controls::{Dialogs::*, EM_SETLIMITTEXT, EM_SETSEL};

const EDIT: usize = 30;
const FIELDS: [(i32, i32, i32, i32); 21] = [
    (383, 111, 88, 36),
    (471, 111, 88, 36),
    (559, 111, 88, 36),
    (647, 111, 88, 36),
    (383, 192, 117, 36),
    (500, 192, 117, 36),
    (617, 192, 118, 36),
    (382, 271, 354, 35),
    (382, 336, 354, 35),
    (383, 411, 168, 41),
    (567, 411, 168, 41),
    (383, 489, 168, 38),
    (567, 489, 168, 38),
    (34, 328, 312, 159),
    (211, 276, 135, 34),
    (28, 556, 142, 40),
    (486, 556, 105, 40),
    (600, 556, 136, 40),
    (28, 15, 96, 39),
    (543, 14, 95, 40),
    (382, 489, 354, 36),
];
const GLYPH: usize = 50;
const SIZE: usize = 37;
const ALPHA: usize = 38;
const MAP: usize = 43;
const SAVE: usize = 47;
const CANCEL: usize = 46;
#[derive(Clone, Debug, Eq, PartialEq)]
struct Style {
    mode: usize,
    visibility: usize,
    size: i32,
    glyph: i32,
    opacity: i32,
    x: i32,
    y: i32,
    monitor: usize,
    colors: [u32; 2],
    labels: [String; 2],
}
impl Default for Style {
    fn default() -> Self {
        Self {
            mode: 0,
            visibility: 0,
            size: 100,
            glyph: 100,
            opacity: 94,
            x: 1000,
            y: 30,
            monitor: 0,
            colors: [MINT, RED],
            labels: ["Live".into(), "Muted".into()],
        }
    }
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        })
        .take(12)
        .collect()
}
fn path() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("QuietWire");
    Some(dir.join("overlay.txt"))
}
impl Style {
    fn parse(data: &str) -> Self {
        let mut lines = data.lines();
        let Some(row) = lines.next() else {
            return Self::default();
        };
        let Ok(numbers) = row
            .split_whitespace()
            .map(str::parse::<i32>)
            .collect::<Result<Vec<_>, _>>()
        else {
            return Self::default();
        };
        let [mode, vis, size, alpha, x, y, screen, live, mute] = numbers[..] else {
            return Self::default();
        };
        let mut labels = Self::default().labels;
        for value in &mut labels {
            let s = clean(lines.next().unwrap_or("").trim());
            if !s.is_empty() {
                *value = s
            }
        }
        Self {
            mode: mode.clamp(0, 3) as usize,
            visibility: vis.clamp(0, 2) as usize,
            size: size.clamp(75, 175),
            glyph: lines
                .next()
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(100)
                .clamp(50, 125),
            opacity: alpha.clamp(30, 100),
            x: x.clamp(0, 1000),
            y: y.clamp(0, 1000),
            monitor: screen.clamp(0, 63) as usize,
            colors: [live as u32 & 0xffffff, mute as u32 & 0xffffff],
            labels,
        }
    }
    fn serialize(&self) -> String {
        format!(
            "{} {} {} {} {} {} {} {} {}\n{}\n{}\n{}",
            self.mode,
            self.visibility,
            self.size,
            self.opacity,
            self.x,
            self.y,
            self.monitor,
            self.colors[0],
            self.colors[1],
            self.labels[0].trim(),
            self.labels[1].trim(),
            self.glyph
        )
    }
    fn visible(&self, enabled: bool, live: bool, muted: bool) -> bool {
        enabled
            && match self.visibility {
                1 => live,
                2 => live && muted,
                _ => true,
            }
    }
    fn symbol(&self) -> bool {
        matches!(self.mode, 1 | 2)
    }
    fn dpi(&self, dpi: i32) -> i32 {
        (dpi * self.size + 50) / 100
    }
    fn width(&self) -> i32 {
        let longest = self
            .labels
            .iter()
            .map(|s| {
                s.chars()
                    .map(|c| if c.is_ascii() { 9 } else { 14 })
                    .sum::<i32>()
            })
            .max()
            .unwrap_or(0);
        match self.mode {
            1 => 32,
            2 => 20,
            _ => longest.max(48) + if self.mode == 0 { 44 } else { 25 },
        }
    }
    fn height(&self) -> i32 {
        if self.mode == 2 {
            20
        } else {
            32
        }
    }
    fn bounds(&self, area: RECT, dpi: i32) -> (i32, i32, i32, i32) {
        let w = scale(self.width(), self.dpi(dpi));
        let h = scale(self.height(), self.dpi(dpi));
        let pad = scale(12, dpi);
        let at = |start: i32, end: i32, size: i32, factor: i32| {
            let margin = pad.min((end - start - size).max(0) / 2);
            start + margin + ((end - start - size - 2 * margin).max(0) * factor + 500) / 1000
        };
        (
            at(area.left, area.right, w, self.x),
            at(area.top, area.bottom, h, self.y),
            w,
            h,
        )
    }
}
unsafe extern "system" fn add_screen(m: HMONITOR, _dc: HDC, _rect: *mut RECT, data: LPARAM) -> i32 {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(m, &mut info) != 0 {
        let displays = &mut *(data as *mut Vec<RECT>);
        if info.dwFlags & 1 != 0 {
            displays.insert(0, info.rcWork)
        } else {
            displays.push(info.rcWork)
        }
    }
    1
}
unsafe fn screens() -> Vec<RECT> {
    let mut displays = Vec::<RECT>::new();
    EnumDisplayMonitors(
        null_mut(),
        null(),
        Some(add_screen),
        (&raw mut displays) as LPARAM,
    );
    if displays.is_empty() {
        let mut area = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut area).cast(), 0);
        displays.push(area)
    }
    displays
}
pub(super) struct Editor {
    style: RefCell<Style>,
    before: RefCell<Option<Style>>,
    enabled: Cell<bool>,
    inputs: [HWND; 2],
    font: HFONT,
    displays: RefCell<Vec<RECT>>,
}
impl Editor {
    pub(super) unsafe fn new(window: HWND, dpi: i32) -> Self {
        let style = path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|s| Style::parse(&s))
            .unwrap_or_default();
        let font = CreateFontW(
            -scale(15, dpi),
            0,
            0,
            0,
            500,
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
        let inputs = [0, 1].map(|i| {
            let (x, y, w, _) = FIELDS[11 + i];
            let h = CreateWindowExW(
                0,
                w!("EDIT"),
                null(),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                scale(x + 11, dpi),
                scale(y + 9, dpi),
                scale(w - 22, dpi),
                scale(23, dpi),
                window,
                (200 + i) as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            SendMessageW(h, WM_SETFONT, font as usize, 0);
            SendMessageW(h, EM_SETLIMITTEXT, 12, 0);
            h
        });
        Self {
            style: RefCell::new(style),
            before: RefCell::default(),
            enabled: Cell::new(false),
            inputs,
            font,
            displays: RefCell::new(screens()),
        }
    }
    pub(super) fn open(&self) -> bool {
        self.before.borrow().is_some()
    }
    // Draw the whole badge at a fixed high resolution and resize the finished
    // image to the actual overlay client rectangle, including the mic strokes.
    pub(super) fn surface(&self) -> (i32, i32, i32) {
        let s = self.style.borrow();
        (s.width() * 4, s.height() * 4, 96 * 4)
    }
    pub(super) fn hit(&self, x: i32, y: i32) -> usize {
        if self.style.borrow().symbol() {
            let (a, b, w, h) = FIELDS[GLYPH - EDIT];
            if x >= a && x < a + w && y >= b && y < b + h {
                return GLYPH;
            }
        }
        FIELDS[..GLYPH - EDIT]
            .iter()
            .position(|&(a, b, w, h)| x >= a && x < a + w && y >= b && y < b + h)
            .map_or(NONE, |i| EDIT + i)
    }
    pub(super) fn drag(id: usize) -> bool {
        matches!(id, SIZE | ALPHA | MAP | GLYPH)
    }
    unsafe fn fields(&self, show: bool) {
        let show = show && !self.style.borrow().symbol();
        let labels = self.style.borrow().labels.clone();
        for (i, h) in self.inputs.iter().enumerate() {
            if show {
                let text = labels[i].encode_utf16().chain([0]).collect::<Vec<_>>();
                SetWindowTextW(*h, text.as_ptr());
            }
            ShowWindow(*h, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
    pub(super) unsafe fn text_changed(&self, id: usize) {
        let mut buf = [0u16; 30];
        let len = GetWindowTextW(self.inputs[id], buf.as_mut_ptr(), buf.len() as i32);
        self.style.borrow_mut().labels[id] = clean(&String::from_utf16_lossy(&buf[..len as usize]));
    }
    pub(super) unsafe fn destroy(&self) {
        for h in self.inputs {
            DestroyWindow(h);
        }
        DeleteObject(self.font);
    }
    pub(super) unsafe fn rescan(&self) {
        self.displays.replace(screens());
    }
}
fn contrast(c: u32) -> u32 {
    let l = |shift: u32| {
        let v = ((c >> shift) & 255) as f32 / 255.;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    if l(16) * 0.2126 + l(8) * 0.7152 + l(0) * 0.0722 < 0.18 {
        0xf3f5f6
    } else {
        BG
    }
}
fn blend(a: u32, b: u32, n: u32) -> u32 {
    let ch = |s: u32| ((((a >> s) & 255) * (100 - n) + ((b >> s) & 255) * n) / 100) << s;
    ch(0) | ch(8) | ch(16)
}
impl App {
    pub(super) unsafe fn place_overlay(&self, resize: bool) {
        let e = &self.editor;
        let s = e.style.borrow().clone();
        if resize {
            let area = {
                let screens = e.displays.borrow();
                *screens.get(s.monitor).unwrap_or(&screens[0])
            };
            let (x, y, w, h) = s.bounds(area, self.dpi);
            SetWindowPos(
                self.overlay,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_NOCOPYBITS,
            );
            SetWindowRgn(
                self.overlay,
                CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h),
                1,
            );
            SetLayeredWindowAttributes(
                self.overlay,
                0,
                ((s.opacity * 255 + 50) / 100) as u8,
                LWA_ALPHA,
            );
        }
        let show = {
            let v = self.last.borrow();
            s.visible(
                if e.open() {
                    e.enabled.get()
                } else {
                    v.settings.overlay
                },
                v.live,
                v.muted || v.locked,
            )
        };
        if show != (IsWindowVisible(self.overlay) != 0) {
            ShowWindow(self.overlay, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if show {
            InvalidateRect(self.overlay, null(), 0);
            if resize {
                UpdateWindow(self.overlay);
            }
        }
    }
    pub(super) unsafe fn edit_drag(&self, h: HWND, id: usize, l: LPARAM) {
        let x = (l as i16 as i32) * 96 / self.dpi;
        let y = ((l >> 16) as i16 as i32) * 96 / self.dpi;
        let mut s = self.editor.style.borrow_mut();
        let delta = (x - 391).clamp(0, 335);
        let snap = |v: i32| {
            if (v - 500).abs() < 32 {
                500
            } else {
                v.clamp(0, 1000)
            }
        };
        match id {
            SIZE => s.size = 75 + 5 * ((delta * 20 + 167) / 335),
            GLYPH => s.glyph = 50 + 5 * ((delta * 15 + 167) / 335),
            ALPHA => s.opacity = 30 + 5 * ((delta * 14 + 167) / 335),
            MAP => {
                s.x = snap((x - 53) * 1000 / 274);
                s.y = snap((y - 345) * 1000 / 125);
            }
            _ => return,
        }
        drop(s);
        self.place_overlay(true);
        InvalidateRect(h, null(), 0);
    }
    pub(super) unsafe fn edit_action(&self, h: HWND, id: usize) {
        let e = &self.editor;
        if id == 21 && !e.open() {
            e.before.replace(Some(e.style.borrow().clone()));
            e.enabled.set(self.last.borrow().settings.overlay);
            e.rescan();
            e.fields(true);
        } else if e.open() {
            match id {
                30..=33 => {
                    e.style.borrow_mut().mode = id - 30;
                    e.fields(true);
                }
                34..=36 => e.style.borrow_mut().visibility = id - 34,
                39 | 40 => {
                    let index = id - 39;
                    let original = e.style.borrow().colors[index];
                    let mut palette = [
                        rgb(MINT),
                        rgb(RED),
                        rgb(0x5de6ca),
                        rgb(0x8dbdff),
                        rgb(0xd0a6ff),
                        rgb(AMBER),
                        rgb(TEXT),
                        rgb(0xff6ba5),
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                    ];
                    let mut dialog = CHOOSECOLORW {
                        lStructSize: size_of::<CHOOSECOLORW>() as u32,
                        hwndOwner: h,
                        rgbResult: rgb(original),
                        lpCustColors: palette.as_mut_ptr(),
                        Flags: CC_FULLOPEN | CC_RGBINIT,
                        ..Default::default()
                    };
                    if ChooseColorW(&mut dialog) != 0 {
                        e.style.borrow_mut().colors[index] = rgb(dialog.rgbResult)
                    }
                }
                41 | 42 => {
                    let input = e.inputs[id - 41];
                    SetFocus(input);
                    SendMessageW(input, EM_SETSEL, 0, -1);
                    return;
                }
                44 => {
                    let mut s = e.style.borrow_mut();
                    s.monitor = (s.monitor + 1) % e.displays.borrow().len();
                }
                45 => {
                    e.style.replace(Style::default());
                    e.fields(true);
                }
                SAVE | CANCEL | 48 => {
                    if id == SAVE {
                        let normalized = Style::parse(&e.style.borrow().serialize());
                        if path().is_none_or(|p| std::fs::write(p, normalized.serialize()).is_err())
                        {
                            MessageBoxW(h,w!("Could not save your overlay. Check the QuietWire settings folder."),w!("QuietWire"),MB_OK);
                            return;
                        }
                        e.style.replace(normalized);
                        let mut link = self.shared.lock().unwrap();
                        link.view.settings.overlay = e.enabled.get();
                        link.view.settings.save();
                    } else if let Some(old) = e.before.borrow().as_ref() {
                        e.style.replace(old.clone());
                    }
                    e.before.take();
                    e.fields(false);
                    SetFocus(h);
                    self.update(h);
                }
                49 => e.enabled.set(!e.enabled.get()),
                _ => return,
            }
        }
        self.focus.set(NONE);
        self.hover.set(NONE);
        self.place_overlay(true);
        InvalidateRect(h, null(), 0);
    }
    pub(super) unsafe fn edit_key(&self, h: HWND, k: u16) {
        let focus = self.focus.get();
        let id = self
            .editor
            .inputs
            .iter()
            .position(|&w| w == GetFocus())
            .map_or(focus, |i| 41 + i);
        match k {
            VK_ESCAPE => self.edit_action(h, CANCEL),
            VK_RETURN | VK_SPACE => self.edit_action(h, if id == NONE { SAVE } else { id }),
            VK_TAB => {
                let symbol = self.editor.style.borrow().symbol();
                let fields: Vec<_> = (EDIT..=49)
                    .filter(|i| !symbol || *i != 42)
                    .map(|i| if symbol && i == 41 { GLYPH } else { i })
                    .collect();
                let step = if GetKeyState(VK_SHIFT.into()) < 0 {
                    fields.len() - 1
                } else {
                    1
                };
                let index = fields
                    .iter()
                    .position(|&i| i == id)
                    .map_or(0, |i| (i + step) % fields.len());
                let next = fields[index];
                self.focus.set(next);
                if matches!(next, 41 | 42) {
                    self.edit_action(h, next)
                } else {
                    SetFocus(h);
                }
                InvalidateRect(h, null(), 0);
            }
            VK_LEFT | VK_UP | VK_DOWN | VK_RIGHT => {
                let sign = if matches!(k, VK_LEFT | VK_UP) { -1 } else { 1 };
                let mut style = self.editor.style.borrow_mut();
                match id {
                    SIZE => style.size = (style.size + sign * 5).clamp(75, 175),
                    GLYPH => style.glyph = (style.glyph + sign * 5).clamp(50, 125),
                    ALPHA => style.opacity = (style.opacity + sign * 5).clamp(30, 100),
                    MAP => {
                        if matches!(k, VK_LEFT | VK_RIGHT) {
                            style.x = (style.x + sign * 10).clamp(0, 1000)
                        } else {
                            style.y = (style.y + sign * 10).clamp(0, 1000)
                        }
                    }
                    _ => return,
                }
                drop(style);
                self.place_overlay(true);
                InvalidateRect(h, null(), 0);
            }
            _ => (),
        }
    }
}
impl Canvas {
    // One renderer for the floating window and both preview states.
    unsafe fn badge(&self, s: &Style, tint: u32, status: &str, muted: bool, preview: bool) {
        let (w, h) = (s.width(), s.height());
        let background = contrast(tint);
        let fade = |v| {
            if preview {
                blend(0x20272a, v, s.opacity as u32)
            } else {
                v
            }
        };
        self.box_(0, 0, w, h, h / 2, fade(blend(background, tint, 29)));
        self.box_(1, 1, w - 2, h - 2, h / 2 - 1, fade(background));
        if s.symbol() {
            let icon = Canvas {
                dc: self.dc,
                dpi: (self.dpi * s.glyph + 50) / 100,
            };
            let mut origin = POINT::default();
            let offset = self.px(h / 2) - icon.px(h / 2);
            OffsetViewportOrgEx(self.dc, offset, offset, &mut origin);
            if s.mode == 2 {
                icon.box_(5, 5, 10, 10, 5, fade(tint));
                if muted {
                    icon.line(&[(4, 4), (16, 16)], 2, fade(background));
                }
            } else {
                icon.mic_on(16, 16, fade(tint), muted, fade(background));
            }
            SetViewportOrgEx(self.dc, origin.x, origin.y, null_mut());
            return;
        }
        if s.mode == 0 {
            self.mic_on(18, 16, fade(tint), muted, fade(background));
        }
        {
            let left = if s.mode == 0 { 31 } else { 0 };
            self.label(
                status,
                left,
                0,
                w - left - if s.mode == 0 { 5 } else { 0 },
                h,
                14,
                true,
                fade(tint),
                true,
            );
        }
    }
    pub(super) unsafe fn floating(&self, v: &View, e: &Editor) {
        let s = e.style.borrow();
        let muted = v.muted || v.locked;
        let (tint, label) = match v.status() {
            "Live" => (s.colors[0], s.labels[0].as_str()),
            "Muted" => (s.colors[1], s.labels[1].as_str()),
            "Test only" => (AMBER, "Test"),
            "Resuming" => (AMBER, "Wait"),
            "Verify" => (AMBER, "Verify"),
            other => (DIM, other),
        };
        self.box_(0, 0, s.width(), s.height(), 0, contrast(tint));
        self.badge(&s, tint, label, muted || !v.live || v.phone_muted, false);
    }
    pub(super) unsafe fn editor_page(&self, a: &App) {
        let e = &a.editor;
        let s = e.style.borrow();
        let hover = a.hover.get();
        let accent = |id| if id == hover { MINT } else { TEXT };
        let bg = |id| if id == hover { 0x30363c } else { 0x23282c };
        self.box_(0, 0, W, H, 0, BG);
        self.line(
            &[(40, 26), (33, 33), (40, 40), (33, 33), (49, 33)],
            2,
            accent(48),
        );
        self.label("Back", 58, 13, 70, 40, 15, true, accent(48), false);
        self.box_(112, 21, 1, 24, 0, EDGE);
        self.label("Mic overlay", 135, 10, 285, 45, 22, true, TEXT, false);
        self.label(
            if e.enabled.get() { "On" } else { "Off" },
            529,
            13,
            50,
            40,
            14,
            true,
            accent(49),
            true,
        );
        self.box_(
            578,
            21,
            44,
            24,
            12,
            if e.enabled.get() { MINT } else { EDGE },
        );
        self.box_(
            if e.enabled.get() { 599 } else { 581 },
            24,
            18,
            18,
            9,
            if e.enabled.get() { BG } else { TEXT },
        );
        self.line(&[(672, 32), (686, 32)], 2, accent(7));
        self.line(&[(724, 26), (736, 38)], 2, accent(8));
        self.line(&[(736, 26), (724, 38)], 2, accent(8));
        self.box_(24, 64, 718, 1, 0, EDGE);

        self.box_(25, 84, 334, 174, 18, 0x20272a);
        for i in 0..15 {
            let mut curve = [(0, 0); 100];
            for (j, p) in curve.iter_mut().enumerate() {
                let x = j as f32 / 99.;
                *p = (
                    28 + (x * 328.) as i32,
                    164 + ((x * 6.4 + i as f32 * 0.095).sin() * 32.) as i32 + i * 3 - 20,
                );
            }
            self.line(&curve, 1, 0x2b3539);
        }
        let preview = Canvas {
            dc: self.dc,
            dpi: s.dpi(self.dpi).min(self.dpi * 260 / s.width()),
        };
        for (i, y) in [135, 217].iter().enumerate() {
            self.label(
                if i == 0 { "LIVE" } else { "MUTED" },
                36,
                y - 47,
                312,
                21,
                11,
                true,
                DIM,
                true,
            );
            let mut old = POINT::default();
            SetViewportOrgEx(
                self.dc,
                self.px(192) - preview.px(s.width()) / 2,
                self.px(*y) - preview.px(s.height()) / 2,
                &mut old,
            );
            let label = if s.labels[i].trim().is_empty() {
                if i == 0 {
                    "Live"
                } else {
                    "Muted"
                }
            } else {
                s.labels[i].as_str()
            };
            preview.badge(&s, s.colors[i], label, i == 1, true);
            SetViewportOrgEx(self.dc, old.x, old.y, null_mut());
        }
        self.label("Position", 32, 273, 151, 38, 17, true, TEXT, false);
        let count = e.displays.borrow().len();
        let screen = if s.monitor < count { s.monitor + 1 } else { 1 };
        if count > 1 {
            self.box_(211, 276, 135, 34, 10, bg(44));
        }
        self.label(
            &format!("Display {screen}{}", if count > 1 { "   ›" } else { "" }),
            211,
            276,
            135,
            34,
            14,
            true,
            if count > 1 { accent(44) } else { DIM },
            true,
        );
        self.box_(
            34,
            328,
            312,
            159,
            12,
            if hover == MAP { 0x627058 } else { 0x454c50 },
        );
        self.box_(36, 330, 308, 155, 10, CARD);
        for i in 1..4 {
            self.box_(34 + i * 78, 333, 1, 149, 0, 0x282e31);
            self.box_(40, 328 + i * 40, 300, 1, 0, 0x282e31);
        }
        let x = 53 + (s.x * 274 + 500) / 1000;
        let y = 345 + (s.y * 125 + 500) / 1000;
        let r = (s.size * 7 + 50) / 100;
        let half = if s.symbol() { r } else { (r * 3 / 2).min(16) };
        self.box_(x - half, y - r, 2 * half, 2 * r, r, MINT);
        let inset = if s.symbol() {
            (r * s.glyph / 200).max(2)
        } else {
            half / 2
        };
        let ry = if s.symbol() { inset } else { (r / 3).max(2) };
        self.box_(x - inset, y - ry, inset * 2, ry * 2, ry, BG);
        self.label(
            "Drag the marker to place your overlay.",
            30,
            492,
            320,
            31,
            14,
            false,
            DIM,
            true,
        );
        for (y, title) in [
            (77, "Style"),
            (158, "Show when"),
            (237, "Overlay size"),
            (302, "Opacity"),
            (377, "Status colors"),
            (
                456,
                match s.mode {
                    1 => "Icon size",
                    2 => "Dot size",
                    _ => "Custom labels",
                },
            ),
        ] {
            self.label(title, 383, y, 317, 31, 16, true, TEXT, false);
        }
        for (i, name) in [
            "Badge",
            "Icon",
            "Dot",
            "Text",
            "Always",
            "Connected",
            "Muted only",
        ]
        .into_iter()
        .enumerate()
        {
            let (x, y, w, h) = FIELDS[i];
            let checked = if i < 4 {
                s.mode == i
            } else {
                s.visibility == i - 4
            };
            let surface = if checked { 0x304027 } else { bg(i + EDIT) };
            self.box_(x + 1, y, w - 2, h, 10, surface);
            self.label(
                name,
                x,
                y,
                w,
                h,
                14,
                true,
                if checked { MINT } else { accent(i + EDIT) },
                true,
            );
        }
        for (y, value, pos, id) in [
            (288, s.size, s.size - 75, SIZE),
            (353, s.opacity, (s.opacity - 30) * 100 / 70, ALPHA),
            (507, s.glyph, (s.glyph - 50) * 100 / 75, GLYPH),
        ] {
            if id == GLYPH && !s.symbol() {
                continue;
            }
            self.label(
                &format!("{value}%"),
                658,
                y - 51,
                78,
                30,
                14,
                true,
                MINT,
                true,
            );
            self.box_(391, y - 3, 335, 6, 3, EDGE);
            self.box_(391, y - 3, pos * 335 / 100, 6, 3, MINT);
            self.box_(382 + pos * 335 / 100, y - 9, 18, 18, 9, accent(id));
        }
        for (i, label) in ["Live", "Muted"].iter().enumerate() {
            let x = 383 + 184 * i as i32;
            self.box_(x, 411, 168, 41, 11, bg(i + 39));
            self.box_(x + 13, 422, 19, 19, 10, s.colors[i]);
            self.label(label, x + 41, 412, 86, 39, 14, true, TEXT, false);
            self.line(&[(x + 146, 427), (x + 150, 431), (x + 146, 435)], 2, DIM);
            if s.symbol() {
                continue;
            }
            self.box_(
                x,
                489,
                168,
                38,
                10,
                if !e.inputs[i].is_null() && GetFocus() == e.inputs[i] {
                    MINT
                } else {
                    EDGE
                },
            );
            self.box_(x + 1, 490, 166, 36, 9, 0x202427);
            self.label(&s.labels[i], x + 11, 489, 146, 38, 15, false, TEXT, false);
        }
        self.box_(24, 542, 718, 1, 0, EDGE);
        self.label(
            "Reset defaults",
            28,
            556,
            142,
            40,
            14,
            true,
            if hover == 45 { TEXT } else { DIM },
            true,
        );
        self.label("Cancel", 486, 556, 105, 40, 15, true, accent(CANCEL), true);
        self.box_(
            600,
            556,
            136,
            40,
            12,
            if hover == SAVE { 0xd5ff9b } else { MINT },
        );
        self.label("Save overlay", 600, 556, 136, 40, 15, true, BG, true);
        if let Some(&(x, y, w, h)) = FIELDS.get(a.focus.get().wrapping_sub(EDIT)) {
            DrawFocusRect(self.dc, &self.rect(x + 3, y + 3, w - 6, h - 6));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_and_placement() {
        let mut s = Style {
            mode: 1,
            visibility: 2,
            ..Style::default()
        };
        assert!(!s.visible(true, true, false));
        assert!(!s.visible(true, false, true));
        assert!(s.visible(true, true, true));
        assert!(!s.visible(false, true, true));
        s.visibility = 1;
        assert!(s.visible(true, true, false));
        for mode in 0..4 {
            s.mode = mode;
            for x in [0, 500, 1000] {
                s.x = x;
                s.y = 1000 - x;
                for size in [75, 100, 175] {
                    s.size = size;
                    for dpi in [96, 120, 144, 192] {
                        let (l, t, w, h) = s.bounds(
                            RECT {
                                left: -1280,
                                top: -220,
                                right: 0,
                                bottom: 650,
                            },
                            dpi,
                        );
                        assert!(l >= -1280 && l + w <= 0 && t >= -220 && t + h <= 650);
                    }
                }
            }
        }
    }
    #[test]
    fn settings_round_trip_and_clamping() {
        let mut s = Style::parse("1 2 110 55 210 985 1 12456789 2256\nON AIR\nSilent");
        assert_eq!(s.glyph, 100);
        s.glyph = 120;
        assert_eq!(Style::parse(&s.serialize()), s);
        assert_eq!(s.labels[1], "Silent");
        assert_eq!(s.width(), 32);
        s = Style::parse("500 -55 0 -12 8000 -890 -1 0 0\n\n");
        assert_eq!(
            (s.mode, s.visibility, s.opacity, s.size, s.x, s.y),
            (3, 0, 30, 75, 1000, 0)
        );
        assert_eq!(s.labels, ["Live", "Muted"]);
        assert_eq!(Style::parse("missing"), Style::default());
    }
    // Measure the colored symbol inside the resized window, not just its frame.
    unsafe fn symbol_height(s: &Style, muted: bool, dpi: i32) -> i32 {
        let surface = || {
            let dc = CreateCompatibleDC(null_mut());
            let mut bits = null_mut();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: 40,
                    biWidth: 128,
                    biHeight: -128,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            assert!(!bits.is_null());
            let prev = SelectObject(dc, bmp);
            (dc, bmp, prev, bits.cast::<u32>())
        };
        let a = surface();
        let b = surface();
        let (_, _, w, h) = s.bounds(RECT::default(), dpi);
        let canvas = Canvas { dc: a.0, dpi: 384 };
        canvas.badge(s, MINT, "", muted, false);
        SetStretchBltMode(b.0, HALFTONE);
        SetBrushOrgEx(b.0, 0, 0, null_mut());
        assert_ne!(
            StretchBlt(
                b.0,
                0,
                0,
                w,
                h,
                a.0,
                0,
                0,
                s.width() * 4,
                s.height() * 4,
                SRCCOPY
            ),
            0
        );
        GdiFlush();
        let pixels = std::slice::from_raw_parts(b.3, 128 * 128);
        let rows = (0..h)
            .filter(|&y| (0..w).any(|x| (pixels[(y * 128 + x) as usize] >> 8) & 255 > 112))
            .count();
        for (dc, bmp, prev, _) in [a, b] {
            SelectObject(dc, prev);
            DeleteObject(bmp);
            DeleteDC(dc);
        }
        rows as i32
    }
    #[test]
    fn icon_and_dot_change_size_on_screen() {
        for mode in [1, 2] {
            for muted in [false, true] {
                for dpi in [96, 144, 192] {
                    let height = |size, glyph| unsafe {
                        symbol_height(
                            &Style {
                                mode,
                                size,
                                glyph,
                                ..Style::default()
                            },
                            muted,
                            dpi,
                        )
                    };
                    let (small, normal, large) =
                        (height(75, 100), height(100, 100), height(175, 100));
                    assert!(small > 0 && small < normal && normal < large);
                    assert!(height(100, 50) < normal && normal < height(100, 125));
                    println!("mode {mode}, muted {muted}, DPI {dpi}: {small}/{normal}/{large} px");
                }
            }
        }
    }
}

#[cfg(test)]
mod previews {
    use super::*;
    // Render synthetic states into a memory bitmap. No desktop capture, actual
    // pairing codes, live audio or user-supplied overlay labels.
    unsafe fn render(name: &str, draw: impl FnOnce(&Canvas)) {
        let dc = CreateCompatibleDC(null_mut());
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: 40,
                biWidth: W * 2,
                biHeight: H * 2,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let image = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bits.is_null());
        let old = SelectObject(dc, image);
        draw(&Canvas { dc, dpi: 192 });
        GdiFlush();
        let n = (W * H * 16) as usize;
        let mut data = b"BM".to_vec();
        for v in [
            (54 + n) as u32,
            0,
            54,
            40,
            (W * 2) as u32,
            (H * 2) as u32,
            0x200001,
            0,
            n as u32,
            0,
            0,
            0,
            0,
        ] {
            data.extend(v.to_le_bytes());
        }
        data.extend_from_slice(std::slice::from_raw_parts(bits.cast::<u8>(), n));
        std::fs::write(format!("target/{name}.bmp"), data).unwrap();
        SelectObject(dc, old);
        DeleteObject(image);
        DeleteDC(dc);
    }
    #[test]
    #[ignore = "render synthetic documentation images"]
    fn render_windows() {
        let mut v = View::new();
        v.settings = crate::link::Settings {
            overlay: true,
            noise: 3,
            gain: 0,
            buffer: 0,
            auto: true,
            target: -16,
            tone: 1,
        };
        v.busy = true;
        v.midi = true;
        v.cable = true;
        let editor = Editor {
            style: RefCell::default(),
            before: RefCell::default(),
            enabled: Cell::new(true),
            inputs: [null_mut(); 2],
            font: null_mut(),
            displays: RefCell::new(vec![RECT::default()]),
        };
        let app = App {
            shared: Link::create(),
            editor,
            overlay: null_mut(),
            dpi: 96,
            hover: Cell::new(NONE),
            pressed: Cell::new(NONE),
            focus: Cell::new(NONE),
            hot: RefCell::default(),
            history: Cell::new([9000; 48]),
            last: RefCell::new(v.clone()),
            job: RefCell::default(),
            installing: RefCell::default(),
            progress: Cell::new(0),
        };
        unsafe {
            render("windows", |c| c.panel(&app, &v));
            v.live = true;
            v.peak = 16000;
            v.seconds = 325;
            v.queued = 81;
            v.boost = 11;
            v.info = "Select CABLE Output in your voice app.";
            render("audio", |c| c.panel(&app, &v));
            render("editor", |c| c.editor_page(&app));
            app.editor.style.replace(Style {
                mode: 1,
                visibility: 2,
                size: 145,
                glyph: 115,
                opacity: 80,
                ..Style::default()
            });
            render("icon", |c| c.editor_page(&app));
        }
    }
}
