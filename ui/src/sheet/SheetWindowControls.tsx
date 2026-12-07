//! The main window's controls for the sheet window: the button that puts the sheet into a window of
//! its own, and what the sheet panels show while it is there.

import { SHEET_WINDOW } from "../midi/addresses";
import { Icon } from "../shell/Icon";
import { bringSheetBack, openSheetWindow } from "./sheetWindow";

/** The arrow-out button in a sheet panel's head. MIDI-learnable as "Sheet window" (a toggle). */
export function PopOutButton() {
  return (
    <button
      className="sheet-btn"
      onClick={openSheetWindow}
      data-midi={SHEET_WINDOW}
      title="Open sheet in its own window · Shift+L"
      aria-label="Open sheet in its own window"
    >
      <Icon name="popout" />
    </button>
  );
}

/** The sidebar while the sheet is in its own window: a narrow note and the way back. */
export function SheetAway() {
  return (
    <div className="sheet-away">
      <Icon name="popout" />
      <b>Sheet is in its own window</b>
      <div className="sheet-away-btns">
        <button className="sheet-btn" onClick={openSheetWindow} title="Bring the sheet window to the front">
          Show window
        </button>
        <button className="sheet-btn" onClick={bringSheetBack} title="Close the sheet window and show the sheet here again · Shift+L">
          <Icon name="popin" /> Bring back
        </button>
      </div>
    </div>
  );
}

/** One line over the editor's preview while the sheet is in its own window. */
export function SheetAwayBar() {
  return (
    <div className="sheet-away-bar">
      <Icon name="popout" />
      <span>Sheet is in its own window</span>
      <span className="grow" />
      <button className="sheet-btn" onClick={openSheetWindow} title="Bring the sheet window to the front">
        Show window
      </button>
      <button className="sheet-btn" onClick={bringSheetBack} title="Close the sheet window · Shift+L">
        <Icon name="popin" /> Bring back
      </button>
    </div>
  );
}
