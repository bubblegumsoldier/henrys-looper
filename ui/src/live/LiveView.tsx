//! The Live mode: the stage screen, Folio style (design/concepts/manuscript-v3/live.html).
//!
//! ```text
//!  [ C Chorus | D Verse 2 |▌E Chorus 2 NOW | F Bridge UP NEXT ]  [10|50|100 %]   song timeline
//!  ┌ margin ──────────┐ ┌ card ─────────┐ ┌ card ─────────┐ ┌ card ─────────┐
//!  │ SECTION 5 / 8    │ │ 1 GUITAR In 2 │ │ 2 VOICE  In 1 │ │ 3 CHOIR  In 1 │
//!  │ Chorus 2         │ │ ▶ Playing     │ │ ● Recording   │ │ ◉ Overdub     │
//!  │ 3 of 8   2 of 4  │ │ ──┼──┼─▌──┼── │ │ ...           │ │ ...           │
//!  │ ⌛ RELEASE ARMED │ │ [Rec][Dub][Play][Stop|■]  one card per track        │
//!  │ ■ Stop all       │ └───────────────┘ └───────────────┘ └───────────────┘
//!  │ Tempo · Click …  │   … a second row of cards
//!  └──────────────────┘
//! ```
//!
//! Without a score the same frame is a free looper: the position block counts the loop, the
//! Release surface shows the next armed take with its countdown, the two big buttons become the
//! grid and the click. With the engine not (yet) running it is the same stage at rest - the
//! engine starts by itself, or with the first press that needs it.
//!
//! Rendering discipline (the engine pushes 20 events a second): this component watches the track
//! *structure*, the clock (bar/beat) and the runner view, all of which change a few times a second
//! at most. Levels and the progress inside a bar are written into the DOM without a render.
//!
//! The clock can stand (free looping opens that way): then the backend reports bar 1, beat 1 and
//! `transport: false`, nothing here moves, and Space or the big Start button starts it. R on a
//! standing clock starts it too, with the take on bar 1.
//!
//! Keyboard: a digit picks a track, then R O S P M act on it, Q mutes it (at once, the loop runs on
//! in time - unlike S, which stops it), K toggles the click (in every view, `shell/ClickSwitch`), F takes the
//! selected track's effect chain in or out, I opens its details. X, V and D wait for one more digit
//! - `X 3` switches the compressor, `V 1` loads "Voice", `D 2` sets the delay to a dotted eighth,
//! exactly as in the CLI. Space/N and Shift+S belong to the score transport (see `scoreTransport`).
//! L shows or hides the sheet beside the stage (`sheet/SheetSidebar`). + and − zoom the song timeline.

import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { api } from "../api";
import { currentStatus, structureSignature, useStatusEffect, useStatusSlice } from "../status";
import { run } from "../shell/notes";
import { scoreRuns, useScore } from "../shell/scoreTransport";
import { useLoadedScore } from "../shell/scoreModel";
import { T } from "../shell/terms";
import { PositionPanel, type Clock } from "./PositionPanel";
import { ReleasePanel } from "./ReleasePanel";
import { SongTimeline } from "./SongTimeline";
import { sectionName } from "./timeline";
import { zoomStep } from "./timelineZoom";
import { TrackTile, clearTrackAsked, trackColor } from "./TrackTile";
import { HMeter } from "./HMeter";
import { clearAllAsked } from "./ClockBar";
import { TrackDetail, type TrackActions } from "./TrackDetail";
import { stopKey } from "./stopKeys";
import { DELAY_NOTES, FX_NAME, FX_PRESETS, FX_SLOT_ORDER } from "../mixer/fxModel";
import { channelActions } from "../mixer/actions";
import { SheetSidebar } from "../sheet/SheetSidebar";
import { toggleSheet } from "../sheet/layout";
import type { LooperStatus, LooperTrackStatus, ScoreState } from "../types";

type Chord = "x" | "v" | "d";

const CHORDS: Record<Chord, { title: string; options: string[] }> = {
  x: { title: "Toggle effect", options: FX_SLOT_ORDER.map((n) => FX_NAME[n]) },
  v: { title: "Load preset", options: FX_PRESETS.map((p) => p.label) },
  d: { title: "Delay note", options: DELAY_NOTES.map((n) => n.label) },
};

const CHORD_TIMEOUT_MS = 3000;

function runChord(key: Chord, digit: number, track: LooperTrackStatus, act: TrackActions): void {
  if (key === "x") {
    const name = FX_SLOT_ORDER[digit - 1];
    const effect = track.fx?.effects.find((e) => e.name === name);
    if (name && effect) act.fxEnable(track.index, name, !effect.on);
    return;
  }
  if (key === "v") {
    const preset = FX_PRESETS[digit - 1];
    if (preset) act.fxPreset(track.index, preset.name);
    return;
  }
  const note = DELAY_NOTES[digit - 1];
  if (note) act.fxDelayNote(track.index, note.name);
}

function pickClock(s: LooperStatus): Clock & { latency: number } {
  return {
    bar: s.bar,
    beat: s.beat,
    bpb: s.beats_per_bar,
    unit: s.beat_unit,
    bars: s.bars,
    bpm: s.bpm,
    click: s.click,
    loopSeconds: s.loop_seconds,
    quantize: s.quantize,
    transport: s.transport,
    countInBars: s.count_in_bars,
    countingIn: s.counting_in,
    latency: s.latency_frames,
  };
}

function sameClock(a: ReturnType<typeof pickClock>, b: ReturnType<typeof pickClock>): boolean {
  return (
    a.bar === b.bar &&
    a.beat === b.beat &&
    a.bpb === b.bpb &&
    a.unit === b.unit &&
    a.bars === b.bars &&
    a.bpm === b.bpm &&
    a.click === b.click &&
    a.loopSeconds === b.loopSeconds &&
    a.quantize === b.quantize &&
    a.transport === b.transport &&
    a.countInBars === b.countInBars &&
    a.countingIn === b.countingIn &&
    a.latency === b.latency
  );
}

const actions: TrackActions = {
  ...channelActions,
  record: (t) => run(() => api.trackRecord(t)),
  overdub: (t) => run(() => api.trackOverdub(t)),
  stop: (t) => run(() => api.trackStop(t)),
  stopNow: (t) => run(() => api.trackStopNow(t)),
  play: (t) => run(() => api.trackPlay(t)),
};

/** True while the Live area is narrower than 1200 px - the same break live.css uses. */
function useNarrow(ref: React.RefObject<HTMLElement | null>): boolean {
  const [narrow, setNarrow] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(([entry]) => setNarrow(entry.contentRect.width < 1200));
    observer.observe(el);
    return () => observer.disconnect();
  }, [ref]);
  return narrow;
}

interface Props {
  onOpenSetup: () => void;
  onOpenArrangement: () => void;
}

/**
 * Always the whole stage. Without a running engine the status is the resting one the Rust side
 * builds from the setup (or from the score about to be loaded): the same tiles and clock, meters
 * at rest, and the first press that needs the engine starts it.
 */
export function LiveView(props: Props) {
  return <Stage {...props} />;
}

function Stage({ onOpenArrangement }: Props) {
  const [selected, setSelected] = useState(0);
  const [detail, setDetail] = useState<number | null>(null);
  const clock = useStatusSlice(pickClock, sameClock);
  const score = useScore();
  const compiled = useLoadedScore();
  const overdubMode = useStatusSlice((s) => s.overdub_mode);
  // The score plans its own overdubs; the continuous one belongs to free looping.
  const latchMode = overdubMode === "latch" && !compiled;

  const signature = useStatusSlice(structureSignature);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const tracks = useMemo(() => currentStatus().tracks, [signature]);

  useEffect(() => {
    if (selected >= tracks.length && tracks.length > 0) setSelected(tracks.length - 1);
  }, [tracks.length, selected]);

  // Development only: the autopilot can open a track's details (dev/autopilot.ts).
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const onPilot = (e: Event) => {
      const d = (e as CustomEvent<{ detail?: { track?: number | null } }>).detail.detail;
      if (d && "track" in d) setDetail(d.track ?? null);
    };
    window.addEventListener("looper-autopilot", onPilot);
    return () => window.removeEventListener("looper-autopilot", onPilot);
  }, []);

  // What each track does in the section that comes next: the armed one, else the following one.
  const nextIndex =
    score.armed && !score.armed.countIn
      ? score.armed.section
      : score.armed?.countIn
        ? 0
        : score.section !== null
          ? score.section + 1
          : score.phase === "idle"
            ? 0
            : null;
  const nextStates = useMemo<(ScoreState | null)[]>(() => {
    if (!compiled || nextIndex === null) return [];
    const section = compiled.sections[nextIndex];
    if (!section) return compiled.tracks.map(() => "stop" as ScoreState);
    return compiled.tracks.map((t) => section.tracks[t.name] ?? null);
  }, [compiled, nextIndex]);

  // --- the pulse, in time --------------------------------------------------------------------
  // `--bp` is the progress inside the bar (0..1) for the "now" segment and the countdown;
  // `data-beat` flips on every beat so the recording/armed pulse restarts on the beat, and
  // `--beat-dur` is one beat long - the glow breathes with the music rather than on its own clock.
  const root = useRef<HTMLDivElement | null>(null);
  const narrow = useNarrow(root);
  const lastBeat = useRef(-1);
  const lastBp = useRef(-1);
  useStatusEffect((s) => {
    const el = root.current;
    if (!el || !s.ready) return;
    const spb = s.samples_per_beat;
    const bpb = s.beats_per_bar || 4;
    const inBeat = spb > 0 ? Math.min(1, s.beat_offset / spb) : 0;
    const bp = Math.round(((s.beat - 1 + inBeat) / bpb) * 100) / 100;
    if (bp !== lastBp.current) {
      el.style.setProperty("--bp", String(bp));
      lastBp.current = bp;
    }
    const beatId = s.bar * 64 + s.beat;
    if (beatId !== lastBeat.current) {
      lastBeat.current = beatId;
      el.dataset.beat = beatId % 2 === 0 ? "a" : "b";
      el.classList.toggle("downbeat", s.beat === 1 && s.transport);
    }
    el.classList.toggle("stopped", !s.transport);
    // Where each card's loop stands: `--lp` 0..1 and `--le`, the end of the bar it is in. Written
    // only when it moved by more than a pixel's worth - no render, no layout outside the card's line.
    const cards = el.querySelectorAll<HTMLElement>(".track-card");
    for (const card of cards) {
      const t = s.tracks[Number(card.dataset.track)];
      if (!t) continue;
      const writing = t.state === "recording" || t.state === "overdub";
      const len = Math.max(1, t.loop_bars || s.bars || 1);
      const barIdx = writing && t.take_bar > 0 ? (t.take_bar - 1) % len : s.transport ? (s.bar - 1) % len : 0;
      const lp = s.transport ? Math.min(1, (barIdx + (s.beat - 1 + inBeat) / bpb) / len) : 0;
      const le = Math.min(1, (barIdx + 1) / len);
      const key = `${Math.round(lp * 400)}:${le}`;
      if (card.dataset.lp !== key) {
        card.dataset.lp = key;
        card.style.setProperty("--lp", lp.toFixed(4));
        card.style.setProperty("--le", le.toFixed(4));
      }
    }
  });

  // --- keyboard --------------------------------------------------------------------------------
  const runs = scoreRuns(score);
  const state = useRef({ tracks, selected, runs });
  state.current = { tracks, selected, runs };
  const chord = useRef<Chord | null>(null);
  const chordTimer = useRef<number | undefined>(undefined);
  const [chordShown, setChordShown] = useState<Chord | null>(null);

  const clearChord = useCallback(() => {
    window.clearTimeout(chordTimer.current);
    chordTimer.current = undefined;
    chord.current = null;
    setChordShown(null);
  }, []);

  const armChord = useCallback(
    (key: Chord) => {
      window.clearTimeout(chordTimer.current);
      chord.current = key;
      setChordShown(key);
      chordTimer.current = window.setTimeout(clearChord, CHORD_TIMEOUT_MS);
    },
    [clearChord],
  );

  useEffect(() => () => window.clearTimeout(chordTimer.current), []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.altKey || e.metaKey || e.repeat) return;
      const target = e.target as HTMLElement | null;
      if (target && target.tagName) {
        const tag = target.tagName;
        if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable) return;
        if (target.closest(".cm-editor")) return;
      }
      // Shift+Backspace: clear all, asked first.
      if (e.shiftKey && e.key === "Backspace") {
        e.preventDefault();
        clearAllAsked();
        return;
      }
      // S stops the selected track at the end of the bar, Shift+S now - unless a score runs, whose
      // Shift+S is "Stop all" (`useScoreKeys`). See `stopKey`.
      const stop = stopKey(e.key, e.shiftKey, state.current.runs);
      if (stop) {
        const track = state.current.tracks[state.current.selected];
        if (chord.current) clearChord();
        if (!track) return;
        e.preventDefault();
        if (stop === "now") actions.stopNow(track.index);
        else actions.stop(track.index);
        return;
      }
      // Other Shift keys belong to the score transport.
      if (e.shiftKey) return;
      // Z or Backspace: undo the last take, whichever track it was on.
      if (e.key === "Backspace" || e.key.toLowerCase() === "z") {
        e.preventDefault();
        run(() => api.undoLast());
        return;
      }
      const { tracks: list, selected: current } = state.current;

      if (e.key === "Escape" && chord.current) {
        e.preventDefault();
        clearChord();
        return;
      }
      if (chord.current && !(e.key >= "1" && e.key <= "9")) clearChord();

      if (e.key >= "1" && e.key <= "9") {
        const pending = chord.current;
        if (pending) {
          e.preventDefault();
          clearChord();
          const track = list[current];
          if (track) runChord(pending, Number(e.key), track, actions);
          return;
        }
        const index = Number(e.key) - 1;
        if (index < list.length) {
          e.preventDefault();
          setSelected(index);
          setDetail((d) => (d === null ? null : index));
        }
        return;
      }
      const key = e.key.toLowerCase();
      // K (the click) is the shell's, in every view: `useClickKey`.
      if (key === "k") return;
      if (key === "t") {
        e.preventDefault();
        run(() => api.tapTempo());
        return;
      }
      // + and −: the song timeline's zoom (10 / 50 / 100 %), as in the Arrangement.
      if (e.key === "+" || e.key === "=" || e.key === "-" || e.key === "−") {
        e.preventDefault();
        zoomStep(e.key === "-" || e.key === "−" ? -1 : 1);
        return;
      }
      // L: the sheet beside the stage (lyrics, chords, stage directions).
      if (key === "l") {
        e.preventDefault();
        toggleSheet();
        return;
      }
      const track = list[current];
      if (!track) return;
      switch (key) {
        case "r":
          e.preventDefault();
          actions.record(track.index);
          break;
        case "o":
          e.preventDefault();
          actions.overdub(track.index);
          break;
        case "p":
          e.preventDefault();
          actions.play(track.index);
          break;
        case "m":
          e.preventDefault();
          actions.monitor(track.index, !track.monitor);
          break;
        case "q":
          e.preventDefault();
          actions.mute(track.index, !track.muted);
          break;
        case "u":
          e.preventDefault();
          actions.undo(track.index);
          break;
        case "c":
          e.preventDefault();
          clearTrackAsked(track.index, track.name);
          break;
        case "i":
          e.preventDefault();
          setDetail((d) => (d === track.index ? null : track.index));
          break;
        case "f":
          e.preventDefault();
          if (track.fx) actions.fxBypass(track.index, !track.fx.bypass);
          break;
        case "x":
        case "v":
        case "d":
          e.preventDefault();
          armChord(key);
          break;
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [armChord, clearChord]);

  // --- render ----------------------------------------------------------------------------------
  const barInLoop = clock.bars > 0 ? ((clock.bar - 1) % clock.bars) + 1 : clock.bar;
  const count = tracks.length;
  // The pages: up to three in one row, four as two by two, five and six as three by two, seven and
  // eight as four by two. Below 1200 px (the sheet open, a small window) the margin goes on top.
  const cols = count <= 3 ? Math.max(count, 1) : count === 4 ? 2 : count <= 6 ? 3 : 4;
  const rows = Math.max(1, Math.ceil(count / cols));
  const beatDur = clock.bpm > 0 ? 60 / clock.bpm : 0.5;
  const detailTrack = detail !== null ? tracks[detail] : undefined;
  const nextName =
    compiled && nextIndex !== null ? (compiled.sections[nextIndex] ? sectionName(compiled.sections[nextIndex].id) : "End") : null;

  return (
    <div className="live-shell">
      {score.loaded && compiled && (
        <div className="lv-band">
          <SongTimeline compiled={compiled} onOpenArrangement={onOpenArrangement} />
        </div>
      )}
      {score.loaded && !compiled && (
        <div className="lv-band lv-band-min">
          <span className="kick">Song · {score.title}</span>
          <b>{score.sectionId ? sectionName(score.sectionId) : score.title}</b>
          <span className="dim">
            {score.sectionCount} sections · open the score in {T.arrangement} to see them all
          </span>
        </div>
      )}
      <div
        className={`live${narrow ? " narrow" : ""}${detailTrack ? " with-drawer" : ""}${score.loaded ? " with-score" : ""}`}
        ref={root}
        style={{ "--beat-dur": `${beatDur}s`, "--cols": cols, "--rows": rows } as CSSProperties}
      >
        <div className="lv-body">
          <aside className="lv-margin">
            <PositionPanel clock={clock} score={score} compiled={compiled} onOpenArrangement={onOpenArrangement} />
            <ReleasePanel score={score} compiled={compiled} clock={clock} tracks={tracks} />
            <Inputs tracks={tracks} />
          </aside>

          <section className="lv-pages">
            {tracks.map((t) => {
              const writing = t.state === "recording" || t.state === "overdub";
              return (
                <TrackTile
                  key={t.index}
                  track={t}
                  selected={t.index === selected}
                  onSelect={setSelected}
                  onDetail={(i) => setDetail((d) => (d === i ? null : i))}
                  actions={actions}
                  next={nextStates[t.index] ?? null}
                  nextName={nextName}
                  barInLoop={writing ? t.take_bar || barInLoop : 0}
                  loopBars={t.loop_bars || clock.bars}
                  latchMode={latchMode}
                  clockRuns={clock.transport && !clock.countingIn}
                />
              );
            })}
            {count === 0 && <div className="card tiles-empty">No tracks. Add some in {T.setup}.</div>}
          </section>
        </div>

        {chordShown && (
          <div className="chord" aria-live="polite">
            <kbd>{chordShown.toUpperCase()}</kbd>
            <b>{CHORDS[chordShown].title}</b>
            <span className="dim">
              Track {selected + 1}
              {tracks[selected] ? ` · ${tracks[selected].name}` : ""}
            </span>
            <ol>
              {CHORDS[chordShown].options.map((option, n) => (
                <li key={option}>
                  <kbd>{n + 1}</kbd> {option}
                </li>
              ))}
            </ol>
            <span className="dim">
              <kbd>Esc</kbd> cancel
            </span>
          </div>
        )}

        {detailTrack && (
          <TrackDetail
            track={detailTrack}
            color={trackColor(detailTrack.index)}
            actions={actions}
            defaultLatency={clock.latency}
            onClose={() => setDetail(null)}
          />
        )}
      </div>
      <SheetSidebar onOpenArrangement={onOpenArrangement} />
    </div>
  );
}

/** The inputs at the foot of the margin: one meter per input channel a track records from. */
function Inputs({ tracks }: { tracks: LooperTrackStatus[] }) {
  const inputs = useMemo(() => {
    const seen = new Map<number, { channel: number; track: number; at: number; names: string[] }>();
    for (const t of tracks) {
      if (t.instrument) continue;
      t.input_channels.forEach((c, at) => {
        const known = seen.get(c);
        if (known) known.names.push(t.name);
        else seen.set(c, { channel: c, track: t.index, at, names: [t.name] });
      });
    }
    return [...seen.values()].sort((a, b) => a.channel - b.channel).slice(0, 4);
  }, [tracks]);
  if (inputs.length === 0) return null;
  return (
    <div className="lv-ins">
      <div className="kick">Inputs</div>
      {inputs.map((x) => (
        <InputRow key={x.channel} channel={x.channel} track={x.track} at={x.at} names={x.names} />
      ))}
    </div>
  );
}

function InputRow({ channel, track, at, names }: { channel: number; track: number; at: number; names: string[] }) {
  const pick = useCallback((s: LooperStatus) => [s.tracks[track]?.input_peaks[at] ?? 0], [track, at]);
  return (
    <div className="mrow" title={`Input ${channel}: ${names.join(", ")}`}>
      <span>
        {T.input} {channel} · {names[0]}
      </span>
      <HMeter pick={pick} channels={1} />
    </div>
  );
}
