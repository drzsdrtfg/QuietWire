//! Level control after speech enhancement. All gain, EQ and dynamics stay
//! in floating point until the very last conversion to PCM.
use crate::protocol::SAMPLES;
use std::f32::consts::TAU;

const CEILING: f32 = 27560.; // -1.50 dBFS sample peak, leaving headroom for resampling
fn linear(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

#[derive(Default)]
struct Biquad {
    c: [f32; 5],
    z: [f32; 2],
}
impl Biquad {
    fn new(hz: f32, q: f32, gain: Option<f32>) -> Self {
        let w = TAU * hz / 48000.;
        let cos = w.cos();
        let a = w.sin() / (2. * q);
        let (b0, b1, b2, a0, a2) = if let Some(db) = gain {
            let g = linear(db * 0.5);
            (1. + a * g, -2. * cos, 1. - a * g, 1. + a / g, 1. - a / g)
        } else {
            let b = (1. + cos) * 0.5;
            (b, -2. * b, b, 1. + a, 1. - a)
        };
        Self {
            c: [b0, b1, b2, -2. * cos, a2].map(|x| x / a0),
            z: [0.; 2],
        }
    }
    fn sample(&mut self, x: f32) -> f32 {
        let y = x * self.c[0] + self.z[0];
        self.z[0] = x * self.c[1] + self.z[1] - self.c[3] * y;
        self.z[1] = x * self.c[2] - self.c[4] * y;
        y
    }
}

#[derive(Default)]
struct Tone {
    style: u8,
    lowcut: Biquad,
    body: Biquad,
    clarity: Biquad,
    treble: Biquad,
    reduction: f32,
}
impl Tone {
    fn new(style: u8) -> Self {
        let (low, center, body, clarity) = match style {
            2 => (64., 165., 1.9, 0.7),
            3 => (82., 330., -1.6, 2.4),
            _ => (70., 310., -0.8, 1.1),
        };
        Self {
            style,
            lowcut: Biquad::new(low, 0.707, None),
            body: Biquad::new(center, 0.85, Some(body)),
            clarity: Biquad::new(3400., 0.9, Some(clarity)),
            treble: Biquad::new(5500., 0.707, None),
            reduction: 0.,
        }
    }
    fn apply(&mut self, data: &mut [f32; SAMPLES]) {
        let mut high = [0.; SAMPLES];
        let (mut h, mut total) = (0., 1.);
        for (x, treble) in data.iter_mut().zip(high.iter_mut()) {
            *x = self
                .clarity
                .sample(self.body.sample(self.lowcut.sample(*x)));
            *treble = self.treble.sample(*x);
            h += *treble * *treble;
            total += *x * *x;
        }
        // Only soften sibilants when upper-band energy dominates. No hard gate.
        let wanted = ((h / total - 0.2) * 0.85).clamp(0., 0.44);
        let next = self.reduction
            + (wanted - self.reduction) * if wanted > self.reduction { 0.85 } else { 0.13 };
        for (x, hi) in data.iter_mut().zip(high) {
            self.reduction += (next - self.reduction) * 0.012;
            *x -= hi * self.reduction;
        }
    }
}

pub struct Level {
    tone: Tone,
    speech_power: f32,
    rider: Option<f32>,
    last_gain: Option<f32>,
    last_target: Option<i32>,
    pending: Option<[f32; SAMPLES]>,
    limiter: f32,
    pub boost: i32,
    pub reduction: u32,
}
impl Default for Level {
    fn default() -> Self {
        Self {
            tone: Tone::default(),
            speech_power: 0.,
            rider: None,
            last_gain: None,
            last_target: None,
            pending: None,
            limiter: 1.,
            boost: 0,
            reduction: 0,
        }
    }
}
impl Level {
    fn auto_gain(&mut self, power: f32, target: i32) -> f32 {
        // Measure the enhanced speech, never the unfiltered mic. Ignore very
        // quiet frames and long gaps instead of riding the noise floor upward.
        let floor = (self.speech_power * 0.008).clamp(10f32.powf(-5.6), 0.000063);
        if power > floor {
            if self.speech_power == 0. {
                self.speech_power = power;
            }
            let rate = if power > self.speech_power {
                0.16
            } else {
                0.024
            };
            self.speech_power += rate * (power - self.speech_power);
            let desired = (target as f32 - 10. * self.speech_power.log10()).clamp(-12., 36.);
            let prev = self.rider.unwrap_or(desired.min(20.));
            // Cut much faster than we boost. Hold gain through breaths.
            self.rider = Some(prev + ((desired - prev) * 0.09).clamp(-1.35, 0.12));
        }
        self.rider.unwrap_or(0.)
    }
    pub fn render(
        &mut self,
        mut data: [f32; SAMPLES],
        db: i32,
        target: Option<i32>,
        style: u8,
    ) -> ([u8; 960], u32) {
        if self.tone.style != style {
            self.tone = Tone::new(style);
        }
        if style != 0 {
            self.tone.apply(&mut data);
        }
        if self.last_target.is_some() != target.is_some() {
            self.speech_power = 0.;
            self.rider = None;
        }
        self.last_target = target;
        let power = data.iter().map(|x| x * x).sum::<f32>() / (SAMPLES as f32 * 32768. * 32768.);
        let gain = if let Some(target) = target {
            self.auto_gain(power, target.clamp(-24, -12))
        } else {
            db.clamp(-12, 36) as f32
        };
        self.boost = gain.round() as i32;
        let end = linear(gain);
        let mut current = self.last_gain.unwrap_or(end);
        let step = (end - current) / SAMPLES as f32;
        for x in &mut data {
            current += step;
            *x *= current;
        }
        self.last_gain = Some(end);

        let mut bytes = [0u8; 960];
        let mut peak = 0;
        // Exact zero-gain bypass. When limiting, look one block ahead so even
        // an abrupt transient across a packet boundary is handled before clipping.
        let guard = target.is_some() || style != 0 || db > 0 || self.pending.is_some();
        let mut reduction = 1.0f32;
        if guard {
            let prev = self.pending.replace(data).unwrap_or([0.; SAMPLES]);
            let mut env = 0f32;
            for x in data.iter().rev() {
                env = x.abs().max(env * 0.992);
            }
            for (p, x) in data.iter_mut().zip(prev.iter()).rev() {
                env = x.abs().max(env * 0.992);
                *p = CEILING / env.max(CEILING);
            }
            for (x, v) in data.iter_mut().zip(prev) {
                self.limiter = (*x).min(self.limiter + (1. - self.limiter) * 0.00021);
                reduction = reduction.min(self.limiter);
                *x = v * self.limiter;
            }
        }
        self.reduction = (-20. * reduction.log10()).round() as u32;
        for (pair, x) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(data) {
            let s = x.round() as i16;
            peak = peak.max(s.unsigned_abs() as u32);
            *pair = s.to_le_bytes();
        }
        (bytes, peak)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_manual_boost_with_headroom() {
        let mut l = Level::default();
        let source = std::array::from_fn(|i| i as f32 - 240.);
        l.render(source, 36, None, 0);
        let (buf, _) = l.render(source, 36, None, 0);
        for (b, x) in buf.as_chunks::<2>().0.iter().zip(source) {
            assert!((i16::from_le_bytes(*b) as f32 - x * linear(36.)).abs() <= 0.51)
        }
    }
    #[test]
    fn limiter_handles_adjacent_full_scale_transients() {
        for style in 0..=3 {
            let mut l = Level::default();
            let mut max = 0;
            for i in 0..30 {
                let mut samples = [40.; 480];
                if i == 12 {
                    samples[479] = 32767.;
                }
                if i == 13 {
                    samples[0] = -32768.;
                }
                max = max.max(l.render(samples, 36, None, style).1);
            }
            assert!(
                max <= CEILING as u32 && max > 25000,
                "style {style}, peak {max}"
            );
        }
    }
    #[test]
    fn quiet_speech_gets_louder_and_pauses_do_not_increase_gain() {
        let mut l = Level::default();
        let sine = std::array::from_fn(|i| (TAU * i as f32 / 48.).sin() * 400.);
        let mut peak = 0;
        for _ in 0..240 {
            peak = l.render(sine, 0, Some(-16), 1).1;
        }
        assert!((6600..8100).contains(&peak), "{peak}");
        let boost = l.boost;
        for _ in 0..500 {
            l.render([0.; 480], 0, Some(-16), 1);
        }
        assert_eq!(l.boost, boost);
        let (_, peak) = l.render([0.; 480], 0, Some(-16), 1);
        assert_eq!(peak, 0);
    }
}
