//! Tests of the harmonizer core on synthetic voices.

use super::analysis::{self, track};
use super::synth::{self, VOWEL_A};
use super::*;

const SR: u32 = 48_000;

/// Per-voice outputs and targets of a run.
pub struct Run {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
    pub voice: Vec<Vec<f32>>,
    pub target: Vec<Vec<f32>>,
}

/// Process a whole signal in blocks.
pub fn run(h: &mut Harmonizer, x: &[f32], block: usize) -> Run {
    let nv = h.max_voices();
    let mut l = vec![0.0; x.len()];
    let mut r = vec![0.0; x.len()];
    let mut vo = vec![vec![0.0; x.len()]; nv];
    let mut vt = vec![vec![0.0; x.len()]; nv];
    let mut at = 0;
    while at < x.len() {
        let n = block.min(x.len() - at);
        let base = at;
        h.process_tapped(&x[at..at + n], &mut l[at..at + n], &mut r[at..at + n], |k, t| {
            for v in 0..nv {
                vo[v][base + k] = t.voice[v];
                vt[v][base + k] = t.target_hz[v];
            }
        });
        at += n;
    }
    Run { l, r, voice: vo, target: vt }
}

fn quiet() -> Settings {
    Settings {
        detune_cents: 0.0,
        drift_cents: 0.0,
        timing_ms: 0.0,
        expression: 0.0,
        mapping: Mapping::Absolute,
        ..Settings::default()
    }
}

#[test]
fn the_detector_follows_a_synthetic_voice() {
    let r = synth::phrase(SR);
    let mut det = yin::Detector::new(SR);
    let lag = det.centre_lag();
    let mut errs = Vec::new();
    let mut gross = 0;
    for (i, &x) in r.signal.iter().enumerate() {
        if det.push(x) && det.voiced && i > 2 * lag {
            let truth = r.f0[i - lag];
            if r.f0[i - 2 * lag..=i].iter().all(|&f| f > 0.0) {
                let e = 1200.0 * (SR as f32 / det.period / truth).log2();
                if e.abs() > 300.0 {
                    gross += 1;
                }
                errs.push(e);
            }
        }
    }
    let acc = analysis::summarise(&errs, gross);
    println!("{acc:?}");
    assert!(acc.frames > 500, "{acc:?}");
    assert_eq!(acc.gross, 0, "octave errors: {acc:?}");
    assert!(acc.median_abs_cents < 15.0, "{acc:?}");
}

#[test]
fn the_latency_is_twenty_ms() {
    assert_eq!(Harmonizer::new(48_000, 8).latency_frames(), 960);
    assert_eq!(Harmonizer::new(44_100, 8).latency_frames(), 882);
}

#[test]
fn the_lead_comes_out_delayed_by_the_latency() {
    let mut h = Harmonizer::new(SR, 4);
    h.set_settings(Settings { mix: 0.0, ..quiet() });
    let mut x = vec![0.0; 4000];
    x[100] = 0.5;
    let o = run(&mut h, &x, 128);
    let peak = o.l.iter().enumerate().max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).unwrap().0;
    assert_eq!(peak, 100 + 960);
    assert_eq!(o.l, o.r);
}

fn shifted(target: u8, source_hz: f32) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let input = synth::held_vowel(SR, source_hz, 2.0, VOWEL_A, 20.0);
    let mut h = Harmonizer::new(SR, 4);
    h.set_settings(Settings { lead: false, mix: 1.0, ..quiet() });
    h.note_on(target, 127);
    let o = run(&mut h, &input.signal, 256);
    (input.signal, o.voice[0].clone(), o.target[0].clone())
}

#[test]
fn each_voice_sings_its_note() {
    // Source D3 (146.8 Hz); targets from an octave below to an octave above.
    for target in [38u8, 45, 50, 53, 55, 57, 62] {
        let (_, voice, tgt) = shifted(target, 146.83);
        let (acc, _) = analysis::pitch_accuracy(&voice, &tgt, SR);
        println!("target {target}: {acc:?}");
        assert!(acc.frames > 100, "{target}: {acc:?}");
        assert_eq!(acc.gross, 0, "{target}: {acc:?}");
        assert!(acc.median_abs_cents < 8.0, "{target}: {acc:?}");
        assert!(acc.p90_abs_cents < 20.0, "{target}: {acc:?}");
        // And the target is the note.
        let steady: Vec<f32> = tgt[SR as usize..].iter().copied().filter(|&t| t > 0.0).collect();
        let mean = steady.iter().map(|t| hz_note(*t)).sum::<f32>() / steady.len() as f32;
        assert!((mean - target as f32).abs() < 0.05, "{target}: {mean}");
    }
}

#[test]
fn formants_stay_where_they_were() {
    // A steady /a/ on D3; each shifted voice's harmonics must lie on the input's envelope, not on
    // the envelope moved with the pitch (what a naive resampling shift does).
    let input = synth::held_vowel(SR, 146.83, 2.0, VOWEL_A, 0.0).signal;
    let frame = |x: &[f32]| x[SR as usize / 2..SR as usize / 2 + 4096].to_vec();
    for target in [45u8, 47, 53, 55, 57, 62] {
        let mut h = Harmonizer::new(SR, 2);
        h.set_settings(Settings { lead: false, mix: 1.0, ..quiet() });
        h.note_on(target, 127);
        let o = run(&mut h, &input, 256);
        let f = note_hz(target as f32) as f64;
        let ratio = f / 146.83;
        // Output is delayed by the latency; compare the same stretch of the vowel.
        let out = frame(&o.voice[0][960..]);
        let (kept, moved) = analysis::formant_fit(&frame(&input), &out, SR, f, ratio);
        let naive = analysis::naive_shift(&input, ratio);
        let (n_kept, n_moved) = analysis::formant_fit(&frame(&input), &frame(&naive), SR, f, ratio);
        println!(
            "target {target} (x{ratio:.3}): harmonizer kept {kept:.1} dB / moved {moved:.1} dB; naive kept {n_kept:.1} / moved {n_moved:.1}"
        );
        // The method's own floor (LPC envelope vs harmonic levels) is 4-6 dB: the harmonizer
        // must fit "formants kept" about as well as the naive shift fits "formants moved".
        assert!(kept < 0.7 * moved && kept < n_moved + 1.5, "{target}: {kept} vs {moved}");
        // The check can tell: on the naive shift it says the opposite.
        assert!(n_moved < n_kept, "{target}");
    }
}

#[test]
fn no_clicks_on_a_held_vowel_with_chord_changes() {
    let input = synth::held_vowel(SR, 164.81, 3.0, VOWEL_A, 25.0);
    let mut h = Harmonizer::new(SR, 4);
    h.set_settings(Settings { mapping: Mapping::Absolute, ..Settings::default() });
    let mut out = Vec::new();
    let chords: [&[(u8, u8)]; 4] = [
        &[(57, 100), (60, 100), (64, 100)],
        &[(57, 100), (62, 100), (65, 100)],
        &[(55, 100), (59, 100), (62, 100)],
        &[],
    ];
    let quarter = input.signal.len() / 4;
    for (k, c) in chords.iter().enumerate() {
        h.set_notes(c);
        let seg = &input.signal[k * quarter..(k + 1) * quarter];
        out.extend(run(&mut h, seg, 128).l);
    }
    let (spikes, worst) = analysis::hf_spikes(&out, SR);
    let jump_in = analysis::max_jump(&input.signal);
    let jump_out = analysis::max_jump(&out);
    println!("spikes {spikes} worst {worst:.1} jump in {jump_in:.4} out {jump_out:.4}");
    assert_eq!(spikes, 0);
    assert!(jump_out < 2.5 * jump_in);
}

#[test]
fn consonants_pass_unshifted_at_the_unvoiced_level() {
    use synth::Part::*;
    let r = synth::render(SR, &[Rest { seconds: 0.1 }, Hiss { seconds: 0.3 }, Rest { seconds: 0.2 }], 0.0, 9);
    let mut h = Harmonizer::new(SR, 2);
    h.set_settings(Settings { lead: false, mix: 1.0, ..quiet() });
    h.note_on(60, 127);
    let o = run(&mut h, &r.signal, 128);
    let s = (0.1 * SR as f32) as usize + 960;
    let e = s + (0.3 * SR as f32) as usize;
    let ratio = analysis::rms(&o.voice[0][s..e]) / analysis::rms(&r.signal[s - 960..e - 960]);
    let expected = 0.35 * 0.6;
    println!("ratio {ratio} expected {expected}");
    assert!((ratio / expected - 1.0).abs() < 0.15, "{ratio}");
    // Same waveform, delayed by the latency.
    let (mut dot, mut ea, mut eb) = (0.0, 0.0, 0.0);
    for i in s..e {
        dot += o.voice[0][i] * r.signal[i - 960];
        ea += o.voice[0][i] * o.voice[0][i];
        eb += r.signal[i - 960] * r.signal[i - 960];
    }
    assert!(dot / (ea * eb).sqrt() > 0.98);
}

#[test]
fn silence_stays_silent() {
    let mut h = Harmonizer::new(SR, 8);
    for n in [48u8, 52, 55, 60, 64, 67, 72, 76] {
        h.note_on(n, 100);
    }
    let o = run(&mut h, &vec![0.0; 20_000], 128);
    assert!(o.l.iter().chain(&o.r).all(|v| *v == 0.0));
}

#[test]
fn block_size_does_not_matter() {
    let input = synth::phrase(SR);
    let go = |block: usize| {
        let mut h = Harmonizer::new(SR, 3);
        h.set_notes(&[(55, 100), (59, 100), (62, 100)]);
        run(&mut h, &input.signal, block).l
    };
    assert_eq!(go(64), go(1000));
}

#[test]
fn glides_reach_the_new_note() {
    let input = synth::held_vowel(SR, 164.81, 2.0, VOWEL_A, 0.0);
    let mut h = Harmonizer::new(SR, 2);
    h.set_settings(Settings { glide_ms: 60.0, ..quiet() });
    h.set_notes(&[(57, 100)]);
    let half = input.signal.len() / 2;
    let t1 = run(&mut h, &input.signal[..half], 128).target;
    h.set_notes(&[(60, 100)]);
    let t2 = run(&mut h, &input.signal[half..], 128).target;
    let at = |t: &[Vec<f32>], i: usize| hz_note(t[0][i]);
    assert!((at(&t1, half - 1) - 57.0).abs() < 0.02);
    // The same voice moved: mid-glide shortly after, there after ~100 ms.
    let mid = at(&t2, 900);
    assert!(mid > 57.2 && mid < 59.8, "{mid}");
    assert!((at(&t2, 6000) - 60.0).abs() < 0.03);
}

#[test]
fn chord_changes_lead_voices_to_the_nearest_notes() {
    let mut h = Harmonizer::new(SR, 4);
    h.set_settings(quiet());
    h.set_notes(&[(57, 100), (60, 100), (64, 100)]);
    let before: Vec<u8> = h.voices.iter().map(|v| v.note).collect();
    h.set_notes(&[(57, 100), (62, 100), (65, 100)]);
    let after: Vec<u8> = h.voices.iter().map(|v| v.note).collect();
    for (a, b) in before.iter().zip(&after) {
        if *a != 255 {
            assert!((*a as i32 - *b as i32).abs() <= 2, "{before:?} -> {after:?}");
        }
    }
}

#[test]
fn near_lead_mapping_folds_and_keeps_held_octaves() {
    let input = synth::held_vowel(SR, 164.81, 1.0, VOWEL_A, 0.0); // E3 = 52
    let mut h = Harmonizer::new(SR, 4);
    h.set_settings(Settings { mapping: Mapping::NearLead, ..quiet() });
    run(&mut h, &input.signal[..24_000], 128);
    assert_eq!(h.lead_note, Some(52));
    h.note_on(64, 100); // E4 -> E3 (52), nearest to 52 + 2
    h.note_on(35, 100); // B1 -> B3 (59)
    h.note_on(47, 100); // B2 -> also B3: a silent double
    let on: Vec<(u8, u8, bool)> = h.voices.iter().filter(|v| v.on).map(|v| (v.note, v.pitch, v.muted)).collect();
    assert_eq!(on, vec![(64, 52, false), (35, 59, false), (47, 59, true)]);
    h.note_off(35);
    assert!(!h.voices.iter().find(|v| v.on && v.note == 47).unwrap().muted);
    // The lead moves an octave up; the held E keeps its octave.
    h.lead_note = Some(64);
    h.set_notes(&[(64, 100), (47, 100), (45, 100)]);
    assert_eq!(h.voices.iter().find(|v| v.on && v.note == 64).unwrap().pitch, 52);
    assert_eq!(h.voices.iter().find(|v| v.on && v.note == 45).unwrap().pitch, 69);
}

#[test]
fn midi_events_are_applied_on_their_frame() {
    let input = synth::held_vowel(SR, 164.81, 0.5, VOWEL_A, 0.0);
    let mut h = Harmonizer::new(SR, 2);
    h.set_settings(Settings { lead: false, mix: 1.0, ..quiet() });
    let mut l = vec![0.0; input.signal.len()];
    let mut r = l.clone();
    h.process_with_midi(&input.signal, &mut l, &mut r, &[(12_000, 0x90, 57, 100)]);
    assert!(l[..12_000].iter().all(|v| *v == 0.0));
    assert!(analysis::rms(&l[13_000..]) > 0.005);
}

#[test]
fn eight_voices_stay_finite_and_bounded() {
    let input = synth::phrase(SR);
    let mut h = Harmonizer::new(SR, 8);
    h.set_notes(&[(43, 127), (47, 127), (50, 127), (55, 127), (59, 127), (62, 127), (67, 127), (71, 127)]);
    let o = run(&mut h, &input.signal, 128);
    assert!(o.l.iter().chain(&o.r).all(|v| v.is_finite()));
    let peak = o.l.iter().chain(&o.r).fold(0.0f32, |a, v| a.max(v.abs()));
    let in_peak = input.signal.iter().fold(0.0f32, |a, v| a.max(v.abs()));
    assert!(peak < 6.0 * in_peak, "{peak} vs {in_peak}");
}

#[test]
fn processing_does_not_allocate() {
    let input = synth::phrase(SR);
    let mut h = Harmonizer::new(SR, 8);
    let mut l = vec![0.0; 128];
    let mut r = vec![0.0; 128];
    let before = crate::rt::counts();
    {
        let _armed = crate::rt::arm();
        for (k, block) in input.signal.chunks(128).enumerate() {
            match k % 40 {
                0 => h.set_notes(&[(55, 100), (59, 90), (62, 80)]),
                10 => h.note_on(67, 100),
                20 => h.note_off(59),
                30 => h.set_notes(&[(57, 100), (60, 100), (64, 100), (69, 70)]),
                _ => {}
            }
            if k == 50 {
                h.set_settings(Settings { glide_ms: 80.0, ..Settings::default() });
            }
            let n = block.len();
            h.process_with_midi(block, &mut l[..n], &mut r[..n], &[(5, 0x90, 72, 90), (60, 0x80, 72, 0)]);
        }
    }
    let used = crate::rt::counts().since(before);
    assert!(used.is_zero(), "{used:?}");
}

#[test]
fn offline_track_finds_the_notes_of_the_phrase() {
    let r = synth::phrase(SR);
    let frames = track(&r.signal, SR, 0.01);
    let got: Vec<u8> = analysis::segment_notes(&frames).iter().map(|n| n.note).collect();
    // D3, F3, A3 sliding down to G3, E3.
    assert!(got.starts_with(&[50, 53, 57]) && got.ends_with(&[55, 52]), "{got:?}");
}

#[test]
fn a_voice_is_as_loud_as_its_gain_says() {
    for target in [45u8, 50, 57, 62] {
        let (input, voice, _) = shifted(target, 146.83);
        let a = SR as usize / 2;
        let ratio = analysis::rms(&voice[a + 960..a + 960 + SR as usize]) / analysis::rms(&input[a..a + SR as usize]);
        println!("target {target}: level ratio {ratio:.3} (voice gain 0.6)");
        assert!((ratio / 0.6).log10().abs() * 20.0 < 3.0, "{target}: {ratio}");
    }
}

/// A singer 30 cents sharp: with the tuning following him, the intervals between lead and voices
/// (measured from the audio, no targets) are clean; on A440 they are 30 cents off. The check that
/// would have caught round 1.
#[test]
fn voices_follow_the_singers_tuning() {
    let sharp = 146.83 * 2f32.powf(30.0 / 1200.0);
    let input = synth::held_vowel(SR, sharp, 2.0, VOWEL_A, 0.0).signal;
    let go = |tuning: Tuning| {
        let mut h = Harmonizer::new(SR, 2);
        h.set_settings(Settings { lead: false, mix: 1.0, tuning, ..quiet() });
        h.note_on(57, 127);
        let o = run(&mut h, &input, 128);
        let voice = o.voice[0][960..].to_vec();
        let (lv, _) = analysis::harmony_check(&input[..voice.len()], &[voice], SR);
        lv
    };
    let follow = go(Tuning::FollowSinger);
    let a440 = go(Tuning::A440);
    println!("follow {follow:?}\na440 {a440:?}");
    assert!(follow.median_mistune < 4.0, "{follow:?}");
    assert!((a440.median_mistune - 30.0).abs() < 5.0, "{a440:?}");
}

#[test]
fn sounding_voices_form_no_seconds_and_no_doubles() {
    let input = synth::held_vowel(SR, 164.81, 0.6, VOWEL_A, 0.0); // E3 = 52
    let mut h = Harmonizer::new(SR, 8);
    h.set_settings(Settings { max_sounding: 3, smart_voicing: true, ..quiet() });
    run(&mut h, &input.signal, 128);
    // E4 and D#4 clash; G4 sits a minor third over E4; B3 comes twice.
    h.set_notes(&[(64, 100), (63, 100), (59, 100), (67, 100), (59, 90)]);
    let sounding: Vec<i32> = h.voices.iter().filter(|v| v.on && !v.muted).map(|v| v.pitch as i32).collect();
    assert!(sounding.len() <= 3 && sounding.len() >= 2, "{sounding:?}");
    for (i, a) in sounding.iter().enumerate() {
        for b in &sounding[i + 1..] {
            let d = a - b;
            assert!(d != 0 && d.abs() > 2 && !matches!(d.rem_euclid(12), 1 | 11), "{sounding:?}");
        }
    }
}

#[test]
fn correct_lead_pulls_the_lead_to_its_semitone_and_the_voices_follow() {
    // D3 sung 30 cents sharp.
    let sharp = 146.83 * 2f32.powf(30.0 / 1200.0);
    let input = synth::held_vowel(SR, sharp, 2.0, VOWEL_A, 0.0).signal;
    let s = Settings { tuning: Tuning::CorrectLead, correct_strength: 1.0, retune_ms: 40.0, ..quiet() };
    // The lead alone (dry path only).
    let mut h = Harmonizer::new(SR, 2);
    h.set_settings(Settings { lead: true, mix: 0.0, ..s });
    let lead = run(&mut h, &input, 128).l[960 + 24_000..].to_vec();
    let before = analysis::singer_tuning(&track(&input[24_000..], SR, 0.01));
    let after = analysis::singer_tuning(&track(&lead, SR, 0.01));
    println!("before {:.1} c, after {:.1} c", before.offset_cents, after.offset_cents);
    assert!((before.offset_cents - 30.0).abs() < 3.0);
    assert!(after.offset_cents.abs() < 4.0, "{}", after.offset_cents);
    // A voice a fifth up agrees with the corrected lead.
    let mut h = Harmonizer::new(SR, 2);
    h.set_settings(Settings { lead: false, mix: 1.0, ..s });
    h.note_on(57, 127);
    let voice = run(&mut h, &input, 128).voice[0][960 + 24_000..].to_vec();
    let (lv, _) = analysis::harmony_check(&lead, &[voice], SR);
    println!("{lv:?}");
    assert!(lv.median_mistune < 4.0, "{lv:?}");
}

#[test]
fn low_voices_sit_in_the_centre_and_high_ones_open_up() {
    let input = synth::held_vowel(SR, 164.81, 0.5, VOWEL_A, 0.0);
    let mut h = Harmonizer::new(SR, 8);
    h.set_settings(Settings { lead: false, mix: 1.0, spread: 1.0, ..quiet() });
    h.note_on(40, 127); // E2: centre
    h.note_on(71, 127); // B4: to its side
    run(&mut h, &input.signal, 128);
    let low = h.voices.iter().find(|v| v.note == 40).unwrap().pan;
    let high = h.voices.iter().find(|v| v.note == 71).unwrap().pan;
    assert!((low.0 - low.1).abs() < 0.01, "{low:?}");
    assert!((high.0 - high.1).abs() > 0.3, "{high:?}");
}

#[test]
fn a_voice_shifted_down_keeps_its_fundamental() {
    // A vowel sung at D4, sung by a voice at B2: its fundamental against its loudest harmonic
    // should be close to the same vowel sung natively at B2 (without the low-body filter it is
    // about 11 dB short).
    let src = synth::held_vowel(SR, note_hz(62.0), 2.0, VOWEL_A, 0.0).signal;
    let h1 = |low_body: f32| {
        let mut h = Harmonizer::new(SR, 2);
        h.set_settings(Settings { lead: false, mix: 1.0, low_body, ..quiet() });
        h.note_on(47, 127);
        let o = run(&mut h, &src, 128);
        let lv = analysis::harmonic_levels_db(&o.l[48_000..90_000], SR, note_hz(47.0) as f64, 1200.0);
        lv[0].1 - lv.iter().map(|x| x.1).fold(f64::MIN, f64::max)
    };
    let native = synth::held_vowel(SR, note_hz(47.0), 2.0, VOWEL_A, 0.0).signal;
    let lv = analysis::harmonic_levels_db(&native[48_000..90_000], SR, note_hz(47.0) as f64, 1200.0);
    let want = lv[0].1 - lv.iter().map(|x| x.1).fold(f64::MIN, f64::max);
    let (off, on) = (h1(0.0), h1(1.0));
    println!("H1 re. loudest: native {want:.1} dB, low body off {off:.1} dB, on {on:.1} dB");
    assert!(want - off > 6.0);
    assert!((want - on).abs() < 3.0);
}

/// How much of a real take's sung time the detector's level gate throws away. Not a check: a
/// measurement on a recording named by `HARMONIZER_MEASURE_WAV` (only read), printed.
/// `HARMONIZER_MEASURE_WAV=… cargo test --release -- --ignored --nocapture measure_the_level_gate`
#[test]
#[ignore]
fn measure_the_level_gate() {
    let Ok(path) = std::env::var("HARMONIZER_MEASURE_WAV") else {
        println!("HARMONIZER_MEASURE_WAV not set");
        return;
    };
    let audio = wav::read(std::path::Path::new(&path)).unwrap();
    let sr = audio.sample_rate;
    let x = audio.mono();
    let db = |v: f32| 20.0 * v.max(1e-9).log10();
    // Every analysis without a gate (level, aperiodicity), and the real detector's decision.
    let mut free = yin::Detector::new(sr);
    free.gate_on = 0.0;
    free.gate_off = 0.0;
    let mut real = yin::Detector::new(sr);
    let mut frames: Vec<(f32, f32, bool)> = Vec::new();
    for &s in &x {
        let a = free.push(s);
        real.push(s);
        if a {
            frames.push((db(free.level), free.aperiodicity, real.voiced));
        }
    }
    // Sung: clearly periodic (d' < ON) for at least 30 ms in a row (11 analyses).
    let periodic: Vec<bool> = frames.iter().map(|f| f.1 < yin::ON_APERIODICITY).collect();
    let mut sung = vec![false; frames.len()];
    let mut i = 0;
    while i < frames.len() {
        let mut j = i;
        while j < frames.len() && periodic[j] {
            j += 1;
        }
        if j - i >= 11 {
            sung[i..j].iter_mut().for_each(|s| *s = true);
        }
        i = j + 1;
    }
    let hop_s = x.len() as f64 / f64::from(sr) / frames.len() as f64;
    let n_sung = sung.iter().filter(|&&s| s).count().max(1);
    println!(
        "{path}: {:.1} s, mean {:.1} dBFS, sung (periodic >= 30 ms) {:.1} s",
        x.len() as f64 / f64::from(sr),
        db(analysis::rms(&x)),
        n_sung as f64 * hop_s
    );
    let pct = |n: usize| n as f64 / n_sung as f64 * 100.0;
    for t in [-40.0, -46.0, -52.0, -58.0, -64.0, -70.0] {
        let n = frames.iter().zip(&sung).filter(|(f, s)| **s && f.0 < t).count();
        println!("  sung analyses below {t} dBFS: {:.1} %", pct(n));
    }
    let lost = frames.iter().zip(&sung).filter(|(f, s)| **s && !f.2).count();
    println!("  sung analyses the detector (current gates) calls unvoiced: {:.1} %", pct(lost));
    for lo in (-96..-6).step_by(6) {
        let lo = lo as f32;
        let bin = |f: &(f32, f32, bool)| f.0 >= lo && f.0 < lo + 6.0;
        let a = frames.iter().zip(&sung).filter(|(f, s)| **s && bin(f)).count();
        let b = frames.iter().zip(&sung).filter(|(f, s)| !**s && bin(f)).count();
        let p = frames.iter().zip(&sung).filter(|(f, s)| !**s && bin(f) && f.1 < yin::ON_APERIODICITY).count();
        if a + b > 0 {
            println!(
                "  {lo:>4} .. {:>4} dBFS: sung {:>7.1} s, other {:>7.1} s (periodic blips < 30 ms {:>5.1} s)",
                lo + 6.0,
                a as f64 * hop_s,
                b as f64 * hop_s,
                p as f64 * hop_s
            );
        }
    }
    // Quiet or breathy singing: d' of the analyses that a gate-free detector holds voiced (d'
    // under OFF after an onset under ON), by level.
    for (lo, hi) in [(-96.0, -58.0), (-58.0, -46.0), (-46.0, 0.0)] {
        let mut d: Vec<f32> = frames.iter().zip(&sung).filter(|(f, s)| **s && f.0 >= lo && f.0 < hi).map(|(f, _)| f.1).collect();
        d.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if !d.is_empty() {
            println!("  d' of sung analyses {lo}..{hi} dBFS: median {:.3}, p90 {:.3}", d[d.len() / 2], d[d.len() * 9 / 10]);
        }
    }
}
