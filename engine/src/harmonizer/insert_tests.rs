//! The harmonizer insert on its own: settings, state, the undelayed lead, MIDI handling, CPU.
//! The way through the engine (routing, offsets, stop/clear/bypass) is in
//! `crate::engine::harmonizer_tests`.

use super::*;
use crate::engine::source::BlockEvent;
use crate::harmonizer::synth::{self, VOWEL_A};

const SR: u32 = 48_000;

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Run `x` (mono, copied to both channels) through `p` in 128-frame blocks; `events` are
/// (absolute frame, msg). Returns left, right.
fn run(p: &mut HarmonizerProcessor, x: &[f32], events: &[(usize, [u8; 3])]) -> (Vec<f32>, Vec<f32>) {
    let mut l = x.to_vec();
    let mut r = x.to_vec();
    let mut at = 0;
    while at < x.len() {
        let n = 128.min(x.len() - at);
        let ev: Vec<BlockEvent> = events
            .iter()
            .filter(|(f, _)| (at..at + n).contains(f))
            .map(|&(f, msg)| BlockEvent { offset: (f - at) as u32, msg })
            .collect();
        p.process_midi(&mut l[at..at + n], &mut r[at..at + n], &ev);
        at += n;
    }
    (l, r)
}

fn voice(seconds: f32) -> Vec<f32> {
    synth::held_vowel(SR, 220.0, seconds, VOWEL_A, 0.0).signal
}

#[test]
fn the_defaults_are_round_twos_d3_full() {
    let s = InsertSettings::default();
    assert_eq!(s.mix, 0.5);
    assert!(s.lead);
    assert_eq!(s.voices, 8, "every held key sounds");
    assert_eq!(s.tuning, TuningName::FollowSinger);
    assert_eq!(s.humanize, 1.0);
    let core = s.core();
    let d = Settings::default();
    assert_eq!(core.mapping, Mapping::Absolute);
    assert_eq!(core.tuning, Tuning::FollowSinger);
    assert_eq!(core.max_sounding, 8);
    assert!(!core.smart_voicing, "the player chooses the voicing");
    assert_eq!(core.detune_cents, d.detune_cents);
    assert_eq!(core.drift_cents, d.drift_cents);
    assert_eq!(core.timing_ms, d.timing_ms);
    assert!((core.voice_gain - d.voice_gain).abs() < 1e-5);
    assert_eq!(core.expression, d.expression);
    assert_eq!(core.low_body, d.low_body);
    // The lead is the insert's own, undelayed: the core mixes none.
    assert!(!core.lead);
    assert_eq!(s.direct_lead_gain(), 1.0);
}

#[test]
fn humanize_scales_detune_drift_and_timing_together_up_to_round_two() {
    let d = Settings::default();
    let mut s = InsertSettings { humanize: 0.5, ..Default::default() };
    let c = s.core();
    assert_eq!(c.detune_cents, d.detune_cents * 0.5);
    assert_eq!(c.drift_cents, d.drift_cents * 0.5);
    assert_eq!(c.timing_ms, d.timing_ms * 0.5);
    s.set_norm(param::HUMANIZE, 2.0);
    assert_eq!(s.core().timing_ms, d.timing_ms, "never beyond round 2's values");
}

#[test]
fn every_parameter_round_trips_through_its_normalised_value() {
    let mut s = InsertSettings::default();
    for id in 0..PARAMS as u32 {
        for n in [0.0f32, 0.25, 0.5, 1.0] {
            s.set_norm(id, n);
            let back = s.norm(id);
            let mut again = s;
            again.set_norm(id, back);
            assert_eq!(again, s, "param {id} at {n}");
        }
    }
    let mut s = InsertSettings::default();
    s.set_norm(param::VOICES, 1.0);
    assert_eq!(s.voices, VOICES as u32);
    s.set_norm(param::TUNING, 0.5);
    assert_eq!(s.tuning, TuningName::A440);
    assert_eq!(InsertSettings::text(param::TUNING, 1.0), "Correct lead");
    assert_eq!(InsertSettings::text(param::VOICE_GAIN, 30.0 / 36.0), "+0.0 dB");
}

#[test]
fn the_state_keeps_settings_and_keyboard() {
    let mut p = HarmonizerPlugin::new();
    p.set_param(param::MIX, 0.8);
    p.set_param(param::TUNING, 0.5);
    p.set_param(param::VOICES, 4.0 / 7.0);
    p.set_midi_input(MidiInput { device: Some("Keystation".into()), channel: Some(2) }).unwrap();
    let state = p.save_state().unwrap();
    let text = String::from_utf8(state.clone()).unwrap();
    assert!(text.contains("\"tuning\":\"a440\""), "{text}");
    assert!(text.contains("\"device\":\"Keystation\""), "{text}");

    let mut q = HarmonizerPlugin::new();
    q.load_state(&state).unwrap();
    assert_eq!(q.settings(), p.settings());
    assert_eq!(q.midi_input(), p.midi_input());
    assert!((q.param(u32::from(0u8)) - 0.8).abs() < 1e-6);
    assert_eq!(q.settings().voices, 5);
    // A state written by hand with missing fields takes the defaults for them.
    let mut r = HarmonizerPlugin::new();
    r.load_state(br#"{"version":1,"settings":{"voices":2}}"#).unwrap();
    assert_eq!(r.settings().voices, 2);
    assert_eq!(r.settings().mix, 0.5);
    assert!(r.load_state(b"not json").is_err());
    assert!(r.set_midi_input(MidiInput { device: None, channel: Some(17) }).is_err());
}

#[test]
fn latency_is_zero_except_when_the_lead_is_corrected() {
    let mut p = HarmonizerPlugin::new();
    let _ = p.processor(48_000);
    assert_eq!(p.latency(), 0);
    p.set_param(param::TUNING, 1.0);
    assert_eq!(p.latency(), 960);
    let _ = p.processor(44_100);
    assert_eq!(p.latency(), 882);
}

/// The lead leaves the insert on the sample it came in on - bit for bit while no key is held - and
/// the voices start later.
#[test]
fn the_lead_is_not_delayed() {
    let mut plug = HarmonizerPlugin::new();
    let mut p = plug.processor(SR);
    let x = voice(1.0);
    let (l, r) = run(&mut p, &x, &[]);
    assert_eq!(l, x, "no key: the lead passes untouched");
    assert_eq!(r, x);

    // With a key: lead + voice. The difference to the input is the voice alone (the lead in it is
    // still the input, on its sample), nothing before the key.
    let mut p = plug.processor(SR);
    let key = 12_000;
    let (l, _) = run(&mut p, &x, &[(key, [0x90, 64, 110])]);
    let diff: Vec<f32> = l.iter().zip(&x).map(|(a, b)| a - b).collect();
    assert!(diff[..key].iter().all(|v| *v == 0.0), "nothing before the key");
    assert!(rms(&diff[key + 4_800..]) > 0.02, "the voice is there: {}", rms(&diff[key + 4_800..]));
}

#[test]
fn mix_and_lead_set_the_two_levels() {
    let x = voice(0.6);
    // Lead off: only voices, and without a key nothing at all.
    let mut plug = HarmonizerPlugin::new();
    plug.set_param(param::LEAD, 0.0);
    let (l, _) = run(&mut plug.processor(SR), &x, &[]);
    assert!(l.iter().all(|v| v.abs() < 1e-9));
    // Mix 1: harmonies only - the lead is gone too.
    let mut plug = HarmonizerPlugin::new();
    plug.set_param(param::MIX, 1.0);
    let (l, _) = run(&mut plug.processor(SR), &x, &[]);
    assert!(l.iter().all(|v| v.abs() < 1e-9));
    // Mix 0.25: the lead at full level (the dry side is flat below 0.5).
    let mut plug = HarmonizerPlugin::new();
    plug.set_param(param::MIX, 0.25);
    let (l, _) = run(&mut plug.processor(SR), &x, &[]);
    assert_eq!(l, x);
}

#[test]
fn a_parameter_change_reaches_the_running_processor() {
    let x = voice(0.6);
    let mut plug = HarmonizerPlugin::new();
    let mut p = plug.processor(SR);
    let (l, _) = run(&mut p, &x[..12_000], &[]);
    assert_eq!(l, x[..12_000]);
    plug.set_param(param::LEAD, 0.0);
    let (l, _) = run(&mut p, &x[12_000..], &[]);
    assert!(l.iter().all(|v| v.abs() < 1e-9), "the next block hears it");
}

fn voices_on(p: &HarmonizerProcessor) -> usize {
    p.core().voices.iter().filter(|v| v.on).count()
}

#[test]
fn only_the_chosen_channel_plays_and_the_pedal_holds() {
    let mut plug = HarmonizerPlugin::new();
    plug.set_midi_input(MidiInput { device: None, channel: Some(2) }).unwrap();
    let mut p = plug.processor(SR);
    let x = vec![0.0; 256];
    run(&mut p, &x, &[(0, [0x90, 60, 100])]);
    assert_eq!(voices_on(&p), 0, "channel 1 is not the insert's");
    run(&mut p, &x, &[(0, [0x91, 60, 100]), (10, [0x91, 64, 100])]);
    assert_eq!(voices_on(&p), 2);
    // Pedal down, keys up: still held. Pedal up: gone.
    run(&mut p, &x, &[(0, [0xB1, 64, 127]), (5, [0x81, 60, 0]), (6, [0x91, 64, 0])]);
    assert_eq!(voices_on(&p), 2);
    run(&mut p, &x, &[(0, [0xB1, 64, 0])]);
    assert_eq!(voices_on(&p), 0);
    // Every channel again.
    plug.set_midi_input(MidiInput::default()).unwrap();
    run(&mut p, &x, &[(0, [0x9F, 60, 100])]);
    assert_eq!(voices_on(&p), 1);
    // All notes off.
    run(&mut p, &x, &[(0, [0xBF, 123, 0])]);
    assert_eq!(voices_on(&p), 0);
}

#[test]
fn release_ends_every_voice_and_the_pedal() {
    let plug = &mut HarmonizerPlugin::new();
    let mut p = plug.processor(SR);
    let x = vec![0.0; 128];
    run(&mut p, &x, &[(0, [0xB0, 64, 127]), (1, [0x90, 60, 100]), (2, [0x90, 67, 100])]);
    assert_eq!(voices_on(&p), 2);
    p.release();
    assert_eq!(voices_on(&p), 0);
    // The pedal is forgotten too: a key let go now ends its voice.
    run(&mut p, &x, &[(0, [0x90, 62, 100]), (10, [0x80, 62, 0])]);
    assert_eq!(voices_on(&p), 0);
}

/// It works in front of the recorder unless told otherwise; switching the place ends every voice
/// (from then on it hears another signal), and the setting is saved with the state.
#[test]
fn the_input_stage_is_the_default_and_a_switch_releases() {
    let plug = &mut HarmonizerPlugin::new();
    assert_eq!(plug.settings().harmonize, HarmonizeAt::Input);
    let mut p = plug.processor(SR);
    assert!(p.input_stage());
    let x = vec![0.0; 128];
    run(&mut p, &x, &[(0, [0x90, 60, 100]), (1, [0x90, 67, 100])]);
    assert_eq!(voices_on(&p), 2);
    plug.set_param(param::HARMONIZE, 1.0);
    assert!(!p.input_stage());
    assert_eq!(InsertSettings::text(param::HARMONIZE, 1.0), "Playback (live keys)");
    run(&mut p, &x, &[]);
    assert_eq!(voices_on(&p), 0, "the switch ended the chord");
    let saved = plug.save_state().unwrap();
    let mut other = HarmonizerPlugin::new();
    other.load_state(&saved).unwrap();
    assert_eq!(other.settings().harmonize, HarmonizeAt::Playback);
    let json = String::from_utf8(saved).unwrap();
    assert!(json.contains("\"harmonize\":\"playback\""), "{json}");
}

/// Events are applied on their frame: a key at offset 64 of a block and one at offset 0 of the next
/// give the same output as one long call with both.
#[test]
fn events_act_on_their_frame_inside_a_block() {
    let x = voice(0.5);
    let key = 6_000 + 64;
    let mut a = HarmonizerPlugin::new().processor(SR);
    let (la, _) = run(&mut a, &x, &[(key, [0x90, 67, 100])]);
    // The same key one frame later sounds one frame later.
    let mut b = HarmonizerPlugin::new().processor(SR);
    let (lb, _) = run(&mut b, &x, &[(key + 1, [0x90, 67, 100])]);
    assert_ne!(la, lb);
    let first = |l: &[f32]| l.iter().zip(&x).position(|(o, i)| (o - i).abs() > 1e-6).unwrap();
    let (fa, fb) = (first(&la), first(&lb));
    assert!(fa > key && fb > fa, "{fa} {fb}");
}

#[test]
fn the_insert_path_does_not_allocate() {
    let x = voice(1.0);
    let mut plug = HarmonizerPlugin::new();
    let mut p = plug.processor(SR);
    let mut l = vec![0.0; 128];
    let mut r = vec![0.0; 128];
    let events = [
        BlockEvent { offset: 3, msg: [0x90, 64, 100] },
        BlockEvent { offset: 40, msg: [0x90, 67, 90] },
        BlockEvent { offset: 90, msg: [0xB0, 64, 127] },
    ];
    let offs = [
        BlockEvent { offset: 0, msg: [0x80, 64, 0] },
        BlockEvent { offset: 1, msg: [0x80, 67, 0] },
        BlockEvent { offset: 2, msg: [0xB0, 64, 0] },
    ];
    let before = crate::rt::counts();
    {
        let _armed = crate::rt::arm();
        for (k, block) in x.chunks(128).enumerate() {
            let n = block.len();
            l[..n].copy_from_slice(block);
            r[..n].copy_from_slice(block);
            if k == 100 {
                plug.set_param(param::TUNING, 1.0);
            }
            let ev: &[BlockEvent] = match k % 50 {
                0 => &events,
                25 => &offs,
                _ => &[],
            };
            p.process_midi(&mut l[..n], &mut r[..n], ev);
            if k == 300 {
                p.release();
            }
        }
    }
    let used = crate::rt::counts().since(before);
    assert!(used.is_zero(), "{used:?}");
}

/// CPU of one instance: three voices on a sung vowel, 128-frame blocks. Printed, not asserted (a
/// debug build is slow); `cargo test --release -- --ignored --nocapture harmonizer_insert_cpu`.
#[test]
#[ignore]
fn harmonizer_insert_cpu() {
    let x = synth::phrase(SR).signal;
    for voices in [3u32, 8] {
        let mut plug = HarmonizerPlugin::new();
        plug.set_param(param::VOICES, (voices - 1) as f64 / 7.0);
        let mut p = plug.processor(SR);
        let mut l = vec![0.0; 128];
        let mut r = vec![0.0; 128];
        let chord: Vec<BlockEvent> = [55u8, 59, 62, 64, 67, 71, 74, 76][..voices as usize]
            .iter()
            .map(|&n| BlockEvent { offset: 0, msg: [0x90, n, 100] })
            .collect();
        let started = std::time::Instant::now();
        let mut blocks = 0u64;
        for _ in 0..3 {
            for (k, block) in x.chunks_exact(128).enumerate() {
                l.copy_from_slice(block);
                r.copy_from_slice(block);
                p.process_midi(&mut l, &mut r, if k == 0 { &chord } else { &[] });
                blocks += 1;
            }
        }
        let per_block = started.elapsed().as_secs_f64() / blocks as f64;
        let budget = 128.0 / f64::from(SR);
        println!(
            "harmonizer insert, {voices} voices: {:.1} µs per 128-frame block = {:.2} % of the callback",
            per_block * 1e6,
            per_block / budget * 100.0
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Every held key sounds (the report: "sometimes it does not take a key - I play a jazz chord and
// only hear the fifth, then I play it again and suddenly I hear it")
// ---------------------------------------------------------------------------------------------

/// C3 E3 Bb3 D4 A4: a jazz voicing (C13 without the fifth, rootless above) full of what round 2's
/// selection avoided: Bb3-A4 is a minor ninth, D4 a second away from many sung notes.
const JAZZ: [u8; 5] = [48, 52, 58, 62, 69];

/// Amplitude (dB) of the sinusoid at `hz` in `x` (Hann-windowed single-bin DFT).
fn level_db(x: &[f32], hz: f32) -> f32 {
    let n = x.len() as f64;
    let (mut re, mut im, mut ws) = (0.0f64, 0.0f64, 0.0f64);
    for (i, &v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos();
        let ph = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(SR);
        re += f64::from(v) * w * ph.cos();
        im -= f64::from(v) * w * ph.sin();
        ws += w;
    }
    (20.0 * (2.0 * (re * re + im * im).sqrt() / ws + 1e-12).log10()) as f32
}

fn hz(n: u8) -> f32 {
    crate::harmonizer::note_hz(f32::from(n))
}

/// A harmonies-only insert (Lead off, so the output holds only the voices); defaults otherwise.
fn harmonies_only() -> (HarmonizerPlugin, HarmonizerProcessor) {
    let mut plug = HarmonizerPlugin::new();
    plug.set_param(param::LEAD, 0.0);
    let p = plug.processor(SR);
    (plug, p)
}

/// Frames `a..b` of `x` through `p` with the events (absolute frames) that fall in them; (L, R).
fn play(p: &mut HarmonizerProcessor, x: &[f32], a: usize, b: usize, events: &[(usize, [u8; 3])]) -> Vec<(f32, f32)> {
    let ev: Vec<(usize, [u8; 3])> = events
        .iter()
        .filter(|(f, _)| (a..b).contains(f))
        .map(|&(f, m)| (f - a, m))
        .collect();
    let (l, r) = run(p, &x[a..b], &ev);
    l.into_iter().zip(r).collect()
}

/// Level (dB, power sum of both channels: a voice's pan depends on the slot it gets) at each
/// key's pitch over the steady part of a chord struck at `on`.
fn levels_at(out: &[(f32, f32)], on: usize, keys: &[u8]) -> Vec<f32> {
    let s = SR as usize;
    let w = &out[on + s * 15 / 100..on + s * 45 / 100];
    let l: Vec<f32> = w.iter().map(|v| v.0).collect();
    let r: Vec<f32> = w.iter().map(|v| v.1).collect();
    keys.iter()
        .map(|&k| {
            let (a, b) = (level_db(&l, hz(k)), level_db(&r, hz(k)));
            10.0 * (10f32.powf(a / 10.0) + 10f32.powf(b / 10.0)).log10()
        })
        .collect()
}

fn keys_on(p: &HarmonizerProcessor) -> Vec<u8> {
    let mut k: Vec<u8> = p.core().voices.iter().filter(|v| v.on && !v.muted).map(|v| v.note).collect();
    k.sort_unstable();
    k
}

/// Sing `lead` and strike `keys` (all on one frame) `cycles` times: held 0.5 s, 0.2 s apart.
/// Per cycle the keys the core lets sound and the level at each key's pitch; and the lead's own
/// fundamental level as the reference.
fn chord_cycles(lead: u8, keys: &[u8], velocity: u8, cycles: usize) -> (Vec<Vec<u8>>, Vec<Vec<f32>>, f32) {
    let s = SR as usize;
    let x = synth::held_vowel(SR, hz(lead), 0.5 + 0.7 * cycles as f32, VOWEL_A, 0.0).signal;
    let (_plug, mut p) = harmonies_only();
    let mut out = Vec::new();
    let mut sounding = Vec::new();
    let mut levels = Vec::new();
    let mut at = 0;
    for c in 0..cycles {
        let on = s * 3 / 10 + c * s * 7 / 10;
        let off = on + s / 2;
        let mut ev: Vec<(usize, [u8; 3])> = keys.iter().map(|&k| (on, [0x90, k, velocity])).collect();
        ev.extend(keys.iter().map(|&k| (off, [0x80, k, 0])));
        out.extend(play(&mut p, &x, at, on + s / 4, &ev));
        sounding.push(keys_on(&p));
        out.extend(play(&mut p, &x, on + s / 4, off + s / 5, &ev));
        at = off + s / 5;
        levels.push(levels_at(&out, on, keys));
    }
    (sounding, levels, level_db(&x[s / 2..s], hz(lead)))
}

/// The report, with Voices = 8 as he had it: round 2's selection chose by clashes with the note
/// sung at the moment of the strike and dropped keys of a jazz voicing, differently each time.
/// Now every key sounds, every time, whatever the lead sings. A dropped key measured 50-75 dB
/// below the others; a sounding one is within 25 dB of the lead's fundamental (the level of one
/// PSOLA voice at its fundamental wobbles by up to ~13 dB over time at simple ratios such as a
/// fifth up - the grain pattern repeats every two source periods - which is not a lost key).
#[test]
fn a_jazz_voicing_sounds_whole_whatever_the_lead_sings() {
    assert_eq!(HarmonizerPlugin::new().settings().voices, 8);
    for lead in [55u8, 57, 58, 60, 62, 64, 69] {
        let (sounding, levels, reference) = chord_cycles(lead, &JAZZ, 100, 3);
        println!("lead {lead}: reference {reference:.1} dB, sounding {sounding:?}, levels {levels:.1?}");
        for (c, l) in levels.iter().enumerate() {
            assert_eq!(sounding[c], JAZZ, "lead {lead}, cycle {c}");
            for (k, db) in l.iter().enumerate() {
                assert!(*db > reference - 25.0, "lead {lead}, cycle {c}, key {}: {db:.1} dB vs {reference:.1}", JAZZ[k]);
            }
        }
    }
}

/// The level measure tells a sounding key from a missing one: without C3 nothing is at C3.
#[test]
fn a_missing_key_shows_as_missing() {
    let (_, with, _) = chord_cycles(57, &JAZZ, 100, 1);
    let (_, without, _) = chord_cycles(57, &[52, 58, 62, 69], 100, 1);
    let s = SR as usize;
    let x = synth::held_vowel(SR, hz(57), 1.0, VOWEL_A, 0.0).signal;
    let (_plug, mut p) = harmonies_only();
    let ev: Vec<(usize, [u8; 3])> = [52u8, 58, 62, 69].iter().map(|&k| (s * 3 / 10, [0x90, k, 100])).collect();
    let out = play(&mut p, &x, 0, x.len(), &ev);
    let absent = levels_at(&out, s * 3 / 10, &[48])[0];
    println!("C3 held {:.1} dB, not held {absent:.1} dB (others {without:.1?})", with[0][0]);
    assert!(with[0][0] - absent > 20.0, "{with:?} {absent}");
}

/// Soft playing: the SL73 sends 10-60 for a gentle touch. With the square-root curve velocity 25
/// is -7 dB and velocity 10 -11 dB against full velocity (with the default voice gain of -4.4 dB:
/// -11.5 and -15.5 dB against the lead) - quieter, never gone. A floor of -12 dB keeps it so with
/// a steep curve too.
#[test]
fn soft_velocities_stay_audible() {
    let d = InsertSettings::default().core();
    let rel = |v: u8| 20.0 * (crate::harmonizer::velocity_gain(&d, v) / crate::harmonizer::velocity_gain(&d, 127)).log10();
    println!("velocity 10: {:.1} dB, 25: {:.1} dB, 60: {:.1} dB against 127", rel(10), rel(25), rel(60));
    assert!((rel(10) + 11.0).abs() < 0.2 && (rel(25) + 7.1).abs() < 0.2);
    let steep = Settings { velocity_curve: 2.0, ..d };
    let floor = crate::harmonizer::velocity_gain(&steep, 10) / crate::harmonizer::velocity_gain(&steep, 127);
    assert!((20.0 * floor.log10() + 12.0).abs() < 0.1, "{floor}");
    // Measured: every key of the chord at velocity 10 and 25 is there, at about that much less.
    let (_, full, _) = chord_cycles(57, &JAZZ, 127, 1);
    for vel in [10u8, 25] {
        let (sounding, soft, _) = chord_cycles(57, &JAZZ, vel, 1);
        assert_eq!(sounding[0], JAZZ);
        for (k, (a, b)) in soft[0].iter().zip(&full[0]).enumerate() {
            let drop = b - a;
            println!("velocity {vel}, key {}: {drop:.1} dB below velocity 127", JAZZ[k]);
            assert!(drop > rel(vel).abs() - 3.0 && drop < rel(vel).abs() + 3.0, "{vel} {k}: {drop}");
        }
    }
}

/// Keys struck while the singer breathes (unvoiced, no confirmed lead note yet) start their voices
/// at once; they sing as soon as he does. Nothing gates a voice on the lead's state.
#[test]
fn keys_struck_in_a_rest_sing_when_the_voice_comes() {
    use synth::Part;
    let s = SR as usize;
    let x = synth::render(
        SR,
        &[Part::Rest { seconds: 0.4 }, Part::Vowel { hz: hz(57), to_hz: hz(57), seconds: 0.8, formants: VOWEL_A }],
        0.0,
        3,
    )
    .signal;
    let (_plug, mut p) = harmonies_only();
    let ev: Vec<(usize, [u8; 3])> = JAZZ.iter().map(|&k| (s / 10, [0x90, k, 80])).collect();
    let out = play(&mut p, &x, 0, s / 5, &ev);
    assert_eq!(keys_on(&p), JAZZ, "held in the rest");
    let mut out = out;
    out.extend(play(&mut p, &x, s / 5, x.len(), &ev));
    let l = levels_at(&out, s * 6 / 10, &JAZZ);
    let reference = level_db(&x[s * 6 / 10..s], hz(57));
    println!("struck in the rest: {l:.1?} (lead {reference:.1})");
    assert!(l.iter().all(|&db| db > reference - 15.0), "{l:?}");
}

/// Re-striking the chord fast (release and strike again 20 ms later, while the old voices still
/// fade): with eight voices and five keys the fading ones are taken over, and every key sounds.
#[test]
fn fast_restrikes_lose_no_key() {
    let s = SR as usize;
    let x = synth::held_vowel(SR, hz(60), 1.5, VOWEL_A, 0.0).signal;
    let (_plug, mut p) = harmonies_only();
    let mut ev = Vec::new();
    for c in 0..5 {
        let on = s / 5 + c * s / 10;
        ev.extend(JAZZ.iter().map(|&k| (on, [0x90, k, 90])));
        ev.extend(JAZZ.iter().map(|&k| (on + s / 10 - s / 50, [0x80, k, 0])));
    }
    let last = s / 5 + 5 * s / 10;
    ev.extend(JAZZ.iter().map(|&k| (last, [0x90, k, 90])));
    let out = play(&mut p, &x, 0, x.len(), &ev);
    assert_eq!(keys_on(&p), JAZZ);
    let l = levels_at(&out, last, &JAZZ);
    let reference = level_db(&x[s / 2..s], hz(60));
    println!("after fast restrikes: {l:.1?} (lead {reference:.1})");
    assert!(l.iter().all(|&db| db > reference - 15.0), "{l:?}");
}

/// Voices turned down below the keys held: the lowest key and the most recently struck sound,
/// whatever the lead sings; a released one makes room for a held one.
#[test]
fn fewer_voices_keep_the_lowest_and_the_newest_keys() {
    let (mut plug, mut p) = harmonies_only();
    plug.set_param(param::VOICES, 3.0 / 7.0); // 4 voices
    let x = synth::held_vowel(SR, hz(62), 0.5, VOWEL_A, 0.0).signal;
    let ev: Vec<(usize, [u8; 3])> = [48u8, 52, 58, 62, 69, 74].iter().enumerate().map(|(i, &k)| (1000 + 10 * i, [0x90, k, 100])).collect();
    play(&mut p, &x, 0, 4000, &ev);
    assert_eq!(keys_on(&p), vec![48, 62, 69, 74]);
    play(&mut p, &x, 4000, 4200, &[(4100, [0x80, 74, 0])]);
    assert_eq!(keys_on(&p), vec![48, 58, 62, 69]);
    // One voice: the newest key alone.
    plug.set_param(param::VOICES, 0.0);
    play(&mut p, &x, 4200, 4400, &[(4300, [0x90, 50, 100])]);
    assert_eq!(keys_on(&p), vec![50]);
}

/// More keys than the eight voices: the ninth takes the oldest voice, never the bass.
#[test]
fn a_ninth_key_takes_the_oldest_voice_but_not_the_bass() {
    let (_plug, mut p) = harmonies_only();
    let x = vec![0.0; 2000];
    let keys = [36u8, 60, 62, 64, 65, 67, 69, 71];
    let mut ev: Vec<(usize, [u8; 3])> = keys.iter().enumerate().map(|(i, &k)| (100 + i, [0x90, k, 100])).collect();
    ev.push((500, [0x90, 72, 100]));
    play(&mut p, &x, 0, 2000, &ev);
    assert_eq!(keys_on(&p), vec![36, 62, 64, 65, 67, 69, 71, 72]);
}

/// A state saved with the old default (3 voices) keeps its 3 - it cannot be told from a 3 set by
/// hand. A state without a `voices` value gets the new default, 8.
#[test]
fn saved_voices_are_kept_and_a_missing_value_is_eight() {
    let mut plug = HarmonizerPlugin::new();
    plug.load_state(br#"{"version":1,"settings":{"voices":3}}"#).unwrap();
    assert_eq!(plug.settings().voices, 3);
    plug.load_state(br#"{"version":1,"settings":{"mix":0.5}}"#).unwrap();
    assert_eq!(plug.settings().voices, 8);
}

/// A quiet singer: a vowel at -50 and -60 dBFS RMS (the user's takes sit around -46 dBFS on
/// average, softer phrases well below) is harmonized - every voice sings its key's pitch from
/// voiced grains, not the unshifted input at the unvoiced level as under round 2's -46 dBFS gate.
#[test]
fn a_quiet_voice_is_harmonized() {
    let s = SR as usize;
    for dbfs in [-40.0f32, -50.0, -60.0] {
        let mut x = synth::held_vowel(SR, hz(57), 1.0, VOWEL_A, 0.0).signal;
        let g = 10f32.powf(dbfs / 20.0) / rms(&x[s / 4..3 * s / 4]);
        x.iter_mut().for_each(|v| *v *= g);
        let (_plug, mut p) = harmonies_only();
        let ev: Vec<(usize, [u8; 3])> = JAZZ.iter().map(|&k| (s / 10, [0x90, k, 100])).collect();
        let mut out = play(&mut p, &x, 0, s * 6 / 10, &ev);
        // Every voice is on voiced grains at its key (an unvoiced grain reports -1).
        for v in p.core().voices.iter().filter(|v| v.on) {
            let cents = 1200.0 * (v.cur_target / hz(v.note)).log2();
            assert!(v.cur_target > 0.0 && cents.abs() < 15.0, "{dbfs} dBFS, key {}: {} Hz", v.note, v.cur_target);
        }
        out.extend(play(&mut p, &x, s * 6 / 10, x.len(), &ev));
        let l = levels_at(&out, s * 3 / 10, &JAZZ);
        let reference = level_db(&x[s / 2..s], hz(57));
        println!("{dbfs} dBFS: lead fundamental {reference:.1} dB, keys {l:.1?}");
        assert!(l.iter().all(|&db| db > reference - 25.0), "{dbfs}: {l:?} vs {reference}");
    }
}
