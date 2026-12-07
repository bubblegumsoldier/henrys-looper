//! The timeline's zoom, remembered across starts. Set by a click on 10 / 50 / 100 %, by the `+` and
//! `−` keys in Live and by MIDI (`view.timeline_zoom`: a pad steps, a knob sweeps).

import { useSyncExternalStore } from "react";
import { clampZoom, cycleZoom, stepZoom, ZOOM_DEFAULT, zoomFromKnob } from "./timeline";

const KEY = "live.timelineZoom";

function load(): number {
  try {
    const raw = localStorage.getItem(KEY);
    return raw === null ? ZOOM_DEFAULT : clampZoom(Number(raw));
  } catch {
    return ZOOM_DEFAULT;
  }
}

let zoom: number | null = null;
const listeners = new Set<() => void>();

export function timelineZoom(): number {
  if (zoom === null) zoom = load();
  return zoom;
}

export function setTimelineZoom(next: number): void {
  const z = Math.round(clampZoom(next) * 1000) / 1000;
  if (z === zoom) return;
  zoom = z;
  try {
    localStorage.setItem(KEY, String(z));
  } catch {
    /* a convenience only */
  }
  for (const l of listeners) l();
}

export function zoomStep(dir: 1 | -1): void {
  setTimelineZoom(stepZoom(timelineZoom(), dir));
}

export function zoomCycle(): void {
  setTimelineZoom(cycleZoom(timelineZoom()));
}

/** What `looper://view` carries for the zoom: a knob's position 0..1, or `null` - a pad, one step. */
export function applyMidiZoom(position: number | null): void {
  if (position === null) zoomCycle();
  else setTimelineZoom(zoomFromKnob(position));
}

export function useTimelineZoom(): number {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    timelineZoom,
  );
}
