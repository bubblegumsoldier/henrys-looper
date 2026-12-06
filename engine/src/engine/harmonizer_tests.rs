//! The harmonizer insert in the engine, offline: which keys reach it and on which frame, that the
//! lead is not delayed by it, and that no voice hangs after a stop, a clear, a bypass or a keyboard
//! that goes away. The insert on its own is tested in `crate::harmonizer::insert`.

use std::sync::{Arc, Mutex};

use rtrb::Producer;

use super::command::Command;
use super::insert::{
    Insert, InsertMsg, InsertProcessor, InsertSender, InsertShared, InsertTarget, PluginTransport,
    insert_channel,
};
use super::sim::{Played, Sim, SimSpec, TrackSpec};
use super::source::testing::Recorder;
use super::source::{
    BlockEvent, FeedMsg, FeedSender, Instrument, InstrumentMsg, InstrumentSender, LiveEvent,
    SourceShared, TrackRoute, port_feed, source_channel,
};
use crate::harmonizer::insert::HarmonizerPlugin;
use crate::harmonizer::synth::{self, VOWEL_A};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
/// Output latency of the simulated device, in frames.
const OUT: u64 = 300;
/// `C`: output latency plus one block - where a key played while `m` is heard is rendered.
const C: u64 = OUT + BLOCK as u64;

type Seen = Arc<Mutex<Vec<(u64, [u8; 3])>>>;

/// An insert that only notes what it is given, at absolute output positions.
struct Watch {
    seen: Seen,
    at: u64,
}

impl InsertProcessor for Watch {
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32]) {}

    fn set_transport(&mut self, transport: &PluginTransport) {
        self.at = transport.continuous;
    }

    fn process_midi(&mut self, _left: &mut [f32], _right: &mut [f32], events: &[BlockEvent]) {
        let mut seen = self.seen.lock().unwrap();
        for e in events {
            seen.push((self.at + u64::from(e.offset), e.msg));
        }
    }
}

pub(super) fn route(ports: u32, channels: u16) -> TrackRoute {
    TrackRoute {
        ports,
        channels,
        low: 0,
        high: 127,
    }
}

pub(super) struct Rig {
    pub(super) sim: Sim,
    inserts: InsertSender,
    pub(super) feeds: FeedSender,
    _instruments: InstrumentSender,
    keys: Vec<Producer<LiveEvent>>,
}

/// An audio track 0 (monitored, the voice on input 1), `extra_instrument` adds an instrument track
/// 1; two MIDI ports attached; the clock running.
pub(super) fn rig(played: Played, extra_instrument: bool) -> Rig {
    let mut tracks = vec![TrackSpec::on(0).monitoring()];
    if extra_instrument {
        tracks.push(TrackSpec::instrument());
    }
    let mut sim = Sim::new(
        SimSpec {
            tracks,
            loopback_channel: None,
            block: BLOCK,
            bars: 4,
            ..SimSpec::default()
        },
        played,
    );
    let (instruments, mut feeds, endpoint) = source_channel(16);
    sim.core.attach_sources(endpoint, BLOCK * 4);
    let (inserts, endpoint) = insert_channel(16);
    sim.core.attach_inserts(endpoint);
    sim.with_clock(OUT);
    let mut keys = Vec::new();
    for port in 0..2 {
        let (tx, handle) = port_feed();
        feeds.send(FeedMsg::Attach(handle.take_feed(port).unwrap())).unwrap();
        keys.push(tx);
    }
    Rig {
        sim,
        inserts,
        feeds,
        _instruments: instruments,
        keys,
    }
}

impl Rig {
    fn install(&mut self, processor: impl InsertProcessor + 'static) -> Arc<InsertShared> {
        let shared = InsertShared::new(0);
        self.inserts
            .send(InsertMsg::Install {
                target: InsertTarget::Track(0),
                slot: 0,
                insert: Insert::new(Box::new(processor), shared.clone()),
            })
            .unwrap();
        shared
    }

    pub(super) fn harmonizer(&mut self) -> Arc<InsertShared> {
        let p = HarmonizerPlugin::new().processor(RATE);
        self.install(p)
    }

    /// Play `msg` on `port` at the moment the musician hears output position `heard`.
    pub(super) fn play(&mut self, port: usize, heard: u64, msg: [u8; 3]) {
        let t = self.sim.heard_ns(heard);
        self.sim.run_to(heard + OUT);
        self.keys[port].push(LiveEvent { host_ns: t, msg }).unwrap();
    }
}

pub(super) fn voice() -> Played {
    let x = synth::held_vowel(RATE, 220.0, 8.0, VOWEL_A, 0.0).signal;
    Box::new(move |k, c| if c == 0 { x.get(k as usize).copied().unwrap_or(0.0) } else { 0.0 })
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// A key is handed to the insert on the frame it belongs to - `C` after the moment the musician
/// heard - not at the start of the block it arrived in.
#[test]
fn keys_reach_the_insert_on_their_frame() {
    let mut rig = rig(Box::new(|_, _| 0.0), false);
    let seen: Seen = Arc::default();
    rig.install(Watch {
        seen: Arc::clone(&seen),
        at: 0,
    });
    rig.feeds
        .send(FeedMsg::Route {
            track: 0,
            route: route(1, TrackRoute::ALL_CHANNELS),
        })
        .unwrap();
    rig.sim.run_blocks(4);
    let heard = [10_037u64, 10_100, 23_333];
    rig.play(0, heard[0], [0x90, 60, 100]);
    rig.play(0, heard[1], [0x90, 64, 90]);
    rig.play(0, heard[2], [0x80, 60, 0]);
    rig.sim.run_to(30_000);
    let got = seen.lock().unwrap().clone();
    assert_eq!(
        got,
        vec![
            (heard[0] + C, [0x90, 60, 100]),
            (heard[1] + C, [0x90, 64, 90]),
            (heard[2] + C, [0x80, 60, 0]),
        ]
    );
    // Not on a block boundary: the offsets inside the block are real.
    assert!(got.iter().any(|(at, _)| at % BLOCK as u64 != 0));
}

/// Only the chosen port and channel reach the insert; an instrument track listening to the same
/// keyboard gets the same keys - both play, as intended.
#[test]
fn device_and_channel_filter_and_an_instrument_hears_the_same_keys() {
    let mut rig = rig(Box::new(|_, _| 0.0), true);
    let seen: Seen = Arc::default();
    rig.install(Watch {
        seen: Arc::clone(&seen),
        at: 0,
    });
    // The harmonizer: port 1, channel 2. The instrument: port 1, every channel.
    rig.feeds
        .send(FeedMsg::Route {
            track: 0,
            route: route(1 << 1, 1 << 1),
        })
        .unwrap();
    rig.feeds
        .send(FeedMsg::Route {
            track: 1,
            route: route(1 << 1, TrackRoute::ALL_CHANNELS),
        })
        .unwrap();
    let played: Seen = Arc::default();
    rig._instruments
        .send(InstrumentMsg::Install {
            track: 1,
            instrument: Instrument::new(
                Box::new(Recorder {
                    seen: Arc::clone(&played),
                    blocks: 0,
                    frames: 0,
                }),
                SourceShared::new(0),
            ),
        })
        .unwrap();
    rig.sim.run_blocks(4);
    rig.play(0, 5_000, [0x91, 60, 100]); // other device
    rig.play(1, 6_000, [0x90, 61, 100]); // other channel
    rig.play(1, 7_000, [0x91, 62, 100]); // this one
    rig.sim.run_to(12_000);
    let got: Vec<u8> = seen.lock().unwrap().iter().map(|e| e.1[1]).collect();
    assert_eq!(got, vec![62]);
    let inst: Vec<u8> = played.lock().unwrap().iter().map(|e| e.1[1]).collect();
    assert_eq!(inst, vec![61, 62], "the instrument track hears its keys too");
}

/// While no key is held the harmonizer hands the track's signal on untouched: the singer is not
/// delayed by it, not by a sample.
#[test]
fn the_lead_is_not_delayed_in_the_track() {
    let mut plain = rig(voice(), false);
    let mut with = rig(voice(), false);
    with.harmonizer();
    with.feeds
        .send(FeedMsg::Route {
            track: 0,
            route: route(1, TrackRoute::ALL_CHANNELS),
        })
        .unwrap();
    // `plain` has an empty rack slot's worth of nothing: a pass-through insert keeps it on the
    // block path, so both render the same way.
    struct Pass;
    impl InsertProcessor for Pass {
        fn process(&mut self, _l: &mut [f32], _r: &mut [f32]) {}
    }
    plain.install(Pass);
    plain.sim.run_to(RATE as u64);
    with.sim.run_to(RATE as u64);
    assert!(rms(&plain.sim.out_l[24_000..]) > 0.01, "the voice is heard");
    assert_eq!(plain.sim.out_l, with.sim.out_l);
    assert_eq!(plain.sim.out_r, with.sim.out_r);
}

/// What happens to a held chord. Two engines get the same voice and the same commands; only one
/// gets the keys. Their difference is the harmonies.
struct Pair {
    keyed: Rig,
    plain: Rig,
    shared: Arc<InsertShared>,
}

const KEY_AT: u64 = 24_000;

fn pair() -> Pair {
    let mut keyed = rig(voice(), false);
    let mut plain = rig(voice(), false);
    let shared = keyed.harmonizer();
    plain.harmonizer();
    for r in [&mut keyed, &mut plain] {
        r.feeds
            .send(FeedMsg::Route {
                track: 0,
                route: route(1, TrackRoute::ALL_CHANNELS),
            })
            .unwrap();
        r.sim.send(Command::TransportStart { at: 0 });
    }
    keyed.play(0, KEY_AT, [0x90, 64, 110]);
    keyed.play(0, KEY_AT + 10, [0x90, 69, 110]);
    plain.sim.run_to(keyed.sim.pos());
    Pair { keyed, plain, shared }
}

impl Pair {
    fn run_to(&mut self, pos: u64) {
        self.keyed.sim.run_to(pos);
        self.plain.sim.run_to(pos);
    }

    fn send(&mut self, cmd: Command) {
        self.keyed.sim.send(cmd);
        self.plain.sim.send(cmd);
    }

    /// RMS of the harmonies in `from..to`.
    fn harmonies(&self, from: u64, to: u64) -> f32 {
        let (a, b) = (&self.keyed.sim.out_l, &self.plain.sim.out_l);
        let d: Vec<f32> = (from as usize..to as usize).map(|i| a[i] - b[i]).collect();
        rms(&d)
    }
}

/// Without any of the events below the chord keeps sounding - the control for the others.
#[test]
fn a_held_chord_keeps_sounding() {
    let mut p = pair();
    p.run_to(3 * RATE as u64);
    assert!(p.harmonies(48_000, 72_000) > 0.01, "{}", p.harmonies(48_000, 72_000));
    assert!(p.harmonies(120_000, 144_000) > 0.01);
    assert_eq!(p.harmonies(0, KEY_AT), 0.0, "nothing before the keys");
}

/// The voices fade out (50 ms release) and stay silent - the last 0.4 s of each run are checked.
fn silent_after(p: &Pair, from: u64) {
    let h = p.harmonies(from, from + 19_200);
    assert!(h < 1e-4, "voices still sound: {h}");
}

#[test]
fn a_transport_stop_releases_the_voices() {
    let mut p = pair();
    p.run_to(72_000);
    assert!(p.harmonies(48_000, 72_000) > 0.01);
    p.send(Command::TransportStop);
    p.run_to(120_000);
    silent_after(&p, 100_800);
}

#[test]
fn clearing_the_track_releases_the_voices() {
    let mut p = pair();
    p.run_to(72_000);
    p.send(Command::ClearTrack { track: 0, at: 72_000 });
    p.run_to(120_000);
    silent_after(&p, 100_800);
}

/// The keys go up while the insert is bypassed - their note offs never reach it. Back in, nothing
/// may be left of the chord.
#[test]
fn a_bypass_releases_the_voices() {
    let mut p = pair();
    p.run_to(72_000);
    p.shared.set_bypass(true);
    p.keyed.play(0, 80_000, [0x80, 64, 0]);
    p.keyed.play(0, 80_000, [0x80, 69, 0]);
    p.run_to(96_000);
    p.shared.set_bypass(false);
    p.run_to(140_000);
    silent_after(&p, 120_000);
}

/// The keyboard is unplugged while the chord is held: no note off will ever come from it.
#[test]
fn a_keyboard_that_goes_away_releases_the_voices() {
    let mut p = pair();
    p.run_to(72_000);
    p.keyed.feeds.send(FeedMsg::Detach { port: 0 }).unwrap();
    p.plain.feeds.send(FeedMsg::Detach { port: 0 }).unwrap();
    p.run_to(120_000);
    silent_after(&p, 100_800);
}

/// The track's panic (and the global one) end its keys, as for an instrument.
#[test]
fn a_panic_releases_the_voices() {
    let mut p = pair();
    p.run_to(72_000);
    p.keyed.feeds.send(FeedMsg::Panic { track: 0 }).unwrap();
    p.run_to(120_000);
    silent_after(&p, 100_800);
    // And the global one, after a new chord.
    p.keyed.play(0, 130_000, [0x90, 67, 110]);
    p.run_to(170_000);
    assert!(p.harmonies(150_000, 170_000) > 0.01);
    p.keyed.feeds.send(FeedMsg::PanicAll).unwrap();
    p.run_to(220_000);
    silent_after(&p, 200_000);
}

// ---------------------------------------------------------------------------------------------
// Printed: the harmonizer in front of the recorder (`HarmonizeAt::Input`, the default)
// ---------------------------------------------------------------------------------------------

/// The roundtrip the simulation compensates by default (`SimSpec::latency`).
const R: u64 = 827;
/// The take: starts after the voices of [`pair`]'s chord came in, one second long.
const REC: u64 = 48_000;
const LEN: u64 = 48_000;

impl Rig {
    /// A harmonizer with `params` (normalised) whose slot reports `latency` - what the host copies
    /// from the plugin. The plugin is handed back: its parameters reach the running processor.
    pub(super) fn harmonizer_with(
        &mut self,
        params: &[(u32, f64)],
        latency: u32,
    ) -> (Arc<InsertShared>, HarmonizerPlugin) {
        use crate::plugin::PluginInstance;
        let mut plugin = HarmonizerPlugin::new();
        for &(id, v) in params {
            plugin.set_param(id, v);
        }
        let p = plugin.processor(RATE);
        let shared = InsertShared::new(latency);
        self.inserts
            .send(InsertMsg::Install {
                target: InsertTarget::Track(0),
                slot: 0,
                insert: Insert::new(Box::new(p), shared.clone()),
            })
            .unwrap();
        (shared, plugin)
    }

    fn layer(&self, layer: usize) -> Vec<f32> {
        let t = self.sim.core.track(0);
        t.layer(layer).expect("the layer exists").content(t.loop_len()).to_vec()
    }

    /// Route port 0 (every channel) to track 0 and start the transport.
    fn listen(&mut self) {
        self.feeds
            .send(FeedMsg::Route {
                track: 0,
                route: route(1, TrackRoute::ALL_CHANNELS),
            })
            .unwrap();
        self.sim.send(Command::TransportStart { at: 0 });
    }

    /// One take `REC..REC + LEN`, played from its end on.
    fn take(&mut self) {
        self.sim.send(Command::StartRecord { track: 0, at: REC });
        self.sim.send(Command::StopRecord { track: 0, at: REC + LEN });
        self.sim.send(Command::StartPlay { track: 0, at: REC + LEN });
    }
}

fn diff_rms(a: &[f32], b: &[f32]) -> f32 {
    let d: Vec<f32> = a.iter().zip(b).map(|(x, y)| x - y).collect();
    rms(&d)
}

/// A take with the chord held: the loop holds lead + harmonies, and after the keys went up and the
/// monitoring is off it plays them back on its own.
#[test]
fn the_loop_records_the_harmonies_and_plays_them_back_without_keys() {
    let mut p = pair();
    p.keyed.take();
    p.plain.take();
    p.run_to(REC + LEN + R + 2 * BLOCK as u64);
    p.keyed.play(0, 110_000, [0x80, 64, 0]);
    p.keyed.play(0, 110_000, [0x80, 69, 0]);
    p.send(Command::SetMonitor { track: 0, on: false });
    p.run_to(240_000);
    let (keyed, plain) = (p.keyed.layer(0), p.plain.layer(0));
    assert_eq!(keyed.len(), LEN as usize);
    let d = diff_rms(&keyed, &plain);
    assert!(d > 0.01, "the loop holds harmonies: {d}");
    // Keys up for a good while, monitoring off: only the loop sounds, and it still has the chord.
    assert!(p.harmonies(200_000, 240_000) > 0.01, "{}", p.harmonies(200_000, 240_000));
}

/// The lead in the loop sits exactly where it would without the harmonizer: input frame `k` at
/// `k - R`, bit for bit (no keys, so only the undelayed lead comes out, and on a mono track the
/// `(L + R) / 2` of two equal sides is the sample itself).
#[test]
fn the_lead_in_the_recorded_loop_is_not_shifted() {
    let mut rig = rig(voice(), false);
    rig.harmonizer();
    rig.sim.send(Command::StartRecord { track: 0, at: REC });
    rig.sim.send(Command::StopRecord { track: 0, at: REC + LEN });
    rig.sim.run_to(REC + LEN + R + 4 * BLOCK as u64);
    let x = synth::held_vowel(RATE, 220.0, 8.0, VOWEL_A, 0.0).signal;
    let layer = rig.layer(0);
    assert_eq!(layer.len(), LEN as usize);
    for (i, &v) in layer.iter().enumerate() {
        assert_eq!(v, x[(REC + R) as usize + i], "frame {i}");
    }
}

/// Where the voice of a take sets in, in the loop of a harmonizer with `params` whose slot reports
/// `latency`: the first frame above a tenth of the peak. The voice starts at input frame `ONSET`,
/// the take half a second earlier as the musician hears it.
fn onset_in_loop(params: &[(u32, f64)], latency: u32) -> i64 {
    const ONSET: u64 = 72_000;
    let x = synth::held_vowel(RATE, 220.0, 4.0, VOWEL_A, 0.0).signal;
    let sung = move |k: u64| {
        if k < ONSET {
            0.0
        } else {
            x.get((k - ONSET) as usize).copied().unwrap_or(0.0)
        }
    };
    let mut rig = rig(Box::new(move |k, c| if c == 0 { sung(k) } else { 0.0 }), false);
    rig.harmonizer_with(params, latency);
    rig.sim.run_blocks(2);
    assert_eq!(rig.sim.core.track(0).latency_frames(), R + u64::from(latency));
    let start = ONSET - R - 24_000;
    rig.sim.send(Command::StartRecord { track: 0, at: start });
    rig.sim.send(Command::StopRecord { track: 0, at: start + LEN });
    rig.sim.run_to(start + LEN + R + u64::from(latency) + 4 * BLOCK as u64);
    let layer = rig.layer(0);
    let peak = layer.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak > 0.05, "the voice is in the loop");
    layer.iter().position(|v| v.abs() > 0.1 * peak).unwrap() as i64
}

/// *Correct lead*: the corrected lead comes out of the core 20 ms late, and the slot reports it.
/// The track's recording is taken back by `R` plus that, so the voice lands in the loop where the
/// undelayed lead of *Follow singer* lands - the 960 frames are compensated for the recorded loop
/// (uncompensated it would sit 960 frames later).
#[test]
fn a_corrected_lead_is_put_back_on_the_beat_in_the_loop() {
    use crate::harmonizer::insert::param;
    let latency = (crate::harmonizer::LATENCY_MS * 0.001 * RATE as f32).round() as u32;
    assert_eq!(latency, 960);
    let plain = onset_in_loop(&[], 0);
    let corrected = onset_in_loop(&[(param::TUNING, 1.0)], latency);
    assert!((corrected - plain).abs() < 120, "corrected onset {corrected}, undelayed {plain}");
}

/// Keys held while the loop plays do nothing to it: its playback does not pass through the
/// harmonizer again. Two engines with the same take (no keys while recording), one gets a chord
/// during playback with the monitoring off - their outputs are the same, sample for sample.
#[test]
fn the_loop_playback_is_not_harmonized_again() {
    let mut keyed = rig(voice(), false);
    let mut plain = rig(voice(), false);
    for r in [&mut keyed, &mut plain] {
        r.harmonizer();
        r.listen();
        r.take();
        r.sim.send(Command::SetMonitor { track: 0, on: false });
        r.sim.run_to(REC + LEN + R + 2 * BLOCK as u64);
    }
    keyed.play(0, 110_000, [0x90, 64, 110]);
    keyed.play(0, 110_010, [0x90, 69, 110]);
    keyed.sim.run_to(200_000);
    plain.sim.run_to(200_000);
    assert!(rms(&plain.sim.out_l[120_000..200_000]) > 0.01, "the loop plays");
    assert_eq!(keyed.sim.out_l, plain.sim.out_l);
    assert_eq!(keyed.sim.out_r, plain.sim.out_r);
}

/// An overdub is printed the same way: the first layer, taken without keys, stays the voice; the
/// layer overdubbed over it with the chord held holds the harmonies.
#[test]
fn an_overdub_is_printed_too() {
    let mut keyed = rig(voice(), false);
    let mut plain = rig(voice(), false);
    for r in [&mut keyed, &mut plain] {
        r.harmonizer();
        r.listen();
        r.take();
        r.sim.send(Command::StartOverdub { track: 0, at: REC + 2 * LEN });
        r.sim.run_to(REC + LEN + R + 2 * BLOCK as u64);
    }
    keyed.play(0, 110_000, [0x90, 64, 110]);
    keyed.play(0, 110_010, [0x90, 69, 110]);
    keyed.sim.run_to(REC + 4 * LEN);
    plain.sim.run_to(REC + 4 * LEN);
    assert_eq!(keyed.sim.core.track(0).layer_count(), 2);
    assert_eq!(plain.sim.core.track(0).layer_count(), 2);
    assert_eq!(keyed.layer(0), plain.layer(0), "the first take had no keys");
    let d = diff_rms(&keyed.layer(1), &plain.layer(1));
    assert!(d > 0.01, "the overdub holds the harmonies: {d}");
}

/// The other place, `HarmonizeAt::Playback`: the loop stores the dry voice and its playback is
/// harmonized by the keys held while it plays - the insert in the chain, as before.
#[test]
fn harmonizing_the_playback_keeps_the_loop_dry() {
    use crate::harmonizer::insert::param;
    let mut keyed = rig(voice(), false);
    let mut plain = rig(voice(), false);
    for r in [&mut keyed, &mut plain] {
        r.harmonizer_with(&[(param::HARMONIZE, 1.0)], 0);
        r.listen();
        r.take();
        r.sim.send(Command::SetMonitor { track: 0, on: false });
    }
    keyed.play(0, KEY_AT, [0x90, 64, 110]);
    keyed.play(0, KEY_AT + 10, [0x90, 69, 110]);
    keyed.sim.run_to(200_000);
    plain.sim.run_to(200_000);
    assert_eq!(keyed.layer(0), plain.layer(0), "the loop is dry");
    let d = diff_rms(&keyed.sim.out_l[150_000..200_000], &plain.sim.out_l[150_000..200_000]);
    assert!(d > 0.01, "its playback is harmonized: {d}");
}

/// What the recording folder holds for a printed track: the dry stem is what the loop holds (lead
/// + harmonies, the first pass and the playback alike), the stem is that through the track's
/// strip, and the keys are kept as the track's `.mid`.
#[test]
fn the_recording_folder_holds_the_printed_voice_and_the_keys() {
    use crate::capture::capture_channel;
    use crate::capture::run::{MIN_SECONDS, Mode, Recording, RunInfo, RunTrack};
    use crate::capture::session::{dry_file, midi_file, stem_file};
    use crate::capture::wav::read_wav;
    use crate::engine::frame::Channels;

    let dir = std::env::temp_dir().join(format!(
        "henrys-looper-harmonizer-print-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The recorder is attached before the chord is played: its keys are in the run.
    let mut keyed = rig(voice(), false);
    keyed.harmonizer();
    let (mut port, endpoint) = capture_channel();
    keyed.sim.core.attach_capture(endpoint);
    let mut rec = Recording::start(
        RunInfo {
            title: "Harmonizer".into(),
            mode: Mode::Free,
            folder: dir.join("run"),
            started_at: "2026-12-06 20:00:00".into(),
            sample_rate: RATE,
            bpm: 100.0,
            beats_per_bar: 4,
            beat_unit: 4,
            count_in_bars: 0,
            start: 0,
            start_bar: 0,
            tracks: vec![RunTrack {
                name: "voice".into(),
                channels: Channels::Mono,
                latency_frames: R,
            }],
            dry: true,
            max_block: BLOCK,
            score_yaml: None,
            score_path: None,
            min_seconds: MIN_SECONDS,
            trash: None,
            queue_seconds: 60.0,
        },
        &mut port,
    )
    .unwrap();
    let start = rec.start_pos();
    keyed.listen();
    // Monitoring off: outside the take the dry stem is the loop alone, not the loop plus the voice.
    keyed.sim.send(Command::SetMonitor { track: 0, on: false });
    keyed.take();
    keyed.play(0, KEY_AT, [0x90, 64, 110]);
    keyed.play(0, KEY_AT + 10, [0x90, 69, 110]);
    keyed.sim.run_to(6 * RATE as u64);
    rec.stop(6 * RATE as u64);
    let end = keyed.sim.pos() + 20 * RATE as u64;
    while keyed.sim.pos() < end {
        keyed.sim.step();
        if rec.poll().is_some() {
            break;
        }
    }
    let outcome = rec.wait().cloned().expect("the writer finished");
    assert!(outcome.kept, "{:?}", outcome.reason);
    let (_, dry) = read_wav(&outcome.folder.join(dry_file(0, "voice"))).unwrap();
    let (_, stem) = read_wav(&outcome.folder.join(stem_file(0, "voice"))).unwrap();
    assert!(outcome.folder.join(midi_file(0, "voice")).exists(), "the keys are kept");
    let layer = keyed.layer(0);
    let x = synth::held_vowel(RATE, 220.0, 8.0, VOWEL_A, 0.0).signal;
    let at = |pos: u64| (pos - start) as usize;
    // The first pass (while recording) and two passes of the playback: the loop's content, to the
    // 24-bit rounding of the file - and not the raw voice.
    let mut off = 0.0f64;
    let edge = crate::engine::track::edge_frames(RATE) as usize;
    for pass in 0..3u64 {
        // Away from the seam, where the stem fades like the loop does.
        for i in (edge..LEN as usize - edge).step_by(7) {
            let pos = REC + pass * LEN + i as u64;
            let d = dry[at(pos)];
            assert!((d - layer[i]).abs() < 1e-4, "pass {pass}, frame {i}: {d} vs {}", layer[i]);
            off += f64::from((d - x[(REC + R) as usize + i]).powi(2));
        }
    }
    assert!(off.sqrt() > 1.0, "the dry stem holds the harmonies");
    // The stem is the dry stem through the strip (centre pan, fader at 1): one factor throughout
    // the playback.
    let i0 = at(REC + LEN + 1_000);
    let g = stem[2 * i0] / dry[i0];
    for pos in (REC + LEN + 1_000..REC + 3 * LEN - 1_000).step_by(97) {
        let i = at(pos);
        assert!((stem[2 * i] - g * dry[i]).abs() < 1e-3, "stem at {pos}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
