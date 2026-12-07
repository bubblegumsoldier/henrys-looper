//! Where we are, readable from across the stage - the top of the margin (the running head of the
//! Folio page): the section, bar and beat as big numbers, the beats of the bar as boxes and the
//! line that says what the runner does. Without a score the same place counts the free loop.
//!
//! Renders on a new beat at most (the clock slice); everything that moves faster is elsewhere.

import { useEffect, useState } from "react";
import { Icon } from "../shell/Icon";
import { useStatusSlice } from "../status";
import { GLOBAL } from "../midi/addresses";
import { scoreRuns, type ScoreView } from "../shell/scoreTransport";
import { PHASE, T, bars, num } from "../shell/terms";
import type { CompiledScore } from "../types";
import { sectionName } from "./timeline";

export interface Clock {
  bar: number;
  beat: number;
  bpb: number;
  unit: number;
  bars: number;
  bpm: number;
  click: boolean;
  loopSeconds: number;
  quantize: "bar" | "loop";
  /** Whether the clock runs. While it stands nothing on this panel may count or light up. */
  transport: boolean;
  /** Free looping: bars of count-in before a take on a standing clock (0 = off). */
  countInBars: number;
  /** A free-looping count-in is running. */
  countingIn: boolean;
}

interface Props {
  clock: Clock;
  score: ScoreView;
  compiled: CompiledScore | null;
  onOpenArrangement: () => void;
}

/** Minutes:seconds since the run started, ticking on its own once a second. */
function Since({ runs }: { runs: boolean }) {
  const [from, setFrom] = useState<number | null>(null);
  const [, tick] = useState(0);
  useEffect(() => {
    if (!runs) {
      setFrom(null);
      return;
    }
    setFrom((f) => f ?? Date.now());
    const id = window.setInterval(() => tick((n) => n + 1), 1000);
    return () => window.clearInterval(id);
  }, [runs]);
  if (from === null) return null;
  const s = Math.max(0, Math.floor((Date.now() - from) / 1000));
  return (
    <>
      {T.since} {Math.floor(s / 60)}:{String(s % 60).padStart(2, "0")}
    </>
  );
}

export function PositionPanel({ clock, score, compiled, onOpenArrangement }: Props) {
  // The grid can only change while every track is empty - the engine's own rule (ClockBar).
  const tempoLocked = useStatusSlice((s) => s.tracks.some((t) => t.state !== "empty"));
  const withScore = score.loaded && score.section !== null;
  const barInLoop = clock.bars > 0 ? ((clock.bar - 1) % clock.bars) + 1 : clock.bar;
  const bar = withScore ? score.bar : score.loaded ? 0 : barInLoop;
  const total = withScore ? score.barsTotal : score.loaded ? 0 : clock.bars;
  const bpb = Math.min(clock.bpb || 4, 12);
  // A standing clock lights no beat at all: "1" lit forever would read as a beat that hangs.
  const beat = !clock.transport ? 0 : withScore ? score.beat || clock.beat : clock.beat;
  const section = withScore && compiled ? compiled.sections[score.section!] : null;
  const untilRelease = section ? !section.autorelease : false;
  const runs = scoreRuns(score);

  let kicker: React.ReactNode;
  let name: React.ReactNode;
  let sub: React.ReactNode;
  if (score.loaded) {
    kicker =
      score.section !== null ? (
        <>
          {T.section} {score.section + 1} / {score.sectionCount}
        </>
      ) : (
        <>{score.sectionCount} sections</>
      );
    name = withScore ? sectionName(score.sectionId) : score.phase === "count_in" ? T.countIn : score.title;
    sub = withScore ? (
      <>
        {bars(score.barsTotal)}
        {untilRelease ? ` · ${T.loopsUntilRelease.toLowerCase()}` : section?.autorelease ? " · moves on by itself" : ""}
        {score.pass > 0 && untilRelease ? ` · ${T.pass.toLowerCase()} ${score.pass}` : ""}
      </>
    ) : (
      <>{score.phase === "idle" ? "Ready to start" : PHASE[score.phase as keyof typeof PHASE] ?? ""}</>
    );
  } else {
    kicker = <>{T.loop}</>;
    name = clock.countingIn ? T.countIn : clock.transport ? "Free looping" : T.transportStopped;
    sub = (
      <>
        {T.loop} {bars(clock.bars)} · {num(clock.loopSeconds, 1)} s ·{" "}
        {clock.quantize === "loop" ? T.quantizeLoop.toLowerCase() : T.quantizeBar.toLowerCase()}
      </>
    );
  }

  return (
    <section className="lv-pos">
      <div className="kick">{kicker}</div>
      <div className="sec-name" title={withScore ? score.sectionId : undefined}>
        {name}
      </div>
      <div className="sec-sub">{sub}</div>

      <div className="posrow">
        <div className="pos">
          <div className="kick">{T.bar}</div>
          <div className="n">{bar || "–"}</div>
          {total > 0 && <div className="of">of {total}</div>}
        </div>
        <div className="pos">
          <div className="kick">{T.beat}</div>
          <div className="n">{beat || "–"}</div>
          <div className="of">of {clock.bpb || 4}</div>
        </div>
      </div>
      <div className="beats" style={{ gridTemplateColumns: `repeat(${bpb}, 1fr)` }}>
        {Array.from({ length: bpb }, (_, i) => (
          <i key={i} className={i + 1 === beat ? "on" : i + 1 < beat ? "done" : ""} />
        ))}
      </div>

      {score.loaded ? (
        <div className={`run ${score.phase}`}>
          <Icon name={score.phase === "running" ? "play" : score.phase === "count_in" ? "metro" : score.phase === "finished" ? "check" : "stop"} />
          {PHASE[score.phase as keyof typeof PHASE] ?? ""}
          <span>
            {score.phase === "running" && score.pass > 0 ? `${T.pass} ${score.pass} · ` : ""}
            <Since runs={runs} />
          </span>
        </div>
      ) : (
        <>
          <div className={`run ${clock.transport ? "running" : "stopped"}`}>
            <Icon name={clock.transport ? "play" : "stop"} />
            {clock.transport ? "Running" : T.transportStopped}
            <span>
              <span data-midi={GLOBAL.tempo} title="MIDI Learn: map a knob to the tempo">
                {num(clock.bpm)} BPM
              </span>{" "}
              · {clock.bpb}/{clock.unit}
            </span>
          </div>
          {tempoLocked && (
            <div className="lv-note" title={T.tempoLocked}>
              <Icon name="lock" />
              Tempo locked · {T.clearAll} to change
            </div>
          )}
          <p className="free">
            No score loaded. Write or load one in{" "}
            <button className="linkish" onClick={onOpenArrangement}>
              {T.arrangement}
            </button>
            .
          </p>
        </>
      )}
    </section>
  );
}
