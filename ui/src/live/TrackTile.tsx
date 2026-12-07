//! One track on stage, as a Folio card (design/concepts/manuscript-v3/live.html): kicker (number,
//! name, input, effects, layers), the headline word of what it does, the loop as a line, what comes
//! next, its levels, and two rows of buttons. Readable from two metres; the big buttons 58 px tall.
//!
//! Re-renders only when the track's structure signature changes (see `status.ts`); the meters draw
//! themselves.

import { memo, useCallback, type CSSProperties } from "react";
import { HMeter } from "./HMeter";
import { api } from "../api";
import { confirmAction } from "../dialogs";
import { run } from "../shell/notes";
import type { TrackActions } from "./TrackDetail";
import { trackAddress } from "../midi/addresses";
import { Icon } from "../shell/Icon";
import { FX_LETTER, FX_NAME, fxOnList } from "../mixer/fxModel";
import {
  ENGINE_STATE_KIND,
  PENDING,
  SCORE_STATE,
  SCORE_STATE_KIND,
  STATE_ICON,
  STATE_WORD,
  T,
  bars,
  countdown,
  num,
  type StateKind,
} from "../shell/terms";
import type { LooperStatus, LooperTrackStatus, ScoreState } from "../types";

/** "Clear track", asked first: every layer of this track is gone afterwards. */
export function clearTrackAsked(track: number, name: string): void {
  void confirmAction(`Clear track "${name}" deletes every layer of it.`, T.clearTrack, T.clearTrack).then((ok) => {
    if (ok) run(() => api.trackClear(track));
  });
}

/** The identity colour of a track: --trk-1 … --trk-8, by position. */
export function trackColor(index: number): string {
  return `var(--trk-${(index % 8) + 1})`;
}

/** What the tile shows as the track's state - monitoring counts as a state only while nothing plays. */
export function trackKind(t: LooperTrackStatus): StateKind {
  const kind = ENGINE_STATE_KIND[t.state] ?? "stop";
  if ((kind === "empty" || kind === "ready") && t.monitor) return "hear";
  if (kind === "empty") return "stop";
  return kind;
}

function stateLine(t: LooperTrackStatus, kind: StateKind, barInLoop: number, loopBars: number, latchMode: boolean): string {
  const loop = t.loop_seconds > 0 ? `${T.loop} ${bars(loopBars)} · ${num(t.loop_seconds)} s` : T.noLoop;
  switch (kind) {
    case "rec":
      return `${T.bar} ${barInLoop} / ${loopBars} · ${t.channels_label === "stereo" ? T.stereo : T.mono}`;
    case "dub":
      // A continuous overdub that was switched off still finishes its pass - say so, or the
      // musician presses O again thinking it did not take.
      if (latchMode && !t.latched) return `${T.lastPass} · ${T.bar} ${barInLoop} / ${loopBars}`;
      return `${T.bar} ${barInLoop} / ${loopBars}`;
    case "armed":
      return t.pending_kind === "overdub" ? "overdub waits for the grid" : "record waits for the grid";
    case "hear":
      return t.loop_seconds > 0 ? `input live · ${loop}` : "input live · no loop";
    default:
      return loop;
  }
}

interface Props {
  track: LooperTrackStatus;
  selected: boolean;
  onSelect: (track: number) => void;
  onDetail: (track: number) => void;
  actions: TrackActions;
  /** What happens to this track next (the next section of the score), or null. */
  next: ScoreState | null;
  /** The name of that next section, for "next — Bridge: Play". */
  nextName: string | null;
  /** Bar inside the loop, for the recording/overdub sub line. */
  barInLoop: number;
  loopBars: number;
  /** O keeps overdubbing until pressed again (free looping, `overdub_mode: latch`). */
  latchMode: boolean;
  /** The clock runs (and is not counting in): there is a bar line for a stop to wait for. */
  clockRuns: boolean;
}

/**
 * The stop button, split in two: the big part stops at the end of the bar (key S) and, while that
 * stop waits, takes it back; the small red square on its right stops now, mid-bar (Shift+S). No
 * dialog - the colour and the tooltip are the warning. One control, the width the single button
 * had.
 */
export function StopSplit({
  track,
  clockRuns,
  onStop,
  onStopNow,
}: {
  track: LooperTrackStatus;
  clockRuns: boolean;
  onStop: () => void;
  onStopNow: () => void;
}) {
  const i = track.index;
  const writing = track.state === "recording" || track.state === "overdub";
  const waits = track.pending_kind === "stop";
  let sub: string;
  let title: string;
  if (track.state === "armed") {
    sub = "cancels the take";
    title = `${T.stop} · key S: the recording that waits for its start is cancelled`;
  } else if (waits) {
    sub = "cancel";
    title = writing
      ? `The take ends at the end of the bar - press again to let it run on · key S`
      : `Stops at the end of the bar - press again to cancel · key S`;
  } else if (writing) {
    sub = "at bar end";
    title = `${T.stop} · key S: the take ends at the end of the bar, then the loop plays`;
  } else if (!clockRuns) {
    sub = "at once";
    title = `${T.stop} · key S: the clock stands, so it stops at once`;
  } else {
    sub = "at bar end";
    title = `${T.stopBarEnd} · key S: the loop plays to the end of the bar, then stops`;
  }
  const nowTitle = writing
    ? `${T.stopNow} · Shift+S: a take is never cut mid-bar - it ends at the end of the bar`
    : `${T.stopNow} (cuts the loop mid-bar) · Shift+S`;
  return (
    <div className={`tsplit${waits ? " waits" : ""}`} role="group" aria-label={T.stop}>
      <button
        className={`tb b stop sp-main${waits ? " pend" : ""}`}
        data-midi={trackAddress(i, "stop")}
        aria-label={waits ? `${T.stop}: armed, press to cancel` : `${T.stop} ${sub}`}
        onClick={(e) => {
          e.stopPropagation();
          onStop();
        }}
        title={title}
      >
        <Icon name={waits ? "armed" : "stop"} />
        <span className="sp-l">
          <b>{T.stop}</b>
          <small>{sub}</small>
        </span>
      </button>
      <button
        className="tb b sp-now"
        data-midi={trackAddress(i, "stop_now")}
        aria-label={T.stopNow}
        onClick={(e) => {
          e.stopPropagation();
          onStopNow();
        }}
        title={nowTitle}
      >
        <Icon name="stop" />
      </button>
    </div>
  );
}

/** The headline word: what the track does now, as one word readable from two metres. */
const HEAD_WORD: Record<StateKind, string> = {
  rec: "Recording",
  dub: "Overdub",
  play: "Playing",
  stop: "Stopped",
  hear: "Monitor",
  armed: "Armed",
  empty: "Empty",
  ready: "Ready",
};

/** What a pending action is called in the headline while it waits for its grid line. */
const PENDING_HEAD: Record<string, string> = { rec: "Record", dub: "Overdub", play: "Play", stop: "Stopping" };

/**
 * The loop as a line: one tick per bar, what has been played, the playhead. `--lp` (0..1, where in
 * the loop) and `--le` (end of the current bar) are written by the Live root on every status, not
 * rendered - see `LiveView`.
 */
function LoopLine({ loopBars, kind, pendingStop, notes }: { loopBars: number; kind: StateKind; pendingStop: boolean; notes: number }) {
  const n = Math.max(1, Math.min(loopBars || 1, 32));
  const labels = n <= 8;
  const ticks = n <= 16;
  return (
    <div className={`loop ${kind}`} aria-hidden>
      <i className="base" />
      {ticks &&
        Array.from({ length: n + 1 }, (_, b) => (
          <i key={b} className="tick" style={{ left: b === n ? "calc(100% - 1px)" : `${(b / n) * 100}%` }} />
        ))}
      {labels &&
        Array.from({ length: n }, (_, b) => (
          <span key={b} className="lbl" style={{ left: `${(b / n) * 100}%` }}>
            {b + 1}
          </span>
        ))}
      {notes > 0 && (
        <span className="notes">
          {Array.from({ length: Math.min(notes, 48) }, (_, k) => (
            <i key={k} style={{ left: `${((k + 0.5) / Math.min(notes, 48)) * 100}%` }} />
          ))}
        </span>
      )}
      <i className={`prog${kind === "dub" ? " dbl" : ""}`} />
      {kind === "rec" && <i className="todo" />}
      {pendingStop && <i className="pend" />}
      {pendingStop && <i className="stopmark" />}
      <span className="phl">
        <i className="ph" />
      </span>
    </div>
  );
}

function TrackTileInner({ track, selected, onSelect, onDetail, actions, next, nextName, barInLoop, loopBars, latchMode, clockRuns }: Props) {
  const i = track.index;
  const kind = trackKind(track);
  const pending = track.pending_kind ? PENDING[track.pending_kind] : null;
  const empty = track.state === "empty";
  const inPeaks = useCallback((s: LooperStatus) => s.tracks[i]?.input_peaks ?? [0], [i]);
  const outPeaks = useCallback((s: LooperStatus) => s.tracks[i]?.output_peaks ?? [0, 0], [i]);

  // Layer dots: at least three places, one per layer beyond that; the one being written glows. The
  // placeholder a `stack` keeps while its first pass stayed empty is not a layer and not counted.
  const layers = track.layers.filter((l) => !l.placeholder);
  const writing = track.state === "overdub" || track.state === "recording";
  const dotCount = Math.max(3, layers.length + (writing && track.state === "recording" ? 1 : 0));
  const dots = Array.from({ length: Math.min(dotCount, 8) }, (_, n) => {
    const layer = layers[n];
    if (writing && n === (track.state === "recording" ? 0 : layers.length - 1)) return track.state === "recording" ? "wr" : "w";
    if (layer) return layer.muted ? "muted" : "on";
    return "";
  });

  // "Overdub next" wins over the record's own countdown: it is what happens at the loop end.
  const overdubNext = track.latched && (track.state === "recording" || track.state === "armed");
  const muted = track.muted && kind !== "rec" && kind !== "dub";
  const waits = pending !== null || kind === "armed";

  // The headline: the state, or the pending action with its countdown, or "Muted".
  let headKind: string = kind;
  let head = HEAD_WORD[kind];
  let headIcon = STATE_ICON[kind];
  let count: { n: number; unit: string } | null = null;
  if (pending && track.pending_kind && !writing) {
    headKind = "pend";
    head = PENDING_HEAD[pending] ?? STATE_WORD[pending];
    headIcon = "armed";
  } else if (kind === "armed") {
    headKind = "pend";
    head = track.pending_kind === "overdub" ? "Overdub" : "Record";
    headIcon = "armed";
  } else if (muted) {
    headKind = "muted";
    head = T.muted;
    headIcon = "mute";
  }
  if (pending && track.pending_kind) {
    count =
      track.pending_bars > 0
        ? { n: track.pending_bars + (track.pending_beats > 0 ? 1 : 0), unit: track.pending_bars + (track.pending_beats > 0 ? 1 : 0) === 1 ? "bar" : "bars" }
        : { n: Math.max(track.pending_beats, 0), unit: track.pending_beats === 1 ? "beat" : "beats" };
  }

  const midiNotes = track.midi_loop ? track.layers.reduce((n, l) => n + (l.notes ?? 0), 0) : 0;
  let sub = stateLine(track, kind, barInLoop, loopBars, latchMode);
  if (track.midi_loop && !writing) sub = `${T.midiLoop} · ${midiNotes} ${T.notes}`;
  else if (kind === "rec") sub += ` · ${T.layer.toLowerCase()} 1`;
  else if (kind === "dub") sub = `${T.layer} ${Math.max(1, layers.length)} · ${sub}`;
  else if (kind === "play" && layers.length > 0) sub += ` · ${layers.length} ${layers.length === 1 ? "layer" : "layers"}`;
  if (headKind === "pend" && pending === "stop") sub = `${HEAD_WORD[kind]} · ${clockRuns ? "stops at bar end" : "stops at once"}`;
  if (muted) sub = `${HEAD_WORD[kind]} · silent · ${layers.length} ${layers.length === 1 ? "layer" : "layers"}`;

  // The line under the loop: the countdown, else what the score does with this track next.
  let nextLine: React.ReactNode = null;
  if (overdubNext) {
    nextLine = (
      <b className="pend">
        <Icon name="armed" />
        {T.overdubNext}
      </b>
    );
  } else if (pending && track.pending_kind && count) {
    nextLine = (
      <>
        <b className="pend">
          <Icon name="armed" />
          {pending === "stop" ? T.stop : STATE_WORD[pending]} in {countdown(track.pending_bars, track.pending_beats)}
        </b>
        <span>· press {pending === "stop" ? T.stop : STATE_WORD[pending]} again to cancel</span>
      </>
    );
  } else if (next) {
    const nk = SCORE_STATE_KIND[next];
    nextLine = (
      <>
        <span>next{nextName ? ` — ${nextName}:` : ":"}</span>
        <b className={nk}>{SCORE_STATE[next]}</b>
      </>
    );
  } else if (track.monitor && track.instrument) {
    nextLine = (
      <>
        <b className="hear">
          <Icon name="hear" />
          {T.monitor} on
        </b>
        <span>· you hear what you play</span>
      </>
    );
  } else if (track.monitor) {
    nextLine = (
      <>
        <b className="hear">
          <Icon name="hear" />
          {T.monitor} on
        </b>
        <span>· input heard</span>
      </>
    );
  }

  const cardClass =
    `card track-card s-${kind}` +
    (waits ? " s-pend" : "") +
    (muted ? " s-muted" : "") +
    (selected ? " sel" : "");

  return (
    <article className={cardClass} data-track={i} style={{ "--c": trackColor(i) } as CSSProperties} onClick={() => onSelect(i)}>
      {selected && <span className="seltag">Selected</span>}
      <div className="ck">
        <span className="num" title="This digit selects the track">
          {i + 1}
        </span>
        <b className="tname">{track.name}</b>
        <span className="tin">{track.midi_loop || track.instrument ? T.midiIn : `${T.input} ${track.input_channels.join("–")}`}</span>
        <FxLetters track={track} />
        <span className="lay" title={`${layers.length} ${layers.length === 1 ? "layer" : "layers"}`}>
          {dots.map((d, n) => (
            <i key={n} className={d} />
          ))}
        </span>
        <button
          className="ico"
          data-midi={trackAddress(i, "clear")}
          disabled={empty && !writing}
          onClick={(e) => {
            e.stopPropagation();
            clearTrackAsked(i, track.name);
          }}
          title={`${T.clearTrack} · key C (asks first)`}
          aria-label={T.clearTrack}
        >
          <Icon name="trash" />
        </button>
        <button
          className="ico"
          onClick={(e) => {
            e.stopPropagation();
            onDetail(i);
          }}
          title="Pan, sends, latency, effects, layers · key I"
          aria-label="Track details"
        >
          <Icon name="more" />
        </button>
      </div>

      <div className="fade">
        <div className="hl">
          <span className={`head ${headKind}`}>
            <Icon name={headIcon} />
            {kind === "dub" && !muted && headKind === "dub" ? <u>{head}</u> : head}
          </span>
          {count && (
            <span className="cd">
              <b>{count.n}</b>
              <span>{count.unit}</span>
            </span>
          )}
        </div>
        <div className="sub">{sub}</div>
        <LoopLine loopBars={loopBars} kind={muted ? "stop" : kind} pendingStop={pending === "stop"} notes={track.midi_loop ? midiNotes : 0} />
        <div className="next">{nextLine}</div>
      </div>

      <div className="tm">
        <span>{T.input}</span>
        <HMeter pick={inPeaks} channels={1} />
        <span>{T.output}</span>
        <HMeter pick={outPeaks} channels={1} />
      </div>

      <div className="r1">
        <button
          className={`tb b rec${track.state === "recording" ? " on" : ""}${pending === "rec" ? " pend" : ""}`}
          data-midi={trackAddress(i, "record")}
          onClick={(e) => {
            e.stopPropagation();
            onSelect(i);
            actions.record(i);
          }}
          title={`${T.record} · key R`}
        >
          <Icon name="rec" />
          <span>{T.record}</span>
        </button>
        <button
          className={`tb b dub${track.state === "overdub" && (!latchMode || track.latched) ? " on" : ""}${pending === "dub" || overdubNext ? " pend" : ""}`}
          aria-pressed={latchMode ? track.latched : undefined}
          data-midi={trackAddress(i, "overdub")}
          disabled={empty && !writing && !latchMode}
          onClick={(e) => {
            e.stopPropagation();
            onSelect(i);
            actions.overdub(i);
          }}
          title={
            empty && !writing && !latchMode
              ? "Record a loop first, then overdub"
              : latchMode
                ? `${T.overdub} · key O · stays on until pressed again`
                : `${T.overdub} · key O`
          }
        >
          <Icon name="dub" />
          <span>{T.overdub}</span>
        </button>
        <button
          className={`tb b play${track.state === "playing" ? " on" : ""}${pending === "play" ? " pend" : ""}`}
          data-midi={trackAddress(i, "play")}
          disabled={empty}
          onClick={(e) => {
            e.stopPropagation();
            onSelect(i);
            actions.play(i);
          }}
          title={`${T.play} · key P`}
        >
          <Icon name="play" />
          <span>{T.play}</span>
        </button>
        <StopSplit
          track={track}
          clockRuns={clockRuns}
          onStop={() => {
            onSelect(i);
            actions.stop(i);
          }}
          onStopNow={() => {
            onSelect(i);
            actions.stopNow(i);
          }}
        />
      </div>
      <div className="r2">
        <button
          className={`tb b hear${track.monitor ? " on" : ""}`}
          data-midi={trackAddress(i, "monitor")}
          // On an instrument track the switch is for the live keys: off, they are not heard
          // (still recorded); a MIDI loop on the same instrument plays on.
          onClick={(e) => {
            e.stopPropagation();
            onSelect(i);
            actions.monitor(i, !track.monitor);
          }}
          title={
            track.instrument
              ? track.monitor
                ? `${T.monitor}: you hear what you play. Off: your playing is not heard, but still recorded${track.midi_loop ? "; the MIDI loop keeps playing" : ""} · key M`
                : `${T.monitor} off: what you play is not heard, but still recorded${track.midi_loop ? "; the MIDI loop keeps playing" : ""} · key M`
              : `${T.monitor} · key M`
          }
        >
          <Icon name="hear" />
          <span>{T.monitor}</span>
        </button>
        <button
          className="tb b undo"
          data-midi={trackAddress(i, "undo")}
          aria-label={T.undo}
          disabled={empty && !writing}
          onClick={(e) => {
            e.stopPropagation();
            onSelect(i);
            actions.undo(i);
          }}
          title={`${T.undo} · key U: the running take, or else the newest layer. Z or Backspace undoes the last take of any track.`}
        >
          <Icon name="undo" />
          <span>{T.undo}</span>
        </button>
        <button
          className={`tb b mute${track.muted ? " on" : ""}`}
          data-midi={trackAddress(i, "mute")}
          aria-pressed={track.muted}
          aria-label={T.mute}
          onClick={(e) => {
            e.stopPropagation();
            onSelect(i);
            actions.mute(i, !track.muted);
          }}
          title={`${T.mute} · key Q · silent at once, the loop keeps running in time`}
        >
          <Icon name="mute" />
          <span>{track.muted ? T.muted : T.mute}</span>
        </button>
      </div>
    </article>
  );
}

/** The built-in effects that are on, as their letters; struck through while the chain is bypassed. */
function FxLetters({ track }: { track: LooperTrackStatus }) {
  const on = track.fx ? fxOnList(track.fx) : [];
  if (!track.fx || on.length === 0) return null;
  const bypassed = track.fx.bypass;
  const names = on.map((n) => FX_NAME[n]).join(", ");
  return (
    <span
      className={`fxs${bypassed ? " byp" : ""}`}
      title={bypassed ? `${T.fxBypassedShort}: ${names} · key I` : `Effects on: ${names} · key I`}
    >
      {on.map((n) => FX_LETTER[n]).join("")}
    </span>
  );
}

export const TrackTile = memo(TrackTileInner);
