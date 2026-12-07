//! The sheet beside the Live stage: a fixed NOW / NEXT strip on top - what is being recorded or
//! played now, and what comes next in how many bars - and below it the whole sheet, the current
//! line highlighted with its progress and the chord that sounds, past lines dimmed, scrolled so the
//! current line stays around the middle.
//!
//! ```text
//!  ┌ Sheet ─────────── A− A+ ⇱ × ┐
//!  │ NOW   REC bass · 2 bars ●○○○│
//!  │ NEXT  in 3 bars · Sing     │
//!  ├────────────────────────────┤
//!  │ ── Verse 1 ─ ─ ─ ─ ─ ─ ─ ─ │
//!  │ [Am]          [C/G]        │
//!  │▌Walking down the river road│  ← current line, progress underneath
//!  └────────────────────────────┘
//! ```
//!
//! What moves is `SheetLive`'s business (drawn once per sheet, updated a frame at a time without a
//! render); the sheet window shows the same component, larger.
//!
//! L toggles the sidebar (`LiveView`), A−/A+ set the font size, the left edge drags the width; all
//! three are remembered (`layout.ts`). The arrow-out button (or Shift+L) puts the sheet into a
//! window of its own (`sheetWindow.ts`); while it is there, this sidebar only says so.

import { type CSSProperties } from "react";
import { Icon } from "../shell/Icon";
import { T } from "../shell/terms";
import { SHEET_WIDTH_MAX, SHEET_WIDTH_MIN, setSheetLayout, toggleSheet, useSheetLayout } from "./layout";
import { useLiveSheet } from "./liveSheet";
import { SheetLive } from "./SheetLive";
import { PopOutButton, SheetAway } from "./SheetWindowControls";
import { useSheetWindowOpen } from "./sheetWindow";
import "./sheet.css";

export function SheetSidebar({ onOpenArrangement }: { onOpenArrangement: () => void }) {
  const layout = useSheetLayout();
  const { sheet, sections } = useLiveSheet();
  const away = useSheetWindowOpen();

  if (away && layout.open) {
    return (
      <aside className="sheet-side sheet-side-away" aria-label="Sheet">
        <SheetAway />
      </aside>
    );
  }

  if (!layout.open) {
    return (
      <button className="sheet-rail" onClick={toggleSheet} title="Show the sheet: lyrics, chords, stage directions · L">
        <Icon name="sheet" />
        <span>Sheet</span>
        <kbd>L</kbd>
      </button>
    );
  }

  const style = { "--sheet-w": `${layout.width * 100}vw`, "--sheet-fs": `${layout.fontSize}px` } as CSSProperties;
  return (
    <aside className="sheet-side" style={style} aria-label="Sheet">
      <Resizer />
      <header className="sheet-head">
        <Icon name="sheet" />
        <b>Sheet</b>
        <span className="grow" />
        <button className="sheet-btn" onClick={() => setSheetLayout({ fontSize: layout.fontSize - 2 })} title="Smaller text" aria-label="Smaller text">
          A−
        </button>
        <button className="sheet-btn" onClick={() => setSheetLayout({ fontSize: layout.fontSize + 2 })} title="Larger text" aria-label="Larger text">
          A+
        </button>
        <PopOutButton />
        <button className="sheet-btn" onClick={toggleSheet} title="Hide the sheet · L" aria-label="Hide the sheet">
          <Icon name="x" />
        </button>
      </header>
      {sheet && sections ? (
        <SheetLive sheet={sheet} sections={sections} />
      ) : (
        <div className="sheet-empty">
          <b>{sections ? "This score has no sheet." : "No score loaded."}</b>
          <p>
            A sheet is the song's lyrics, chords and your stage directions, running along with the
            score. Write or paste it in{" "}
            <button className="linkish" onClick={onOpenArrangement}>
              {T.arrangement} › Sheet
            </button>
            :
          </p>
          <pre>{EXAMPLE}</pre>
          <p className="dim">
            <code># Part @section</code> ties a part to a section · <code>&gt; REC …</code> shows red ·{" "}
            <code>|2</code> at the end = lasts 2 bars · chords above the words or inline as <code>[Am]</code>.
          </p>
        </div>
      )}
    </aside>
  );
}

const EXAMPLE = `# Verse @verse
> REC bass · 2 bars |2
Am          C/G
Words of the first line
[F]Second line with [C]chords`;

/** Drag the left edge: the width follows the pointer, as a share of the window. */
function Resizer() {
  return (
    <div
      className="sheet-resize"
      title="Drag to resize"
      onPointerDown={(e) => {
        e.preventDefault();
        const el = e.currentTarget;
        el.setPointerCapture(e.pointerId);
        const move = (ev: PointerEvent) => {
          const w = (window.innerWidth - ev.clientX) / window.innerWidth;
          setSheetLayout({ width: Math.min(SHEET_WIDTH_MAX, Math.max(SHEET_WIDTH_MIN, w)) });
        };
        const up = () => {
          el.removeEventListener("pointermove", move);
          el.removeEventListener("pointerup", up);
          el.removeEventListener("pointercancel", up);
        };
        el.addEventListener("pointermove", move);
        el.addEventListener("pointerup", up);
        el.addEventListener("pointercancel", up);
      }}
    />
  );
}
