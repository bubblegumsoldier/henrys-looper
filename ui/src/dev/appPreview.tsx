//! Browser-only preview of the whole app with a mocked engine, for design screenshots and checks
//! without a device and without making a sound (`dev/preview.html`, `design/redesign-shots/shoot.sh`).
//! Never part of the app bundle: vite builds only `index.html`.
//!
//! URL parameters:
//!   view=live|arrangement|setup   page=audio|tracks|midi|plugins|recording|general (with view=setup)
//!   theme=light|night             scenario=song|free|idle|countin|finished|empty|noscore
//!   zoom=0.1|0.5|1                sheet=1 (sheet beside the stage)   detail=<track> (track drawer)
//!   tab=grid|text|sheet|mixer     learn=1 (MIDI learn)               engine=1 (engine panel)
//!   animate=1                     (the clock runs: for checking redraw cost, not for screenshots)
//!   window=sheet                  the sheet in a window of its own (the stage screen); with it:
//!                                 scale=<factor> (A−/A+), idle=1 (controls fade out as without mouse)
//!   popped=1                      the main window while the sheet is in its own window

import { readFileSync } from "./previewText";
import { EVENING_PARSE, freeStatus, songStatus, baseStatus } from "./previewState";
import type { LooperStatus } from "../types";

const q = new URLSearchParams(location.search);
const MIXER_KEY = "looper.mixer";

// Errors end up in the DOM, where `chrome --dump-dom` can read them (shoot.sh check).
const errors: string[] = [];
function noteError(text: string): void {
  errors.push(text);
  let box = document.getElementById("preview-errors");
  if (!box) {
    box = document.createElement("pre");
    box.id = "preview-errors";
    box.style.display = "none";
    document.body.appendChild(box);
  }
  box.textContent = errors.join("\n");
}
window.addEventListener("error", (e) => noteError(`error: ${e.message}`));
window.addEventListener("unhandledrejection", (e) => noteError(`rejection: ${String((e.reason as Error)?.message ?? e.reason)}`));
const consoleError = console.error.bind(console);
console.error = (...args: unknown[]) => {
  noteError(`console: ${args.map(String).join(" ").slice(0, 400)}`);
  consoleError(...args);
};
const view = q.get("view") ?? "live";
const theme = q.get("theme") ?? "light";
const scenario = q.get("scenario") ?? "song";

// The development frame ("DEV TEST BUILD") is for `tauri dev`, not for design screenshots.
(window as unknown as { __LOOPER_PREVIEW__: boolean }).__LOOPER_PREVIEW__ = true;
// Headless Chrome may take the picture in the middle of an entry animation (a drawer fading in):
// for still pictures, entry animations end at once. `animate=1` keeps them.
if (q.get("animate") !== "1") {
  const still = document.createElement("style");
  still.textContent = ".drawer, .popover, .ticker, .chord { animation: none !important; }";
  document.head.appendChild(still);
}
// Headless Chrome takes the picture before a smooth scroll has moved: scroll at once here.
{
  const plain = Element.prototype.scrollTo as (this: Element, o?: ScrollToOptions | number, y?: number) => void;
  Element.prototype.scrollTo = function (this: Element, o?: ScrollToOptions | number, y?: number) {
    if (typeof o === "object" && o) plain.call(this, { ...o, behavior: "instant" as ScrollBehavior });
    else plain.call(this, o as number, y as number);
  } as typeof Element.prototype.scrollTo;
}

// --- what the app finds in localStorage when it starts ----------------------------------------
localStorage.clear();
localStorage.setItem("looper.mode", view === "arrangement" ? "arrangement" : "live");
localStorage.setItem("looper.theme", theme === "night" ? "night" : "light");
if (q.get("zoom")) localStorage.setItem("live.timelineZoom", q.get("zoom")!);
const tab = q.get("tab");
if (tab === "mixer") localStorage.setItem(MIXER_KEY, JSON.stringify({ open: true, full: false }));
else if (tab) localStorage.setItem("arr.view", JSON.stringify(tab));
localStorage.setItem("live.sheet", JSON.stringify({ open: q.get("sheet") === "1", width: 0.4, fontSize: 22 }));
// The sheet window keeps its own theme (Night unless it says otherwise) and its own text size.
if (q.get("theme")) localStorage.setItem("sheetWindow.theme", theme === "night" ? "night" : "light");
if (q.get("scale")) localStorage.setItem("sheetWindow.scale", q.get("scale")!);
// Still pictures with the controls on show, unless the fade-out is what is looked at.
(window as unknown as { __STAGE_IDLE_MS__: number }).__STAGE_IDLE_MS__ = q.get("idle") === "1" ? 300 : 1e9;
(window as unknown as { __STAGE_FULLSCREEN__: boolean }).__STAGE_FULLSCREEN__ = q.get("full") === "1";
const sheetWindow = q.get("window") === "sheet";
const withScore = scenario !== "free" && scenario !== "noscore" && scenario !== "empty";
if (withScore) {
  const text = readFileSync();
  localStorage.setItem("looper.yaml", text);
  localStorage.setItem("looper.file", JSON.stringify({ path: "/Songs/Evening Song.yaml", name: "Evening Song.yaml", savedText: text }));
}

// --- the engine as the app sees it ----------------------------------------------------------
function statusFor(): LooperStatus {
  switch (scenario) {
    case "free":
      return freeStatus();
    case "noscore":
      return { ...freeStatus(), transport: false, bar: 1, beat: 1, tracks: freeStatus().tracks.map((t) => ({ ...t, pending_kind: null, state: t.state === "armed" ? "empty" : t.state })) };
    case "empty":
      return { ...baseStatus(), transport: false, bar: 1, beat: 1, tracks: [] };
    case "idle":
      return { ...songStatus({ phase: "idle", armed: false }), transport: false, bar: 1, beat: 1, score: { ...songStatus().score!, phase: "idle", section: null, bar: 0, beat: 0, armed: null } };
    case "countin":
      return { ...songStatus(), score: { ...songStatus().score!, phase: "count_in", section: null, bar: 0, armed: { label: "Intro", section: 0, bars: 0, beats: 3, count_in: true, text: "" } } };
    case "finished":
      return { ...songStatus(), transport: false, score: { ...songStatus().score!, phase: "finished", section: null, armed: null } };
    case "waiting":
      return songStatus({ armed: false });
    default:
      return songStatus();
  }
}

type Call = { cmd: string; args: Record<string, unknown> };
const calls: Call[] = [];
const unknown = new Set<string>();
const listeners = new Map<string, number[]>();
const callbacks = new Map<number, (e: unknown) => void>();
let nextId = 1;

const engineState = { phase: "running", message: null, missing: null, alternative: null, permission: false, restart_needed: false, autostart: true };
const midiView = {
  connected: true,
  port: "Pad Controller",
  device: "pad-controller",
  path: "/profiles/pad-controller.yaml",
  dirty: false,
  learning: q.get("learn") === "1" ? "track.2.record" : null,
  learning_label: q.get("learn") === "1" ? "Voice · Record" : null,
  bindings: [
    { id: "b1", short: "Note 36", channel: 1, kind: "note", number: 36, address: "track.1.record", resolved_address: "track.1.record", label: "Guitar · Record", describe: "Note 36 · ch 1", from_score: false, device: "pad-controller", control: "trigger", mode: null, modes: [], takeover: null, min: null, max: null, range_min: null, range_max: null, state: "active", state_note: null },
    { id: "b2", short: "Note 37", channel: 1, kind: "note", number: 37, address: "track.2.record", resolved_address: "track.2.record", label: "Voice · Record", describe: "Note 37 · ch 1", from_score: false, device: "pad-controller", control: "trigger", mode: null, modes: [], takeover: null, min: null, max: null, range_min: null, range_max: null, state: "active", state_note: null },
    { id: "b3", short: "CC 64", channel: 1, kind: "cc", number: 64, address: "transport.next", resolved_address: "transport.next", label: "Release", describe: "CC 64 · ch 1", from_score: false, device: "pad-controller", control: "trigger", mode: null, modes: [], takeover: null, min: null, max: null, range_min: null, range_max: null, state: "active", state_note: null },
  ],
  devices: [
    { device: "pad-controller", name: "Pad Controller", path: "/profiles/pad-controller.yaml", state: "connected", connected: true, port: "Pad Controller", bindings: 3, active: 3, inactive: 0, error: null, unsaved: false, summary: "connected - 3 bindings active", last_seen: Date.now() },
    { device: "foot-switch", name: "Foot Switch", path: "/profiles/foot-switch.yaml", state: "missing", connected: false, port: null, bindings: 2, active: 0, inactive: 2, error: null, unsaved: false, summary: "not plugged in - 2 bindings inactive", last_seen: Date.now() - 86400000 },
  ],
  ports: [{ name: "Pad Controller", open: true, device: "pad-controller" }],
  dir: "/profiles",
  session: { running: true, tracks: ["guitar", "voice", "choir", "bass", "perc", "drums"], sections: 8 },
  notes: [],
  message: null,
  save_error: null,
  dropped: 0,
};

const rack = {
  supported: true,
  engine_running: true,
  sample_rate: 48000,
  max_slots: 8,
  slots: [
    { target: "track.1", slot: 0, plugin_id: "vst3:Room Reverb", name: "Room Reverb", vendor: "Example Audio", format: "vst3", bypass: false, latency: 0, has_editor: true, editor_open: false, active: true, blocks: 100, peak: 0.2, cpu_us: 40, error: null, bypass_address: "track.guitar.insert.1.bypass", track: "guitar", before: null },
  ],
  parked: [],
};

const catalog = {
  supported: true,
  cache_path: "/cache/plugins.json",
  plugins: [
    { id: "vst3:Room Reverb", name: "Room Reverb", vendor: "Example Audio", format: "vst3", category: "Fx|Reverb", path: "/Plug-Ins/VST3/Room Reverb.vst3", instrument: false, version: "1.2.0", status: "ok", error: null },
    { id: "au:Tape Echo", name: "Tape Echo", vendor: "Example Audio", format: "au", category: "Effect", path: "/Plug-Ins/Components/Tape Echo.component", instrument: false, version: "2.0.1", status: "ok", error: null },
    { id: "vst3:Little Organ", name: "Little Organ", vendor: "Example Instruments", format: "vst3", category: "Instrument|Synth", path: "/Plug-Ins/VST3/Little Organ.vst3", instrument: true, version: "0.9", status: "ok", error: null },
  ],
};

function engineInfo() {
  return {
    host: "coreaudio", input_device: "Studio Interface", output_device: "Studio Interface", input_channels: 4, output_channels: 4,
    input_format: "f32", output_format: "f32", sample_rate: 48000, buffer_frames: 128, driver_input_frames: 128, driver_output_frames: 128,
    bpm: 96, beats_per_bar: 4, beat_unit: 4, samples_per_beat: 30000, bars: 4, loop_samples: 480000, loop_seconds: 10, latency_frames: 312, latency_ms: 6.5,
    layer_capacity: 8, max_layers: 8, max_tracks: 8, memory_mb: 512, tracks: [],
  };
}

const devices = {
  asio_built: false,
  hosts: [
    {
      name: "coreaudio",
      error: null,
      default_input: "Studio Interface",
      default_output: "Studio Interface",
      devices: [
        { name: "Studio Interface", input: true, output: true, input_configs: [{ channels: 4, min_sample_rate: 44100, max_sample_rate: 96000, sample_format: "f32", min_buffer_frames: 32, max_buffer_frames: 1024 }], output_configs: [{ channels: 4, min_sample_rate: 44100, max_sample_rate: 96000, sample_format: "f32", min_buffer_frames: 32, max_buffer_frames: 1024 }], note: null },
        { name: "Built-in Microphone", input: true, output: false, input_configs: [{ channels: 1, min_sample_rate: 44100, max_sample_rate: 48000, sample_format: "f32", min_buffer_frames: 64, max_buffer_frames: 1024 }], output_configs: [], note: null },
        { name: "Built-in Speakers", input: false, output: true, input_configs: [], output_configs: [{ channels: 2, min_sample_rate: 44100, max_sample_rate: 48000, sample_format: "f32", min_buffer_frames: 64, max_buffer_frames: 1024 }], note: null },
      ],
    },
  ],
};

function answer(cmd: string, args: Record<string, unknown>): unknown {
  const parse = EVENING_PARSE;
  switch (cmd) {
    case "plugin:event|listen": {
      const id = nextId++;
      const ev = String(args.event);
      listeners.set(ev, [...(listeners.get(ev) ?? []), args.handler as number]);
      return id;
    }
    case "plugin:event|unlisten":
      return null;
    case "app_info":
      return { version: "preview", log_path: "/tmp/looper.log", logging: false, asio_built: false, max_tracks: 8, max_layers: 8 };
    case "engine_state":
      return engineState;
    case "engine_info":
    case "engine_start":
    case "engine_ensure":
    case "engine_restart":
    case "engine_configure":
      return engineInfo();
    case "list_devices":
      return devices;
    case "score_compile":
      return { ok: true, score: parse.score, errors: [] };
    case "score_parse":
      return parse;
    case "score_render":
      return { ok: true, yaml: readFileSync(), doc: parse.doc, score: parse.score, locations: parse.locations, errors: [], notes: [] };
    case "score_load":
      return { score: parse.score, message: "Loaded.", engine: null };
    case "score_files_info":
      return { default_dir: "/Songs", recent: [{ path: "/Songs/Evening Song.yaml", name: "Evening Song.yaml", exists: true }, { path: "/Songs/Morning Loop.yaml", name: "Morning Loop.yaml", exists: true }] };
    case "score_file_peek":
      return readFileSync();
    case "mixer_state":
      return null;
    case "mixer_take":
      return {};
    case "midi_state":
    case "midi_ports":
    case "midi_learn":
    case "midi_edit":
    case "midi_unbind":
    case "midi_open":
    case "midi_close":
    case "midi_save":
    case "midi_profile":
      return midiView;
    case "plugin_catalog":
    case "plugin_scan":
      return catalog;
    case "plugin_params":
      return [];
    case "instrument_rack":
    case "instrument_set":
    case "instrument_copy":
    case "instrument_editor":
      return { supported: true, engine_running: true, instruments: [{ track: "drums", index: 5, plugin_id: "vst3:Little Organ", name: "Little Organ", vendor: "Example Instruments", format: "vst3", latency: 0, has_editor: true, editor_open: false, active: true, blocks: 0, peak: 0.4, cpu_us: 120, error: null }] };
    case "recording_settings":
    case "recording_set":
      return { enabled: true, dry: false, folder: "/Recordings", default_folder: true, free_bytes: 182e9, low_space: false };
    case "recording_list":
    case "recording_delete":
      return [
        { name: "2026-12-05 Evening Song.wav", path: "/Recordings/2026-12-05 Evening Song.wav", title: "Evening Song", started_at: "2026-12-05T20:14:00", seconds: 262, bytes: 98e6 },
        { name: "2026-12-04 Free loop.wav", path: "/Recordings/2026-12-04 Free loop.wav", title: "Free loop", started_at: "2026-12-04T19:02:00", seconds: 131, bytes: 49e6 },
      ];
    case "recording_state":
      return null;
    case "sheet_window_is_open":
      return q.get("popped") === "1" || sheetWindow;
    case "sheet_current": {
      const score = parse.score;
      if (!score || !withScore) return null;
      return {
        seq: 1,
        data: {
          title: score.title,
          sheet: score.sheet ?? null,
          sections: score.sections.map((s: { bars: number; autorelease: boolean }) => ({ bars: s.bars, autorelease: s.autorelease })),
        },
      };
    }
    case "sheet_publish":
    case "sheet_window_open":
    case "sheet_window_close":
    case "sheet_window_toggle":
    case "sheet_window_focus_main":
      return null;
    case "sheet_window_fullscreen":
      return false;
    default:
      if (cmd.startsWith("plugin_")) return rack;
      unknown.add(cmd);
      return null;
  }
}

declare global {
  interface Window {
    __previewCalls?: Call[];
    __previewUnknown?: Set<string>;
    __emit?: (event: string, payload: unknown) => void;
  }
}

window.__previewCalls = calls;
window.__previewUnknown = unknown;
(window as unknown as { __TAURI_INTERNALS__: unknown }).__TAURI_INTERNALS__ = {
  transformCallback: (cb: (e: unknown) => void) => {
    const id = nextId++;
    callbacks.set(id, cb);
    return id;
  },
  unregisterCallback: () => undefined,
  invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
    calls.push({ cmd, args });
    return answer(cmd, args);
  },
  metadata: sheetWindow
    ? { currentWindow: { label: "sheet" }, currentWebview: { label: "sheet", windowLabel: "sheet" } }
    : { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
};
(window as unknown as { __TAURI_EVENT_PLUGIN_INTERNALS__: unknown }).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };

window.__emit = (event, payload) => {
  for (const handler of listeners.get(event) ?? []) callbacks.get(handler)?.({ event, id: 0, payload });
};

// --- start the real app ------------------------------------------------------------------------
const status = statusFor();
const { pushStatus } = await import("../status");
pushStatus(status);
await import("../main");

// The bridge listens a moment after the first render; keep the status coming like the engine does.
let tick = 0;
window.setInterval(() => {
  if (q.get("animate") === "1") {
    tick++;
    const s = statusFor();
    const beats = 30 * 4 + 1 + tick / 5;
    s.bar = Math.floor(beats / 4) + 1;
    s.beat = (Math.floor(beats) % 4) + 1;
    s.beat_offset = (beats % 1) * s.samples_per_beat;
    window.__emit?.("looper://status", s);
  } else {
    window.__emit?.("looper://status", status);
  }
}, 50);

const autopilotDetail: Record<string, unknown> = {};
if (q.get("detail") !== null) autopilotDetail.track = Number(q.get("detail"));
if (view === "setup") autopilotDetail.setup = q.get("page") ?? "audio";
if (q.get("engine") === "1") autopilotDetail.engine = true;
if (Object.keys(autopilotDetail).length > 0) {
  window.setTimeout(() => window.dispatchEvent(new CustomEvent("looper-autopilot", { detail: { do: "ui", detail: autopilotDetail } })), 300);
}
if (q.get("learn") === "1") {
  const { setLearnMode } = await import("../midi/store");
  setLearnMode(true);
}
