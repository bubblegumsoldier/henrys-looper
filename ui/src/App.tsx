//! The frame: one window, one title bar, two modes and a setup page.
//!
//! ```text
//!  ┌ TitleBar ───────────────────────────────────────────────────────────────┐
//!  ├ bars: input-loss alarm · MIDI learn band (while learning)               ┤
//!  │ Arrangement  |  Live  |  Setup (gear)          [MIDI sidebar, learning]  │
//!  └──────────────────────────────────────────────────── toasts, popovers ───┘
//! ```
//!
//! **Arrangement** is where a song is written (grid, inspector and YAML text of one document;
//! the mixer is a later stage). **Live** is the stage: big, readable from across the room,
//! every control reachable by MIDI. **Setup** is reachable from the gear at any time. The app
//! opens on the stage and starts the engine by itself (`shell/engine.ts`).
//!
//! MIDI learn reaches every view: `LearnLayer` is the one document-level listener that turns a click
//! on any element with a `data-midi` address into a binding, and `.learn-on` on the window lets the
//! CSS mark every learnable control.

import { useCallback, useEffect, useRef, useState } from "react";
import { LiveView } from "./live/LiveView";
import { ArrangementView } from "./arrangement/ArrangementView";
import { SetupView, type SetupPage } from "./setup/SetupView";
import { LearnLayer } from "./midi/LearnLayer";
import { LearnBar, MidiSide } from "./midi/MidiSide";
import { useLearnMode } from "./midi/store";
import { useLooperEvents } from "./useWebSocket";
import { TitleBar, type Mode } from "./shell/TitleBar";
import { EnginePanel } from "./shell/EnginePanel";
import { EngineBanner } from "./shell/EngineBanner";
import { applySetupChanges } from "./shell/engine";
import { bootWithLastScore, watchLoadedScore } from "./shell/reloadScore";
import { currentStatus } from "./status";
import { Alarm } from "./shell/Toasts";
import { fail } from "./shell/notes";
import { useScoreKeys } from "./shell/scoreTransport";
import { useClickKey, useRememberClick } from "./shell/ClickSwitch";
import { useScoreModelSync } from "./shell/scoreModel";
import { useWindowTitle } from "./shell/windowTitle";
import { IS_MAC } from "./platform";
import { startScoreMix } from "./mixer/scoreMix";
import { startSheetPublisher, useSheetWindowKey, watchSheetWindow } from "./sheet/sheetWindow";

const MODE_KEY = "looper.mode";

function storedMode(): Mode {
  try {
    return localStorage.getItem(MODE_KEY) === "arrangement" ? "arrangement" : "live";
  } catch {
    return "live";
  }
}

export default function App() {
  const { info, error } = useLooperEvents();
  const learn = useLearnMode();
  const [mode, setMode] = useState<Mode>(storedMode);
  // The app opens where one plays: the engine is the app's business, not a first step.
  const [setupOpen, setSetupOpen] = useState(false);
  const [page, setPage] = useState<SetupPage>("audio");
  const [enginePanel, setEnginePanel] = useState(false);

  useScoreModelSync();
  // From here on the engine may start by itself (Setup › General).
  // A score that was loaded when the app was closed is loaded again after the start.
  useEffect(() => {
    watchLoadedScore();
    void bootWithLastScore();
  }, []);
  useWindowTitle();
  // Fader moves go into the open song's `mixer:` section, undo moves the faders back.
  useEffect(() => startScoreMix(), []);
  // Space / N start or release, Shift+S stops - in every mode: the arrangement has no transport of
  // its own any more, the title bar is the transport.
  useScoreKeys(true);
  // K toggles the click in every view; its state is kept for the next start.
  useClickKey();
  useRememberClick();
  // The sheet in a window of its own: whether it is open, the sheet it shows, Shift+L.
  useEffect(() => watchSheetWindow(), []);
  useEffect(() => startSheetPublisher(), []);
  useSheetWindowKey();

  useEffect(() => {
    if (error) fail(error);
  }, [error]);

  // Development only: the autopilot (dev/autopilot.ts) switches views through this event.
  useEffect(() => {
    if (!import.meta.env.DEV) return;
    const onPilot = (e: Event) => {
      const step = (e as CustomEvent<Record<string, unknown>>).detail;
      if (step.do === "mode") chooseModeRef.current(step.to === "arrangement" ? "arrangement" : "live");
      const d = step.detail as { setup?: SetupPage; engine?: boolean } | undefined;
      if (d?.setup) {
        setPage(d.setup);
        setSetupOpen(true);
      }
      if (d?.engine !== undefined) setEnginePanel(d.engine);
    };
    window.addEventListener("looper-autopilot", onPilot);
    return () => window.removeEventListener("looper-autopilot", onPilot);
  }, []);

  // Leaving Setup applies what changed there - a new device or track list rebuilds the engine.
  const wasOpen = useRef(setupOpen);
  useEffect(() => {
    if (wasOpen.current && !setupOpen) {
      void applySetupChanges(currentStatus().tracks.some((t) => t.layers.length > 0));
    }
    wasOpen.current = setupOpen;
  }, [setupOpen]);

  const chooseMode = useCallback((m: Mode) => {
    setMode(m);
    setSetupOpen(false);
    try {
      localStorage.setItem(MODE_KEY, m);
    } catch {
      /* not worth an error */
    }
  }, []);

  const chooseModeRef = useRef(chooseMode);
  chooseModeRef.current = chooseMode;

  const openSetup = useCallback(() => {
    setEnginePanel(false);
    setSetupOpen(true);
  }, []);

  // While learning: the band under the title bar and the sidebar next to whatever is open
  // (design/midi-learn.html). On Setup → MIDI the page itself is the sidebar, so it is not doubled.
  const showMidiSide = learn && !(setupOpen && page === "midi");

  return (
    <div className={`window${learn ? " learn-on" : ""}${IS_MAC ? " mac" : ""}`}>
      {import.meta.env.DEV && !("__LOOPER_PREVIEW__" in window) && (
        // A development build (`tauri dev`) must never be mistaken for the owner's own app: the
        // title bar hides the window title, so the whole window carries a frame and a label.
        <div
          aria-hidden
          style={{
            position: "fixed",
            inset: 0,
            zIndex: 100000,
            pointerEvents: "none",
            border: "6px dashed #ff9f43",
            boxSizing: "border-box",
          }}
        >
          <div
            style={{
              position: "absolute",
              left: "50%",
              bottom: 6,
              transform: "translateX(-50%)",
              padding: "4px 14px",
              background: "#ff9f43",
              color: "#111",
              font: "700 13px/1.2 system-ui, sans-serif",
              letterSpacing: "0.06em",
              borderRadius: 4,
            }}
          >
            DEV TEST BUILD · NOT YOUR LOOPER
          </div>
        </div>
      )}
      <TitleBar
        mode={mode}
        setupOpen={setupOpen}
        onMode={chooseMode}
        onSetup={() => (setupOpen ? setSetupOpen(false) : openSetup())}
        enginePanelOpen={enginePanel}
        onEnginePanel={() => setEnginePanel((o) => !o)}
      />

      <div className="bars">
        <Alarm />
        <EngineBanner onSetup={openSetup} />
        {learn && <LearnBar mode={setupOpen ? "setup" : mode} />}
      </div>

      <div className={`content${showMidiSide ? " with-midi" : ""}`}>
        {setupOpen ? (
          <SetupView info={info} page={page} onPage={setPage} onStarted={() => chooseMode("live")} />
        ) : mode === "live" ? (
          <LiveView onOpenSetup={openSetup} onOpenArrangement={() => chooseMode("arrangement")} />
        ) : (
          <ArrangementView />
        )}
        {showMidiSide && <MidiSide />}
      </div>

      {enginePanel && <EnginePanel onClose={() => setEnginePanel(false)} onSetup={openSetup} />}
      <LearnLayer />
    </div>
  );
}
