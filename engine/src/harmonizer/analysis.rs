//! Offline analysis and the quality measurements: pitch tracking and note segmentation of a
//! whole take, pitch accuracy of a rendered voice against what it aimed for, LPC spectral
//! envelopes and formants, and click detection. Control thread / CLI only - allocates freely.

use super::yin::yin;
use crate::engine::fx::biquad::{Biquad, Coeffs};

/// One analysis frame of [`track`].
#[derive(Clone, Copy, Debug)]
pub struct PitchFrame {
    /// Centre of the analysed window, seconds.
    pub time: f64,
    /// Detected fundamental, 0 = unvoiced or silent.
    pub hz: f32,
    pub aperiodicity: f32,
    pub rms: f32,
}

/// Low-pass and decimate to about `target` Hz. Returns the signal and the factor.
pub fn decimate(x: &[f32], sr: u32, target: f32) -> (Vec<f32>, usize) {
    let factor = ((sr as f32 / target).round() as usize).max(1);
    if factor == 1 {
        return (x.to_vec(), 1);
    }
    let fd = sr as f32 / factor as f32;
    let c = Coeffs::low_pass(sr, fd * 0.4, std::f32::consts::FRAC_1_SQRT_2);
    let mut a = Biquad::new(c);
    let mut b = Biquad::new(c);
    let mut out = Vec::with_capacity(x.len() / factor + 1);
    for (i, &v) in x.iter().enumerate() {
        let y = b.process(a.process(v));
        if i % factor == 0 {
            out.push(y);
        }
    }
    (out, factor)
}

/// YIN over a whole signal, every `hop_s` seconds, at 24 kHz with a 25 ms window; 70-1100 Hz.
pub fn track(x: &[f32], sr: u32, hop_s: f64) -> Vec<PitchFrame> {
    let (d, factor) = decimate(x, sr, 24_000.0);
    let fd = sr as f64 / factor as f64;
    let w = (0.025 * fd) as usize;
    let tau_max = (fd / 70.0) as usize;
    let tau_min = (fd / 1100.0) as usize;
    let hop = ((hop_s * fd) as usize).max(1);
    let mut scratch = vec![0.0f32; tau_max + 2];
    let mut frames = Vec::new();
    let mut end = tau_max + w;
    while end <= d.len() {
        let seg = &d[end - tau_max - w..end];
        let win = &seg[tau_max..];
        let rms = (win.iter().map(|v| v * v).sum::<f32>() / w as f32).sqrt();
        let time = (end - w / 2) as f64 / fd;
        let mut hz = 0.0;
        let mut ap = 1.0;
        if rms > 0.002 {
            if let Some((tau, a)) = yin(seg, w, tau_min, tau_max, &mut scratch) {
                ap = a;
                if a < 0.3 {
                    hz = (fd / tau as f64) as f32;
                }
            }
        }
        frames.push(PitchFrame { time, hz, aperiodicity: ap, rms });
        end += hop;
    }
    frames
}

/// A sung note found by [`segment_notes`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteSeg {
    pub start: f64,
    pub end: f64,
    pub note: u8,
}

/// Cut a pitch track into notes: median-smoothed, rounded to the nearest semitone with
/// hysteresis (a new note needs to be 0.7 semitones away for 30 ms), at least 60 ms long.
pub fn segment_notes(frames: &[PitchFrame]) -> Vec<NoteSeg> {
    let midi: Vec<f32> = frames
        .iter()
        .map(|f| if f.hz > 0.0 { super::hz_note(f.hz) } else { f32::NAN })
        .collect();
    // Median of 5 over voiced neighbours.
    let med: Vec<f32> = (0..midi.len())
        .map(|i| {
            if midi[i].is_nan() {
                return f32::NAN;
            }
            let mut v: Vec<f32> = midi[i.saturating_sub(2)..(i + 3).min(midi.len())]
                .iter()
                .copied()
                .filter(|m| !m.is_nan())
                .collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v[v.len() / 2]
        })
        .collect();
    let hop = if frames.len() > 1 { frames[1].time - frames[0].time } else { 0.01 };
    let confirm = (0.03 / hop).ceil() as usize;
    let mut out: Vec<NoteSeg> = Vec::new();
    let mut cur: Option<(u8, f64)> = None;
    let mut pending = 0usize;
    for (i, &m) in med.iter().enumerate() {
        let t = frames[i].time;
        if m.is_nan() {
            if let Some((n, s)) = cur.take() {
                out.push(NoteSeg { start: s, end: t, note: n });
            }
            pending = 0;
            continue;
        }
        let r = m.round().clamp(0.0, 127.0) as u8;
        match cur {
            None => cur = Some((r, t)),
            Some((n, s)) => {
                if (m - n as f32).abs() > 0.7 {
                    pending += 1;
                    if pending >= confirm {
                        let change = frames[i + 1 - confirm].time;
                        out.push(NoteSeg { start: s, end: change, note: n });
                        cur = Some((r, change));
                        pending = 0;
                    }
                } else {
                    pending = 0;
                }
            }
        }
    }
    if let Some((n, s)) = cur {
        out.push(NoteSeg { start: s, end: frames.last().map(|f| f.time).unwrap_or(s), note: n });
    }
    // Drop blips, then merge neighbours that ended up on the same note.
    out.retain(|s| s.end - s.start >= 0.06);
    let mut merged: Vec<NoteSeg> = Vec::new();
    for s in out {
        if let Some(last) = merged.last_mut() {
            if last.note == s.note && s.start - last.end < 0.05 {
                last.end = s.end;
                continue;
            }
        }
        merged.push(s);
    }
    merged
}

/// Pitch-class histogram of a track, weighted by level and duration.
pub fn pitch_class_histogram(frames: &[PitchFrame]) -> [f64; 12] {
    let mut h = [0.0f64; 12];
    for f in frames {
        if f.hz > 0.0 {
            let m = super::hz_note(f.hz).round() as i32;
            h[m.rem_euclid(12) as usize] += f.rms as f64;
        }
    }
    h
}

// ------------------------------------------------------------------- pitch accuracy

/// How closely a rendered voice hit what it aimed for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Accuracy {
    /// Frames compared (voice voiced, target steady, detector confident).
    pub frames: usize,
    pub median_abs_cents: f32,
    pub p90_abs_cents: f32,
    pub mean_cents: f32,
    /// Share of frames within ±10 / ±25 cents.
    pub within_10: f32,
    pub within_25: f32,
    /// Frames more than 300 cents off (octave or similar errors).
    pub gross: usize,
}

/// Compare `voice` (the voice's own output) with `target_hz` (per sample, as reported by the
/// harmonizer's tap: Hz of the grains, ≤ 0 where unvoiced or silent). Frames of 25 ms every
/// 10 ms; a frame counts when the target is voiced and steady within 30 cents over it.
pub fn pitch_accuracy(voice: &[f32], target_hz: &[f32], sr: u32) -> (Accuracy, Vec<f32>) {
    let frames = track(voice, sr, 0.01);
    let half = (0.0125 * sr as f64) as usize;
    let mut errs = Vec::new();
    let mut gross = 0;
    for f in &frames {
        let c = (f.time * sr as f64) as usize;
        if c < half || c + half >= target_hz.len() || f.rms < 0.003 {
            continue;
        }
        let win = &target_hz[c - half..c + half];
        if win.iter().any(|&t| t <= 0.0) {
            continue;
        }
        let lo = win.iter().cloned().fold(f32::MAX, f32::min);
        let hi = win.iter().cloned().fold(0.0, f32::max);
        if 1200.0 * (hi / lo).log2() > 30.0 {
            continue;
        }
        if f.hz <= 0.0 || f.aperiodicity > 0.2 {
            continue;
        }
        let mean_log = win.iter().map(|t| t.log2()).sum::<f32>() / win.len() as f32;
        let e = 1200.0 * (f.hz.log2() - mean_log);
        if e.abs() > 300.0 {
            gross += 1;
        }
        errs.push(e);
    }
    (summarise(&errs, gross), errs)
}

pub fn summarise(errs: &[f32], gross: usize) -> Accuracy {
    if errs.is_empty() {
        return Accuracy { gross, ..Default::default() };
    }
    let mut abs: Vec<f32> = errs.iter().map(|e| e.abs()).collect();
    abs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = abs.len();
    Accuracy {
        frames: n,
        median_abs_cents: abs[n / 2],
        p90_abs_cents: abs[(n * 9 / 10).min(n - 1)],
        mean_cents: errs.iter().sum::<f32>() / n as f32,
        within_10: abs.iter().filter(|&&a| a <= 10.0).count() as f32 / n as f32,
        within_25: abs.iter().filter(|&&a| a <= 25.0).count() as f32 / n as f32,
        gross,
    }
}

// ------------------------------------------------------------------- LPC / formants

/// LPC coefficients `a[0..=order]` (a[0] = 1) of a frame, by autocorrelation and
/// Levinson-Durbin. The frame is decimated to ~12 kHz, pre-emphasised and Hann-windowed first,
/// so the envelope covers 0-5 kHz (F1-F4 of a voice). Returns the coefficients and the rate.
pub fn lpc(frame: &[f32], sr: u32, order: usize) -> (Vec<f64>, f64) {
    let (d, factor) = decimate(frame, sr, 12_000.0);
    let fd = sr as f64 / factor as f64;
    // Skip the filter's settling at the start.
    let d = &d[d.len().min(8)..];
    let n = d.len();
    let mut x = vec![0.0f64; n];
    let mut prev = 0.0f64;
    for i in 0..n {
        let v = d[i] as f64;
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (n.max(2) - 1) as f64).cos();
        x[i] = (v - 0.9 * prev) * w;
        prev = v;
    }
    let mut r = vec![0.0f64; order + 1];
    for k in 0..=order {
        r[k] = (k..n).map(|i| x[i] * x[i - k]).sum();
    }
    r[0] *= 1.0 + 1e-6;
    if r[0] <= 0.0 {
        let mut a = vec![0.0; order + 1];
        a[0] = 1.0;
        return (a, fd);
    }
    let mut a = vec![0.0f64; order + 1];
    a[0] = 1.0;
    let mut e = r[0];
    for i in 1..=order {
        let mut acc = r[i];
        for j in 1..i {
            acc += a[j] * r[i - j];
        }
        let k = -acc / e;
        let prev = a.clone();
        for j in 1..i {
            a[j] = prev[j] + k * prev[i - j];
        }
        a[i] = k;
        e *= 1.0 - k * k;
        if e <= 0.0 {
            break;
        }
    }
    (a, fd)
}

/// The LPC envelope in dB at `hz`.
pub fn envelope_db(a: &[f64], rate: f64, hz: f64) -> f64 {
    let w = std::f64::consts::TAU * hz / rate;
    let (mut re, mut im) = (0.0, 0.0);
    for (k, &c) in a.iter().enumerate() {
        re += c * (w * k as f64).cos();
        im -= c * (w * k as f64).sin();
    }
    -10.0 * (re * re + im * im).max(1e-20).log10()
}

/// Peaks of the envelope between 200 Hz and 4 kHz (the first ones are F1, F2, ...).
pub fn formants(a: &[f64], rate: f64) -> Vec<f32> {
    let grid: Vec<f64> = (40..=800).map(|i| i as f64 * 5.0).collect();
    let env: Vec<f64> = grid.iter().map(|&f| envelope_db(a, rate, f)).collect();
    let mut peaks = Vec::new();
    for i in 1..env.len() - 1 {
        if env[i] > env[i - 1] && env[i] >= env[i + 1] {
            peaks.push(grid[i] as f32);
        }
    }
    peaks
}

/// Power-weighted mean frequency of the envelope between `lo` and `hi` Hz. Robust where peak
/// picking is not (F1 and F2 of an /a/ merge into one LPC peak): it moves with the formants.
pub fn envelope_centroid(a: &[f64], rate: f64, lo: f64, hi: f64) -> f64 {
    let (mut num, mut den) = (0.0, 0.0);
    let mut f = lo;
    while f <= hi {
        let p = 10f64.powf(envelope_db(a, rate, f) / 10.0);
        num += f * p;
        den += p;
        f += 5.0;
    }
    num / den.max(1e-30)
}

/// Level (dB) of the harmonics `k * f0`, k = 1.., up to `max_hz`, by a Hann-windowed DFT at
/// exactly those frequencies.
pub fn harmonic_levels_db(x: &[f32], sr: u32, f0: f64, max_hz: f64) -> Vec<(f64, f64)> {
    let n = x.len();
    let mut out = Vec::new();
    let mut k = 1;
    while k as f64 * f0 <= max_hz {
        let f = k as f64 * f0;
        let w = std::f64::consts::TAU * f / sr as f64;
        let (mut re, mut im) = (0.0, 0.0);
        for (i, &v) in x.iter().enumerate() {
            let win = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
            re += v as f64 * win * (w * i as f64).cos();
            im -= v as f64 * win * (w * i as f64).sin();
        }
        out.push((f, 10.0 * (re * re + im * im).max(1e-30).log10()));
        k += 1;
    }
    out
}

/// Formant check: how well a shifted frame's harmonics (at `f_out`) sit on the input frame's
/// spectral envelope. Returns the mean absolute deviation in dB (after removing the level
/// difference) under two hypotheses: formants kept (harmonic at f lies on E_in(f)) and formants
/// moved with the pitch like a naive resampling (E_in(f / ratio)). A formant-preserving shifter
/// has a much smaller first number. Harmonics between 200 Hz and 4 kHz.
pub fn formant_fit(input: &[f32], output: &[f32], sr: u32, f_out: f64, ratio: f64) -> (f64, f64) {
    let (a, rate) = lpc(input, sr, 14);
    let h: Vec<(f64, f64)> = harmonic_levels_db(output, sr, f_out, 4000.0)
        .into_iter()
        .filter(|(f, _)| *f >= 200.0)
        .collect();
    let fit = |shift: f64| {
        let d: Vec<f64> = h.iter().map(|(f, l)| l - envelope_db(&a, rate, f / shift)).collect();
        let m = d.iter().sum::<f64>() / d.len().max(1) as f64;
        d.iter().map(|v| (v - m).abs()).sum::<f64>() / d.len().max(1) as f64
    };
    (fit(1.0), fit(ratio))
}

/// Mean absolute difference of two envelopes over 200 Hz - 4 kHz, in dB, after removing the
/// difference of their mean levels (a louder copy is not a different timbre).
pub fn envelope_distance_db(a: &[f64], ra: f64, b: &[f64], rb: f64) -> f64 {
    let grid: Vec<f64> = (40..=800).map(|i| i as f64 * 5.0).collect();
    let ea: Vec<f64> = grid.iter().map(|&f| envelope_db(a, ra, f)).collect();
    let eb: Vec<f64> = grid.iter().map(|&f| envelope_db(b, rb, f)).collect();
    let ma = ea.iter().sum::<f64>() / ea.len() as f64;
    let mb = eb.iter().sum::<f64>() / eb.len() as f64;
    ea.iter().zip(&eb).map(|(x, y)| ((x - ma) - (y - mb)).abs()).sum::<f64>() / ea.len() as f64
}

/// Resample by linear interpolation so every frequency is multiplied by `ratio` (the naive
/// pitch shift that moves the formants with the pitch). For comparison in the formant check.
pub fn naive_shift(x: &[f32], ratio: f64) -> Vec<f32> {
    let n = (x.len() as f64 / ratio) as usize;
    (0..n)
        .map(|i| {
            let p = i as f64 * ratio;
            let j = p as usize;
            let f = (p - j as f64) as f32;
            let a = x[j.min(x.len() - 1)];
            let b = x[(j + 1).min(x.len() - 1)];
            a + (b - a) * f
        })
        .collect()
}

// ------------------------------------------------------------------- clicks

/// Largest sample-to-sample step.
pub fn max_jump(x: &[f32]) -> f32 {
    x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
}

/// Click detector: energy of the second difference (a click is broadband, the second difference
/// lifts its top end) per 2 ms frame, against the median of the surrounding 200 ms. Returns the
/// number of frames more than 10x (10 dB) over their neighbourhood and the largest ratio.
/// Frames quieter than -70 dBFS are ignored.
pub fn hf_spikes(x: &[f32], sr: u32) -> (usize, f32) {
    let fl = (0.002 * sr as f32) as usize;
    let n = x.len() / fl;
    let mut e = vec![0.0f32; n];
    for (k, ek) in e.iter_mut().enumerate() {
        let mut acc = 0.0;
        for i in k * fl..(k + 1) * fl {
            if i >= 2 {
                let d = x[i] - 2.0 * x[i - 1] + x[i - 2];
                acc += d * d;
            }
        }
        *ek = acc / fl as f32;
    }
    let mut count = 0;
    let mut worst = 0.0f32;
    let mut buf = Vec::with_capacity(101);
    for k in 0..n {
        if e[k] < 1e-7 {
            continue;
        }
        buf.clear();
        buf.extend_from_slice(&e[k.saturating_sub(50)..(k + 51).min(n)]);
        buf.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let med = buf[buf.len() / 2].max(1e-9);
        let ratio = e[k] / med;
        worst = worst.max(ratio);
        if ratio > 10.0 {
            count += 1;
        }
    }
    (count, worst)
}

/// Per 2 ms frame: HF energy (second difference) against the median of the surrounding 200 ms.
fn spike_ratios(x: &[f32], sr: u32) -> Vec<f32> {
    let fl = (0.002 * sr as f32) as usize;
    let n = x.len() / fl;
    let e: Vec<f32> = (0..n)
        .map(|k| {
            let mut acc = 0.0;
            for i in (k * fl).max(2)..(k + 1) * fl {
                let d = x[i] - 2.0 * x[i - 1] + x[i - 2];
                acc += d * d;
            }
            acc / fl as f32
        })
        .collect();
    let mut buf = Vec::with_capacity(101);
    (0..n)
        .map(|k| {
            if e[k] < 1e-7 {
                return 0.0;
            }
            buf.clear();
            buf.extend_from_slice(&e[k.saturating_sub(50)..(k + 51).min(n)]);
            buf.sort_by(|a, b| a.partial_cmp(b).unwrap());
            e[k] / buf[buf.len() / 2].max(1e-9)
        })
        .collect()
}

/// Clicks the processing made: 2 ms frames of `out` more than 10x over their neighbourhood in
/// HF energy where `reference` (the input, time-aligned) has no such jump within ±6 ms. A sung
/// "t" is a spike in both; a splice click only in the output. Returns the times (s).
/// `max_lag_s`: how much later than the input the output may carry the same event (the voices'
/// timing humanisation delays them).
pub fn new_spikes(out: &[f32], reference: &[f32], sr: u32, max_lag_s: f64) -> Vec<f64> {
    let a = spike_ratios(out, sr);
    let b = spike_ratios(reference, sr);
    let lag = (max_lag_s / 0.002).ceil() as usize;
    let mut times = Vec::new();
    for k in 0..a.len().min(b.len()) {
        if a[k] > 10.0 {
            let near = b[k.saturating_sub(3 + lag)..(k + 4).min(b.len())].iter().cloned().fold(0.0, f32::max);
            if near < 3.0 {
                times.push(k as f64 * 0.002);
            }
        }
    }
    times
}

/// How the singer is tuned against the 12-TET grid (A = 440 Hz), from steady voiced frames
/// (five neighbours within 15 cents, aperiodicity < 0.15).
#[derive(Clone, Debug, Default)]
pub struct SingerTuning {
    pub frames: usize,
    /// Circular mean of the deviation from the nearest semitone, cents (-50..50).
    pub offset_cents: f32,
    /// Spread of the per-frame deviation around that mean: median and p90 of |dev - offset|.
    pub median_spread: f32,
    pub p90_spread: f32,
    /// The same per 5 s window: (start s, offset c, frames).
    pub windows: Vec<(f64, f32, usize)>,
}

fn circular_cents(v: &[f32]) -> f32 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for &x in v {
        let a = x as f64 / 100.0 * std::f64::consts::TAU;
        s += a.sin();
        c += a.cos();
    }
    (s.atan2(c) / std::f64::consts::TAU * 100.0) as f32
}

fn wrap_cents(c: f32) -> f32 {
    (c + 50.0).rem_euclid(100.0) - 50.0
}

pub fn singer_tuning(frames: &[PitchFrame]) -> SingerTuning {
    let mut devs = Vec::new();
    let mut per_win: Vec<Vec<f32>> = Vec::new();
    for i in 2..frames.len().saturating_sub(2) {
        let w = &frames[i - 2..=i + 2];
        if !w.iter().all(|f| f.hz > 0.0 && f.aperiodicity < 0.15) {
            continue;
        }
        let m: Vec<f32> = w.iter().map(|f| super::hz_note(f.hz)).collect();
        let hi = m.iter().cloned().fold(f32::MIN, f32::max);
        let lo = m.iter().cloned().fold(f32::MAX, f32::min);
        if hi - lo < 0.15 {
            let d = (m[2] - m[2].round()) * 100.0;
            devs.push(d);
            let k = (frames[i].time / 5.0) as usize;
            if per_win.len() <= k {
                per_win.resize(k + 1, Vec::new());
            }
            per_win[k].push(d);
        }
    }
    if devs.is_empty() {
        return SingerTuning::default();
    }
    let offset = circular_cents(&devs);
    let mut spread: Vec<f32> = devs.iter().map(|d| wrap_cents(d - offset).abs()).collect();
    spread.sort_by(|a, b| a.partial_cmp(b).unwrap());
    SingerTuning {
        frames: devs.len(),
        offset_cents: offset,
        median_spread: spread[spread.len() / 2],
        p90_spread: spread[spread.len() * 9 / 10],
        windows: per_win
            .iter()
            .enumerate()
            .filter(|(_, w)| w.len() >= 20)
            .map(|(k, w)| (k as f64 * 5.0, circular_cents(w), w.len()))
            .collect(),
    }
}

/// Harmony measured from the audio alone (no targets): pitches of the lead and of every voice by
/// YIN, compared frame by frame. This is the check that hears "out of tune": a voice exactly on
/// its equal-tempered note still beats against a lead that is 30 cents off.
#[derive(Clone, Copy, Debug, Default)]
pub struct IntervalStats {
    /// Voice frames (or voice-pair frames) compared.
    pub pairs: usize,
    /// |interval - nearest whole semitone|, cents: median, p90, share over 15 cents.
    pub median_mistune: f32,
    pub p90_mistune: f32,
    pub over_15c: f32,
    /// Share of pairs a minor second / major seventh (mod 12: 1 or 11) or tritone (6) apart.
    pub seconds_sevenths: f32,
    pub tritones: f32,
}

fn interval_stats(cents: &[f32]) -> IntervalStats {
    if cents.is_empty() {
        return IntervalStats::default();
    }
    let mut mis: Vec<f32> = cents.iter().map(|c| wrap_cents(*c).abs()).collect();
    mis.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = cents.len() as f32;
    let class = |c: &f32| ((c / 100.0).round() as i32).rem_euclid(12);
    IntervalStats {
        pairs: cents.len(),
        median_mistune: mis[mis.len() / 2],
        p90_mistune: mis[mis.len() * 9 / 10],
        over_15c: mis.iter().filter(|m| **m > 15.0).count() as f32 / n,
        seconds_sevenths: cents.iter().filter(|c| matches!(class(c), 1 | 11)).count() as f32 / n,
        tritones: cents.iter().filter(|c| class(c) == 6).count() as f32 / n,
    }
}

/// Lead against each voice, and every voice against every other, from the audio. `lead` and
/// `voices` are time-aligned signals of the same length. Returns (lead-vs-voice, voice-vs-voice).
pub fn harmony_check(lead: &[f32], voices: &[Vec<f32>], sr: u32) -> (IntervalStats, IntervalStats) {
    let (lv, vv, _) = harmony_check_steady(lead, voices, sr);
    (lv, vv)
}

/// [`harmony_check`] plus lead-vs-voice on frames where the lead holds still (five neighbouring
/// frames within 15 cents) - sustained notes, where beating is heard most.
pub fn harmony_check_steady(lead: &[f32], voices: &[Vec<f32>], sr: u32) -> (IntervalStats, IntervalStats, IntervalStats) {
    let ok = |f: &PitchFrame| f.hz > 0.0 && f.aperiodicity < 0.2 && f.rms > 0.003;
    let lt = track(lead, sr, 0.01);
    let vt: Vec<Vec<PitchFrame>> = voices.iter().map(|v| track(v, sr, 0.01)).collect();
    let steady = |i: usize| {
        i >= 2 && i + 2 < lt.len() && {
            let w = &lt[i - 2..=i + 2];
            w.iter().all(|f| ok(f)) && {
                let m: Vec<f32> = w.iter().map(|f| super::hz_note(f.hz)).collect();
                m.iter().cloned().fold(f32::MIN, f32::max) - m.iter().cloned().fold(f32::MAX, f32::min) < 0.15
            }
        }
    };
    let mut lv = Vec::new();
    let mut ls = Vec::new();
    let mut vv = Vec::new();
    for i in 0..lt.len() {
        let sounding: Vec<f32> = vt.iter().filter_map(|t| t.get(i).filter(|f| ok(f)).map(|f| f.hz)).collect();
        if ok(&lt[i]) {
            let st = steady(i);
            for &v in &sounding {
                let c = 1200.0 * (v / lt[i].hz).log2();
                lv.push(c);
                if st {
                    ls.push(c);
                }
            }
        }
        for a in 0..sounding.len() {
            for b in a + 1..sounding.len() {
                vv.push(1200.0 * (sounding[a] / sounding[b]).log2());
            }
        }
    }
    (interval_stats(&lv), interval_stats(&vv), interval_stats(&ls))
}

/// Integrated loudness (ITU-R BS.1770-4, LUFS) of a stereo pair: K-weighting (high shelf +4 dB
/// at ~1.7 kHz, high-pass at ~38 Hz; coefficients computed for the rate), 400 ms blocks with
/// 75 % overlap, absolute gate -70 LUFS, relative gate -10 LU.
pub fn lufs(l: &[f32], r: &[f32], sr: u32) -> f64 {
    let fs = sr as f64;
    // Pre-filter (shelf), per BS.1770 / libebur128 derivation.
    let (f0, g, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10f64.powf(g / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = [
        (vh + vb * k / q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / q + k * k) / a0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / q + k * k) / a0,
    ];
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let hp = [1.0, -2.0, 1.0, 2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];
    let weight = |x: &[f32]| -> Vec<f64> {
        let mut out = Vec::with_capacity(x.len());
        let (mut s1, mut s2, mut h1, mut h2) = ([0.0f64; 2], [0.0f64; 2], [0.0f64; 2], [0.0f64; 2]);
        for &v in x {
            let v = v as f64;
            let y = shelf[0] * v + shelf[1] * s1[0] + shelf[2] * s1[1] - shelf[3] * s2[0] - shelf[4] * s2[1];
            s1 = [v, s1[0]];
            s2 = [y, s2[0]];
            let z = hp[0] * y + hp[1] * h1[0] + hp[2] * h1[1] - hp[3] * h2[0] - hp[4] * h2[1];
            h1 = [y, h1[0]];
            h2 = [z, h2[0]];
            out.push(z);
        }
        out
    };
    let (wl, wr) = (weight(l), weight(r));
    let block = (0.4 * fs) as usize;
    let hop = block / 4;
    let mut powers = Vec::new();
    let mut p = 0;
    while p + block <= wl.len() {
        let e: f64 = (p..p + block).map(|i| wl[i] * wl[i] + wr[i] * wr[i]).sum::<f64>() / block as f64;
        powers.push(e);
        p += hop;
    }
    let loud = |e: f64| -0.691 + 10.0 * e.max(1e-20).log10();
    let gated: Vec<f64> = powers.iter().copied().filter(|&e| loud(e) > -70.0).collect();
    if gated.is_empty() {
        return -70.0;
    }
    let rel = loud(gated.iter().sum::<f64>() / gated.len() as f64) - 10.0;
    let fin: Vec<f64> = gated.into_iter().filter(|&e| loud(e) > rel).collect();
    loud(fin.iter().sum::<f64>() / fin.len().max(1) as f64)
}

/// True peak (dBTP) by 4x oversampling with a windowed-sinc interpolator (32 taps per phase).
pub fn true_peak_db(x: &[f32]) -> f64 {
    const TAPS: i64 = 16;
    let mut peak = 0.0f64;
    for &v in x {
        peak = peak.max((v as f64).abs());
    }
    for i in 0..x.len() as i64 {
        for ph in 1..4 {
            let t = ph as f64 / 4.0;
            let mut acc = 0.0f64;
            for k in -TAPS + 1..=TAPS {
                let j = i + k;
                if j < 0 || j >= x.len() as i64 {
                    continue;
                }
                let d = k as f64 - t;
                let sinc = if d.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d) };
                let w = 0.5 + 0.5 * (std::f64::consts::PI * d / TAPS as f64).cos();
                acc += x[j as usize] as f64 * sinc * w;
            }
            peak = peak.max(acc.abs());
        }
    }
    20.0 * peak.max(1e-12).log10()
}

pub fn rms(x: &[f32]) -> f32 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>() / x.len() as f64).sqrt() as f32
}
