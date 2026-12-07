//! MIDI-controlled vocal harmonizer: one sung voice, copied to the pitch of every held key.
//!
//! The singer's words, timing and timbre stay; only the pitch of each copy is set by a MIDI note
//! (absolute pitch, not an interval). Up to [`MAX_VOICES`] copies at once.
//!
//! # The method: TD-PSOLA with waveform-similarity pitch marks
//!
//! A voiced sound is a train of glottal pulses, each exciting the vocal tract; the tract's
//! impulse response - the formants - is what makes a vowel an "a" and a voice *this* voice.
//! Pitch-synchronous overlap-add (PSOLA) cuts the input into two-period grains centred on the
//! pulses (analysis marks) and lays them down again at the *target* period (synthesis marks).
//! Every grain still holds one pulse with its whole vocal-tract response, so the formants stay
//! where they are and only the pulse rate - the pitch - changes. No chipmunk up, no giant down.
//!
//! Why PSOLA and not a phase vocoder or LPC/cepstral resynthesis:
//!
//! * **Latency**: a grain needs one period ahead of its centre, so the whole algorithm needs about
//!   two periods of the lowest voice plus the detector's margin. A phase vocoder with formant
//!   correction needs a 2048-4096 point FFT (43-85 ms) to resolve the harmonics of a male voice.
//! * **Formants for free**: no envelope estimation that could be wrong, no "phasiness". The
//!   price is that the method assumes one periodic source - which a solo voice is.
//! * **Cost**: a grain is a windowed copy. Per voice that is about two multiply-adds per output
//!   sample; the pitch detector and the marker are shared by all voices.
//!
//! Analysis marks are placed by waveform similarity (each mark one detected period after the
//! previous, refined by normalised cross-correlation ±¼ period), not by peak picking, so
//! consecutive grains are cut at the same point of the cycle even when the waveform has two
//! similar peaks. The output pitch is set by the synthesis spacing alone (`sample_rate / target`),
//! so it is exact whatever the detector says; the detector only decides where to cut.
//!
//! # Unvoiced sounds
//!
//! Where the detector finds no period (s, t, f, breath, silence), a voice copies the input at the
//! original time with plain 50 %-overlapping Hann grains - an exact reconstruction - scaled by
//! [`Settings::unvoiced_gain`]. Consonants therefore stay consonants, are not pitch-shifted into
//! garbage and are not dropped; turned down in the harmonies because several identical "s"
//! sounds on top of the lead only make it hiss.
//!
//! # Latency
//!
//! Fixed: [`Harmonizer::latency_frames`] = 20 ms (960 frames at 48 kHz). The lead in the output is
//! delayed by exactly that, the harmonies by that plus their small humanisation offsets. Grains
//! are cut at most ±[`MAX_GRAIN_MS`] around a mark, so voices below 120 Hz get a slightly
//! shortened window instead of more latency.
//!
//! # Real time
//!
//! Everything is allocated in [`Harmonizer::new`]. `process`, `note_on`, `note_off`, `set_notes`
//! and `set_settings` do not allocate, lock or call the system; every loop is bounded by
//! constants of the sample rate (`rt_tests`-style test in `tests.rs`).

pub mod analysis;
pub mod chroma;
pub mod cli;
pub mod insert;
pub mod smf;
pub mod synth;
pub mod theory;
pub mod wav;
pub mod yin;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod click_tests;

use crate::engine::fx::biquad::{Biquad, Coeffs, flush};
use yin::Detector;

/// Most voices one harmonizer can be built for.
pub const MAX_VOICES: usize = 16;
/// The fixed latency.
pub const LATENCY_MS: f32 = 20.0;
/// Largest grain half-width. Two periods of a 120 Hz voice.
pub const MAX_GRAIN_MS: f32 = 8.4;
/// Half-width (and hop) of the grains in unvoiced parts.
const UNVOICED_GRAIN_MS: f32 = 5.0;
/// Longest humanisation delay a voice can get.
pub const MAX_TIMING_MS: f32 = 30.0;
/// Time constant of the "slow" pitch the singer's expression is measured against.
const SLOW_PITCH_S: f32 = 0.15;
/// The singer's deviation from the slow pitch is copied at most this far (cents).
const MAX_EXPRESSION_CENTS: f32 = 120.0;
/// Below this normalised correlation a new mark is not on the same waveform any more: the
/// voiced segment ends there, even before the (lagging) detector says so.
const MARK_MIN_CORR: f32 = 0.45;
const MARK_HISTORY: usize = 512;
/// Index of the lead's own PSOLA voice (used only under [`Tuning::CorrectLead`]).
const LEAD: usize = usize::MAX;
/// Low-body restoration (see `body_coeffs`).
const BODY_DB_PER_OCTAVE: f64 = 8.6;
const BODY_MAX_DB: f64 = 15.0;
const BODY_Q: f64 = 1.2;
/// Time constant with which the body filter's parameters follow their per-grain target.
const BODY_SMOOTH_MS: f32 = 4.0;
/// The body filter's "no boost" parameters at 100 Hz (any `g` with `m1 = 0` is the identity).
const BODY_IDLE: [f32; 3] = [0.006_545, 1.0 / BODY_Q as f32, 0.0];
/// Cost of sounding one voice less than `max_sounding` (see `rank_voices`, smart voicing only).
const MISSING_VOICE_COST: f32 = 5.0;
/// Softest level a held key gives, against full velocity: -12 dB. With the default square-root
/// curve only velocities below 8 reach it; with a steep curve it keeps a softly played key
/// audible (curve 2 would otherwise put velocity 10 at -44 dB).
pub const MIN_VELOCITY_LEVEL: f32 = 0.25;
/// Analyses (2.7 ms each) a sung note must hold before the note mapping uses it: ~30 ms.
const LEAD_CONFIRM: u32 = 11;
const HANN_TABLE: usize = 1024;

/// Everything a hand can set. All values are clamped by [`Settings::clamped`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Dry/wet, 0 = only the lead, 1 = only the harmonies, 0.5 = both at full level.
    pub mix: f32,
    /// Whether the lead (the original voice, delayed by the latency) is in the output at all.
    pub lead: bool,
    /// Portamento between notes of one voice, ms (time to ~95 % of the interval).
    pub glide_ms: f32,
    /// Static detune spread across the voices, ± cents.
    pub detune_cents: f32,
    /// Slow random pitch wander per voice, ± cents.
    pub drift_cents: f32,
    /// Largest extra delay of a voice against the lead, ms (each voice gets its own share).
    pub timing_ms: f32,
    /// How much of the singer's own vibrato and inflection (deviation from his ~150 ms average
    /// pitch) the voices copy, 0..1. 1 by default: together with [`Tuning::FollowSinger`] the
    /// voices then mirror every cent of the lead's movement around his note, which is what keeps
    /// the intervals clean (measured on Sketch 124, held lead notes: median mistuning 4 c with 1,
    /// 13.5 c with 0, 18.6 c on A440).
    pub expression: f32,
    /// Stereo width of the voices, 0 = all centre, 1 = hard left/right for the outermost.
    pub spread: f32,
    /// Level of the consonants and breath in the harmony voices, 0..1.
    pub unvoiced_gain: f32,
    /// Level of one harmony voice at velocity 127.
    pub voice_gain: f32,
    /// Velocity to gain: gain = voice_gain * max((v/127)^curve, [`MIN_VELOCITY_LEVEL`]). 0.5
    /// (square root) by default: keys played softly for a pad still give a voice that is clearly
    /// there (velocity 25: -7 dB, velocity 10: -11 dB against full velocity); 0 ignores velocity.
    pub velocity_curve: f32,
    /// How a played note becomes the pitch a voice sings.
    pub mapping: Mapping,
    /// What the voices are tuned to.
    pub tuning: Tuning,
    /// Most voices sounding at once; further held notes are silent until one is released. Which
    /// ones sound: see [`Settings::smart_voicing`].
    pub max_sounding: usize,
    /// Off (the default, and always for a player at a keyboard): every held key sounds, up to
    /// `max_sounding`; with more keys than that, the lowest and the most recently pressed ones -
    /// whatever the lead sings, clashes and doubles of the melody included, as a player who
    /// chose them wants. On (and always under [`Mapping::NearLead`]): which ones sound is chosen
    /// to avoid seconds against each other and the lead (see `rank_voices`) - for voicings the
    /// harmonizer invents itself (the offline `--auto`, `--chords`, `--accompaniment`).
    pub smart_voicing: bool,
    /// [`Tuning::CorrectLead`]: share of the lead's deviation from its semitone that is removed,
    /// 0..1, and how fast the correction follows (time constant, ms).
    pub correct_strength: f32,
    pub retune_ms: f32,
    /// Restore the fundamental of voices shifted down, 0..1.5 (1 = the measured loss). PSOLA
    /// grains are two source periods long, so a voice shifted down by an octave loses ~9 dB at
    /// its new fundamental against the same vowel sung there; a peaking filter on the voice's
    /// fundamental puts it back (see `body_coeffs`).
    pub low_body: f32,
}

/// The tuning reference of the voices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tuning {
    /// Follow the singer: every voice is shifted by the lead's own deviation from its nearest
    /// semitone (averaged over ~150 ms, so per note, not per vibrato cycle; ±50 cents). Intervals
    /// against the lead are then exact even when the singer is 30 cents off - an unaccompanied
    /// singer is never on A440, and equal-tempered voices against him beat audibly.
    FollowSinger,
    /// Equal temperament at A = 440 Hz, whatever the singer does (for singing to a keyboard).
    A440,
    /// Pitch-correct the lead itself towards its nearest semitone (A440 grid) by
    /// [`Settings::correct_strength`] with [`Settings::retune_ms`], and tune the voices to the
    /// corrected lead, so lead and harmonies agree exactly. Gentle by default: 60 % of the
    /// deviation, retuned over 80 ms, so vibrato and slides survive (not the hard-tune effect).
    CorrectLead,
}

/// How MIDI notes map to voice pitches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    /// Exactly the played note.
    Absolute,
    /// The played pitch class, in the octave nearest the lead (slightly preferring above), chosen
    /// once when the note starts and kept for as long as it is held - a pedal tone stays one
    /// steady voice while the melody moves. Notes that land on a pitch another voice already
    /// sings are silent doubles. Without a detected lead yet, the played note.
    NearLead,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mix: 0.5,
            lead: true,
            glide_ms: 45.0,
            detune_cents: 3.0,
            drift_cents: 2.0,
            timing_ms: 8.0,
            expression: 1.0,
            spread: 0.7,
            unvoiced_gain: 0.35,
            voice_gain: 0.6,
            velocity_curve: 0.5,
            mapping: Mapping::Absolute,
            tuning: Tuning::FollowSinger,
            max_sounding: 8,
            smart_voicing: false,
            correct_strength: 0.6,
            retune_ms: 80.0,
            low_body: 1.0,
        }
    }
}

impl Settings {
    pub fn clamped(self) -> Self {
        let f = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        let d = Settings::default();
        Self {
            mix: f(self.mix, 0.0, 1.0, d.mix),
            lead: self.lead,
            glide_ms: f(self.glide_ms, 0.0, 2000.0, d.glide_ms),
            detune_cents: f(self.detune_cents, 0.0, 50.0, d.detune_cents),
            drift_cents: f(self.drift_cents, 0.0, 50.0, d.drift_cents),
            timing_ms: f(self.timing_ms, 0.0, MAX_TIMING_MS, d.timing_ms),
            expression: f(self.expression, 0.0, 1.0, d.expression),
            spread: f(self.spread, 0.0, 1.0, d.spread),
            unvoiced_gain: f(self.unvoiced_gain, 0.0, 1.0, d.unvoiced_gain),
            voice_gain: f(self.voice_gain, 0.0, 2.0, d.voice_gain),
            velocity_curve: f(self.velocity_curve, 0.0, 4.0, d.velocity_curve),
            mapping: self.mapping,
            tuning: self.tuning,
            max_sounding: self.max_sounding.clamp(1, MAX_VOICES),
            smart_voicing: self.smart_voicing,
            correct_strength: f(self.correct_strength, 0.0, 1.0, d.correct_strength),
            retune_ms: f(self.retune_ms, 0.0, 2000.0, d.retune_ms),
            low_body: f(self.low_body, 0.0, 1.5, d.low_body),
        }
    }

    /// Level of the lead and of the harmonies, from `mix` and `lead`.
    pub fn gains(&self) -> (f32, f32) {
        let dry = if self.lead { (2.0 * (1.0 - self.mix)).min(1.0) } else { 0.0 };
        (dry, (2.0 * self.mix).min(1.0))
    }
}

/// Level of a voice played at `velocity` (see [`Settings::velocity_curve`]).
pub fn velocity_gain(s: &Settings, velocity: u8) -> f32 {
    let v = (velocity.min(127) as f32 / 127.0).powf(s.velocity_curve);
    s.voice_gain * v.max(MIN_VELOCITY_LEVEL)
}

/// Hz of a MIDI note (A4 = 69 = 440 Hz).
pub fn note_hz(note: f32) -> f32 {
    440.0 * 2f32.powf((note - 69.0) / 12.0)
}

/// MIDI note (fractional) of a frequency.
pub fn hz_note(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

#[derive(Clone, Copy, Debug, Default)]
struct Mark {
    pos: u64,
    period: f32,
    /// log2 Hz of the detected pitch and of its slow average.
    lf: f32,
    lf_slow: f32,
    /// The lead's nominal note (semitone, hysteresis) and its intonation against it, cents.
    nominal: f32,
    intonation: f32,
    seg: u32,
}

/// One analysis lookup result.
#[derive(Clone, Copy)]
enum Grain {
    Voiced { pos: u64, period: f32, resid: f32, intonation: f32, deviation: f32 },
    Unvoiced,
}

/// Per-slot humanisation patterns: detune (× detune_cents), delay (× timing_ms), pan (× spread).
const DETUNE: [f32; MAX_VOICES] = [
    0.9, -0.8, 0.45, -0.35, 1.0, -1.0, 0.2, -0.6, 0.7, -0.15, 0.55, -0.9, 0.3, -0.45, 0.8, -0.25,
];
const DELAY: [f32; MAX_VOICES] = [
    0.35, 0.8, 0.55, 1.0, 0.15, 0.65, 0.45, 0.9, 0.25, 0.7, 0.5, 0.95, 0.1, 0.6, 0.4, 0.85,
];
const PAN: [f32; MAX_VOICES] = [
    -0.55, 0.55, -0.2, 0.2, -1.0, 1.0, -0.8, 0.8, -0.35, 0.35, -0.65, 0.65, -0.1, 0.1, -0.9, 0.9,
];

/// Peaking filter on a voice's fundamental `f` for a downward shift by `ratio` (source f0 /
/// target f0, i.e. synthesis period / source period). Measured on a synthetic vowel (D4 shifted to
/// G3, B2, E2 against the vowel sung natively there) the fundamental is short by about 8.6 dB per
/// octave of downward shift; the boost is that, up to 15 dB, times `amount`.
///
/// Returned as the parameters `[g, k, m1]` of a trapezoidal state-variable bell (A. Simper,
/// "SvfLinearTrapOptimised2"; the same response as the RBJ peaking filter): `g = tan(pi f / sr)`,
/// `k = 1 / (Q A)`, `y = x + m1 * band`, `m1 = k (A^2 - 1)`. No boost is `m1 = 0`, exactly the
/// input whatever the state. The parameters glide per sample (`BODY_SMOOTH_MS`), so a new target
/// per grain - a glide, a retarget, a steal, the boost switching off when the key passes the
/// sung note - never steps the output. (Round 2's direct-form biquad switched to a bare identity
/// below 0.1 dB and dumped its state into one sample: the clicks at key changes.)
fn body_coeffs(f: f64, ratio: f64, amount: f32, sr: f64) -> [f32; 3] {
    let gain_db = (BODY_DB_PER_OCTAVE * ratio.max(1.0).log2()).min(BODY_MAX_DB) * amount as f64;
    let a = 10f64.powf(gain_db.max(0.0) / 40.0);
    let g = (std::f64::consts::PI * f.min(0.45 * sr) / sr).tan();
    let k = 1.0 / (BODY_Q * a);
    [g as f32, k as f32, (k * (a * a - 1.0)) as f32]
}

/// One sample of the body bell with parameters `p` = `[g, k, m1]` and state `ic`.
#[inline]
fn body_tick(x: f32, p: [f32; 3], ic: &mut [f32; 2]) -> f32 {
    let [g, k, m1] = p;
    let a1 = 1.0 / (1.0 + g * (g + k));
    let a2 = g * a1;
    let a3 = g * a2;
    let v3 = x - ic[1];
    let v1 = a1 * ic[0] + a2 * v3;
    let v2 = ic[1] + a2 * ic[0] + a3 * v3;
    ic[0] = flush(2.0 * v1 - ic[0]);
    ic[1] = flush(2.0 * v2 - ic[1]);
    x + m1 * v1
}

/// Constant-power pan by register: voices below D3 stay in the centre (a mono low end), higher
/// ones open up to the slot's side, fully from about E4.
fn pan_of(slot: usize, pitch: u8, spread: f32) -> (f32, f32) {
    let width = ((pitch as f32 - 50.0) / 14.0).clamp(0.0, 1.0);
    let p = (PAN[slot] * spread * width).clamp(-1.0, 1.0);
    let angle = (p + 1.0) * std::f32::consts::FRAC_PI_4;
    (angle.cos(), angle.sin())
}

struct Voice {
    slot: usize,
    note: u8,
    /// The pitch it sings (differs from `note` under [`Mapping::NearLead`]).
    pitch: u8,
    muted: bool,
    velocity: u8,
    on: bool,
    gain: f32,
    env: f32,
    /// log2 Hz now and where the glide goes.
    lf_cur: f64,
    lf_tgt: f64,
    next_synth: f64,
    acc: Vec<f32>,
    /// Target of the grain centred at an index (Hz; -1 = unvoiced grain), for measuring.
    tgt: Vec<f32>,
    cur_target: f32,
    delay: f64,
    detune: f32,
    drift_phase: [f32; 2],
    drift_rate: [f32; 2],
    /// Current tuning offset (cents) and whether it has to be taken over without smoothing.
    tune: f32,
    tune_fresh: bool,
    pan: (f32, f32),
    /// Low-body bell on the voice's fundamental (see `body_coeffs`): the target set per grain,
    /// the parameters in use (gliding to it per sample), and the state.
    body_tgt: [f32; 3],
    body: [f32; 3],
    body_z: [f32; 2],
    /// Order of the last note-on, for stealing.
    age: u64,
    /// Sample count when the current note started (pedal tones are preferred when ranking).
    started: u64,
}

impl Voice {
    fn active(&self) -> bool {
        self.on || self.env > 1.0e-5
    }
}

/// What [`Harmonizer::process_tapped`] reports per frame, for measuring and offline rendering.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    /// Mono output of each voice after its envelope, before pan and the wet level.
    pub voice: [f32; MAX_VOICES],
    /// The pitch each voice is producing (Hz), 0 when silent, -1 in unvoiced passages.
    pub target_hz: [f32; MAX_VOICES],
    /// Pitch each sounding voice sings (255 = none).
    pub note: [u8; MAX_VOICES],
    /// Cents the lead is currently pulled by [`Tuning::CorrectLead`] (0 otherwise).
    pub lead_correction: f32,
    /// The lead signal as it goes into the output, before the dry level (the delayed input, or
    /// the corrected lead under [`Tuning::CorrectLead`]).
    pub lead: f32,
}

pub struct Harmonizer {
    sr: u32,
    s: Settings,
    dry: f32,
    wet: f32,
    latency: usize,
    h_max: usize,
    h_u: usize,
    ring: Vec<f32>,
    ana: Vec<f32>,
    mask: usize,
    hp: Biquad,
    /// Samples written so far (the newest has index n - 1).
    n: u64,
    det: Detector,
    marks: Vec<Mark>,
    mark_count: u64,
    seg: u32,
    seg_open: bool,
    voices: Vec<Voice>,
    /// The lead re-synthesised with its pitch corrected ([`Tuning::CorrectLead`]).
    lead_voice: Voice,
    /// Cents currently taken off the lead by the correction.
    lead_correction: f32,
    hann: Vec<f32>,
    order: u64,
    /// Last note the detector heard (rounded) for [`LEAD_CONFIRM`] analyses in a row, kept
    /// through unvoiced parts. What [`Mapping::NearLead`] folds against.
    lead_note: Option<u8>,
    lead_candidate: (u8, u32),
    glide_coeff_tau: f64,
    slow_tau: f32,
}

impl Harmonizer {
    pub fn new(sample_rate: u32, max_voices: usize) -> Self {
        let sr = sample_rate.max(8_000);
        let ms = |m: f32| (m * 0.001 * sr as f32).round() as usize;
        let latency = ms(LATENCY_MS);
        let h_max = ms(MAX_GRAIN_MS);
        let max_period = (sr as f32 / yin::MIN_HZ).ceil() as usize;
        let need = latency + ms(MAX_TIMING_MS) + 4 * h_max + 3 * max_period + 1024;
        let len = need.next_power_of_two();
        let acc_len = (4 * h_max + 64).next_power_of_two();
        let make = |slot: usize| Voice {
                slot,
                note: 255,
                pitch: 255,
                muted: false,
                velocity: 0,
                on: false,
                gain: 0.0,
                env: 0.0,
                lf_cur: 8.0,
                lf_tgt: 8.0,
                next_synth: 0.0,
                acc: vec![0.0; acc_len],
                tgt: vec![0.0; acc_len],
                cur_target: 0.0,
                delay: 0.0,
                detune: 0.0,
                drift_phase: [slot as f32 * 0.37, slot as f32 * 0.71 + 0.2],
                drift_rate: [0.17 + 0.031 * slot as f32, 0.29 + 0.023 * slot as f32],
                tune: 0.0,
                tune_fresh: true,
                pan: (std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2),
                body_tgt: BODY_IDLE,
                body: BODY_IDLE,
                body_z: [0.0; 2],
                age: 0,
                started: 0,
            };
        let voices: Vec<Voice> = (0..max_voices.clamp(1, MAX_VOICES)).map(make).collect();
        let mut lead_voice = make(0);
        lead_voice.on = true;
        lead_voice.gain = 1.0;
        lead_voice.env = 1.0;
        let hann = (0..=HANN_TABLE)
            .map(|i| 0.5 * (1.0 + (std::f32::consts::PI * i as f32 / HANN_TABLE as f32).cos()))
            .collect();
        let mut h = Self {
            sr,
            s: Settings::default(),
            dry: 1.0,
            wet: 1.0,
            latency,
            h_max,
            h_u: ms(UNVOICED_GRAIN_MS).min(h_max),
            ring: vec![0.0; len],
            ana: vec![0.0; len],
            mask: len - 1,
            hp: Biquad::new(Coeffs::high_pass(sr, 60.0, std::f32::consts::FRAC_1_SQRT_2)),
            n: 0,
            det: Detector::new(sr),
            marks: vec![Mark::default(); MARK_HISTORY],
            mark_count: 0,
            seg: 0,
            seg_open: false,
            voices,
            lead_voice,
            lead_correction: 0.0,
            hann,
            order: 0,
            lead_note: None,
            lead_candidate: (255, 0),
            glide_coeff_tau: 0.0,
            slow_tau: SLOW_PITCH_S * sr as f32,
        };
        h.set_settings(Settings::default());
        h
    }

    pub fn sample_rate(&self) -> u32 {
        self.sr
    }

    pub fn max_voices(&self) -> usize {
        self.voices.len()
    }

    /// Frames between an input sample and the lead's copy of it in the output. Constant.
    pub fn latency_frames(&self) -> u32 {
        self.latency as u32
    }

    pub fn settings(&self) -> Settings {
        self.s
    }

    pub fn set_settings(&mut self, s: Settings) {
        let s = s.clamped();
        self.s = s;
        (self.dry, self.wet) = s.gains();
        // 95 % after glide_ms: three time constants.
        self.glide_coeff_tau = (s.glide_ms as f64 * 0.001 * self.sr as f64 / 3.0).max(0.0);
        let sr = self.sr as f64;
        for v in &mut self.voices {
            v.delay = DELAY[v.slot] as f64 * s.timing_ms as f64 * 0.001 * sr;
            v.detune = DETUNE[v.slot] * s.detune_cents;
            v.pan = pan_of(v.slot, v.pitch, s.spread);
            v.gain = velocity_gain(&s, v.velocity);
        }
    }

    fn velocity_gain_of(&self, velocity: u8) -> f32 {
        velocity_gain(&self.s, velocity)
    }

    /// Whether `rank_voices` chooses by cost (see [`Settings::smart_voicing`]).
    fn smart(&self) -> bool {
        self.s.smart_voicing || self.s.mapping == Mapping::NearLead
    }

    /// The detector's current pitch of the input (Hz), if it hears a voiced sound.
    pub fn input_pitch(&self) -> Option<f32> {
        self.det.voiced.then(|| self.sr as f32 / self.det.period)
    }

    /// Back to the state of [`Harmonizer::new`], settings kept.
    pub fn reset(&mut self) {
        self.ring.fill(0.0);
        self.ana.fill(0.0);
        self.hp.reset();
        self.n = 0;
        self.det.reset();
        self.mark_count = 0;
        self.seg_open = false;
        self.lead_note = None;
        self.lead_candidate = (255, 0);
        self.lead_correction = 0.0;
        self.lead_voice.acc.fill(0.0);
        self.lead_voice.tgt.fill(0.0);
        for v in &mut self.voices {
            v.on = false;
            v.note = 255;
            v.env = 0.0;
            v.body_z = [0.0; 2];
            v.body = BODY_IDLE;
            v.body_tgt = BODY_IDLE;
            v.acc.fill(0.0);
            v.tgt.fill(0.0);
            v.cur_target = 0.0;
        }
    }

    // ---------------------------------------------------------------- notes

    /// Start a voice on `note` (velocity 0 = note off).
    pub fn note_on(&mut self, note: u8, velocity: u8) {
        if velocity == 0 {
            self.note_off(note);
            return;
        }
        let note = note.min(127);
        let slot = self
            .voices
            .iter()
            .position(|v| v.on && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active()))
            .or_else(|| {
                // A releasing voice, the quietest first; then the oldest held one.
                self.voices
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| !v.on)
                    .min_by(|a, b| a.1.env.partial_cmp(&b.1.env).unwrap_or(std::cmp::Ordering::Equal))
                    .map(|(i, _)| i)
            })
            .unwrap_or_else(|| {
                // Every voice holds a key: the oldest one goes - except, for a player's keys,
                // the lowest (the bass of the chord stays while the hand above moves).
                let lowest = if self.smart() || self.voices.len() < 2 {
                    usize::MAX
                } else {
                    self.lowest_held().unwrap_or(usize::MAX)
                };
                let mut oldest = usize::MAX;
                for (i, v) in self.voices.iter().enumerate() {
                    if i != lowest && (oldest == usize::MAX || v.age < self.voices[oldest].age) {
                        oldest = i;
                    }
                }
                oldest
            });
        self.start_voice(slot, note, velocity);
        self.rank_voices();
    }

    /// The pitch a played note is sung at, under the current mapping. Folded notes take the
    /// octave nearest the lead (slightly above) that is not within a whole tone of a voice
    /// already sounding; the folded one when every octave collides.
    fn map_note(&self, note: u8, slot: usize) -> u8 {
        let (Mapping::NearLead, Some(lead)) = (self.s.mapping, self.lead_note) else {
            return note;
        };
        let folded = theory::fold_to_lead(note, lead) as i32;
        let target = lead as i32 + 2;
        let collides = |p: i32| {
            self.voices
                .iter()
                .enumerate()
                .any(|(i, v)| i != slot && v.on && !v.muted && (v.pitch as i32 - p).abs() <= 2 && v.pitch as i32 != p)
        };
        let mut best = folded;
        let mut cost = i32::MAX;
        for p in [folded, folded - 12, folded + 12] {
            if !(0..=127).contains(&p) {
                continue;
            }
            let c = (p - target).abs() + if collides(p) { 100 } else { 0 };
            if c < cost {
                cost = c;
                best = p;
            }
        }
        best as u8
    }

    /// The held voice with the lowest key (the newer one of equal keys).
    fn lowest_held(&self) -> Option<usize> {
        let mut low: Option<usize> = None;
        for (i, v) in self.voices.iter().enumerate() {
            if v.on && low.is_none_or(|l| (v.note, v.age) < (self.voices[l].note, self.voices[l].age)) {
                low = Some(i);
            }
        }
        low
    }

    /// Without smart voicing: every held key sounds, up to `max_sounding`; beyond that the lowest
    /// (from two voices on) and the most recently pressed. Nothing here looks at the lead, so the
    /// same keys always give the same voices.
    fn rank_keys(&mut self) {
        let k = self.s.max_sounding;
        let held = self.voices.iter().filter(|v| v.on).count();
        if held <= k {
            for v in &mut self.voices {
                v.muted = false;
            }
            return;
        }
        let lowest = if k >= 2 { self.lowest_held() } else { None };
        let mut keep = [false; MAX_VOICES];
        let mut left = k;
        if let Some(l) = lowest {
            keep[l] = true;
            left -= 1;
        }
        for _ in 0..left {
            let mut newest: Option<usize> = None;
            for (i, v) in self.voices.iter().enumerate() {
                if v.on && !keep[i] && newest.is_none_or(|b| v.age > self.voices[b].age) {
                    newest = Some(i);
                }
            }
            match newest {
                Some(i) => keep[i] = true,
                None => break,
            }
        }
        for (i, v) in self.voices.iter_mut().enumerate() {
            v.muted = !keep[i];
        }
    }

    /// Decide which held voices sound. Without smart voicing see `rank_keys`. With it: at most
    /// `max_sounding`, chosen by a cost over every
    /// subset: a second (1-2 semitones, or a minor ninth) against another chosen voice or the
    /// lead, the same pitch twice, doubling the melody's pitch class, and distance from just
    /// above the lead all cost; notes held for over a second (pedal tones) and voices already
    /// sounding are preferred so the choice does not flicker. With two or more voices, one above
    /// and one below the lead is preferred.
    fn rank_voices(&mut self) {
        if !self.smart() {
            self.rank_keys();
            return;
        }
        let mut idx = [0usize; MAX_VOICES];
        let mut n = 0;
        for (i, v) in self.voices.iter().enumerate() {
            if v.on {
                idx[n] = i;
                n += 1;
            }
        }
        let k = self.s.max_sounding.min(n);
        if n <= 1 {
            for &i in &idx[..n] {
                self.voices[i].muted = false;
            }
            return;
        }
        let lead = self.lead_note.map(|l| l as i32);
        let now = self.n;
        let sr = self.sr as u64;
        let single = |v: &Voice| -> f32 {
            let p = v.pitch as i32;
            let mut c = 0.0;
            if let Some(l) = lead {
                let d = (p - l).abs();
                if (p - l).rem_euclid(12) == 0 {
                    c += 4.0;
                } else if d <= 2 || (p - l).rem_euclid(12) == 1 || (p - l).rem_euclid(12) == 11 {
                    c += 6.0;
                }
                c += 0.08 * (p - (l + 2)).abs() as f32;
            }
            if now.saturating_sub(v.started) > sr {
                c -= 2.0;
            }
            if !v.muted {
                c -= 0.5;
            }
            c
        };
        let mut best_mask = 0u32;
        let mut best_cost = f32::MAX;
        let limit = n.min(12);
        for mask in 0u32..(1u32 << limit) {
            let count = mask.count_ones() as usize;
            if count == 0 || count > k {
                continue;
            }
            // Fewer voices than allowed cost a little: an exact double or a fresh second
            // against the lead is worse than one voice less.
            let mut c = MISSING_VOICE_COST * (k - count) as f32;
            let (mut above, mut below) = (false, false);
            for a in 0..limit {
                if mask & (1 << a) == 0 {
                    continue;
                }
                let va = &self.voices[idx[a]];
                c += single(va);
                if let Some(l) = lead {
                    above |= va.pitch as i32 > l;
                    below |= (va.pitch as i32) < l;
                }
                for b in a + 1..limit {
                    if mask & (1 << b) == 0 {
                        continue;
                    }
                    let d = va.pitch as i32 - self.voices[idx[b]].pitch as i32;
                    if d == 0 {
                        c += 20.0;
                    } else if d.abs() <= 2 || matches!(d.rem_euclid(12), 1 | 11) {
                        c += 6.0;
                    } else if d.rem_euclid(12) == 0 {
                        c += 2.0;
                    }
                }
            }
            if k >= 2 && above && below {
                c -= 1.0;
            }
            if c < best_cost {
                best_cost = c;
                best_mask = mask;
            }
        }
        for a in 0..n {
            self.voices[idx[a]].muted = a >= limit || best_mask & (1 << a) == 0;
        }
    }

    fn start_voice(&mut self, slot: usize, note: u8, velocity: u8) {
        let gain = self.velocity_gain_of(velocity);
        self.order += 1;
        let n = self.n;
        let h_max = self.h_max;
        // A note that is already held keeps its pitch (and octave); a new one is mapped now.
        let pitch = if self.voices[slot].on && self.voices[slot].note == note {
            self.voices[slot].pitch
        } else {
            self.map_note(note, slot)
        };
        let fresh_note = !(self.voices[slot].on && self.voices[slot].note == note);
        let v = &mut self.voices[slot];
        v.pitch = pitch;
        if fresh_note {
            v.started = n;
            v.muted = false;
        }
        let lf = (note_hz(pitch as f32) as f64).log2();
        if !v.active() {
            // Pan by register, set while the voice is silent so it never jumps audibly.
            v.pan = pan_of(slot, pitch, self.s.spread);
            v.tune_fresh = true;
            v.lf_cur = lf;
            v.next_synth = (n + h_max as u64 + 2) as f64;
        }
        v.lf_tgt = lf;
        v.note = note;
        v.velocity = velocity;
        v.on = true;
        v.gain = gain;
        v.age = self.order;
    }

    pub fn note_off(&mut self, note: u8) {
        let mut any = false;
        for v in &mut self.voices {
            if v.on && v.note == note {
                v.on = false;
                any = true;
            }
        }
        // A silent note may take over.
        if any {
            self.rank_voices();
        }
    }

    pub fn all_notes_off(&mut self) {
        for v in &mut self.voices {
            v.on = false;
        }
    }

    /// Hold exactly these notes `(note, velocity)`. Voices on notes that stay keep going; voices
    /// whose note went away glide to the new notes (nearest first, so lines do not cross), the
    /// rest are released or started. This is what a chord change on a keyboard does to the
    /// harmony with smooth voice leading.
    pub fn set_notes(&mut self, notes: &[(u8, u8)]) {
        let mut want = [(0u8, 0u8); MAX_VOICES];
        let mut nw = 0;
        for &(n, vel) in notes {
            if vel == 0 || nw >= self.voices.len() || want[..nw].iter().any(|w| w.0 == n) {
                continue;
            }
            want[nw] = (n.min(127), vel);
            nw += 1;
        }
        // Velocity updates of kept notes; collect notes that need a voice.
        let mut added = [(0u8, 0u8); MAX_VOICES];
        let mut na = 0;
        for &(n, vel) in &want[..nw] {
            if let Some(i) = self.voices.iter().position(|v| v.on && v.note == n) {
                self.voices[i].gain = self.velocity_gain_of(vel);
                self.voices[i].velocity = vel;
            } else {
                added[na] = (n, vel);
                na += 1;
            }
        }
        // Voices that lost their note.
        let mut freed = [0usize; MAX_VOICES];
        let mut nf = 0;
        for (i, v) in self.voices.iter().enumerate() {
            if v.on && !want[..nw].iter().any(|w| w.0 == v.note) {
                freed[nf] = i;
                nf += 1;
            }
        }
        // Pair sorted freed voices with sorted added notes, nearest pairs first.
        added[..na].sort_unstable_by_key(|a| a.0);
        freed[..nf].sort_unstable_by_key(|&i| self.voices[i].note);
        let mut used_a = [false; MAX_VOICES];
        let mut used_f = [false; MAX_VOICES];
        for _ in 0..na.min(nf) {
            let mut best = (u32::MAX, 0, 0);
            for (fi, &vi) in freed[..nf].iter().enumerate() {
                if used_f[fi] {
                    continue;
                }
                for (ai, a) in added[..na].iter().enumerate() {
                    if used_a[ai] {
                        continue;
                    }
                    let dist = (self.voices[vi].note as i32 - a.0 as i32).unsigned_abs();
                    if dist < best.0 {
                        best = (dist, fi, ai);
                    }
                }
            }
            used_f[best.1] = true;
            used_a[best.2] = true;
            let (note, vel) = added[best.2];
            self.start_voice(freed[best.1], note, vel);
        }
        for fi in 0..nf {
            if !used_f[fi] {
                self.voices[freed[fi]].on = false;
            }
        }
        for ai in 0..na {
            if !used_a[ai] {
                let (note, vel) = added[ai];
                self.note_on(note, vel);
            }
        }
        self.rank_voices();
    }

    // ---------------------------------------------------------------- audio

    /// One block with its MIDI: `events` are `(frame offset in the block, status, data1, data2)`,
    /// sorted by offset. Note on/off (any channel), CC 123 (all notes off) and CC 120 are
    /// understood; the block is split at each event so timing is sample-exact. This is the call
    /// an insert slot makes.
    pub fn process_with_midi(
        &mut self,
        input: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
        events: &[(u32, u8, u8, u8)],
    ) {
        let frames = input.len().min(out_l.len()).min(out_r.len());
        let mut at = 0usize;
        for &(offset, status, d1, d2) in events {
            let off = (offset as usize).min(frames);
            if off > at {
                self.process(&input[at..off], &mut out_l[at..off], &mut out_r[at..off]);
                at = off;
            }
            match status & 0xF0 {
                0x90 => self.note_on(d1, d2),
                0x80 => self.note_off(d1),
                0xB0 if d1 == 123 || d1 == 120 => self.all_notes_off(),
                _ => {}
            }
        }
        if at < frames {
            self.process(&input[at..frames], &mut out_l[at..frames], &mut out_r[at..frames]);
        }
    }

    /// Mono in, stereo out. All three slices must have the same length.
    pub fn process(&mut self, input: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
        self.process_tapped(input, out_l, out_r, |_, _| {});
    }

    /// [`Harmonizer::process`], reporting every frame's voice outputs and targets to `tap`
    /// (frame index within the block, values). Allocation-free as long as `tap` is.
    pub fn process_tapped<F: FnMut(usize, &Tap)>(
        &mut self,
        input: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
        mut tap: F,
    ) {
        let frames = input.len().min(out_l.len()).min(out_r.len());
        let mut t = Tap {
            voice: [0.0; MAX_VOICES],
            target_hz: [0.0; MAX_VOICES],
            note: [255; MAX_VOICES],
            lead_correction: 0.0,
            lead: 0.0,
        };
        let up = 1.0 - (-1.0 / (0.012 * self.sr as f32)).exp();
        let down = 1.0 - (-1.0 / (0.05 * self.sr as f32)).exp();
        let body_glide = 1.0 - (-1.0 / (BODY_SMOOTH_MS * 0.001 * self.sr as f32)).exp();
        for k in 0..frames {
            let x = if input[k].is_finite() { input[k] } else { 0.0 };
            let i = self.n;
            let idx = i as usize & self.mask;
            self.ring[idx] = x;
            self.ana[idx] = flush(self.hp.process(x));
            self.n += 1;
            if self.det.push(x) {
                self.follow_lead();
            }
            self.update_marks();

            let lead = if self.s.tuning == Tuning::CorrectLead {
                // The corrected lead, scheduled before the voices so they see its correction.
                self.schedule(LEAD, i);
                let v = &mut self.lead_voice;
                let j = i as usize & (v.acc.len() - 1);
                let y = v.acc[j];
                v.acc[j] = 0.0;
                v.tgt[j] = 0.0;
                y
            } else if i >= self.latency as u64 {
                self.ring[(i - self.latency as u64) as usize & self.mask]
            } else {
                0.0
            };
            t.lead_correction = self.lead_correction;
            t.lead = lead;
            let mut l = self.dry * lead;
            let mut r = l;
            for vi in 0..self.voices.len() {
                if self.voices[vi].active() {
                    self.schedule(vi, i);
                } else {
                    let v = &mut self.voices[vi];
                    v.next_synth = (i + self.h_max as u64 + 2) as f64;
                }
                let v = &mut self.voices[vi];
                let am = v.acc.len() - 1;
                let j = i as usize & am;
                let y = v.acc[j];
                v.acc[j] = 0.0;
                let tg = v.tgt[j];
                if tg != 0.0 {
                    v.cur_target = tg;
                    v.tgt[j] = 0.0;
                }
                let target = if v.on && !v.muted { v.gain } else { 0.0 };
                let c = if target > v.env { up } else { down };
                v.env = flush(v.env + (target - v.env) * c);
                // Low body: the bell, its parameters gliding to their target.
                for (c, t) in v.body.iter_mut().zip(v.body_tgt) {
                    *c += (t - *c) * body_glide;
                }
                let yb = body_tick(y, v.body, &mut v.body_z);
                let y = yb * v.env;
                l += self.wet * y * v.pan.0;
                r += self.wet * y * v.pan.1;
                t.voice[vi] = y;
                t.target_hz[vi] = if v.active() { v.cur_target } else { 0.0 };
                t.note[vi] = if v.on && !v.muted { v.pitch } else { 255 };
            }
            out_l[k] = l;
            out_r[k] = r;
            tap(k, &t);
        }
    }

    /// Confirm the lead's note: the same semitone for [`LEAD_CONFIRM`] clearly periodic analyses.
    fn follow_lead(&mut self) {
        if !self.det.voiced || self.det.aperiodicity > 0.25 {
            self.lead_candidate.1 = 0;
            return;
        }
        let m = hz_note(self.sr as f32 / self.det.period).round().clamp(0.0, 127.0) as u8;
        if m == self.lead_candidate.0 {
            self.lead_candidate.1 += 1;
        } else {
            self.lead_candidate = (m, 1);
        }
        if self.lead_candidate.1 >= LEAD_CONFIRM {
            self.lead_note = Some(m);
        }
    }

    // ---------------------------------------------------------------- analysis marks

    fn mark(&self, k: u64) -> &Mark {
        &self.marks[k as usize % MARK_HISTORY]
    }

    fn push_mark(&mut self, pos: u64, period: f32) {
        let lf = (self.sr as f32 / period).log2();
        let midi = 69.0 + 12.0 * (lf - 440f32.log2());
        let same_seg = self.mark_count > 0 && self.mark(self.mark_count - 1).seg == self.seg;
        let prev = *self.mark(self.mark_count.max(1) - 1);
        // A new note (more than 0.65 semitones from the nominal one) restarts the slow average,
        // so a legato step does not drag the previous note's pitch into this one's intonation.
        let (nominal, lf_slow) = if same_seg && (midi - prev.nominal).abs() <= 0.65 {
            let a = 1.0 - (-period / self.slow_tau).exp();
            (prev.nominal, prev.lf_slow + (lf - prev.lf_slow) * a)
        } else {
            (midi.round(), lf)
        };
        let slow_midi = 69.0 + 12.0 * (lf_slow - 440f32.log2());
        let intonation = ((slow_midi - nominal) * 100.0).clamp(-50.0, 50.0);
        let m = Mark { pos, period, lf, lf_slow, nominal, intonation, seg: self.seg };
        self.marks[self.mark_count as usize % MARK_HISTORY] = m;
        self.mark_count += 1;
    }

    #[inline]
    fn a(&self, i: u64) -> f32 {
        self.ana[i as usize & self.mask]
    }

    /// Normalised cross-correlation of the stretches of `2w` samples around `p` and `q`.
    fn ncc(&self, p: u64, q: u64, w: u64) -> f32 {
        let (mut d, mut ea, mut eb) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..2 * w {
            let a = self.a(p - w + i);
            let b = self.a(q - w + i);
            d += a * b;
            ea += a * a;
            eb += b * b;
        }
        d / (ea * eb).sqrt().max(1.0e-12)
    }

    fn update_marks(&mut self) {
        let newest = self.n - 1;
        if !self.det.voiced {
            self.seg_open = false;
            return;
        }
        let p = self.det.period;
        let pu = p.round() as u64;
        if pu < 2 {
            return;
        }
        let w = ((p * 0.5) as u64).clamp(8, 192);
        let delta = ((p * 0.25) as u64).max(1);
        if !self.seg_open {
            // Open a segment: the strongest peak one to two periods back...
            if newest < 2 * pu + w + delta + 8 {
                return;
            }
            let hi = newest - pu / 2 - w;
            let lo = hi - pu;
            let mut best = hi;
            let mut bv = 0.0f32;
            for j in lo..=hi {
                let v = self.a(j).abs();
                if v > bv {
                    bv = v;
                    best = j;
                }
            }
            self.seg += 1;
            self.seg_open = true;
            // ...and backwards from it while the waveform still repeats (the detector hears an
            // onset late; the grains for those first periods are not cut yet).
            let mut back = [0u64; 6];
            let mut nb = 0;
            let floor = if self.mark_count > 0 {
                self.mark(self.mark_count - 1).pos + pu
            } else {
                0
            };
            let mut cur = best;
            while nb < back.len() {
                if cur < pu + delta + w + 8 + floor || newest - cur > self.ring.len() as u64 / 2 {
                    break;
                }
                let pred = cur - pu;
                let (j, c) = self.search(cur, pred, delta, w);
                if c < 0.6 || j < floor {
                    break;
                }
                back[nb] = j;
                nb += 1;
                cur = j;
            }
            for k in (0..nb).rev() {
                self.push_mark(back[k], p);
            }
            self.push_mark(best, p);
            return;
        }
        loop {
            let last = self.mark(self.mark_count - 1).pos;
            let pred = last + pu;
            if pred + delta + w > newest {
                break;
            }
            let (j, c) = self.search(last, pred, delta, w);
            if c < MARK_MIN_CORR {
                // Not the same waveform any more: end the segment here. It reopens when the
                // detector hears a period again after an unvoiced analysis.
                self.seg_open = false;
                self.det.voiced = false;
                break;
            }
            self.push_mark(j, p);
        }
    }

    /// Best position within `pred ± delta` to match the waveform around `from`.
    fn search(&self, from: u64, pred: u64, delta: u64, w: u64) -> (u64, f32) {
        let mut best = (pred, f32::MIN);
        for j in pred - delta..=pred + delta {
            let c = self.ncc(from, j, w);
            if c > best.1 {
                best = (j, c);
            }
        }
        best
    }

    /// The analysis grain for virtual input time `t`, usable at newest input index `now`.
    fn lookup(&self, t: f64, now: u64) -> Grain {
        if self.mark_count == 0 {
            return Grain::Unvoiced;
        }
        let oldest = self.mark_count.saturating_sub(MARK_HISTORY as u64 - 1);
        // Nearest mark to t (marks are in time order).
        let mut k = self.mark_count - 1;
        while k > oldest && self.mark(k).pos as f64 > t {
            let prev = self.mark(k - 1);
            if prev.pos as f64 >= t || (t - prev.pos as f64) < (self.mark(k).pos as f64 - t) {
                k -= 1;
            } else {
                break;
            }
        }
        let m = *self.mark(k);
        let dist = m.pos as f64 - t;
        let is_newest_open =
            k == self.mark_count - 1 && self.seg_open && m.seg == self.seg && dist < 0.0;
        let tol = 0.6 * m.period as f64;
        let inside = dist.abs() <= tol || (is_newest_open && -dist <= 2.5 * m.period as f64);
        if !inside {
            return Grain::Unvoiced;
        }
        // The nearest one may not be complete yet: step back within the segment.
        let mut kk = k;
        loop {
            let c = self.mark(kk);
            let h = (c.period as u64).min(self.h_max as u64);
            if c.pos + h + 2 <= now {
                let resid = (c.lf - c.lf_slow).clamp(-MAX_EXPRESSION_CENTS / 1200.0, MAX_EXPRESSION_CENTS / 1200.0);
                let midi = 69.0 + 12.0 * (c.lf - 440f32.log2());
                let deviation = ((midi - c.nominal) * 100.0).clamp(-50.0, 50.0);
                return Grain::Voiced { pos: c.pos, period: c.period, resid, intonation: c.intonation, deviation };
            }
            if kk == oldest || self.mark(kk - 1).seg != c.seg || (t - self.mark(kk - 1).pos as f64) > 2.5 * c.period as f64 {
                return Grain::Unvoiced;
            }
            kk -= 1;
        }
    }

    #[inline]
    fn hann(&self, x: f32) -> f32 {
        let p = x.abs().min(1.0) * HANN_TABLE as f32;
        let i = p as usize;
        if i >= HANN_TABLE {
            return 0.0;
        }
        let f = p - i as f32;
        self.hann[i] + (self.hann[i + 1] - self.hann[i]) * f
    }

    #[inline]
    fn input_at(&self, pos: f64) -> f32 {
        let i = pos.floor();
        let f = (pos - i) as f32;
        let i = i as u64;
        let a = self.ring[i as usize & self.mask];
        let b = self.ring[(i + 1) as usize & self.mask];
        a + (b - a) * f
    }

    /// Lay down every grain of voice `vi` whose left edge is due at output index `i`.
    fn schedule(&mut self, vi: usize, i: u64) {
        let h_max = self.h_max as f64;
        let sr = self.sr as f64;
        let mut guard = 0;
        while self.vref(vi).next_synth - h_max - 1.0 <= i as f64 && guard < 64 {
            guard += 1;
            let s = self.vref(vi).next_synth;
            let t = s - self.latency as f64 - self.vref(vi).delay;
            let grain = if t > 0.0 { self.lookup(t, i) } else { Grain::Unvoiced };
            let v = self.vref(vi);
            let am = v.acc.len() - 1;
            let i0 = s.floor();
            let frac = s - i0;
            let i0 = i0 as i64;
            match grain {
                Grain::Voiced { pos, period, resid, intonation, deviation } => {
                    // Pitch of this grain: glide, the singer's tuning, detune, drift, expression.
                    let drift = 0.6 * (std::f32::consts::TAU * v.drift_phase[0]).sin()
                        + 0.4 * (std::f32::consts::TAU * v.drift_phase[1]).sin();
                    let tune_target = if self.s.tuning == Tuning::A440 { 0.0 } else { intonation };
                    let tune = if v.tune_fresh {
                        tune_target
                    } else {
                        v.tune + (tune_target - v.tune) * self.tune_coeff(sr / 2f64.powf(v.lf_cur))
                    };
                    self.vmut(vi).tune = tune;
                    self.vmut(vi).tune_fresh = false;
                    let v = self.vref(vi);
                    let cents = tune + v.detune + self.s.drift_cents * drift;
                    let harmony_lf = v.lf_cur + (cents / 1200.0) as f64 + (self.s.expression * resid) as f64;
                    let lf = if vi == LEAD {
                        // The lead (only under CorrectLead): its own pitch, minus a correction
                        // that follows `strength` x its deviation from the semitone with the
                        // retune time constant, one update per grain (one period).
                        let k = self.coeff_ms(period as f64, self.s.retune_ms);
                        let c = self.lead_correction + (self.s.correct_strength * deviation - self.lead_correction) * k;
                        self.lead_correction = c;
                        (sr / period as f64).log2() - (c / 1200.0) as f64
                    } else if self.s.tuning == Tuning::CorrectLead {
                        // The voices mirror the corrected lead.
                        harmony_lf - (self.lead_correction / 1200.0) as f64
                    } else {
                        harmony_lf
                    };
                    let f = 2f64.powf(lf).clamp(40.0, 2000.0);
                    let ps = sr / f;
                    let pa = period as f64;
                    let h = pa.min(h_max);
                    let g = ((ps / pa).sqrt() as f32).clamp(0.5, 1.6);
                    let hi = h.ceil() as i64;
                    let inv = 1.0 / h as f32;
                    // Output index o = i0 + k; offset from the centre = k - frac.
                    for k in -hi..=hi {
                        let o = i0 + k;
                        if o < i as i64 {
                            continue;
                        }
                        let off = k as f64 - frac;
                        let wgt = self.hann(off as f32 * inv);
                        if wgt <= 0.0 {
                            continue;
                        }
                        let src = pos as f64 + off;
                        let x = self.input_at(src);
                        let v = self.vmut(vi);
                        v.acc[o as usize & am] += g * wgt * x;
                    }
                    if vi != LEAD {
                        let body = body_coeffs(f, ps / pa, self.s.low_body, sr);
                        self.vmut(vi).body_tgt = body;
                    }
                    let v = self.vmut(vi);
                    v.tgt[(s.round() as u64) as usize & am] = f as f32;
                    self.advance(vi, ps);
                }
                Grain::Unvoiced => {
                    let h = self.h_u as f64;
                    let hi = self.h_u as i64;
                    let inv = 1.0 / h as f32;
                    let g = if vi == LEAD { 1.0 } else { self.s.unvoiced_gain };
                    for k in -hi..=hi {
                        let o = i0 + k;
                        if o < i as i64 {
                            continue;
                        }
                        let off = k as f64 - frac;
                        let wgt = self.hann(off as f32 * inv);
                        if wgt <= 0.0 {
                            continue;
                        }
                        let src = t + off;
                        let x = if src >= 0.0 { self.input_at(src) } else { 0.0 };
                        let v = self.vmut(vi);
                        v.acc[o as usize & am] += g * wgt * x;
                    }
                    let v = self.vmut(vi);
                    v.tgt[(s.round() as u64) as usize & am] = -1.0;
                    self.advance(vi, h);
                }
            }
        }
    }

    /// Move voice `vi`'s next synthesis mark on by `step` samples, gliding its pitch.
    /// Smoothing of the tuning offset per grain of `step` samples: 30 ms time constant, so a
    /// new note's intonation is taken over within a few periods without a step.
    fn tune_coeff(&self, step: f64) -> f32 {
        self.coeff_ms(step, 30.0)
    }

    /// One-pole coefficient for a step of `step` samples and a time constant of `ms`.
    fn coeff_ms(&self, step: f64, ms: f32) -> f32 {
        if ms <= 0.0 {
            return 1.0;
        }
        (1.0 - (-step / (ms as f64 * 0.001 * self.sr as f64)).exp()) as f32
    }

    #[inline]
    fn vref(&self, vi: usize) -> &Voice {
        if vi == LEAD { &self.lead_voice } else { &self.voices[vi] }
    }

    #[inline]
    fn vmut(&mut self, vi: usize) -> &mut Voice {
        if vi == LEAD { &mut self.lead_voice } else { &mut self.voices[vi] }
    }

    fn advance(&mut self, vi: usize, step: f64) {
        let tau = self.glide_coeff_tau;
        let sr = self.sr as f32;
        let v = self.vmut(vi);
        v.next_synth += step;
        if tau <= 0.0 {
            v.lf_cur = v.lf_tgt;
        } else {
            v.lf_cur += (v.lf_tgt - v.lf_cur) * (1.0 - (-step / tau).exp());
        }
        for p in 0..2 {
            v.drift_phase[p] = (v.drift_phase[p] + v.drift_rate[p] * step as f32 / sr).fract();
        }
    }
}
