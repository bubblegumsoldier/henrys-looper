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
