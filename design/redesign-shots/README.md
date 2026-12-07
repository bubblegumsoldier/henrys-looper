# Redesign screenshots

The real UI (`ui/`) with a mocked engine, headless Chrome at 1440 × 900 (scaled to 1200 px wide),
taken with `shoot.sh` from the dev-only page `ui/dev/preview.html`. No audio device and no real
app were involved. Each screen exists as `-light` and `-night`.

Template: `design/concepts/manuscript-v3/` (Folio).

| File | Screen |
| --- | --- |
| `live-*` | Live: Folio cards, song timeline at 50 % zoom, release armed |
| `live-zoom10-*`, `live-zoom100-*` | Song timeline zoom 10 % and 100 % (50 % is `live-*`) |
| `live-sheet-*` | Live with the sheet open beside the stage (key L) |
| `live-free-*` | Free looping without a score (record waiting for the grid) |
| `live-countin-*` | Count-in before the score starts |
| `live-empty-*` | No tracks, stopped |
| `live-detail-*` | Track drawer (levels, channel, device chain) |
| `live-engine-*` | Engine popover (load, buses, outputs, levels) |
| `live-learn-*` | MIDI learn active |
| `live-narrow-light` | 1024 × 700: the margin as a header row, compact cards |
| `arrangement-*` | Arrangement grid (1a): sections as columns, NOW / UP NEXT, inspector |
| `arrangement-text-*` | Score as YAML with block preview |
| `arrangement-sheet-*` | Sheet editor and preview (with the pop-out button in the preview's head) |
| `sheet-window-*` | The sheet in its own window (stage screen), 1920 × 1080: NOW / NEXT, current line held at 40 %, controls bottom right (they fade after 3 s without mouse) |
| `sheet-window-portrait-*` | The same at 1080 × 1920 (portrait screen): the longest line sets the font, A+ is off |
| `live-sheet-away-*` | Live while the sheet is in its own window: the sidebar only says so (Show window · Bring back) |
| `arrangement-sheet-away-*` | Sheet editor while the sheet is in its own window: one line over the preview |
| `arrangement-mixer-*` | Arrangement with the mixer open |
| `arrangement-noscore-*` | Arrangement without a score |
| `setup-{audio,tracks,tempo,midi,plugins,recording,general}-*` | Every Setup page |

The sheet window shots are scaled so the longer side is 1200 px. Preview parameters for them:
`window=sheet` (the stage window), `popped=1` (the main window while it is open), `scale=`,
`idle=1` (controls faded out), `full=1` (full-screen icon state).

## Deliberate deviations from the mockups

- Lyrics on the sheet stay in IBM Plex Mono: chords are placed by column, which only lines up in
  a monospaced face.
- The Arrangement keeps its time grid (bar ruler, clip lengths in proportion, playhead) and the
  track heads keep their controls (input, monitor, level, mute/solo, pan); the mockup only shows
  word cells.
- The title bar keeps the transport and the LCD in the Arrangement; there, below 1500 px window
  width, the wordmark gives way so that nothing is pushed out of the window.
- Learned MIDI controls show their binding as a small badge (e.g. `Note 36`, `CC 64`) on Live,
  so the binding is visible on stage.
- The left margin keeps the full clock controls of the old Live page in free looping (grid,
  count-in, tempo with tap, metre, clear all), below the Folio position block.
- At very low window height (700 px) the cards drop the next-section line and the meters; every
  button stays.
- The preview harness (`ui/dev/`, `ui/src/dev/`) is only loaded by the dev server, never bundled.
