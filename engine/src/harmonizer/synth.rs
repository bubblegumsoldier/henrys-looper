//! Synthetic voice-like signals for tests and measurements: a glottal pulse train through formant
//! resonators, with vibrato, jitter, aspiration noise, and noise bursts standing in for
//! consonants. Nothing recorded - test fixtures in the repository are generated.

/// Deterministic noise (xorshift32), uniform in -1..1.
pub struct Noise(u32);

impl Noise {
    pub fn new(seed: u32) -> Self {
        Self(seed.max(1))
    }
    #[inline]
    pub fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Formants (Hz, bandwidth Hz, relative gain) of a few vowels of an adult male voice.
pub const VOWEL_A: [(f32, f32); 4] = [(730.0, 90.0), (1090.0, 110.0), (2440.0, 160.0), (3400.0, 250.0)];
pub const VOWEL_I: [(f32, f32); 4] = [(270.0, 60.0), (2290.0, 100.0), (3010.0, 150.0), (3600.0, 250.0)];
pub const VOWEL_U: [(f32, f32); 4] = [(300.0, 60.0), (870.0, 90.0), (2240.0, 150.0), (3300.0, 250.0)];
pub const VOWEL_O: [(f32, f32); 4] = [(570.0, 80.0), (840.0, 90.0), (2410.0, 160.0), (3400.0, 250.0)];

/// A two-pole resonator with unity gain at DC.
#[derive(Clone, Copy)]
struct Resonator {
    a1: f32,
    a2: f32,
    g: f32,
    y1: f32,
    y2: f32,
}

impl Resonator {
    fn new(sr: u32, hz: f32, bw: f32) -> Self {
        let r = (-std::f32::consts::PI * bw / sr as f32).exp();
        let a1 = 2.0 * r * (std::f32::consts::TAU * hz / sr as f32).cos();
        let a2 = -r * r;
        Self { a1, a2, g: 1.0 - a1 - a2, y1: 0.0, y2: 0.0 }
    }
    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.g * x + self.a1 * self.y1 + self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Rosenberg glottal flow pulse at phase `p` in 0..1.
fn glottal(p: f32) -> f32 {
    const OPEN: f32 = 0.42;
    const CLOSE: f32 = 0.16;
    if p < OPEN {
        0.5 * (1.0 - (std::f32::consts::PI * p / OPEN).cos())
    } else if p < OPEN + CLOSE {
        (std::f32::consts::FRAC_PI_2 * (p - OPEN) / CLOSE).cos()
    } else {
        0.0
    }
}

/// One stretch of a synthetic performance.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// A sung vowel: start and end pitch (Hz, glides linearly in log), seconds, formants.
    Vowel { hz: f32, to_hz: f32, seconds: f32, formants: [(f32, f32); 4] },
    /// A hissing consonant ("s"): high-passed noise, seconds.
    Hiss { seconds: f32 },
    /// A plosive/breath burst: broadband noise, seconds.
    Burst { seconds: f32 },
    /// Silence.
    Rest { seconds: f32 },
}

/// The rendered signal and its ground truth: f0 per sample (0 where unvoiced).
pub struct Rendered {
    pub signal: Vec<f32>,
    pub f0: Vec<f32>,
}

/// Render parts back to back. Vowels get vibrato (`vibrato_cents` at 5.5 Hz), a little jitter and
/// aspiration, and 25 ms fades; formants change smoothly between consecutive vowels.
pub fn render(sr: u32, parts: &[Part], vibrato_cents: f32, seed: u32) -> Rendered {
    let mut noise = Noise::new(seed);
    let mut signal = Vec::new();
    let mut f0 = Vec::new();
    let mut phase = 0.0f32;
    let mut prev_flow = 0.0f32;
    let mut vib = 0.0f32;
    let hp = crate::engine::fx::biquad::Coeffs::high_pass(sr, 3500.0, 0.9);
    let mut hiss_hp = crate::engine::fx::biquad::Biquad::new(hp);
    for part in parts {
        match *part {
            Part::Vowel { hz, to_hz, seconds, formants } => {
                let n = (seconds * sr as f32) as usize;
                let mut res: Vec<Resonator> =
                    formants.iter().map(|&(f, bw)| Resonator::new(sr, f, bw)).collect();
                let fade = (0.025 * sr as f32) as usize;
                let mut jitter = 0.0f32;
                for i in 0..n {
                    let k = i as f32 / n.max(1) as f32;
                    let base = hz * (to_hz / hz).powf(k);
                    vib += 5.5 / sr as f32;
                    // Vibrato grows in after 150 ms, as a singer's does.
                    let vib_depth = vibrato_cents * ((i as f32 / sr as f32 - 0.15) / 0.2).clamp(0.0, 1.0);
                    if i % 64 == 0 {
                        jitter = 0.9 * jitter + 0.1 * noise.next() * 4.0;
                    }
                    let cents = vib_depth * (std::f32::consts::TAU * vib).sin() + jitter;
                    let f = base * 2f32.powf(cents / 1200.0);
                    phase = (phase + f / sr as f32).fract();
                    let flow = glottal(phase);
                    // Radiation at the lips: the derivative of the flow.
                    let mut x = (flow - prev_flow) * 8.0;
                    prev_flow = flow;
                    x += 0.01 * noise.next() * flow;
                    let mut y = 0.0;
                    for (j, r) in res.iter_mut().enumerate() {
                        // Formants in parallel, decreasing level upwards.
                        y += r.process(x) * [1.0, 0.7, 0.35, 0.2][j];
                    }
                    let env = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
                    signal.push(0.25 * y * env);
                    f0.push(f);
                }
            }
            Part::Hiss { seconds } => {
                let n = (seconds * sr as f32) as usize;
                for i in 0..n {
                    let env = (std::f32::consts::PI * i as f32 / n as f32).sin();
                    signal.push(0.08 * hiss_hp.process(noise.next()) * env);
                    f0.push(0.0);
                }
            }
            Part::Burst { seconds } => {
                let n = (seconds * sr as f32) as usize;
                for i in 0..n {
                    let env = (-(i as f32) / (0.2 * n as f32)).exp();
                    signal.push(0.1 * noise.next() * env);
                    f0.push(0.0);
                }
            }
            Part::Rest { seconds } => {
                let n = (seconds * sr as f32) as usize;
                signal.extend(std::iter::repeat_n(0.0, n));
                f0.extend(std::iter::repeat_n(0.0, n));
            }
        }
    }
    Rendered { signal, f0 }
}

/// A short phrase of a male voice: five notes on different vowels, with an "s", a plosive and a
/// rest between them, a slide and vibrato. The fixture most tests use.
pub fn phrase(sr: u32) -> Rendered {
    use Part::*;
    render(
        sr,
        &[
            Rest { seconds: 0.1 },
            Vowel { hz: 146.83, to_hz: 146.83, seconds: 0.6, formants: VOWEL_A },
            Hiss { seconds: 0.09 },
            Vowel { hz: 174.61, to_hz: 174.61, seconds: 0.5, formants: VOWEL_O },
            Burst { seconds: 0.03 },
            Vowel { hz: 220.0, to_hz: 196.0, seconds: 0.7, formants: VOWEL_I },
            Rest { seconds: 0.12 },
            Vowel { hz: 164.81, to_hz: 164.81, seconds: 0.8, formants: VOWEL_U },
            Rest { seconds: 0.1 },
        ],
        25.0,
        7,
    )
}

/// One held vowel, for the formant and click checks.
pub fn held_vowel(sr: u32, hz: f32, seconds: f32, formants: [(f32, f32); 4], vibrato_cents: f32) -> Rendered {
    render(
        sr,
        &[Part::Vowel { hz, to_hz: hz, seconds, formants }],
        vibrato_cents,
        3,
    )
}
