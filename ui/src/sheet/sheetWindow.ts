//! The main window's side of the sheet in a window of its own (`app/src-tauri/src/sheetwin.rs`).
//!
//! * **Open or not:** the host says so with `looper://sheet-window` whenever the window opens or
//!   closes (also when it is closed with its own close button); on start the main window asks once.
//!   While it is open, the sheet panels in the main window only say where the sheet is.
//! * **The sheet:** the main window hands the sheet the stage shows to the host whenever it changes
//!   ([`startSheetPublisher`]) - outside React, so no component renders for it. The host keeps the
//!   newest copy for a sheet window that opens later, and passes it on to one that is open.
//! * **Shift+L** opens or closes it, in every view ([`useSheetWindowKey`]); a MIDI pad does the
//!   same through the host (`view.sheet_window`).

import { useEffect, useSyncExternalStore } from "react";
import { listen } from "@tauri-apps/api/event";
import { insideTauri, sheetWindowApi } from "../api";
import { docStore } from "../arrangement/useDoc";
import { fail } from "../shell/notes";
import { loadedScore, subscribeLoadedScore } from "../shell/scoreModel";
import type { CompiledScore, SheetWindowData } from "../types";
import { pickSheet } from "./liveSheet";
import { SHEET_WINDOW_EVENT, isSheetWindowKey, typingIn } from "./windowEvents";

// ---------------------------------------------------------------------------------------------
// Which sheet goes into the window
// ---------------------------------------------------------------------------------------------

/**
 * The sheet for the window: the one the Live sidebar shows (`pickSheet`: the loaded score, or the
 * open document's sheet while its sections match). Without a loaded score, the open document's
 * own sheet - so a sheet being written in the Arrangement can be looked at on the big screen
 * before the score is loaded.
 */
export function windowSheet(loaded: CompiledScore | null, open: CompiledScore | null): SheetWindowData {
  if (loaded) {
    const { sheet, sections } = pickSheet(loaded, open);
    return { title: loaded.title, sheet, sections: slim(sections) };
  }
  if (open?.sheet) return { title: open.title, sheet: open.sheet, sections: slim(open.sections) };
  return { title: null, sheet: null, sections: null };
}

function slim(sections: CompiledScore["sections"] | null): SheetWindowData["sections"] {
  return sections ? sections.map((s) => ({ bars: s.bars, autorelease: s.autorelease })) : null;
}

/**
 * Hands each new sheet on, once: the same content twice is sent once, and a burst of changes
 * (typing in the sheet editor) only its last state after `delayMs`.
 */
export function createPublisher(send: (data: SheetWindowData) => void, delayMs = 150) {
  let last = "";
  let pending: SheetWindowData | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const flush = () => {
    timer = undefined;
    const data = pending;
    pending = null;
    if (!data) return;
    const key = JSON.stringify(data);
    if (key === last) return;
    last = key;
    send(data);
  };
  return {
    offer(data: SheetWindowData) {
      pending = data;
      if (timer === undefined) timer = setTimeout(flush, delayMs);
    },
    flush() {
      if (timer !== undefined) clearTimeout(timer);
      flush();
    },
    dispose() {
      if (timer !== undefined) clearTimeout(timer);
      timer = undefined;
      pending = null;
    },
  };
}

/** Main window, once: every change of the shown sheet goes to the host. Returns the stop. */
export function startSheetPublisher(): () => void {
  const publisher = createPublisher((data) => {
    sheetWindowApi.publish(data).catch(() => {
      /* without the host there is no sheet window either */
    });
  });
  let loaded = loadedScore();
  let open = docStore.get().score;
  const offer = () => publisher.offer(windowSheet(loaded, open));
  const offLoaded = subscribeLoadedScore(() => {
    loaded = loadedScore();
    offer();
  });
  const offDoc = docStore.subscribe((s) => {
    if (s.score === open) return;
    open = s.score;
    offer();
  });
  offer();
  publisher.flush();
  return () => {
    offLoaded();
    offDoc();
    publisher.dispose();
  };
}

// ---------------------------------------------------------------------------------------------
// Open or not
// ---------------------------------------------------------------------------------------------

let isOpen = false;
const listeners = new Set<() => void>();

export function sheetWindowOpen(): boolean {
  return isOpen;
}

export function setSheetWindowOpen(open: boolean): void {
  if (open === isOpen) return;
  isOpen = open;
  for (const l of listeners) l();
}

export function useSheetWindowOpen(): boolean {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => isOpen,
  );
}

/** Main window, once: follow the host's word on whether the sheet window is open. */
export function watchSheetWindow(): () => void {
  if (!insideTauri()) return () => undefined;
  let disposed = false;
  let off: (() => void) | null = null;
  void (async () => {
    try {
      const unlisten = await listen<{ open: boolean }>(SHEET_WINDOW_EVENT, (e) => setSheetWindowOpen(e.payload.open));
      if (disposed) {
        unlisten();
        return;
      }
      off = unlisten;
      const open = await sheetWindowApi.isOpen();
      if (!disposed) setSheetWindowOpen(open);
    } catch {
      /* no host: never open */
    }
  })();
  return () => {
    disposed = true;
    off?.();
  };
}

const report = (e: unknown) => fail((e as Error).message);

export function openSheetWindow(): void {
  sheetWindowApi.open().catch(report);
}

/** Close the window; the sheet comes back into the main window. */
export function bringSheetBack(): void {
  sheetWindowApi.close().catch(report);
}

export function toggleSheetWindow(): void {
  sheetWindowApi.toggle().catch(report);
}

// ---------------------------------------------------------------------------------------------
// Shift+L
// ---------------------------------------------------------------------------------------------

/** Shift+L opens or closes the sheet window, in every view - unless a text field has the focus. */
export function useSheetWindowKey(toggle: () => void = toggleSheetWindow): void {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!isSheetWindowKey(e) || typingIn(e.target)) return;
      e.preventDefault();
      toggle();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [toggle]);
}
