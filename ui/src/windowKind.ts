//! Which window this page is: the app's own (`main`) or the sheet in a window of its own
//! (`index.html?window=sheet`, opened by the host - `app/src-tauri/src/sheetwin.rs`). Decided once,
//! before the first paint: the theme and the root component depend on it.

export type WindowKind = "main" | "sheet";

/** `?window=sheet` (or `#window=sheet`) is the sheet window; anything else the main window. */
export function windowKindOf(search: string, hash = ""): WindowKind {
  const pick = (part: string) => new URLSearchParams(part.replace(/^[?#]/, "")).get("window");
  return pick(search) === "sheet" || pick(hash) === "sheet" ? "sheet" : "main";
}

export const WINDOW_KIND: WindowKind =
  typeof location === "undefined" ? "main" : windowKindOf(location.search, location.hash);

export const IS_SHEET_WINDOW = WINDOW_KIND === "sheet";
