# Konzept 2 — Downbeat

![Live](live.jpg)

## Idee

Ein Looper ist quantisierte Zeit. Ein Loop von 4 Takten im 4/4 ist buchstäblich ein **Quadrat aus
4 × 4 Schlägen** – und genau so zeigt Downbeat jeden Loop: als Matrix, Zeilen = Takte, Spalten =
Schläge (im 3/4 eine 4 × 3-Matrix). Die laufende Zelle leuchtet weiß, gespielte Zellen sind hell,
eine Aufnahme füllt ihr Quadrat Zelle für Zelle rot, ein Overdub legt Streifen darüber, ein
wartender Stopp schraffiert die Zellen bis zum Taktstrich, eine stummgeschaltete Spur ist
durchgekreuzt. Weil alle Spuren auf demselben Raster laufen, leuchtet die aktuelle Schlagspalte auf
allen sechs Quadraten gleichzeitig – der ganze Bildschirm atmet im Takt. Darüber ein Plakat: die
Position als riesige schmale Ziffern **3.2**, ein 16er-Streifen für den Loop, vier große
Schlagfelder. Hart, schwarz-weiß, fast ohne Rundungen, mit wenigen Signalfarben – ein Bühnenplakat,
das man aus drei Metern liest und das als Thumbnail einer Social-Media-Aufnahme sofort als
„das ist Henrys Looper“ erkennbar ist: ein Gitter mit einer leuchtenden Zelle.

| Live | Mixer | Kachel 600 × 600 |
|---|---|---|
| ![Live](live.jpg) | ![Mixer](mixer.jpg) | ![Kachel](thumb.jpg) |

## System

### Modus

**Nur dunkel, bewusst.** Downbeat ist für die Bühne und dunkle Räume gemacht; die Identität lebt
davon, dass eine einzelne weiße Zelle auf Schwarz das Hellste im Raum ist. Ein heller Modus würde
das Signal umkehren (die leuchtende Zelle wäre ein dunkles Loch) und die Zustandsfarben (Rot,
Orange, Gelb auf Weiß) verlören Kontrast. Das deckt sich mit der heutigen Regel in `tokens.css`
(„Ein helles Thema ist nicht vorgesehen“).

### Farb-Tokens

```css
--g0: #09090a;   /* Grund */
--g1: #111113;   /* Kachel, ausgewählte Spur #141416 */
--g2: #1a1a1d;   /* Taste */
--g3: #26262a;   /* Tastenkante */
--rule: #2c2c31; /* Rasterlinie, leere Zelle */

--cell-take: #2f3036;  /* aufgenommen, in diesem Durchlauf noch nicht gespielt */
--cell-past: #74767d;  /* in diesem Durchlauf schon gespielt */
--cell-now:  #ffffff;  /* der laufende Schlag (mit Glühen) */

--ink: #f2f2ee;  --ink-2: #a3a3a0;  --ink-3: #6c6c6a;  --ink-inv: #09090a;

--rec:  #ff3b30;  /* Record   – Vollfläche, Icon Kreis */
--dub:  #ff9500;  /* Overdub  – Streifen 135°, Icon Ring mit Punkt */
--play: #f2f2ee;  /* Play     – weiß, Icon Dreieck */
--pend: #ffd60a;  /* wartet   – Schraffur −45° + gestrichelte Kante + Countdown-Ziffer, Icon Sanduhr */
--hear: #32d6f0;  /* Monitor  – Cyan, Icon Mikrofon; auch „Effekt an“ und MIDI-Noten */
--learn:#e879f9;  /* nur MIDI-Learn */
--ok:   #30d158;  /* Systemstatus */

--hatch:   repeating-linear-gradient(-45deg, rgba(255,214,10,.55) 0 3px, transparent 3px 7px);
--stripes: repeating-linear-gradient(135deg, #ff9500 0 4px, rgba(255,149,0,.18) 4px 8px);
```

Spur-Identitätsfarben (`--trk-*`) entfallen: eine Spur ist ihre **Ziffer** (Taste 1–6) und ihr
**Name** in Versalien. So bleibt Farbe ausschließlich für Zustände.

| Zustand | Farbe | Füllung der Zelle | Icon | Wort |
|---|---|---|---|---|
| Record | Rot | voll | ● | RECORD |
| Overdub | Orange | Streifen | ◉ | OVERDUB · LAYER n |
| Play | Weiß | grau → hell, laufende Zelle weiß | ▶ | PLAY |
| Stopp wartet | Gelb | Schraffur + gestrichelt + Ziffer | ⧗ | STOP IN 3 BEATS |
| Muted | – | hohl, ganzes Quadrat durchgekreuzt | Lautsprecher × | MUTED |
| Monitor | Cyan | – | Mikrofon | MONITOR ON |
| MIDI-Loop | Cyan-Punkte | Noten als Punkte in der Zelle | Tastatur | MIDI LOOP · 38 NOTES |

### Typografie (alle SIL Open Font License 1.1, frei mit der App auszuliefern)

- **Big Shoulders Display** 700/900 – die riesige Position, Spurnamen, Zustandswörter. Schmal,
  plakativ, Ziffern mit hoher Lesbarkeit auf Distanz.
- **Barlow Condensed** 500–700 – alle Beschriftungen in Versalien mit 0,08–0,14 em Sperrung,
  Tasten.
- **JetBrains Mono** 500/700 – Daten: Takt/Schlag, Sekunden, dB, Eingänge, Engine-Zeile.

Schriftgrößen: Hero 196 px, Spurname 24 px, Zustandswort 24 px, Beschriftung 11–15 px (Versalien),
Daten 12 px Mono. In der echten App die Fonts lokal bündeln (keine Google-Fonts-Abfrage zur
Laufzeit).

### Form, Raster, Abstände

- Modul 4 px; Loop-Zelle 50 px (46 px im Kopf-Streifen), Fuge 4 px; Takte im Streifen durch 10 px
  getrennt. Jedes Element sitzt auf dem Raster.
- **Radius 0.** Keine Schatten außer dem Glühen der laufenden Zelle. Trennung durch 1-px-Linien
  (`--rule`), nicht durch Karten. Spuren sind Spalten, kein Kachel-Abstand.
- Bedienelemente sind **quadratische Tasten** wie auf einem Gitter-Controller: Record · Overdub ·
  Play 62 px hoch, die geteilte Stop-Taste (große Fläche „Stop · at bar end“, rechts das kleine
  rote Quadrat „Stop now“) und Monitor · Undo · Mute 44 px.
- Aktiv = Fläche invertiert (weiß mit schwarzer Schrift) bzw. Zustandsfarbe als Fläche.

### Ikonografie

Eigene Icons auf 20 × 20-Raster, 2-px-Strich, eckige Enden, geometrisch (Kreis, Ring, Dreieck,
Quadrat, Sanduhr aus zwei Diagonalen, Mikrofon aus Rechteck). Keine Rundungen außer bei Record und
Overdub, die gerade dadurch auffallen. Das App-Symbol ist das 4 × 4-Gitter mit einer leuchtenden
Zelle (oben links in der Titelleiste).

### Bewegung

- **Der Schlag:** Pro Schlag wandert die weiße Zelle eine Spalte weiter; die Schlagspalte bekommt
  auf allen Spuren gleichzeitig eine helle Innenkante, das Schlagfeld im Kopf wird weiß. Kein
  Blitzen der ganzen Fläche – nur eine Zelle pro Spur wechselt. Die Zelle springt (kein Fade,
  0 ms), danach glimmt sie in 60 % der Schlagdauer auf 80 % Helligkeit ab: so ist der Einsatz scharf
  und der Rest ruhig.
- **Aufnahme:** Die laufende Zelle füllt sich von links nach rechts rot (Fortschritt innerhalb des
  Schlags), danach wird sie voll. Noch nicht aufgenommene Zellen sind rot gestrichelt – man sieht,
  wie viel vom Quadrat noch fehlt.
- **Overdub:** Die Streifen laufen langsam diagonal (eine Streifenbreite pro Schlag) – die einzige
  dauernde Bewegung, sie unterscheidet Overdub auch ohne Farbe von Record.
- **Wartende Aktion:** Die Zellen bis zum Taktstrich bekommen eine „marschierende“ gestrichelte
  Kante; die Countdown-Ziffer (3 → 2 → 1) springt mit jedem Schlag. Beim Taktstrich fallen die
  restlichen Zellen in einem Schritt auf „leer“ (Stopp) bzw. füllen sich (Record/Play).
- **Loop-Wrap:** Wenn die weiße Zelle von unten rechts nach oben links springt, wird das ganze
  Quadrat für einen Schlag einmal kurz 1 px heller umrandet und alle „gespielten“ Zellen fallen
  gleichzeitig auf „aufgenommen“ zurück – das Quadrat „leert sich“ für den nächsten Durchlauf. Beim
  Overdub kommt dabei ein Ebenen-Strich unten in den Zellen dazu.
- **Reduzierte Bewegung** (`prefers-reduced-motion`): kein Glühen, keine laufenden Streifen, nur der
  Sprung der Zelle.

### Signatur

1. **Das Loop-Quadrat** (Takte × Schläge) als dominantes Element jeder Spur.
2. **Die gemeinsame Schlagspalte**, die auf allen Spuren zugleich leuchtet.
3. **Die Plakat-Position „3.2“** in riesigen schmalen Ziffern.
4. Das App-Symbol: 4 × 4-Gitter, eine Zelle an.

Im Mixer trägt sich das weiter: Fader und Pegel sind Säulen aus denselben Zellen, die Effektkette
sind sechs Buchstabenzellen (O H E C D R), die Busse eine Zellenmatrix Loop/Input × Main/Monitor,
Pan eine Zeile aus 9 Zellen; oben rechts läuft die Position als Mini-Quadrat mit.

## Machbarkeit

**Umfang.** Mehr als Tokens: die Farben, Schriften, Radien und Tasten sind CSS-Arbeit in
`tokens.css`/`live.css`/`mixer.css`, aber das Loop-Quadrat ist eine **neue Komponente**
(`LoopSquare`) in `TrackTile.tsx`, die den Status pro Zelle aus vorhandenen Daten ableitet:
`clock.bar`, `clock.beat`, `loop_bars`, `take_bar`, `pending_kind/pending_bars/pending_beats`,
`layers`, `muted`. Neue Engine-Daten braucht es nicht. Für MIDI-Loops: Noten pro Schlag aus den
Ebenen zählen (die Noten sind im UI bekannt). Der Mixer-Fader als Zellsäule ist ein Umbau von
`Fader`/`VMeter` (Zeichnung), die Logik bleibt. Layout: Spuren als Spalten statt Karten, Kopf neu
(Position, Streifen, Uhr). Schätzung: Tokens + Kopf + Tasten 1–2 Tage, Loop-Quadrat 1–2 Tage,
Mixer-Zellen 1–2 Tage, Feinschliff für 7–8 Spuren und 1024 × 768 (dann Zellen 34 px, zwei Reihen)
1 Tag.

**60 fps.** 6 Spuren × 16 Zellen = 96 Elemente – unkritisch, *wenn* React nicht pro Schlag neu
rendert. Vorschlag: das Quadrat rendert seine Struktur nur bei Zustandswechsel (wie heute die
Kachel über die Struktur-Signatur); die Position läuft über **eine CSS-Variable am Wurzelelement**
(`--now: 9`), die der schon vorhandene Uhr-Takt setzt, und jede Zelle trägt `--i`; per
`style` mit `:is()`-Selektoren bzw. `data-now`-Attribut je Spur färbt CSS die Zelle. Das sind 1–2
Attributwechsel pro Schlag, nicht 60 pro Sekunde. Der Fortschritt *innerhalb* der Aufnahme-Zelle
ist eine CSS-Animation mit `animation-duration: var(--beat-dur)` (die Variable gibt es schon), also
ohne JS-Frames. Segment-Pegel: die vorhandenen Meter zeichnen bereits selbst; als Zellen auf
einem `<canvas>` je Pegel (oder `background` mit `linear-gradient` + Maske) bleibt es bei einem
Zeichenaufruf pro Frame. Overdub-Streifen animiert über `background-position` (Compositor-freundlich
mit `will-change`), oder bei schwacher GPU statisch.

**Barrierefreiheit.**
- *Lichtblitze:* Pro Schlag ändert sich nur eine kleine Fläche (≤ 1 % des Bildschirms pro Spur, in
  Summe < 6 %), bei 96 BPM 1,6 Wechsel/s – weit unter der WCAG-Grenze von 3 Blitzen pro Sekunde.
  Auch bei 200 BPM (3,3/s) bleibt die geänderte Fläche unter der Flächenschwelle. Trotzdem: das
  große Schlagfeld im Kopf darf nicht vollflächig weiß blitzen (es wird weiß und bleibt bis zum
  nächsten Schlag), und `prefers-reduced-motion` schaltet Glühen und Streifenlauf ab.
- *Kontrast:* `--ink` auf `--g0` 18:1, `--ink-2` 8:1, Rot auf Schwarz 5,6:1, Gelb 14:1, Cyan 11:1.
  Weiß auf Rot (RECORD-Fläche) 3,6:1 – zulässig nur für große fette Schrift (≥ 24 px bold, wie im
  Mockup); `--ink-3` (3,7:1) nur für Versal-Beschriftungen ≥ 12 px – für die echte App auf
  `#85857f` (≈ 5:1) anheben.
- *Farbsehschwäche:* Rot und Orange sind für Protanopie/Deuteranopie schwer zu trennen – darum
  unterscheiden sich Record und Overdub durch **Füllung** (voll vs. Streifen), Icon (Kreis vs. Ring)
  und Wort; Wartend durch Schraffur + gestrichelte Kante + Ziffer; Muted durch das Kreuz. Kein
  Zustand hängt an der Farbe allein (wie heute in `tokens.css` gefordert).

**Risiken.**
- Das Quadrat passt nur bei Loops bis 4 × 4 schön. Längere Loops (8 oder 16 Takte) brauchen eine
  Regel: Zeilen = Takte bis 8 (Zellen werden flach), darüber eine Zeile pro 2 Takte. Ungerade
  Takte (5/4, 7/8) ergeben breite, flache Rechtecke – funktioniert, sieht aber weniger ikonisch aus.
- Freie Spuren mit eigener Loop-Länge (Spur 2 Takte, Spur 4 Takte) zeigen verschieden hohe
  Quadrate – gewollt, aber die gemeinsame Schlagspalte muss dann pro Spur gerechnet werden.
- Sehr hart und laut: wer lange im Arrangement editiert, könnte die Strenge ermüdend finden; das
  Arrangement sollte dieselben Tokens mit weniger Glühen nutzen.
- Drei Schriften = etwa 300 KB Fonts im Bundle (unkritisch für eine Desktop-App).

## Dateien

- `live.html` → `live.png`, `live.jpg` – Live-Ansicht 1440 × 900
- `mixer.html` → `mixer.png`, `mixer.jpg` – Mixer 1440 × 900
- `thumb.html` → `thumb.png`, `thumb.jpg` – Kachel 600 × 600 („auf einen Blick erkennbar“)
- `downbeat.css` – gemeinsame Tokens und Bausteine, `icons.js` – SVG-Icons der Mockups
- Rendern: `sh design/concepts/render.sh design/concepts/2-downbeat/live.html 1440 900`
