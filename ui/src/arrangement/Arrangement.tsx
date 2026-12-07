//! The arrangement editor: one document, two views (Grid | Text), an inspector, a status bar.
//! Layout and look follow design/arrangement.html and design/arrangement-text.html.
//!
//! ```text
//!  Arrangement ── useDoc() ── docStore (text + model + history)      ── useRun() ── status hub
//!     ├─ toolbar      view switch, section/track actions, zoom, inspector toggle
//!     ├─ Grid         ruler + heads + lanes            ┐ both edit through docStore.edit(op)
//!     ├─ Inspector    the selection's fields            ┘
//!     ├─ TextView     CodeMirror + block preview + messages (docStore.setText)
//!     ├─ SheetEditor  the sheet (lyrics, chords, stage directions) + its preview (docStore.edit)
//!     └─ statusbar
//! ```
//!
//! While a score plays the arrangement is locked: the runner holds the text that was loaded, and an
//! edit now would only make the picture disagree with what is sounding.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { MOD_LABEL } from "../platform";
import { T } from "../shell/terms";
import type { ModelIssue, ScoreDoc } from "../types";
import { Grid, type GridZoomApi } from "./Grid";
import { ZOOM_MAX, ZOOM_MIN, ZOOM_STEP, snapZoom } from "./zoom";
import { Inspector } from "./Inspector";
import { STATE_BY_KEY, duration, plural } from "./labels";
import * as ops from "./ops";
import { secondsPerBar, totalBars } from "./resolve";
import { NONE, moveFocus, prune, type Selection } from "./selection";
import { TextView } from "./TextView";
import { SheetEditor } from "../sheet/SheetEditor";
import type { ScoreActions } from "./scoreActions";
import { useScoreFile } from "../scoreFile";
import { docStore, useDoc, useEngineTracks, useRun } from "./useDoc";
import "./arrangement.css";
import { Ticker } from "../shell/Toasts";
import { ChannelPanel, Mixer, MixerToggle, mixerEditorClass, selectChannelByName, useMixer, useStripPicks } from "../mixer";
import { mixerState } from "../mixer/store";
import { currentStatus, useStatusSlice } from "../status";
import { onSectionFocus, takeSectionFocus } from "./focusRequest";

type View = "grid" | "text" | "sheet";
type TrackTab = "track" | "channel";

const PHASE_WORD: Record<string, string> = {
  none: "no score loaded",
  idle: "loaded, ready",
  count_in: "count-in",
  running: "playing",
  finished: "finished",
  stopped: "stopped",
};

function stored<T>(key: string, fallback: T): T {
  try {
    const v = localStorage.getItem(key);
    return v === null ? fallback : (JSON.parse(v) as T);
  } catch {
    return fallback;
  }
}
function store(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    /* a convenience only */
  }
}

function typing(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el) return false;
  // A slider keeps the focus after a drag (the zoom), but nobody types into it.
  if (el.tagName === "INPUT" && (el as HTMLInputElement).type === "range") return false;
  return el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable || el.closest(".cm-editor") !== null;
}

interface Props {
  /** Jump the running score to a section (0-based). */
  onGoto: (section: number) => void;
  actions: ScoreActions;
}

/** New, Open, recent files, Save, Save as - one menu, so the toolbar keeps the mockup's order. */
function FileMenu({ actions }: { actions: ScoreActions }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const close = (e: PointerEvent) => {
      if (!(e.target as HTMLElement).closest?.(".filemenu")) setOpen(false);
    };
    window.addEventListener("pointerdown", close);
    return () => window.removeEventListener("pointerdown", close);
  }, [open]);
  const act = (f: () => Promise<void>) => () => {
    setOpen(false);
    void f();
  };
  return (
    <div className="filemenu">
      <button className={`btn s${open ? " on" : ""}`} onClick={() => setOpen(!open)} title="Score file">
        <i className="ic ic-folder" />
        File
        <i className="ic ic-chev-d" />
      </button>
      {open && (
        <div className="menu">
          <button onClick={act(actions.newScore)}>
            New<kbd>{MOD_LABEL}N</kbd>
          </button>
          <button onClick={act(actions.openFile)}>
            Open…<kbd>{MOD_LABEL}O</kbd>
          </button>
          <button onClick={act(actions.save)}>
            Save<kbd>{MOD_LABEL}S</kbd>
          </button>
          <button onClick={act(actions.saveAs)}>
            Save as…<kbd>⇧{MOD_LABEL}S</kbd>
          </button>
          {actions.recent.length > 0 && <div className="menu-h">Recent</div>}
          {actions.recent.map((r) => (
            <button key={r.path} disabled={!r.exists} title={r.path} onClick={act(() => actions.openRecent(r.path))}>
              {r.name}
              {r.exists ? "" : " (missing)"}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

const COUNT_IN_TITLE =
  "Bars of click before the first section (1 to 8) - the score's count_in, saved with the song. Without it: 2 bars.";

/** Count-in and Load: hands the score to the runner. */
function LoadControls({ actions, ok, locked }: { actions: ScoreActions; ok: boolean; locked: boolean }) {
  // With a score in the runner the button is Reload: it resets everything and loads again, also
  // while the score plays - so it is not locked with the editor.
  const inRunner = useStatusSlice((s) => s.score !== null);
  return (
    <>
      <span className="lbl" title={COUNT_IN_TITLE}>
        {T.countIn}
      </span>
      <span className="field countin">
        <input
          type="number"
          min={1}
          max={8}
          value={actions.countIn}
          disabled={locked}
          onChange={(e) => {
            const v = Number(e.target.value);
            if (v >= 1 && v <= 8 && v !== actions.countIn) actions.setCountIn(v);
          }}
          title={COUNT_IN_TITLE}
        />
      </span>
      <button
        className={`btn s${actions.stale ? " accent" : ""}`}
        disabled={!ok || (locked && !inRunner) || actions.loading}
        onClick={() => void actions.load()}
        title={
          inRunner
            ? "Reload: stops the score, clears every track and loads the file again as it is on disk (unsaved typing here is kept and loaded). A file with errors changes nothing."
            : "Load the score into the runner. Needs empty tracks; starts the engine if it is not running."
        }
      >
        <i className="ic ic-target" />
        {inRunner ? "Reload" : "Load"}
      </button>
    </>
  );
}

/** The open file was changed elsewhere: reload it or keep the text here - asked, never decided. */
function DiskBar({ actions }: { actions: ScoreActions }) {
  return (
    <div className="diskbar" role="alert">
      <i className="ic ic-warn" />
      <span>
        <b>{actions.diskChanged}</b> was changed on disk since it was opened here.
      </span>
      <button className="btn s accent" onClick={() => void actions.reloadFromDisk()} title="Open the file as it is on disk now; changes made here since are lost. With a score loaded, the score is stopped, every track cleared and the file loaded again.">
        Reload from disk
      </button>
      <button className="btn s" onClick={actions.keepMine} title="Keep the text here. The next save writes over the file on disk.">
        Keep mine
      </button>
    </div>
  );
}

export function Arrangement({ onGoto, actions }: Props) {
  const fileName = useScoreFile().name;
  const state = useDoc();
  const run = useRun();
  const engineTracks = useEngineTracks();
  const [view, setViewRaw] = useState<View>(() => stored("arr.view", "grid"));
  const [zoom, setZoomRaw] = useState<number>(() => snapZoom(Number(stored("arr.zoom", 20)), window.devicePixelRatio || 1));
  const gridZoom = useRef<GridZoomApi | null>(null);
  const [inspector, setInspectorRaw] = useState<boolean>(() => stored("arr.insp", true));
  const [selRaw, setSel] = useState<Selection>(NONE);
  const [cursor, setCursor] = useState({ line: 1, column: 1 });
  const [jump, setJump] = useState<{ line: number; seq: number } | null>(null);

  // A click on a section of the Live timeline opens it here: the grid, that section selected.
  useEffect(() => {
    const take = () => {
      const index = takeSectionFocus();
      if (index === null) return;
      setViewRaw((v) => (v === "grid" ? v : "grid"));
      setSel({ kind: "section", index });
    };
    take();
    return onSectionFocus(take);
  }, []);

  const setView = (v: View) => {
    setViewRaw(v);
    store("arr.view", v);
  };
  // Whole device pixels per bar (half a CSS pixel on Retina) keep the bar lines sharp.
  const setZoom = (z: number) => {
    const v = snapZoom(z, window.devicePixelRatio || 1);
    setZoomRaw(v);
    store("arr.zoom", v);
  };
  const setInspector = (v: boolean) => {
    setInspectorRaw(v);
    store("arr.insp", v);
  };

  const doc = state.doc;
  const sel = useMemo(() => prune(selRaw, doc), [selRaw, doc]);
  const mixer = useMixer();
  // The mixer's detail panel follows the track selected in the grid.
  const selTrack = sel.kind === "track" ? sel.index : sel.kind === "cells" ? sel.focus.track : null;
  const selTrackName = selTrack !== null ? doc?.tracks[selTrack]?.name : undefined;
  // Also when the engine's tracks change (a Load renames and rebuilds them).
  const engineNames = useStatusSlice((s) => s.tracks.map((t) => t.name).join("\n"));
  useEffect(() => selectChannelByName(selTrackName), [selTrackName, engineNames]);

  // The panel on the right. A track selected in the grid gets two tabs - its score settings
  // ("Track") and its mixer channel ("Channel"); the tab last chosen is kept, except that clicking
  // a channel strip in the mixer asks for that channel, so it opens "Channel". A section or a clip
  // always gets the inspector, mixer or not; a bus picked in the mixer its inserts.
  const [tab, setTabRaw] = useState<TrackTab>(() => stored("arr.trackTab", "track"));
  const setTab = (t: TrackTab) => {
    setTabRaw(t);
    store("arr.trackTab", t);
  };
  const picks = useStripPicks();
  const seenPicks = useRef(picks);
  useEffect(() => {
    if (picks === seenPicks.current) return;
    seenPicks.current = picks;
    const m = mixerState();
    const name = m.bus === null ? currentStatus().tracks[m.selected]?.name : undefined;
    const index = name !== undefined && doc ? doc.tracks.findIndex((t) => t.name === name) : -1;
    if (index >= 0) {
      setSel({ kind: "track", index });
      setTab("channel");
    } else {
      // A bus, or a channel the score does not have: the panel shows it on its own.
      setSel(NONE);
      setMixerOnly(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [picks]);
  const [mixerOnly, setMixerOnly] = useState(false);
  useEffect(() => {
    if (selRaw.kind !== "score") setMixerOnly(false);
  }, [selRaw]);
  const panel: "track" | "inspector" | "bus" =
    sel.kind === "track" ? "track" : mixer.open && sel.kind === "score" && (mixerOnly || !doc) ? "bus" : "inspector";
  const locked = run.playing;
  const editable = !locked && state.inSync && doc !== null;

  const edit = useCallback(
    (op: (d: ScoreDoc) => ScoreDoc) => {
      if (locked) return;
      docStore.edit(op);
    },
    [locked],
  );

  const showIssue = useCallback((issue: ModelIssue) => {
    if (!issue.line) return;
    setView("text");
    setJump({ line: issue.line, seq: Date.now() });
  }, []);

  // --- toolbar actions ---------------------------------------------------------------------------
  const selSection = sel.kind === "section" ? sel.index : sel.kind === "cells" ? sel.focus.section : null;
  const addSection = () => {
    if (!doc) return;
    const at = selSection === null ? doc.sections.length : selSection + 1;
    edit((d) => ops.addSection(d, at));
    setSel({ kind: "section", index: at });
  };
  const duplicate = () => {
    if (selSection === null) return;
    edit((d) => ops.duplicateSection(d, selSection));
    setSel({ kind: "section", index: selSection + 1 });
  };
  const moveSel = (by: number) => {
    if (selSection === null || !doc) return;
    const to = selSection + by;
    if (to < 0 || to >= doc.sections.length) return;
    edit((d) => ops.moveSection(d, selSection, to));
    setSel({ kind: "section", index: to });
  };
  const deleteSel = () => {
    if (!doc) return;
    if (sel.kind === "track") {
      if (doc.tracks.length <= 1) return;
      edit((d) => ops.deleteTrack(d, sel.index));
      setSel(NONE);
    } else if (sel.kind === "cells") {
      edit((d) => ops.resetCells(d, sel.cells));
    } else if (selSection !== null && doc.sections.length > 1) {
      edit((d) => ops.deleteSection(d, selSection));
      setSel(NONE);
    }
  };
  const addTrack = () => {
    if (!doc) return;
    edit((d) => ops.addTrack(d));
    setSel({ kind: "track", index: doc.tracks.length });
  };

  // --- keyboard ----------------------------------------------------------------------------------
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (typing(e.target)) return;
      const mod = e.metaKey || e.ctrlKey;
      const key = e.key.toLowerCase();
      if (mod && key === "z") {
        e.preventDefault();
        if (locked) return;
        if (e.shiftKey) docStore.redo();
        else docStore.undo();
        return;
      }
      if (mod && key === "y") {
        e.preventDefault();
        if (!locked) docStore.redo();
        return;
      }
      if (view !== "grid" || !doc) return;
      if (mod && key === "d") {
        e.preventDefault();
        if (editable) duplicate();
        return;
      }
      // Zoom: +/- alone or with Cmd/Ctrl, Cmd/Ctrl+0 fits the whole score. Never the page zoom.
      if (!e.altKey && (key === "+" || key === "=" || key === "-" || (mod && key === "0"))) {
        e.preventDefault();
        if (key === "0") gridZoom.current?.fit();
        else setZoom(key === "-" ? zoom / ZOOM_STEP : zoom * ZOOM_STEP);
        return;
      }
      if (mod || e.altKey) return;
      if (key === "escape") return setSel(NONE);
      const arrows: Record<string, [number, number]> = { arrowleft: [-1, 0], arrowright: [1, 0], arrowup: [0, -1], arrowdown: [0, 1] };
      if (arrows[key]) {
        e.preventDefault();
        setSel(moveFocus(sel, arrows[key][0], arrows[key][1], e.shiftKey, doc));
        return;
      }
      if (!editable) return;
      if ((key === "backspace" || key === "delete") && sel.kind !== "score") {
        e.preventDefault();
        deleteSel();
        return;
      }
      const state = STATE_BY_KEY[key];
      if (state && !e.shiftKey && sel.kind === "cells") {
        e.preventDefault();
        edit((d) => ops.setCellState(d, sel.cells, state));
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // --- render ------------------------------------------------------------------------------------
  const bars = doc ? totalBars(doc) : 0;
  const errors = state.errors;
  const validity =
    errors.length === 0 ? (
      <span className="ok">
        <i className="ic ic-check" /> Score valid
      </span>
    ) : (
      <button className="warnlink" onClick={() => (view === "grid" ? setSel(NONE) : errors[0] && showIssue(errors[0]))}>
        <i className="ic ic-warn" /> {plural(errors.length, "problem")}
        {state.inSync ? "" : " · last valid version shown"}
      </button>
    );

  const banner = locked ? (
    <span className="lockpill" title="While the score plays, the arrangement cannot be edited. Click a section marker to jump there.">
      <i className="ic ic-lock" />
      Playing — arrangement locked
    </span>
  ) : !state.inSync && doc ? (
    <button className="lockpill warn" onClick={() => setView("text")} title="The text has errors. The grid shows the last valid version and is read-only until the text is fixed (or undone).">
      <i className="ic ic-warn" />
      Text has errors — grid read-only
    </button>
  ) : null;

  return (
    <div className="hl-arr">
      <div className={`workspace${actions.diskChanged ? " with-diskbar" : ""}`}>
        <div className="toolbar">
          <div className="seg">
            <button className={view === "grid" ? "on" : undefined} onClick={() => setView("grid")}>
              <i className="ic ic-grid" />
              Grid
            </button>
            <button className={view === "text" ? "on" : undefined} onClick={() => setView("text")}>
              <i className="ic ic-code" />
              Text (YAML)
            </button>
            <button className={view === "sheet" ? "on" : undefined} onClick={() => setView("sheet")} title="Lyrics, chords and stage directions - shown beside the Live stage">
              <i className="ic ic-sheet" />
              Sheet
            </button>
          </div>
          <div className="sep" />
          {view === "grid" ? (
            <>
              <button className="btn s" disabled={!editable} onClick={addSection} title="Add a section after the selected one">
                <i className="ic ic-plus" />
                Section
              </button>
              <button className="btn s" disabled={!editable || selSection === null} onClick={duplicate} title={`Duplicate the section (${MOD_LABEL}+D)`}>
                <i className="ic ic-dup" />
                Duplicate
              </button>
              <button className="btn s sq" disabled={!editable || selSection === null || selSection === 0} onClick={() => moveSel(-1)} title="Move section left">
                <i className="ic ic-arr-l" />
              </button>
              <button
                className="btn s sq"
                disabled={!editable || selSection === null || !doc || selSection >= doc.sections.length - 1}
                onClick={() => moveSel(1)}
                title="Move section right"
              >
                <i className="ic ic-arr-r" />
              </button>
              <button
                className="btn s danger"
                disabled={!editable || sel.kind === "score" || sel.kind === "cells"}
                onClick={deleteSel}
                title="Delete the selected section or track"
              >
                <i className="ic ic-trash" />
                Delete
              </button>
              <div className="sep" />
              <button className="btn s" disabled={!editable || !doc || doc.tracks.length >= ops.MAX_TRACKS} onClick={addTrack}>
                <i className="ic ic-plus" />
                Track
              </button>
              <div className="sep" />
              <button className="btn s sq ghost" disabled={locked || !state.canUndo} onClick={() => docStore.undo()} title={`Undo (${MOD_LABEL}+Z)`}>
                <i className="ic ic-undo" />
              </button>
              <button className="btn s sq ghost" disabled={locked || !state.canRedo} onClick={() => docStore.redo()} title={`Redo (${MOD_LABEL}+Shift+Z)`}>
                <i className="ic ic-redo" />
              </button>
              {banner}
              <div className="grow" />
              <span className="lbl">Zoom</span>
              <button className="btn s sq ghost" onClick={() => setZoom(zoom / ZOOM_STEP)} title={`Zoom out (− or ${MOD_LABEL}+−)`}>
                <i className="ic ic-minus" />
              </button>
              <input
                className="zoom"
                type="range"
                min={ZOOM_MIN}
                max={ZOOM_MAX}
                step={0.5}
                value={zoom}
                onChange={(e) => setZoom(Number(e.target.value))}
                title={`${zoom} px per bar\nZoom: + / − (also with ${MOD_LABEL}), ${MOD_LABEL}+scroll or pinch over the grid\nFit the whole score: ${MOD_LABEL}+0`}
              />
              <button className="btn s sq ghost" onClick={() => setZoom(zoom * ZOOM_STEP)} title={`Zoom in (+ or ${MOD_LABEL}++)`}>
                <i className="ic ic-plus" />
              </button>
              <div className="sep" />
              <FileMenu actions={actions} />
              <LoadControls actions={actions} ok={state.inSync && errors.length === 0 && !!doc} locked={locked} />
              <div className="sep" />
              <MixerToggle />
              <button className={`btn s${inspector ? " on" : ""}`} onClick={() => setInspector(!inspector)}>
                <i className="ic ic-split" />
                Inspector
              </button>
            </>
          ) : (
            <>
              <span className="dim" style={{ fontSize: 11 }}>
                {fileName ?? "Untitled"}
              </span>
              {banner}
              <div className="grow" />
              <span className="lbl">
                {view === "text" ? "Both views edit the same score — changes show up in the grid at once." : "Saved with the score as sheet: — shown beside the Live stage (key L)."}
              </span>
              <div className="sep" />
              <FileMenu actions={actions} />
              <button className="btn s" onClick={() => void actions.save()} title={`Save (${MOD_LABEL}+S)`}>
                <i className="ic ic-save" />
                Save
              </button>
              <LoadControls actions={actions} ok={state.inSync && errors.length === 0 && !!doc} locked={locked} />
            </>
          )}
        </div>
        {actions.diskChanged && <DiskBar actions={actions} />}

        {view === "grid" ? (
          <div className={`main${inspector ? "" : " no-insp"}`}>
            <div className={`editor${mixerEditorClass(mixer)}`}>
              {doc ? (
                <Grid
                  doc={doc}
                  errors={state.inSync ? errors : []}
                  editable={editable}
                  run={run}
                  sel={sel}
                  setSel={setSel}
                  zoom={zoom}
                  setZoom={setZoom}
                  zoomApi={gridZoom}
                  edit={edit}
                  onGoto={onGoto}
                  engineTracks={engineTracks}
                />
              ) : (
                <div className="arr-empty">
                  {state.failure ? (
                    <>
                      <b>The score cannot be read here.</b>
                      <span>{state.failure}</span>
                    </>
                  ) : state.text.trim() === "" ? (
                    <>
                      <b>No score yet.</b>
                      <span>Use New to start one from a template, or Open a score file.</span>
                    </>
                  ) : (
                    <>
                      <b>This text does not parse yet.</b>
                      <button className="btn s" onClick={() => setView("text")}>
                        Show the text and its errors
                      </button>
                    </>
                  )}
                </div>
              )}
              {mixer.open && <Mixer />}
            </div>
            {inspector && panel === "bus" && <ChannelPanel />}
            {inspector && panel === "inspector" && doc && (
              <Inspector doc={doc} errors={state.inSync ? errors : []} notes={state.notes ?? []} editable={editable} sel={sel} setSel={setSel} edit={edit} onIssue={showIssue} stale={actions.stale} />
            )}
            {inspector && panel === "track" && doc && (
              <div className="insp tabbed">
                <div className="insp-tabs" role="tablist" aria-label="Track or channel">
                  <div className="seg">
                    {(["track", "channel"] as const).map((t) => (
                      <button key={t} role="tab" aria-selected={tab === t} className={tab === t ? "on" : undefined} onClick={() => setTab(t)}>
                        <i className={`ic ${t === "track" ? "ic-grid" : "ic-sliders"}`} />
                        {t === "track" ? T.trackTab : T.channelTab}
                      </button>
                    ))}
                  </div>
                </div>
                {tab === "track" ? (
                  <Inspector doc={doc} errors={state.inSync ? errors : []} notes={state.notes ?? []} editable={editable} sel={sel} setSel={setSel} edit={edit} onIssue={showIssue} stale={actions.stale} />
                ) : (
                  <ChannelPanel expect={selTrackName} onTrackTab={() => setTab("track")} />
                )}
              </div>
            )}
          </div>
        ) : view === "sheet" ? (
          <SheetEditor
            doc={doc}
            text={state.text}
            score={state.score}
            errors={errors}
            notes={state.notes ?? []}
            editable={editable}
            edit={(op) => !locked && docStore.edit(op)}
          />
        ) : (
          <TextView
            text={state.text}
            textRev={state.textRev}
            onChange={(t) => docStore.setText(t)}
            onUndo={() => !locked && docStore.undo()}
            onRedo={() => !locked && docStore.redo()}
            readOnly={locked}
            errors={errors}
            notes={state.notes ?? []}
            doc={doc}
            inSync={state.inSync}
            score={state.score}
            onCursor={(line, column) => setCursor({ line, column })}
            jump={jump}
            onJump={(line) => setJump({ line, seq: Date.now() })}
          />
        )}

        <div className="statusbar">
          {view === "grid" ? (
            <>
              <span>
                {doc ? `${plural(doc.sections.length, "section")} · ${plural(bars, "bar")} · ≈ ${duration(bars * secondsPerBar(doc))} without release loops` : "–"}
              </span>
              <span>
                Transport: {PHASE_WORD[run.phase] ?? run.phase}
                {run.playing && run.section !== null && doc?.sections[run.section] ? ` · ${doc.sections[run.section].id}, bar ${run.bar}, pass ${run.pass}` : ""}
              </span>
              {run.armed && run.armedText && <span className="armedtxt">{run.armedText}</span>}
            </>
          ) : view === "sheet" ? (
            <span>
              {state.score?.sheet
                ? `Sheet · ${plural(state.score.sheet.items.filter((i) => i.kind === "line").length, "line")} · ${Math.round(state.score.sheet.total * 100) / 100} bars`
                : "Sheet · none yet"}
            </span>
          ) : (
            <>
              <span>
                Line {cursor.line}, Column {cursor.column}
              </span>
              <span>YAML · UTF-8</span>
            </>
          )}
          <div className="grow statusbar-ticker">
            <Ticker feed={false} />
          </div>
          {validity}
          <span>{run.engine ? `Engine running · ${Math.round(run.sampleRate / 100) / 10} kHz` : T.engineOff}</span>
        </div>
      </div>
    </div>
  );
}
