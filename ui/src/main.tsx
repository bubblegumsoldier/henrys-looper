import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { IS_SHEET_WINDOW } from "./windowKind";
// The design system, verbatim from design/ (tokens, icons, components, live), then what the app
// adds on top (interaction states, pulses, drawer, popovers).
import "./design/fonts.css";
import "./design/tokens.css";
// Light or Night, before the first paint.
import "./shell/theme";
import "./design/icons.css";
import "./design/app.css";
import "./design/live.css";
import "./shell/shell.css";
// Last: the shared Folio forms over every component stylesheet (see the file).
import "./design/folio.css";

// Development only: lets a shell script drive the app for screenshots (see dev/autopilot.ts).
if (import.meta.env.DEV && !IS_SHEET_WINDOW) void import("./dev/autopilot");

const root = ReactDOM.createRoot(document.getElementById("root")!);
if (IS_SHEET_WINDOW) {
  // The sheet in a window of its own (opened by the host, `sheetwin.rs`): only the sheet, large.
  document.documentElement.classList.add("sheet-window");
  void import("./sheet/stage/SheetStage").then(({ SheetStage }) =>
    root.render(
      <React.StrictMode>
        <SheetStage />
      </React.StrictMode>,
    ),
  );
} else {
  root.render(
    <React.StrictMode>
      <App />
    </React.StrictMode>,
  );
}
