# 1c · Lead Sheet – eine Spur im Fokus, alle im Blick

![Live](live.jpg)

## Idee

Ein Lead Sheet ist das eine Blatt, das ein Musiker auf dem Pult hat: die Seite, die er
gerade spielt, und am Rand, was im Stück sonst passiert. Die Live-Ansicht übernimmt genau das
Layout, das im Arrangement gefallen hat – **Seite + Seitenleiste**:

- **Links (58 %) die Seite:** die ausgewählte Spur, groß. Riesiger Name, riesiges Zustandswort,
  eine breite Loop-Linie mit Taktkerben und Abspielstrich (bei MIDI-Spuren die Anschläge als
  kurze Striche, Höhe = Anschlagstärke), In/Out, Ebenen und alle sieben Knöpfe mit 104 px Höhe
  (Record, Overdub, Play, geteilter Stop mit rotem „now“, Monitor, Undo, Mute). Darüber
  Takt·Schlag in 178 px, Tempo, Uhr und Eingänge.
- **Rechts (42 %) das Inhaltsverzeichnis:** alle sechs Spuren als ruhige Liste, eine Zeile je
  Spur – Ziffer, Name, Zustandswort in 30 px, Wartendes („Stop in 3 beats“), eine Mini-Loop-Linie
  und die drei Bühnen-Knöpfe (Overdub/Record · Play · Stop mit „now“), 66 px hoch. Die
  ausgewählte Zeile hat denselben hellen Grund wie die Seite links und keine Trennlinie zur Seite:
  sie *ist* die aufgeschlagene Seite.

**Warum das für einen einzelnen Musiker passt:** Henry hat beide Hände an Gitarre und Mikro;
gespielt wird meist mit Pedal oder Tasten (1–6 wählen, R O P S M U Q handeln auf der Auswahl).
Die Software spricht also fast immer *mit einer Spur* – dann soll diese Spur auch das Größte auf
dem Bildschirm sein, und jeder Knopf, den das Pedal drückt, ist links sichtbar. Gleichzeitig
braucht er die Gewissheit „was macht der Rest?“ – das beantwortet die rechte Liste, Zeile für
Zeile auf gleicher Höhe, ohne dass sechs gleich laute Kacheln um Aufmerksamkeit konkurrieren.
Ein schneller Eingriff auf einer anderen Spur geht trotzdem mit einem Tipp in deren Zeile.
Der erste Knopf einer Zeile ist der Schreib-Knopf, der gerade Sinn hat: *Record*, solange die
Spur leer ist oder aufnimmt, *Overdub*, sobald sie einen Loop hat.

## Was sich gegenüber Manuscript ändert

- **Keine Notensatz-Zeichen mehr:** keine Wiederholungszeichen (auch nicht in der Wortmarke),
  keine Fermate, kein „♩ = 96“ (jetzt „96 BPM“), keine Notenlinien, Pausen, Notenköpfe, keine
  Handschrift. Die Wortmarke ist schlicht „Henrys Looper“ in Fraunces.
- **Live ist neu gedacht, nicht entschlackt:** statt sechs gleichrangiger Notensysteme eine
  Fokus-Seite und eine Liste – dieselbe Aufteilung wie Arrangement + Inspektor.
- **Arrangement:** Sektionen A–F als Spalten, Spuren als Zeilen, jede Zelle ist *Zustandswort +
  Icon + dünne Linie*. Release ist eine kleine beschriftete Marke „until Release · Space“ am
  Ende der wartenden Sektion, keine Fermate. Die Inspektor-Zeilen rechts benutzen exakt die
  Grammatik der Live-Liste (Ziffer, Name, Zustandswort, Linie).
- Fraunces wird mit Normalziffern und hohem optischen Größenwert gesetzt – redaktionell,
  nicht „alte Partitur“.

## Erkennungszeichen

1. **Seite + Seitenleiste** in beiden Ansichten: links das, woran man gerade arbeitet, groß und
   hell; rechts das Verzeichnis auf etwas dunklerem Papier. Die ausgewählte Zeile verschmilzt mit
   der Seite.
2. **Die Linie als Zustandsform:** eine Linie über die Loop-Länge – einfach blau = Play, rot und
   vorn gestrichelt = Record, doppelt = Overdub, dreifach = Stack, gepunktet = Monitor,
   gestrichen und grau = Muted, Bernstein-Kasten bis zum Taktstrich = wartet. Dieselbe Linie in
   der Liste, in der Fokus-Seite und in jeder Arrangement-Zelle.
3. **Große Serifen-Zahl** für Takt·Schlag und Spurnamen; alles andere ruhige Plex Sans.
4. **Ein Akzent:** nur Aufnahme ist kräftiges Rot; alles andere ist Tinte mit gedämpften
   Zustandsfarben.

| Arrangement | Live · Night (Bühne) |
|---|---|
| ![Arrangement](arrangement.jpg) | ![Live Night](live-night.jpg) |

## Tokens

Schrift (alle SIL Open Font License 1.1): **Fraunces** (Namen, Zustandswörter, große Zahlen),
**IBM Plex Sans** (UI), **IBM Plex Mono** (Daten, Tasten). Formen: Radien 6–10 px, Haarlinien
statt Schatten, 4er-Raster, Live-Knöpfe ≥ 66 px (Liste) bzw. 104 px (Fokus).

```css
:root {            /* Papier – Standard für Proben, Zuhause, Videoaufnahmen */
  --paper: #f3eee4; --paper-2: #ebe4d6; --paper-hi: #faf7f0;
  --ink: #1d1b18; --ink-2: #474138; --ink-3: #6c6457; --ink-4: #a49a89;
  --rule: rgba(29,27,24,.13); --rule-2: rgba(29,27,24,.28);
  --rec: #c4362c; --dub: #a4560f; --play: #2c5a8c; --pend: #8c6408; --pend-line: #c09126;
  --hear: #1f6e66; --mute: #8c8476; --stop: #8c8476; --fx: #5b4d86;
}
.night {           /* Bühne – warmes Fast-Schwarz, Creme-Tinte */
  --paper: #16140f; --paper-2: #1e1b15; --paper-hi: #24201a;
  --ink: #ede6d6; --ink-2: #cbc2b0; --ink-3: #a1988a; --ink-4: #615a4e;
  --rule: rgba(237,230,214,.12); --rule-2: rgba(237,230,214,.26);
  --rec: #ff6656; --dub: #eea05a; --play: #8fb9ee; --pend: #e8c35e; --pend-line: #e8c35e;
  --hear: #6fd1c5; --mute: #8f877a; --stop: #8f877a; --fx: #b5a6ee;
}
```

**Bewegung:** Der Abspielstrich gleitet (eine CSS-Variable je Frame, `transform`), die Schlag-
Punkte springen auf den Schlag ohne Leuchten. Aufnahme: die rote Linie wächst hinter dem Strich,
die Spur-Zeile bekommt einen leichten Rot-Schleier. Wartend: der Bernstein-Kasten schrumpft
schlagweise auf den Taktstrich zu, die Zahl im Chip zählt herunter. Loop-Ende: der Strich springt
an den Anfang, die gespielte Linie wird in einem kurzen Wisch (120 ms) zurückgesetzt. Mit
`prefers-reduced-motion` springt der Strich schlagweise statt zu gleiten.

## Machbarkeit

- **Komponenten:** `FocusTrack` (links) und `TrackRow` (rechts) ersetzen `TrackTile`; beide
  nutzen dieselben Aktionen und Status-Daten wie heute (`TrackActions`, `LooperTrackStatus`),
  der geteilte Stop ist `StopSplit` mit neuer Haut. `LoopLine` ist eine kleine Komponente
  (Divs oder ein SVG), die auch das Arrangement benutzt. Auswahl gibt es schon (`selected`,
  Tasten 1–6). Tokens und Knöpfe sind reines CSS.
- **MIDI-Anschläge** auf der großen Linie: die Noten des MIDI-Loops sind im Status
  (`notes` je Ebene) nur als Anzahl da – für die Striche braucht es die Notenzeiten (einmal pro
  Aufnahme, nicht pro Frame). Für Audio-Spuren bleibt die Linie ohne Wellenform; eine Peak-Hülle
  wäre ein späterer Zusatz.
- **60 fps:** pro Frame bewegen sich nur 7 Abspielstriche und die Pegel – über eine
  gemeinsame CSS-Variable (`--pos`) und `transform`, ohne React-Renderings; die Pegel zeichnen
  sich wie heute selbst. Unkritisch.
- **Lesbarkeit/Kontrast:** Tinte auf Papier ≈ 15:1, `--ink-3` ≈ 5:1, Zustandswörter 30–46 px.
  Rot `#c4362c` auf Papier ≈ 5:1; weiße Schrift auf Rot ≈ 5:1. Night: Creme auf Fast-Schwarz
  ≈ 14:1. (Geschätzt, nicht gemessen.)
- **Farbenblind sicher:** jeder Zustand hat Wort + Icon + Linienform (einfach/doppelt/dreifach/
  gepunktet/gestrichen/Kasten); Rot und Orange unterscheiden sich zusätzlich durch einfache vs.
  doppelte Linie und gefüllten Kreis vs. Ring.
- **Risiken:** (1) Die rechte Liste zeigt pro Spur nur drei Knöpfe – Mute/Monitor/Undo einer
  *anderen* Spur brauchen erst die Auswahl (ein Tipp oder eine Ziffer). (2) Bei 8 Spuren werden
  die Zeilen ~95 px hoch – passt noch, die Mini-Linie rückt dann neben den Namen. (3) Papier auf
  einer dunklen Bühne blendet; Night sollte dort Standard sein (automatisch mit dem System-Modus
  oder fest im Setup). (4) Fokus heißt auch: wer die Auswahl vergisst, drückt R auf der falschen
  Spur – die verschmelzende Zeile und die große Ziffer links sollen das verhindern.

## Dateien

- `live.html` / `live.png` / `live.jpg` – Live, Papier, 1440×900
- `live-night.html` / `.png` / `.jpg` – Live, Night (Bühne)
- `arrangement.html` / `.png` / `.jpg` – Arrangement, Sektion C läuft, D wartet auf Release
- `lead.css` (Tokens und Bausteine), `icons.js` (Icon-Sprite der Mockups)
