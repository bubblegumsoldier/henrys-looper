//! How large the sheet stands in its own window.
//!
//! The font follows the window: a share of its width and height (`base`), times the musician's own
//! factor (A−/A+, remembered). It never grows past the point where the longest line of the sheet
//! would no longer fit across the window (`fit`): the lines are monospaced with chords on their
//! exact columns, so they cannot wrap - a line cut off at the edge would be worse than a smaller
//! font. On a landscape screen the height usually decides, on a portrait one the longest line.

import { chipColumns } from "../SheetView";
import type { CompiledSheet } from "../../types";

/** Advance of one character of the mono face (IBM Plex Mono), in em. */
export const MONO_ADVANCE = 0.6;
/** The current line is drawn this much larger (`stage.css`, `.sh-ln.cur`). */
export const CURRENT_GROW = 1.1;
/** A chord chip's font, relative to the line (`sheet.css`, `.sh-chip b`). */
const CHIP_FONT = 0.72;

export const SCALE_MIN = 0.5;
export const SCALE_MAX = 2;
export const SCALE_STEP = 0.1;
export const SCALE_DEFAULT = 1;

const FONT_MIN = 14;
const FONT_MAX = 220;

/** Width of the widest line of the sheet in characters - text or the chords above it. */
export function sheetColumns(sheet: CompiledSheet | null): number {
  if (!sheet) return 0;
  let widest = 0;
  for (const item of sheet.items) {
    if (item.kind !== "line") continue;
    widest = Math.max(widest, item.text.replace(/\s+$/, "").length);
    const cols = chipColumns(item.chords);
    item.chords.forEach((c, k) => {
      widest = Math.max(widest, cols[k] + Math.ceil(c.name.length * CHIP_FONT) + 1);
    });
  }
  return widest;
}

/** The side margin of the stage, in px. */
export function stagePad(width: number): number {
  return Math.round(Math.max(20, Math.min(96, width * 0.04)));
}

export interface StageFont {
  /** The sheet's font size in px. */
  px: number;
  /** True when the longest line holds the font back: A+ would change nothing. */
  capped: boolean;
}

/** The font size for a window of `width` × `height` px, the factor `scale`, lines `cols` wide. */
export function stageFont(width: number, height: number, scale: number, cols: number): StageFont {
  const base = Math.min(width * 0.05, height * 0.062);
  const want = base * scale;
  // The line box has 10 px of padding on either side (`sheet.css`, `.sh-ln`).
  const room = width - 2 * stagePad(width) - 24;
  const fit = cols > 0 ? room / (cols * MONO_ADVANCE * CURRENT_GROW) : Infinity;
  const px = Math.max(FONT_MIN, Math.min(FONT_MAX, want, fit));
  return { px: Math.floor(px), capped: want >= fit - 0.5 };
}

export function clampScale(v: number): number {
  if (!Number.isFinite(v)) return SCALE_DEFAULT;
  return Math.round(Math.min(SCALE_MAX, Math.max(SCALE_MIN, v)) * 10) / 10;
}

// ---------------------------------------------------------------------------------------------
// The factor, remembered for this window alone
// ---------------------------------------------------------------------------------------------

const KEY = "sheetWindow.scale";

export function loadScale(storage: Pick<Storage, "getItem"> | null = safeStorage()): number {
  try {
    const raw = storage?.getItem(KEY);
    return raw == null ? SCALE_DEFAULT : clampScale(Number(raw));
  } catch {
    return SCALE_DEFAULT;
  }
}

export function saveScale(v: number, storage: Pick<Storage, "setItem"> | null = safeStorage()): number {
  const next = clampScale(v);
  try {
    storage?.setItem(KEY, String(next));
  } catch {
    /* a convenience only */
  }
  return next;
}

function safeStorage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}
