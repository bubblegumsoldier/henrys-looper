//! The sheet in a window of its own - for a second screen on stage. Only the sheet, as large as the
//! window allows, readable from a few metres away:
//!
//! ```text
//!  ┌─────────────────────────────────────────────────────────────┐
//!  │ NOW   REC bass · 2 bars                              ▮▯▯▯   │
//!  │ NEXT  in 3 bars · Sing                                      │
//!  ├─────────────────────────────────────────────────────────────┤
//!  │ ── Verse 1 ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─  │
//!  │  Am            C/G                                          │
//!  │▌Walking down the river road        ← current line, held at  │
//!  │                                       40 % of the height    │
//!  │                        [A− A+ ☾ ⛶ Back to main window]      │  ← fades after 3 s without mouse
//!  └─────────────────────────────────────────────────────────────┘
//! ```
//!
//! What it shows comes from the main window through the host (`sheetwin.rs`): once on start
//! (`sheet_current`, so the page is never empty) and then as `looper://sheet` events, the newer by
//! number wins. Where the song stands comes with the status that every window receives; the moving
//! parts are the Live sidebar's own (`SheetLive`), drawn once per sheet and updated a frame at a
//! time without a render. This component renders only when the sheet, the window size, the font
//! factor, the theme or the visibility of the controls change - never in the status' rhythm.

import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { listen } from "@tauri-apps/api/event";
import { insideTauri, sheetWindowApi } from "../../api";
import { pushStatus } from "../../status";
import { Icon } from "../../shell/Icon";
import { toggleTheme, useTheme } from "../../shell/theme";
import type { LooperStatus, PublishedSheet, SheetWindowData } from "../../types";
import { SheetLive } from "../SheetLive";
import { SHEET_EVENT, isSheetWindowKey } from "../windowEvents";
import { SCALE_STEP, loadScale, saveScale, sheetColumns, stageFont, stagePad } from "./stageLayout";
import "../sheet.css";
import "./stage.css";

/** Without a mouse move for this long, the controls (and the pointer) fade out. */
export const IDLE_MS = 3000;
/** Where the current line is held, as a share of the height below NOW / NEXT. */
const FOCUS = 0.4;

const EMPTY: SheetWindowData = { title: null, sheet: null, sections: null };

/** Newer by number wins: an event that overtook the first answer is not undone by it. */
export function newer(current: PublishedSheet | null, incoming: PublishedSheet | null): PublishedSheet | null {
  if (!incoming) return current;
  if (!current || incoming.seq > current.seq) return incoming;
  return current;
}

/** The sheet from the host: first the newest copy, then every change. */
function useSheetData(): SheetWindowData | null {
  const [pub, setPub] = useState<PublishedSheet | null>(null);
  const [asked, setAsked] = useState(false);
  useEffect(() => {
    if (!insideTauri()) {
      setAsked(true);
      return;
    }
    let disposed = false;
    const offs: Array<() => void> = [];
    void (async () => {
      try {
        const offSheet = await listen<PublishedSheet>(SHEET_EVENT, (e) => setPub((p) => newer(p, e.payload)));
        // The status goes to every window; this one only needs the position from it.
        const offStatus = await listen<LooperStatus>("looper://status", (e) => pushStatus(e.payload));
        offs.push(offSheet, offStatus);
        if (disposed) {
          offs.forEach((off) => off());
          return;
        }
        const first = await sheetWindowApi.current();
        if (!disposed) setPub((p) => newer(p, first));
      } catch {
        /* no host: the empty page says so */
      } finally {
        if (!disposed) setAsked(true);
      }
    })();
    return () => {
      disposed = true;
      offs.forEach((off) => off());
    };
  }, []);
  return asked || pub ? (pub?.data ?? EMPTY) : null;
}

function windowSize() {
  return { w: window.innerWidth, h: window.innerHeight };
}

function useWindowSize() {
  const [size, setSize] = useState(windowSize);
  useEffect(() => {
    let raf = 0;
    const onResize = () => {
      cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => setSize(windowSize()));
    };
    window.addEventListener("resize", onResize);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", onResize);
    };
  }, []);
  return size;
}

/** True after `ms` without mouse, touch or key; false again on the next one. Renders only on the
 *  change, not on every move. Never idle while the pointer rests on the controls. */
function useIdle(ms: number, controls: React.RefObject<HTMLElement | null>): boolean {
  const [idle, setIdle] = useState(false);
  useEffect(() => {
    let current = false;
    let timer: number | undefined;
    const arm = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (controls.current?.matches(":hover")) return arm();
        current = true;
        setIdle(true);
      }, ms);
    };
    const wake = () => {
      if (current) {
        current = false;
        setIdle(false);
      }
      arm();
    };
    const events = ["mousemove", "pointerdown", "wheel", "keydown", "touchstart"] as const;
    for (const e of events) window.addEventListener(e, wake, { passive: true });
    arm();
    return () => {
      window.clearTimeout(timer);
      for (const e of events) window.removeEventListener(e, wake);
    };
  }, [ms, controls]);
  return idle;
}

/** Full screen as far as the page can tell: the window covers its screen. Only for the icon. */
function looksFullscreen(): boolean {
  // The design preview's headless window always "covers its screen".
  const forced = (window as unknown as { __STAGE_FULLSCREEN__?: boolean }).__STAGE_FULLSCREEN__;
  if (forced !== undefined) return forced;
  return window.innerWidth >= window.screen.width - 1 && window.innerHeight >= window.screen.height - 1;
}

export function SheetStage() {
  const data = useSheetData();
  const theme = useTheme();
  const size = useWindowSize();
  const [scale, setScale] = useState(loadScale);
  const controls = useRef<HTMLDivElement | null>(null);
  const idleMs = (window as unknown as { __STAGE_IDLE_MS__?: number }).__STAGE_IDLE_MS__ ?? IDLE_MS;
  const idle = useIdle(idleMs, controls);
  const [full, setFull] = useState(looksFullscreen);
  useEffect(() => setFull(looksFullscreen()), [size]);

  const sheet = data?.sheet ?? null;
  const sections = data?.sections ?? null;
  const cols = useMemo(() => sheetColumns(sheet), [sheet]);
  const font = stageFont(size.w, size.h, scale, cols);

  useEffect(() => {
    document.title = data?.title ? `Sheet · ${data.title}` : "Sheet";
  }, [data?.title]);

  const resize = useCallback((delta: number) => setScale((s) => saveScale(s + delta)), []);
  const fullscreen = useCallback(() => {
    sheetWindowApi
      .fullscreen()
      .then(setFull)
      .catch(() => undefined);
  }, []);
  const back = useCallback(() => {
    void sheetWindowApi.focusMain().catch(() => undefined);
    void sheetWindowApi.close().catch(() => undefined);
  }, []);

  // Keys: + / − the size, F full screen, Shift+L back into the main window.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (isSheetWindowKey(e)) {
        e.preventDefault();
        back();
        return;
      }
      if (e.ctrlKey || e.altKey || e.metaKey || e.repeat) return;
      if (e.key === "+" || e.key === "=") resize(SCALE_STEP);
      else if (e.key === "-" || e.key === "−") resize(-SCALE_STEP);
      else if (e.key.toLowerCase() === "f" && !e.shiftKey) fullscreen();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [back, fullscreen, resize]);

  const style = { "--sheet-fs": `${font.px}px`, "--stage-pad": `${stagePad(size.w)}px` } as CSSProperties;
  return (
    <div className={`stage${idle ? " idle" : ""}${size.h > size.w ? " portrait" : ""}`} style={style}>
      {sheet && sections && sheet.items.length > 0 ? (
        <SheetLive sheet={sheet} sections={sections} focus={FOCUS} />
      ) : data ? (
        <div className="stage-empty">
          <Icon name="sheet" />
          <b>{data.title ? "This score has no sheet." : "No score loaded."}</b>
          <p>The sheet appears here as soon as the main window has one - lyrics, chords and stage directions.</p>
        </div>
      ) : null}

      <div className="stage-ctl" ref={controls} role="toolbar" aria-label="Sheet window">
        <button className="stage-btn" onClick={() => resize(-SCALE_STEP)} title="Smaller text · −" aria-label="Smaller text">
          A−
        </button>
        <button
          className="stage-btn"
          onClick={() => resize(SCALE_STEP)}
          disabled={font.capped}
          title={font.capped ? "The longest line already fills the width" : "Larger text · +"}
          aria-label="Larger text"
        >
          A+
        </button>
        <button
          className="stage-btn"
          onClick={toggleTheme}
          title={theme === "night" ? "Light paper" : "Night"}
          aria-label={theme === "night" ? "Light paper" : "Night"}
        >
          <Icon name={theme === "night" ? "sun" : "moon"} />
        </button>
        <button className="stage-btn" onClick={fullscreen} title={full ? "Leave full screen · F" : "Full screen · F"} aria-label={full ? "Leave full screen" : "Full screen"}>
          <Icon name={full ? "full-exit" : "full"} />
        </button>
        <button className="stage-btn wide" onClick={back} title="Close this window and show the sheet in the main window again · Shift+L">
          <Icon name="popin" /> Back to main window
        </button>
      </div>
    </div>
  );
}
