//! What both windows agree on about the sheet window - the events and the key - without pulling in
//! either side's state (the sheet window must not load the main window's document store).

/** Host -> every window: `{ open }`, whenever the sheet window opens or closes. */
export const SHEET_WINDOW_EVENT = "looper://sheet-window";
/** Host -> the sheet window: a `PublishedSheet`. */
export const SHEET_EVENT = "looper://sheet";

/** True for the key that opens and closes the sheet window: Shift+L, nothing else held. */
export function isSheetWindowKey(
  e: Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey" | "repeat">,
): boolean {
  return e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && e.key.toLowerCase() === "l";
}

/** A text field (or the score editor) has the focus: keys are typing, not commands. */
export function typingIn(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || !el.tagName) return false;
  if (el.tagName === "INPUT" && (el as HTMLInputElement).type === "range") return false;
  return (
    el.tagName === "INPUT" ||
    el.tagName === "TEXTAREA" ||
    el.tagName === "SELECT" ||
    el.isContentEditable ||
    el.closest(".cm-editor") !== null
  );
}
