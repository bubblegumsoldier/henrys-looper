# Manuscript v3 – neue Schrift, Folio-Live mit Song-Zeitleiste, Arrangement 1a, Blatt

Dritte Runde. Auswahl aus Runde 2: **Live = 1b Folio** (Kartenraster), **Arrangement = 1a**.
Neu: eine modernere Schrift, die **Song-Zeitleiste** oben in Live (mit Zoom) und das **Blatt**
(Text/Akkorde) im neuen Stil. Skizzen-Treue, aber durchgehend mit denselben Tokens
(`v3.css`) und derselben Zeitleisten-Komponente (`timeline.js`) gebaut.

## 1 · Schrift

![](type-specimen.jpg)

Drei Richtungen mit demselben Inhalt (Takt·Schlag-Ziffern, Zustandswort, Spurnamen, Beschriftung,
Zahlen, Knopf, Textzeile), dazu zum Vergleich Fraunces aus Runde 2:

| | Schrift | Lizenz | Charakter |
|---|---|---|---|
| **A (gewählt)** | **Familjen Grotesk** | SIL OFL 1.1 | zeitgenössische Grotesk mit Ink-Traps und leichtem Strichkontrast – wirkt *gedruckt* |
| B | Newsreader | SIL OFL 1.1 | moderne Zeitungs-Serif, ruhig – der sanfte Schritt, falls Serifen bleiben sollen |
| C | Schibsted Grotesk | SIL OFL 1.1 | kräftige Neo-Grotesk, sehr gut lesbar, aber ohne „Druck“-Charakter |

Daten (Pegel, dB, Tasten, Taktnummern in der Leiste) bleiben in **IBM Plex Mono** (SIL OFL 1.1).

**Warum A:** Die Ink-Traps und der leichte Stich-Kontrast tragen das Gefühl „gedruckte Stimme auf
dem Notenpult“ ohne eine einzige Serife; die Ziffern sind kompakt und schwer (eine „3·2“, die man
aus zwei Metern liest), die Kleinbuchstaben schmal genug für sechs Karten-Schlagzeilen, und eine
Familie deckt Schlagzeile, Bedienung und Liedtext ab – weniger Schriften, ruhigere Seiten.

## 2 · Live (Folio) mit Song-Zeitleiste

![](live.jpg)

Die Folio-Karten aus 1b, jetzt mit laufender Partitur („Evening Song“, 96 BPM, 4/4, 56 Takte,
acht Sektionen A–H). Gleicher Moment wie bisher: Takt 31 Schlag 2 = Chorus 2, Takt 3 von 8,
loopt bis Release, Release ist armiert → Bridge. Links im Rand Sektion, Takt/Schlag groß, der
amber gepunktete Release-Block und „Stop all“. Die sechs Karten zeigen dieselben Zustände; die
„next“-Zeile nennt jetzt auch den Zustand in der nächsten Sektion („Bridge: Stack“).

Night (Bühne), mit der Zeitleiste auf 10 %:

![](live-night.jpg)

## 3 · Die Zeitleiste und ihr Zoom

![](timeline-zoom.jpg)

- **Sichtbar ist Zoom × Songlänge.** Der Fensteranfang ist `jetzt − Fenster/2`, begrenzt auf den
  Song. Dadurch:
  - **100 %** – der ganze Song; die Ansicht steht still, nur die Marke wandert. Für „wie weit
    sind wir?“.
  - **50 %** (Standard) – die Marke wandert bis zur Mitte, bleibt dann stehen und der Song
    scrollt unter ihr weiter; im letzten Viertel läuft sie bis zum rechten Rand.
  - **10 %** – etwa fünf Takte um „jetzt“, mit Schlagstrichen: die letzten und die nächsten
    Takte, wo ein Wechsel oder das Ende eines Durchgangs landet.
- **Bedienung:** Klick auf 10 / 50 / 100 % in der Leiste; Tasten `+` / `−` in Live (wie im
  Arrangement); per MIDI lernbar („Timeline zoom“ – ein Pad schaltet weiter, ein Regler fährt
  stufenlos 10–100 %). Der Zoom wird gemerkt. Die Mini-Karte rechts zeigt das Fenster über dem
  ganzen Song; Klick auf eine Sektion öffnet sie im Arrangement.
- **Zeichen:** vergangene Sektionen leicht getönt, die laufende mit Tinten-Oberkante und
  NOW-Marke, die armierte nächste amber gepunktet mit UP NEXT – dieselbe Form wie jede wartende
  Aktion. Eine Sektion, die bis Release loopt, steht einmal da; während sie loopt, springt die
  Marke in ihr zurück und die Beschriftung zählt den Durchgang („pass 2“). Die Beschriftung der
  laufenden Sektion steht auf der Seite der Marke, die mehr Platz hat, damit die Marke nicht durch
  den Namen läuft.

## 4 · Arrangement (1a)

![](arrangement.jpg)

Struktur aus 1a, jetzt mit acht Sektionen, deren Breite den Takten folgt. Die Sektionsköpfe sehen
genau aus wie die Segmente der Zeitleiste (vergangen getönt, NOW mit Tinten-Oberkante, UP NEXT
amber gepunktet). Zellen: Icon + Zustandswort + dünne Linie (einfach = Play, rot = Record,
doppelt = Overdub, dreifach = Stack, gepunktet = Monitor, grauer Strich = Stop). Release ist eine
gepunktete Linie am Ende von Chorus 2 mit „until Release · Space — armed“; rechts der Inspektor
für Bridge.

## 5 · Blatt (Text und Akkorde) beim Spielen

![](lyrics.jpg)

Wie heute das Blatt rechts neben der Bühne (Taste `L`, A−/A+, schließen), im neuen Stil: oben die
Zeitleiste, links Position und die sechs Karten kompakt, rechts das Blatt (580 px). Fest oben
**NOW** („REC voice · 4 bars“, rot) und **NEXT** („after Release · Bridge …“); darunter
Sektions-Überschriften mit demselben Buchstaben wie in der Zeitleiste (E Chorus 2, F Bridge
amber gepunktet), Regieanweisungen als Kästen, Akkorde über dem Text (der klingende
unterstrichen), vergangene Zeilen blass, die aktuelle Zeile groß (37 px) mit Fortschrittslinie,
die nächste gut lesbar (27 px). Der Text ist frei erfunden (Platzhalter), aus keinem echten Lied
und keiner Partitur-Datei.

Night:

![](lyrics-night.jpg)

## Machbarkeit (kurz)

- **Schrift:** Familjen Grotesk und IBM Plex Mono als WOFF2 lokal mitliefern (OFL erlaubt das),
  `--font-ui`/`--font-display` in `tokens.css` tauschen. Vorher prüfen, ob Familjen
  Tabellenziffern (`tnum`) mitbringt; sonst für laufende Zahlen (Takt, Countdown) feste Breiten
  oder Plex Mono verwenden, damit nichts springt.
- **Zeitleiste:** eine neue Komponente aus Daten, die es schon gibt (kompilierte Sektionen mit
  Takten, laufende Sektion, Durchgang, armierter Wechsel). Gezeichnet einmal pro Partitur; pro
  Frame ändern sich nur zwei CSS-Variablen (Fensteranfang, Markenposition) – wie heute beim Blatt
  billig für 60 fps. Zoom per Tasten `+`/`−` und als MIDI-Adresse.
- **Live:** die Kacheln bekommen die Folio-Grammatik (Kicker, Schlagzeile, Linie, zwei
  Knopfreihen) – überwiegend CSS. Der Rand ersetzt Position/Release-Panel.
- **Risiko:** die Zeitleiste kostet ~90 px Höhe; bei 1024×768 eher als eine Zeile ohne
  Unterzeile. Bei sehr langen Songs (> 200 Takte) braucht 100 % Sektions-Kürzel statt Namen
  (macht die Leiste schon automatisch: unter ~56 px nur der Buchstabe).
- Kontrastwerte sind geschätzt, nicht gemessen.

## Dateien

`v3.css` (Tokens, Schrift, Zeitleiste) · `timeline.js` (Zeitleiste) · `type-specimen.html` ·
`timeline-zoom.html` · `live.html` / `live-night.html` (+ `live.css`) · `arrangement.html`,
`lyrics.html`, `lyrics-night.html` (+ `pages.css`, `pages-icons.js`) – jeweils mit PNG und JPEG.
Neu rendern: `sh design/concepts/render.sh <datei.html> 1440 900`.
