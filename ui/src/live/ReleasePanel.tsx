//! The one control that matters on stage, in the margin under the position, and what belongs with
//! it: Stop all, then the colophon - tempo, time signature, click, count-in.
//!
//! With a score the whole block **is** the Release button (`transport.next`): ready to start (then
//! it is Start, `transport.start`), waiting for Release, a switch armed with its countdown (amber,
//! dotted - the shape of every pending action), the end (Back to start). Without a score the same
//! place shows the free looper's next event - a take armed on some track, with its countdown - and
//! the button under it becomes Start/Stop of the clock (`transport.toggle`, Space); grid, click,
//! count-in and the clock bar (tempo, metre, loop length, Clear all) follow in the colophon.

import { setConfig } from "../setup/config";
import { api } from "../api";
import { FREE_TRANSPORT, GLOBAL, TRANSPORT, quantizeAddress } from "../midi/addresses";
import { Icon } from "../shell/Icon";
import { run } from "../shell/notes";
import { freeTransport, scoreCanStart, scoreNext, scoreRewind, scoreRuns, scoreStart, scoreStopAll, type ScoreView } from "../shell/scoreTransport";
import { STATE_WORD, T, bars, countdown, countInWord, num, PENDING } from "../shell/terms";
import { nextCountIn, setRunCountIn } from "../arrangement/countIn";
import type { CompiledScore, LooperTrackStatus } from "../types";
import type { Clock } from "./PositionPanel";
import { ClickSwitch } from "../shell/ClickSwitch";
import { ClockBar } from "./ClockBar";
import { sectionName } from "./timeline";

function Countdown({ barsLeft }: { barsLeft: number }) {
  const n = Math.max(1, Math.min(barsLeft + 1, 8));
  return (
    <div className="cdn" style={{ gridTemplateColumns: `repeat(${n}, 1fr)` }}>
      {Array.from({ length: n }, (_, i) => (
        <i key={i} className={i === 0 ? "cur" : "on"} />
      ))}
    </div>
  );
}

interface Props {
  score: ScoreView;
  compiled: CompiledScore | null;
  clock: Clock;
  tracks: LooperTrackStatus[];
}

export function ReleasePanel({ score, compiled, clock, tracks }: Props) {
  if (!score.loaded) return <FreePanel clock={clock} tracks={tracks} />;

  const runs = scoreRuns(score);
  const armed = score.armed;
  const section = compiled && score.section !== null ? compiled.sections[score.section] : null;
  const nextIndex = armed?.section ?? (score.section !== null ? score.section + 1 : 0);
  const nextSection = compiled?.sections[nextIndex] ?? null;
  const over = score.phase === "finished" || score.phase === "stopped";
  const enabled = runs || over;

  let cls = "release";
  let kick: React.ReactNode;
  let to: React.ReactNode = null;
  let when: React.ReactNode = null;
  let meter: React.ReactNode = null;

  if (score.phase === "idle") {
    cls += " ready";
    kick = (
      <>
        <Icon name="start" />
        {T.start}
      </>
    );
    to = (
      <>
        <span>→</span> {sectionName(compiled?.sections[0]?.id ?? "section 1")}
      </>
    );
    when = (
      <>
        Press <b>{T.start}</b> or Space · {T.countIn.toLowerCase()} {countInWord(score.countInBars)}
      </>
    );
  } else if (over) {
    cls += " done";
    kick = (
      <>
        <Icon name={score.phase === "finished" ? "check" : "stop"} />
        {score.phase === "finished" ? "Score finished" : "Stopped"}
      </>
    );
    to = <>Back to start</>;
    when = <>Clears every track and returns to the first section</>;
  } else if (armed?.countIn) {
    cls += " armed";
    kick = (
      <>
        <Icon name="metro" />
        {T.countIn} · {countInWord(score.countInBars)}
      </>
    );
    to = (
      <>
        <span>→</span> {sectionName(armed.label)}
      </>
    );
    when = (
      <>
        {T.bar.toLowerCase()} 1 in <b>{countdown(armed.bars, armed.beats)}</b> · {T.stopAll} cancels
      </>
    );
    meter = <Countdown barsLeft={armed.bars} />;
  } else if (armed) {
    cls += " armed";
    kick = (
      <>
        <Icon name="armed" />
        {T.release} armed
      </>
    );
    to = (
      <>
        <span>→</span> {armed.section === null ? T.end : sectionName(armed.label)}
      </>
    );
    const grid = section?.autorelease ? "at section end" : section?.quantize === "bar" ? T.atNextBar : T.atLoopEnd;
    when = (
      <>
        {grid} · in <b>{countdown(armed.bars, armed.beats)}</b>
      </>
    );
    meter = <Countdown barsLeft={armed.bars} />;
  } else {
    cls += " waiting";
    kick = (
      <>
        <Icon name="release" />
        {T.release}
      </>
    );
    to = (
      <>
        <span>→</span>{" "}
        {nextSection ? sectionName(nextSection.id) : score.section !== null && score.section + 1 >= score.sectionCount ? T.end : "next section"}
      </>
    );
    when = (
      <>
        {section && !section.autorelease ? T.loopsUntilRelease : "Moves on by itself"} · Space or the pedal
      </>
    );
  }

  const title =
    score.phase === "idle"
      ? `${T.start} · Space`
      : over
        ? "Back to start: clears all tracks and returns to the first section. Asks first."
        : `${T.release}: arm the switch to the next section · Space or N`;

  return (
    <div className="lv-ctl">
      <button
        className={cls}
        data-midi={score.phase === "idle" ? TRANSPORT.start : over ? undefined : TRANSPORT.next}
        disabled={score.phase === "idle" ? !scoreCanStart(score) : !enabled}
        onClick={score.phase === "idle" ? scoreStart : over ? scoreRewind : scoreNext}
        title={title}
      >
        <span className="k">
          {kick}
          {!over && <kbd>{score.phase === "idle" ? "Space" : "Space · N"}</kbd>}
        </span>
        <span className="to">{to}</span>
        <span className="when">{when}</span>
        {meter}
      </button>
      <button
        className="b dark stopall"
        data-midi={TRANSPORT.stopAll}
        disabled={!runs}
        onClick={scoreStopAll}
        title={`${T.stopAll}: every track stops and the run ends · Shift+S`}
      >
        <Icon name="stopall" />
        {T.stopAll}
        <kbd>⇧S</kbd>
      </button>
      <div className="colo">
        <span className="l">Tempo</span>
        <span className="v" data-midi={GLOBAL.tempo} title="MIDI Learn: map a knob to the tempo">
          {num(clock.bpm)} BPM
        </span>
        <span className="l">{T.timeSig}</span>
        <span className="v">
          {clock.bpb}/{clock.unit}
        </span>
        <span className="l">{T.click}</span>
        <span className="v">
          <ClickSwitch variant="row" />
        </span>
        <span className="l">{T.countIn}</span>
        <span className="v">
          <button
            className="b s"
            disabled={score.phase !== "idle"}
            onClick={() => void setRunCountIn(nextCountIn(score.countInBars))}
            title={
              score.phase === "idle"
                ? "Bars of click before the first section. Click to switch: 1 · 2 · 3 · 4 bars. Changes this run, and the score's count_in when the open song is the loaded one."
                : "The count-in can be changed before the start (or after Back to start)."
            }
          >
            {countInWord(score.countInBars)}
          </button>
        </span>
      </div>
    </div>
  );
}

/** Off -> 1 bar -> 2 bars -> off, kept for the next start like every other setting. */
function cycleCountIn(current: number): void {
  const next = current === 0 ? 1 : current === 1 ? 2 : 0;
  run(async () => {
    await api.setCountIn(next);
    setConfig((c) => ({ ...c, count_in_bars: next }));
  });
}

/** Without a score: the next thing the looper will do by itself, the clock, grid, click, tempo. */
function FreePanel({ clock, tracks }: { clock: Clock; tracks: LooperTrackStatus[] }) {
  const waiting = tracks
    .filter((t) => t.pending_kind)
    .sort((a, b) => a.pending_bars * 64 + a.pending_beats - (b.pending_bars * 64 + b.pending_beats));
  const first = waiting[0];
  const other = clock.quantize === "loop" ? "bar" : "loop";
  const word = first ? (STATE_WORD[PENDING[first.pending_kind!]] === "Stopped" ? T.stop : STATE_WORD[PENDING[first.pending_kind!]]) : "";

  let block: React.ReactNode = null;
  if (clock.countingIn && first) {
    block = (
      <section className="release armed">
        <span className="k">
          <Icon name="metro" />
          {T.countIn}
        </span>
        <span className="to">
          <span>→</span> {word} {first.name}
        </span>
        <span className="when">
          {T.bar.toLowerCase()} 1 in <b>{countdown(first.pending_bars, first.pending_beats)}</b> · R or Space cancels
        </span>
        <Countdown barsLeft={first.pending_bars} />
      </section>
    );
  } else if (first && clock.transport) {
    block = (
      <section className="release armed">
        <span className="k">
          <Icon name="armed" />
          {word} armed
        </span>
        <span className="to">
          <span>→</span> {first.name}
          {waiting.length > 1 && <span className="plus"> +{waiting.length - 1}</span>}
        </span>
        <span className="when">
          {clock.quantize === "loop" ? "at loop start" : "at next bar"} · in <b>{countdown(first.pending_bars, first.pending_beats)}</b>
        </span>
        <Countdown barsLeft={first.pending_bars} />
      </section>
    );
  } else if (!clock.transport) {
    block = (
      <section className="release free">
        <span className="k">
          <Icon name="stop" />
          {T.transportStopped}
        </span>
        <span className="to">
          <span>→</span> {T.bar.toLowerCase()} 1
        </span>
        <span className="when">
          Press <b>{T.transportStart}</b> or Space · <b>R</b> records{" "}
          {clock.countInBars > 0 ? `after ${clock.countInBars} bar${clock.countInBars === 1 ? "" : "s"} of count-in` : "from bar 1"}
        </span>
      </section>
    );
  } else {
    block = (
      <section className="release free">
        <span className="k">
          <Icon name="loop" />
          Free looping
        </span>
        <span className="to">
          {T.loop} {bars(clock.bars)}
        </span>
        <span className="when">
          keys <b>1–{Math.max(1, tracks.length)}</b> select, <b>R O P S M</b> act
        </span>
      </section>
    );
  }

  return (
    <div className="lv-ctl">
      {block}
      <button
        className={`b dark stopall transport${clock.transport ? " running" : ""}`}
        data-midi={FREE_TRANSPORT}
        onClick={() => freeTransport(!clock.transport)}
        title={
          clock.transport
            ? "Stop the clock · Space. The loops are kept and fall silent; a recording that has not reached its end is dropped, an overdub ends here."
            : "Start the clock at bar 1 · Space. Every track on play starts from the top of its loop."
        }
      >
        <Icon name={clock.transport ? "stop" : "start"} />
        {clock.transport ? T.transportStop : T.transportStart}
        <kbd>Space</kbd>
      </button>
      <div className="colo">
        <span className="l">Grid</span>
        <span className="v">
          <button
            className="b s"
            data-midi={quantizeAddress(other)}
            onClick={() => run(() => api.setQuantize(other))}
            title={
              clock.quantize === "loop"
                ? "Takes start at the next loop start. Click to start at the next bar instead."
                : "Takes start at the next bar. Click to start at the next loop start instead."
            }
          >
            <Icon name={clock.quantize === "loop" ? "loop" : "bar"} />
            {clock.quantize === "loop" ? T.quantizeLoop : T.quantizeBar}
          </button>
        </span>
        <span className="l">{T.click}</span>
        <span className="v">
          <ClickSwitch variant="row" />
        </span>
        <span className="l">{T.countIn}</span>
        <span className="v">
          <button
            className={`b s${clock.countInBars > 0 ? " on" : ""}`}
            onClick={() => cycleCountIn(clock.countInBars)}
            title="Bars of click before a take that starts the standing clock (R or O). Space starts without one. Click to switch: off · 1 bar · 2 bars."
          >
            {countInWord(clock.countInBars)}
          </button>
        </span>
      </div>
      <ClockBar clock={clock} free />
    </div>
  );
}
