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
    assert_eq!(s.voices, 3);
    assert_eq!(s.tuning, TuningName::FollowSinger);
    assert_eq!(s.humanize, 1.0);
    let core = s.core();
    let d = Settings::default();
    assert_eq!(core.mapping, Mapping::Absolute);
    assert_eq!(core.tuning, Tuning::FollowSinger);
    assert_eq!(core.max_sounding, 3);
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
