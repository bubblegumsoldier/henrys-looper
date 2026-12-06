//! The audio-thread brain: one function that turns an input block plus a command queue into an
//! output block.
//!
//! Deliberately free of cpal: `process` is fed slices, so the whole thing can be driven offline
//! with synthetic buffers and its sample accuracy can be proven without opening a device.
//!
//! Real-time rules that hold for every line below: no allocation, no locking, no logging, no
//! formatting, no file access. Only pre-allocated buffers, `Copy` values and lock-free queues.
//! Layer buffers arrive ready-made from the control thread and go back the same way; nothing here
//! ever creates or drops a `Vec`.
//!
//! # The two axes, and the unit both of them count in
//!
//! Because cpal has no duplex callback, input and output are two streams. The engine therefore
//! counts two things, and keeping them apart is what makes the compensation correct:
//!
//! * `out_pos` - the musical timeline. Advanced by one per produced output **frame**. Bars, beats,
//!   the click and every command timestamp live on this axis.
//! * `in_index` - how many input **frames** the engine has consumed so far. Because the input
//!   callback pushes into a FIFO that starts empty and nothing is ever dropped from it, consumed
//!   frame number `k` *is* input frame number `k` of the session.
//!
//! Both are **frames**, not samples, and that distinction is the one this module has to be read
//! with. A device input frame holds one sample per device input channel; an engine output frame
//! holds two, left and right, because the mix bus is stereo without exception; a track's loop
//! buffer holds one or two per frame depending on what that track records. None of that changes
//! either counter, because a frame is one instant of audio whatever it is made of.
//!
//! # Latency compensation - the derivation
//!
//! Measured in phase 0 on this machine: `R = 827` frames at 128 frames / 48 kHz, standard
//! deviation zero over sixty runs. `R` is the roundtrip: what the engine writes at output position
//! `P` comes back at input index `P + R`. It covers output buffering, DA conversion, cable, AD
//! conversion and input buffering.
//!
//! Now follow one note the musician plays:
//!
//! 1. The engine writes the click for beat `B` at output position `P = B`.
//! 2. The musician *hears* that click after the output half of the roundtrip, `L_out`.
//! 3. He plays in time with what he hears, so his note leaves the instrument at that same moment.
//! 4. His note reaches the engine after the input half, `L_in`, i.e. at input index
//!    `B + L_out + L_in = B + R`.
//!
//! So the input frame carrying a note that was played *on* beat `B` arrives at index `B + R`.
//! Turned around, the frame at input index `k` was played at musical position
//!
//! ```text
//! m = k - R          (R in Frames, nicht in Samples)
//! ```
//!
//! and that is the position it must be stored at. In terms of the write pointer: it is moved
//! **backwards on the musical timeline** by `R` frames relative to the arrival of the frame - the
//! material is pulled earlier, into the past, because it arrived late. Storing it at `k` instead
//! would push every recorded layer 827 frames (17 ms) behind the click, and a second layer recorded
//! against the first would sit another 17 ms further back.
//!
//! **`R` belongs to a track, not to the engine.** The derivation above follows *one* signal on
//! *one* way in, and two sources need not share that way. A microphone and a guitar do - both go
//! through the AD converter of the same interface - but a plugin host such as Cantabile feeding us
//! over an ASIO router does not: its audio is already digital, passes no converter, and therefore
//! arrives *earlier*. Every track carries its own `R` ([`super::track::TrackLatency`]);
//! [`EngineConfig::latency_frames`] is the default the tracks that do not follow. The recording
//! loop reads `track.latency_frames()`, and everything above holds per track.
//!
//! **Stereo changes nothing in this formula, and that is the point of stating its unit.** `R` was
//! measured as a delay in time and is therefore a number of frames; a stereo track's two channels
//! travel through the same converter at the same instant and are therefore stored at the same `m`.
//! What would break is treating `R` as a count of *samples*: on a stereo buffer that would displace
//! the take by half its value and, worse, by an odd offset that swaps the two channels. The engine
//! never multiplies a position by a channel count - that happens in exactly two places in
//! `track.rs`, on the way into and out of a buffer, and nowhere else.
//!
//! The derivation is likewise untouched by phase 2 and it is what keeps *layers* aligned: whatever
//! the musician hears - click, first layer, third layer - travels the same `L_out`, and whatever he
//! plays travels the same `L_in`. Every take, in every bar, on every track, mono or stereo, is
//! therefore stored on the same grid. The per-layer arithmetic that follows from it lives in
//! `track.rs`.
//!
//! Playback needs no correction at all. The loop is written to the output at position `p`, and
//! reaches the ears through exactly the same `L_out` as the click at `p` - so click and loop line
//! up for the listener by construction. Only the recording path is asymmetric, and only it is
//! compensated. Compensating both would be the classic double correction and would put the loop
//! 827 frames *ahead* of the click.
//!
//! Sign check that survives a sleepless night: `R` is positive, the input is always *late*,
//! therefore recorded material must be moved *earlier*, therefore `m = k - R`, never `k + R`.
//! `tests.rs` nails this down with a simulated 827-frame loopback and zero tolerance, for a mono
//! and for a stereo track; getting the sign wrong misses by 1654 frames.
//!
//! One consequence worth knowing: while recording, the write pointer trails the play pointer by
//! `R` frames. The loop must therefore be longer than `R` - a 17 ms loop cannot work - and the
//! last `R` frames of a fresh take are still being written while the head of the loop is already
//! playing. The zeroed layer buffer covers that gap with silence instead of stale memory.
//!
//! # Where the effects sit, and where they deliberately do not
//!
//! ```text
//!  Eingang ─┬─────────────────────────────────────────────► Loop-Puffer   (trocken!)
//!           │
//!           └─► Mithoeren ─┐
//!                          ├─► Effektkette ─► Panorama ─┬─► Main-Bus    ─► Ausgangspaar A
//!  Ebenen-Summe ───────────┘   (stereo)                 └─► Monitor-Bus ─► Ausgangspaar B
//!  Klick ────────────────────────────────────────────────► Monitor-Bus   (mittig, nur dorthin)
//! ```
//!
//! [`EngineCore::record_input`] reads the raw input slice and writes it into the layer buffer
//! untouched - the chain is not in that path and cannot get into it, because `record_input` never
//! sees a `Chain`. What is recorded is dry, always, and that is the decision the plan states:
//! *"aufgenommen wird trocken"*. An effect baked into a take cannot be undone; one on playback can
//! be re-dialled between two passes of the same loop.
//!
//! **The buses are an output stage and nothing else.** Nothing below the render loop reads a bus
//! assignment or a bus volume, so no routing decision can reach a take. That is not a happy
//! accident: it is why a musician may reach for those switches during a recording at all.
//!
//! # The click, and the one thing that is not a setting
//!
//! The click stays outside every chain and outside every panner. It is a reference, not music: it
//! goes into both channels of the monitor bus at the same level, so it sits in the middle of the
//! head wherever the tracks have been placed, and a compressed metronome with reverb on it would be
//! a worse reference.
//!
//! And it goes to the **monitor bus only**. There is no switch that puts it on Main, because the
//! entire reason the engine sums into two buses is that the room must not hear the metronome
//! (`docs/architektur.md`, section 0). A switch for it would be a switch that gets pressed by
//! accident on the one evening it matters. What the two buses end up on physically is another
//! question, and on a two-output interface the honest answer is "the same socket" - see
//! [`super::bus`], which says that out loud instead of quietly turning the click off.

use std::time::Instant;

use crate::capture::{CaptureEndpoint, CaptureSlot};
use crate::load::{BlockProfile, Phase};

use super::bus::{
    BUS_CHANNELS, BUS_COUNT, BUS_SAMPLES, Bus, BusOutput, BusRouting, MAX_BUS_GAIN, OUT_METERS,
    OutputLimiter, TrackSource, place_buses,
};
use super::command::{
    BUFFER_KINDS, BufferEndpoint, Command, CommandReceiver, MAX_TRACKS, Refusal, Status,
    StatusSender, TrackStatus,
};
use super::frame::{Channels, Frame};
use super::fx::FX_SLOTS;
use super::insert::{
    InsertEndpoint, InsertPosition, InsertRack, MAX_BLOCK, PluginTransport, Spread,
};
use super::latch::{Latches, Verdict};
use super::metro::Metronome;
use super::source::{HostClock, SourceEndpoint, SourceRack, heard_at, place_event};
use super::timeline::Timeline;
use super::track::{MAX_LAYERS, Track, TrackLatency, fade_in, fade_out};

/// A monitor fade (`Command::MonitorFade`): from output position `from` to `to`, rising from silence
/// to full level or falling to silence. Quadratic in amplitude - a straight line in amplitude
/// sounds as if it jumped in at the start; the square comes up from "nothing" the way a fader does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonitorRamp {
    pub from: u64,
    pub to: u64,
    pub rising: bool,
}

impl MonitorRamp {
    #[inline(always)]
    pub fn gain_of(ramp: Option<MonitorRamp>, pos: u64) -> f32 {
        let Some(r) = ramp else {
            return 1.0;
        };
        let x = if pos <= r.from {
            0.0
        } else if pos >= r.to {
            1.0
        } else {
            (pos - r.from) as f32 / (r.to - r.from) as f32
        };
        let level = if r.rising { x } else { 1.0 - x };
        level * level
    }
}


#[inline(always)]
fn scaled(frame: Frame, gain: f32) -> Frame {
    if gain == 1.0 {
        frame
    } else {
        Frame::new(frame.l * gain, frame.r * gain)
    }
}

#[path = "midiproc.rs"]
mod midiproc;

/// Size of the waiting room for commands that have been taken out of the queue but are not due
/// yet. Allocated once, in the control thread; the audio thread only ever pushes into it and
/// removes from it.
const SCHEDULED_SLOTS: usize = 64;

/// Channels in one bus. Every bus is stereo without exception, whatever the tracks are.
///
/// Kept as an alias of [`super::bus::BUS_CHANNELS`] because it is the name the rest of the engine
/// has always used for "left and right".
pub const OUT_CHANNELS: usize = BUS_CHANNELS;

/// What the recorder works out per frame, for an offline re-performance (`crate::render`): the
/// loop playback each track's dry stem gets at a musical position, and the weight its live input
/// gets there. Attached only by the offline renderer - pushing into these vectors may allocate,
/// which no audio callback can afford and none ever does, because the app never attaches one.
#[derive(Debug, Default)]
pub struct Probe {
    /// `(track, position, Track::play_frame(position))` - the loop part of the dry stem, taken
    /// where the recorder takes it.
    pub loops: Vec<(usize, u64, Frame)>,
    /// `(track, input index k, weight)` - how much of the live input frame `k` the dry stem gets
    /// (at musical position `k - R`): 1 while the track records or monitors, faded at the edges.
    pub weights: Vec<(usize, u64, f32)>,
}

/// Everything the engine needs to exist. Assembled by the control thread.
pub struct EngineConfig {
    pub timeline: Timeline,
    /// Default roundtrip latency in **frames**, see the module comment. It applies to every track
    /// that carries no measured value of its own, which is all of them in a setup with a single
    /// source - nobody should have to maintain eight numbers for one microphone.
    pub latency_frames: u64,
    /// Number of channels in one interleaved device input frame.
    pub input_channels: usize,
    /// The tracks, with their input channels. Built by the control thread, never resized here.
    pub tracks: Vec<Track>,
    /// Empty vectors with room for the buffer stock, one per buffer kind (mono, stereo). Their
    /// capacities are the stock sizes.
    pub spares: [Vec<Vec<f32>>; BUFFER_KINDS],
    /// Length in **frames** a layer buffer must have to be usable. In samples that is this times
    /// the channel count of the track it is meant for.
    pub layer_frames: u64,
    pub commands: CommandReceiver,
    pub status: StatusSender,
    pub buffers: BufferEndpoint,
    pub monitor_gain: f32,
    pub click: bool,
    pub click_gain: f32,
    /// Volume of each output bus, linear. The point of having two: the headphones can be turned
    /// down without the room changing.
    pub bus_gain: [f32; BUS_COUNT],
    /// Which device output channels each bus leaves on.
    pub routing: BusRouting,
    /// Channels in one device output frame - what the routing is clamped against, so a bus can
    /// never be sent to a socket that does not exist.
    pub output_channels: usize,
    /// How often a status snapshot is pushed, in samples.
    pub status_interval: u64,
}

pub struct EngineCore {
    timeline: Timeline,
    metro: Metronome,
    /// Default compensation for tracks without one of their own, in frames.
    latency: u64,
    /// Musical timeline position of the next output sample.
    out_pos: u64,
    /// Number of input frames consumed so far; also the absolute index of the next one.
    in_index: u64,
    input_channels: usize,
    tracks: Vec<Track>,
    /// Prepared, zeroed buffers waiting to become layers, one stock per kind (mono, stereo).
    /// Neither grows past its capacity, so pushing into it cannot allocate.
    spares: [Vec<Vec<f32>>; BUFFER_KINDS],
    spare_slots: [usize; BUFFER_KINDS],
    layer_frames: u64,
    monitor_gain: f32,
    /// The feedback guard (`Command::SetMonitorMute`): every live input is silent on the way out.
    monitor_muted: bool,
    click: bool,
    click_gain: f32,
    bus_gain: [f32; BUS_COUNT],
    routing: BusRouting,
    output_channels: usize,
    commands: CommandReceiver,
    /// Commands taken out of the queue but not executed yet, see [`EngineCore::next_due`], each
    /// with its arrival number - what tells a command that acts early whether a drain sent after
    /// it would have caught it.
    scheduled: Vec<(u64, Command)>,
    /// Arrival number of the next command taken out of the queue.
    arrivals: u64,
    /// Output position the command being applied acts at.
    now: u64,
    /// Weight of the live input in the recorder at the last input frame, per track: 1 while the
    /// track records or monitors, 0 otherwise, in between during a fade.
    live_weight: Vec<f32>,
    status: StatusSender,
    buffers: BufferEndpoint,
    status_interval: u64,
    since_status: u64,
    /// Peak of each bus, per channel, since the last snapshot - measured after the bus volume,
    /// because that is what actually leaves the machine.
    bus_peak: [[f32; BUS_CHANNELS]; BUS_COUNT],
    /// Peak of each device output channel since the last snapshot, after the buses were placed
    /// and before the safety limiter - see [`Self::place_output`].
    out_peak: [f32; OUT_METERS],
    /// Smallest ratio limited/unlimited per device channel since the last snapshot; 1 = untouched.
    out_ratio: [f32; OUT_METERS],
    /// The safety limiter on every device channel, its state allocated here, not in the callback.
    limiter: OutputLimiter,
    ignored_commands: u64,
    refusal: Refusal,
    buffers_taken: [u64; BUFFER_KINDS],
    stopped: bool,
    /// Plugin insert slots, if the host attached any (`super::insert`). `None` for the CLI and for
    /// every test that predates plugins - they render exactly as before.
    inserts: Option<Box<InsertRack>>,
    /// True while at least one track is soloed; every other track is then held at silence.
    /// Recomputed on a solo command, never per sample.
    any_solo: bool,
    /// Whether the transport runs: the clock counts, the click sounds, the loops are heard. True
    /// from the start for everything except the app, which opens with it standing - see
    /// [`EngineCore::hold_transport`].
    transport: bool,
    /// The recorder's slot (`crate::capture`), if the host attached one. Taps the stems, the mix and
    /// the latency-aligned live input; `None` costs one branch per frame.
    capture: Option<Box<CaptureSlot>>,
    /// Instrument slots and the MIDI event stage, if the host attached them (`super::source`).
    /// `None` for the CLI and every test that predates instruments.
    sources: Option<Box<SourceRack>>,
    /// The host clock for the next process call, set by the output callback right before it.
    /// Taken by that call, so a host that stops sending it falls back to "no clock".
    clock: Option<HostClock>,
    /// `C`, the fixed delay between a key and its sound, in frames. Latched on the first clocked
    /// call unless the host set it; `None` until then. See `super::source`.
    instrument_delay: Option<u64>,
    /// Per audio track: it has an input-stage insert (the harmonizer, printed), so its live input
    /// is read from what that stage made of it ([`Self::render_input_stage`]) - by monitoring and
    /// by the recording alike. Set every block by [`Self::collect_inserts`].
    staged: [bool; MAX_TRACKS],
    /// Continuous overdub per track (`super::latch`).
    latch: Latches,
    /// `Command::CutTake` per track: (start of the take it belongs to, position from which that
    /// take records silence). A take with another start ignores it - see [`Self::cut_gain`].
    pub(super) cuts: [Option<(u64, u64)>; MAX_TRACKS],
    /// A running monitor fade per track (`Command::MonitorFade`) - see [`MonitorRamp`].
    monitor_fades: [Option<MonitorRamp>; MAX_TRACKS],
    /// End of a running count-in (`Command::CountIn`): until then the click sounds whatever its
    /// switch says, and the loops stay held.
    count_in: Option<u64>,
    /// The score's window (`Command::ClickGate`): closed, the click is silent and the plugins are
    /// told nothing plays. Open unless a score closed it.
    gate: bool,
    /// Bar 1 for the plugins while the score's window is open: the first bar of the first section.
    gate_bar1: Option<u64>,
    /// The MIDI-loop stage (`super::midiloop`), if the host attached it.
    midi: Option<Box<midiproc::MidiLoops>>,
    /// Offline only (`crate::render`): what the recorder works out per frame, handed out. `None`
    /// in the app and every live use.
    probe: Option<Box<Probe>>,
    /// Where the current callback's time went (`crate::load::BlockProfile`), and the clock reading
    /// the next phase is measured from. Started by [`Self::begin_profile`], handed out by
    /// [`Self::take_profile`].
    profile: BlockProfile,
    lap: Instant,
}

impl EngineCore {
    pub fn new(cfg: EngineConfig) -> Self {
        let spare_slots = [cfg.spares[0].capacity(), cfg.spares[1].capacity()];
        let output_channels = cfg.output_channels.max(1);
        let routing = cfg.routing.clamped(output_channels);
        let mut tracks = cfg.tracks;
        let track_count = tracks.len();
        // The control thread builds the tracks and knows what each of them was configured with;
        // only here is the default known, so this is where the two are added up. From now on every
        // track answers with a plain number.
        for track in tracks.iter_mut() {
            track.resolve_latency(cfg.latency_frames);
        }
        Self {
            timeline: cfg.timeline,
            metro: Metronome::new(cfg.timeline.sample_rate()),
            latency: cfg.latency_frames,
            out_pos: 0,
            in_index: 0,
            input_channels: cfg.input_channels.max(1),
            tracks,
            spares: cfg.spares,
            spare_slots,
            layer_frames: cfg.layer_frames,
            monitor_gain: cfg.monitor_gain,
            monitor_muted: false,
            click: cfg.click,
            click_gain: cfg.click_gain,
            bus_gain: [
                cfg.bus_gain[0].clamp(0.0, MAX_BUS_GAIN),
                cfg.bus_gain[1].clamp(0.0, MAX_BUS_GAIN),
            ],
            routing,
            output_channels,
            commands: cfg.commands,
            scheduled: Vec::with_capacity(SCHEDULED_SLOTS),
            arrivals: 0,
            now: 0,
            live_weight: vec![0.0; track_count],
            status: cfg.status,
            buffers: cfg.buffers,
            status_interval: cfg.status_interval.max(1),
            since_status: 0,
            bus_peak: [[0.0; BUS_CHANNELS]; BUS_COUNT],
            out_peak: [0.0; OUT_METERS],
            out_ratio: [1.0; OUT_METERS],
            limiter: OutputLimiter::new(cfg.timeline.sample_rate(), output_channels),
            ignored_commands: 0,
            refusal: Refusal::None,
            buffers_taken: [0; BUFFER_KINDS],
            stopped: false,
            inserts: None,
            any_solo: false,
            transport: true,
            capture: None,
            sources: None,
            clock: None,
            instrument_delay: None,
            staged: [false; MAX_TRACKS],
            latch: Latches::default(),
            cuts: [None; MAX_TRACKS],
            monitor_fades: [None; MAX_TRACKS],
            count_in: None,
            gate: true,
            gate_bar1: None,
            midi: None,
            probe: None,
            profile: BlockProfile::default(),
            lap: Instant::now(),
        }
    }

    /// Start the profile of one callback (`crate::load::BlockProfile`). The app's output callback
    /// calls it first thing; without it the phases simply add up across calls.
    #[inline]
    pub fn begin_profile(&mut self) {
        self.profile = BlockProfile::default();
        self.lap = Instant::now();
    }

    /// The time since the last lap belongs to `phase`. One clock read (the commpage on macOS).
    #[inline]
    fn lap(&mut self, phase: Phase) {
        let now = Instant::now();
        let ns = now.saturating_duration_since(self.lap).as_nanos() as u64;
        self.profile.add_phase(phase, ns);
        self.lap = now;
    }

    /// The profile of the callback since [`Self::begin_profile`], with the plugin time the racks
    /// measured (which this takes, like [`Self::take_plugin_ns`]).
    #[inline]
    pub fn take_profile(&mut self) -> BlockProfile {
        let plugin_ns = self.take_plugin_ns();
        let mut profile = self.profile;
        profile.plugin_ns = plugin_ns.min(u64::from(u32::MAX)) as u32;
        profile
    }

    /// Give the engine its instrument slots and the MIDI event stage. Called on the control thread
    /// before the engine moves into the callback; `capacity` is the largest process call in frames,
    /// and every source buffer is allocated here.
    pub fn attach_sources(&mut self, endpoint: SourceEndpoint, capacity: usize) {
        self.sources = Some(Box::new(SourceRack::new(endpoint, capacity)));
    }

    /// When the next process call will be heard. Called by the output callback before every
    /// [`Self::process`]; see `super::source` for what it is used for.
    #[inline]
    pub fn set_clock(&mut self, clock: HostClock) {
        self.clock = Some(clock);
    }

    /// Fix `C` instead of measuring it from the first clock. For tests and for a host that knows
    /// better.
    pub fn set_instrument_delay(&mut self, frames: u64) {
        self.instrument_delay = Some(frames);
    }

    /// `C` in frames, once known.
    pub fn instrument_delay(&self) -> Option<u64> {
        self.instrument_delay
    }

    /// Nanoseconds spent inside plugins - instruments and inserts - since the last call, and reset.
    /// The audio callback calls it once per callback for the plugin share of the load
    /// (`crate::load`); the racks measure every plugin call anyway, so this costs two additions.
    #[inline]
    pub fn take_plugin_ns(&mut self) -> u64 {
        self.sources.as_mut().map_or(0, |r| r.take_busy_ns())
            + self.inserts.as_mut().map_or(0, |r| r.take_busy_ns())
    }

    /// Events that sounded later than their fixed position because they arrived too late.
    pub fn late_events(&self) -> u64 {
        self.sources.as_ref().map_or(0, |s| s.late())
    }

    /// Open with the transport standing: bar 1, no click, no loop heard until a
    /// [`Command::TransportStart`] arrives. Called on the control thread before the engine moves
    /// into the callback. The CLI and the score subcommand never call it and run as they always did.
    /// Start with every live input silenced (see [`Command::SetMonitorMute`]) - called before the
    /// streams run, so not a single block of a microphone reaches built-in speakers.
    pub fn mute_monitoring(&mut self, on: bool) {
        self.monitor_muted = on;
    }

    pub fn hold_transport(&mut self) {
        self.transport = false;
        for track in self.tracks.iter_mut() {
            track.set_held(true);
        }
    }

    #[cfg(test)]
    pub fn transport(&self) -> bool {
        self.transport
    }

    /// Give the engine its plugin slots. Called on the control thread before the engine moves into
    /// the audio callback; the rack's scratch blocks are allocated here.
    pub fn attach_inserts(&mut self, endpoint: InsertEndpoint) {
        self.inserts = Some(Box::new(InsertRack::new(endpoint)));
    }

    /// Offline only: start handing out what the recorder works out per frame ([`Probe`]).
    pub fn attach_probe(&mut self) {
        self.probe = Some(Box::default());
    }

    /// What the probe collected since the last call.
    pub fn take_probe(&mut self) -> Probe {
        self.probe.as_deref_mut().map(std::mem::take).unwrap_or_default()
    }

    /// Give the engine its recorder slot. Control thread, before the engine moves into the audio
    /// callback; recordings are handed in later through the matching `CapturePort`.
    pub fn attach_capture(&mut self, endpoint: CaptureEndpoint) {
        self.capture = Some(Box::new(CaptureSlot::new(endpoint)));
    }

    /// How far ahead of the output position track `track` reads its loop right now: the latency of
    /// its active plugin inserts plus that of its built-in chain, as worked out at the start of the
    /// last [`Self::process`] call. The offline renderer (`crate::render`) reads its input exactly
    /// this far ahead, the way the loop is read live.
    pub fn read_ahead_of(&self, track: usize) -> u64 {
        self.read_ahead(track)
    }

    #[cfg(test)]
    pub fn track(&self, index: usize) -> &Track {
        &self.tracks[index]
    }

    #[cfg(test)]
    pub fn track_count(&self) -> usize {
        self.tracks.len()
    }

    #[cfg(test)]
    pub fn spare_count(&self) -> usize {
        self.spares.iter().map(Vec::len).sum()
    }

    #[cfg(test)]
    pub fn spare_count_of(&self, channels: Channels) -> usize {
        self.spares[channels.index()].len()
    }

    /// One audio block.
    ///
    /// `input` holds the interleaved device input frames consumed for this block, starting at
    /// absolute input index `in_index`; it may be shorter than `output` when the input FIFO ran
    /// dry, and then simply fewer input frames are accounted for - the mapping `m = k - R` stays
    /// intact because `k` counts consumed frames, not elapsed time.
    ///
    /// `output` is the **bus block** starting at `out_pos`: [`BUS_SAMPLES`] samples per frame,
    /// interleaved as `[main_l, main_r, monitor_l, monitor_r]`. It is fully overwritten. A stray
    /// partial frame at the end is left untouched rather than half a frame being produced. Which
    /// device socket each bus ends up on is decided afterwards, by [`Self::place_output`], which
    /// every output callback calls right after this - placement, output meters and the safety
    /// limiter in one step.
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        self.settle_monitor_fades();
        self.refill_spares();
        self.collect_commands();
        self.collect_inserts();
        self.collect_capture();
        self.collect_clips();
        self.publish_tempo();
        // Fades that lie wholly behind both read positions (the mix reads ahead of the dry stem)
        // are done with. A handful of comparisons per track.
        for track in self.tracks.iter_mut() {
            track.fold_edges(self.out_pos, self.in_index);
            track.settle_play(self.out_pos);
        }
        self.lap(Phase::Prepare);
        let in_frames = input.len() / self.input_channels;
        let out_frames = output.len() / BUS_SAMPLES;

        let tap = self
            .capture
            .as_deref_mut()
            .and_then(CaptureSlot::session)
            .is_some();
        if let Some(rack) = self.sources.as_deref_mut() {
            rack.set_tap(tap);
        }
        self.render_sources(out_frames);
        self.lap(Phase::Instruments);
        self.render_with_commands(input, in_frames, output, out_frames);
        if tap {
            self.capture_midi();
            self.lap(Phase::Capture);
        }
        self.meter_buses(output);
        self.lap(Phase::Status);
        self.record_input(input, in_frames);
        self.record_sources(out_frames);
        self.lap(Phase::Record);
        if let Some(capture) = self.capture.as_deref_mut() {
            capture.end_block(self.out_pos + out_frames as u64);
        }
        self.lap(Phase::Capture);

        self.out_pos += out_frames as u64;
        self.in_index += in_frames as u64;
        self.advance_midi();
        self.lap(Phase::Record);
        self.since_status += out_frames as u64;
        if self.since_status >= self.status_interval {
            self.since_status = 0;
            self.publish_status();
        }
        self.lap(Phase::Status);
    }

    /// Collect prepared buffers from the control thread. Bounded work: at most `spare_slots` pops
    /// per kind, and a buffer that fits neither stock goes straight back.
    fn refill_spares(&mut self) {
        while self.spares[0].len() < self.spare_slots[0]
            || self.spares[1].len() < self.spare_slots[1]
        {
            let Some(buffer) = self.buffers.take_new() else {
                break;
            };
            let kind = self.kind_of(&buffer);
            // **Every** buffer taken out of the install queue is counted, whatever happens to it
            // next. The control thread works out how many are still in flight as
            // `pushed - buffers_taken`; one that disappeared from that sum without being counted
            // would make it believe a buffer is on its way forever and supply one fewer for the
            // rest of the session - which surfaces much later as "kein vorbereiteter Puffer frei"
            // on an overdub. A length that belongs to no current kind can only be a leftover from
            // a tempo change, and the counters are reset there, so charging it to the mono stock
            // is harmless.
            self.buffers_taken[kind.unwrap_or(0)] += 1;
            match kind {
                // The push never allocates: each stock's capacity is its slot count, and this is
                // the only place anything is pushed into one.
                Some(kind) if self.spares[kind].len() < self.spare_slots[kind] => {
                    self.spares[kind].push(buffer);
                }
                // Wrong length (left over from a tempo change) or a stock that is already full:
                // hand it back rather than hold on to something unusable.
                _ => self.buffers.retire(buffer),
            }
        }
    }

    /// Which stock a buffer belongs to, by its length in samples.
    #[inline]
    fn kind_of(&self, buffer: &[f32]) -> Option<usize> {
        (0..BUFFER_KINDS).find(|&k| buffer.len() as u64 == self.layer_frames * (k as u64 + 1))
    }

    /// One prepared buffer of the right channel count, or `None` if that stock ran dry. Buffers of
    /// the wrong length (left over from a tempo change) are sent back instead of being used.
    fn take_spare(&mut self, channels: Channels) -> Option<Vec<f32>> {
        let kind = channels.index();
        let wanted = self.layer_frames * channels.count() as u64;
        while let Some(buffer) = self.spares[kind].pop() {
            if buffer.len() as u64 == wanted {
                return Some(buffer);
            }
            self.buffers.retire(buffer);
        }
        None
    }

    /// Move everything the control thread sent into the waiting room. Bounded work: at most
    /// `SCHEDULED_SLOTS` pops, and nothing is lost - what does not fit stays in the queue.
    fn collect_commands(&mut self) {
        while self.scheduled.len() < SCHEDULED_SLOTS {
            match self.commands.pop() {
                Some(cmd) => {
                    self.scheduled.push((self.arrivals, cmd));
                    self.arrivals += 1;
                }
                None => break,
            }
        }
    }

    /// Apply rack changes and tell every track how far ahead to read its loop for the latency of
    /// its plugins and of its built-in chain (the octaver, `fx::octaver`). A handful of atomic
    /// loads per track and block.
    fn collect_inserts(&mut self) {
        if let Some(rack) = self.inserts.as_mut() {
            rack.collect();
        }
        let rack = self.inserts.as_ref();
        // The input stage reads its keys and writes its result through the source rack.
        let sources = self.sources.is_some();
        let mut staged = [false; MAX_TRACKS];
        for (t, track) in self.tracks.iter_mut().enumerate() {
            let plugins = rack.map_or(0, |r| r.track_latency(t));
            let chain = u64::from(track.fx().latency());
            track.set_playback_advance(plugins + chain);
            let stage = sources
                && t < MAX_TRACKS
                && !track.is_instrument()
                && rack.is_some_and(|r| r.has_input_stage(t));
            if stage {
                staged[t] = true;
            }
            track.set_stage_latency(match rack {
                Some(r) if stage => r.stage_latency(t),
                _ => 0,
            });
        }
        self.staged = staged;
    }

    /// The input stage of every staged track for frames `from..to` of this process call (input
    /// frame `i` is heard at output frame `i`, see [`Self::render`]): the track's raw input, fanned
    /// out to stereo, through its input-stage inserts with the keys of the piece the source rack
    /// just prepared, into the track's source output buffer - which an audio track has no other
    /// use for. Monitoring ([`staged_monitor_frame`]) and the recording ([`Self::record_input`])
    /// read it from there. Bounded: [`MAX_BLOCK`] frames per insert call, no allocation.
    fn render_input_stage(&mut self, input: &[f32], in_frames: usize, from: usize, to: usize) {
        if !self.staged.iter().any(|&s| s) {
            return;
        }
        let start = self.out_pos;
        let transport = self.plugin_transport(start + from as u64);
        let (Some(sources), Some(rack)) = (self.sources.as_deref_mut(), self.inserts.as_deref_mut())
        else {
            return;
        };
        rack.set_transport(transport);
        let to = to.min(in_frames).min(sources.capacity());
        let ch = self.input_channels;
        for (t, track) in self.tracks.iter().enumerate() {
            if !self.staged.get(t).copied().unwrap_or(false) {
                continue;
            }
            let Some((events, out)) = sources.stage_io(t) else {
                continue;
            };
            let input_of = track.input();
            let stereo = track.channels() == Channels::Stereo;
            for i in from..to {
                let base = i * ch;
                let l = input.get(base + input_of.device_channel(0)).copied().unwrap_or(0.0);
                let r = if stereo {
                    input.get(base + input_of.device_channel(1)).copied().unwrap_or(0.0)
                } else {
                    l
                };
                out.l[i] = l;
                out.r[i] = r;
            }
            let mut a = from;
            while a < to {
                let b = (a + MAX_BLOCK).min(to);
                rack.process_input_stage(t, start + a as u64, &mut out.l[a..b], &mut out.r[a..b], events);
                a = b;
            }
        }
    }

    /// Take a new recording over, if the control thread sent one. The lag it hands frames on with
    /// follows the largest compensation the tracks use right now.
    fn collect_capture(&mut self) {
        let Some(capture) = self.capture.as_deref_mut() else {
            return;
        };
        let max_latency = self
            .tracks
            .iter()
            .map(Track::latency_frames)
            .max()
            .unwrap_or(self.latency);
        capture.collect(max_latency);
    }

    /// Apply instrument changes, take the MIDI that arrived, and render every instrument for the
    /// whole block - before the tracks are mixed, because a track reads its instrument's output the
    /// way an audio track reads its input channel.
    ///
    /// Each instrument track learns how far back its recording has to be taken: `C` plus what its
    /// instrument reports as latency.
    fn render_sources(&mut self, frames: usize) {
        let clock = self.clock.take();
        // For the whole call: a transport start or stop inside it reaches the instruments with the
        // next call, whose first frame is on the new clock.
        let transport = self.plugin_transport(self.out_pos);
        let Some(rack) = self.sources.as_deref_mut() else {
            return;
        };
        let rate = self.timeline.sample_rate();
        if self.instrument_delay.is_none()
            && let Some(clock) = clock
        {
            self.instrument_delay = Some(clock.fixed_delay(rate));
        }
        rack.collect();
        let delay = self.instrument_delay.unwrap_or(0);
        let start = self.out_pos;
        match clock {
            Some(clock) => {
                rack.gather(
                    start,
                    |ns| place_event(ns, start, clock.playback_ns, rate, delay),
                    |ns| heard_at(ns, start, clock.playback_ns, rate),
                );
            }
            // Without a clock there is no "when": everything sounds at the top of this block, and
            // was heard there.
            None => rack.gather(start, |_| start, |_| start as i64),
        }
        rack.set_transport(transport);
        let _ = frames;
        for (t, track) in self.tracks.iter_mut().enumerate() {
            if track.is_instrument() {
                track.set_source_base(delay + rack.latency(t));
            }
        }
        self.record_midi();
    }

    /// Hand the recorder what every instrument was sent in this process call, for the MIDI files of
    /// a recording (`crate::capture::smf`).
    fn capture_midi(&mut self) {
        let (Some(rack), Some(capture)) = (
            self.sources.as_deref(),
            self.capture.as_deref_mut().and_then(CaptureSlot::session),
        ) else {
            return;
        };
        for t in 0..self.tracks.len().min(MAX_TRACKS) {
            for &(offset, msg) in &rack.sent[t] {
                capture.midi_event(t, self.out_pos + u64::from(offset), msg);
            }
        }
    }

    /// Render the instruments for frames `from..to` of this process call - the piece the commands
    /// left between them - with the MIDI layers' events for exactly that piece.
    fn render_source_piece(&mut self, from: usize, to: usize) {
        if self.sources.is_none() {
            return;
        }
        let start = self.out_pos;
        self.play_midi(start + from as u64, start + to as u64);
        if let Some(rack) = self.sources.as_deref_mut() {
            // A Monitor switch applied between two pieces cuts (or lets through) the live MIDI
            // from the second one on.
            for (t, track) in self.tracks.iter().enumerate() {
                rack.set_live_cut(t, track.live_midi_cut());
            }
            rack.render_range(start, from, to);
        }
    }

    /// Record every instrument track's source output, on the **output** axis.
    ///
    /// What the instrument rendered at output position `q` was played at `q - C` (see
    /// `super::source`) and comes out of the plugin its own latency `L` later. It is therefore
    /// stored at `pos = q - latency_frames`, where the track's `latency_frames` is `C + L` plus the
    /// trim - the same subtraction as `m = k - R` on an audio track, only on the other axis. The
    /// take logic is the one input frames go through.
    fn record_sources(&mut self, frames: usize) {
        let Some(capacity) = self.sources.as_deref().map(SourceRack::capacity) else {
            return;
        };
        let frames = frames.min(capacity);
        let collapsed = self.routing.collapsed();
        for t in 0..self.tracks.len() {
            if !self.tracks[t].is_instrument() {
                continue;
            }
            let latency = self.tracks[t].latency_frames();
            // A MIDI loop records the notes, not this sound; the recorder still hears it.
            let midi_loop = self.tracks[t].midi_loop();
            for i in 0..frames {
                let (l, r) = match self.sources.as_deref() {
                    Some(rack) => rack.frame(t, i),
                    None => return,
                };
                self.tracks[t].note_input_peak(0, l.abs());
                self.tracks[t].note_input_peak(1, r.abs());
                let q = self.out_pos + i as u64;
                if q < latency {
                    continue;
                }
                let (pos, frame) = (q - latency, Frame::new(l, r));
                let wrote = !midi_loop && self.record_frame(t, pos, frame);
                if !midi_loop {
                    self.tracks[t].remember(pos, frame);
                }
                // The recorder hears the instrument like any live input, at the same position.
                self.capture_live(t, pos, q, frame, wrote, collapsed);
            }
        }
    }

    /// What a hosted plugin is told about the clock at output position `pos`: see
    /// [`PluginTransport`]. While the transport stands it is bar 1 and not playing; during a
    /// count-in the position counts towards the end of the count-in, which becomes bar 1.
    #[inline]
    fn plugin_transport(&self, pos: u64) -> PluginTransport {
        let (playing, position) = if self.transport && self.gate {
            let origin = self
                .count_in
                .or(self.gate_bar1)
                .unwrap_or(self.timeline.zero());
            (true, pos as i64 - origin as i64)
        } else {
            (false, 0)
        };
        let signature = self.timeline.signature();
        PluginTransport {
            sample_rate: f64::from(self.timeline.sample_rate()),
            bpm: self.timeline.bpm(),
            beats_per_bar: signature.beats_per_bar,
            beat_unit: signature.beat_unit,
            playing,
            position,
            continuous: pos,
        }
    }

    /// Tell every chain what a quarter note is worth, so a tempo-synchronous delay knows its time.
    ///
    /// Once per block, not per sample, and the chain ignores it unless the number really changed -
    /// which it only does after a `SetTempo`. A quarter note rather than the engine's "beat":
    /// with a beat unit of 8 a beat is an eighth, but a musician who asks for a quarter-note
    /// delay means a quarter note either way.
    #[inline]
    fn publish_tempo(&mut self) {
        let quarter = self.timeline.samples_per_quarter();
        for track in &mut self.tracks {
            track.set_quarter_samples(quarter);
        }
    }

    /// Render the output block, splitting it at every command boundary.
    ///
    /// This is the heart of the sample accuracy: a command timed for the middle of the block takes
    /// effect exactly there, because the block is rendered as two segments with the command
    /// applied in between - not at the start of the block and not at its end.
    ///
    /// `input` and `in_frames` come along because monitoring is now part of the per-track signal:
    /// a track's live input is summed with its layers *before* its effect chain, so the two cannot
    /// be mixed in two separate passes any more.
    fn render_with_commands(
        &mut self,
        input: &[f32],
        in_frames: usize,
        output: &mut [f32],
        out_frames: usize,
    ) {
        let block_end = self.out_pos + out_frames as u64;
        let mut cursor = 0usize;
        loop {
            // Position at which rendering has to pause for the next command. A command whose time
            // has already passed (control thread was late) acts right here rather than in the past.
            let due = self.next_due(block_end, self.out_pos + cursor as u64);
            let boundary = match due {
                Some((_, at)) => ((at - self.out_pos) as usize).min(out_frames),
                None => out_frames,
            };
            if boundary > cursor {
                self.render_source_piece(cursor, boundary);
                self.render_input_stage(input, in_frames, cursor, boundary);
                self.lap(Phase::Instruments);
                let start = self.out_pos + cursor as u64;
                // Frame indices become sample offsets only here, on the way into the output slice.
                if self.inserts.as_ref().is_some_and(|r| r.active()) {
                    self.render_blocks(
                        &mut output[cursor * BUS_SAMPLES..boundary * BUS_SAMPLES],
                        start,
                        input,
                        cursor,
                        in_frames,
                    );
                } else {
                    self.render(
                        &mut output[cursor * BUS_SAMPLES..boundary * BUS_SAMPLES],
                        start,
                        input,
                        cursor,
                        in_frames,
                    );
                }
                self.lap(Phase::Mix);
                cursor = boundary;
            }
            match due {
                Some((index, at)) => {
                    // `remove` on a `Vec` of `Copy` commands is a memmove of a few dozen bytes.
                    let (arrival, cmd) = self.scheduled.remove(index);
                    self.now = at;
                    if matches!(
                        cmd,
                        Command::ClearAll { .. }
                            | Command::TransportStop
                            | Command::DropWaiting { .. }
                    ) {
                        // "Like freshly started" includes the waiting room: everything still in it
                        // that was sent *before* the clear (the lower slots - arrival order is kept)
                        // belongs to the state being thrown away. Without this a take's `StartPlay`
                        // scheduled bars ahead would wake a track up after it was cleared. What was
                        // sent after the clear stays. `drain` on a `Vec` of `Copy` values moves
                        // memory and allocates nothing. A transport stop drops them for the same
                        // reason: a play or a take end armed for bar 9 has no bar 9 to happen in.
                        // `DropWaiting` is exactly this drop and nothing else - "Stop all".
                        self.scheduled.drain(..index);
                    }
                    if self.drained_later(arrival, &cmd) {
                        continue;
                    }
                    self.profile.note_command(cmd.kind());
                    self.apply(cmd);
                    self.lap(Phase::Commands);
                }
                None => break,
            }
        }
        // Input frames past the output's (the input FIFO ran ahead): recorded below, so staged too.
        if in_frames > out_frames {
            self.render_input_stage(input, in_frames, out_frames, in_frames);
        }
    }

    /// The next command that must act inside this block: its slot in the waiting room and the
    /// position it acts at.
    ///
    /// The waiting room is scanned rather than worked through front to back, because commands for
    /// different tracks arrive interleaved and their timestamps are therefore *not* in order: a
    /// stop scheduled for bar 9 on the voice must not hold back a record scheduled for bar 2 on the
    /// guitar. Among commands due at the same position the one that was sent first wins, so the
    /// order inside one track is preserved exactly.
    #[inline]
    fn next_due(&self, block_end: u64, not_before: u64) -> Option<(usize, u64)> {
        let mut best: Option<(usize, u64)> = None;
        for (i, (_, cmd)) in self.scheduled.iter().enumerate() {
            let at = self.due(cmd);
            if best.map(|(_, b)| at < b).unwrap_or(true) {
                best = Some((i, at));
            }
        }
        let (index, at) = best?;
        if at < block_end {
            Some((index, at.max(not_before)))
        } else {
            None
        }
    }

    /// The output position a waiting command acts at.
    ///
    /// Untimed commands carry no musical meaning and act at the next opportunity. Four act
    /// *before* their time on an audio loop, because what they change is decided per position and
    /// the loop has to know it a fade length ahead (see `Track::play_frame`):
    ///
    /// * `StartPlay` / `StopPlay` - one fade length early, so a start can fade in what leads into
    ///   its position and a stop can be silent from its position on;
    /// * `RestartLoop` - before the track's read-ahead reaches the fade before it;
    /// * `StopRecord` - one fade length early, so the loop's length is known when a start right
    ///   at the take's end begins its fade. Never before the take it ends has begun; what it sets
    ///   is a position, so recording still ends on the very sample.
    ///
    /// A MIDI loop keeps every time as it was: its notes are not faded.
    #[inline]
    fn due(&self, cmd: &Command) -> u64 {
        match *cmd {
            Command::RestartLoop { track, at, .. } => {
                at.saturating_sub(self.read_ahead(track) + self.lead(track))
            }
            Command::StartPlay { track, at } | Command::StopPlay { track, at } => {
                at.saturating_sub(self.lead(track))
            }
            Command::StopRecord { track, at } => self.stop_record_due(track, at),
            _ => cmd.at().unwrap_or(0),
        }
    }

    /// How far ahead of their time play changes act on this track: a fade on an audio loop,
    /// nothing on a MIDI loop.
    #[inline]
    fn lead(&self, track: usize) -> u64 {
        match self.tracks.get(track) {
            Some(t) if !t.midi_loop() => t.edge(),
            _ => 0,
        }
    }

    #[inline]
    fn stop_record_due(&self, track: usize, at: u64) -> u64 {
        let lead = self.lead(track);
        let Some(t) = self.tracks.get(track) else {
            return at;
        };
        if lead == 0 {
            return at;
        }
        let begun = match (t.grid().pending, t.take()) {
            (Some(pending), _) => pending.start,
            (None, Some(take)) => take.start,
            // The take it ends has not been opened yet: wait for it.
            (None, None) => return at,
        };
        at.saturating_sub(lead).max(begun + 1).min(at)
    }

    /// Whether a command that acts before its time would have been thrown away by a drain sent
    /// after it - `DropWaiting` up to its time, `ClearAll`, a transport stop. Without the check an
    /// early start could survive the "Stop all" that was meant to call it back.
    #[inline]
    fn drained_later(&self, arrival: u64, cmd: &Command) -> bool {
        let Some(at) = cmd.at() else {
            return false;
        };
        if self.now >= at {
            return false;
        }
        self.scheduled.iter().any(|&(a, ref c)| {
            a > arrival
                && match *c {
                    Command::DropWaiting { at: drop } => drop <= at,
                    Command::ClearAll { .. } | Command::TransportStop => true,
                    _ => false,
                }
        })
    }

    /// How far ahead of the output position a track's loop is read: the plugin and chain latency
    /// of [`Track::playback_advance`], and on a MIDI loop also the instrument's own latency (see
    /// `play_midi`).
    #[inline]
    fn read_ahead(&self, track: usize) -> u64 {
        let Some(t) = self.tracks.get(track) else {
            return 0;
        };
        let instrument = match self.sources.as_deref() {
            Some(rack) if t.midi_loop() => rack.latency(track),
            _ => 0,
        };
        t.playback_advance() + instrument
    }

    /// Click plus every track for one uninterrupted segment, summed into the two stereo buses.
    ///
    /// Per track, in this order: the sum of its audible layers, plus its monitored live input,
    /// through its effect chain, through its panner, into whichever buses those two sources are
    /// assigned to. Monitoring is a straight pass-through of that track's input channel or channel
    /// pair, switched independently of whether the track is playing, so the musician can play live
    /// over his own loop. Its delay is the device roundtrip and has nothing to do with loop
    /// alignment - the loop is aligned by position, not by when a sample travels through the engine.
    ///
    /// The click is added to both channels of the **monitor** bus at the same level, so it stays in
    /// the middle whatever the tracks are panned to, and it reaches Main by no path at all.
    ///
    /// The bus volume is applied here, at the very end. It is not smoothed, exactly like the pan and
    /// the layer gain: every one of them arrives as a stream of small steps from a knob, and a
    /// smoother on top would be three different smoothers to keep honest.
    ///
    /// `in_base` is the index, inside this block, of the first output *frame* of this segment; it
    /// is what pairs an output frame with the device input frame that arrived with it. When the
    /// input FIFO ran short (`in_frames` below the block length) the monitor contributes silence
    /// for the rest of the block - exactly what the separate monitor pass used to do.
    #[inline]
    fn render(
        &mut self,
        out: &mut [f32],
        start: u64,
        input: &[f32],
        in_base: usize,
        in_frames: usize,
    ) {
        let channels = self.input_channels;
        let monitor_gain = if self.monitor_muted { 0.0 } else { self.monitor_gain };
        let fades = self.monitor_fades;
        // A standing transport has no beat to click on.
        let click = self.clicking();
        let click_gain = self.click_gain;
        let bus_gain = self.bus_gain;
        // One way out is one mix. See `Track::render` and `super::bus::BusRouting::collapsed`.
        let collapsed = self.routing.collapsed();
        // Disjoint field borrows: the sample loop needs `metro`/`timeline` read-only and `tracks`
        // mutably, and those are different fields of `self`.
        let metro = &self.metro;
        let timeline = &self.timeline;
        let tracks = &mut self.tracks;
        let mut capture = self.capture.as_deref_mut().and_then(CaptureSlot::session);
        let sources = self.sources.as_deref();
        let in_index = self.in_index;
        let staged = self.staged;
        let mut probe = self.probe.as_deref_mut();

        for (i, slot) in out.chunks_exact_mut(BUS_SAMPLES).enumerate() {
            let pos = start + i as u64;
            let mut buses = [Frame::SILENT; BUS_COUNT];
            if click {
                // The one hard-wired routing decision in the engine, see the module comment. With
                // both buses on the same socket there is only the one mix to put it in, and the
                // click going to the room is exactly the thing that case is announced for.
                let bus = if collapsed { Bus::Main } else { Bus::Monitor };
                buses[bus.index()] = Frame::mono(metro.sample_at(timeline, pos) * click_gain);
            }
            let frame = in_base + i;
            let mut mix = Frame::SILENT;
            for (t, track) in tracks.iter_mut().enumerate() {
                // The live input of this track, already stereo: one channel fanned out on a mono
                // track, the recorded pair on a stereo one, the instrument on an instrument track.
                let monitor = if track.is_instrument() {
                    instrument_frame(track, sources, t, frame, pos)
                } else {
                    let gain = monitor_gain * MonitorRamp::gain_of(fades.get(t).copied().flatten(), pos);
                    if staged.get(t).copied().unwrap_or(false) {
                        staged_monitor_frame(track, sources, t, frame, in_frames, gain, in_index)
                    } else {
                        monitor_frame(track, input, frame, in_frames, channels, gain, in_index)
                    }
                };
                let sent = track.render(pos, monitor, collapsed);
                if let Some(probe) = probe.as_mut() {
                    probe.loops.push((t, pos, track.play_frame(pos)));
                }
                if let Some(capture) = capture.as_mut() {
                    let main = sent[Bus::Main.index()];
                    capture.track_frame(t, pos, main, track);
                    mix = mix.added(main);
                }
                for (bus, part) in buses.iter_mut().zip(sent) {
                    *bus = bus.added(part);
                }
            }
            if let Some(capture) = capture.as_mut() {
                capture.mix_frame(pos, mix);
            }
            for (b, bus) in buses.iter().enumerate() {
                slot[b * BUS_CHANNELS] = bus.l * bus_gain[b];
                slot[b * BUS_CHANNELS + 1] = bus.r * bus_gain[b];
            }
        }
    }

    /// The same as [`Self::render`], block by block instead of frame by frame - the path taken while
    /// at least one plugin insert is installed, because a plugin wants a block.
    ///
    /// Per track the unpanned signal of each bus is rendered into a scratch block, the track's
    /// inserts run over it (see [`super::insert`] for which bus signal they process), and the
    /// panner places the result on the bus sums. The bus inserts then run over each bus sum, and
    /// only after them is the click added and the bus volume applied - the click stays outside
    /// every plugin. Long segments are cut into pieces of [`MAX_BLOCK`] frames.
    fn render_blocks(
        &mut self,
        out: &mut [f32],
        start: u64,
        input: &[f32],
        in_base: usize,
        in_frames: usize,
    ) {
        let frames = out.len() / BUS_SAMPLES;
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAX_BLOCK);
            self.render_block(
                &mut out[done * BUS_SAMPLES..(done + n) * BUS_SAMPLES],
                start + done as u64,
                input,
                in_base + done,
                in_frames,
            );
            done += n;
        }
    }

    fn render_block(
        &mut self,
        out: &mut [f32],
        start: u64,
        input: &[f32],
        in_base: usize,
        in_frames: usize,
    ) {
        let n = out.len() / BUS_SAMPLES;
        let channels = self.input_channels;
        let monitor_gain = if self.monitor_muted { 0.0 } else { self.monitor_gain };
        let fades = self.monitor_fades;
        let collapsed = self.routing.collapsed();
        let transport = self.plugin_transport(start);
        let sources = self.sources.as_deref();
        let in_index = self.in_index;
        let staged = self.staged;
        let Some(rack) = self.inserts.as_deref_mut() else {
            return;
        };
        // Commands split the block before it gets here, so the clock is the same for every frame
        // of this piece; the plugins are told where it stands at the first one.
        rack.set_transport(transport);
        let mut capture = self.capture.as_deref_mut().and_then(CaptureSlot::session);
        let mut probe = self.probe.as_deref_mut();
        for bus in rack.bus_scratch.iter_mut() {
            bus.clear(n);
        }
        let mut track_started = Instant::now();
        for (t, track) in self.tracks.iter_mut().enumerate() {
            // A reorder whose fade-out is done happens here, between two blocks of silence.
            rack.begin_track(t);
            // Plugins between the built-in effects: the chain is run in segments around them
            // (`render_split_chain`), so the frame loop only gathers what goes into it.
            let split = rack.track_splits_chain(t);
            let mut spread = Spread::Shared;
            {
                let scratch = &mut rack.track_scratch[t];
                for i in 0..n {
                    let monitor = if track.is_instrument() {
                        instrument_frame(track, sources, t, in_base + i, start + i as u64)
                    } else {
                        let gain = monitor_gain
                            * MonitorRamp::gain_of(fades.get(t).copied().flatten(), start + i as u64);
                        if staged.get(t).copied().unwrap_or(false) {
                            staged_monitor_frame(track, sources, t, in_base + i, in_frames, gain, in_index)
                        } else {
                            monitor_frame(track, input, in_base + i, in_frames, channels, gain, in_index)
                        }
                    };
                    let (wet, s) = if split {
                        track.render_sources(start + i as u64, monitor, collapsed)
                    } else {
                        track.render_unpanned(start + i as u64, monitor, collapsed)
                    };
                    spread = s;
                    for (b, block) in scratch.iter_mut().enumerate() {
                        block.l[i] = wet[b].l;
                        block.r[i] = wet[b].r;
                    }
                }
            }
            // The keys a harmonizer on this track listens to, for this block.
            rack.set_events(start, n, sources.map_or(&[], |s| s.insert_events(t)));
            if split {
                render_split_chain(track, rack, t, n, spread);
            } else {
                // One instance per slot: it processes the Main signal. When both buses carry the
                // same signal, the result serves both; when they differ, Monitor goes without the
                // plugins.
                rack.process_track(t, Bus::Main.index(), n);
                if spread == Spread::Shared {
                    let [main, monitor] = &mut rack.track_scratch[t];
                    monitor.l[..n].copy_from_slice(&main.l[..n]);
                    monitor.r[..n].copy_from_slice(&main.r[..n]);
                }
            }
            rack.fade_track(t, n);
            // Fader and panner, frame by frame: the fader's smoother advances once per frame and
            // serves both buses, exactly as in the frame path.
            let [scratch_main, scratch_monitor] = &rack.track_scratch[t];
            let [bus_main, bus_monitor] = &mut rack.bus_scratch;
            for i in 0..n {
                let g = track.fader_next();
                let main = track.strip(Frame::new(scratch_main.l[i], scratch_main.r[i]), g);
                let monitor =
                    track.strip(Frame::new(scratch_monitor.l[i], scratch_monitor.r[i]), g);
                bus_main.l[i] += main.l;
                bus_main.r[i] += main.r;
                bus_monitor.l[i] += monitor.l;
                bus_monitor.r[i] += monitor.r;
                track.note_strip_peak(main);
                track.note_strip_peak(monitor);
                if let Some(capture) = capture.as_mut() {
                    capture.track_frame(t, start + i as u64, main, track);
                }
                if let Some(probe) = probe.as_mut() {
                    probe.loops.push((t, start + i as u64, track.play_frame(start + i as u64)));
                }
            }
            let now = Instant::now();
            self.profile
                .add_track(t, now.saturating_duration_since(track_started).as_nanos() as u64);
            track_started = now;
        }
        for b in 0..BUS_COUNT {
            rack.process_bus(b, n);
        }
        if let Some(capture) = capture.as_mut() {
            // The Main bus after its inserts; the click and the bus volume come after this.
            let main = &rack.bus_scratch[Bus::Main.index()];
            for i in 0..n {
                capture.mix_frame(start + i as u64, Frame::new(main.l[i], main.r[i]));
            }
        }
        let click_bus = if collapsed { Bus::Main } else { Bus::Monitor }.index();
        let clicking = (self.click || self.count_in.is_some()) && self.transport && self.gate;
        for (i, slot) in out.chunks_exact_mut(BUS_SAMPLES).enumerate() {
            let click = if clicking {
                self.metro.sample_at(&self.timeline, start + i as u64) * self.click_gain
            } else {
                0.0
            };
            for b in 0..BUS_COUNT {
                let block = &rack.bus_scratch[b];
                let c = if b == click_bus { click } else { 0.0 };
                slot[b * BUS_CHANNELS] = (block.l[i] + c) * self.bus_gain[b];
                slot[b * BUS_CHANNELS + 1] = (block.r[i] + c) * self.bus_gain[b];
            }
        }
    }

    /// Meter every bus channel separately - a mix that is loud only on one side, or only in the
    /// headphones, has to show that where it happens.
    ///
    /// Nothing is clamped here any more. A bus is not a socket: on a two-output interface both
    /// buses share one, and a per-bus clamp could neither see nor prevent an over of what really
    /// leaves. The protection sits where the signal does leave, per device channel, in
    /// [`Self::place_output`]; the bus meter shows the true level, above 0 dBFS included.
    #[inline]
    fn meter_buses(&mut self, output: &[f32]) {
        let mut peak = [[0.0f32; BUS_CHANNELS]; BUS_COUNT];
        for frame in output.chunks_exact(BUS_SAMPLES) {
            for (i, &v) in frame.iter().enumerate() {
                let a = meter_value(v);
                let cell = &mut peak[i / BUS_CHANNELS][i % BUS_CHANNELS];
                if a > *cell {
                    *cell = a;
                }
            }
        }
        for b in 0..BUS_COUNT {
            for c in 0..BUS_CHANNELS {
                self.bus_peak[b][c] = self.bus_peak[b][c].max(peak[b][c]);
            }
        }
    }

    /// The output stage: put the bus block [`Self::process`] just produced on the device's
    /// channels, meter every device channel, and run the safety limiter over it.
    ///
    /// `buses` is that bus block, `device` the interleaved device buffer of the same frame count
    /// with `channels` samples per frame. This is the one place a bus becomes a socket, called by
    /// every output callback right after `process`; the routing comes from the engine, so a
    /// `SetBusOutput` takes effect on the very next block.
    ///
    /// Per device channel, in this order: the buses are placed ([`place_buses`] - buses that share
    /// a channel are one mix there, every source once); the sum is metered - the only meter that
    /// shows what the socket really gets; then the [`OutputLimiter`] turns anything above
    /// -0.3 dBFS down so that an over never reaches the room or the headphones as hard digital
    /// clipping, and how far it had to go is reported. While nothing is over it changes no bit. No
    /// allocation, no lookahead, no latency. The recording is taken long before this, inside
    /// `process`, and is never limited.
    pub fn place_output(&mut self, buses: &[f32], device: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        let routing = self.routing;
        let mut peak = [0.0f32; OUT_METERS];
        let mut ratio = [1.0f32; OUT_METERS];
        for (bus_frame, dev_frame) in buses
            .chunks_exact(BUS_SAMPLES)
            .zip(device.chunks_exact_mut(channels))
        {
            place_buses(bus_frame, dev_frame, &routing);
            for (c, slot) in dev_frame.iter_mut().enumerate() {
                let x = *slot;
                let y = self.limiter.process(c, x);
                *slot = y;
                if c < OUT_METERS {
                    let a = meter_value(x);
                    if a > peak[c] {
                        peak[c] = a;
                    }
                    if a > 0.0 {
                        let r = y.abs() / a;
                        if r < ratio[c] {
                            ratio[c] = r;
                        }
                    }
                }
            }
        }
        for c in 0..OUT_METERS {
            self.out_peak[c] = self.out_peak[c].max(peak[c]);
            self.out_ratio[c] = self.out_ratio[c].min(ratio[c]);
        }
        self.lap(Phase::Output);
    }

    /// Where each bus leaves the machine - what [`Self::place_output`] places by.
    #[inline]
    pub fn routing(&self) -> BusRouting {
        self.routing
    }

    /// Write the consumed input frames into the running takes, latency-compensated, and meter every
    /// track's input channels on the way.
    ///
    /// A stereo track reads two device channels of the same input frame and stores them as one
    /// frame of its loop buffer. Both therefore land at the same musical position `m = k - R`,
    /// which is what keeps the two sides of a stereo take exactly aligned - see the module comment
    /// on why `R` is a frame count and never a sample count.
    ///
    /// `R` is read **per track**, because two tracks need not share a way in. The same input frame
    /// `k` therefore lands at different musical positions on two tracks with different values -
    /// displaced by exactly the difference of the two, which is the point of the whole exercise.
    #[inline]
    fn record_input(&mut self, input: &[f32], frames: usize) {
        let ch = self.input_channels;
        let collapsed = self.routing.collapsed();
        for j in 0..frames {
            let k = self.in_index + j as u64;
            let base = j * ch;
            for t in 0..self.tracks.len() {
                // An instrument track records its instrument, on the output axis.
                if self.tracks[t].is_instrument() {
                    continue;
                }
                let latency = self.tracks[t].latency_frames();
                // Nothing that arrives in the first R frames of the session was played after
                // position 0, so there is no musical position to store it at.
                let recordable = k >= latency;
                // The one line the whole compensation comes down to. See the module comment.
                let pos = k.wrapping_sub(latency);
                let input_of = self.tracks[t].input();
                let count = self.tracks[t].channels().count();
                // One device sample per recorded channel. A frame that is short (the device
                // delivered fewer channels than a track asks for) is skipped whole rather than
                // half-written, which would put one side of a stereo take one frame out.
                let mut recorded = Frame::SILENT;
                let mut complete = true;
                for c in 0..count {
                    match input.get(base + input_of.device_channel(c)) {
                        Some(&s) => recorded.set_channel(c, s),
                        None => complete = false,
                    }
                }
                if !complete {
                    continue;
                }
                for c in 0..count {
                    self.tracks[t].note_input_peak(c, recorded.channel(c).abs());
                }
                // A mono track's single sample is fanned out here, so `Track::write` receives a
                // frame in both cases and stores whatever its channel count says.
                let frame = if self.staged.get(t).copied().unwrap_or(false) {
                    // Printed: what the input stage made of it; the input meter shows the voice.
                    staged_frame(&self.tracks[t], self.sources.as_deref(), t, j)
                } else if count == 1 {
                    Frame::mono(recorded.l)
                } else {
                    recorded
                };
                if !recordable {
                    continue;
                }
                let wrote = self.record_frame(t, pos, frame);
                // After the take: the history holds what *precedes* the frame a take begins with.
                self.tracks[t].remember(pos, frame);
                // The recorder hears what the musician plays on this track while it records,
                // overdubs or hears through - placed at `pos`, the same position the take uses.
                self.capture_live(t, pos, k, frame, wrote, collapsed);
            }
        }
    }

    /// Hand the recorder one live input frame of track `t` at musical position `pos` (input index
    /// `k`), weighted by how much of it is "live" right now: 1 while the track records or
    /// monitors, 0 otherwise, and a fade where either begins or ends - the same few milliseconds
    /// the loop playback fades over, so the dry stem never steps either:
    ///
    /// * monitoring switched on or off fades with the monitor itself;
    /// * a take that the loop takes over from (or that just ends) fades out over its last frames,
    ///   exactly where the loop's lead-in fades in - the seam crossfade, in the stem;
    /// * a take that begins out of silence gets its pre-roll faded in before its first frame,
    ///   the way the loop will play it.
    fn capture_live(&mut self, t: usize, pos: u64, k: u64, frame: Frame, wrote: bool, collapsed: bool) {
        let fresh = self.tracks[t].take_fresh_take();
        if self.capture.is_none() && self.probe.is_none() {
            return;
        }
        let track = &self.tracks[t];
        let monitor = track.monitor_level(k);
        let take = if wrote {
            let follows = track.has_pending() || self.latch.on(t);
            match track.take() {
                Some(take) if !follows => match take.end {
                    Some(end) if end > pos && end - pos <= track.fade_len() => {
                        let fade = track.fade_len();
                        fade_out(fade - (end - pos), fade)
                    }
                    _ => 1.0,
                },
                _ => 1.0,
            }
        } else {
            0.0
        };
        let weight = take + (1.0 - take) * monitor;
        if let Some(probe) = self.probe.as_deref_mut() {
            probe.weights.push((t, k, weight));
        }
        let reach = crate::capture::live_reach(track, collapsed, k);
        let before = self.live_weight[t];
        self.live_weight[t] = weight;
        let Some(capture) = self.capture.as_deref_mut().and_then(CaptureSlot::session) else {
            return;
        };
        if let Some(start) = fresh
            && before < 1.0
            && let Some(layer) = track.take().map(|take| take.layer)
        {
            let edge = track.edge();
            for j in 0..edge {
                let Some(p) = (start + j).checked_sub(edge) else {
                    continue;
                };
                let g = fade_in(j, edge) * (1.0 - before);
                let v = track.pre_roll(layer, j as usize);
                capture.live_frame(t, p, Frame::new(v.l * g, v.r * g), track, 1.0, reach);
            }
        }
        capture.live_frame(t, pos, frame, track, weight, reach);
    }

    /// The take part of [`Self::record_input`] for one track and one input frame at musical
    /// position `pos`. Returns whether the frame went into a take.
    #[inline]
    fn record_frame(&mut self, t: usize, pos: u64, frame: Frame) -> bool {
        let Some(take) = self.tracks[t].take() else {
            return false;
        };
        if pos < take.start {
            return false;
        }
        // Two ways a take ends: at the position it was stopped at, or - if it was never stopped -
        // at the buffer length (first layer) respectively after one pass through the loop
        // (overdub), instead of overwriting what it just recorded.
        let ended = match take.end {
            Some(end) if pos >= end => Some(end),
            _ => match self.tracks[t].take_limit() {
                Some(limit) if pos >= limit => Some(limit),
                _ => None,
            },
        };
        if let Some(end) = ended {
            self.finish_take(t, end);
            // This very sample is the first one *after* the old take - and therefore the first
            // one of a take queued behind it, if the two are back to back.
            let wrote = self.write_into_take(t, pos, frame);
            if wrote {
                self.latch.note(t, frame);
            }
            return wrote;
        }
        let frame = scaled(frame, self.cut_gain(t, take.start, pos));
        self.tracks[t].write(pos, frame);
        self.latch.note(t, frame);
        true
    }

    /// Finish the monitor fades the output has passed: a fade-in is simply done, a fade-out
    /// switches the monitoring off. Once per process call, so a faded-out track is off within one
    /// block of the fade's end (it is silent from the end on either way).
    fn settle_monitor_fades(&mut self) {
        let now = self.out_pos;
        for t in 0..self.tracks.len().min(MAX_TRACKS) {
            if let Some(ramp) = self.monitor_fades[t]
                && now >= ramp.to
            {
                if !ramp.rising {
                    self.tracks[t].set_monitor(false);
                }
                self.monitor_fades[t] = None;
            }
        }
    }

    /// How much of the input a take of `t` that began at `start` records at musical position
    /// `pos`: everything, nothing from its cut on (`Command::CutTake`, the score's `skip_end`), and
    /// in between the loop's own edge fade - one fade length (10 ms, `Track::edge`), raised cosine
    /// - into the cut. It is an edge of the loop like a seam and is played back as one: a straight
    /// 2 ms ramp, as this was first built, bends the low-frequency material hard enough at its
    /// corners to click on every pass (`clean_tests::skip_end_in_the_owners_score_...`).
    /// The silence is written, not skipped: the take keeps its length and its later frames are
    /// defined. Only the recording is touched - the monitored input is heard as it is.
    #[inline]
    pub(super) fn cut_gain(&self, t: usize, start: u64, pos: u64) -> f32 {
        match self.cuts.get(t).copied().flatten() {
            Some((at, from)) if at == start => {
                let fade = self.tracks[t].edge();
                if pos >= from {
                    0.0
                } else if pos + fade > from {
                    fade_out(fade - (from - pos), fade)
                } else {
                    1.0
                }
            }
            _ => 1.0,
        }
    }

    /// Write one frame into whatever take is open on this track, if the position belongs to it.
    #[inline]
    fn write_into_take(&mut self, track: usize, pos: u64, frame: Frame) -> bool {
        let Some(take) = self.tracks[track].take() else {
            return false;
        };
        if pos < take.start {
            return false;
        }
        if take.end.map(|end| pos >= end).unwrap_or(false) {
            return false;
        }
        if self.tracks[track]
            .take_limit()
            .map(|limit| pos >= limit)
            .unwrap_or(false)
        {
            return false;
        }
        let frame = scaled(frame, self.cut_gain(track, take.start, pos));
        self.tracks[track].write(pos, frame);
        true
    }

    fn apply(&mut self, cmd: Command) {
        // Every track-scoped command is checked once, here, so nothing below can index out of range.
        if let Some(track) = cmd.track()
            && track >= self.tracks.len()
        {
            self.refuse(Refusal::NoSuchTarget);
            return;
        }
        if let Some(track) = cmd.track() {
            let now = self.now;
            self.tracks[track].settle_play(now);
        }
        match cmd {
            Command::StartRecord { track, at } => {
                // The past cannot be recorded: input frames older than the current musical input
                // position are already gone, so a late command starts here instead. This also
                // guarantees the first layer is written strictly sequentially.
                let start = at.max(self.musical_input_pos(track));
                if self.tracks[track].take_is_finishing() {
                    // The running take is only waiting for its tail; queue this one behind it.
                    self.schedule_take(track, start, true);
                } else {
                    self.clear_track(track);
                    self.begin_take(track, start, true);
                    self.midi_take_begun(track, true);
                }
            }
            Command::StartOverdub { track, at } => {
                let start = at.max(self.musical_input_pos(track));
                let finishing = self.tracks[track].take_is_finishing();
                if self.tracks[track].take().is_some() && !finishing {
                    self.refuse(Refusal::Busy);
                    return;
                }
                // An overdub on an empty track is simply the first take - the musician should not
                // have to know which key defines the loop. A take that is finishing has already
                // published its loop length, so `has_content` covers that case too.
                let defines_loop = !self.tracks[track].has_content();
                if !defines_loop && self.tracks[track].layer_count() >= MAX_LAYERS {
                    self.refuse(Refusal::LayerLimit);
                    return;
                }
                if finishing {
                    self.schedule_take(track, start, defines_loop);
                } else {
                    if defines_loop {
                        self.clear_track(track);
                    }
                    self.begin_take(track, start, defines_loop);
                    self.midi_take_begun(track, true);
                }
            }
            Command::LatchOverdub { track, on, .. } => self.latch.set(track, on),
            Command::CutTake { track, at, from } => {
                self.cuts[track] = Some((at, from));
                self.midi_cut_known(track);
            }
            Command::StopRecord { track, at } => {
                // The loop length is known now, even though the last R samples of the take are
                // still travelling in from the interface. Publishing it here is what makes the
                // switch from recording to playing seamless at the loop boundary.
                self.tracks[track].set_take_end(at);
                self.midi_length_known(track);
            }
            Command::StartPlay { track, at } => self.play_at(track, true, at),
            Command::RestartLoop { track, at, play } => {
                let now = self.read_now(track);
                if !self.tracks[track].arm_restart(at, play, now) {
                    self.refuse(Refusal::Busy);
                }
            }
            Command::StopPlay { track, at } => {
                self.play_at(track, false, at);
                self.release_layers(track, None);
            }
            Command::SetLoopKind { track, midi } => {
                if !self.tracks[track].set_midi_loop(midi) {
                    self.refuse(Refusal::Busy);
                }
            }
            Command::ClearTrack { track, .. } => {
                self.latch.set(track, false);
                self.clear_track(track);
                // A harmonizer on it lets go of its voices - only on a clear asked for, not on the
                // implicit one a new first take does (the singer may hold a chord into it).
                if let Some(rack) = self.inserts.as_deref_mut() {
                    rack.release_track(track);
                }
            }
            Command::ClearAll { .. } => {
                self.latch.all_off();
                self.monitor_fades = [None; MAX_TRACKS];
                for track in 0..self.tracks.len() {
                    self.clear_track(track);
                    self.tracks[track].restore_defaults();
                }
                if let Some(rack) = self.inserts.as_deref_mut() {
                    rack.release_all();
                }
            }
            Command::SetMonitor { track, on } => {
                // A configured fade that is still running ends here; the anti-click ramp takes
                // over from the level that fade had reached, so nothing jumps.
                // An instrument track is monitored on the output axis (`instrument_frame`).
                let k = if self.tracks[track].is_instrument() {
                    self.now
                } else {
                    self.in_index + (self.now.saturating_sub(self.out_pos))
                };
                let reached = MonitorRamp::gain_of(self.monitor_fades[track], self.now);
                self.monitor_fades[track] = None;
                self.tracks[track].fade_monitor_from(on, k, reached);
            }
            Command::MonitorFade {
                track,
                at,
                on,
                frames,
            } => {
                // The configured fade is the whole fade: the track's own 10 ms anti-click ramp is
                // set to its end state at once, so the two never multiply into a slower curve or a
                // level bump.
                // A track that is already heard at full level stays so: starting a rise from
                // silence under it would cut it out for a moment.
                let heard = self.tracks[track].monitor() && self.monitor_fades[track].is_none();
                if on {
                    self.tracks[track].set_monitor(true);
                }
                // Only a track that is heard can fade out; one that is not stays as it is.
                if (on && !heard) || (!on && self.tracks[track].monitor()) {
                    self.monitor_fades[track] = Some(MonitorRamp {
                        from: at,
                        to: at + frames.max(1),
                        rising: on,
                    });
                }
            }
            Command::SetPan { track, pan } => self.tracks[track].set_pan(pan),
            // The channel strip: a few stores and a new smoother target. Listening only - nothing
            // here reaches `record_input`, so a muted or soloed-away track records as before.
            Command::SetTrackGain { track, gain } => {
                let any = self.any_solo;
                self.tracks[track].set_gain(gain, any);
            }
            Command::SetTrackMute { track, on } => {
                let any = self.any_solo;
                self.tracks[track].set_muted(on, any);
            }
            Command::SetTrackSolo { track, on } => {
                self.tracks[track].set_soloed(on);
                self.any_solo = self.tracks.iter().any(Track::soloed);
                let any = self.any_solo;
                for t in self.tracks.iter_mut() {
                    t.retarget(any);
                }
            }
            // The three bus commands are pure output-stage changes: a few bytes each, nothing
            // allocated, and nothing that can reach a layer buffer. That is what makes them safe to
            // press while a take is running.
            Command::SetTrackSend {
                track,
                source,
                send,
            } => match source {
                TrackSource::Loop => self.tracks[track].set_loop_send(send),
                TrackSource::Monitor => self.tracks[track].set_monitor_send(send),
            },
            Command::SetBusGain { bus, gain } => {
                self.bus_gain[bus.index()] = gain.clamp(0.0, MAX_BUS_GAIN);
            }
            Command::SetBusOutput { bus, out } => {
                // Clamped against what the device really has, so a routing that names a socket
                // nobody owns lands on one that exists instead of going silent.
                self.routing.set(bus, out.clamped(self.output_channels));
            }
            // Two integer additions and a store, on a track that already exists. Nothing is
            // allocated and nothing already recorded is moved: the new value decides where the
            // *next* input frame goes, which is the only honest way to change it while a loop is
            // playing - the material in the buffer was stored with the old one and stays where it
            // was played.
            Command::SetTrackLatency { track, latency } => {
                let default = self.latency;
                self.tracks[track].set_latency(latency, default);
            }
            Command::SetLayerMute {
                track,
                layer,
                muted,
            } => {
                if !self.tracks[track].set_layer_muted(layer, muted) {
                    self.refuse(Refusal::NoSuchTarget);
                } else if muted {
                    self.release_layers(track, Some(layer));
                }
            }
            Command::SetLayerGain { track, layer, gain } => {
                if !self.tracks[track].set_layer_gain(layer, gain) {
                    self.refuse(Refusal::NoSuchTarget);
                }
            }
            Command::RemoveLayer { track, layer } => {
                // Removing while a take runs would renumber the layer that take writes into.
                if self.tracks[track].take().is_some() {
                    self.refuse(Refusal::Busy);
                    return;
                }
                match self.tracks[track].remove_layer(layer) {
                    Some(buffer) => {
                        // Whatever was removed, layer 0 is no longer known to be the stand-in.
                        self.latch.set_placeholder(track, false);
                        self.retire_store(track, buffer);
                    }
                    None => self.refuse(Refusal::NoSuchTarget),
                }
            }
            Command::UndoLayer { track } => self.undo_layer(track),
            Command::SetClick { on } => self.click = on,
            Command::SetTempo {
                bpm,
                signature,
                layer_frames,
            } => {
                // A tempo change redefines what every sample position means, so it is only safe
                // while nothing is recorded, recording or playing.
                if self.tracks.iter().any(|t| {
                    t.layer_count() > 0 || t.take().is_some() || t.playing()
                }) {
                    self.refuse(Refusal::Tempo);
                } else {
                    // Bar 1 stays where the transport put it; the control thread's mirror keeps
                    // the same `zero`, so both sides go on agreeing about where every bar is.
                    self.timeline = Timeline::new(self.timeline.sample_rate(), bpm, signature)
                        .with_zero(self.timeline.zero());
                    // Only a *changed* length invalidates the stocks, and the two sides of the
                    // buffer accounting have to agree on when that happened - `LayerPool::
                    // set_layer_frames` makes exactly the same comparison. A tempo change that
                    // leaves the loop the same length (a different time signature at the same
                    // BPM, say) keeps its buffers.
                    if layer_frames != self.layer_frames {
                        self.layer_frames = layer_frames;
                        // Both stocks are the wrong length now; hand them back and let the control
                        // thread send buffers that fit.
                        for kind in 0..BUFFER_KINDS {
                            while let Some(buffer) = self.spares[kind].pop() {
                                self.buffers.retire(buffer);
                            }
                        }
                        // Start the buffer accounting over, as the pool does. Buffers of the old
                        // length that are still in the install queue are then charged to a stock
                        // they were not pushed from, which makes the control thread supply *too
                        // many* for a moment - the harmless direction, because the stock size in
                        // the status snapshot puts a hard ceiling on it. Without the reset the
                        // error would point the other way and be permanent.
                        self.buffers_taken = [0; BUFFER_KINDS];
                    }
                }
            }
            // The effect commands are the cheapest kind there is: they change a few numbers on a
            // chain that already exists. Nothing is allocated, and the coefficient arithmetic
            // behind a preset is a few dozen transcendental operations, once.
            Command::SetFxBypass { track, on } => self.tracks[track].set_fx_bypass(on),
            Command::SetFxEnabled { track, slot, on } => {
                self.tracks[track].set_fx_enabled(slot, on)
            }
            Command::SetFxParam { track, param } => self.tracks[track].set_fx_param(param),
            Command::TouchFxEnabled { track, slot, on } => {
                self.tracks[track].touch_fx_enabled(slot, on)
            }
            Command::TouchFxParam { track, param } => self.tracks[track].touch_fx_param(param),
            Command::LoadFxPreset { track, preset } => self.tracks[track].load_fx_preset(preset),
            // Two stores. The values are read once per block in `render`.
            Command::SetClickGain { gain } => {
                self.click_gain = gain.clamp(0.0, super::command::MAX_LEVEL_GAIN);
            }
            Command::SetMonitorGain { gain } => {
                self.monitor_gain = gain.clamp(0.0, super::command::MAX_LEVEL_GAIN);
            }
            Command::SetMonitorMute { on } => self.monitor_muted = on,
            Command::TransportStart { at } => self.start_transport(at),
            Command::CountIn { at, end } => {
                self.start_transport(at);
                for track in 0..self.tracks.len() {
                    let now = self.read_now(track);
                    self.tracks[track].hold(true, now);
                    self.release_layers(track, None);
                }
                self.count_in = Some(end);
            }
            Command::ClickGate { open, bar1, .. } => {
                self.gate = open;
                self.gate_bar1 = open.then_some(bar1);
            }
            Command::TransportStop => self.stop_transport(),
            // The waiting room was emptied where it was taken out of it.
            Command::DropWaiting { .. } => {}
            Command::CancelStop { track, at, take } => self.cancel_stop(track, at, take),
            Command::Stop => {
                self.latch.all_off();
                for track in 0..self.tracks.len() {
                    self.cancel_takes(track);
                    let now = self.read_now(track);
                    if self.tracks[track].midi_loop() {
                        self.tracks[track].set_playing(false);
                    } else {
                        self.tracks[track].fade_playing(false, now);
                    }
                    self.release_layers(track, None);
                }
                self.stopped = true;
            }
        }
    }

    /// Take a stop pressed by hand back while it still waits (`Command::CancelStop`).
    ///
    /// Only the waiting room is touched: a stop that has already acted - or started its fade, which
    /// is the same thing on an audio loop, see [`Self::due`] - is not in it any more, and then
    /// nothing changes. For an early take end both halves have to be waiting; finding the
    /// `StopRecord` gone means the take's end is already set, and dropping only the `StartPlay`
    /// would leave a take that ends into silence. `rposition` + `remove` on a `Vec` of `Copy`
    /// commands: a scan and a memmove, nothing allocated.
    fn cancel_stop(&mut self, track: usize, at: u64, take: bool) {
        // Which waiting command is which: 0 a playback stop, 1 a take end, 2 the play after it.
        let slot = |cmd: &Command| match *cmd {
            Command::StopPlay { track: t, at: a } if t == track && a == at => Some(0),
            Command::StopRecord { track: t, at: a } if t == track && a == at => Some(1),
            Command::StartPlay { track: t, at: a } if t == track && a == at => Some(2),
            _ => None,
        };
        let newest = |which: usize| {
            self.scheduled
                .iter()
                .rposition(|(_, cmd)| slot(cmd) == Some(which))
        };
        if !take {
            if let Some(i) = newest(0) {
                self.scheduled.remove(i);
            }
            return;
        }
        let (Some(end), Some(play)) = (newest(1), newest(2)) else {
            return;
        };
        // The later slot first, so the earlier index still points at its command.
        self.scheduled.remove(end.max(play));
        self.scheduled.remove(end.min(play));
    }

    /// Start or stop a track's loop counting from output position `at`: on an audio loop a switch
    /// on the read axis, armed a fade ahead (see [`Self::due`]); a MIDI loop switches as it always
    /// did.
    fn play_at(&mut self, track: usize, on: bool, at: u64) {
        if self.tracks[track].midi_loop() {
            self.tracks[track].set_playing(on);
            return;
        }
        let advance = self.tracks[track].playback_advance();
        let now = self.read_now(track);
        self.tracks[track].arm_playing(on, at + advance, now, at);
    }

    /// The read position of a track's loop at the output position the current command acts at.
    #[inline]
    fn read_now(&self, track: usize) -> u64 {
        self.now.max(self.out_pos) + self.tracks[track].playback_advance()
    }

    /// Whether the click sounds: switched on (or a free count-in runs), the clock runs, and no score
    /// holds its window closed.
    #[inline]
    fn clicking(&self) -> bool {
        (self.click || self.count_in.is_some()) && self.transport && self.gate
    }

    /// The transport starts at `at`, which becomes bar 1.
    ///
    /// Every loop is re-anchored there, so it plays from its top - the musician pressed Start and
    /// expects the song to begin, not to resume at whatever phase the sample counter has reached.
    /// A take that is still open can only be one whose end has passed and which is waiting for its
    /// last `R` frames (the stop keeps exactly those, see [`Self::stop_transport`]); it is closed
    /// first, because moving the origin under a take that is still writing would tear it apart.
    /// Bounded work: a handful of stores per track, nothing allocated.
    fn start_transport(&mut self, at: u64) {
        self.latch.all_off();
        self.count_in = None;
        for t in 0..self.tracks.len() {
            if let Some(take) = self.tracks[t].take() {
                let end = take.end.unwrap_or(at);
                self.finish_take(t, end);
                // `finish_take` may promote a queued take; the stop dropped all of those, so this
                // only guards against a start that was not preceded by a stop.
                self.cancel_takes(t);
            }
            self.tracks[t].rebase(at);
            let now = self.read_now(t);
            self.tracks[t].hold(false, now);
        }
        self.timeline = self.timeline.with_zero(at);
        self.transport = true;
    }

    /// The transport stops now. Layers and play states stay; the loops fall silent.
    ///
    /// What happens to a take, chosen so that no half-made layer survives and nothing finished is
    /// lost:
    ///
    /// * **armed** (not begun yet): dropped, with its buffer.
    /// * **first take of a loop**, end not reached: discarded, and the track is empty again. A loop
    ///   cut off wherever the button happened to be pressed would have a length that fits no bar.
    /// * **first take whose end has passed** and which only waits for its last `R` frames: kept -
    ///   it finishes on its own while the transport stands, because input keeps arriving.
    /// * **overdub**: ended right here and kept. A layer is addressed modulo the loop, so a partial
    ///   pass is simply a layer that is silent for the rest of the loop - what was played stays.
    fn stop_transport(&mut self) {
        self.latch.all_off();
        self.count_in = None;
        let now = self.out_pos;
        for t in 0..self.tracks.len() {
            if let Some(buffer) = self.tracks[t].take_pending_buffer() {
                self.retire_store(t, buffer);
            }
            if let Some(take) = self.tracks[t].take() {
                let begun = take.start < now && self.musical_input_pos(t) > take.start;
                if !begun {
                    self.discard_take(t, take.defines_loop);
                } else if take.defines_loop {
                    if !take.end.is_some_and(|end| end <= now) {
                        self.clear_track(t);
                    }
                } else {
                    let end = take.end.map_or(now, |end| end.min(now));
                    self.tracks[t].set_take_end(end);
                }
            }
            let now = self.read_now(t);
            self.tracks[t].hold(true, now);
            self.release_layers(t, None);
        }
        // A harmonizer's voices end with the transport (`InsertProcessor::release`).
        if let Some(rack) = self.inserts.as_deref_mut() {
            rack.release_all();
        }
        self.transport = false;
    }

    /// [`Command::UndoLayer`]: the newest thing on this track goes - a queued take, a running one
    /// with its layer, or else the newest finished layer. Bounded: a few stores, at most two
    /// buffers handed back.
    fn undo_layer(&mut self, track: usize) {
        self.latch.set(track, false);
        self.latch.set_placeholder(track, false);
        // A take queued behind one that is finishing is the newest thing; only it goes.
        if let Some(buffer) = self.tracks[track].take_pending_buffer() {
            self.retire_store(track, buffer);
            return;
        }
        if let Some(take) = self.tracks[track].take() {
            self.discard_take(track, take.defines_loop);
            return;
        }
        match self.tracks[track].pop_layer() {
            Some(buffer) => self.retire_store(track, buffer),
            None => self.refuse(Refusal::NoSuchTarget),
        }
    }

    /// Throw away the running take of one track together with the layer it was writing.
    fn discard_take(&mut self, track: usize, defines_loop: bool) {
        if defines_loop {
            // The take's layer is the only one: `StartRecord` cleared the track before it began.
            self.clear_track(track);
            return;
        }
        self.tracks[track].cancel_take();
        if let Some(buffer) = self.tracks[track].pop_layer() {
            self.retire_store(track, buffer);
        }
    }

    /// Close a take and immediately start whatever was queued behind it.
    fn finish_take(&mut self, track: usize, end: u64) {
        let closed = self.tracks[track].take();
        if closed.is_some() {
            self.midi_take_closing(track);
        }
        self.tracks[track].finish_take(end);
        if closed.is_some() {
            self.midi_take_closed(track, end);
        }
        // A latched pass in which nothing was played goes again before anything else can push a
        // layer - it is the last one, since every take writes into the layer it pushed. A
        // loop-defining one stays as the placeholder that holds the grid (see `super::latch`).
        let preroll = self.midi_preroll();
        let verdict = match closed {
            Some(_) => self.latch.closed(track, end, preroll),
            None => Verdict::Kept,
        };
        // Early notes can only be handed on when a pass follows; the last one keeps them at its
        // end, which is where a hit before the loop's one has always been stored.
        let follows = self.latch.on(track) || self.tracks[track].has_pending();
        let verdict = if verdict == Verdict::EarlyOnly && !follows {
            Verdict::Kept
        } else {
            verdict
        };
        // Notes from the last pre-roll window of an empty pass go to the pass beginning here.
        let replay = verdict == Verdict::EarlyOnly;
        match (closed, verdict) {
            (Some(take), Verdict::Silent | Verdict::EarlyOnly) => {
                if replay {
                    self.midi_drop_tail(track);
                }
                if take.defines_loop {
                    if self.tracks[track].set_layer_muted(0, true) {
                        self.release_layers(track, Some(0));
                    }
                    self.latch.set_placeholder(track, true);
                } else if let Some(buffer) = self.tracks[track].pop_layer() {
                    self.retire_store(track, buffer);
                }
            }
            (Some(take), Verdict::Kept)
                if !take.defines_loop
                    && self.latch.placeholder(track)
                    && self.tracks[track].layer_count() > 1 =>
            {
                // The first pass that was really played takes the placeholder's place. Nothing is
                // running at this instant, so no take's layer index moves under it.
                self.latch.set_placeholder(track, false);
                if let Some(buffer) = self.tracks[track].remove_layer(0) {
                    self.retire_store(track, buffer);
                }
            }
            _ => {}
        }
        if self.tracks[track].pending_defines_loop() {
            // What was queued is a completely new loop, so the old layers go back first.
            self.latch.set_placeholder(track, false);
            self.tracks[track].set_playing(false);
            while let Some(buffer) = self.tracks[track].pop_layer() {
                self.retire_store(track, buffer);
            }
        }
        if let Some(buffer) = self.tracks[track].promote_pending() {
            self.retire_store(track, buffer);
            self.refuse(Refusal::LayerLimit);
        }
        match self.tracks[track].take() {
            Some(_) => {
                self.latch.begun(track);
                self.midi_length_known(track);
                self.midi_take_begun(track, replay);
            }
            // Nothing queued behind it: a latched track carries straight on with the next pass,
            // starting on the very sample the closed take ended on.
            None if closed.is_some() && self.latch.on(track) => {
                if self.tracks[track].layer_count() >= MAX_LAYERS {
                    self.latch.set(track, false);
                    self.refuse(Refusal::OverdubFull);
                } else {
                    self.begin_take(track, end, false);
                    if self.tracks[track].take().is_none() {
                        // `begin_take` has said why (no buffer); do not try again every frame.
                        self.latch.set(track, false);
                    } else {
                        self.midi_take_begun(track, replay);
                    }
                }
            }
            None => {}
        }
        // The latch has ended and nothing was ever played: the placeholder is all there is, and a
        // track holding only silence is an empty track.
        if self.tracks[track].take().is_none()
            && self.latch.placeholder(track)
            && self.tracks[track].layer_count() <= 1
        {
            self.clear_track(track);
        }
    }

    /// The MIDI pre-roll window in frames: a thirty-second note. Notes up to this much before a
    /// take's start belong to it (see `midiproc`).
    #[inline]
    pub(super) fn midi_preroll(&self) -> u64 {
        (self.timeline.samples_per_quarter() / 8.0).round() as u64
    }

    /// Queue a take behind the one that is currently finishing.
    fn schedule_take(&mut self, track: usize, start: u64, defines_loop: bool) {
        let Some(buffer) = self.take_store(track) else {
            self.refuse(Refusal::NoBuffer);
            return;
        };
        if let Some(previous) = self.tracks[track].set_pending(start, defines_loop, buffer) {
            self.retire_store(track, previous);
        }
    }

    /// Take a prepared buffer and open a take with it, or report why that failed.
    fn begin_take(&mut self, track: usize, start: u64, defines_loop: bool) {
        if self.tracks[track].layer_count() >= MAX_LAYERS {
            self.refuse(Refusal::LayerLimit);
            return;
        }
        let Some(buffer) = self.take_store(track) else {
            self.refuse(Refusal::NoBuffer);
            return;
        };
        if defines_loop {
            self.tracks[track].begin_loop_take(start, buffer);
        } else {
            self.tracks[track].begin_overdub_take(start, buffer);
        }
        self.latch.begun(track);
    }

    /// Cancel whatever this track is doing and give every one of its buffers back.
    fn clear_track(&mut self, track: usize) {
        self.latch.set_placeholder(track, false);
        self.cancel_takes(track);
        self.tracks[track].set_playing(false);
        while let Some(buffer) = self.tracks[track].pop_layer() {
            self.retire_store(track, buffer);
        }
    }

    /// Drop the running and the queued take of one track, returning the queued take's buffer.
    fn cancel_takes(&mut self, track: usize) {
        self.tracks[track].cancel_take();
        if let Some(buffer) = self.tracks[track].take_pending_buffer() {
            self.retire_store(track, buffer);
        }
    }

    fn refuse(&mut self, reason: Refusal) {
        self.ignored_commands += 1;
        self.refusal = reason;
    }

    /// Musical position of the next input frame to be consumed **on this track**. Two tracks with
    /// different compensation are at different musical positions at the same instant, and a
    /// command that must not land in the past has to be measured against the right one.
    ///
    /// An instrument track is recorded on the output axis, so its "input" is the output position
    /// minus its own compensation.
    #[inline]
    fn musical_input_pos(&self, track: usize) -> u64 {
        match self.tracks.get(track) {
            // A MIDI loop is recorded from time stamps: the oldest one still to come was heard `C`
            // before the output position.
            Some(t) if t.midi_loop() => self
                .out_pos
                .saturating_sub(self.instrument_delay.unwrap_or(0)),
            Some(t) if t.is_instrument() => self.out_pos.saturating_sub(t.latency_frames()),
            Some(t) => self.in_index.saturating_sub(t.latency_frames()),
            None => self.in_index.saturating_sub(self.latency),
        }
    }

    fn publish_status(&mut self) {
        // A play state armed ahead counts from its own sample on, as it did before it was armed
        // early: the block that contains it reports it.
        let done = self.out_pos.saturating_sub(1);
        for track in self.tracks.iter_mut() {
            track.settle_play(done);
        }
        // A standing transport stands at bar 1, beat 1 - nothing on screen may count.
        let here = if self.transport {
            self.timeline.locate(self.out_pos)
        } else {
            super::timeline::MusicalPos::default()
        };
        let mut tracks = [TrackStatus::default(); MAX_TRACKS];
        for (i, slot) in tracks.iter_mut().enumerate().take(self.tracks.len()) {
            let musical_input = self.musical_input_pos(i);
            let layer_notes = self.layer_notes(i);
            let rack = self.sources.as_deref();
            let (instrument_loaded, notes, held_notes) = match rack {
                Some(r) => (r.has_instrument(i), r.notes(i), r.held(i).min(255) as u8),
                None => (false, 0, 0),
            };
            let track = &mut self.tracks[i];
            *slot = TrackStatus {
                instrument: track.is_instrument(),
                instrument_loaded,
                notes,
                held_notes,
                latched: self.latch.on(i),
                placeholder: self.latch.placeholder(i),
                midi_loop: track.midi_loop(),
                layer_notes,
                state: track.state(musical_input),
                layers: track.layer_count() as u8,
                muted_mask: track.muted_mask(),
                loop_len: track.loop_len(),
                origin: track.origin(),
                filled: track.filled(),
                input_peak: track.take_input_peak(),
                output_peak: track.take_output_peak(),
                monitor: track.monitor(),
                playing: track.playing(),
                input_channels: {
                    let [a, b] = track.input().pair();
                    [a.min(255) as u8, b.min(255) as u8]
                },
                channels: track.channels().count() as u8,
                pan: track.pan(),
                loop_send: track.loop_send(),
                monitor_send: track.monitor_send(),
                latency: track.latency(),
                latency_frames: track.latency_frames().min(u32::MAX as u64) as u32,
                fx: track.fx_status(),
                gain: track.gain(),
                muted: track.muted(),
                soloed: track.soloed(),
                strip_peak: track.take_strip_peak(),
            };
        }
        let status = Status {
            pos: self.out_pos,
            bar: here.bar,
            beat: here.beat,
            beat_offset: here.offset,
            samples_per_beat: self.timeline.samples_per_beat(),
            tracks,
            track_count: self.tracks.len() as u8,
            bus_peak: self.bus_peak,
            out_peak: self.out_peak,
            out_reduction_db: self.out_ratio.map(|r| {
                if r >= 1.0 {
                    0.0
                } else {
                    (20.0 * r.max(1e-6).log10()).min(0.0)
                }
            }),
            bus_gain: self.bus_gain,
            bus_out: self.routing,
            output_channels: self.output_channels.min(u8::MAX as usize) as u8,
            click: self.click,
            click_gain: self.click_gain,
            monitor_gain: self.monitor_gain,
            bpm: self.timeline.bpm(),
            ignored_commands: self.ignored_commands,
            refusal: self.refusal,
            spares: [self.spares[0].len() as u32, self.spares[1].len() as u32],
            buffers_taken: self.buffers_taken,
            stopped: self.stopped,
            transport: self.transport,
            click_gate: self.gate,
            instrument_delay: self.instrument_delay.unwrap_or(0).min(u64::from(u32::MAX)) as u32,
            late_events: self.late_events().min(u64::from(u32::MAX)) as u32,
        };
        self.bus_peak = [[0.0; BUS_CHANNELS]; BUS_COUNT];
        self.out_peak = [0.0; OUT_METERS];
        self.out_ratio = [1.0; OUT_METERS];
        self.status.push(status);
    }
}

/// What a meter makes of one sample: its magnitude, with anything that is not a number reported as
/// a loud over (+24 dBFS) rather than passed on - an infinity would not survive the trip to the
/// display, and a meter that falls silent on a broken signal would be lying.
#[inline(always)]
fn meter_value(v: f32) -> f32 {
    if v.is_finite() { v.abs().min(16.0) } else { 16.0 }
}

/// One track's live input at one frame of the block, already stereo and scaled: one channel fanned
/// out on a mono track, the recorded pair on a stereo one, silence when monitoring is off or the
/// input FIFO ran short.
#[inline(always)]
/// The built-in chain and the plugin inserts of one track in signal order, for a track whose
/// plugins do not all sit at the end of the chain (`super::insert`, "Where they sit").
///
/// The track's scratch blocks hold what goes into each bus's chain ([`Track::render_sources`]).
/// The Main chain runs in segments - the consecutive built-in effects with no plugin between them
/// - and the plugins of each position run over the block between two segments; the plugins at the
/// end come last. The other bus is what [`Track::render_unpanned`] makes of it: the same signal
/// when both buses hear the same sources, its own chain without plugins when they differ, silence
/// when there is one way out. All of it over blocks that exist already; nothing is allocated.
fn render_split_chain(track: &mut Track, rack: &mut InsertRack, t: usize, n: usize, spread: Spread) {
    let main = Bus::Main.index();
    let mut layout = 0x80u8;
    for k in 0..FX_SLOTS {
        if rack.track_has_inserts_at(t, InsertPosition::from_index(k)) {
            layout |= 1 << k;
        }
    }
    track.chain_mut(main).begin_segments(layout);
    let mut from = 0;
    for k in 0..=FX_SLOTS {
        let plugins_here = k < FX_SLOTS && layout & (1 << k) != 0;
        if !plugins_here && k < FX_SLOTS {
            continue;
        }
        if k > from {
            let block = &mut rack.track_scratch[t][main];
            track
                .chain_mut(main)
                .process_segment(&mut block.l[..n], &mut block.r[..n], from, k);
        }
        if plugins_here {
            rack.process_track_at(t, main, n, InsertPosition::from_index(k));
        }
        from = k;
    }
    track.chain_mut(main).end_segments();
    rack.process_track_at(t, main, n, InsertPosition::END);

    let other = Bus::Monitor.index();
    match spread {
        Spread::Split => {
            let block = &mut rack.track_scratch[t][other];
            let chain = track.chain_mut(other);
            for i in 0..n {
                let wet = chain.process(Frame::new(block.l[i], block.r[i]));
                block.l[i] = wet.l;
                block.r[i] = wet.r;
            }
        }
        Spread::Shared | Spread::Collapsed => {
            let chain = track.chain_mut(other);
            for _ in 0..n {
                chain.process(Frame::SILENT);
            }
            let [m, o] = &mut rack.track_scratch[t];
            if spread == Spread::Shared {
                o.l[..n].copy_from_slice(&m.l[..n]);
                o.r[..n].copy_from_slice(&m.r[..n]);
            } else {
                o.clear(n);
            }
        }
    }
}

fn monitor_frame(
    track: &Track,
    input: &[f32],
    frame: usize,
    in_frames: usize,
    channels: usize,
    monitor_gain: f32,
    in_index: u64,
) -> Frame {
    if !track.monitor_active() || frame >= in_frames {
        return Frame::SILENT;
    }
    // Switching monitoring fades over a few milliseconds instead of cutting the input in or out.
    let gain = monitor_gain * track.monitor_level(in_index + frame as u64);
    if gain == 0.0 {
        return Frame::SILENT;
    }
    let base = frame * channels;
    let input_of = |c: usize| match input.get(base + track.input().device_channel(c)) {
        Some(&s) => s * gain,
        None => 0.0,
    };
    match track.channels() {
        Channels::Mono => Frame::mono(input_of(0)),
        Channels::Stereo => Frame::new(input_of(0), input_of(1)),
    }
}

/// What the input stage of a staged track (see [`EngineCore::render_input_stage`]) made of input
/// frame `frame` of this call. Stereo on a stereo track; on a mono track - whose loop is mono - the
/// two sides summed, `(L + R) / 2`, so a centred signal (the lead) keeps its level exactly.
#[inline(always)]
fn staged_frame(track: &Track, rack: Option<&SourceRack>, t: usize, frame: usize) -> Frame {
    let (l, r) = rack.map_or((0.0, 0.0), |rack| rack.frame(t, frame));
    match track.channels() {
        Channels::Mono => Frame::mono(0.5 * (l + r)),
        Channels::Stereo => Frame::new(l, r),
    }
}

/// [`monitor_frame`] for a staged track: the input stage's result instead of the raw input, with
/// the same gate and the same fades.
#[inline(always)]
fn staged_monitor_frame(
    track: &Track,
    rack: Option<&SourceRack>,
    t: usize,
    frame: usize,
    in_frames: usize,
    monitor_gain: f32,
    in_index: u64,
) -> Frame {
    if !track.monitor_active() || frame >= in_frames {
        return Frame::SILENT;
    }
    let gain = monitor_gain * track.monitor_level(in_index + frame as u64);
    if gain == 0.0 {
        return Frame::SILENT;
    }
    scaled(staged_frame(track, rack, t, frame), gain)
}

/// One instrument track's source output at one frame of the block (output position `pos`), as far
/// as it is monitored; silence without a rack.
///
/// A MIDI loop is always heard in full - its instrument plays the loop too, and its Monitor switch
/// cuts the live MIDI before the instrument instead (`SourceRack::set_live_cut`). On an audio loop
/// the switch fades the instrument's output like an audio track's input; the recording takes it
/// either way (`record_sources`).
#[inline(always)]
fn instrument_frame(track: &Track, rack: Option<&SourceRack>, t: usize, frame: usize, pos: u64) -> Frame {
    match rack {
        Some(rack) if track.monitor_active() => {
            let (l, r) = rack.frame(t, frame);
            let g = track.monitor_level(pos);
            Frame::new(l * g, r * g)
        }
        _ => Frame::SILENT,
    }
}

/// Number of **frames** the maximum loop needs, plus a small margin. Also the frame count of one
/// layer buffer - layers are allocated in loop length, never in some blanket maximum. In samples a
/// buffer is this times the channel count of the track it is meant for.
///
/// Bar boundaries are rounded individually, so `bars` bars are not always the same number of
/// frames; the margin covers that without a second allocation.
pub fn loop_capacity(timeline: &Timeline, bars: u32) -> u64 {
    timeline.span_bars(0, bars) + 64
}

/// A routing that sends both buses to the same output pair - the one every measurement wants.
///
/// `calibrate` records the engine's own click through a loopback cable plugged into output 1, and
/// the click lives on the monitor bus. With the ordinary four-output default that bus would leave
/// on outputs 3/4 and the cable would hear nothing at all, so the measurement would report a
/// latency that is really an absence of signal. Measuring therefore always runs with both buses on
/// the same pair, which is also exactly the two-output case the machine is calibrated on.
pub fn measurement_routing(output_channels: usize) -> BusRouting {
    BusRouting::new(BusOutput::pair(0), BusOutput::pair(0)).clamped(output_channels)
}

/// Validate a loop configuration before any buffer is allocated.
///
/// `latency` is the **largest** compensation any track uses, because the loop has to be longer
/// than the write pointer trails the play pointer on the worst of them - see [`max_latency`].
pub fn check_loop(timeline: &Timeline, bars: u32, latency: u64) -> Result<(), String> {
    if bars == 0 {
        return Err("--bars must be at least 1.".to_string());
    }
    let len = timeline.span_bars(0, bars);
    if len <= latency {
        return Err(format!(
            "At {len} frames the loop would be shorter than the latency compensation ({latency} frames). \
             Use more bars, check the tempo or correct --latency-frames."
        ));
    }
    Ok(())
}

/// The largest compensation in a set of tracks, given the engine's default - the number
/// [`check_loop`] has to be fed.
///
/// The default is included even when every track has its own, because a track added later would
/// follow it, and because a session without any track is still checked.
pub fn max_latency(default: u64, tracks: impl IntoIterator<Item = TrackLatency>) -> u64 {
    tracks
        .into_iter()
        .map(|latency| latency.resolve(default))
        .fold(default, u64::max)
}

/// Memory one full session can occupy at most, in bytes - the number behind the layer ceiling.
///
/// `track_channels` is the sum of every track's channel count (a mono track counts 1, a stereo one
/// 2), `spare_channels` likewise for the prepared buffers. A session of mono tracks therefore
/// really does cost half of what the same session in stereo would - which is the whole reason loop
/// buffers are not stereo across the board.
pub fn max_memory_bytes(layer_frames: u64, track_channels: usize, spare_channels: usize) -> u64 {
    layer_frames * 4 * (track_channels as u64 * MAX_LAYERS as u64 + spare_channels as u64)
}

/// German summary of the layer limits, for the startup banner.
pub fn limits_line(
    layer_frames: u64,
    tracks: usize,
    track_channels: usize,
    spare_channels: usize,
) -> String {
    format!(
        "Layers:   up to {} per track, {:.1} MB per mono layer ({:.1} MB stereo), \
         at most {:.0} MB for {} tracks",
        MAX_LAYERS,
        layer_frames as f64 * 4.0 / 1_048_576.0,
        layer_frames as f64 * 8.0 / 1_048_576.0,
        max_memory_bytes(layer_frames, track_channels, spare_channels) as f64 / 1_048_576.0,
        tracks
    )
}

/// Buffer stock sizes for a set of tracks: `slots` prepared buffers of each kind that is actually
/// used, and none at all of a kind no track can ask for.
pub fn spare_slots_for(tracks: &[Channels], slots: usize) -> [usize; BUFFER_KINDS] {
    let mut needed = [0usize; BUFFER_KINDS];
    for &channels in tracks {
        needed[channels.index()] = slots;
    }
    needed
}

/// Total channel count of a set of tracks - the multiplier in [`max_memory_bytes`].
pub fn total_channels(tracks: &[Channels]) -> usize {
    tracks.iter().map(|c| c.count()).sum()
}

/// Channel count of a stock of prepared buffers, for [`max_memory_bytes`].
pub fn spare_channels(slots: [usize; BUFFER_KINDS]) -> usize {
    slots
        .iter()
        .enumerate()
        .map(|(kind, &n)| n * (kind + 1))
        .sum()
}

/// Sanity-check a state that is meant to look like a fresh start.
#[cfg(test)]
pub fn is_fresh(status: &Status) -> bool {
    status.tracks().iter().all(|t| {
        t.state == super::track::TrackState::Empty
            && t.layers == 0
            && t.loop_len == 0
            && t.filled == 0
            && t.muted_mask == 0
            && !t.playing
    })
}
