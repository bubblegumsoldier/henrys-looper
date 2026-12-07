// The sheet in a window of its own: which sheet goes there, how it is handed over (once per
// change, the newest wins), whether the main window knows the window is open, the key, and how
// large the stage draws. The texts are invented placeholders.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.hoisted(() => {
  (globalThis as unknown as { window: unknown }).window ??= globalThis;
});

const host = vi.hoisted(() => ({
  handlers: new Map<string, (e: { payload: unknown }) => void>(),
  open: false,
  published: [] as unknown[],
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: async (event: string, handler: (e: { payload: unknown }) => void) => {
    host.handlers.set(event, handler);
    return () => host.handlers.delete(event);
  },
}));

vi.mock("../api", async (original) => {
  const real = await original<typeof import("../api")>();
  return {
    ...real,
    insideTauri: () => true,
    sheetWindowApi: {
      ...real.sheetWindowApi,
      isOpen: async () => host.open,
      publish: async (data: unknown) => {
        host.published.push(data);
      },
    },
  };
});

import type { CompiledScore, CompiledSheet, PublishedSheet } from "../types";
import { setLoadedScore } from "../shell/scoreModel";
import {
  createPublisher,
  setSheetWindowOpen,
  sheetWindowOpen,
  startSheetPublisher,
  watchSheetWindow,
  windowSheet,
} from "./sheetWindow";
import { SHEET_WINDOW_EVENT, isSheetWindowKey, typingIn } from "./windowEvents";
import { windowKindOf } from "../windowKind";
import { actionLabel, areaOf } from "../midi/labels";
import { SHEET_WINDOW } from "../midi/addresses";
import { newer } from "./stage/SheetStage";
import {
  SCALE_DEFAULT,
  SCALE_MAX,
  SCALE_MIN,
  clampScale,
  loadScale,
  saveScale,
  sheetColumns,
  stageFont,
} from "./stage/stageLayout";

const SHEET: CompiledSheet = {
  items: [
    { kind: "part", name: "Verse", section: "verse", at: 0, line: 1 },
    { kind: "direction", text: "REC theme · 2 bars", rec: true, bars: 0, start: 0, line: 2 },
    { kind: "line", text: "Paper boats on Sunday", chords: [{ name: "F", col: 0 }, { name: "C/G", col: 30 }], bars: 2, start: 0, line: 3 },
    { kind: "line", text: "drifting   ", chords: [], bars: 2, start: 2, line: 4 },
  ],
  total: 4,
  spans: [{ start: 0, end: 4 }],
};

function score(title: string, sheet: CompiledSheet | undefined, bars = 4): CompiledScore {
  return {
    title,
    bpm: 96,
    time_signature: "4/4",
    beats_per_bar: 4,
    beat_unit: 4,
    tracks: [],
    midi: {},
    sections: [{ id: "verse", index: 0, bars, autorelease: false, quantize: "bar" as CompiledScore["sections"][0]["quantize"], tracks: {} }],
    sheet,
  };
}

describe("which sheet goes into the window", () => {
  it("is the loaded score's, with slim sections and the title", () => {
    const data = windowSheet(score("Evening Song", SHEET), null);
    expect(data).toEqual({ title: "Evening Song", sheet: SHEET, sections: [{ bars: 4, autorelease: false }] });
  });

  it("follows the open document while its sections match the loaded score", () => {
    const edited: CompiledSheet = { ...SHEET, total: 4 };
    expect(windowSheet(score("A", SHEET), score("A", edited)).sheet).toBe(edited);
    // Other sections: the loaded score's own sheet - the runner plays that one.
    expect(windowSheet(score("A", SHEET), score("A", edited, 8)).sheet).toBe(SHEET);
  });

  it("shows the open document's sheet when nothing is loaded, and nothing without either", () => {
    expect(windowSheet(null, score("Draft", SHEET))).toEqual({
      title: "Draft",
      sheet: SHEET,
      sections: [{ bars: 4, autorelease: false }],
    });
    expect(windowSheet(null, score("Draft", undefined))).toEqual({ title: null, sheet: null, sections: null });
    expect(windowSheet(null, null)).toEqual({ title: null, sheet: null, sections: null });
  });
});

describe("handing the sheet over", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("sends a burst of changes once, as its last state, and the same content never twice", () => {
    const sent: unknown[] = [];
    const p = createPublisher((d) => sent.push(d), 100);
    p.offer(windowSheet(null, score("One", SHEET)));
    p.offer(windowSheet(null, score("Two", SHEET)));
    expect(sent).toEqual([]);
    vi.advanceTimersByTime(100);
    expect(sent).toHaveLength(1);
    expect((sent[0] as { title: string }).title).toBe("Two");
    p.offer(windowSheet(null, score("Two", SHEET)));
    vi.advanceTimersByTime(100);
    expect(sent).toHaveLength(1);
    p.offer(windowSheet(null, null));
    p.flush();
    expect(sent).toHaveLength(2);
    p.dispose();
  });

  it("publishes at once on start and again when the loaded score changes", async () => {
    host.published.length = 0;
    setLoadedScore(null);
    const stop = startSheetPublisher();
    await Promise.resolve();
    expect(host.published).toEqual([{ title: null, sheet: null, sections: null }]);
    setLoadedScore(score("Evening Song", SHEET));
    vi.advanceTimersByTime(200);
    await Promise.resolve();
    expect(host.published).toHaveLength(2);
    expect((host.published[1] as { title: string; sheet: CompiledSheet }).sheet).toBe(SHEET);
    stop();
    setLoadedScore(null);
    vi.advanceTimersByTime(200);
    expect(host.published).toHaveLength(2);
  });

  it("keeps the newer copy when an event overtakes the first answer", () => {
    const a: PublishedSheet = { seq: 3, data: { title: "A", sheet: null, sections: null } };
    const b: PublishedSheet = { seq: 4, data: { title: "B", sheet: null, sections: null } };
    expect(newer(null, a)).toBe(a);
    expect(newer(a, b)).toBe(b);
    expect(newer(b, a)).toBe(b);
    expect(newer(b, null)).toBe(b);
  });
});

describe("open or not", () => {
  it("asks once on start and then follows the host's events", async () => {
    setSheetWindowOpen(false);
    host.open = true;
    const stop = watchSheetWindow();
    for (let i = 0; i < 5; i++) await Promise.resolve();
    expect(sheetWindowOpen()).toBe(true);
    host.handlers.get(SHEET_WINDOW_EVENT)?.({ payload: { open: false } });
    expect(sheetWindowOpen()).toBe(false);
    host.handlers.get(SHEET_WINDOW_EVENT)?.({ payload: { open: true } });
    expect(sheetWindowOpen()).toBe(true);
    stop();
    expect(host.handlers.has(SHEET_WINDOW_EVENT)).toBe(false);
    host.open = false;
    setSheetWindowOpen(false);
  });
});

describe("the key and the window kind", () => {
  const key = (k: string, mods: Partial<KeyboardEvent> = {}) =>
    ({ key: k, shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, repeat: false, ...mods }) as KeyboardEvent;

  it("is Shift+L and nothing else - plain L stays the sidebar", () => {
    expect(isSheetWindowKey(key("L", { shiftKey: true }))).toBe(true);
    expect(isSheetWindowKey(key("l"))).toBe(false);
    expect(isSheetWindowKey(key("L", { shiftKey: true, metaKey: true }))).toBe(false);
    expect(isSheetWindowKey(key("L", { shiftKey: true, repeat: true }))).toBe(false);
    expect(isSheetWindowKey(key("S", { shiftKey: true }))).toBe(false);
  });

  it("is not taken while typing", () => {
    expect(typingIn({ tagName: "TEXTAREA", closest: () => null } as unknown as EventTarget)).toBe(true);
    expect(typingIn({ tagName: "DIV", isContentEditable: false, closest: () => null } as unknown as EventTarget)).toBe(false);
    expect(typingIn(null)).toBe(false);
  });

  it("is a MIDI address with an English name in the global area", () => {
    expect(SHEET_WINDOW).toBe("view.sheet_window");
    expect(actionLabel(SHEET_WINDOW, SHEET_WINDOW)).toBe("Sheet window");
    expect(areaOf(SHEET_WINDOW, []).key).toBe("1global");
  });

  it("tells the sheet window from the main window by its address", () => {
    expect(windowKindOf("?window=sheet")).toBe("sheet");
    expect(windowKindOf("", "#window=sheet")).toBe("sheet");
    expect(windowKindOf("?view=live")).toBe("main");
    expect(windowKindOf("")).toBe("main");
  });
});

describe("how large the stage draws", () => {
  it("measures the widest line, chords included", () => {
    // "Paper boats on Sunday" is 21 wide; the chord C/G at column 30 reaches past it.
    expect(sheetColumns(SHEET)).toBe(30 + Math.ceil(3 * 0.72) + 1);
    expect(sheetColumns(null)).toBe(0);
  });

  it("grows with the window and stops where the longest line fills the width", () => {
    const small = stageFont(1280, 800, 1, 30);
    const big = stageFont(1920, 1080, 1, 30);
    expect(big.px).toBeGreaterThan(small.px);
    expect(big.px).toBeGreaterThanOrEqual(60);
    // Portrait: the width decides, and the line fits.
    const tall = stageFont(1080, 1920, 1, 40);
    expect(tall.capped).toBe(true);
    expect(40 * 0.6 * 1.1 * tall.px).toBeLessThanOrEqual(1080);
    // A larger factor grows the font until it is capped.
    expect(stageFont(1920, 1080, 1.5, 30).px).toBeGreaterThan(big.px);
    expect(stageFont(1920, 1080, 2, 60).capped).toBe(true);
  });

  it("keeps the factor in range and remembers it", () => {
    expect(clampScale(5)).toBe(SCALE_MAX);
    expect(clampScale(0)).toBe(SCALE_MIN);
    expect(clampScale(Number.NaN)).toBe(SCALE_DEFAULT);
    expect(clampScale(1.23)).toBe(1.2);
    const store = new Map<string, string>();
    const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
    expect(loadScale(storage)).toBe(SCALE_DEFAULT);
    expect(saveScale(1.4, storage)).toBe(1.4);
    expect(loadScale(storage)).toBe(1.4);
    store.set("sheetWindow.scale", "junk");
    expect(loadScale(storage)).toBe(SCALE_DEFAULT);
  });
});
