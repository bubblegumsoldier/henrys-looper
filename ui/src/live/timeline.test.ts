import { describe, expect, it } from "vitest";
import type { RunPoint } from "../sheet/position";
import {
  clampZoom,
  cycleZoom,
  labelRight,
  sectionLetter,
  sectionName,
  songLength,
  songNow,
  stepZoom,
  tlLabel,
  tlSections,
  tlTicks,
  tlWindow,
  zoomFromKnob,
} from "./timeline";

// Evening Song: A Intro 4, B Verse 1 8, C Chorus 8, D Verse 2 8, E Chorus 2 8 (until Release),
// F Bridge 8, G Chorus 3 8, H Outro 4 = 56 bars.
const SCORE = {
  sections: [
    ["Intro", 4, true],
    ["Verse_1", 8, true],
    ["Chorus", 8, true],
    ["Verse_2", 8, true],
    ["Chorus_2", 8, false],
    ["Bridge", 8, true],
    ["Chorus_3", 8, true],
    ["Outro", 4, true],
  ].map(([id, bars, autorelease], index) => ({ id: id as string, index, bars: bars as number, autorelease: autorelease as boolean, quantize: "bar" as const, tracks: {} })),
};
const SECS = tlSections(SCORE);

function point(p: Partial<RunPoint> = {}): RunPoint {
  return { phase: "running", section: 4, bar: 3, pass: 1, beat: 2, inBeat: 0, beatsPerBar: 4, bpm: 96, armed: null, ...p };
}

describe("sections on the song's timeline", () => {
  it("start where the one before ends, with letters and readable names", () => {
    expect(SECS.map((s) => s.start)).toEqual([0, 4, 12, 20, 28, 36, 44, 52]);
    expect(songLength(SECS)).toBe(56);
    expect(SECS[4]).toMatchObject({ letter: "E", name: "Chorus 2", untilRelease: true });
    expect(SECS[5].untilRelease).toBe(false);
  });

  it("letters go on past Z", () => {
    expect(sectionLetter(0)).toBe("A");
    expect(sectionLetter(25)).toBe("Z");
    expect(sectionLetter(26)).toBe("AA");
    expect(sectionName("verse_1")).toBe("verse 1");
  });
});

describe("where the song stands", () => {
  it("is the section start plus bar and beat: Chorus 2, bar 3, beat 2 = 30.25", () => {
    expect(songNow(SECS, point())).toBeCloseTo(30.25);
  });

  it("moves on between two statuses at the tempo", () => {
    // 96 BPM: one beat is 0.625 s.
    expect(songNow(SECS, point(), 0.625)).toBeCloseTo(30.5);
  });

  it("wraps inside a section that loops until Release: pass 2 is drawn over pass 1", () => {
    expect(songNow(SECS, point({ pass: 2, bar: 1, beat: 1 }))).toBeCloseTo(28);
    // The runner counts bars inside the pass; an extrapolation past the end wraps too.
    expect(songNow(SECS, point({ bar: 8, beat: 4, inBeat: 0.5 }), 0.625)).toBeCloseTo(28 + 0.125 / 1);
  });

  it("lands on the next section once an armed change is due", () => {
    const armed = { section: 5, beatsLeft: 1, countIn: false };
    expect(songNow(SECS, point({ bar: 8, beat: 4, armed }), 0.625)).toBeCloseTo(36);
    expect(songNow(SECS, point({ bar: 8, beat: 4, armed }), 1.25)).toBeCloseTo(36.25);
  });

  it("is 0 while ready or counting in, and nothing once finished", () => {
    expect(songNow(SECS, point({ phase: "idle", section: null }))).toBe(0);
    expect(songNow(SECS, point({ phase: "count_in", section: null }))).toBe(0);
    expect(songNow(SECS, point({ phase: "finished", section: null }))).toBeNull();
  });
});

describe("the window", () => {
  it("100 %: the whole song, it never moves", () => {
    expect(tlWindow(56, 1, 0)).toEqual({ start: 0, size: 56 });
    expect(tlWindow(56, 1, 50)).toEqual({ start: 0, size: 56 });
  });

  it("50 %: the marker walks to the centre, then the song scrolls under it", () => {
    expect(tlWindow(56, 0.5, 5)).toEqual({ start: 0, size: 28 });
    expect(tlWindow(56, 0.5, 14)).toEqual({ start: 0, size: 28 });
    expect(tlWindow(56, 0.5, 30.25)).toEqual({ start: 16.25, size: 28 });
    // The last quarter: the window stands at the end, the marker walks to the right edge.
    expect(tlWindow(56, 0.5, 50)).toEqual({ start: 28, size: 28 });
  });

  it("10 %: about five bars around now", () => {
    const w = tlWindow(56, 0.1, 30.25);
    expect(w.size).toBeCloseTo(5.6);
    expect(w.start).toBeCloseTo(27.45);
  });

  it("never shows less than a bar, and copes with an empty song", () => {
    expect(tlWindow(4, 0.1, 1).size).toBe(1);
    expect(tlWindow(0, 0.5, 0)).toEqual({ start: 0, size: 1 });
  });
});

describe("zoom", () => {
  it("steps 10 / 50 / 100 % with + and −, and stops at the ends", () => {
    expect(stepZoom(0.5, 1)).toBe(1);
    expect(stepZoom(1, 1)).toBe(1);
    expect(stepZoom(0.5, -1)).toBe(0.1);
    expect(stepZoom(0.1, -1)).toBe(0.1);
  });

  it("steps from a knob position between two steps to the next one", () => {
    expect(stepZoom(0.3, 1)).toBe(0.5);
    expect(stepZoom(0.3, -1)).toBe(0.1);
  });

  it("a pad cycles 10 -> 50 -> 100 -> 10 %", () => {
    expect(cycleZoom(0.1)).toBe(0.5);
    expect(cycleZoom(0.5)).toBe(1);
    expect(cycleZoom(1)).toBe(0.1);
  });

  it("a knob sweeps 10..100 %, and nonsense falls back to the default", () => {
    expect(zoomFromKnob(0)).toBeCloseTo(0.1);
    expect(zoomFromKnob(1)).toBeCloseTo(1);
    expect(zoomFromKnob(0.5)).toBeCloseTo(0.55);
    expect(clampZoom(Number.NaN)).toBe(0.5);
    expect(clampZoom(7)).toBe(1);
  });
});

describe("ticks and labels", () => {
  it("label every 4 bars at a medium scale, no beat ticks", () => {
    const t = tlTicks(56, 30, 4);
    expect(t.filter((x) => x.kind === "beat")).toHaveLength(0);
    expect(t.filter((x) => x.label).map((x) => x.label).slice(0, 3)).toEqual([1, 5, 9]);
  });

  it("every bar with beat ticks when close up", () => {
    const t = tlTicks(8, 200, 4);
    expect(t.filter((x) => x.label)).toHaveLength(8);
    expect(t.filter((x) => x.kind === "beat")).toHaveLength(24);
  });

  it("a narrow section shows only its letter", () => {
    expect(tlLabel(40)).toEqual({ name: false, tag: false, sub: false, release: false });
    expect(tlLabel(200)).toEqual({ name: true, tag: true, sub: true, release: true });
  });

  it("the running label goes where there is more room", () => {
    expect(labelRight(0, 100, 10)).toBe(true);
    expect(labelRight(0, 100, 90)).toBe(false);
  });
});
