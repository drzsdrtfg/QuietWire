//! Input is registered only during a USB session. Retain one bit of chord state,
//! never any key values. Do not intercept or suppress Windows keyboard events.
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Input::{KeyboardAndMouse::*, *},
        WindowsAndMessaging::*,
    },
};
#[derive(Default)]
pub struct AltGr {
    down: bool,
    chord: bool,
    pub active: bool,
}
impl AltGr {
    pub fn register(&mut self, window: HWND, enable: bool) {
        if self.active == enable {
            return;
        }
        let keyboard = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: if enable {
                RIDEV_INPUTSINK
            } else {
                RIDEV_REMOVE
            },
            hwndTarget: if enable { window } else { std::ptr::null_mut() },
        };
        if unsafe { RegisterRawInputDevices(&keyboard, 1, size_of::<RAWINPUTDEVICE>() as u32) } != 0
        {
            self.down = false;
            self.chord = false;
            self.active = enable;
        }
    }
    pub unsafe fn input(&mut self, raw: HRAWINPUT) -> bool {
        let mut data = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        if GetRawInputData(
            raw,
            RID_INPUT,
            (&raw mut data).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        ) == u32::MAX
            || data.header.dwType != RIM_TYPEKEYBOARD
        {
            return false;
        }
        let key = data.data.keyboard;
        self.event(key.VKey, key.Flags as u32)
    }
    fn event(&mut self, key: u16, flags: u32) -> bool {
        let release = flags & RI_KEY_BREAK != 0;
        if key == VK_RMENU || (key == VK_MENU && flags & RI_KEY_E0 != 0) {
            if release {
                let toggle = self.down && !self.chord;
                self.down = false;
                return toggle;
            }
            if !self.down {
                self.down = true;
                self.chord = false;
            }
        } else if self.down && !release {
            self.chord = true;
        }
        false
    }
}
#[test]
fn single_tap_but_not_typing() {
    let mut hot = AltGr::default();
    for _ in 0..3 {
        assert!(!hot.event(VK_MENU, RI_KEY_E0));
    }
    assert!(hot.event(VK_MENU, RI_KEY_E0 | RI_KEY_BREAK));
    assert!(!hot.event(VK_MENU, RI_KEY_E0 | RI_KEY_BREAK));
    assert!(!hot.event(VK_MENU, 0));
    assert!(!hot.event(VK_MENU, RI_KEY_BREAK));
    assert!(!hot.event(VK_MENU, RI_KEY_E0));
    assert!(!hot.event(VK_Q, 0));
    assert!(!hot.event(VK_MENU, RI_KEY_E0 | RI_KEY_BREAK));
}
