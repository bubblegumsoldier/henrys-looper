//! Pitch detection: YIN (de Cheveigné & Kawahara 2002) with an octave guard.
//!
//! Two front ends share the one core [`yin`]:
//!
//! * [`Detector`] - the real-time tracker inside the harmonizer. It low-passes and decimates the
//!   input to about 12 kHz and runs YIN every 32 decimated samples (2.7 ms at 48 kHz) over the
//!   newest 16 ms against up to 15 ms of lag, so a voice down to 65 Hz is covered. Every buffer is
//!   allocated in [`Detector::new`]; [`Detector::push`] only reads and writes them.
//! * [`track`] (in `analysis.rs`) - the offline tracker used for measuring, for the key and for
//!   the note segmentation of the CLI, at 24 kHz with a longer window.
//!
//! # Why YIN, and what is added
//!
//! YIN's cumulative-mean-normalised difference function `d'(τ)` has two properties that matter
//! for a singing voice: its minimum is a direct aperiodicity measure (0 = perfectly periodic), so
//! the voiced/unvoiced decision comes for free, and the "first dip below a threshold" rule avoids
//! the classic octave-*down* error of autocorrelation (picking 2T because the peak at 2T is as high
//! as the one at T). Two things are added for real singing:
//!
//! * **Sub-multiple check**: when the chosen lag has a dip at a half or a third of it that is
//!   nearly as deep, the shorter one wins. Catches a 2T pick when the dip at T is just above the
//!   threshold (breathy tone, strong first formant).
//! * **Continuity**: a jump of an octave against the previous voiced estimate is only accepted
//!   when no comparably deep dip exists near the previous period. Vibrato and slides are smooth;
//!   octave flips inside a sustained note are almost always errors.
//!
//! A median of the last three estimates removes the remaining single-hop outliers (one hop of
//! extra lag, 2.7 ms).

use crate::engine::fx::biquad::{Biquad, Coeffs};

/// Absolute threshold of the "first dip" rule.
pub const THRESHOLD: f32 = 0.2;

/// The YIN core. `x` holds `tau_max + w` samples, oldest first; the window is the newest `w`
/// samples, compared against the same span `τ` samples earlier. `d` is scratch of at least
/// `tau_max + 1`. Returns the lag (fractional, parabolically refined) and `d'` at it, or `None`
/// when the window is silent.
pub fn yin(x: &[f32], w: usize, tau_min: usize, tau_max: usize, d: &mut [f32]) -> Option<(f32, f32)> {
    debug_assert!(x.len() >= tau_max + w && d.len() > tau_max);
    let s = tau_max;
    let mut energy = 0.0f32;
    for j in 0..w {
        energy += x[s + j] * x[s + j];
    }
    if energy < 1.0e-9 {
        return None;
    }
    d[0] = 1.0;
    let mut running = 0.0f32;
    for tau in 1..=tau_max {
        let mut acc = 0.0f32;
        let a = &x[s..s + w];
        let b = &x[s - tau..s - tau + w];
        for j in 0..w {
            let diff = a[j] - b[j];
            acc += diff * diff;
        }
        running += acc;
        d[tau] = if running > 0.0 { acc * tau as f32 / running } else { 1.0 };
    }
    let tau_min = tau_min.max(2);
    // First dip below the threshold, walked down to its local minimum.
    let mut chosen = None;
    let mut tau = tau_min;
    while tau < tau_max {
        if d[tau] < THRESHOLD {
            while tau + 1 < tau_max && d[tau + 1] < d[tau] {
                tau += 1;
            }
            chosen = Some(tau);
            break;
        }
        tau += 1;
    }
    let mut best = chosen.unwrap_or_else(|| {
        let mut b = tau_min;
        for t in tau_min..tau_max {
            if d[t] < d[b] {
                b = t;
            }
        }
        b
    });
    // Sub-multiple check: a nearly as deep dip at best/2 or best/3 means best is a multiple.
    for k in [3usize, 2] {
        let centre = best as f32 / k as f32;
        if let Some(m) = local_min(d, centre, 0.06, tau_min, tau_max) {
            if d[m] < THRESHOLD + 0.05 && d[m] < d[best] + 0.06 {
                best = m;
                break;
            }
        }
    }
    Some((refine(d, best, tau_max), d[best]))
}

/// The lowest `d` within `±rel` of `centre`, if that range is inside the searched lags and its
/// lowest point is a real local minimum.
pub fn local_min(d: &[f32], centre: f32, rel: f32, tau_min: usize, tau_max: usize) -> Option<usize> {
    let lo = ((centre * (1.0 - rel)).floor() as usize).max(tau_min.max(2));
    let hi = ((centre * (1.0 + rel)).ceil() as usize).min(tau_max - 1);
    if lo > hi {
        return None;
    }
    let mut m = lo;
    for t in lo..=hi {
        if d[t] < d[m] {
            m = t;
        }
    }
    if m > 1 && m + 1 <= tau_max && d[m] <= d[m - 1] && d[m] <= d[m + 1] {
        Some(m)
    } else {
        None
    }
}

/// Parabolic interpolation of the minimum at `t`.
fn refine(d: &[f32], t: usize, tau_max: usize) -> f32 {
    if t < 1 || t + 1 > tau_max {
        return t as f32;
    }
    let (a, b, c) = (d[t - 1], d[t], d[t + 1]);
    let den = a - 2.0 * b + c;
    if den.abs() < 1.0e-12 {
        return t as f32;
    }
    t as f32 + (0.5 * (a - c) / den).clamp(-1.0, 1.0)
}

/// Lowest and highest voice fundamental the detector covers.
pub const MIN_HZ: f32 = 70.0;
pub const MAX_HZ: f32 = 1100.0;

/// Voicing hysteresis: `d'` below this turns voicing on, above [`OFF_APERIODICITY`] off.
pub const ON_APERIODICITY: f32 = 0.25;
pub const OFF_APERIODICITY: f32 = 0.4;
/// Window RMS gates (of the low-passed signal), on and off: -68 and -74 dBFS. Only a floor under
/// which nothing is analysed (room noise, a closed mic); whether a sound is sung is decided by its
/// periodicity. Round 2 had -46/-52 dBFS, and quiet singers fell under it: on two of the user's
/// dry vocal takes (mean -46 and -40 dBFS) 20 % and 35 % of the clearly periodic, sung time was
/// called unvoiced - the voices then passed the unshifted input at the unvoiced level, and a held
/// key seemed not taken. Below -68 dBFS lie 1-4 % of the sung time; the takes' noise floor sits at
/// -90..-72 dBFS, and what is periodic down there (hum, bleed) lasts a few ms at most.
pub const GATE_ON: f32 = 0.000_398;
pub const GATE_OFF: f32 = 0.000_2;
/// A voiced estimate this many semitones away from the running one has to be as clearly periodic
/// as a fresh onset: at the end of a note, vocal fry and decaying breath give short, wrong but
/// "periodic enough" estimates.
const JUMP_SEMITONES: f32 = 3.0;

/// The real-time tracker.
pub struct Detector {
    factor: usize,
    phase: usize,
    lp: [Biquad; 2],
    dec: Vec<f32>,
    dmask: usize,
    dn: u64,
    hop: usize,
    since: usize,
    w: usize,
    tau_min: usize,
    tau_max: usize,
    frame: Vec<f32>,
    d: Vec<f32>,
    hist: [f32; 3],
    hist_len: usize,
    /// Current period in **full-rate** samples (meaningful while `voiced`).
    pub period: f32,
    pub voiced: bool,
    /// `d'` of the last analysis (0 = perfectly periodic).
    pub aperiodicity: f32,
    /// Window RMS of the low-passed signal at the last analysis.
    pub level: f32,
    /// The level gates, on and off ([`GATE_ON`], [`GATE_OFF`]); settable for measuring.
    pub gate_on: f32,
    pub gate_off: f32,
}

impl Detector {
    pub fn new(sample_rate: u32) -> Self {
        let factor = ((sample_rate as f32 / 12_000.0).round() as usize).max(1);
        let fd = sample_rate as f32 / factor as f32;
        let tau_min = (fd / MAX_HZ).floor().max(2.0) as usize;
        let tau_max = (fd / MIN_HZ).ceil() as usize;
        let w = (0.016 * fd).round() as usize;
        let len = (tau_max + w + 64).next_power_of_two();
        let cut = (fd * 0.22).min(3_000.0);
        let lp = Coeffs::low_pass(sample_rate, cut, std::f32::consts::FRAC_1_SQRT_2);
        Self {
            factor,
            phase: 0,
            lp: [Biquad::new(lp), Biquad::new(lp)],
            dec: vec![0.0; len],
            dmask: len - 1,
            dn: 0,
            hop: (0.0027 * fd).round().max(1.0) as usize,
            since: 0,
            w,
            tau_min,
            tau_max,
            frame: vec![0.0; tau_max + w],
            d: vec![0.0; tau_max + 2],
            hist: [0.0; 3],
            hist_len: 0,
            period: 0.0,
            voiced: false,
            aperiodicity: 1.0,
            level: 0.0,
            gate_on: GATE_ON,
            gate_off: GATE_OFF,
        }
    }

    /// Detection delay: the analysed window ends at the newest sample and is `w` long, so an
    /// estimate describes the signal around this many full-rate samples ago.
    pub fn centre_lag(&self) -> usize {
        self.w * self.factor / 2
    }

    pub fn reset(&mut self) {
        self.phase = 0;
        for b in &mut self.lp {
            b.reset();
        }
        self.dec.fill(0.0);
        self.dn = 0;
        self.since = 0;
        self.hist_len = 0;
        self.period = 0.0;
        self.voiced = false;
        self.aperiodicity = 1.0;
    }

    /// Feed one full-rate sample. Returns true when a new analysis was made.
    #[inline]
    pub fn push(&mut self, x: f32) -> bool {
        let a = self.lp[0].process(x);
        let y = self.lp[1].process(a);
        self.phase += 1;
        if self.phase < self.factor {
            return false;
        }
        self.phase = 0;
        self.dec[(self.dn as usize) & self.dmask] = y;
        self.dn += 1;
        self.since += 1;
        if self.since < self.hop || self.dn < (self.tau_max + self.w) as u64 {
            return false;
        }
        self.since = 0;
        self.analyse();
        true
    }

    fn analyse(&mut self) {
        let len = self.tau_max + self.w;
        let start = self.dn as usize - len;
        let mut sum = 0.0f32;
        for i in 0..len {
            let v = self.dec[(start + i) & self.dmask];
            self.frame[i] = v;
            if i >= self.tau_max {
                sum += v * v;
            }
        }
        let rms = (sum / self.w as f32).sqrt();
        self.level = rms;
        let gate = if self.voiced { self.gate_off } else { self.gate_on };
        let result = if rms < gate {
            None
        } else {
            yin(&self.frame, self.w, self.tau_min, self.tau_max, &mut self.d)
        };
        let Some((mut tau, mut ap)) = result else {
            self.voiced = false;
            self.aperiodicity = 1.0;
            self.hist_len = 0;
            return;
        };
        // Continuity: an octave jump against the running estimate needs to win clearly.
        if self.voiced && self.period > 0.0 {
            let prev = self.period / self.factor as f32;
            let ratio = tau / prev;
            let octave_jump = (ratio > 1.8 && ratio < 2.2) || (ratio > 0.45 && ratio < 0.55);
            if octave_jump {
                if let Some(m) = local_min(&self.d, prev, 0.08, self.tau_min, self.tau_max) {
                    if self.d[m] < ap + 0.1 && self.d[m] < OFF_APERIODICITY {
                        tau = refine(&self.d, m, self.tau_max);
                        ap = self.d[m];
                    }
                }
            }
        }
        self.aperiodicity = ap;
        let jump = self.voiced
            && self.period > 0.0
            && (12.0 * (tau * self.factor as f32 / self.period).log2()).abs() > JUMP_SEMITONES;
        let limit = if self.voiced && !jump { OFF_APERIODICITY } else { ON_APERIODICITY };
        if ap > limit {
            self.voiced = false;
            self.hist_len = 0;
            return;
        }
        let p = tau * self.factor as f32;
        if !self.voiced {
            self.hist = [p; 3];
            self.hist_len = 3;
        } else {
            self.hist = [self.hist[1], self.hist[2], p];
        }
        let mut sorted = self.hist;
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        self.period = sorted[1];
        self.voiced = true;
    }
}
