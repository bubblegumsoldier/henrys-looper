//! Browser-only: realistic engine states for the design previews (`dev/preview.html`). The song is
//! the invented "Evening Song" fixture (`fixtures/evening-song.yaml`, compiled by the real engine
//! into `fixtures/evening-song.parse.json`). Never part of the app bundle.

import { FX_SLOT_ORDER } from "../mixer/fxModel";
import { IDLE_STATUS, type FxStatus, type LooperStatus, type LooperTrackStatus, type ParseOutcome } from "../types";
import parsed from "./fixtures/evening-song.parse.json";

export const EVENING_PARSE = parsed as unknown as ParseOutcome;

export function fx(on: string[] = [], bypass = false): FxStatus {
  return {
    bypass,
    preset: "custom",
    preset_label: "Custom",
    letters: FX_SLOT_ORDER.map((n) => (on.includes(n) ? n[0].toUpperCase() : "-")).join(""),
    effects: FX_SLOT_ORDER.map((name) => ({ name, label: name, on: on.includes(name) })),
    latency_frames: 0,
    latency_ms: 0,
    octaver_dry: 1,
    octaver_sub: 0,
    octaver_tone_hz: 8000,
    octaver_drive: 0,
    high_pass_hz: 80,
    bands: [
      { index: 0, number: 1, kind: "peak", hz: 300, q: 1, gain_db: -2 },
      { index: 1, number: 2, kind: "peak", hz: 3000, q: 0.9, gain_db: 3 },
      { index: 2, number: 3, kind: "high_shelf", hz: 8000, q: 0.7, gain_db: 1.5 },
    ],
    comp_threshold_db: -18,
    comp_ratio: 3,
    comp_attack_ms: 12,
    comp_release_ms: 180,
    comp_knee_db: 8,
    comp_makeup_db: 2,
    comp_reduction_db: -3,
    delay_note: "dotted_eighth",
    delay_note_label: "1/8.",
    delay_samples: 22500,
    delay_ms: 468,
    delay_feedback: 0.3,
    delay_mix: 0.22,
    reverb_size: 0.62,
    reverb_damping: 0.45,
    reverb_mix: 0.18,
  } as unknown as FxStatus;
}

type TrackPatch = Partial<LooperTrackStatus> & { name: string };

function track(index: number, p: TrackPatch): LooperTrackStatus {
  const layers = (p.layers ?? []).map((l, n) => ({ ...l, index: n, number: n + 1 }));
  const input = p.input_channels ?? [p.input_channel ?? 1];
  return {
    index,
    input_channel: input[0],
    input_channels: input,
    channels: 1,
    channels_label: "mono",
    pan: 0,
    bus_main: true,
    bus_monitor: true,
    monitor_bus_main: false,
    monitor_bus_monitor: true,
    latency_frames: 312,
    latency_ms: 6.5,
    latency_measured: 312,
    latency_trim: 0,
    latency_inherited: false,
    state: "playing",
    state_label: "",
    monitor: false,
    playing: true,
    loop_samples: 480000,
    loop_seconds: 10,
    filled_samples: 0,
    take_bar: 0,
    loop_bars: 4,
    input_peak: 0.3,
    input_dbfs: -10,
    input_peaks: [0.3],
    output_peak: 0.5,
    output_dbfs: -6,
    output_peaks: [0.5, 0.45],
    pending_kind: null,
    pending_label: null,
    pending_bars: 0,
    pending_beats: 0,
    latched: false,
    fx: fx(["comp", "reverb"]),
    gain: 1,
    gain_db: 0,
    muted: false,
    soloed: false,
    strip_peaks: [0.4, 0.38],
    strip_peak: 0.4,
    ...p,
    layers,
  } as LooperTrackStatus;
}

const L = (n: number, muted = false) => Array.from({ length: n }, () => ({ index: 0, number: 0, muted, gain: 1 }));

/** Six tracks in the states of the mockup (design/concepts/manuscript-v3/live.html). */
export function songTracks(): LooperTrackStatus[] {
  return [
    track(0, { name: "guitar", input_channels: [2], state: "playing", layers: L(1), fx: fx(["comp", "reverb"]), input_peaks: [0.28], output_peaks: [0.62, 0.6] }),
    track(1, { name: "voice", input_channels: [1], state: "recording", playing: false, monitor: true, layers: [], loop_samples: 0, loop_seconds: 0, loop_bars: 0, take_bar: 3, input_peaks: [0.78], output_peaks: [0.06, 0.06] }),
    track(2, { name: "choir", input_channels: [1], state: "overdub", layers: L(3), take_bar: 3, fx: fx(["delay", "reverb"]), input_peaks: [0.5], output_peaks: [0.55, 0.5] }),
    track(3, { name: "bass", input_channels: [2], state: "playing", layers: L(1), pending_kind: "stop", pending_label: "", pending_bars: 0, pending_beats: 3, input_peaks: [0.1], output_peaks: [0.6, 0.6] }),
    track(4, { name: "perc", input_channels: [2], state: "playing", layers: L(2), muted: true, input_peaks: [0.05], output_peaks: [0, 0] }),
    track(5, { name: "drums", input_channels: [2], state: "playing", monitor: true, instrument: true, instrument_loaded: true, midi_loop: true, layers: [{ index: 0, number: 1, muted: false, gain: 1, notes: 38 }], grid: "1/16", transpose: 0, input_peaks: [0.4], output_peaks: [0.7, 0.66] }),
  ];
}

/** Free looping, three tracks, clock running, a take armed. */
export function freeTracks(): LooperTrackStatus[] {
  return [
    track(0, { name: "guitar", input_channels: [2], state: "playing", layers: L(2), loop_bars: 4 }),
    track(1, { name: "voice", input_channels: [1], state: "armed", playing: false, monitor: true, layers: [], loop_samples: 0, loop_seconds: 0, loop_bars: 0, pending_kind: "record", pending_label: "", pending_bars: 1, pending_beats: 2 }),
    track(2, { name: "keys", input_channels: [3, 4], channels: 2, channels_label: "stereo", state: "empty", playing: false, layers: [], loop_samples: 0, loop_seconds: 0, loop_bars: 0, fx: fx([]) }),
  ];
}

const buses = [
  { id: "main", label: "Main", channel: 1, width: 2, channel_label: "1-2", gain: 1, peak: 0.6, dbfs: -4.4, peaks: [0.6, 0.58], has_click: false },
  { id: "monitor", label: "Monitor", channel: 3, width: 2, channel_label: "3-4", gain: 0.8, peak: 0.5, dbfs: -6, peaks: [0.5, 0.5], has_click: true },
];

export function baseStatus(): LooperStatus {
  return {
    ...IDLE_STATUS,
    running: true,
    ready: true,
    transport: true,
    bpm: 96,
    beats_per_bar: 4,
    beat_unit: 4,
    bars: 4,
    bar: 31,
    beat: 2,
    beat_offset: 6000,
    samples_per_beat: 30000,
    loop_samples: 480000,
    loop_seconds: 10,
    quantize: "bar",
    sample_rate: 48000,
    latency_frames: 312,
    click: true,
    click_gain: 1,
    click_open: true,
    monitor_gain: 1,
    output_peak: 0.6,
    output_dbfs: -4.4,
    output_peaks: [0.6, 0.58],
    buses: buses as LooperStatus["buses"],
    output_channels: 4,
    outputs: [1, 2, 3, 4].map((c) => ({ channel: c, peak: 0.5, dbfs: -6, reduction_db: 0, buses: c < 3 ? "Main" : "Monitor" })),
    load: { avg_percent: 23, peak_percent: 41, plugin_percent: 4, overruns: 0, late_blocks: 0, late_wakeups: 0, driver_overloads: 0, last_overrun: null } as LooperStatus["load"],
    tracks: songTracks(),
  };
}

/** Bar 31 beat 2 of 56: Chorus 2, bar 3 of 8, pass 1, Release armed to Bridge. */
export function songStatus(opts: { armed?: boolean; bar?: number; section?: number; phase?: string } = {}): LooperStatus {
  const s = baseStatus();
  const section = opts.section ?? 4;
  const score = EVENING_PARSE.score!;
  const sec = score.sections[section];
  const armed = opts.armed ?? true;
  return {
    ...s,
    score: {
      title: score.title,
      phase: (opts.phase ?? "running") as "running",
      phase_label: "",
      section,
      section_id: sec.id,
      section_count: score.sections.length,
      bars_total: sec.bars,
      bar: opts.bar ?? 3,
      beat: 2,
      pass: 1,
      tracks: score.tracks.map((t, index) => ({ index, name: t.name, state: sec.tracks[t.name], label: "" })),
      armed: armed
        ? { label: score.sections[section + 1]?.id ?? "End", section: section + 1, bars: 5, beats: 3, count_in: false, text: "" }
        : null,
      count_in: 1,
    },
  };
}

export function freeStatus(): LooperStatus {
  return { ...baseStatus(), bar: 3, beat: 2, quantize: "loop", tracks: freeTracks() };
}
