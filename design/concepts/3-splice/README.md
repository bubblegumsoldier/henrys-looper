# Konzept 3 — Splice

![Live, Studio-Modus](live.jpg)

## Idee

Ein Loop ist ein Stück Band, zu einem Ring geklebt, das an einem festen Kopf vorbeiläuft. *Splice*
nimmt dieses Bild wörtlich und macht es zum Ordnungsprinzip der ganzen App: **Eine senkrechte
Kopf-Linie steht fest und läuft durch alle Spuren, sie ist das „Jetzt“.** Jede Spur ist ein waagrechtes
Bandstück, das von rechts nach links durch den Kopf zieht. Links vom Kopf liegt, was gerade gespielt
hat, rechts, was gleich kommt. Wo der Loop sich schließt, sitzt eine **Klebestelle** auf dem Band: ein
schräger Schnitt unter einem durchscheinenden Klebestreifen, alle vier Takte. Weil die Zukunft sichtbar
ist, werden wartende Aktionen zu Dingen, die auf dem Band auf den Kopf *zufahren*. Der Stopp von *Bass*
ist eine bernsteinfarbene Fahne drei Schläge rechts vom Kopf, und danach ist das Band schon
schraffiert und still. Man liest nicht mehr „Stop in 3 beats“, man *sieht* es kommen. Das Material ist
ein warmes, mattes Studio: Oxidbraun, Creme, feine Körnung, und Spurnamen auf **geprägtem
Beschriftungsband** (erhabene weiße Versalien auf farbigem Streifen). Das ist nicht der Nachbau
irgendeiner Maschine, eher die Werkbank, auf der man Band schneidet.

**Signatur:** die feste Kopf-Linie mit dem „NOW“-Reiter · Klebestellen an jeder Loop-Grenze · geprägte
Namensbänder.

| Live (Studio) | Setup als Steckfeld (Daylight) | Kachel 600 × 600 |
|---|---|---|
| ![](live.jpg) | ![](setup.jpg) | ![](thumb.jpg) |

## Warum das für diesen Looper passt

- **Ein Musiker, beide Hände am Instrument.** Der wichtigste Blick auf der Bühne ist: *Was passiert
  am nächsten Taktstrich?* Hier ist die nahe Zukunft jeder Spur auf derselben Höhe ablesbar, ohne
  Text: Stopp-Fahne, Loop-Ende, leeres Band, der nächste Spleiß.
- **Der Stopp am Taktende** (die neue Grundbedienung) bekommt ein natürliches Bild: Die Fahne sitzt
  *am Taktstrich*, der Countdown sind die Punkte zwischen Kopf und Fahne.
- **Aufnahme** ist sichtbar als *Schreiben*: links vom Kopf frisches rotes Oxid, rechts unbespieltes,
  helleres Band („BLANK TAPE“) und der gestrichelte Schnitt, an dem sich der Loop schließen wird
  („Loop closes · 1¾ bars“).
- **Overdub** ist eine weitere Spur *auf demselben Band*: Ebenen liegen als schmale Streifen
  übereinander, die neue Ebene wird magenta geschrieben, ihr Rest bis zum Loop-Ende ist gestrichelt
  vorgezeichnet.
- **MIDI-Spuren** tragen statt Wellenform Notenblöcke (Hi-Hat, Snare, Kick als drei Bahnen).
- **Muted:** das Band läuft weiter (der Loop bleibt im Takt), die Wellenform ist entsättigt, ein
  Stempel „MUTED“ liegt darauf.

## System

### Farben

Zwei Modi. **Studio** (dunkel, warm) ist Standard für Bühne und dunkle Räume; **Daylight** (Creme) für
Proben am Tag, Setup und Social-Media-Aufnahmen bei Tageslicht. Das Band selbst bleibt in beiden Modi
dunkles Oxid: Es ist ein Material, keine Fläche des Themas.

```css
.studio {                       /* Standard */
  --ground: #17120f;  --deck: #1e1814;  --deck-2: #261f1a;  --deck-3: #31281f;  --inset: #0f0b09;
  --line: rgba(240,226,204,.09);  --line-2: rgba(240,226,204,.16);
  --tx-1: #f2e8d5;  --tx-2: #c4b49a;  --tx-3: #8f7f69;
  --tape: #3b2a1f;  --tape-hi: #4a3526;  --tape-blank: #5a4636;  --wave: #ecdfc6;  --head: #f6ecd9;
  --rec: #ff4b3e;  --dub: #e35fd6;  --play: #93d69a;  --stop: #8f7f69;  --pend: #f4b63f;  --hear: #5fcbe2;
  --on-dark: #160f0b;
}
.daylight {
  --ground: #efe6d4;  --deck: #f7f0e2;  --deck-2: #e6dbc6;  --deck-3: #d9ccb4;  --inset: #2a211b;
  --line: rgba(60,40,25,.12);  --line-2: rgba(60,40,25,.22);
  --tx-1: #241a13;  --tx-2: #57463a;  --tx-3: #7f6c5b;
  --tape: #3a2a20;  --tape-hi: #4b3628;  --tape-blank: #6e5948;  --wave: #f0e3ca;  --head: #1d140e;
  --rec: #d92b20;  --dub: #b02fa6;  --play: #2f8a46;  --stop: #7f6c5b;  --pend: #b97a00;  --hear: #0f84a3;
  --on-dark: #fffaf0;
}
```

| Zustand | Farbe | Form / Ort (zusätzlich zur Farbe) | Wort |
|---|---|---|---|
| Record | Signalrot | gefüllter Punkt; frische Wellenform links vom Kopf, rechts leeres Band, gestrichelter Schnitt | Record |
| Overdub | Magenta | Ring mit Punkt; *schmaler zusätzlicher Streifen* auf dem Band | Overdub · layer n |
| Play | Salbeigrün | Dreieck; volle creme Wellenform | Play |
| Stop / still | Warmgrau | Quadrat; Band ohne Kopf-Glühen | Stopped |
| Wartend (pending) | Bernstein | Sanduhr; **Fahne auf dem Band** + Schraffur dahinter + Punkte-Countdown | Stop in 3 beats |
| Monitor | Cyan | Mikrofon | Monitor |
| Muted | Creme-Fläche am Knopf | durchgestrichener Lautsprecher; Stempel „MUTED“, entsättigtes Band | Muted |

Spurfarben sind Identität, nicht Zustand. Sie erscheinen nur auf dem Namensband (#a5742c, #7258bd,
#a94a74, #2c7a69, #a3502b, #3d60a3 …), so dunkel gewählt, dass weiße Prägeschrift lesbar bleibt.
Der **Kopf-Polschuh** (das kurze Stück Kopf-Linie auf jedem Band) leuchtet in der Zustandsfarbe der
Spur: Ein Blick die Linie entlang zeigt alle Zustände in einer Spalte.

### Schrift

- **Bricolage Grotesque** (SIL Open Font License 1.1): Wörter, Knöpfe, Zustandswörter (800, Versalien).
  Warm, leicht eigenwillig, mit optischer Größe.
- **Martian Mono** (SIL Open Font License 1.1): Zahlen, Zählwerk, Beschriftungen, Prägeband.
  Variable Breite (75–112,5): schmal (≈ 80 %) für dichte Zeilen in den Spurköpfen, normal fürs Zählwerk.
- Beide über Google Fonts, frei mit der App auszuliefern (lokal einbetten, kein CDN zur Laufzeit).

### Form und Abstand

- 4er-Raster wie heute; Radien weich: Knöpfe 10 px, Spurzeilen 14 px, Panels 16 px.
- **Prägeband:** 24–26 px hoch, Enden 4 px schräg abgeschnitten (`clip-path`), Versalien mit 0,12–0,16 em
  Sperrung, Prägung über zwei Textschatten (hell oben, dunkel unten).
- **Band:** 66 px hoch in der Live-Ansicht, 1 Takt = 100 px; links vom Kopf um 40 % abgedunkelt, an den
  Rändern ins Deck ausgeblendet. Kopf bei ~38 % der Bandbreite (mehr Zukunft als Vergangenheit).
- Spur = eine Zeile: Kopf (Name, Quelle, Zustand, Pegel) · Band · Bedienfeld (zwei Reihen à ≥ 46 px:
  Record, Overdub, Play, geteilter Stop | Monitor, Undo, Mute, Clear track, More).
- Zählwerk-Fenster sind vertieft (`inset`), Ziffern auf „Rollen“ mit Schatten oben/unten.

### Ikonografie

2-px-Strich, runde Enden, 24er-Raster; Zustandsicons gefüllt (Record-Punkt, Play-Dreieck,
Stop-Quadrat), Werkzeuge als Strich. Eigenes Motiv: der **Spleiß-Ring** (Kreis mit schrägem Schnitt)
als App-Zeichen und als Markierung „Loop-Anfang“ im Lineal.

### Bewegung

- **Das Band läuft stetig** (nicht taktweise springend): Geschwindigkeit = 1 Takt pro Taktdauer
  (96 BPM, 4/4 → 100 px in 2,5 s = 40 px/s). Ruhig genug, um nicht zu flimmern, schnell genug, um
  „läuft“ zu sagen.
- **Der Schlag:** Der Kopf-Reiter „NOW“ und die Beat-Pille im Zählwerk blitzen auf jedem Schlag kurz
  auf (80 ms hell, 200 ms Abklingen); auf der Eins zusätzlich die Taktstriche auf allen Bändern.
  Keine pulsierenden Ganzflächen.
- **Aufnahme:** Die rote Wellenform *wächst am Kopf* aus dem leeren Band heraus; der Polschuh glüht rot.
  Kein Blinken: Das Schreiben selbst ist die Bewegung.
- **Wartende Aktion:** Die Fahne erscheint am Ziel-Taktstrich mit kurzem Einrasten (120 ms) und fährt
  mit dem Band auf den Kopf zu; die Countdown-Punkte verschwinden einer pro Schlag. Erreicht sie den
  Kopf, klappt sie um, und der Zustand wechselt. Zurücknehmen (S noch einmal) lässt sie nach oben
  wegklappen.
- **Loop-Wrap:** Läuft ein Spleiß durch den Kopf, leuchtet der Klebestreifen einmal kurz creme auf,
  und das Lineal zählt wieder ab „1“. Die Bewegung selbst geht ohne Sprung weiter, denn genau das ist
  ein Loop.
- **Reduzierte Bewegung** (`prefers-reduced-motion` oder Schalter im Setup): Das Band steht still, und
  der **Kopf wandert** von links nach rechts über einen festen Loop (wie eine klassische Playhead),
  springt am Loop-Ende zurück. Alle Zustandsbilder (Fahne, leeres Band, Streifen) bleiben gleich.

## Zweiter Bildschirm: Setup als Steckfeld

![Setup, Daylight](setup.jpg)

*Tracks and inputs* wird zum Steckfeld: links die Eingänge (In 1 · Mic, In 2 · Guitar, MIDI · All MIDI
devices) mit Buchse und Pegel, rechts die Spuren mit ihrem Namensband; Kabel in Spurfarbe zeigen, wer
woran hängt. Rechts an jeder Spur, wohin sie geht (Main / Monitor). Die anderen Abschnitte
(*Audio device, Output buses, Clock, Engine, Application, Keyboard*) stehen als geprägte Reiter links und
als Karten rechts. Gerendert im Daylight-Modus.

## Kachel

![Kachel](thumb.jpg)

Drei Bänder, eine Kopf-Linie, ein Spleiß, eine Fahne: Das ist auch auf dem Handy und als Vorschaubild
eines Performance-Videos sofort „Henrys Looper“.

## Umsetzbarkeit

**Was es braucht**

- **Tokens/CSS** decken Kopf, Bedienfeld, Zählwerk, Prägeband und beide Modi ab (größtenteils Austausch
  von `tokens.css` + `live.css`; Komponentenstruktur der Kachel bleibt, wird aber Zeile statt Spalte).
- **Neu:** eine Band-Komponente. Empfehlung: **ein gemeinsames `<canvas>`** für alle Bänder (nicht
  eines je Spur), gezeichnet in einem `requestAnimationFrame`-Takt, der aus der Engine-Uhr (Sample-
  Position) interpoliert. Die Wellenform jeder Ebene wird *einmal* als Spitzenwert-Streifen
  (z. B. 1 Wert pro 10 ms) in ein Offscreen-Canvas gerendert; pro Frame wird nur verschoben
  (`drawImage` mit Versatz modulo Loop-Länge) plus Overlays (Kopf, Fahnen, Spleiße). Das ist billig,
  auch ohne WebGL.
- **Engine-Seite:** Wellenform-Spitzen je Ebene (neu im Status oder als eigener Kanal, nur bei
  Änderung), während der Aufnahme fortlaufend die neuen Spitzen. MIDI-Loops: Notenliste ist schon da.
  Der Countdown der wartenden Aktion (`pending_bars/beats`) existiert bereits.
- **Wiederverwendbar:** Pegelanzeigen (`HMeter`) bleiben DOM/CSS wie heute; Setup-Steckfeld ist SVG
  (statisch, nur bei Änderung neu).

**Leistung:** Ein Canvas von ~730 × 700 px bei 60 fps mit 6–8 `drawImage`-Aufrufen ist auf einem
MacBook im Bereich von 1–2 % einer Kern-Last und liegt auf der GPU-Komposition. Wichtig: das Canvas
läuft im UI-Prozess, *nie* im Audio-Thread; bei verdecktem Fenster oder im Setup wird der rAF-Takt
angehalten. Auf schwacher Hardware kann das Band auf 30 fps fallen, ohne dass die Aussage leidet.

**Barrierefreiheit**

- Kontrast: Creme #f2e8d5 auf #17120f ≈ 15:1; Sekundärtext #c4b49a ≈ 9:1; Tertiär #8f7f69 ≈ 4,6:1.
  Daylight: #241a13 auf #efe6d4 ≈ 14:1. Weiße Prägeschrift auf den Spurbändern ≥ 4,5:1 (deshalb die
  dunklen Spurfarben).
- Farbenblindheit: Rot (Record) und Magenta (Overdub) sind für Deuteranopie/Protanopie besser
  getrennt als Rot/Orange heute, entscheidend sind aber die Formen: Record = ganze Bandbreite +
  leeres Band rechts, Overdub = schmaler Zusatzstreifen, Pending = Fahne + Schraffur, Muted = Stempel.
  Jeder Zustand hat dazu Icon und Wort.
- Bewegung: Dauerbewegung kann bei manchen Menschen Unwohlsein auslösen → Reduced-Motion-Modus wie
  oben (stehendes Band, wandernder Kopf). Kein Blinken über 3 Hz.

**Risiken**

- Die horizontale Zeilenanordnung braucht Breite: Bei 1024 × 768 muss das Band schmaler werden
  (weniger Zukunft sichtbar) oder das Bedienfeld kompakter (Icons ohne Wort). Bei 8 Spuren werden die
  Zeilen ~80 px hoch; das geht, aber die Knöpfe werden kleiner als die heutigen 64 px.
- Eine stetig laufende Fläche zieht Blicke an; der Effekt muss ruhig bleiben (gedämpfte Vergangenheit,
  keine Glanzlichter auf dem Band).
- Lange Loops (16 Takte) bei 100 px/Takt: Ein Spleiß ist dann selten im Bild. Lösung: Maßstab pro
  Loop-Länge anpassen (immer ~1,5 Loops sichtbar) oder Spleiß-Vorschau am rechten Rand.
- Wellenform-Daten von der Engine sind neue Arbeit (Protokoll, Speicher) – ohne sie bleibt nur ein
  Platzhalter-Band.

## Dateien

| Datei | Inhalt |
|---|---|
| `live.html` / `live.png` / `live.jpg` | Live-Ansicht, Studio-Modus, 1440 × 900 |
| `setup.html` / `setup.png` / `setup.jpg` | Setup › Tracks and inputs als Steckfeld, Daylight-Modus, 1440 × 900 |
| `thumb.html` / `thumb.png` / `thumb.jpg` | Erkennungs-Kachel 600 × 600 |

Die HTML-Dateien sind eigenständig (CSS und Icons eingebettet, Schriften von Google Fonts; die
Wellenformen werden beim Laden per Skript deterministisch erzeugt). Neu rendern:
`sh design/concepts/render.sh design/concepts/3-splice/live.html 1440 900`.
