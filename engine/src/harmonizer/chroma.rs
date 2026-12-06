//! Chords from accompaniment audio: chroma (energy per pitch class) per stretch of time,
//! matched against chord templates. Offline only.
//!
//! An 8192-point FFT (5.9 Hz bins at 48 kHz, enough to separate semitones down to ~100 Hz) every
//! 4096 samples; each bin between 55 Hz and 2.5 kHz adds its magnitude to the pitch class it is
//! nearest to (bins far from any semitone are ignored). Below 250 Hz a separate "bass" chroma is
//! kept: the root of a chord is most often its lowest note. A stretch's chord is the triad (or
//! seventh, when the seventh is clearly there) whose template has the highest cosine similarity
//! with the stretch's summed chroma, plus a bonus for its root in the bass.

use super::theory::{Chord, Quality};

/// In-place radix-2 complex FFT. `re.len()` must be a power of two.
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -std::f64::consts::TAU / len as f64;
        let (wr, wi) = (ang.cos() as f32, ang.sin() as f32);
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
}

pub type Chroma = [f32; 12];

/// Treble and bass chroma per frame; frame `k` covers samples `k*hop .. k*hop + 8192`.
pub struct Chromagram {
    pub hop: usize,
    pub sample_rate: u32,
    pub treble: Vec<Chroma>,
    pub bass: Vec<Chroma>,
}

pub fn chromagram(x: &[f32], sr: u32) -> Chromagram {
    const N: usize = 8192;
    let hop = N / 2;
    let window: Vec<f32> =
        (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
    // Per bin: pitch class and whether it is in the bass, or none.
    let map: Vec<Option<(usize, bool)>> = (0..N / 2)
        .map(|b| {
            let hz = b as f32 * sr as f32 / N as f32;
            if !(55.0..=2500.0).contains(&hz) {
                return None;
            }
            let m = super::hz_note(hz);
            if (m - m.round()).abs() > 0.35 {
                return None;
            }
            Some(((m.round() as i32).rem_euclid(12) as usize, hz < 250.0))
        })
        .collect();
    let mut re = vec![0.0f32; N];
    let mut im = vec![0.0f32; N];
    let mut treble = Vec::new();
    let mut bass = Vec::new();
    let mut start = 0;
    while start + N <= x.len().max(N) {
        for i in 0..N {
            re[i] = x.get(start + i).copied().unwrap_or(0.0) * window[i];
            im[i] = 0.0;
        }
        fft(&mut re, &mut im);
        let mut t = [0.0f32; 12];
        let mut b = [0.0f32; 12];
        for (k, m) in map.iter().enumerate() {
            if let Some((pc, is_bass)) = *m {
                let mag = (re[k] * re[k] + im[k] * im[k]).sqrt();
                if is_bass {
                    b[pc] += mag;
                } else {
                    t[pc] += mag;
                }
            }
        }
        treble.push(t);
        bass.push(b);
        start += hop;
        if start + N > x.len() {
            break;
        }
    }
    Chromagram { hop, sample_rate: sr, treble, bass }
}

impl Chromagram {
    /// Summed treble and bass chroma of the frames whose centre lies in `from..to` seconds.
    pub fn sum(&self, from: f64, to: f64) -> (Chroma, Chroma, f32) {
        let mut t = [0.0f32; 12];
        let mut b = [0.0f32; 12];
        let mut energy = 0.0;
        for k in 0..self.treble.len() {
            let centre = (k * self.hop + 4096) as f64 / self.sample_rate as f64;
            if centre >= from && centre < to {
                for i in 0..12 {
                    t[i] += self.treble[k][i];
                    b[i] += self.bass[k][i];
                    energy += self.treble[k][i] + self.bass[k][i];
                }
            }
        }
        (t, b, energy)
    }
}

const CANDIDATES: [Quality; 5] = [Quality::Major, Quality::Minor, Quality::Dom7, Quality::Min7, Quality::Maj7];

/// The best chord for a stretch's chroma, with its score (0..~1.3).
pub fn best_chord(treble: &Chroma, bass: &Chroma) -> (Chord, f32) {
    let norm = |c: &Chroma| c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-12);
    let nt = norm(treble);
    let bsum = bass.iter().sum::<f32>().max(1e-12);
    // Combined chroma: the bass counts as well (it plays chord tones too).
    let mut both = *treble;
    for i in 0..12 {
        both[i] = treble[i] / nt + 0.5 * bass[i] / bsum;
    }
    let nb = norm(&both);
    let mut best = (Chord { root: 0, quality: Quality::Major, bass: None }, f32::MIN);
    for root in 0..12u8 {
        for q in CANDIDATES {
            let c = Chord { root, quality: q, bass: None };
            let pcs = c.pcs();
            let mut dot = 0.0;
            for &pc in &pcs {
                dot += both[pc as usize];
            }
            // Cosine against a template with equal weights; sevenths must earn their extra note.
            let mut score = dot / (nb * (pcs.len() as f32).sqrt());
            if pcs.len() == 4 {
                score -= 0.06;
            }
            score += 0.25 * bass[root as usize] / bsum;
            if score > best.1 {
                best = (c, score);
            }
        }
    }
    best
}

/// One detected chord stretch.
#[derive(Clone, Debug)]
pub struct Detected {
    pub start: f64,
    pub end: f64,
    pub chord: Option<Chord>,
    pub score: f32,
}

/// Chords for consecutive stretches `bounds[i]..bounds[i+1]` (seconds). A stretch is split in
/// two halves when both halves clearly prefer different chords than the whole (score 0.08
/// better each); silent stretches get no chord.
pub fn detect(gram: &Chromagram, bounds: &[f64]) -> Vec<Detected> {
    let mut out = Vec::new();
    let total: f32 = gram.treble.iter().flat_map(|c| c.iter()).sum::<f32>()
        + gram.bass.iter().flat_map(|c| c.iter()).sum::<f32>();
    let per_frame = total / gram.treble.len().max(1) as f32;
    let frame_s = gram.hop as f64 / gram.sample_rate as f64;
    for w in bounds.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (t, bs, e) = gram.sum(a, b);
        let frames = ((b - a) / frame_s).max(1.0) as f32;
        if e / frames < 0.05 * per_frame {
            out.push(Detected { start: a, end: b, chord: None, score: 0.0 });
            continue;
        }
        let (whole, ws) = best_chord(&t, &bs);
        let mid = 0.5 * (a + b);
        let (t1, b1, _) = gram.sum(a, mid);
        let (t2, b2, _) = gram.sum(mid, b);
        let (c1, s1) = best_chord(&t1, &b1);
        let (c2, s2) = best_chord(&t2, &b2);
        let score_of = |c: &Chord, t: &Chroma, b: &Chroma| {
            // Score of a given chord on a stretch (same formula as best_chord).
            let (bc, bsc) = best_chord(t, b);
            if bc == *c { bsc } else { bsc - 0.1 }
        };
        let w1 = score_of(&whole, &t1, &b1);
        let w2 = score_of(&whole, &t2, &b2);
        if c1 != c2 && s1 > w1 + 0.08 - 0.1 * (c1 == whole) as i32 as f32 && s2 > w2 + 0.08 - 0.1 * (c2 == whole) as i32 as f32 {
            out.push(Detected { start: a, end: mid, chord: Some(c1), score: s1 });
            out.push(Detected { start: mid, end: b, chord: Some(c2), score: s2 });
        } else {
            out.push(Detected { start: a, end: b, chord: Some(whole), score: ws });
        }
    }
    out
}

/// Key from a chromagram (all frames summed), Krumhansl-Kessler.
pub fn key_of(gram: &Chromagram) -> (super::theory::Key, f64) {
    let (t, b, _) = gram.sum(f64::MIN, f64::MAX);
    let h: [f64; 12] = std::array::from_fn(|i| (t[i] + 0.5 * b[i]) as f64);
    super::theory::detect_key(&h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(notes: &[u8], seconds: f32, sr: u32) -> Vec<f32> {
        let n = (seconds * sr as f32) as usize;
        (0..n)
            .map(|i| {
                let t = i as f32 / sr as f32;
                notes
                    .iter()
                    .map(|&m| {
                        let f = crate::harmonizer::note_hz(m as f32);
                        // A few harmonics, like an instrument.
                        (1..4).map(|h| (std::f32::consts::TAU * f * h as f32 * t).sin() / h as f32).sum::<f32>()
                    })
                    .sum::<f32>()
                    * 0.1
            })
            .collect()
    }

    #[test]
    fn fft_finds_a_sine() {
        let n = 1024;
        let mut re: Vec<f32> = (0..n).map(|i| (std::f32::consts::TAU * 50.0 * i as f32 / n as f32).sin()).collect();
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im);
        let mags: Vec<f32> = (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
        let peak = (0..n / 2).max_by(|&a, &b| mags[a].partial_cmp(&mags[b]).unwrap()).unwrap();
        assert_eq!(peak, 50);
        assert!((mags[50] - n as f32 / 2.0).abs() < 1.0);
    }

    #[test]
    fn chords_of_synthetic_accompaniment_are_found() {
        let sr = 48_000;
        let mut x = Vec::new();
        // Am, F, C, G - root in the bass.
        for notes in [[45u8, 57, 60, 64], [41, 57, 60, 65], [48, 55, 60, 64], [43, 55, 59, 62]] {
            x.extend(tones(&notes, 2.0, sr));
        }
        let gram = chromagram(&x, sr);
        let found = detect(&gram, &[0.0, 2.0, 4.0, 6.0, 8.0]);
        let names: Vec<String> = found.iter().map(|d| d.chord.map(|c| c.name()).unwrap_or("N".into())).collect();
        assert_eq!(names, vec!["Am", "F", "C", "G"]);
    }
}
