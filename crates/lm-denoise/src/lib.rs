//! RNNoise as a stereo LADSPA plugin.
//!
//! PipeWire's filter-chain hosts it like the LSP plugins, as the first node of
//! every strip. It is always in the chain and switched by its `enabled` port:
//! off, it copies the signal without any delay or work; on, it delays the
//! signal by about 20 ms (RNNoise works on 10 ms frames and overlaps them).

mod ladspa;

use std::sync::OnceLock;

use nnnoiseless::{DenoiseState, RnnModel};

const FRAME: usize = DenoiseState::FRAME_SIZE;
/// The rate RNNoise was trained at.
const RATE: u32 = 48_000;
/// RNNoise expects 16-bit sample values.
const SCALE: f32 = 32768.0;
/// Frames RNNoise hears before its output replaces the direct signal, so it
/// has already learned the noise by then.
const WARM_UP: u32 = 10;

fn model() -> &'static RnnModel {
    static MODEL: OnceLock<RnnModel> = OnceLock::new();
    MODEL.get_or_init(RnnModel::default)
}

/// Low-pass at RNNoise's band edge, for graphs that run at 2× or 4× its rate.
struct LowPass {
    taps: Vec<f32>,
    history: Vec<f32>,
    at: usize,
}

impl LowPass {
    fn new(factor: usize) -> Self {
        let len = 64 * factor + 1;
        let mid = (len / 2) as f32;
        let cutoff = 0.46 / factor as f32; // cycles per sample
        let mut taps: Vec<f32> = (0..len)
            .map(|i| {
                let x = i as f32 - mid;
                let sinc = if x == 0.0 {
                    2.0 * cutoff
                } else {
                    (std::f32::consts::TAU * cutoff * x).sin() / (std::f32::consts::PI * x)
                };
                let w = std::f32::consts::TAU * i as f32 / (len - 1) as f32;
                sinc * (0.42 - 0.5 * w.cos() + 0.08 * (2.0 * w).cos())
            })
            .collect();
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Self { taps, history: vec![0.0; len], at: 0 }
    }

    fn push(&mut self, x: f32) {
        self.at = (self.at + 1) % self.history.len();
        self.history[self.at] = x;
    }

    fn output(&self) -> f32 {
        // The taps are symmetric, so the direction does not matter.
        let (new, old) = self.history.split_at(self.at + 1);
        old.iter().chain(new).zip(&self.taps).map(|(h, t)| h * t).sum()
    }
}

struct Channel {
    state: Box<DenoiseState<'static>>,
    input: [f32; FRAME],
    output: [f32; FRAME],
    down: LowPass,
    up: LowPass,
}

impl Channel {
    fn new(factor: usize) -> Self {
        Self {
            state: DenoiseState::with_model(model()),
            input: [0.0; FRAME],
            output: [0.0; FRAME],
            down: LowPass::new(factor),
            up: LowPass::new(factor),
        }
    }

    fn clear(&mut self) {
        self.input = [0.0; FRAME];
        self.output = [0.0; FRAME];
        self.down.history.fill(0.0);
        self.up.history.fill(0.0);
    }
}

pub struct Denoiser {
    left: Channel,
    right: Channel,
    /// Graph rate / 48 kHz: 1, 2 or 4.
    factor: usize,
    phase: usize,
    pos: usize,
    /// Frames since switched on.
    frames: u32,
    /// 0 = direct signal, 1 = denoised.
    mix: f32,
    /// Both sides carried the same samples so far, so only the left one's
    /// state is current. A mono microphone costs one RNNoise, not two.
    mono: bool,
    /// The FFT library plans on first use; done once while nothing plays yet.
    primed: bool,
}

impl Denoiser {
    pub fn new(rate: u32) -> Self {
        let factor = ((rate as f32 / RATE as f32).round() as usize).clamp(1, 4);
        Self {
            left: Channel::new(factor),
            right: Channel::new(factor),
            factor,
            phase: 0,
            pos: 0,
            frames: 0,
            mix: 0.0,
            mono: true,
            primed: false,
        }
    }

    /// Whether the signal passes through untouched.
    pub fn idle(&self, on: bool) -> bool {
        !on && self.mix == 0.0
    }

    pub fn prime(&mut self) {
        if !self.primed {
            self.primed = true;
            self.left.state.process_frame(&mut self.left.output, &self.left.input);
            self.left.output = [0.0; FRAME];
        }
    }

    /// Forget the signal of the last time it was on.
    pub fn rest(&mut self) {
        if self.frames > 0 || self.pos > 0 || self.phase > 0 {
            self.left.clear();
            self.right.clear();
            (self.phase, self.pos, self.frames, self.mix) = (0, 0, 0, 0.0);
        }
    }

    /// One stereo sample in, one out.
    pub fn tick(&mut self, on: bool, dry: [f32; 2]) -> [f32; 2] {
        let clean = dry.map(|x| if x.is_finite() { x } else { 0.0 }); // NaN would stick in the network
        let wet = if self.factor == 1 {
            self.step(clean)
        } else {
            self.left.down.push(clean[0]);
            self.right.down.push(clean[1]);
            let mut low = [0.0; 2];
            if self.phase == 0 {
                low = self.step([self.left.down.output(), self.right.down.output()]);
            }
            self.phase = (self.phase + 1) % self.factor;
            // Zeros between the samples cost level; the factor restores it.
            self.left.up.push(low[0] * self.factor as f32);
            self.right.up.push(low[1] * self.factor as f32);
            [self.left.up.output(), self.right.up.output()]
        };
        let fade = 1.0 / (FRAME * self.factor) as f32;
        if !on {
            self.mix = (self.mix - fade).max(0.0);
        } else if self.frames >= WARM_UP {
            self.mix = (self.mix + fade).min(1.0);
        }
        // Exact at both ends, also for a NaN in the direct signal.
        match self.mix {
            m if m >= 1.0 => wet,
            m if m <= 0.0 => dry,
            m => [clean[0] + (wet[0] - clean[0]) * m, clean[1] + (wet[1] - clean[1]) * m],
        }
    }

    /// One sample at RNNoise's rate; the output is one frame behind.
    fn step(&mut self, x: [f32; 2]) -> [f32; 2] {
        let out = [self.left.output[self.pos] / SCALE, self.right.output[self.pos] / SCALE];
        self.left.input[self.pos] = x[0] * SCALE;
        self.right.input[self.pos] = x[1] * SCALE;
        self.pos += 1;
        if self.pos == FRAME {
            self.pos = 0;
            self.frames = self.frames.saturating_add(1);
            self.process();
        }
        out
    }

    fn process(&mut self) {
        let (l, r) = (&mut self.left, &mut self.right);
        let same = l.input == r.input;
        if self.mono && !same {
            // Until now the right side was the left one.
            *r.state = (*l.state).clone();
            self.mono = false;
        }
        l.state.process_frame(&mut l.output, &l.input);
        if self.mono {
            r.output = l.output;
        } else {
            r.state.process_frame(&mut r.output, &r.input);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic white noise in -1..1.
    fn noise(seed: &mut u32) -> f32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// The rumble of a fan: noise falling off above about 230 Hz.
    #[derive(Default)]
    struct Fan([f32; 2]);

    impl Fan {
        fn next(&mut self, rate: u32, seed: &mut u32) -> f32 {
            let k = 1440.0 / rate as f32;
            self.0[0] += k * (noise(seed) - self.0[0]);
            self.0[1] += k * (self.0[0] - self.0[1]);
            0.4 * self.0[1]
        }
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn db(x: f32) -> f32 {
        20.0 * x.max(1e-9).log10()
    }

    /// Crude voiced speech: a gliding pitch with formant-weighted harmonics,
    /// in syllables of 180 ms with 70 ms gaps.
    fn voice(i: usize, rate: u32) -> f32 {
        use std::f32::consts::TAU;
        let t = i as f32 / rate as f32;
        let beat = t % 0.25;
        if beat > 0.18 {
            return 0.0;
        }
        let phase = 130.0 * t + 10.0 * (TAU * 0.7 * t).sin() / TAU;
        let formant = |f: f32, c: f32, w: f32| (-((f - c) / w).powi(2)).exp();
        let sum: f32 = (1..28)
            .map(|h| {
                let f = 130.0 * h as f32;
                let a = formant(f, 600.0, 250.0) + 0.6 * formant(f, 1200.0, 300.0) + 0.3 * formant(f, 2600.0, 400.0);
                a * (TAU * ((phase * h as f32) % 1.0)).sin()
            })
            .sum();
        0.12 * sum * (std::f32::consts::PI * beat / 0.18).sin()
    }

    #[test]
    fn off_passes_every_sample_through_unchanged() {
        let mut d = Denoiser::new(48_000);
        d.prime();
        assert!(d.idle(false));
        let mut seed = 7;
        for _ in 0..2000 {
            let x = [noise(&mut seed), noise(&mut seed)];
            assert_eq!(d.tick(false, x), x);
        }
    }

    #[test]
    fn steady_noise_is_removed_at_every_graph_rate() {
        for rate in [44_100, 48_000, 96_000, 192_000] {
            let mut d = Denoiser::new(rate);
            let mut seed = 1;
            let mut hum = Fan::default();
            let (mut dry, mut wet) = (vec![], vec![]);
            for i in 0..rate as usize * 3 {
                let x = hum.next(rate, &mut seed);
                let y = d.tick(true, [x, x]);
                if i > rate as usize * 2 {
                    dry.push(x);
                    wet.push(y[0]);
                }
                assert_eq!(y[0], y[1], "mono stays mono");
            }
            let cut = db(rms(&dry)) - db(rms(&wet));
            assert!(cut > 25.0, "{rate} Hz: noise only {cut:.1} dB lower");
        }
    }

    #[test]
    fn a_voice_keeps_its_level() {
        for rate in [48_000, 96_000] {
            let mut d = Denoiser::new(rate);
            let (mut dry, mut wet) = (vec![], vec![]);
            for i in 0..rate as usize * 4 {
                let x = voice(i, rate);
                let y = d.tick(true, [x, x]);
                if i > rate as usize * 2 {
                    dry.push(x);
                    wet.push(y[0]);
                }
            }
            let change = db(rms(&wet)) - db(rms(&dry));
            assert!(change.abs() < 3.0, "{rate} Hz: voice changed by {change:.1} dB");
        }
    }

    #[test]
    fn switching_does_not_click() {
        let mut d = Denoiser::new(48_000);
        let mut last = 0.0;
        for i in 0..48_000 * 2 {
            let on = (i / 24_000) % 2 == 1;
            let x = 0.3 * (std::f32::consts::TAU * 200.0 * i as f32 / 48_000.0).sin();
            let y = d.tick(on, [x, x])[0];
            assert!((y - last).abs() < 0.05, "jump of {} at sample {i}", y - last);
            last = y;
            if d.idle(on) {
                d.rest();
            }
        }
    }

    #[test]
    fn different_sides_stay_apart() {
        let mut d = Denoiser::new(48_000);
        let mut seed = 3;
        let mut hum = Fan::default();
        let mut right = vec![];
        for i in 0..48_000 * 3 {
            let y = d.tick(true, [voice(i, 48_000), hum.next(48_000, &mut seed)]);
            if i > 96_000 {
                right.push(y[1]);
            }
        }
        assert!(db(rms(&right)) < -50.0, "the voice leaked into the other side");
    }

    #[test]
    fn a_broken_sample_does_not_stick() {
        let mut d = Denoiser::new(48_000);
        for i in 0..48_000 {
            let x = if i == 20_000 { f32::NAN } else { voice(i, 48_000) };
            let y = d.tick(true, [x, x]);
            assert!(i < 20_001 || y[0].is_finite());
        }
    }
}
