//! USB MIDI 1.0 SysEx. The private development ID is followed by QW, version and kind.
//! Only the high bits need escaping. Each group is prefixed by its high-bit mask.
use std::time::Duration;

pub const HELLO: u8 = 1;
pub const PHONE_KEY: u8 = 2;
pub const PC_KEY: u8 = 3;
pub const AUDIO: u8 = 4;
pub const CONTROL: u8 = 5;
pub const MAX: usize = 981;
const PREFIX: &[u8] = &[0x7d, b'Q', b'W', 2];

#[derive(Debug, PartialEq)]
pub struct Message {
    pub kind: u8,
    pub body: Vec<u8>,
}
pub type Result<T> = std::result::Result<T, &'static str>;
pub trait Channel {
    fn send(&mut self, kind: u8, payload: &[u8]) -> Result<()>;
    fn next(&mut self, wait: Duration) -> Result<Option<Message>>;
}

pub fn encode(kind: u8, data: &[u8]) -> Vec<u8> {
    assert!(data.len() <= MAX && !data.is_empty() && kind < 128);
    let mut out = Vec::with_capacity(7 + data.len() + data.len().div_ceil(7));
    out.push(0xf0);
    out.extend(PREFIX);
    out.push(kind);
    for chunk in data.chunks(7) {
        let mask = chunk
            .iter()
            .enumerate()
            .fold(0, |mask, (i, b)| mask | ((b >> 7) << i));
        out.push(mask);
        out.extend(chunk.iter().map(|b| b & 127));
    }
    out.push(0xf7);
    out
}

#[derive(Default)]
pub struct Decoder {
    bytes: Vec<u8>,
    active: bool,
}
impl Decoder {
    pub fn push(&mut self, b: u8) -> Option<Message> {
        match b {
            0xf0 => {
                self.bytes.clear();
                self.active = true;
            }
            0xf8..=0xff => {} // MIDI real-time messages can interrupt SysEx.
            0xf7 if self.active => {
                self.active = false;
                let data = &self.bytes;
                if !data.starts_with(PREFIX) || data.len() < 7 {
                    return None;
                }
                let kind = data[4];
                let mut body = Vec::with_capacity(data.len());
                for group in data[5..].chunks(8) {
                    let mask = group[0];
                    if group.len() < 2 || mask >> (group.len() - 1) != 0 {
                        return None;
                    }
                    body.extend(
                        group[1..]
                            .iter()
                            .enumerate()
                            .map(|(i, b)| b | (((mask >> i) & 1) << 7)),
                    );
                }
                if body.len() <= MAX {
                    return Some(Message { kind, body });
                }
            }
            0..=127 if self.active && self.bytes.len() < 5 + MAX + MAX.div_ceil(7) => {
                self.bytes.push(b)
            }
            _ => self.active = false,
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_sizes_and_fragmented_input() {
        let mut d = Decoder::default();
        for n in 1..=MAX {
            let original: Vec<_> = (0..n).map(|i| (i.wrapping_mul(187) + n) as u8).collect();
            let wire = encode(AUDIO, &original);
            let mut messages = vec![];
            for &b in &wire {
                assert_eq!(d.push(0xf8), None);
                messages.extend(d.push(b));
            }
            assert_eq!(
                messages,
                [Message {
                    kind: AUDIO,
                    body: original
                }]
            );
        }
    }
    #[test]
    fn rejects_other_sysex_and_bounds_garbage() {
        let mut d = Decoder::default();
        for b in [0xf0, 0x7d, 81, 1, 0, 9, 10, 0xf7, 0xf0]
            .into_iter()
            .chain(std::iter::repeat_n(3, 12000))
            .chain([0xf7])
        {
            assert!(d.push(b).is_none());
        }
        assert!(d.bytes.len() < 1200);
        assert!(encode(HELLO, &[7])
            .into_iter()
            .find_map(|b| d.push(b))
            .is_some());
    }
}
