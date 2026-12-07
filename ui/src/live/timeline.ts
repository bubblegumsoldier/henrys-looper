//! The song timeline on top of Live (design/concepts/manuscript-v3/README.md, section 3): pure
//! arithmetic, no DOM. `timeline.test.ts` proves it.
//!
//! * **Visible is zoom × song length.** The window starts at `now − window/2`, clamped to the
//!   song: at 100 % the view stands and the marker walks; at 50 % the marker walks to the centre,
//!   stays there while the song scrolls under it and walks on to the right edge in the last
//!   quarter; at 10 % about five bars around now, with beat ticks.
//! * **A section that loops until Release is drawn once.** While it loops the marker jumps back
//!   inside it and the label counts the pass.
//! * **Zoom** steps 10 / 50 / 100 % (click, `+`/`−`, a MIDI pad), or sweeps 10–100 % (a MIDI knob).

import type { CompiledScore } from "../types";
import type { RunPoint } from "../sheet/position";

export const ZOOM_STEPS = [0.1, 0.5, 1] as const;
export const ZOOM_MIN = 0.1;
export const ZOOM_MAX = 1;
export const ZOOM_DEFAULT = 0.5;

export interface TlSection {
  index: number;
  id: string;
  /** What a person reads: the id with `_` as a space ("Chorus_2" -> "Chorus 2"). */
  name: string;
  /** A, B, C … - the same letter in the timeline, the arrangement and the sheet. */
  letter: string;
  /** First bar, 0-based, on the song's own timeline. */
  start: number;
  bars: number;
  /** Loops until Release (no autorelease). */
  untilRelease: boolean;
}

/** "Chorus_2" -> "Chorus 2". */
export function sectionName(id: string): string {
  return id.replace(/_/g, " ").trim() || id;
}

/** 0 -> A, 25 -> Z, 26 -> AA. */
export function sectionLetter(index: number): string {
  let n = index;
  let s = "";
  do {
    s = String.fromCharCode(65 + (n % 26)) + s;
    n = Math.floor(n / 26) - 1;
  } while (n >= 0);
  return s;
}

export function tlSections(score: Pick<CompiledScore, "sections">): TlSection[] {
  let start = 0;
  return score.sections.map((s, index) => {
    const out: TlSection = {
      index,
      id: s.id,
      name: sectionName(s.id),
      letter: sectionLetter(index),
      start,
      bars: Math.max(0, s.bars),
      untilRelease: !s.autorelease,
    };
    start += out.bars;
    return out;
  });
}

export function songLength(sections: TlSection[]): number {
  const last = sections[sections.length - 1];
  return last ? last.start + last.bars : 0;
}

/**
 * Where the song stands, in bars from its start, `dt` seconds after the status `p`.
 * Count-in and ready: 0. Finished or stopped: null (nothing runs). A section that loops until
 * Release stays inside itself: the position wraps at the end of every pass.
 */
export function songNow(sections: TlSection[], p: RunPoint, dt = 0): number | null {
  if (p.phase === "count_in") return 0;
  if (p.phase !== "running") return p.phase === "idle" ? 0 : null;
  const bpb = Math.max(1, p.beatsPerBar);
  const ahead = (Math.max(0, dt) * p.bpm) / 60;
  const armed = p.armed;
  if (armed && ahead >= armed.beatsLeft) {
    // The change has happened since this status; the runner has not caught up yet.
    if (armed.section === null) return songLength(sections);
    const to = sections[armed.section];
    if (!to) return songLength(sections);
    return to.start + Math.min(to.bars, (ahead - armed.beatsLeft) / bpb);
  }
  if (p.section === null) return 0;
  const sec = sections[p.section];
  if (!sec) return null;
  let inside = p.bar - 1 + (p.beat - 1 + p.inBeat + ahead) / bpb;
  if (sec.bars > 0) inside = sec.untilRelease ? inside % sec.bars : Math.min(inside, sec.bars);
  return sec.start + Math.max(0, inside);
}

export interface TlWindow {
  /** First visible bar. */
  start: number;
  /** Visible bars. */
  size: number;
}

/** Visible = zoom × length; start = now − size/2, clamped to the song. */
export function tlWindow(total: number, zoom: number, now: number): TlWindow {
  if (total <= 0) return { start: 0, size: 1 };
  const size = Math.max(Math.min(total, 1), total * clampZoom(zoom));
  const start = Math.min(Math.max(now - size / 2, 0), Math.max(0, total - size));
  return { start, size };
}

export function clampZoom(z: number): number {
  if (!Number.isFinite(z)) return ZOOM_DEFAULT;
  return Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z));
}

/** One step along 10 / 50 / 100 % from wherever the zoom is (a knob may have left it between). */
export function stepZoom(zoom: number, dir: 1 | -1): number {
  const z = clampZoom(zoom);
  if (dir > 0) return ZOOM_STEPS.find((s) => s > z + 1e-6) ?? ZOOM_MAX;
  return [...ZOOM_STEPS].reverse().find((s) => s < z - 1e-6) ?? ZOOM_MIN;
}

/** A pad: the next step, and from 100 % back to 10 %. */
export function cycleZoom(zoom: number): number {
  const z = clampZoom(zoom);
  return z >= ZOOM_MAX - 1e-6 ? ZOOM_MIN : stepZoom(z, 1);
}

/** A knob, 0..1 -> 10..100 %. */
export function zoomFromKnob(value: number): number {
  return clampZoom(ZOOM_MIN + (ZOOM_MAX - ZOOM_MIN) * Math.min(1, Math.max(0, value)));
}

export interface TlTick {
  /** Bar on the song's timeline, fractional for beat ticks. */
  at: number;
  kind: "beat" | "bar" | "major";
  /** One-based bar number for a labelled tick. */
  label?: number;
}

/**
 * Ticks for the whole song at a given scale. A bar line every bar; every `every` bars a labelled
 * major line (every bar when a bar is wider than 60 px, every 4 when wider than 14 px, else every
 * 8); beat ticks only when a bar is wider than 60 px. Drawn once per zoom, not per frame.
 */
export function tlTicks(total: number, pxPerBar: number, beatsPerBar: number): TlTick[] {
  const every = pxPerBar > 60 ? 1 : pxPerBar > 14 ? 4 : 8;
  const out: TlTick[] = [];
  const whole = Math.ceil(total);
  for (let b = 0; b <= whole; b++) {
    const major = b % every === 0;
    out.push(major && b < total ? { at: b, kind: "major", label: b + 1 } : { at: b, kind: major ? "major" : "bar" });
    if (pxPerBar > 60 && b < total) {
      for (let k = 1; k < beatsPerBar; k++) out.push({ at: b + k / beatsPerBar, kind: "beat" });
    }
  }
  return out;
}

/** How much a section label can say at its width on screen. */
export interface TlLabel {
  name: boolean;
  /** NOW / UP NEXT tag. */
  tag: boolean;
  /** "8 bars", plus "until Release" when there is room. */
  sub: boolean;
  release: boolean;
}

export function tlLabel(widthPx: number): TlLabel {
  return { name: widthPx > 56, tag: widthPx > 150, sub: widthPx > 70, release: widthPx > 120 };
}

/** The running section's label stands on the side of the marker with more room. */
export function labelRight(visibleLeft: number, visibleRight: number, marker: number): boolean {
  return marker - visibleLeft < visibleRight - marker;
}
