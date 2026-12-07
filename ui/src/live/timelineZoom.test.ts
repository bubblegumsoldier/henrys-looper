import { describe, expect, it } from "vitest";
import { applyMidiZoom, setTimelineZoom, timelineZoom, zoomStep } from "./timelineZoom";
import { actionLabel, areaOf } from "../midi/labels";
import { TIMELINE_ZOOM } from "../midi/addresses";

describe("timeline zoom from keys and MIDI", () => {
  it("a pad steps 10 -> 50 -> 100 -> 10 %", () => {
    setTimelineZoom(0.1);
    applyMidiZoom(null);
    expect(timelineZoom()).toBe(0.5);
    applyMidiZoom(null);
    expect(timelineZoom()).toBe(1);
    applyMidiZoom(null);
    expect(timelineZoom()).toBe(0.1);
  });

  it("a knob sweeps 10..100 %", () => {
    applyMidiZoom(0);
    expect(timelineZoom()).toBe(0.1);
    applyMidiZoom(1);
    expect(timelineZoom()).toBe(1);
    applyMidiZoom(0.5);
    expect(timelineZoom()).toBeCloseTo(0.55, 3);
  });

  it("the keys step from wherever a knob left it", () => {
    setTimelineZoom(0.3);
    zoomStep(1);
    expect(timelineZoom()).toBe(0.5);
    zoomStep(-1);
    zoomStep(-1);
    expect(timelineZoom()).toBe(0.1);
  });

  it("is listed with the global controls under its English name", () => {
    expect(actionLabel(TIMELINE_ZOOM, TIMELINE_ZOOM)).toBe("Timeline zoom");
    expect(areaOf(TIMELINE_ZOOM, []).key).toBe("1global");
  });
});
