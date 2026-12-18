use crate::{level::Level, protocol::SAMPLES};
use nnnoiseless::DenoiseState;

#[derive(Default)]
pub struct Voice {
    pub level: Level,
    model: Option<Box<DenoiseState<'static>>>,
}

impl Voice {
    pub fn render(
        &mut self,
        pcm: &[u8],
        noise: bool,
        db: i32,
        target: Option<i32>,
        style: u8,
    ) -> ([u8; 960], u32) {
        assert_eq!(pcm.len(), 960);
        let mut input = [0f32; SAMPLES];
        for (x, pair) in input.iter_mut().zip(pcm.as_chunks::<2>().0) {
            *x = i16::from_le_bytes([pair[0], pair[1]]) as f32;
        }
        let mut filtered = [0f32; SAMPLES];
        let signal = if noise {
            let first = self.model.is_none();
            if first {
                self.level = Level::default();
            }
            self.model
                .get_or_insert_with(DenoiseState::new)
                .process_frame(&mut filtered, &input);
            if first {
                filtered.fill(0.)
            }
            &filtered
        } else {
            self.model = None;
            &input
        };
        self.level.render(*signal, db, target, style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bypass_gain_and_denoise() {
        let mut voice = Voice::default();
        let data = [0x2au8; 960];
        assert_eq!(voice.render(&data, false, 0, None, 0).0, data);
        // Enabling positive gain primes one block of limiter lookahead.
        assert_eq!(voice.render(&data, false, 6, None, 0).1, 0);
        assert!(voice.render(&data, false, 6, None, 0).1 > 0x2a2a);
        assert_eq!(voice.render(&data, true, 0, None, 0).1, 0);
        let mut seed = 77u32;
        let mut before = 0u64;
        let mut after = 0u64;
        for i in 0..120 {
            let mut frame = [0u8; 960];
            for pair in frame.as_chunks_mut::<2>().0 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let sample = (seed as i16) / 32;
                pair.copy_from_slice(&sample.to_le_bytes());
            }
            let filtered = voice.render(&frame, true, 0, None, 0).0;
            if i > 40 {
                for (bytes, total) in [(&frame, &mut before), (&filtered, &mut after)] {
                    for p in bytes.as_chunks::<2>().0 {
                        *total += i16::from_le_bytes([p[0], p[1]]).unsigned_abs() as u64;
                    }
                }
            }
        }
        assert!(after < before / 2, "{before} vs {after}");
    }
}
