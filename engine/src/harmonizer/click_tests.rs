//! Clicks at key press and release: a loud, slightly rough sung line, chords pressed, released,
//! re-voiced and stolen on it, and the output searched for single-sample steps the input and a
//! run without key changes do not have.

use super::synth::{self, Part, VOWEL_A, VOWEL_I, VOWEL_O, VOWEL_U};
use super::*;

const SR: u32 = 48_000;

/// Small deterministic generator.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
}

/// A loud sung line, ~`seconds` long: vowels of 0.3-0.9 s on changing notes (male range, 110-260
/// Hz), some sliding, with vibrato, jitter and aspiration, now and then an "s" or a breath. Peak
/// about -3 dBFS, RMS about -12 dBFS while singing: the "loud, rough" case of the report.
pub fn loud_line(seconds: f32, seed: u64) -> Vec<f32> {
    let mut r = Lcg(seed);
    let vowels = [VOWEL_A, VOWEL_O, VOWEL_I, VOWEL_U];
    let mut parts = Vec::new();
    let mut t = 0.0;
    while t < seconds {
        let hz = 110.0 * 2f32.powf(r.below(1400) as f32 / 1000.0);
        let to = if r.below(4) == 0 { hz * 2f32.powf((r.below(500) as f32 - 250.0) / 1200.0) } else { hz };
        let len = 0.3 + r.below(600) as f32 / 1000.0;
        parts.push(Part::Vowel { hz, to_hz: to, seconds: len, formants: vowels[r.below(4) as usize] });
        t += len;
        match r.below(6) {
            0 => {
                parts.push(Part::Hiss { seconds: 0.08 });
                t += 0.08;
            }
            1 => {
                parts.push(Part::Rest { seconds: 0.1 });
                t += 0.1;
            }
            _ => {}
        }
    }
    let mut x = synth::render(SR, &parts, 30.0, seed as u32).signal;
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    x.iter_mut().for_each(|v| *v *= 0.7 / peak);
    x
}

/// Frames where `x` has a single-sample step: the second difference more than `ratio` times its
/// mean magnitude over the surrounding ±5 ms, and above `floor`.
pub fn clicks(x: &[f32], ratio: f32, floor: f32) -> Vec<usize> {
    let n = x.len();
    if n < 3 {
        return Vec::new();
    }
    let d2: Vec<f32> = (1..n - 1).map(|i| (x[i + 1] - 2.0 * x[i] + x[i - 1]).abs()).collect();
    let w = 240usize;
    let mut prefix = vec![0.0f64; d2.len() + 1];
    for (i, v) in d2.iter().enumerate() {
        prefix[i + 1] = prefix[i] + f64::from(*v);
    }
    let mut out = Vec::new();
    let mut last = 0usize;
    for i in 0..d2.len() {
        let (a, b) = (i.saturating_sub(w), (i + w + 1).min(d2.len()));
        let mean = ((prefix[b] - prefix[a] - f64::from(d2[i])) / (b - a - 1) as f64) as f32;
        if d2[i] > floor && d2[i] > ratio * mean && (out.is_empty() || i > last + 480) {
            out.push(i + 1);
            last = i;
        }
    }
    out
}

/// Key events (frame, note, velocity; 0 = off) for `seconds`: chords of 3-5 keys every 0.25-0.8 s,
/// half of them legato (the new keys before the old ones go up), some keys kept, some re-pressed at
/// once, sometimes nine keys at once (a voice is stolen), velocities 15-110.
pub fn key_events(seconds: f32, seed: u64) -> Vec<(usize, u8, u8)> {
    let mut r = Lcg(seed);
    let mut ev = Vec::new();
    let mut held: Vec<u8> = Vec::new();
    let mut t = (0.2 * SR as f32) as usize;
    let end = (seconds * SR as f32) as usize;
    while t < end {
        let count = if r.below(8) == 0 { 9 } else { 3 + r.below(3) as usize };
        let mut chord: Vec<u8> = Vec::new();
        while chord.len() < count {
            let k = 40 + r.below(36) as u8;
            if !chord.contains(&k) {
                chord.push(k);
            }
        }
        // Keep some held keys.
        for &h in &held {
            if r.below(3) == 0 && !chord.contains(&h) && chord.len() < 9 {
                chord.push(h);
            }
        }
        let legato = r.below(2) == 0;
        let gap = if legato { 0 } else { 200 + r.below(2000) as usize };
        let mut off_at = t;
        let on_at = t + gap;
        for &h in &held {
            if !chord.contains(&h) {
                let at = if legato { t + 100 + r.below(4000) as usize } else { off_at };
                ev.push((at, h, 0));
            } else if r.below(4) == 0 {
                // Re-pressed: off and on again within a few ms.
                ev.push((off_at, h, 0));
            }
            off_at += r.below(40) as usize;
        }
        for (i, &k) in chord.iter().enumerate() {
            let vel = 15 + r.below(96) as u8;
            ev.push((on_at + i * r.below(300) as usize, k, vel));
        }
        held = chord;
        t += (0.25 * SR as f32) as usize + r.below((0.55 * SR as f32) as u32) as usize;
    }
    for &h in &held {
        ev.push((end, h, 0));
    }
    ev.sort_by_key(|e| (e.0, e.2 != 0));
    ev
}

/// The user's settings at the time of the report (insert, Correct lead).
fn users_settings() -> Settings {
    super::insert::InsertSettings {
        tuning: super::insert::TuningName::CorrectLead,
        correct_strength: 0.69,
        mix: 0.73,
        ..Default::default()
    }
    .core()
}

/// Run `x` through a harmonizer with `s` and the key events, 128-frame blocks; returns the mono
/// sum of the output and each voice's own signal.
fn render(s: Settings, x: &[f32], events: &[(usize, u8, u8)]) -> (Vec<f32>, Vec<Vec<f32>>) {
    let mut h = Harmonizer::new(SR, 8);
    h.set_settings(s);
    let n = x.len();
    let mut l = vec![0.0; n];
    let mut r = vec![0.0; n];
    let mut voices = vec![vec![0.0; n]; 8];
    let mut at = 0;
    let mut e = 0;
    while at < n {
        let len = 128.min(n - at);
        let mut midi: Vec<(u32, u8, u8, u8)> = Vec::new();
        while e < events.len() && events[e].0 < at + len {
            let (f, k, v) = events[e];
            let off = f.saturating_sub(at) as u32;
            midi.push(if v == 0 { (off, 0x80, k, 0) } else { (off, 0x90, k, v) });
            e += 1;
        }
        // Split at events like the insert does, tapping each voice.
        let mut a = 0usize;
        let mut idx = 0;
        loop {
            let b = if idx < midi.len() { (midi[idx].0 as usize).min(len) } else { len };
            if b > a {
                let base = at + a;
                h.process_tapped(&x[at + a..at + b], &mut l[at + a..at + b], &mut r[at + a..at + b], |k, t| {
                    for v in 0..8 {
                        voices[v][base + k] = t.voice[v];
                    }
                });
                a = b;
            }
            if idx >= midi.len() {
                break;
            }
            let (_, st, d1, d2) = midi[idx];
            if st == 0x90 {
                h.note_on(d1, d2);
            } else {
                h.note_off(d1);
            }
            idx += 1;
        }
        at += len;
    }
    let mono = l.iter().zip(&r).map(|(a, b)| 0.5 * (a + b)).collect();
    (mono, voices)
}

/// Not a check: how many clicks the output has under a few settings, printed (three 30 s takes;
/// `CLICK_RATIO` sets the detector's ratio, 40 by default).
#[test]
#[ignore]
fn measure_key_clicks() {
    let ratio: f32 = std::env::var("CLICK_RATIO").ok().and_then(|v| v.parse().ok()).unwrap_or(40.0);
    let variants: [(&str, Settings); 6] = [
        ("user (correct lead, low body 1)", users_settings()),
        ("round 2 selection (smart, 3 voices)", Settings { smart_voicing: true, max_sounding: 3, ..users_settings() }),
        ("low body 0", Settings { low_body: 0.0, ..users_settings() }),
        ("follow singer", Settings { tuning: Tuning::FollowSinger, lead: false, ..users_settings() }),
        ("glide 0", Settings { glide_ms: 0.0, ..users_settings() }),
        ("humanize 0", Settings { detune_cents: 0.0, drift_cents: 0.0, timing_ms: 0.0, ..users_settings() }),
    ];
    let takes: Vec<(Vec<f32>, Vec<(usize, u8, u8)>)> =
        (0..3).map(|i| (loud_line(30.0, 11 + i), key_events(30.0, 5 + i))).collect();
    println!("input: {} clicks", takes.iter().map(|t| clicks(&t.0, ratio, 0.01).len()).sum::<usize>());
    for (name, s) in variants {
        let (mut c, mut near, mut still, mut vc) = (0, 0, 0, 0);
        for (x, ev) in &takes {
            let (out, voices) = render(s, x, ev);
            let (quiet, _) = render(s, x, &[]);
            let found = clicks(&out, ratio, 0.01);
            near += found
                .iter()
                .filter(|&&f| ev.iter().any(|e| (f as i64 - e.0 as i64 - 960).abs() < (0.06 * SR as f32) as i64))
                .count();
            c += found.len();
            still += clicks(&quiet, ratio, 0.01).len();
            vc += voices.iter().map(|v| clicks(v, ratio, 0.005).len()).sum::<usize>();
        }
        println!("{name}: output {c} clicks ({near} within 60 ms of a key), no keys {still}; in the voices {vc}");
    }
}

/// Chords pressed, released, re-pressed, re-voiced legato and stolen (nine keys) on a loud, rough
/// sung line, under the user's settings and with glide 0: the output has no single-sample step
/// that the same line with one chord held throughout does not have - neither does any voice on
/// its own. Before the fix the user's settings gave 13 such steps in 90 s at this sensitivity
/// (12 of them within 60 ms of a key), glide 0 gave 36; all from the low-body filter.
#[test]
fn key_changes_do_not_click() {
    let seconds = 8.0;
    for seed in 0..2u64 {
        let x = loud_line(seconds, 21 + seed);
        let ev = key_events(seconds, 31 + seed);
        let held: Vec<(usize, u8, u8)> = [43u8, 50, 55, 59, 62, 67].iter().map(|&k| (100, k, 90)).collect();
        for s in [users_settings(), Settings { glide_ms: 0.0, ..users_settings() }] {
            let (reference, _) = render(s, &x, &held);
            let (out, voices) = render(s, &x, &ev);
            let base = clicks(&reference, 20.0, 0.01).len();
            let found = clicks(&out, 20.0, 0.01);
            assert!(found.len() <= base, "seed {seed}, glide {}: clicks at {found:?} (reference {base})", s.glide_ms);
            for (v, y) in voices.iter().enumerate() {
                let c = clicks(y, 20.0, 0.005);
                assert!(c.is_empty(), "seed {seed}, glide {}, voice {v}: clicks at {c:?}", s.glide_ms);
            }
        }
    }
}

/// Not a check: the clicks of a real take's output with its keys, printed. The input is
/// `HARMONIZER_CLICK_WAV` (only read; a printed take holds lead and voices, so this is the pitch
/// content of the take, not the dry microphone), the keys `HARMONIZER_CLICK_MID`.
#[test]
#[ignore]
fn measure_key_clicks_on_a_take() {
    let (Ok(wav), Ok(mid)) = (std::env::var("HARMONIZER_CLICK_WAV"), std::env::var("HARMONIZER_CLICK_MID")) else {
        println!("HARMONIZER_CLICK_WAV / HARMONIZER_CLICK_MID not set");
        return;
    };
    let audio = wav::read(std::path::Path::new(&wav)).unwrap();
    assert_eq!(audio.sample_rate, SR);
    let x = audio.mono();
    let notes = smf::read_notes(&std::fs::read(&mid).unwrap()).unwrap();
    let ev: Vec<(usize, u8, u8)> =
        notes.iter().map(|n| ((n.seconds * f64::from(SR)) as usize, n.note, n.velocity)).collect();
    println!("{wav}: {:.1} s, {} key events; input clicks {}", x.len() as f64 / f64::from(SR), ev.len(), clicks(&x, 40.0, 0.01).len());
    let (out, _) = render(users_settings(), &x, &ev);
    for ratio in [40.0, 20.0] {
        let inp = clicks(&x, ratio, 0.01);
        let c = clicks(&out, ratio, 0.01);
        // The take is printed output: its own clicks come through lead and voices again.
        let own: Vec<usize> = c
            .iter()
            .copied()
            .filter(|&f| !inp.iter().any(|&i| (f as i64 - i as i64 - 960).abs() < 2400))
            .collect();
        let near = own
            .iter()
            .filter(|&&f| ev.iter().any(|e| (f as i64 - e.0 as i64 - 960).abs() < (0.06 * SR as f32) as i64))
            .count();
        println!(
            "  ratio {ratio}: input {} clicks, output {} - not from the input {} ({near} within 60 ms of a key) at {:?} s",
            inp.len(),
            c.len(),
            own.len(),
            own.iter().map(|&f| (f as f32 / SR as f32 * 1000.0).round() / 1000.0).collect::<Vec<_>>()
        );
    }
}
