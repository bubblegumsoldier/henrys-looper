//! The sheet while the song runs: a fixed NOW / NEXT strip on top - what is being recorded or
//! played now, and what comes next in how many bars - and below it the whole sheet, the current
//! line highlighted with its progress and the chord that sounds, past lines dimmed, scrolled so the
//! current line stays in view. One component for the sidebar beside the Live stage
//! (`SheetSidebar`) and the sheet in a window of its own (`stage/SheetStage`).
//!
//! Rendering discipline, as in `LiveView`: the page is drawn once per sheet (`SheetView`); every
//! frame only classes, a progress value and two strings are written into the DOM. Between two
//! status events (50 ms apart) the position is extrapolated at the tempo, so a highlight changes on
//! the beat rather than a status tick late. Scrolling by hand pauses the auto-scroll for a few
//! seconds.

import { memo, useEffect, useRef } from "react";
import { currentStatus, subscribe } from "../status";
import { T } from "../shell/terms";
import type { CompiledSheet, SheetSection } from "../types";
import { inBarsText, runPoint, sheetAt, sheetState, type RunPoint } from "./position";
import { SheetView } from "./SheetView";

/** How long a scroll by hand keeps the auto-scroll away. */
const MANUAL_SCROLL_MS = 4000;
/** Never extrapolate further than this past the last status: a stalled engine stops the sheet. */
const MAX_AHEAD_S = 0.25;

interface Props {
  sheet: CompiledSheet;
  sections: SheetSection[];
  /** Where the current line is held, as a share of the visible height (0.5 = the middle). */
  focus?: number;
}

export const SheetLive = memo(function SheetLive({ sheet, sections, focus: hold = 0.5 }: Props) {
  const scroller = useRef<HTMLDivElement | null>(null);
  const nowRef = useRef<HTMLSpanElement | null>(null);
  const nextRef = useRef<HTMLSpanElement | null>(null);
  const beatsRef = useRef<HTMLSpanElement | null>(null);

  useEffect(() => {
    const box = scroller.current;
    const nowEl = nowRef.current;
    const nextEl = nextRef.current;
    const beatsEl = beatsRef.current;
    if (!box || !nowEl || !nextEl || !beatsEl) return;
    const els: (HTMLElement | undefined)[] = [];
    box.querySelectorAll<HTMLElement>("[data-i]").forEach((el) => {
      els[Number(el.dataset.i)] = el;
    });

    let point: RunPoint = runPoint(currentStatus());
    let t0 = performance.now();
    let raf = 0;
    let lastKey = "";
    let lastCur = -1;
    let lastChord = -1;
    let lastFocus = -2;
    let lastNow = "";
    let lastNext = "";
    let lastBeat = -2;
    let lastBpb = 0;
    let manualUntil = 0;
    let resume: number | undefined;

    const setText = (el: HTMLElement, text: string, rec: boolean, last: string): string => {
      const key = `${rec ? 1 : 0}${text}`;
      if (key === last) return last;
      el.textContent = text;
      el.classList.toggle("rec", rec);
      return key;
    };

    const frame = () => {
      raf = 0;
      const playing = point.phase === "count_in" || point.phase === "running";
      const dt = playing ? Math.min(MAX_AHEAD_S, (performance.now() - t0) / 1000) : 0;
      const at = sheetAt(sheet, sections, point, dt);
      const st = sheetState(sheet, at);

      // Classes: only when the current item or the directions in force change.
      const key = `${st.current}|${st.pastBefore}|${st.active.join(",")}`;
      if (key !== lastKey) {
        lastKey = key;
        sheet.items.forEach((item, i) => {
          const el = els[i];
          if (!el || item.kind === "part") return;
          const active = st.active.includes(i);
          el.classList.toggle("past", i < st.pastBefore && !active);
          el.classList.toggle("cur", i === st.current);
          el.classList.toggle("active", active);
        });
      }
      // Progress of the current item and the chord that sounds.
      if (st.current !== lastCur) {
        const old = els[lastCur];
        old?.querySelector<HTMLElement>(".sh-prog")?.style.setProperty("--p", "0");
        old?.querySelectorAll(".sh-chip.on").forEach((c) => c.classList.remove("on"));
        lastCur = st.current;
        lastChord = -1;
      }
      const cur = els[st.current];
      if (cur) {
        cur.querySelector<HTMLElement>(".sh-prog")?.style.setProperty("--p", st.progress.toFixed(4));
        if (st.chord !== lastChord) {
          cur.querySelectorAll(".sh-chip").forEach((c, k) => c.classList.toggle("on", k === st.chord));
          lastChord = st.chord;
        }
      }

      // NOW / NEXT.
      const now = at === null ? "–" : at.wait > 0 ? T.countIn : (st.now?.text ?? "–");
      lastNow = setText(nowEl, now, at !== null && at.wait === 0 && !!st.now?.rec, lastNow);
      const next = st.next
        ? `${at === null ? "at the start" : inBarsText(st.next.inBars)} · ${st.next.text}`
        : at === null
          ? "–"
          : T.end;
      lastNext = setText(nextEl, next, !!st.next?.rec, lastNext);

      // The beat, extrapolated like the position.
      const bpb = Math.max(1, Math.min(16, point.beatsPerBar));
      if (bpb !== lastBpb) {
        beatsEl.replaceChildren(...Array.from({ length: bpb }, () => document.createElement("i")));
        lastBpb = bpb;
        lastBeat = -2;
      }
      const beat = playing ? Math.floor(point.beat - 1 + point.inBeat + (dt * point.bpm) / 60) % bpb : -1;
      if (beat !== lastBeat) {
        beatsEl.querySelectorAll("i").forEach((d, k) => d.classList.toggle("on", k === beat));
        lastBeat = beat;
      }

      // Keep the current line in view - unless the musician scrolled himself.
      let focus = st.current;
      if (focus < 0 && at !== null) {
        focus = sheet.items.findIndex((i) => i.kind !== "part" && i.start >= at.bar - 1e-6);
      }
      if (focus !== lastFocus && performance.now() >= manualUntil) {
        lastFocus = focus;
        const el = els[focus];
        if (!el || at === null) box.scrollTo({ top: 0, behavior: "smooth" });
        else box.scrollTo({ top: Math.max(0, el.offsetTop - box.clientHeight * hold + el.offsetHeight / 2), behavior: "smooth" });
      }

      if (playing) raf = requestAnimationFrame(frame);
    };
    const kick = () => {
      if (!raf) raf = requestAnimationFrame(frame);
    };

    const unsubscribe = subscribe((s) => {
      point = runPoint(s);
      t0 = performance.now();
      kick();
    });
    const manual = () => {
      manualUntil = performance.now() + MANUAL_SCROLL_MS;
      window.clearTimeout(resume);
      resume = window.setTimeout(() => {
        lastFocus = -2;
        kick();
      }, MANUAL_SCROLL_MS + 50);
    };
    const onPointer = (e: PointerEvent) => {
      // A press on the scrollbar (the box itself), not on a line.
      if (e.target === box) manual();
    };
    const onKey = (e: KeyboardEvent) => {
      if (["ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End"].includes(e.key)) manual();
    };
    // A new size (the window was resized, the font grew): find the current line again.
    const onResize = () => {
      lastFocus = -2;
      kick();
    };
    const resized = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(onResize);
    resized?.observe(box);
    box.addEventListener("wheel", manual, { passive: true });
    box.addEventListener("touchmove", manual, { passive: true });
    box.addEventListener("pointerdown", onPointer);
    box.addEventListener("keydown", onKey);
    kick();
    return () => {
      unsubscribe();
      cancelAnimationFrame(raf);
      window.clearTimeout(resume);
      resized?.disconnect();
      box.removeEventListener("wheel", manual);
      box.removeEventListener("touchmove", manual);
      box.removeEventListener("pointerdown", onPointer);
      box.removeEventListener("keydown", onKey);
    };
  }, [sheet, sections, hold]);

  return (
    <>
      <div className="sheet-now">
        <div className="row">
          <span className="k">NOW</span>
          <span className="v" ref={nowRef}>
            –
          </span>
          <span className="sheet-beats" ref={beatsRef} />
        </div>
        <div className="row next">
          <span className="k">NEXT</span>
          <span className="v" ref={nextRef}>
            –
          </span>
        </div>
      </div>
      <div className="sheet-scroll" ref={scroller} tabIndex={0}>
        <SheetView sheet={sheet} />
      </div>
    </>
  );
});
