# 1a · Now & Next – die Live-Ansicht ist das Arrangement, herangezoomt

![Live, Papier](live.jpg)

## Idee

Live und Arrangement sprechen dieselbe Grammatik: **Spuren sind Zeilen, Zeit sind Spalten.** Das
Arrangement zeigt alle Sektionen als Spalten; die Live-Ansicht zeigt davon genau zwei – die
breite **NOW**-Spalte und die schmalere **NEXT**-Spalte – so groß, dass man sie aus 1–2 m liest.
Wer von Arrangement auf Live schaltet, zoomt also in die aktuelle Spalte hinein; das Arrangement
markiert diese beiden Spalten mit einer Klammer „Live shows these two columns, enlarged“.

Jede Spurzeile liest sich von links nach rechts wie ein Satz: *wer* (Name, Eingang, Pegel) –
*was jetzt* (großes Zustandswort plus eine Loop-Linie mit vier Taktstrichen, gefüllt bis zum
Abspielstrich) – *was als Nächstes* (z. B. „Stop in 3 beats“ im gepunkteten Bernstein-Kasten mit
Countdown-Balken, oder „Overdub next“) – *was ich tun kann* (Record, Overdub, Play, geteilter
Stop groß; Monitor, Undo, Mute kleiner darunter). Oben ein ruhiges Band mit der riesigen
Takt·Schlag-Zahl „3 · 2“, vier Taktsegmenten und vier Schlagpunkten, Tempo und Transport.

## Was sich gegenüber Manuscript ändert

- **Keine Notationssymbole mehr:** keine Wiederholungszeichen (auch nicht in der Wortmarke),
  keine Fermate, kein „♩ = 96“ (jetzt „96 BPM“), keine Notenlinien, Pausen oder Notenköpfe,
  keine Handschrift. Die Wortmarke ist schlicht „Henrys Looper“ in Fraunces.
- **Loop-Linie statt Notensystem:** eine einzige Linie mit Taktstrichen. Aufnahme: rot gefüllt,
  Rest gestrichelt („noch nicht geschrieben“). Overdub: Doppellinie (Ebenen), die neue Ebene
  ocker. Wartender Stop: gepunkteter Bernstein-Abschnitt bis zum Taktstrich mit Stop-Marke.
  Gemutet: grau. MIDI: kurze Striche pro Note über der Linie (Daten, keine Notenschrift).
- **Live neu gedacht** statt nur entschlackt: Die NEXT-Spalte ist neu – wartende Aktionen haben
  einen festen Platz in jeder Zeile, statt als Notiz im Wellenbild zu schweben.
- **Arrangement:** dieselben Zellen wie Live (Icon + Zustandswort + Loop-Linie), aktuelle Spalte
  mit Abspielstrich, nächste Spalte schraffiert, „until Release“ als kleine Marke im Spaltenkopf
  und gepunktete Linie am Sektionsende; Inspektor rechts unverändert ruhig. Die Notiz im
  Inspektor ist kursiv gesetzt, nicht handgeschrieben.

## Erkennungszeichen

1. **NOW | NEXT** – zwei benannte Spalten, auf jeder Seite gleich: im Arrangement als Spalten
   der Partitur, in Live riesig.
2. **Die Loop-Linie** – dünne Tintenlinie, vier Taktstriche, Füllung bis zum Strich.
3. **Papier, Tinte, ein Rot.** Rot ist allein der Aufnahme vorbehalten; alles andere ist
   zurückhaltend.

## System

Schrift (alle SIL Open Font License 1.1): **Fraunces** (Namen, Zustandswörter, große Zahlen;
Achse `WONK` auf 0, Versalziffern), **IBM Plex Sans** (Bedienung), **IBM Plex Mono** (Daten,
Tastenkürzel).

```css
/* Papier (Standard) */
--paper:#F3EEE4; --paper-2:#ECE6DA; --paper-3:#E3DCCD; --card:#F8F4EC;
--ink:#1D1B18; --ink-2:#4A453D; --ink-3:#6E665A; --ink-4:#A39B8D;
--rule:rgba(29,27,24,.13); --rule-2:rgba(29,27,24,.26);
--rec:#C4362C;  --rec-text:#B3291F;   /* Record  · gefüllter Kreis · Fläche + rote Linie   */
--dub:#B8661A;  --dub-text:#9A520F;   /* Overdub · Ring mit Punkt  · Doppellinie            */
--play:#2B4C7E;                       /* Play    · Dreieck         · blaue Linie            */
--pend:#C99200; --pend-text:#835F00;  /* wartet  · Sanduhr         · gepunktet + Countdown  */
--hear:#1F7A72;                       /* Monitor · Mikrofon        · gepunktete Linie       */
--mute:#8C8478;                       /* Muted   · Lautsprecher ×  · Wort durchgestrichen   */

/* Night (Bühne) */
--paper:#16140F; --paper-2:#1D1A14; --paper-3:#28241C; --card:#1B1812;
--ink:#EDE6D6; --ink-2:#C3BAA8; --ink-3:#978E7E; --ink-4:#635C50;
--rec:#EE5646; --dub:#E8954A; --play:#8FB0E6; --pend:#F2C14E; --hear:#5CC8BC; --mute:#7D7568;
```

Formen: Radien 6–8 px, Haarlinien statt Kästen, Spalten durch Linien und eine leicht dunklere
NOW-Fläche getrennt. Hauptknöpfe 56 px hoch, Nebenknöpfe 30 px. Icons: gefüllte Grundformen
(Kreis, Ring, Dreieck, Quadrat, Sanduhr) wie heute in `icons.css`.

Bewegung: Der Abspielstrich gleitet kontinuierlich; die Schlagpunkte springen auf den Schlag (kein
Blinken, nur Füllwechsel). Aufnahme: die rote Füllung wächst mit dem Strich, die gestrichelte
Restlinie wird dabei „überschrieben“. Wartender Stop: die Countdown-Balken leeren sich Schlag für
Schlag; beim Auslösen fällt der Kasten in die NOW-Spalte (Zustandswort wechselt, 180 ms
Überblendung). Loop-Umlauf: die Füllung setzt am Linienanfang neu an, der erste Taktstrich zuckt
kurz (120 ms). Reduced motion: Strich springt pro Schlag statt zu gleiten.

![Night](live-night.jpg)

![Arrangement](arrangement.jpg)

## Machbarkeit

- **Bauen:** Die heutige `TrackTile` wird zu einer `TrackRow` (CSS Grid mit vier Spalten); die
  Inhalte bleiben dieselben (`stateLine`, `soll`, `StopSplit`, Pegel). Die NEXT-Zelle ist die
  heutige „next“-Zeile der Kachel, nur größer. Die Loop-Linie ist ein `div` mit einer
  CSS-Variablen `--p` (Fortschritt) – kein Canvas. Im Arrangement ersetzt dieselbe Zelle die
  heutigen Clips. Tokens: neue Werte in `tokens.css`, Light/Night per Klasse am `body`.
- **60 fps:** Nur `--p` pro Spur ändert sich laufend; per `requestAnimationFrame` aus der Uhr
  berechnet und als `transform: scaleX()` gesetzt, berührt das kein Layout. Pegel bleiben wie
  heute selbstzeichnend.
- **Platz:** Sechs Zeilen à ~106 px passen auf 1440×900. Bei acht Spuren oder 1024×768 braucht es
  eine kompakte Stufe (Zustandswort 24 px, Nebenknöpfe nur Icons) – die Zeilen-Grammatik trägt
  das besser als Kacheln, weil sie nur in der Höhe schrumpft.
- **Barrierefreiheit:** Tinte auf Papier ≈ 15:1; `--ink-3` ≈ 5:1; Rot-Text auf Papier ≈ 5,5:1;
  Weiß auf Rot (aktiver Record-Knopf) ≈ 5:1. Im Night-Modus Creme auf Fast-Schwarz ≈ 14:1.
  (Werte geschätzt, nicht gemessen.) Zustände sind nie nur Farbe: jedes hat Icon + Wort + eine
  eigene Linienform (gefüllt / Doppellinie / gepunktet / grau durchgestrichen), damit sind Record
  und Overdub auch bei Rot-Grün-Schwäche unterscheidbar.
- **Risiken:** Fraunces mit hohem Kontrast in kleinen Größen auf dunkler Bühne – im Night-Modus
  ggf. `opsz` niedriger und Gewicht 650. Die NEXT-Spalte ist oft leer („—“); das ist gewollt
  ruhig, kostet aber ~230 px Breite. Papier als Standard blendet auf dunkler Bühne – dort Night
  als Standard empfehlen (Einstellung in Setup › Application).

## Dateien

- `live.html` / `live.png` / `live.jpg` – Live, Papier, 1440×900
- `live-night.html` / `.png` / `.jpg` – Live, Night (Bühne), 1440×900
- `arrangement.html` / `.png` / `.jpg` – Arrangement, 1440×900
