//! The built-in harmonizer insert (`engine/src/harmonizer/insert.rs`) as the panel sees it: its
//! parameters - normalised 0..1 on the wire like every plugin's, ids stable because MIDI addresses
//! name them - their display, and the keyboard choice. Pure functions, tested without a window.

import type { MidiInput, SlotView } from "../plugins/types";

export const HARMONIZER_ID = "builtin:harmonizer";

export const isHarmonizer = (s: Pick<SlotView, "plugin_id">): boolean => s.plugin_id === HARMONIZER_ID;

/** `track.3` -> 2 (0-based); `null` for a bus. */
export function trackOfTarget(target: string): number | null {
  const m = /^track\.(\d+)$/.exec(target);
  return m ? Number(m[1]) - 1 : null;
}

/** Parameter ids, as `harmonizer::insert::param`. */
export const HP = {
  mix: 0,
  lead: 1,
  voices: 2,
  tuning: 3,
  correct: 4,
  expression: 5,
  glide: 6,
  humanize: 7,
  lowBody: 8,
  voiceGain: 9,
  velocity: 10,
  harmonize: 11,
} as const;

export const VOICES = 8;
const GLIDE_MAX_MS = 300;
const GAIN_MIN_DB = -30;
const GAIN_MAX_DB = 6;

export type TuningChoice = "follow" | "a440" | "correct";

export const TUNINGS: { value: TuningChoice; label: string; norm: number; title: string }[] = [
  {
    value: "follow",
    label: "Follow singer",
    norm: 0,
    title: "The voices follow your own tuning and vibrato, so they never beat against you - also when you sing a little sharp or flat.",
  },
  {
    value: "a440",
    label: "Keys (A440)",
    norm: 0.5,
    title: "The voices sit exactly on the keyboard's notes (A = 440 Hz) - for singing to a piano or a backing track.",
  },
  {
    value: "correct",
    label: "Correct lead",
    norm: 1,
    title: "Your own voice is gently pulled to the note too, and the voices follow it. Your voice is then heard 20 ms later.",
  },
];

export type PlaceChoice = "input" | "playback";

/** Where it works: in front of the loop (printed, the default) or on the loop's playback. */
export const PLACES: { value: PlaceChoice; label: string; norm: number; title: string }[] = [
  {
    value: "input",
    label: "Input (recorded)",
    norm: 0,
    title: "In front of the looper: you hear your voice with the harmonies, and the loop records both. It plays them back without any key held.",
  },
  {
    value: "playback",
    label: "Playback (live keys)",
    norm: 1,
    title: "On what the track plays: the loop records your dry voice, and its playback is harmonized by the keys held while it plays.",
  },
];

export const placeOf = (norm: number): PlaceChoice => (norm >= 0.5 ? "playback" : "input");

export const tuningOf = (norm: number): TuningChoice => TUNINGS[Math.min(2, Math.max(0, Math.round(norm * 2)))].value;

const pct = (n: number) => `${Math.round(n * 100)} %`;

/** One knob of the panel: label, default (normalised) and the display of a normalised value. */
export interface KnobSpec {
  id: number;
  label: string;
  def: number;
  format: (n: number) => string;
  title: string;
}

export const voicesOf = (n: number) => 1 + Math.round(Math.min(1, Math.max(0, n)) * (VOICES - 1));
export const voicesNorm = (v: number) => (Math.min(VOICES, Math.max(1, v)) - 1) / (VOICES - 1);
const gainDb = (n: number) => GAIN_MIN_DB + n * (GAIN_MAX_DB - GAIN_MIN_DB);
const gainNorm = (db: number) => (db - GAIN_MIN_DB) / (GAIN_MAX_DB - GAIN_MIN_DB);

/** The knobs in panel order; Velocity curve is only shown under "More". Defaults = round 2's "D3 full", with all 8 voices. */
export const KNOBS: Record<"mix" | "voices" | "glide" | "expression" | "humanize" | "lowBody" | "voiceGain" | "correct" | "velocity", KnobSpec> = {
  mix: { id: HP.mix, label: "Mix", def: 0.5, format: pct, title: "0 % your voice only, 50 % both at full level, 100 % harmonies only" },
  voices: {
    id: HP.voices,
    label: "Voices",
    def: voicesNorm(VOICES),
    format: (n) => String(voicesOf(n)),
    title: "Most voices at once. Every key you hold sounds; hold more keys than this and the lowest and the most recently pressed ones sound.",
  },
  glide: { id: HP.glide, label: "Glide", def: 45 / GLIDE_MAX_MS, format: (n) => `${Math.round(n * GLIDE_MAX_MS)} ms`, title: "How fast a voice slides to its next note" },
  expression: { id: HP.expression, label: "Expression", def: 1, format: pct, title: "How much of your vibrato and inflection the voices copy" },
  humanize: {
    id: HP.humanize,
    label: "Humanize",
    def: 1,
    format: pct,
    title: "Small differences between the voices: detune, drift and timing. 100 % is the tested amount (±3 cents, ±2 cents, up to 8 ms), never more.",
  },
  lowBody: { id: HP.lowBody, label: "Low body", def: 1 / 1.5, format: (n) => pct(n * 1.5), title: "Puts back the weight of voices far below your own" },
  voiceGain: {
    id: HP.voiceGain,
    label: "Voice gain",
    def: gainNorm(20 * Math.log10(0.6)),
    format: (n) => {
      const db = gainDb(n);
      return `${db >= 0 ? "+" : "−"}${Math.abs(db).toFixed(1)} dB`;
    },
    title: "Level of one voice at full velocity",
  },
  correct: { id: HP.correct, label: "Strength", def: 0.6, format: pct, title: "How much of your deviation from the note is taken out (Correct lead)" },
  velocity: {
    id: HP.velocity,
    label: "Velocity",
    def: 0.25,
    format: (n) => (n * 2).toFixed(2),
    title: "How much key velocity changes a voice's level: 0 ignores it, 0.5 (default) is gentle, 2 is steep",
  },
};

/** The values the panel shows, by id; what the host has not sent yet is the default. */
export function valuesOf(params: { id: number; value: number }[] | null): Record<number, number> {
  const out: Record<number, number> = {
    [HP.lead]: 1,
    [HP.tuning]: 0,
    [HP.harmonize]: 0,
  };
  for (const k of Object.values(KNOBS)) out[k.id] = k.def;
  for (const p of params ?? []) out[p.id] = p.value;
  return out;
}

/** The lines under the knobs: what the harmonizer does with your voice, the keys, and the loop. */
export function hints(tuning: TuningChoice, place: PlaceChoice = "input"): string[] {
  const corrected =
    place === "input"
      ? "Correct lead: your voice is re-sung on the note and heard 20 ms later; the recording is taken that much earlier so the loop stays on the beat."
      : "Correct lead: your voice is re-sung on the note and heard 20 ms later; the loop is played that much earlier so it stays on the beat.";
  return [
    tuning === "correct"
      ? corrected
      : "Your voice passes without delay; the harmonies come about 20 ms later, as from a hardware harmonizer.",
    "Keys on this keyboard and channel play the voices and no longer reach the MIDI bindings (MIDI learn still takes them). An instrument track set to the same keyboard plays along - that is expected. These keys do not show in the MIDI monitor; the light here shows them.",
    place === "input"
      ? "Input: the harmonizer sits in front of the looper, wherever it is in this list. The loop records your voice with the harmonies and plays them back on its own. On a mono track the harmonies are recorded in mono."
      : "Playback: the loop records your dry voice, and its playback is harmonized by the keys held while it plays.",
  ];
}

export const ALL = "";

/** The device list: every device, the connected ports, and the chosen one if it is not connected. */
export function deviceOptions(ports: string[], current: string | null | undefined): { value: string; label: string }[] {
  return [
    { value: ALL, label: "All MIDI devices" },
    ...ports.map((p) => ({ value: p, label: p })),
    ...(current && !ports.includes(current) ? [{ value: current, label: `${current} (not connected)` }] : []),
  ];
}

export function channelOptions(): { value: number; label: string }[] {
  return [{ value: 0, label: "All channels" }, ...Array.from({ length: 16 }, (_, c) => ({ value: c + 1, label: `Ch ${c + 1}` }))];
}

/** What the two selects send: `null` for "all". */
export function midiInputFrom(device: string, channel: number): MidiInput {
  return { device: device === ALL ? null : device, channel: channel === 0 ? null : channel };
}
