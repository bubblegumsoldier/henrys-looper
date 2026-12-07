//! The song timeline above the stage (design/concepts/manuscript-v3, `timeline-zoom.html`): the
//! sections as segments - past ones tinted, the running one with an ink top edge and NOW, the armed
//! next one amber and dotted with UP NEXT - a marker for "now", bar numbers, and on the right the
//! zoom (10 / 50 / 100 %) with a mini-map of the whole song. A click on a section opens it in the
//! Arrangement.
//!
//! Rendering discipline: React draws the sections and ticks once per score, zoom and width. The
//! movement is four CSS custom properties written from a `requestAnimationFrame` loop
//! (`--tl-now`, `--tl-start`, extrapolated between two status events at the tempo), and all of them
//! end in `transform` - no layout per frame. Section *states* (past/now/next, the pass) change a few
//! times per song and are the only thing that renders.

import { memo, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { gotoAddress, TIMELINE_ZOOM } from "../midi/addresses";
import { useStatusEffect, useStatusSlice } from "../status";
import { runPoint, type RunPoint } from "../sheet/position";
import type { CompiledScore, LooperStatus } from "../types";
import { labelRight, songLength, songNow, tlLabel, tlSections, tlTicks, tlWindow, ZOOM_STEPS, type TlSection } from "./timeline";
import { setTimelineZoom, useTimelineZoom } from "./timelineZoom";
import { requestSectionFocus } from "../arrangement/focusRequest";

interface Props {
  compiled: CompiledScore;
  onOpenArrangement: () => void;
}

/** What changes the drawing: the phase, the sounding section, the armed one, the pass. */
function pickRun(s: LooperStatus): string {
  const sc = s.score;
  if (!sc) return "";
  const armed = sc.armed ? (sc.armed.count_in ? "c" : String(sc.armed.section ?? "end")) : "";
  return `${sc.phase}|${sc.section ?? ""}|${armed}|${sc.pass}`;
}

export function SongTimeline({ compiled, onOpenArrangement }: Props) {
  const sections = useMemo(() => tlSections(compiled), [compiled]);
  const total = songLength(sections);
  const zoom = useTimelineZoom();
  const run = useStatusSlice(pickRun);
  const [phase, sectionRaw, armedRaw, passRaw] = run.split("|");
  const current = sectionRaw === "" ? null : Number(sectionRaw);
  const armedTo = armedRaw === "" ? null : armedRaw === "c" ? 0 : armedRaw === "end" ? null : Number(armedRaw);
  const pass = Number(passRaw) || 0;
  const done = phase === "finished" || phase === "stopped";

  const root = useRef<HTMLDivElement | null>(null);
  const view = useRef<HTMLDivElement | null>(null);
  const pos = useRef<HTMLSpanElement | null>(null);
  const nowSec = useRef<HTMLButtonElement | null>(null);
  const [width, setWidth] = useState(1000);

  useEffect(() => {
    const el = view.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setWidth(Math.max(100, Math.round(e.contentRect.width))));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // --- movement: the newest status plus the time since, a frame at a time -------------------
  const last = useRef<{ p: RunPoint; t: number }>({ p: runPoint({ score: null } as unknown as LooperStatus), t: 0 });
  useStatusEffect((s) => {
    last.current = { p: runPoint(s), t: performance.now() };
  });
  const geometry = useRef({ sections, total, zoom, width });
  geometry.current = { sections, total, zoom, width };

  useEffect(() => {
    let frame = 0;
    let shown = { now: -1, start: -1, size: -1, label: "", right: -1, labX: 0, labEl: null as HTMLElement | null };
    const draw = () => {
      frame = requestAnimationFrame(draw);
      const el = root.current;
      if (!el) return;
      const { sections: secs, total: len, zoom: z, width: px } = geometry.current;
      const { p, t } = last.current;
      // A status is due every 50 ms; never run on for more than a beat or so without one.
      const dt = Math.min(0.3, (performance.now() - t) / 1000);
      const now = songNow(secs, p, dt) ?? (p.phase === "finished" || p.phase === "stopped" ? len : 0);
      const w = tlWindow(len, z, now);
      const r = (v: number) => Math.round(v * 2000) / 2000;
      if (r(now) !== shown.now) el.style.setProperty("--tl-now", String(r(now)));
      if (r(w.start) !== shown.start) el.style.setProperty("--tl-start", String(r(w.start)));
      if (r(w.size) !== shown.size) el.style.setProperty("--tl-size", String(r(w.size)));
      // "Bar 31.2 of 56" - the bar on the song's timeline and the beat.
      const label =
        p.phase === "running" || p.phase === "count_in"
          ? `Bar ${Math.floor(now) + 1}.${Math.min(p.beatsPerBar, Math.floor((now % 1) * p.beatsPerBar) + 1)} of ${len}`
          : `${len} bars`;
      if (label !== shown.label && pos.current) pos.current.textContent = label;
      // The running section's label on the side of the marker with more room.
      const sec = p.section !== null ? secs[p.section] : undefined;
      if (sec && nowSec.current) {
        const left = Math.max(sec.start, w.start);
        const right = Math.min(sec.start + sec.bars, w.start + w.size);
        const side = labelRight(left, right, now) ? 1 : 0;
        const el2 = nowSec.current;
        if (side !== shown.right || el2 !== shown.labEl) el2.classList.toggle("right", side === 1);
        // Keep the label inside the visible part of the section (it may reach out of the window).
        const ppb = px / Math.max(w.size, 0.001);
        const labX = Math.round(side ? -(sec.start + sec.bars - right) * ppb : (left - sec.start) * ppb);
        if (labX !== shown.labX || el2 !== shown.labEl) el2.style.setProperty("--lab-x", `${labX}px`);
        shown = { ...shown, right: side, labX, labEl: el2 };
      }
      shown = { ...shown, now: r(now), start: r(w.start), size: r(w.size), label };
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
  }, []);

  const size = tlWindow(total, zoom, 0).size;
  const pxPerBar = width / size;
  const bpb = compiled.beats_per_bar || 4;
  const ticks = useMemo(() => tlTicks(total, pxPerBar, bpb), [total, pxPerBar, bpb]);
  const pct = Math.round(zoom * 100);
  const curName = current !== null ? sections[current]?.name : phase === "idle" ? "Ready" : phase === "count_in" ? "Count-in" : done ? "Finished" : "";

  const open = (i: number) => {
    requestSectionFocus(i);
    onOpenArrangement();
  };

  return (
    <div
      className="tl"
      ref={root}
      style={{ "--tl-total": Math.max(total, 1), "--tl-size": size, "--tl-start": 0, "--tl-now": 0 } as CSSProperties}
    >
      <div className="tl-head">
        <span className="k">Song · {compiled.title}</span>
        <span className="t">{curName}</span>
        <span className="p" ref={pos}>
          {total} bars
        </span>
      </div>
      <div className="tl-view" ref={view}>
        <div className="tl-song">
          <Sections
            sections={sections}
            pxPerBar={pxPerBar}
            current={current}
            armedTo={armedTo}
            pass={pass}
            done={done}
            nowRef={nowSec}
            onOpen={open}
          />
          <Ticks ticks={ticks} total={total} />
          <i className="tl-wash" />
          <i className="tl-past" />
          <span className="tl-markl">
            <i className="tl-mark" />
          </span>
        </div>
      </div>
      <div className="tl-side">
        <div className="zoom" role="group" aria-label="Timeline zoom" data-midi={TIMELINE_ZOOM} title="Timeline zoom · keys + and −">
          {ZOOM_STEPS.map((z) => (
            <button key={z} className={Math.round(z * 100) === pct ? "on" : ""} onClick={() => setTimelineZoom(z)} aria-pressed={Math.round(z * 100) === pct}>
              {Math.round(z * 100)} %
            </button>
          ))}
        </div>
        <div className="mini" aria-hidden>
          {sections.slice(1).map((s) => (
            <i key={s.index} style={{ left: `${(s.start / Math.max(total, 1)) * 100}%` }} />
          ))}
          <span className="win" />
          <span className="dotl">
            <span className="dot" />
          </span>
        </div>
        <span className="hint">
          {pct !== 10 && pct !== 50 && pct !== 100 ? `${pct} % · ` : ""}+ / − zoom · click a section
        </span>
      </div>
    </div>
  );
}

interface SectionsProps {
  sections: TlSection[];
  pxPerBar: number;
  current: number | null;
  armedTo: number | null;
  pass: number;
  done: boolean;
  nowRef: React.MutableRefObject<HTMLButtonElement | null>;
  onOpen: (index: number) => void;
}

const Sections = memo(function Sections({ sections, pxPerBar, current, armedTo, pass, done, nowRef, onOpen }: SectionsProps) {
  const total = songLength(sections) || 1;
  return (
    <>
      {sections.map((s) => {
        const past = done || (current !== null && s.index < current);
        const now = s.index === current;
        const next = !now && armedTo !== null && s.index === armedTo;
        const cls = past ? " past" : now ? " now" : next ? " next" : "";
        const show = tlLabel(s.bars * pxPerBar);
        let sub: React.ReactNode = show.sub ? `${s.bars} bars` : null;
        if (s.untilRelease && show.release && !now) {
          sub = (
            <>
              {s.bars} bars · <span className="rel">until Release</span>
            </>
          );
        }
        if (now) {
          sub = s.untilRelease ? (
            show.release ? (
              <>
                <span className="rel">until Release</span> · pass {Math.max(1, pass)}
              </>
            ) : (
              `pass ${Math.max(1, pass)}`
            )
          ) : show.sub ? (
            `${s.bars} bars`
          ) : null;
        }
        return (
          <button
            key={s.index}
            ref={now ? nowRef : undefined}
            className={`tl-sec${cls}`}
            style={{ left: `${(s.start / total) * 100}%`, width: `${(s.bars / total) * 100}%` }}
            data-midi={gotoAddress(s.index)}
            onClick={() => onOpen(s.index)}
            title={`${s.letter} ${s.name} · ${s.bars} bars${s.untilRelease ? " · loops until Release" : ""} - click to open it in the Arrangement`}
          >
            <span className="lab">
              <span className="l">{s.letter}</span>
              {show.name && <span className="n">{s.name}</span>}
              {now && show.tag && <span className="tl-tag now">Now</span>}
              {next && show.tag && <span className="tl-tag next">Up next</span>}
              {sub && <span className="sb">{sub}</span>}
            </span>
          </button>
        );
      })}
    </>
  );
});

const Ticks = memo(function Ticks({ ticks, total }: { ticks: ReturnType<typeof tlTicks>; total: number }) {
  const t = Math.max(total, 1);
  return (
    <div className="tl-ticks">
      {ticks.map((k, n) => (
        <i key={n} className={k.kind === "major" ? "m" : k.kind === "beat" ? "bt" : ""} style={{ left: `${(k.at / t) * 100}%` }}>
          {k.label !== undefined && <span>{k.label}</span>}
        </i>
      ))}
    </div>
  );
});
