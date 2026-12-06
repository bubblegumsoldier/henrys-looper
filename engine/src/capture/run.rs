//! One recording, seen from the control thread: create the folder, hand the capture to the engine,
//! run the writer, collect section markers, and at the end either write `session.json` or - for a
//! run too short to be anything but a false start - move the folder to the Trash. Nothing is ever
//! unlinked: a discarded run can always be fetched back from the Trash.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use super::session::{
    self, Dropouts, Marker, OverrunDetail, OverrunMarker, SCORE_FILE, SESSION_FILE, SessionFile, TrackEntry, file_specs,
};
use super::writer::{self, Written};
use super::{CapturePort, CaptureSpec, Layout, Shared, capture_pair};
use crate::engine::frame::Channels;

/// Runs shorter than this are not kept (moved to the Trash). Everything longer is kept, whether
/// or not a take was recorded: playing through the monitor alone is a performance too.
pub const MIN_SECONDS: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// A score run: frame 0 is bar 1 of the first section.
    Score,
    /// Free play: frame 0 is the bar line the first take started in.
    Free,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Score => "score",
            Mode::Free => "free",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RunTrack {
    pub name: String,
    pub channels: Channels,
    pub latency_frames: u64,
}

/// Everything a recording needs to know when it starts.
#[derive(Clone, Debug)]
pub struct RunInfo {
    pub title: String,
    pub mode: Mode,
    /// The folder to create. Made unique (" (2)") if it exists already.
    pub folder: PathBuf,
    /// Local time of frame 0, `YYYY-MM-DD HH:MM:SS`.
    pub started_at: String,
    pub sample_rate: u32,
    pub bpm: f64,
    pub beats_per_bar: u32,
    pub beat_unit: u32,
    pub count_in_bars: u32,
    /// Absolute engine position of frame 0, and the bar index (zero-based) that position starts.
    pub start: u64,
    pub start_bar: u64,
    pub tracks: Vec<RunTrack>,
    pub dry: bool,
    /// Longest block the engine is called with.
    pub max_block: usize,
    pub score_yaml: Option<String>,
    pub score_path: Option<String>,
    /// Runs shorter than this are moved to the Trash.
    pub min_seconds: f64,
    /// Where a discarded run goes: `~/.Trash` in the app, a scratch folder in tests. `None`, or
    /// a trash that is not there or cannot take the folder (another volume), leaves the folder
    /// where it is - a discarded run is never deleted.
    pub trash: Option<PathBuf>,
    /// Seconds the queue to the writer holds; [`super::QUEUE_SECONDS`] in the app.
    pub queue_seconds: f64,
}

/// Overrun markers kept per run. A machine that overruns all the time does not need ten thousand
/// entries to say so; the count in `dropouts` keeps going.
pub const MAX_OVERRUN_MARKERS: usize = 1000;

/// What the control thread adds while the run goes on.
#[derive(Debug, Default)]
struct RunMeta {
    markers: Vec<Marker>,
    overruns: Vec<OverrunMarker>,
    engine_dropouts: u64,
    notes: Vec<String>,
}

/// How a recording ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub folder: PathBuf,
    /// Folder name without its parent.
    pub name: String,
    /// False when the run was too short to keep.
    pub kept: bool,
    /// Why it was not kept.
    pub reason: Option<String>,
    /// Where a discarded run's folder went: its path in the Trash. `None` for a kept run, and
    /// for a discarded one that could not be moved and is still at `folder`.
    pub trashed: Option<PathBuf>,
    pub frames: u64,
    pub seconds: f64,
    pub bytes: u64,
    pub dropouts: Dropouts,
    /// A disk error, if one happened. The files are as complete as the disk allowed.
    pub error: Option<String>,
}

pub struct Recording {
    folder: PathBuf,
    name: String,
    start: u64,
    start_bar: u64,
    sample_rate: u32,
    shared: Arc<Shared>,
    meta: Arc<Mutex<RunMeta>>,
    thread: Option<JoinHandle<Outcome>>,
    outcome: Option<Outcome>,
}

/// `folder`, or `folder (2)`, `folder (3)` ... - the first that does not exist yet.
fn unique(folder: &Path) -> PathBuf {
    if !folder.exists() {
        return folder.to_path_buf();
    }
    let base = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let parent = folder.parent().map(Path::to_path_buf).unwrap_or_default();
    (2..)
        .map(|n| parent.join(format!("{base} ({n})")))
        .find(|p| !p.exists())
        .expect("an unused name")
}

impl Recording {
    /// Create the folder, build the capture and hand it to the engine, start the writer.
    pub fn start(info: RunInfo, port: &mut CapturePort) -> Result<Recording, String> {
        let folder = unique(&info.folder);
        std::fs::create_dir_all(&folder)
            .map_err(|e| format!("Cannot create the recording folder \"{}\": {e}", folder.display()))?;
        let layout = Layout {
            tracks: info.tracks.iter().map(|t| t.channels).collect(),
            dry: info.dry,
        };
        let names: Vec<String> = info.tracks.iter().map(|t| t.name.clone()).collect();
        let specs = file_specs(&layout, &names);
        let max_latency = info.tracks.iter().map(|t| t.latency_frames).max().unwrap_or(0);
        let (capture, reader) = capture_pair(&CaptureSpec {
            start: info.start,
            layout: layout.clone(),
            sample_rate: info.sample_rate,
            max_block: info.max_block,
            max_latency,
            queue_seconds: info.queue_seconds,
        });
        let shared = Arc::clone(capture.shared());
        if let Err(e) = port.install(capture) {
            let _ = std::fs::remove_dir(&folder);
            return Err(e);
        }
        let meta = Arc::new(Mutex::new(RunMeta::default()));
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let thread = {
            let folder = folder.clone();
            let meta = Arc::clone(&meta);
            let shared = Arc::clone(&shared);
            let info = info.clone();
            std::thread::Builder::new()
                .name("looper-recorder".into())
                .spawn(move || {
                    // Deliberately left at the default class: a utility class would let macOS
                    // throttle its writes behind a sampler streaming from the same disk, and the
                    // queue would overflow into gaps. It cannot preempt the audio thread either way.
                    let written = writer::write_all(reader, &folder, &specs);
                    finalize(&info, &folder, &written, &meta, &shared)
                })
                .map_err(|e| format!("The recorder thread did not start: {e}"))?
        };
        Ok(Recording {
            folder,
            name,
            start: info.start,
            start_bar: info.start_bar,
            sample_rate: info.sample_rate,
            shared,
            meta,
            thread: Some(thread),
            outcome: None,
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Absolute engine position of frame 0.
    pub fn start_pos(&self) -> u64 {
        self.start
    }

    /// End the capture at `pos` (an engine position), plus a tail until silence or at most a few
    /// seconds. A second call can only move the end earlier.
    pub fn stop(&self, pos: u64) {
        self.shared.request_stop(pos);
    }

    pub fn stopping(&self) -> bool {
        self.shared.stop_at().is_some()
    }

    /// Frames written so far.
    pub fn frames(&self) -> u64 {
        self.shared.frames()
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / self.sample_rate.max(1) as f64
    }

    pub fn overflows(&self) -> u64 {
        self.shared.overflows()
    }

    /// A section began at engine position `at`, bar index `at_bar` (zero-based, absolute).
    pub fn marker(&self, at: u64, at_bar: u64, section: &str, index: usize) {
        if at < self.start {
            return;
        }
        let frame = at - self.start;
        let marker = Marker {
            frame,
            seconds: frame as f64 / self.sample_rate.max(1) as f64,
            bar: at_bar.saturating_sub(self.start_bar) + 1,
            section: section.to_string(),
            index,
        };
        if let Ok(mut meta) = self.meta.lock()
            && meta.markers.last() != Some(&marker)
        {
            meta.markers.push(marker);
        }
    }

    /// An audio overrun at engine position `at`. Ignored before the run's frame 0.
    pub fn overrun(&self, at: u64, kind: &str, load_percent: f32, detail: OverrunDetail) {
        if at < self.start {
            return;
        }
        let frame = at - self.start;
        if let Ok(mut meta) = self.meta.lock()
            && meta.overruns.len() < MAX_OVERRUN_MARKERS
        {
            meta.overruns.push(OverrunMarker {
                frame,
                seconds: frame as f64 / self.sample_rate.max(1) as f64,
                kind: kind.to_string(),
                load_percent,
                block_ms: detail.block_ms,
                wake_gap_ms: detail.wake_gap_ms,
                cause: detail.cause,
            });
        }
    }

    /// Dropouts the engine counted (xruns, input FIFO trouble) since the run started.
    pub fn set_engine_dropouts(&self, count: u64) {
        if let Ok(mut meta) = self.meta.lock() {
            meta.engine_dropouts = count;
        }
    }

    pub fn note(&self, text: impl Into<String>) {
        if let Ok(mut meta) = self.meta.lock() {
            meta.notes.push(text.into());
        }
    }

    /// The outcome, once the writer is done. Non-blocking.
    pub fn poll(&mut self) -> Option<&Outcome> {
        if self.outcome.is_none()
            && self.thread.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(thread) = self.thread.take()
        {
            self.outcome = Some(thread.join().unwrap_or_else(|_| Outcome {
                folder: self.folder.clone(),
                name: self.name.clone(),
                kept: false,
                reason: None,
                trashed: None,
                frames: 0,
                seconds: 0.0,
                bytes: 0,
                dropouts: Dropouts::default(),
                error: Some("The recorder thread failed.".to_string()),
            }));
        }
        self.outcome.as_ref()
    }

    /// Block until the writer is done. For tests and for shutting the program down.
    pub fn wait(&mut self) -> Option<&Outcome> {
        if let Some(thread) = self.thread.take() {
            self.outcome = thread.join().ok();
        }
        self.outcome.as_ref()
    }
}

/// The end of a run, on the writer thread: keep it (score copy, `session.json`) or, when it is
/// shorter than `min_seconds`, move it to the Trash.
fn finalize(
    info: &RunInfo,
    folder: &Path,
    written: &Written,
    meta: &Mutex<RunMeta>,
    shared: &Shared,
) -> Outcome {
    let rate = info.sample_rate.max(1) as f64;
    let seconds = written.frames as f64 / rate;
    let meta = meta.lock().map(|m| RunMetaView::from(&*m)).unwrap_or_default();
    let dropouts = Dropouts {
        overflow_incidents: shared.overflows(),
        frames_filled_with_silence: shared.dropped(),
        late_live_frames: shared.late(),
        engine_dropouts: meta.engine_dropouts,
    };
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let reason = if seconds < info.min_seconds {
        Some(format!(
            "shorter than {} seconds",
            info.min_seconds.round() as u64
        ))
    } else {
        None
    };
    if let Some(reason) = reason {
        // The folder is this run's own (`unique` made it new at the start), so it moves as a
        // whole. Moved, never unlinked: whatever the rule got wrong can be fetched back.
        let trashed = info.trash.as_deref().and_then(|trash| move_to_trash(folder, trash).ok());
        return Outcome {
            folder: folder.to_path_buf(),
            name,
            kept: false,
            reason: Some(reason),
            trashed,
            frames: written.frames,
            seconds,
            bytes: 0,
            dropouts,
            error: written.error.clone(),
        };
    }
    let mut error = written.error.clone();
    let mut bytes = written.bytes;
    let score_copy = match &info.score_yaml {
        Some(yaml) => match std::fs::write(folder.join(SCORE_FILE), yaml) {
            Ok(()) => {
                bytes += yaml.len() as u64;
                Some(SCORE_FILE.to_string())
            }
            Err(e) => {
                error.get_or_insert_with(|| format!("{SCORE_FILE}: {e}"));
                None
            }
        },
        None => None,
    };
    // One MIDI file per track that sent its instrument anything.
    let mut midi_names: Vec<Option<String>> = vec![None; info.tracks.len()];
    for (t, track) in info.tracks.iter().enumerate() {
        let events: Vec<(u64, [u8; 3])> = written
            .midi
            .iter()
            .filter(|m| m.track as usize == t)
            .map(|m| (m.frame, m.msg))
            .collect();
        if events.is_empty() {
            continue;
        }
        let name = session::midi_file(t, &track.name);
        let data = super::smf::write(
            &events,
            info.sample_rate,
            info.bpm,
            info.beats_per_bar,
            info.beat_unit,
            &track.name,
        );
        match std::fs::write(folder.join(&name), &data) {
            Ok(()) => {
                bytes += data.len() as u64;
                midi_names[t] = Some(name);
            }
            Err(e) => {
                error.get_or_insert_with(|| format!("{name}: {e}"));
            }
        }
    }
    let file = SessionFile {
        format: session::FORMAT,
        version: session::VERSION,
        title: info.title.clone(),
        mode: info.mode.name().to_string(),
        started_at: info.started_at.clone(),
        sample_rate: info.sample_rate,
        bit_depth: super::wav::BITS,
        bpm: info.bpm,
        time_signature: format!("{}/{}", info.beats_per_bar, info.beat_unit),
        beats_per_bar: info.beats_per_bar,
        beat_unit: info.beat_unit,
        frames: written.frames,
        seconds,
        bar_one_frame: 0,
        engine_position: info.start,
        count_in_bars: info.count_in_bars,
        mix: session::MIX_FILE.to_string(),
        tracks: info
            .tracks
            .iter()
            .enumerate()
            .map(|(t, track)| TrackEntry {
                number: t + 1,
                name: track.name.clone(),
                input_channels: track.channels.count(),
                stem: session::stem_file(t, &track.name),
                dry: info.dry.then(|| session::dry_file(t, &track.name)),
                midi: midi_names[t].clone(),
                latency_frames: track.latency_frames,
            })
            .collect(),
        markers: meta.markers.clone(),
        overruns: meta.overruns.clone(),
        dropouts: dropouts.clone(),
        score_copy,
        score_path: info.score_path.clone(),
        notes: meta.notes.clone(),
        contents: session::Contents::default(),
    };
    match serde_json::to_string_pretty(&file) {
        Ok(json) => {
            let path = folder.join(SESSION_FILE);
            match std::fs::write(&path, &json) {
                Ok(()) => bytes += json.len() as u64,
                Err(e) => {
                    error.get_or_insert_with(|| format!("{SESSION_FILE}: {e}"));
                }
            }
        }
        Err(e) => {
            error.get_or_insert_with(|| format!("{SESSION_FILE}: {e}"));
        }
    }
    Outcome {
        folder: folder.to_path_buf(),
        name,
        kept: true,
        reason: None,
        trashed: None,
        frames: written.frames,
        seconds,
        bytes,
        dropouts,
        error,
    }
}

/// Move `folder` into the trash folder `trash` by renaming it: `<name>`, or `<name> 2`,
/// `<name> 3` ... if the Trash holds that name already - nothing in the Trash is replaced. Fails,
/// and leaves `folder` untouched, when `trash` is not a folder or the rename cannot be done (a
/// recording folder on another volume than the Trash): a plain rename never copies and deletes.
pub fn move_to_trash(folder: &Path, trash: &Path) -> Result<PathBuf, String> {
    if !trash.is_dir() {
        return Err(format!("no Trash at \"{}\"", trash.display()));
    }
    let name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| format!("\"{}\" has no name", folder.display()))?;
    let mut n = 1;
    loop {
        let target = if n == 1 {
            trash.join(&name)
        } else {
            trash.join(format!("{name} {n}"))
        };
        // `symlink_metadata`: a dangling link in the Trash is still something not to replace.
        if std::fs::symlink_metadata(&target).is_err() {
            return std::fs::rename(folder, &target)
                .map(|()| target)
                .map_err(|e| format!("cannot move \"{}\" to the Trash: {e}", folder.display()));
        }
        n += 1;
        if n > 10_000 {
            return Err("the Trash holds too many folders of that name".to_string());
        }
    }
}

/// A copy of [`RunMeta`] taken under the lock, plus the counters of the capture itself.
#[derive(Debug, Default)]
struct RunMetaView {
    markers: Vec<Marker>,
    overruns: Vec<OverrunMarker>,
    engine_dropouts: u64,
    notes: Vec<String>,
}

impl From<&RunMeta> for RunMetaView {
    fn from(m: &RunMeta) -> Self {
        Self {
            markers: m.markers.clone(),
            overruns: m.overruns.clone(),
            engine_dropouts: m.engine_dropouts,
            notes: m.notes.clone(),
        }
    }
}

/// What happened at one turn of the runner, as far as a recording cares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectionEvent {
    /// A section began at engine position `at`, absolute bar index `at_bar`.
    Section {
        at: u64,
        at_bar: u64,
        index: usize,
        id: String,
    },
    /// The last section ended at `at`; the score is over.
    End { at: u64 },
}

/// Watches the runner across one `tick` and says when an armed change took effect - the moment a
/// marker belongs in the recording. The runner itself only keeps the sentence; this keeps the
/// sample position and the bar.
#[derive(Clone, Debug, Default)]
pub struct SectionWatch {
    armed: Option<(u64, u64)>,
}

impl SectionWatch {
    /// Call right before `runner.tick(pos)`.
    pub fn before(&mut self, runner: &crate::engine::runner::Runner) {
        self.armed = runner.armed_at();
    }

    /// Call right after `runner.tick(pos)`.
    pub fn after(
        &mut self,
        runner: &crate::engine::runner::Runner,
        pos: u64,
    ) -> Option<SectionEvent> {
        use crate::engine::runner::Phase;
        let (at, at_bar) = self.armed.take()?;
        if pos < at || runner.armed_at() == Some((at, at_bar)) {
            return None;
        }
        match runner.phase() {
            Phase::Finished => Some(SectionEvent::End { at }),
            Phase::Running => {
                let index = runner.view(pos).section?;
                let id = runner.section_ids().get(index)?.to_string();
                Some(SectionEvent::Section {
                    at,
                    at_bar,
                    index,
                    id,
                })
            }
            _ => None,
        }
    }
}
