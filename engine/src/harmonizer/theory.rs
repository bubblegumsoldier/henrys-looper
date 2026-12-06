//! Keys, chords and voicings: turning a chord source into the notes the voices sing.

const NAMES: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

pub fn pc_name(pc: u8) -> &'static str {
    NAMES[pc as usize % 12]
}

pub fn note_name(n: u8) -> String {
    format!("{}{}", pc_name(n % 12), n as i32 / 12 - 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Major,
    Minor,
    Dim,
    Aug,
    Sus2,
    Sus4,
    Dom7,
    Maj7,
    Min7,
    Power,
}

impl Quality {
    fn intervals(self) -> &'static [u8] {
        match self {
            Quality::Major => &[0, 4, 7],
            Quality::Minor => &[0, 3, 7],
            Quality::Dim => &[0, 3, 6],
            Quality::Aug => &[0, 4, 8],
            Quality::Sus2 => &[0, 2, 7],
            Quality::Sus4 => &[0, 5, 7],
            Quality::Dom7 => &[0, 4, 7, 10],
            Quality::Maj7 => &[0, 4, 7, 11],
            Quality::Min7 => &[0, 3, 7, 10],
            Quality::Power => &[0, 7],
        }
    }
    fn suffix(self) -> &'static str {
        match self {
            Quality::Major => "",
            Quality::Minor => "m",
            Quality::Dim => "dim",
            Quality::Aug => "aug",
            Quality::Sus2 => "sus2",
            Quality::Sus4 => "sus4",
            Quality::Dom7 => "7",
            Quality::Maj7 => "maj7",
            Quality::Min7 => "m7",
            Quality::Power => "5",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub root: u8,
    pub quality: Quality,
    pub bass: Option<u8>,
}

impl Chord {
    pub fn pcs(&self) -> Vec<u8> {
        self.quality.intervals().iter().map(|i| (self.root + i) % 12).collect()
    }
    pub fn name(&self) -> String {
        let mut s = format!("{}{}", pc_name(self.root), self.quality.suffix());
        if let Some(b) = self.bass {
            s.push('/');
            s.push_str(pc_name(b));
        }
        s
    }
}

/// Parse a pitch class name: C, C#, Db, ... (also H for B, as on German sheets).
pub fn parse_pc(s: &str) -> Option<(u8, usize)> {
    let mut chars = s.chars();
    let base = match chars.next()?.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' | 'H' => 11,
        _ => return None,
    };
    let mut pc = base as i32;
    let mut used = 1;
    for c in chars {
        match c {
            '#' | '♯' => pc += 1,
            'b' | '♭' => pc -= 1,
            _ => break,
        }
        used += c.len_utf8();
    }
    Some((pc.rem_euclid(12) as u8, used))
}

/// Parse a chord symbol: `Am`, `F`, `C#m7`, `Bbmaj7`, `Gsus4`, `D/F#`, `E5`, `Cdim`. `N` or `-`
/// is "no chord" (`Ok(None)`).
pub fn parse_chord(s: &str) -> Result<Option<Chord>, String> {
    let s = s.trim();
    if s == "N" || s == "-" || s.eq_ignore_ascii_case("nc") {
        return Ok(None);
    }
    let (main, bass) = match s.split_once('/') {
        Some((m, b)) => {
            let (pc, used) = parse_pc(b).ok_or_else(|| format!("bad bass note in '{s}'"))?;
            if used != b.len() {
                return Err(format!("bad bass note in '{s}'"));
            }
            (m, Some(pc))
        }
        None => (s, None),
    };
    let (root, used) = parse_pc(main).ok_or_else(|| format!("bad chord '{s}'"))?;
    let rest = &main[used..];
    let quality = match rest {
        "" | "maj" | "M" => Quality::Major,
        "m" | "min" | "-" => Quality::Minor,
        "dim" | "°" | "o" => Quality::Dim,
        "aug" | "+" => Quality::Aug,
        "sus2" => Quality::Sus2,
        "sus4" | "sus" => Quality::Sus4,
        "7" => Quality::Dom7,
        "maj7" | "M7" | "Δ" | "j7" => Quality::Maj7,
        "m7" | "min7" | "-7" => Quality::Min7,
        "5" => Quality::Power,
        "add9" | "6" | "9" => Quality::Major,
        "m6" | "m9" | "madd9" => Quality::Minor,
        _ => return Err(format!("unknown chord quality '{rest}' in '{s}'")),
    };
    Ok(Some(Chord { root, quality, bass }))
}

// ------------------------------------------------------------------- keys

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub tonic: u8,
    pub minor: bool,
}

impl Key {
    pub fn name(&self) -> String {
        format!("{} {}", pc_name(self.tonic), if self.minor { "minor" } else { "major" })
    }
    /// The seven scale pitch classes (natural minor for minor keys).
    pub fn scale(&self) -> [u8; 7] {
        let steps: [u8; 7] = if self.minor { [0, 2, 3, 5, 7, 8, 10] } else { [0, 2, 4, 5, 7, 9, 11] };
        steps.map(|s| (self.tonic + s) % 12)
    }
}

// Krumhansl-Kessler key profiles.
const MAJOR_PROFILE: [f64; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
const MINOR_PROFILE: [f64; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];

fn correlate(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let ma = a.iter().sum::<f64>() / 12.0;
    let mb = b.iter().sum::<f64>() / 12.0;
    let (mut n, mut da, mut db) = (0.0, 0.0, 0.0);
    for i in 0..12 {
        n += (a[i] - ma) * (b[i] - mb);
        da += (a[i] - ma).powi(2);
        db += (b[i] - mb).powi(2);
    }
    n / (da * db).sqrt().max(1e-12)
}

/// The best key for a pitch-class histogram, with its score. See [`rank_keys`].
pub fn detect_key(hist: &[f64; 12]) -> (Key, f64) {
    rank_keys(hist)[0]
}

/// All 24 keys, best first. Score = correlation with the Krumhansl-Kessler profile minus twice
/// the share of the histogram outside the key's scale. The profile alone over-rewards a melody
/// that dwells on one note (a tune in D major that sits on F# comes out "F# minor", whose G#
/// clashes with every G the song has); for diatonic harmony the scale's notes are what matter.
pub fn rank_keys(hist: &[f64; 12]) -> Vec<(Key, f64)> {
    let total: f64 = hist.iter().sum::<f64>().max(1e-12);
    let mut all = Vec::with_capacity(24);
    for tonic in 0..12u8 {
        for minor in [false, true] {
            let key = Key { tonic, minor };
            let prof = if minor { &MINOR_PROFILE } else { &MAJOR_PROFILE };
            let rotated: [f64; 12] = std::array::from_fn(|i| prof[(i + 12 - tonic as usize) % 12]);
            let scale = key.scale();
            let outside: f64 = (0..12u8).filter(|pc| !scale.contains(pc)).map(|pc| hist[pc as usize]).sum();
            all.push((key, correlate(hist, &rotated) - 2.0 * outside / total));
        }
    }
    all.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    all
}

/// Parse "D major", "Bm", "F# minor", "Eb".
pub fn parse_key(s: &str) -> Result<Key, String> {
    let s = s.trim();
    let (tonic, used) = parse_pc(s).ok_or_else(|| format!("bad key '{s}'"))?;
    let rest = s[used..].trim().to_ascii_lowercase();
    let minor = match rest.as_str() {
        "" | "major" | "maj" | "dur" => false,
        "m" | "minor" | "min" | "moll" => true,
        _ => return Err(format!("bad key '{s}' (e.g. \"D major\", \"Bm\")")),
    };
    Ok(Key { tonic, minor })
}

/// Diatonic harmony for one sung note: the voices a third above, a fifth above (a sixth when
/// the fifth would be diminished), a third below and a sixth below, in that order, `count` of
/// them. A sung note outside the scale is harmonised as its nearest scale tone.
pub fn diatonic_voices(key: &Key, sung: u8, count: usize) -> Vec<u8> {
    let scale = key.scale();
    let pc = sung % 12;
    // Degree of the nearest scale tone (ties go down).
    let (degree, offset) = (0..7)
        .map(|d| {
            let diff = (pc as i32 - scale[d] as i32 + 18).rem_euclid(12) - 6;
            (d, diff)
        })
        .min_by_key(|&(_, diff)| (diff.abs(), diff < 0))
        .unwrap();
    let base = sung as i32 - offset;
    // Walk the scale up or down from the sung note's degree.
    let walk = |steps: i32| -> i32 {
        let mut p = base;
        let mut d = degree as i32;
        if steps > 0 {
            for _ in 0..steps {
                let next = (d + 1).rem_euclid(7);
                let mut up = scale[next as usize] as i32 - scale[d.rem_euclid(7) as usize] as i32;
                if up <= 0 {
                    up += 12;
                }
                p += up;
                d = next;
            }
        } else {
            for _ in 0..(-steps) {
                let prev = (d - 1).rem_euclid(7);
                let mut down = scale[d.rem_euclid(7) as usize] as i32 - scale[prev as usize] as i32;
                if down <= 0 {
                    down += 12;
                }
                p -= down;
                d = prev;
            }
        }
        p
    };
    let third_up = walk(2);
    let fifth_up = {
        let f = walk(4);
        if f - base == 6 { walk(5) } else { f }
    };
    let third_down = walk(-2);
    let sixth_down = walk(-5);
    [third_up, fifth_up, third_down, sixth_down]
        .into_iter()
        .take(count)
        .map(|p| p.clamp(0, 127) as u8)
        .collect()
}

// ------------------------------------------------------------------- voicing

/// Choose `count` chord tones for the voices around the sung note: close to the lead (a little
/// above it by preference), no unison or second against the lead, distinct pitch classes where
/// possible, and as little movement as possible against `prev` (smooth voice leading).
pub fn voice_chord(pcs: &[u8], sung: u8, prev: &[u8], count: usize, range: (u8, u8)) -> Vec<u8> {
    if pcs.is_empty() || count == 0 {
        return Vec::new();
    }
    let lo = (sung as i32 - 8).max(range.0 as i32);
    let hi = (sung as i32 + 12).min(range.1 as i32);
    let cands: Vec<i32> = (lo..=hi)
        .filter(|&n| pcs.contains(&((n.rem_euclid(12)) as u8)))
        .filter(|&n| (n - sung as i32).abs() >= 2)
        .collect();
    if cands.is_empty() {
        return Vec::new();
    }
    let count = count.min(cands.len());
    let centre = sung as f32 + 3.0;
    let mut best: (f32, Vec<i32>) = (f32::MAX, Vec::new());
    let mut idx: Vec<usize> = (0..count).collect();
    loop {
        let set: Vec<i32> = idx.iter().map(|&i| cands[i]).collect();
        let mut cost = 0.0f32;
        for &n in &set {
            cost += 0.15 * (n as f32 - centre).abs();
        }
        // Distinct pitch classes, and not the lead's.
        let mut seen = vec![(sung % 12) as i32];
        for &n in &set {
            let pc = n.rem_euclid(12);
            if seen.contains(&pc) {
                cost += 1.5;
            }
            seen.push(pc);
        }
        // Seconds between voices sound like a cluster.
        for w in set.windows(2) {
            if w[1] - w[0] <= 2 {
                cost += 2.0;
            }
        }
        // Voice leading against the previous voicing (sorted pairing).
        if !prev.is_empty() {
            let mut p: Vec<i32> = prev.iter().map(|&n| n as i32).collect();
            p.sort();
            for (k, &n) in set.iter().enumerate() {
                let q = p[(k * p.len() / set.len()).min(p.len() - 1)];
                cost += 0.35 * (n - q).abs() as f32;
            }
        }
        if cost < best.0 {
            best = (cost, set);
        }
        // Next combination.
        let mut i = count;
        loop {
            if i == 0 {
                return best.1.into_iter().map(|n| n as u8).collect();
            }
            i -= 1;
            if idx[i] < cands.len() - count + i {
                idx[i] += 1;
                for j in i + 1..count {
                    idx[j] = idx[j - 1] + 1;
                }
                break;
            }
        }
    }
}

/// Whether a held voicing still fits: all notes in the chord, none within a whole tone of the
/// lead (except exact octaves), none more than an octave from it.
pub fn voicing_fits(voicing: &[u8], pcs: &[u8], sung: u8) -> bool {
    !voicing.is_empty()
        && voicing.iter().all(|&n| {
            let d = (n as i32 - sung as i32).abs();
            pcs.contains(&(n % 12)) && (2..=12).contains(&d)
        })
}

/// Fold a played MIDI note into the octave nearest to the lead (`sung`), slightly preferring
/// above. Used once per note when it starts, so a held note keeps its octave.
pub fn fold_to_lead(note: u8, sung: u8) -> u8 {
    let pc = note % 12;
    let target = sung as i32 + 2;
    let mut best = note as i32;
    let mut bd = i32::MAX;
    for oct in 0..11 {
        let n = oct * 12 + pc as i32;
        if !(0..=127).contains(&n) {
            continue;
        }
        let d = (n - target).abs();
        if d < bd {
            bd = d;
            best = n;
        }
    }
    best as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_symbols_parse() {
        let c = parse_chord("Am").unwrap().unwrap();
        assert_eq!(c.pcs(), vec![9, 0, 4]);
        assert_eq!(parse_chord("C#m7").unwrap().unwrap().pcs(), vec![1, 4, 8, 11]);
        assert_eq!(parse_chord("Bb").unwrap().unwrap().name(), "Bb");
        assert_eq!(parse_chord("D/F#").unwrap().unwrap().bass, Some(6));
        assert_eq!(parse_chord("H").unwrap().unwrap().root, 11);
        assert!(parse_chord("N").unwrap().is_none());
        assert!(parse_chord("Xm").is_err());
        assert!(parse_chord("Cfoo").is_err());
    }

    #[test]
    fn key_of_a_c_major_scale_is_c_major() {
        let mut h = [0.0; 12];
        for (pc, w) in [(0, 3.0), (2, 1.0), (4, 2.0), (5, 1.0), (7, 2.5), (9, 1.0), (11, 0.8)] {
            h[pc] = w;
        }
        assert_eq!(detect_key(&h).0, Key { tonic: 0, minor: false });
        let mut h = [0.0; 12];
        for (pc, w) in [(9, 3.0), (11, 1.0), (0, 2.0), (2, 1.0), (4, 2.5), (5, 1.0), (7, 0.8)] {
            h[pc] = w;
        }
        assert_eq!(detect_key(&h).0, Key { tonic: 9, minor: true });
    }

    #[test]
    fn diatonic_harmony_stays_in_key() {
        let key = Key { tonic: 0, minor: false };
        // E4 (64): third above G4 (67), fifth above B4 (71), third below C4 (60).
        assert_eq!(diatonic_voices(&key, 64, 3), vec![67, 71, 60]);
        // B4 (71): fifth above would be F (diminished) -> sixth above G5 (79).
        assert_eq!(diatonic_voices(&key, 71, 2), vec![74, 79]);
        let scale = key.scale();
        for sung in 48..84u8 {
            for v in diatonic_voices(&key, sung, 4) {
                assert!(scale.contains(&(v % 12)), "{sung} -> {v}");
            }
        }
    }

    #[test]
    fn voicing_is_close_to_the_lead_and_moves_little() {
        let am = parse_chord("Am").unwrap().unwrap().pcs();
        let v = voice_chord(&am, 64, &[], 2, (40, 84));
        assert_eq!(v.len(), 2);
        for &n in &v {
            assert!(am.contains(&(n % 12)));
            assert!((-8..=12).contains(&(n as i32 - 64)) && (n as i32 - 64).abs() >= 2);
        }
        let f = parse_chord("F").unwrap().pcs_or_empty();
        let w = voice_chord(&f, 64, &v, 2, (40, 84));
        let moved: i32 = v.iter().zip(&w).map(|(a, b)| (*a as i32 - *b as i32).abs()).sum();
        assert!(moved <= 6, "{v:?} -> {w:?}");
    }

    #[test]
    fn folding_keeps_the_pitch_class_near_the_lead() {
        assert_eq!(fold_to_lead(40, 62), 64); // E2 -> E4 for a lead on D4
        assert_eq!(fold_to_lead(64, 50), 52); // E4 -> E3 for a lead on D3
        assert_eq!(fold_to_lead(47, 64) % 12, 11);
    }

    trait OrEmpty {
        fn pcs_or_empty(self) -> Vec<u8>;
    }
    impl OrEmpty for Option<Chord> {
        fn pcs_or_empty(self) -> Vec<u8> {
            self.map(|c| c.pcs()).unwrap_or_default()
        }
    }
}
