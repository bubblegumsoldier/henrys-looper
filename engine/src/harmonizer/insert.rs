//! The harmonizer as a built-in insert: a "plugin" that needs no scan and no bundle, sits in a
//! track's insert chain like any VST3 or AU, and plays its voices from a MIDI keyboard.
//!
//! ```text
//!  Eingang ─► (L+R)/2 ─► Harmonizer-Kern ─► Stimmen (≈ 20 ms spaeter) ─┐
//!     │                                                                 ├─► L/R ─► Monitor + Loop
//!     └──────────── Lead, unverzoegert, × Dry ─────────────────────────┘   (Playback: Spur-Kette)
//!  Tastatur (Geraet/Kanal) ─► SourceRack (Route der Spur) ─► Ereignisse mit Offset ─► Kern
//! ```
//!
//! # Why a plugin of format `builtin`
//!
//! Everything a plugin slot already has comes along without a line of new plumbing: the picker,
//! the slot's bypass and its MIDI address (`track.<name>.insert.<n>.bypass`), learnable
//! parameters (`…insert.<n>.param.<id>`), the place in the chain (`before:`), the rack file
//! (`plugin-rack.json`), the score's `mixer:` (`plugin: builtin:harmonizer`) and its sidecar
//! (`<score>.plugins.json`, the settings as the state chunk), copying to another track, and the
//! engine restart (deactivate, activate at the new rate, install). What a VST3 cannot have - the
//! notes of a keyboard chosen per insert - is [`PluginInstance::midi_input`].
//!
//! # The lead is not delayed
//!
//! The core delays its lead by its whole latency so lead and voices stay aligned offline. Live that
//! would put the singer 20 ms behind the loop in his own headphones. So the insert does not let the
//! core mix the lead: the core runs with `lead: false` (harmonies only) and the lead is the insert's
//! own input, undelayed, scaled by the dry gain of [`Settings::gains`] - in stereo, as it came in.
//! The voices come about 20 ms later, as from a hardware harmonizer; the insert reports **0**
//! latency, so the engine's compensation does not move the loop for it.
//!
//! The one exception is [`Tuning::CorrectLead`]: a corrected lead is re-synthesised and cannot
//! exist before the core has seen a period ahead. Then the core's (corrected, delayed) lead is the
//! output and the insert reports the core's latency, so the loop playback through it stays on the
//! click; the live voice in the headphones is then 20 ms late. The panel says so.
//!
//! # Printed: in front of the recorder
//!
//! A harmonizer in front of a looper is what a singer expects: the loop holds lead + harmonies and
//! plays them back with no key held. So by default ([`HarmonizeAt::Input`]) the insert is not run
//! in the chain but as the track's **input stage** ([`InsertProcessor::input_stage`],
//! `crate::engine::insert::InsertRack::process_input_stage`): the engine passes the raw input
//! through it before monitoring and the recording see it (`EngineCore::render_input_stage`), and
//! the chain's run skips it, so the loop's playback is not harmonized a second time. Its place in
//! the slot list does not matter then. The latency it reports (only *Correct lead*) is added to
//! the track's recording compensation instead of pulling the loop playback forward. On a mono
//! track, whose loop is mono, the stereo result is stored as `(L + R) / 2`.
//!
//! [`HarmonizeAt::Playback`] keeps it in the chain like any insert: the loop stores the dry voice
//! and its playback is harmonized by the keys held while it plays. Switching ends every voice.
//!
//! # Mono in, stereo out
//!
//! The core hears `(L + R) / 2` of whatever reaches the insert - the track's input after what sits
//! in front of it in the chain - and spreads its voices in stereo.
//!
//! # Real time
//!
//! Parameters are normalised `f32` in atomics ([`Shared`]), with a generation counter: the audio
//! side rebuilds [`Settings`] (no allocation, `Harmonizer::set_settings`) only when the counter
//! moved - one atomic load per block otherwise. The core, the mono scratch and the harmony buffers
//! are allocated in [`HarmonizerPlugin::activate`]. `process_midi` splits the block at each event;
//! nothing in it allocates, locks or calls the system (`rt_tests`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use serde::{Deserialize, Serialize};

use super::{Harmonizer, Mapping, Settings, Tuning};
use crate::engine::insert::{InsertProcessor, MAX_BLOCK};
use crate::engine::source::BlockEvent;
use crate::plugin::{Format, Kind, MidiInput, ParamInfo, PluginInfo, PluginInstance};

/// The id the rack, the score and the sidecar use.
pub const PLUGIN_ID: &str = "builtin:harmonizer";
/// Shown in the picker and on the row.
pub const NAME: &str = "Harmonizer";
/// Voices one insert is built for, and the default of `Voices`: every held key sounds. With
/// `Voices` turned down, more keys than that can be held; then the lowest and the most recently
/// pressed sound, the others are silent until one is released. The insert never chooses by
/// clashes with the lead (the core's smart voicing is off): the player chose the voicing.
pub const VOICES: usize = 8;
/// Largest glide the knob reaches, ms.
const GLIDE_MAX_MS: f32 = 300.0;
/// Range of the voice gain knob, dB.
const GAIN_MIN_DB: f32 = -30.0;
const GAIN_MAX_DB: f32 = 6.0;
/// Version of the saved state.
const STATE_VERSION: u32 = 1;

/// Parameter ids. Stable: MIDI addresses (`…param.<id>`) and learned controls name them.
pub mod param {
    pub const MIX: u32 = 0;
    pub const LEAD: u32 = 1;
    pub const VOICES: u32 = 2;
    pub const TUNING: u32 = 3;
    pub const CORRECT: u32 = 4;
    pub const EXPRESSION: u32 = 5;
    pub const GLIDE: u32 = 6;
    pub const HUMANIZE: u32 = 7;
    pub const LOW_BODY: u32 = 8;
    pub const VOICE_GAIN: u32 = 9;
    pub const VELOCITY: u32 = 10;
    pub const HARMONIZE: u32 = 11;
}
const PARAMS: usize = 12;

/// What the panel sets, in plain units. Serialised as the plugin state.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InsertSettings {
    /// 0 = lead only, 0.5 = both at full level, 1 = harmonies only.
    pub mix: f32,
    /// Whether the singer's own voice is in the output.
    pub lead: bool,
    /// Most voices sounding at once (1..=8; 8 by default, so every held key sounds).
    pub voices: u32,
    pub tuning: TuningName,
    /// [`TuningName::CorrectLead`]: share of the lead's deviation removed, 0..1.
    pub correct_strength: f32,
    /// How much of the singer's vibrato and inflection the voices copy, 0..1.
    pub expression: f32,
    pub glide_ms: f32,
    /// 0..1: 1 is round 2's detune ±3 c, drift ±2 c and up to 8 ms timing; 0 is none.
    pub humanize: f32,
    /// Fundamental restored on voices shifted down, 0..1.5.
    pub low_body: f32,
    /// Level of one voice at full velocity, dB.
    pub voice_gain_db: f32,
    /// Velocity to level: gain ∝ (v/127)^curve, 0..2 (0 ignores velocity).
    pub velocity_curve: f32,
    /// Where it works: in front of the loop (printed) or on what the track plays (live keys).
    pub harmonize: HarmonizeAt,
}

/// Where the harmonizer sits on its track - see the module comment, "Printed".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HarmonizeAt {
    /// The input stage: in front of the recorder. Monitoring hears lead + harmonies, the loop
    /// stores them, and the loop's playback does not pass through the harmonizer again.
    #[default]
    Input,
    /// In the chain like any insert: the loop stores the dry voice and its playback is harmonized
    /// by the keys held while it plays.
    Playback,
}

/// [`Tuning`] as the state file spells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TuningName {
    FollowSinger,
    A440,
    CorrectLead,
}

impl TuningName {
    fn index(self) -> u32 {
        match self {
            TuningName::FollowSinger => 0,
            TuningName::A440 => 1,
            TuningName::CorrectLead => 2,
        }
    }

    fn from_index(i: u32) -> Self {
        match i {
            0 => TuningName::FollowSinger,
            1 => TuningName::A440,
            _ => TuningName::CorrectLead,
        }
    }

    fn core(self) -> Tuning {
        match self {
            TuningName::FollowSinger => Tuning::FollowSinger,
            TuningName::A440 => Tuning::A440,
            TuningName::CorrectLead => Tuning::CorrectLead,
        }
    }

    fn label(self) -> &'static str {
        match self {
            TuningName::FollowSinger => "Follow singer",
            TuningName::A440 => "Keys (A440)",
            TuningName::CorrectLead => "Correct lead",
        }
    }
}

impl Default for InsertSettings {
    /// Round 2's "D3 full" (the core's defaults, absolute mapping), with all eight voices: every
    /// held key sounds.
    fn default() -> Self {
        let d = Settings::default();
        Self {
            mix: d.mix,
            lead: d.lead,
            voices: VOICES as u32,
            tuning: TuningName::FollowSinger,
            correct_strength: d.correct_strength,
            expression: d.expression,
            glide_ms: d.glide_ms,
            humanize: 1.0,
            low_body: d.low_body,
            voice_gain_db: 20.0 * d.voice_gain.log10(),
            velocity_curve: d.velocity_curve,
            harmonize: HarmonizeAt::Input,
        }
    }
}

impl InsertSettings {
    /// The core's settings. `lead` is the core's own lead path: off except under
    /// [`TuningName::CorrectLead`] (see the module comment).
    pub fn core(&self) -> Settings {
        let d = Settings::default();
        let h = self.humanize.clamp(0.0, 1.0);
        Settings {
            mix: self.mix,
            lead: self.lead && self.tuning == TuningName::CorrectLead,
            glide_ms: self.glide_ms,
            detune_cents: d.detune_cents * h,
            drift_cents: d.drift_cents * h,
            timing_ms: d.timing_ms * h,
            expression: self.expression,
            spread: d.spread,
            unvoiced_gain: d.unvoiced_gain,
            voice_gain: 10f32.powf(self.voice_gain_db / 20.0),
            velocity_curve: self.velocity_curve,
            mapping: Mapping::Absolute,
            tuning: self.tuning.core(),
            max_sounding: self.voices.clamp(1, VOICES as u32) as usize,
            smart_voicing: false,
            correct_strength: self.correct_strength,
            retune_ms: d.retune_ms,
            low_body: self.low_body,
        }
        .clamped()
    }

    /// Gain of the undelayed lead the insert adds itself; 0 under [`TuningName::CorrectLead`],
    /// where the core's corrected lead is the lead.
    pub fn direct_lead_gain(&self) -> f32 {
        if self.tuning == TuningName::CorrectLead {
            return 0.0;
        }
        let s = Settings {
            mix: self.mix,
            lead: self.lead,
            ..Settings::default()
        }
        .clamped();
        s.gains().0
    }

    /// Normalised value of parameter `id`.
    pub fn norm(&self, id: u32) -> f32 {
        match id {
            param::MIX => self.mix,
            param::LEAD => f32::from(u8::from(self.lead)),
            param::VOICES => (self.voices.clamp(1, VOICES as u32) - 1) as f32 / (VOICES - 1) as f32,
            param::TUNING => self.tuning.index() as f32 / 2.0,
            param::CORRECT => self.correct_strength,
            param::EXPRESSION => self.expression,
            param::GLIDE => self.glide_ms / GLIDE_MAX_MS,
            param::HUMANIZE => self.humanize,
            param::LOW_BODY => self.low_body / 1.5,
            param::VOICE_GAIN => (self.voice_gain_db - GAIN_MIN_DB) / (GAIN_MAX_DB - GAIN_MIN_DB),
            param::VELOCITY => self.velocity_curve / 2.0,
            param::HARMONIZE => f32::from(u8::from(self.harmonize == HarmonizeAt::Playback)),
            _ => 0.0,
        }
        .clamp(0.0, 1.0)
    }

    /// Set parameter `id` from a normalised value.
    pub fn set_norm(&mut self, id: u32, n: f32) {
        let n = if n.is_finite() { n.clamp(0.0, 1.0) } else { return };
        match id {
            param::MIX => self.mix = n,
            param::LEAD => self.lead = n >= 0.5,
            param::VOICES => self.voices = 1 + (n * (VOICES - 1) as f32).round() as u32,
            param::TUNING => self.tuning = TuningName::from_index((n * 2.0).round() as u32),
            param::CORRECT => self.correct_strength = n,
            param::EXPRESSION => self.expression = n,
            param::GLIDE => self.glide_ms = n * GLIDE_MAX_MS,
            param::HUMANIZE => self.humanize = n,
            param::LOW_BODY => self.low_body = n * 1.5,
            param::VOICE_GAIN => self.voice_gain_db = GAIN_MIN_DB + n * (GAIN_MAX_DB - GAIN_MIN_DB),
            param::VELOCITY => self.velocity_curve = n * 2.0,
            param::HARMONIZE => {
                self.harmonize = if n >= 0.5 { HarmonizeAt::Playback } else { HarmonizeAt::Input };
            }
            _ => {}
        }
    }

    /// Every value into range (a hand-edited state).
    fn clamped(mut self) -> Self {
        for id in 0..PARAMS as u32 {
            let n = self.norm(id);
            self.set_norm(id, n);
        }
        self
    }

    /// From all normalised values.
    fn from_norms(norms: &[f32; PARAMS]) -> Self {
        let mut s = Self::default();
        for (id, &n) in norms.iter().enumerate() {
            s.set_norm(id as u32, n);
        }
        s
    }

    /// The display of parameter `id` at normalised `n`.
    pub fn text(id: u32, n: f32) -> String {
        let mut s = Self::default();
        s.set_norm(id, n);
        match id {
            param::MIX => format!("{:.0} %", s.mix * 100.0),
            param::LEAD => if s.lead { "On" } else { "Off" }.to_string(),
            param::VOICES => s.voices.to_string(),
            param::TUNING => s.tuning.label().to_string(),
            param::CORRECT => format!("{:.0} %", s.correct_strength * 100.0),
            param::EXPRESSION => format!("{:.0} %", s.expression * 100.0),
            param::GLIDE => format!("{:.0} ms", s.glide_ms),
            param::HUMANIZE => format!("{:.0} %", s.humanize * 100.0),
            param::LOW_BODY => format!("{:.0} %", s.low_body * 100.0),
            param::VOICE_GAIN => format!("{:+.1} dB", s.voice_gain_db),
            param::VELOCITY => format!("{:.2}", s.velocity_curve),
            param::HARMONIZE => match s.harmonize {
                HarmonizeAt::Input => "Input (recorded)",
                HarmonizeAt::Playback => "Playback (live keys)",
            }
            .to_string(),
            _ => String::new(),
        }
    }
}

/// The parameter list, in panel order.
fn param_infos() -> Vec<ParamInfo> {
    let d = InsertSettings::default();
    let p = |id: u32, name: &str, unit: &str, steps: u32| ParamInfo {
        id,
        name: name.to_string(),
        unit: unit.to_string(),
        default: f64::from(d.norm(id)),
        steps,
        automatable: true,
        read_only: false,
        is_bypass: false,
    };
    vec![
        p(param::MIX, "Mix", "%", 0),
        p(param::LEAD, "Lead", "", 1),
        p(param::VOICES, "Voices", "", (VOICES - 1) as u32),
        p(param::TUNING, "Tuning", "", 2),
        p(param::CORRECT, "Correct strength", "%", 0),
        p(param::EXPRESSION, "Expression", "%", 0),
        p(param::GLIDE, "Glide", "ms", 0),
        p(param::HUMANIZE, "Humanize", "%", 0),
        p(param::LOW_BODY, "Low body", "%", 0),
        p(param::VOICE_GAIN, "Voice gain", "dB", 0),
        p(param::VELOCITY, "Velocity curve", "", 0),
        p(param::HARMONIZE, "Harmonize", "", 1),
    ]
}

/// The catalogue entry.
pub fn info() -> PluginInfo {
    PluginInfo {
        id: PLUGIN_ID.to_string(),
        format: Format::Builtin,
        name: NAME.to_string(),
        vendor: "Henrys Looper".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        category: "Fx|Pitch Shift|Harmonizer".to_string(),
        kind: Kind::Effect,
        path: None,
    }
}

/// What the control side and the audio side share: the normalised parameters, a generation
/// counter, and the channels the insert takes notes from. Atomics only.
pub struct Shared {
    values: [AtomicU32; PARAMS],
    generation: AtomicU32,
    /// Bit `c`: notes on 0-based channel `c` play the voices.
    channels: AtomicU32,
}

impl Shared {
    fn new(s: &InsertSettings) -> Arc<Self> {
        let shared = Arc::new(Self {
            values: std::array::from_fn(|_| AtomicU32::new(0)),
            generation: AtomicU32::new(1),
            channels: AtomicU32::new(0xFFFF),
        });
        shared.store(s);
        shared
    }

    fn store(&self, s: &InsertSettings) {
        for (id, v) in self.values.iter().enumerate() {
            v.store(s.norm(id as u32).to_bits(), Ordering::Relaxed);
        }
        self.generation.fetch_add(1, Ordering::Release);
    }

    fn norms(&self) -> [f32; PARAMS] {
        std::array::from_fn(|i| f32::from_bits(self.values[i].load(Ordering::Relaxed)))
    }

    fn settings(&self) -> InsertSettings {
        InsertSettings::from_norms(&self.norms())
    }

    /// Whether it works in front of the recorder ([`HarmonizeAt::Input`]). One atomic load.
    #[inline]
    fn input_stage(&self) -> bool {
        f32::from_bits(self.values[param::HARMONIZE as usize].load(Ordering::Relaxed)) < 0.5
    }
}

/// The saved state: the settings and the keyboard.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
struct State {
    version: u32,
    #[serde(default)]
    settings: InsertSettings,
    #[serde(default)]
    midi: MidiInput,
}

// ---------------------------------------------------------------------------------------------
// The audio side
// ---------------------------------------------------------------------------------------------

/// What runs on the audio thread.
pub struct HarmonizerProcessor {
    core: Harmonizer,
    shared: Arc<Shared>,
    generation: u32,
    direct: f32,
    mono: Vec<f32>,
    hl: Vec<f32>,
    hr: Vec<f32>,
    /// Channels whose sustain pedal is down; notes whose key went up under it.
    pedal: u16,
    sustained: [u64; 2],
    /// The place it last ran at: a switch between input and playback ends every voice.
    ran_at_input: bool,
}

impl HarmonizerProcessor {
    pub fn new(sample_rate: u32, shared: Arc<Shared>) -> Self {
        let mut p = Self {
            core: Harmonizer::new(sample_rate, VOICES),
            shared,
            generation: 0,
            direct: 1.0,
            mono: crate::rt::resident_zeros(MAX_BLOCK),
            hl: crate::rt::resident_zeros(MAX_BLOCK),
            hr: crate::rt::resident_zeros(MAX_BLOCK),
            pedal: 0,
            sustained: [0; 2],
            ran_at_input: true,
        };
        p.ran_at_input = p.shared.input_stage();
        p.follow_settings();
        p
    }

    /// The core, for tests: what it holds.
    #[cfg(test)]
    pub fn core(&self) -> &Harmonizer {
        &self.core
    }

    #[inline]
    fn follow_settings(&mut self) {
        let generation = self.shared.generation.load(Ordering::Acquire);
        if generation == self.generation {
            return;
        }
        self.generation = generation;
        let s = self.shared.settings();
        self.core.set_settings(s.core());
        self.direct = s.direct_lead_gain();
    }

    fn sustained(&self, note: u8) -> bool {
        self.sustained[usize::from(note / 64)] & (1u64 << (note % 64)) != 0
    }

    fn set_sustained(&mut self, note: u8, on: bool) {
        let bit = 1u64 << (note % 64);
        let word = &mut self.sustained[usize::from(note / 64)];
        if on {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }

    fn event(&mut self, msg: [u8; 3]) {
        let c = msg[0] & 0x0F;
        if self.shared.channels.load(Ordering::Relaxed) & (1 << c) == 0 {
            return;
        }
        let (note, value) = (msg[1] & 0x7F, msg[2] & 0x7F);
        match msg[0] & 0xF0 {
            0x90 if value > 0 => {
                self.set_sustained(note, false);
                self.core.note_on(note, value);
            }
            0x80 | 0x90 => {
                if self.pedal != 0 {
                    self.set_sustained(note, true);
                } else {
                    self.core.note_off(note);
                }
            }
            0xB0 if note == 64 => {
                if value >= 64 {
                    self.pedal |= 1 << c;
                } else {
                    self.pedal &= !(1 << c);
                    if self.pedal == 0 {
                        for n in 0..128u8 {
                            if self.sustained(n) {
                                self.core.note_off(n);
                            }
                        }
                        self.sustained = [0; 2];
                    }
                }
            }
            0xB0 if note == 123 || note == 120 => self.release(),
            _ => {}
        }
    }

    /// Frames `a..b` of the block through the core.
    #[inline]
    fn run(&mut self, a: usize, b: usize) {
        if b > a {
            self.core
                .process(&self.mono[a..b], &mut self.hl[a..b], &mut self.hr[a..b]);
        }
    }
}

impl InsertProcessor for HarmonizerProcessor {
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.process_midi(left, right, &[]);
    }

    fn process_midi(&mut self, left: &mut [f32], right: &mut [f32], events: &[BlockEvent]) {
        let at_input = self.shared.input_stage();
        if at_input != self.ran_at_input {
            // Another signal from now on (the voice instead of the loop, or back): what sounded
            // belongs to the old one.
            self.ran_at_input = at_input;
            self.release();
        }
        self.follow_settings();
        let n = left.len().min(right.len()).min(MAX_BLOCK);
        for i in 0..n {
            self.mono[i] = 0.5 * (left[i] + right[i]);
        }
        let mut at = 0;
        for e in events {
            let off = (e.offset as usize).min(n);
            if off > at {
                self.run(at, off);
                at = off;
            }
            self.event(e.msg);
        }
        self.run(at, n);
        let direct = self.direct;
        for i in 0..n {
            left[i] = direct * left[i] + self.hl[i];
            right[i] = direct * right[i] + self.hr[i];
        }
    }

    fn release(&mut self) {
        self.core.all_notes_off();
        self.pedal = 0;
        self.sustained = [0; 2];
    }

    fn input_stage(&self) -> bool {
        self.shared.input_stage()
    }
}

// ---------------------------------------------------------------------------------------------
// The control side
// ---------------------------------------------------------------------------------------------

/// The control side: parameters, state, keyboard. Lives where every plugin instance lives.
pub struct HarmonizerPlugin {
    info: PluginInfo,
    shared: Arc<Shared>,
    midi: MidiInput,
    /// Rate of the last activation (the latency under `CorrectLead` is counted in it).
    sample_rate: u32,
}

impl Default for HarmonizerPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl HarmonizerPlugin {
    pub fn new() -> Self {
        Self {
            info: info(),
            shared: Shared::new(&InsertSettings::default()),
            midi: MidiInput::default(),
            sample_rate: 48_000,
        }
    }

    pub fn settings(&self) -> InsertSettings {
        self.shared.settings()
    }

    pub fn set_settings(&mut self, s: InsertSettings) {
        self.shared.store(&s.clamped());
    }

    /// The processor for `sample_rate` - what [`PluginInstance::activate`] hands out.
    pub fn processor(&mut self, sample_rate: u32) -> HarmonizerProcessor {
        self.sample_rate = sample_rate.max(1);
        HarmonizerProcessor::new(self.sample_rate, Arc::clone(&self.shared))
    }

    fn store_channels(&self) {
        let mask = match self.midi.channel {
            Some(c @ 1..=16) => 1u32 << (c - 1),
            _ => 0xFFFF,
        };
        self.shared.channels.store(mask, Ordering::Relaxed);
    }
}

impl PluginInstance for HarmonizerPlugin {
    fn info(&self) -> &PluginInfo {
        &self.info
    }

    fn params(&self) -> Vec<ParamInfo> {
        param_infos()
    }

    fn param(&self, id: u32) -> f64 {
        self.shared
            .values
            .get(id as usize)
            .map_or(0.0, |v| f64::from(f32::from_bits(v.load(Ordering::Relaxed))))
    }

    fn param_text(&self, id: u32, value: f64) -> String {
        InsertSettings::text(id, value as f32)
    }

    fn set_param(&mut self, id: u32, value: f64) {
        let mut s = self.settings();
        s.set_norm(id, value as f32);
        // Stored as the value the setting really took: a stepped parameter snaps.
        self.shared.store(&s);
    }

    fn latency(&self) -> u32 {
        if self.settings().tuning == TuningName::CorrectLead {
            (super::LATENCY_MS * 0.001 * self.sample_rate as f32).round() as u32
        } else {
            0
        }
    }

    fn save_state(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&State {
            version: STATE_VERSION,
            settings: self.settings(),
            midi: self.midi.clone(),
        })
        .map_err(|e| e.to_string())
    }

    fn load_state(&mut self, data: &[u8]) -> Result<(), String> {
        let state: State = serde_json::from_slice(data)
            .map_err(|e| format!("not a harmonizer state: {e}"))?;
        self.set_settings(state.settings);
        self.midi = state.midi;
        self.store_channels();
        Ok(())
    }

    fn activate(
        &mut self,
        sample_rate: f64,
        max_block: usize,
    ) -> Result<Box<dyn InsertProcessor>, String> {
        if max_block > MAX_BLOCK {
            return Err(format!("blocks of {max_block} frames are more than {MAX_BLOCK}"));
        }
        Ok(Box::new(self.processor(sample_rate.round() as u32)))
    }

    fn deactivate(&mut self) {}

    fn has_editor(&self) -> bool {
        false
    }

    fn open_editor(&mut self, _title: &str, _key: &str) -> Result<(), String> {
        Err("The harmonizer has no window of its own; its settings are in the device row.".into())
    }

    fn close_editor(&mut self) {}

    fn editor_open(&self) -> bool {
        false
    }

    fn take_changed(&mut self) -> Vec<u32> {
        Vec::new()
    }

    fn midi_input(&self) -> Option<MidiInput> {
        Some(self.midi.clone())
    }

    fn set_midi_input(&mut self, input: MidiInput) -> Result<(), String> {
        if let Some(c) = input.channel
            && !(1..=16).contains(&c)
        {
            return Err(format!("MIDI channel {c} does not exist - 1 to 16."));
        }
        self.midi = input;
        self.store_channels();
        Ok(())
    }
}

#[cfg(test)]
#[path = "insert_tests.rs"]
mod tests;
