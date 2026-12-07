//! `looper-engine harmonize`: a vocal take through the harmonizer, offline.
//!
//! ```text
//! looper-engine harmonize vocal.wav --out dir --midi chords.mid
//! looper-engine harmonize vocal.wav --out dir --chords "Am F C G" --bpm 96 [--beats-per-chord 4] [--offset-s 0]
//! looper-engine harmonize vocal.wav --out dir --accompaniment guitar.wav bass.wav --bpm 96
//! looper-engine harmonize vocal.wav --out dir --auto
//! ```
//!
//! Writes `before.wav` (the input, level-matched to the result), `after.wav` (lead +
//! harmonies), `harmonies-only.wav` and `report.txt` (key, chords per bar, latency, pitch
//! accuracy, click and formant checks, CPU). Opens no device and makes no sound.
//!
//! The harmonizer runs exactly as it would in an audio callback, block by block, with the
//! events of the chord source applied on their frame. Its latency is compensated in the files.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use super::analysis::{self, NoteSeg};
use super::chroma;
use super::smf;
use super::theory::{self, Chord, Key};
use super::wav;
use super::{Harmonizer, MAX_VOICES, Mapping, Settings, Tap, Tuning};

#[derive(clap::Args, Debug, Clone)]
pub struct HarmonizeOpts {
    /// The vocal take (WAV, mono or stereo - stereo is summed)
    pub input: PathBuf,

    /// Folder for before.wav, after.wav, harmonies-only.wav and report.txt (created if missing)
    #[arg(long)]
    pub out: PathBuf,

    /// Start of the excerpt in the input, seconds
    #[arg(long, default_value_t = 0.0)]
    pub start: f64,

    /// Length of the excerpt, seconds (default: to the end)
    #[arg(long)]
    pub seconds: Option<f64>,

    /// Chord source: a MIDI file whose held notes are the voices (time 0 = input start)
    #[arg(long, group = "source")]
    pub midi: Option<PathBuf>,

    /// Chord source: chord names, one per chord slot, e.g. "Am F C G" (repeats to the end)
    #[arg(long, group = "source")]
    pub chords: Option<String>,

    /// Chord source: accompaniment stems to detect the chords from (summed), same rate as input
    #[arg(long, group = "source", num_args = 1..)]
    pub accompaniment: Vec<PathBuf>,

    /// Chord source: none - detect the key of the voice and harmonise diatonically
    #[arg(long, group = "source")]
    pub auto: bool,

    /// Key for --auto instead of detecting it, e.g. "D major", "Bm"
    #[arg(long)]
    pub key: Option<String>,

    /// Tempo for --chords and --accompaniment
    #[arg(long)]
    pub bpm: Option<f64>,

    /// Beats per chord slot (--chords) / per detection stretch (--accompaniment)
    #[arg(long, default_value_t = 4.0)]
    pub beats_per_chord: f64,

    /// Beats per bar, for the report
    #[arg(long, default_value_t = 4.0)]
    pub beats_per_bar: f64,

    /// Time of bar 1 in the input, seconds
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    pub offset_s: f64,

    /// Shift of the MIDI file against the input, seconds
    #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
    pub midi_offset_s: f64,

    /// How MIDI notes become voice pitches: absolute (exactly the played notes, the default: the
    /// player's voicing) or near-lead (pitch class folded into the octave nearest the sung note,
    /// kept while held)
    #[arg(long, default_value = "absolute")]
    pub mapping: String,

    /// Keep MIDI notes that are released just after the next chord starts (default: cut at the
    /// chord change; holds longer than 0.5 s into the next chord, like a pedal, always stay)
    #[arg(long)]
    pub keep_legato: bool,

    /// Tuning: follow-singer (voices mirror the lead's intonation), a440, or correct-lead (the
    /// lead itself is pitch-corrected towards its semitone and the voices follow the result)
    #[arg(long, default_value = "follow-singer")]
    pub tuning: String,

    /// correct-lead: share of the lead's deviation removed, 0..1
    #[arg(long, default_value_t = Settings::default().correct_strength)]
    pub correct_strength: f32,

    /// correct-lead: retune time constant, ms (small = hard-tune effect)
    #[arg(long, default_value_t = Settings::default().retune_ms)]
    pub retune_ms: f32,

    /// Harmony voices sounding at once: voicing size for --chords/--accompaniment (default 3)
    /// and --auto (default 2), chosen to avoid seconds against the lead; most held MIDI notes
    /// sounding for --midi (default 8: every held key; beyond that the lowest and the newest)
    #[arg(long)]
    pub voices: Option<usize>,

    /// Dry/wet: 0 = lead only, 0.5 = both at full level, 1 = harmonies only
    #[arg(long, default_value_t = Settings::default().mix)]
    pub mix: f32,

    /// Leave the lead out of after.wav
    #[arg(long)]
    pub no_lead: bool,

    #[arg(long, default_value_t = Settings::default().glide_ms)]
    pub glide_ms: f32,

    #[arg(long, default_value_t = Settings::default().detune_cents)]
    pub detune_cents: f32,

    #[arg(long, default_value_t = Settings::default().drift_cents)]
    pub drift_cents: f32,

    #[arg(long, default_value_t = Settings::default().timing_ms)]
    pub timing_ms: f32,

    /// Share of the singer's vibrato and inflection the voices copy, 0..1
    #[arg(long, default_value_t = Settings::default().expression)]
    pub expression: f32,

    /// Stereo width of the voices, 0..1
    #[arg(long, default_value_t = Settings::default().spread)]
    pub spread: f32,

    /// Level of consonants/breath in the harmony voices, 0..1
    #[arg(long, default_value_t = Settings::default().unvoiced_gain)]
    pub unvoiced_gain: f32,

    /// Level of one harmony voice at full velocity
    #[arg(long, default_value_t = Settings::default().voice_gain)]
    pub voice_gain: f32,

    /// Velocity to gain exponent: 0 ignores velocity, 1 is linear, 0.5 (default) is gentle
    #[arg(long, default_value_t = Settings::default().velocity_curve)]
    pub velocity_curve: f32,

    /// Restore the fundamental of voices shifted down (0 off, 1 the measured loss, up to 1.5)
    #[arg(long, default_value_t = Settings::default().low_body)]
    pub low_body: f32,

    /// Fixed output gain in dB for all files instead of the automatic peak/RMS scaling.
    /// before.wav then carries the lead at the same gain as in after.wav.
    #[arg(long)]
    pub gain_db: Option<f32>,

    /// Peak limiter on every written file (after --gain-db): ceiling in dBFS, e.g. -1.5. Offline,
    /// look-ahead, 80 ms release; the report says how much and how often it had to pull down
    #[arg(long)]
    pub limit_db: Option<f32>,

    /// With --midi: also write chords-as-tones.wav, the lead plus the MIDI notes as a soft
    /// organ tone at A440 (no harmonizer), to check the chords against the singing
    #[arg(long)]
    pub chords_as_tones: bool,
}

/// What the chord source asks the voices to do at a time (seconds in the input file).
#[derive(Clone, Debug)]
enum Action {
    /// Hold exactly these notes (already voiced).
    Set(Vec<u8>),
    On(u8, u8),
    Off(u8),
}

const PRE_ROLL_S: f64 = 1.0;
const VOICE_RANGE: (u8, u8) = (40, 84);
const BLOCK: usize = 128;

pub fn cmd_harmonize(o: &HarmonizeOpts) -> Result<(), String> {
    let audio = wav::read(&o.input)?;
    let sr = audio.sample_rate;
    let vocal = audio.mono();
    let total_s = vocal.len() as f64 / sr as f64;
    let start = o.start.clamp(0.0, total_s);
    let end = o.seconds.map(|s| (start + s).min(total_s)).unwrap_or(total_s);
    if end - start < 0.5 {
        return Err("the excerpt is shorter than half a second".into());
    }
    let mapping = match o.mapping.as_str() {
        "near-lead" | "near_lead" => Mapping::NearLead,
        "absolute" => Mapping::Absolute,
        m => return Err(format!("unknown --mapping '{m}' (near-lead or absolute)")),
    };
    std::fs::create_dir_all(&o.out).map_err(|e| format!("{}: {e}", o.out.display()))?;
    let mut report = String::new();
    let _ = writeln!(report, "Harmonizer report");
    let _ = writeln!(report, "=================\n");
    let _ = writeln!(report, "Input:    {}", o.input.display());
    let _ = writeln!(report, "Excerpt:  {start:.2} s - {end:.2} s ({:.2} s), {sr} Hz", end - start);

    // The voice: pitch track and notes of the whole take (key) and of the excerpt.
    let frames = analysis::track(&vocal, sr, 0.01);
    let notes: Vec<NoteSeg> = analysis::segment_notes(&frames);
    let ranked = theory::rank_keys(&analysis::pitch_class_histogram(&frames));
    let _ = writeln!(
        report,
        "Key of the voice (whole take): {} (score {:.2}; next: {})",
        ranked[0].0.name(),
        ranked[0].1,
        ranked[1..4].iter().map(|(k, s)| format!("{} {s:.2}", k.name())).collect::<Vec<_>>().join(", ")
    );
    let vocal_key = match &o.key {
        Some(k) => {
            let k = theory::parse_key(k)?;
            let _ = writeln!(report, "Key given: {}", k.name());
            k
        }
        None => ranked[0].0,
    };

    let spb = o.bpm.map(|b| 60.0 / b);
    let bar_of = |t: f64| spb.map(|s| ((t - o.offset_s) / (s * o.beats_per_bar)).floor() as i64 + 1);

    // Chord source -> actions.
    let mut chords_timeline: Vec<(f64, f64, Option<Chord>)> = Vec::new();
    let mut actions: Vec<(f64, Action)> = Vec::new();
    // MIDI notes as given (start, end, note), for --chords-as-tones.
    let mut tone_notes: Vec<(f64, f64, u8)> = Vec::new();
    let mut settings = Settings {
        mix: o.mix,
        lead: !o.no_lead,
        glide_ms: o.glide_ms,
        detune_cents: o.detune_cents,
        drift_cents: o.drift_cents,
        timing_ms: o.timing_ms,
        expression: o.expression,
        spread: o.spread,
        unvoiced_gain: o.unvoiced_gain,
        voice_gain: o.voice_gain,
        velocity_curve: o.velocity_curve,
        low_body: o.low_body,
        mapping: Mapping::Absolute,
        ..Settings::default()
    };
    let source;
    if let Some(midi) = &o.midi {
        let bytes = std::fs::read(midi).map_err(|e| format!("{}: {e}", midi.display()))?;
        let ev = smf::read_notes(&bytes).map_err(|e| format!("{}: {e}", midi.display()))?;
        let raw = smf::held_notes(&ev, total_s);
        let held = if o.keep_legato { raw.clone() } else { smf::trim_legato(&raw, 0.5) };
        let trimmed = raw.iter().zip(&held).filter(|(a, b)| a.end != b.end).count();
        tone_notes = raw.iter().map(|h| (h.start + o.midi_offset_s, h.end + o.midi_offset_s, h.note)).collect();
        source = format!(
            "MIDI {} ({} notes, {} legato overlaps into the next chord cut), mapping {}",
            midi.display(),
            held.len(),
            trimmed,
            if mapping == Mapping::NearLead { "near-lead" } else { "absolute" }
        );
        settings.mapping = mapping;
        for h in &held {
            actions.push((h.start + o.midi_offset_s, Action::On(h.note, h.velocity)));
            actions.push((h.end + o.midi_offset_s, Action::Off(h.note)));
        }
        // Chord names for the report: per chord slot (or per change of the held set).
        chords_timeline = midi_chords(&held, o.midi_offset_s, end);
    } else if let Some(text) = &o.chords {
        let spb = spb.ok_or("--chords needs --bpm")?;
        let list: Vec<Option<Chord>> =
            text.split_whitespace().map(theory::parse_chord).collect::<Result<_, _>>()?;
        if list.is_empty() {
            return Err("--chords is empty".into());
        }
        let slot = spb * o.beats_per_chord;
        let mut t = o.offset_s;
        let mut k = 0;
        while t < end {
            chords_timeline.push((t, t + slot, list[k % list.len()]));
            t += slot;
            k += 1;
        }
        source = format!("chords \"{text}\" at {} bpm, {} beats each, bar 1 at {:.2} s", o.bpm.unwrap(), o.beats_per_chord, o.offset_s);
    } else if !o.accompaniment.is_empty() {
        let spb = spb.ok_or("--accompaniment needs --bpm")?;
        let mut sum: Vec<f32> = Vec::new();
        for p in &o.accompaniment {
            let a = wav::read(p)?;
            if a.sample_rate != sr {
                return Err(format!("{}: {} Hz, the vocal is {sr} Hz", p.display(), a.sample_rate));
            }
            let m = a.mono();
            if sum.len() < m.len() {
                sum.resize(m.len(), 0.0);
            }
            for (s, v) in sum.iter_mut().zip(&m) {
                *s += v;
            }
        }
        let gram = chroma::chromagram(&sum, sr);
        let (akey, ascore) = chroma::key_of(&gram);
        let _ = writeln!(report, "Key of the accompaniment: {} (correlation {ascore:.2})", akey.name());
        let slot = spb * o.beats_per_chord;
        let mut bounds = vec![o.offset_s.max(0.0)];
        while *bounds.last().unwrap() < sum.len() as f64 / sr as f64 {
            let next = bounds.last().unwrap() + slot;
            bounds.push(next);
        }
        for d in chroma::detect(&gram, &bounds) {
            chords_timeline.push((d.start, d.end, d.chord));
        }
        source = format!(
            "accompaniment ({}) at {} bpm, detected per {} beats (split in halves where clearly different)",
            o.accompaniment.iter().map(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()).collect::<Vec<_>>().join(", "),
            o.bpm.unwrap(),
            o.beats_per_chord
        );
    } else if o.auto {
        source = format!("auto: diatonic in {} (detected from the voice)", vocal_key.name());
    } else {
        return Err("give a chord source: --midi, --chords, --accompaniment or --auto".into());
    }
    let _ = writeln!(report, "Source:   {source}");

    if o.midi.is_none() {
        let count = o.voices.unwrap_or(if o.auto { 2 } else { 3 }).clamp(1, MAX_VOICES);
        actions = if o.auto {
            auto_actions(&notes, &vocal_key, count)
        } else {
            chord_actions(&notes, &chords_timeline, count)
        };
    }
    actions.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

    // ---------------------------------------------------------------- render
    let tuning = match o.tuning.as_str() {
        "follow-singer" | "follow" => Tuning::FollowSinger,
        "a440" | "A440" => Tuning::A440,
        "correct-lead" | "correct" => Tuning::CorrectLead,
        t => return Err(format!("unknown --tuning '{t}' (follow-singer, a440 or correct-lead)")),
    };
    settings.tuning = tuning;
    settings.correct_strength = o.correct_strength;
    settings.retune_ms = o.retune_ms;
    // A MIDI file is a player's keys: every held key sounds (up to 8, absolute mapping). The
    // other sources invent the voicing, and there the selection avoids clashes with the lead.
    settings.max_sounding = o
        .voices
        .unwrap_or(if o.auto { 2 } else if o.midi.is_some() { 8 } else { 3 })
        .clamp(1, MAX_VOICES);
    settings.smart_voicing = o.midi.is_none();
    let mut h = Harmonizer::new(sr, MAX_VOICES.min(8));
    h.set_settings(Settings { lead: false, mix: 1.0, ..settings });
    let lat = h.latency_frames() as usize;
    let _ = writeln!(report, "Latency:  {lat} frames = {:.2} ms (fixed; compensated in the files)", lat as f64 * 1000.0 / sr as f64);
    let s = settings.clamped();
    let _ = writeln!(
        report,
        "Settings: mix {} lead {} glide {} ms, detune ±{} c, drift ±{} c, timing ≤{} ms, expression {}, spread {}, unvoiced {}, voice gain {}, velocity curve {}, low body {}, tuning {:?}, at most {} voices sounding",
        s.mix, s.lead, s.glide_ms, s.detune_cents, s.drift_cents, s.timing_ms, s.expression, s.spread, s.unvoiced_gain, s.voice_gain, s.velocity_curve, s.low_body, s.tuning, s.max_sounding
    );

    let from = ((start - PRE_ROLL_S).max(0.0) * sr as f64) as usize;
    let first = (start * sr as f64) as usize;
    let last = (end * sr as f64) as usize;
    // Input with the latency's worth of tail.
    let mut input: Vec<f32> = vocal[from..last].to_vec();
    input.extend(std::iter::repeat_n(0.0, lat));
    let n = input.len();
    let t0 = from as f64 / sr as f64;
    // Event frames: content time + latency, in processed frames.
    let ev_frame = |t: f64| (((t - t0) * sr as f64).round() as i64 + lat as i64).max(0) as usize;
    let nv = h.max_voices();
    let mut harm_l = vec![0.0f32; n];
    let mut harm_r = vec![0.0f32; n];
    let mut voice_out = vec![vec![0.0f32; n]; nv];
    let mut voice_tgt = vec![vec![0.0f32; n]; nv];
    let mut lead_out = vec![0.0f32; n];
    let mut lead_corr = vec![0.0f32; n];
    let mut next = 0;
    let mut pos = 0;
    let mut busy = std::time::Duration::ZERO;
    let mut active_frames = 0u64;
    let mut held = 0usize;
    // What the voices sing, whenever it changes: (processed frame, sorted pitches).
    let mut sung_sets: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut cur_set = [255u8; MAX_VOICES];
    while pos < n {
        while next < actions.len() && ev_frame(actions[next].0) <= pos {
            match &actions[next].1 {
                Action::Set(v) => {
                    let pairs: Vec<(u8, u8)> = v.iter().map(|&n| (n, 100)).collect();
                    h.set_notes(&pairs);
                }
                Action::On(n, v) => h.note_on(*n, *v),
                Action::Off(n) => h.note_off(*n),
            }
            next += 1;
        }
        let until = if next < actions.len() { ev_frame(actions[next].0).max(pos + 1) } else { n };
        let len = BLOCK.min(n - pos).min(until - pos);
        let base = pos;
        let started = Instant::now();
        h.process_tapped(&input[pos..pos + len], &mut harm_l[pos..pos + len], &mut harm_r[pos..pos + len], |k, t: &Tap| {
            for v in 0..nv {
                voice_out[v][base + k] = t.voice[v];
                voice_tgt[v][base + k] = t.target_hz[v];
            }
            lead_out[base + k] = t.lead;
            lead_corr[base + k] = t.lead_correction;
            if t.note != cur_set {
                cur_set = t.note;
                let mut v: Vec<u8> = t.note.iter().copied().filter(|&n| n != 255).collect();
                v.sort();
                sung_sets.push((base + k, v));
            }
        });
        busy += started.elapsed();
        held = held.max(voice_tgt.iter().filter(|t| t[pos] != 0.0).count());
        active_frames += len as u64;
        pos += len;
    }

    // Compensate the latency and cut the pre-roll: output frame p+lat belongs to input p.
    let skip = first - from;
    let take = last - first;
    let cut = |x: &[f32]| x[skip + lat..skip + lat + take].to_vec();
    let hl = cut(&harm_l);
    let hr = cut(&harm_r);
    let dry_in: Vec<f32> = vocal[first..last].to_vec();
    // The lead as heard: the input, or the harmonizer's corrected lead.
    let lead_heard: Vec<f32> = if s.tuning == Tuning::CorrectLead { cut(&lead_out) } else { dry_in.clone() };
    let (dry_gain, _) = s.gains();
    let al: Vec<f32> = hl.iter().zip(&lead_heard).map(|(h, d)| h + dry_gain * d).collect();
    let ar: Vec<f32> = hr.iter().zip(&lead_heard).map(|(h, d)| h + dry_gain * d).collect();
    let peak = al.iter().chain(&ar).chain(&hl).chain(&hr).fold(0.0f32, |m, v| m.max(v.abs()));
    let in_rms = analysis::rms(&dry_in);
    let in_peak = dry_in.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let (g, gb) = if let Some(db) = o.gain_db {
        let g = 10f32.powf(db / 20.0);
        (g, g * dry_gain)
    } else {
        let g = if peak > 0.89 { 0.89 / peak } else { 1.0 };
        let after_rms = analysis::rms(&al.iter().zip(&ar).map(|(a, b)| 0.5 * (a + b)).collect::<Vec<_>>()) * g;
        (g, if in_rms > 0.0 { (after_rms / in_rms).min(0.89 / in_peak.max(1e-9)) } else { 1.0 })
    };
    let scale = |x: &[f32], g: f32| x.iter().map(|v| v * g).collect::<Vec<f32>>();
    let mut files: Vec<(&str, Vec<f32>, Vec<f32>)> = vec![
        ("before.wav", scale(&dry_in, gb), scale(&dry_in, gb)),
        ("after.wav", scale(&al, g), scale(&ar, g)),
        ("harmonies-only.wav", scale(&hl, g), scale(&hr, g)),
    ];
    if o.chords_as_tones && !tone_notes.is_empty() {
        let tones = organ_tones(&tone_notes, start, last - first, sr);
        // The tones sit about 6 dB under the lead's level.
        let t_rms = analysis::rms(&tones).max(1e-9);
        let k = 0.5 * in_rms / t_rms;
        let mix: Vec<f32> = dry_in.iter().zip(&tones).map(|(d, t)| gb * (d + k * t)).collect();
        files.push(("chords-as-tones.wav", mix.clone(), mix));
        let only: Vec<f32> = tones.iter().map(|t| gb * k * t).collect();
        files.push(("chord-tones-only.wav", only.clone(), only));
    }
    let _ = writeln!(report, "Files:    (integrated loudness BS.1770, true peak 4x oversampled, max of both channels)");
    for (name, l, r) in &mut files {
        let limited = match o.limit_db {
            Some(db) => {
                let (most, share) = limit(l, r, db, sr);
                if share > 0.0 {
                    format!(", limiter up to {most:.1} dB, on {:.1} % of the time", 100.0 * share)
                } else {
                    ", limiter idle".to_string()
                }
            }
            None => String::new(),
        };
        wav::write(&o.out.join(&*name), 2, sr, &wav::interleave(l, r))?;
        let tp = analysis::true_peak_db(l).max(analysis::true_peak_db(r));
        let _ = writeln!(report, "          {name:<22} {:6.1} LUFS, true peak {tp:+.1} dBTP{limited}", analysis::lufs(l, r, sr));
    }
    let _ = writeln!(
        report,
        "Levels:   lead RMS {:.1} dBFS, harmonies RMS {:.1} dBFS (before the scaling below)",
        20.0 * (in_rms * dry_gain).max(1e-9).log10(),
        20.0 * analysis::rms(&hl.iter().zip(&hr).map(|(a, b)| 0.5 * (a + b)).collect::<Vec<_>>()).max(1e-9).log10()
    );
    let _ = writeln!(
        report,
        "          after.wav and harmonies-only.wav x{g:.3} ({:+.1} dB, peak to -1 dBFS if needed); before.wav x{gb:.3} ({:+.1} dB) to the RMS of after.wav",
        20.0 * g.log10(),
        20.0 * gb.log10()
    );

    // ---------------------------------------------------------------- chords per bar
    let _ = writeln!(report, "\nChords / harmony by bar (input time):");
    if !chords_timeline.is_empty() {
        let mut last_name = String::new();
        for &(a, b, c) in &chords_timeline {
            if b <= start || a >= end {
                continue;
            }
            let name = c.map(|c| c.name()).unwrap_or_else(|| "N (no chord)".into());
            let bar = bar_of(a).map(|b| format!("bar {b:>3}")).unwrap_or_default();
            let same = if name == last_name { " (same)" } else { "" };
            let _ = writeln!(report, "  {bar} {:>7.2} - {:>7.2} s  {name}{same}", a, b);
            last_name = name;
        }
    }
    let mut voiced_notes = String::new();
    for (t, a) in actions.iter().filter(|(t, _)| *t >= start && *t < end).take(400) {
        if let Action::Set(v) = a {
            let names: Vec<String> = v.iter().map(|&n| theory::note_name(n)).collect();
            let _ = writeln!(voiced_notes, "  {t:>7.2} s  {}", if names.is_empty() { "-".into() } else { names.join(" ") });
        }
    }
    if !voiced_notes.is_empty() {
        let _ = writeln!(report, "\nVoicings (set when the sung note or the chord changes):\n{voiced_notes}");
    }
    // What the voices actually sang (after mapping), in input time.
    let _ = writeln!(report, "\nPitches the voices sing (input time; after the note mapping):");
    let mut lines = 0;
    for (f, v) in &sung_sets {
        let t = (*f as f64 - lat as f64) / sr as f64 + t0;
        if t < start || t >= end || lines >= 400 {
            continue;
        }
        let names: Vec<String> = v.iter().map(|&n| theory::note_name(n)).collect();
        let _ = writeln!(report, "  {t:>7.2} s  {}", if names.is_empty() { "-".into() } else { names.join(" ") });
        lines += 1;
    }

    // ---------------------------------------------------------------- measurements
    let _ = writeln!(report, "\nMeasurements (computed, not listened to)");
    let _ = writeln!(report, "---------------------------------------");
    let mut all = Vec::new();
    let mut gross = 0;
    for v in 0..nv {
        let out = cut(&voice_out[v]);
        let tgt = cut(&voice_tgt[v]);
        if tgt.iter().all(|t| *t == 0.0) {
            continue;
        }
        let (acc, errs) = analysis::pitch_accuracy(&out, &tgt, sr);
        gross += acc.gross;
        all.extend(errs);
        let _ = writeln!(
            report,
            "Pitch, voice {v}: {} frames, median |err| {:.1} c, p90 {:.1} c, mean {:+.1} c, within ±10 c {:.0} %, ±25 c {:.0} %, >300 c: {}",
            acc.frames, acc.median_abs_cents, acc.p90_abs_cents, acc.mean_cents, acc.within_10 * 100.0, acc.within_25 * 100.0, acc.gross
        );
    }
    let acc = analysis::summarise(&all, gross);
    let _ = writeln!(
        report,
        "Pitch, all voices: {} frames, median |err| {:.1} c, p90 {:.1} c, within ±10 c {:.0} %, ±25 c {:.0} %, >300 c: {}",
        acc.frames, acc.median_abs_cents, acc.p90_abs_cents, acc.within_10 * 100.0, acc.within_25 * 100.0, acc.gross
    );
    let _ = writeln!(report, "  (output pitch measured by YIN on each voice alone, against the pitch the voice aimed for:\n   note + tuning + detune + drift + copied expression; frames with a steady voiced target only.\n   This says the shifter hits its target - NOT that the result is in tune; see the next lines)");

    // Target-independent checks: the singer against the grid, and the intervals as sounding.
    let tun = analysis::singer_tuning(&analysis::track(&dry_in, sr, 0.01));
    let _ = writeln!(
        report,
        "Singer vs A440 grid (this excerpt): offset {:+.1} c, per-note spread median {:.1} c, p90 {:.1} c ({} steady frames)",
        tun.offset_cents, tun.median_spread, tun.p90_spread, tun.frames
    );
    let wins: Vec<String> = tun.windows.iter().map(|(t, c, _)| format!("{:.0}s {c:+.0}", t + start)).collect();
    if !wins.is_empty() {
        let _ = writeln!(report, "  per 5 s: {}", wins.join(", "));
    }
    let voices_cut: Vec<Vec<f32>> = (0..nv)
        .map(|v| cut(&voice_out[v]))
        .filter(|v| v.iter().any(|s| *s != 0.0))
        .collect();
    let (lv, vv, ls) = analysis::harmony_check_steady(&lead_heard, &voices_cut, sr);
    if s.tuning == Tuning::CorrectLead {
        // How far the lead was moved, over its voiced frames.
        let corr = cut(&lead_corr);
        let mut moved: Vec<f32> = analysis::track(&dry_in, sr, 0.01)
            .iter()
            .filter(|f| f.hz > 0.0)
            .filter_map(|f| corr.get((f.time * sr as f64) as usize).map(|c| c.abs()))
            .collect();
        moved.sort_by(|a, b| a.partial_cmp(b).unwrap());
        if !moved.is_empty() {
            let _ = writeln!(
                report,
                "Lead correction: moved by median {:.1} c, p90 {:.1} c, max {:.1} c over {} voiced frames (strength {}, retune {} ms)",
                moved[moved.len() / 2],
                moved[moved.len() * 9 / 10],
                moved[moved.len() - 1],
                moved.len(),
                s.correct_strength,
                s.retune_ms
            );
        }
        let ct = analysis::singer_tuning(&analysis::track(&lead_heard, sr, 0.01));
        let _ = writeln!(
            report,
            "Corrected lead vs A440 grid: offset {:+.1} c, per-note spread median {:.1} c, p90 {:.1} c",
            ct.offset_cents, ct.median_spread, ct.p90_spread
        );
    }
    for (name, st) in [("lead vs voice ", lv), ("lead held    ", ls), ("voice vs voice", vv)] {
        let _ = writeln!(
            report,
            "Harmony, {name}: {} pairs, mistuning (|interval - nearest semitone|) median {:.1} c, p90 {:.1} c, >15 c {:.0} %; minor 2nd/major 7th {:.1} %, tritone {:.1} %",
            st.pairs, st.median_mistune, st.p90_mistune, st.over_15c * 100.0, st.seconds_sevenths * 100.0, st.tritones * 100.0
        );
    }
    let _ = writeln!(report, "  (pitches measured from the audio of the lead and of each voice; no targets involved)");

    // Formants: per steady frame, do the voice's harmonics sit on the input's envelope?
    let (mut kept, mut moved, mut nfit) = (0.0, 0.0, 0usize);
    let fl = 4096;
    for v in 0..nv {
        let out = cut(&voice_out[v]);
        let tgt = cut(&voice_tgt[v]);
        let mut p = 0;
        while p + fl < out.len() && nfit < 400 {
            let w = &tgt[p..p + fl];
            let steady = w.iter().all(|t| *t > 0.0) && {
                let lo = w.iter().cloned().fold(f32::MAX, f32::min);
                let hi = w.iter().cloned().fold(0.0, f32::max);
                1200.0 * (hi / lo).log2() < 25.0
            };
            if steady && analysis::rms(&out[p..p + fl]) > 0.003 {
                let f_out = w.iter().map(|t| *t as f64).sum::<f64>() / fl as f64;
                let seg = analysis::track(&dry_in[p..p + fl], sr, 0.02);
                let fin: Vec<f32> = seg.iter().filter(|f| f.hz > 0.0).map(|f| f.hz).collect();
                if fin.len() >= 3 {
                    let f_in = fin.iter().sum::<f32>() as f64 / fin.len() as f64;
                    let ratio = f_out / f_in;
                    if (ratio - 1.0).abs() > 0.08 {
                        let (k, m) = analysis::formant_fit(&dry_in[p..p + fl], &out[p..p + fl], sr, f_out, ratio);
                        kept += k;
                        moved += m;
                        nfit += 1;
                    }
                }
            }
            p += fl * 2;
        }
    }
    if nfit > 0 {
        let _ = writeln!(
            report,
            "Formants: {nfit} steady frames: harmonics vs input envelope {:.1} dB if formants kept, {:.1} dB if moved with the pitch\n  (lower = that hypothesis fits; synthetic floor of the method 4-6 dB)",
            kept / nfit as f64,
            moved / nfit as f64
        );
    }

    let (sp_in, w_in) = analysis::hf_spikes(&dry_in, sr);
    let (sp_h, w_h) = analysis::hf_spikes(&hl, sr);
    let (sp_a, w_a) = analysis::hf_spikes(&al, sr);
    let _ = writeln!(
        report,
        "Clicks:   2 ms frames >10x their 200 ms neighbourhood in HF energy: input {sp_in} (worst {w_in:.0}x), harmonies L {sp_h} (worst {w_h:.0}x), after L {sp_a} (worst {w_a:.0}x)"
    );
    let fresh = analysis::new_spikes(&hl, &dry_in, sr, s.timing_ms as f64 * 0.001);
    let listed: Vec<String> = fresh.iter().take(20).map(|t| format!("{:.2}", t + start)).collect();
    let _ = writeln!(
        report,
        "          HF spikes in the harmonies with none in the input at that time (processing clicks): {} {}",
        fresh.len(),
        if listed.is_empty() { String::new() } else { format!("at {} s", listed.join(", ")) }
    );
    let _ = writeln!(
        report,
        "          largest sample step: input {:.4}, harmonies L {:.4}, after L {:.4}",
        analysis::max_jump(&dry_in),
        analysis::max_jump(&hl),
        analysis::max_jump(&al)
    );
    let ns = busy.as_nanos() as f64 / active_frames.max(1) as f64;
    let _ = writeln!(
        report,
        "CPU:      {ns:.0} ns per frame on this take (up to {held} voices sounding), {:.1} % of a 128-frame callback at {sr} Hz{}",
        ns * 128.0 / (128.0 / sr as f64 * 1e9) * 100.0,
        if cfg!(debug_assertions) { " (DEBUG BUILD - not meaningful)" } else { "" }
    );
    for row in bench(sr) {
        let _ = writeln!(report, "          bench: {row}");
    }

    std::fs::write(o.out.join("report.txt"), &report).map_err(|e| e.to_string())?;
    print!("{report}");
    println!("\nWrote before.wav, after.wav, harmonies-only.wav, report.txt to {}", o.out.display());
    Ok(())
}

/// Voicings for a chord timeline, following the sung notes.
fn chord_actions(notes: &[NoteSeg], chords: &[(f64, f64, Option<Chord>)], count: usize) -> Vec<(f64, Action)> {
    let chord_at = |t: f64| chords.iter().find(|c| t >= c.0 && t < c.1).and_then(|c| c.2);
    let mut points: Vec<f64> = chords.iter().map(|c| c.0).chain(notes.iter().map(|n| n.start)).collect();
    points.sort_by(|a, b| a.partial_cmp(b).unwrap());
    points.dedup();
    let mut out = Vec::new();
    let mut prev: Vec<u8> = Vec::new();
    let mut sung: Option<u8> = None;
    for t in points {
        if let Some(n) = notes.iter().find(|n| t >= n.start && t < n.end) {
            sung = Some(n.note);
        }
        let Some(s) = sung else { continue };
        let next = match chord_at(t) {
            None => Vec::new(),
            Some(c) => {
                let pcs = c.pcs();
                if theory::voicing_fits(&prev, &pcs, s) {
                    prev.clone()
                } else {
                    theory::voice_chord(&pcs, s, &prev, count, VOICE_RANGE)
                }
            }
        };
        if next != prev || out.is_empty() {
            out.push((t, Action::Set(next.clone())));
            prev = next;
        }
    }
    out
}

/// Diatonic harmonies per sung note.
fn auto_actions(notes: &[NoteSeg], key: &Key, count: usize) -> Vec<(f64, Action)> {
    let mut out = Vec::new();
    let mut prev: Vec<u8> = Vec::new();
    for n in notes {
        let v = theory::diatonic_voices(key, n.note, count);
        if v != prev {
            out.push((n.start, Action::Set(v.clone())));
            prev = v;
        }
    }
    out
}

/// Offline look-ahead peak limiter, stereo-linked, in place: the gain never lets a sample past
/// `ceiling_db` minus 0.8 dB (room for inter-sample peaks), ramps down over ~1.5 ms before a peak
/// and recovers with an 80 ms time constant. Returns the deepest reduction (dB) and the share of
/// frames that were reduced by more than 0.1 dB.
fn limit(l: &mut [f32], r: &mut [f32], ceiling_db: f32, sr: u32) -> (f32, f64) {
    let n = l.len().min(r.len());
    let c = 10f32.powf((ceiling_db - 0.8) / 20.0);
    let mut g: Vec<f32> = (0..n).map(|i| (c / l[i].abs().max(r[i].abs()).max(1e-9)).min(1.0)).collect();
    // Hold each reduction over +-1 ms so the ramps below have room.
    let hold = (0.001 * sr as f64) as usize;
    let mut held = g.clone();
    let mut dq: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for i in 0..n + hold {
        if i < n {
            while dq.back().is_some_and(|&j| g[j] >= g[i]) {
                dq.pop_back();
            }
            dq.push_back(i);
        }
        while dq.front().is_some_and(|&j| j + 2 * hold < i) {
            dq.pop_front();
        }
        if i >= hold {
            held[i - hold] = g[*dq.front().unwrap()];
        }
    }
    g = held;
    let k_att = 1.0 - (-1.0 / (0.0015 * sr as f32)).exp();
    let k_rel = 1.0 - (-1.0 / (0.08 * sr as f32)).exp();
    for i in (0..n.saturating_sub(1)).rev() {
        g[i] = g[i].min(g[i + 1] + (1.0 - g[i + 1]) * k_att);
    }
    for i in 1..n {
        g[i] = g[i].min(g[i - 1] + (1.0 - g[i - 1]) * k_rel);
    }
    let mut most = 1.0f32;
    let mut on = 0usize;
    for i in 0..n {
        l[i] *= g[i];
        r[i] *= g[i];
        most = most.min(g[i]);
        on += (g[i] < 0.9886) as usize;
    }
    (-20.0 * most.log10(), on as f64 / n.max(1) as f64)
}

/// MIDI notes as a soft organ tone at A440: harmonics 1..3, 20 ms fades.
/// `t0` is the input time of frame 0; `n` frames long.
fn organ_tones(notes: &[(f64, f64, u8)], t0: f64, n: usize, sr: u32) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    let fade = (0.02 * sr as f64) as usize;
    for &(a, b, note) in notes {
        let s = ((a - t0) * sr as f64).round().max(0.0) as usize;
        let e = (((b - t0) * sr as f64).round().max(0.0) as usize).min(n);
        if s >= e {
            continue;
        }
        let f = 440.0 * 2f64.powf((note as f64 - 69.0) / 12.0);
        let len = e - s;
        for i in 0..len {
            let env = (i.min(len - 1 - i) as f64 / fade as f64).min(1.0);
            let ph = std::f64::consts::TAU * f * (s + i) as f64 / sr as f64;
            out[s + i] += (env * (ph.sin() + 0.4 * (2.0 * ph).sin() + 0.15 * (3.0 * ph).sin())) as f32;
        }
    }
    out
}

/// Name the chord of each stretch in which the set of held MIDI notes stays the same.
fn midi_chords(held: &[smf::HeldNote], offset: f64, end: f64) -> Vec<(f64, f64, Option<Chord>)> {
    let mut cuts: Vec<f64> = held.iter().flat_map(|h| [h.start + offset, h.end + offset]).collect();
    cuts.push(end);
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    cuts.dedup_by(|a, b| (*a - *b).abs() < 0.15);
    let mut out: Vec<(f64, f64, Option<Chord>)> = Vec::new();
    for w in cuts.windows(2) {
        let mid = 0.5 * (w[0] + w[1]);
        let on: Vec<u8> = held.iter().filter(|h| h.start + offset <= mid && h.end + offset > mid).map(|h| h.note).collect();
        let chord = if on.is_empty() {
            None
        } else {
            let mut t = [0.0f32; 12];
            let mut b = [0.0f32; 12];
            for &n in &on {
                t[(n % 12) as usize] += 1.0;
            }
            let low = *on.iter().min().unwrap();
            b[(low % 12) as usize] = 1.0;
            Some(chroma::best_chord(&t, &b).0)
        };
        match out.last_mut() {
            Some(last) if last.2 == chord => last.1 = w[1],
            _ => out.push((w[0], w[1], chord)),
        }
    }
    // Legato overlaps make blips of a few hundred ms (two chords' notes at once): fold them into
    // the stretch before, then merge equal neighbours again.
    let mut clean: Vec<(f64, f64, Option<Chord>)> = Vec::new();
    for c in out {
        match clean.last_mut() {
            Some(last) if c.1 - c.0 < 0.3 || last.2 == c.2 => last.1 = c.1,
            _ => clean.push(c),
        }
    }
    clean
}

/// Nanoseconds per frame with 0, 1, 4 and 8 voices on the synthetic phrase, 128-frame blocks.
pub fn bench_ns(sr: u32) -> Vec<(usize, f64)> {
    let x = super::synth::phrase(sr).signal;
    let mut rows = Vec::new();
    for voices in [0usize, 1, 4, 8] {
        let mut h = Harmonizer::new(sr, 8);
        let notes: Vec<(u8, u8)> = [43u8, 47, 50, 55, 59, 62, 67, 71][..voices].iter().map(|&n| (n, 100)).collect();
        h.set_notes(&notes);
        let mut l = vec![0.0; BLOCK];
        let mut r = vec![0.0; BLOCK];
        let started = Instant::now();
        for _ in 0..3 {
            for b in x.chunks(BLOCK) {
                h.process(b, &mut l[..b.len()], &mut r[..b.len()]);
                std::hint::black_box(&l);
            }
        }
        rows.push((voices, started.elapsed().as_nanos() as f64 / (3 * x.len()) as f64));
    }
    rows
}

/// [`bench_ns`] as report lines: share of a 128-frame callback, cost per voice.
pub fn bench(sr: u32) -> Vec<String> {
    let rows = bench_ns(sr);
    let base = rows[0].1;
    rows.iter()
        .map(|&(voices, ns)| {
            let per_voice = if voices > 0 { (ns - base) / voices as f64 } else { 0.0 };
            format!(
                "{voices} voices: {ns:.0} ns/frame = {:.2} % of the callback budget{}",
                ns / (1e9 / sr as f64) * 100.0,
                if voices > 0 { format!(", {per_voice:.0} ns/frame per voice") } else { " (detector + marks + lead)".into() }
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct T {
        #[command(flatten)]
        o: HarmonizeOpts,
    }

    fn opts(args: &[&str]) -> HarmonizeOpts {
        let mut v = vec!["harmonize"];
        v.extend_from_slice(args);
        T::try_parse_from(v).unwrap().o
    }

    /// A format-0 MIDI file at 120 bpm / 960 ppq holding `chords` for one second each.
    fn midi_file(chords: &[&[u8]]) -> Vec<u8> {
        let mut t = vec![0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20];
        for c in chords {
            for &n in *c {
                t.extend([0x00, 0x90, n, 40]);
            }
            // 1920 ticks = one second: VLQ 0x8F 0x00.
            t.extend([0x8F, 0x00, 0x80, c[0], 0]);
            for &n in &c[1..] {
                t.extend([0x00, 0x80, n, 0]);
            }
        }
        t.extend([0x00, 0xFF, 0x2F, 0x00]);
        let mut f = b"MThd".to_vec();
        f.extend(6u32.to_be_bytes());
        f.extend([0, 0, 0, 1, 0x03, 0xC0]);
        f.extend(b"MTrk");
        f.extend((t.len() as u32).to_be_bytes());
        f.extend(t);
        f
    }

    #[test]
    fn every_chord_source_renders_the_three_files_and_a_report() {
        let dir = std::env::temp_dir().join(format!("harmonize-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sr = 48_000;
        let voice = super::super::synth::phrase(sr).signal;
        let vocal = dir.join("vocal.wav");
        wav::write(&vocal, 1, sr, &voice).unwrap();
        let mid = dir.join("chords.mid");
        std::fs::write(&mid, midi_file(&[&[38, 50, 53, 57], &[41, 48, 53, 57], &[36, 48, 52, 55]])).unwrap();
        // Accompaniment: the same chords as tones.
        let acc = dir.join("acc.wav");
        let tones: Vec<f32> = (0..voice.len())
            .map(|i| {
                let t = i as f32 / sr as f32;
                let chord: &[u8] = if t < 1.25 { &[38, 50, 53, 57] } else { &[41, 48, 53, 57] };
                chord.iter().map(|&n| (std::f32::consts::TAU * super::super::note_hz(n as f32) * t).sin() * 0.05).sum()
            })
            .collect();
        wav::write(&acc, 1, sr, &tones).unwrap();
        let v = vocal.to_str().unwrap();
        let cases: Vec<(&str, Vec<String>)> = vec![
            ("midi", vec!["--midi".into(), mid.to_str().unwrap().into()]),
            ("midi-near", vec!["--midi".into(), mid.to_str().unwrap().into(), "--mapping".into(), "near-lead".into()]),
            ("chords", vec!["--chords".into(), "Dm F C".into(), "--bpm".into(), "120".into(), "--beats-per-chord".into(), "2".into()]),
            ("acc", vec!["--accompaniment".into(), acc.to_str().unwrap().into(), "--bpm".into(), "96".into(), "--beats-per-chord".into(), "2".into()]),
            ("auto", vec!["--auto".into()]),
            ("auto-key", vec!["--auto".into(), "--key".into(), "D minor".into(), "--no-lead".into()]),
        ];
        for (name, extra) in cases {
            let out = dir.join(name);
            let mut args = vec![v, "--out", out.to_str().unwrap()];
            args.extend(extra.iter().map(|s| s.as_str()));
            cmd_harmonize(&opts(&args)).unwrap_or_else(|e| panic!("{name}: {e}"));
            for f in ["before.wav", "after.wav", "harmonies-only.wav"] {
                let a = wav::read(&out.join(f)).unwrap();
                assert_eq!((a.channels, a.sample_rate, a.frames()), (2, sr, voice.len()), "{name} {f}");
                assert!(a.samples.iter().all(|s| s.abs() <= 0.9), "{name} {f}");
            }
            let h = wav::read(&out.join("harmonies-only.wav")).unwrap();
            assert!(analysis::rms(&h.samples) > 0.003, "{name}: harmonies are silent");
            let report = std::fs::read_to_string(out.join("report.txt")).unwrap();
            assert!(report.contains("Latency:  960 frames = 20.00 ms"), "{name}");
            assert!(report.contains("Pitch, all voices"), "{name}");
        }
        let chords = std::fs::read_to_string(dir.join("chords/report.txt")).unwrap();
        assert!(chords.contains("Dm") && chords.contains(" F") && chords.contains(" C"), "{chords}");
        let midi = std::fs::read_to_string(dir.join("midi/report.txt")).unwrap();
        assert!(midi.contains("Dm") && midi.contains("F") && midi.contains("C"), "{midi}");
        let acc = std::fs::read_to_string(dir.join("acc/report.txt")).unwrap();
        assert!(acc.contains("Dm") && acc.contains(" F"), "{acc}");
        // An unknown mapping and a missing source are errors, not panics.
        assert!(cmd_harmonize(&opts(&[v, "--out", dir.join("x").to_str().unwrap(), "--midi", mid.to_str().unwrap(), "--mapping", "x"])).is_err());
        assert!(cmd_harmonize(&opts(&[v, "--out", dir.join("y").to_str().unwrap()])).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn eight_voices_fit_into_the_callback_budget() {
        let rows = bench_ns(48_000);
        for r in bench(48_000) {
            println!("{r}");
        }
        // 128 frames at 48 kHz = 2.67 ms; 20.8 us per frame. A harmonizer with eight voices may
        // take a tenth of that in an optimised build. Debug/test builds only run the code.
        if !cfg!(debug_assertions) {
            let eight = rows.iter().find(|r| r.0 == 8).unwrap().1;
            assert!(eight < 2_083.0, "{eight} ns per frame");
        }
    }
}
