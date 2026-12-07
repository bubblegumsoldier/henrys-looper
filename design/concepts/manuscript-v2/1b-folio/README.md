# 1b · Folio – jede Spur eine Seite

![Live](live.jpg)

## Idee

Folio behandelt die Live-Ansicht wie eine Doppelseite eines gut gesetzten Magazins: sechs
gleichwertige „Seiten“ (Karten) auf Papier, breite Ränder, Haarlinien – und die Typografie trägt
die Bedeutung. Jede Karte beginnt mit einer **Schlagzeile, die den Zustand nennt** („Playing“,
„Recording“, „Overdub“, „Stopping 3 beats“, ~~„Muted“~~), darüber als Dachzeile Spurname und
Eingang, darunter eine einzige dünne Loop-Linie mit vier Takten. Die Position steht nicht in einem
Panel, sondern als **laufender Kolumnentitel im linken Rand**: „Bar 3 / Beat 2“ riesig, darunter
die Transportdaten wie ein Impressum. Ergebnis: ruhig, aus 1–2 m lesbar, jede Spur gleich wichtig.

## Was sich gegenüber Manuscript ändert

- **Keine Notationssymbole mehr:** keine Wiederholungszeichen (auch nicht in der Wortmarke),
  keine Fermate, kein „♩ = 96“ (jetzt „96 BPM“), keine Notenlinien, Pausen oder Notenköpfe,
  keine Handschrift.
- **Live neu gedacht statt entschlackt:** statt sechs schmaler Notensystem-Zeilen mit
  Knopfleiste rechts sind es sechs große Karten (3 × 2) mit dem Zustand als Schlagzeile (48 px).
  Die Hauptknöpfe Record/Overdub/Play/Stop sind 60 px hoch, Monitor/Undo/Mute leiser darunter.
- **Ein Akzent:** Rot gehört der Aufnahme. Play ist zurückhaltendes Tintenblau (aktiv nur als
  Rahmen, nicht als Fläche), Wartendes ist Ocker mit gestricheltem Rahmen.
- **Gleiche Grammatik in Live und Arrangement:** Dachzeile (Versalien, Sans) → Überschrift
  (Fraunces) → Linie im Zustandsstil. Eine Arrangement-Zelle ist eine verkleinerte Live-Karte:
  Zustandswort + Icon + dieselbe Linie (rot durchgezogen = Record, doppelt orange = Overdub,
  dreifach = Stack, blau = Play, gepunktet türkis = Monitor, Haarlinie = Stop).

## Erkennungszeichen

1. **Zustand als Schlagzeile** – große Fraunces-Wörter in Zustandsfarbe, die man aus dem
   Augenwinkel liest; Muted ist durchgestrichen, Overdub doppelt unterstrichen.
2. **Die Loop-Linie** – vier Takt-Striche, Abspielstelle bei 9/16, auf allen sechs Karten an
   *derselben* Stelle: die Karten bilden zusammen eine unsichtbare senkrechte Achse „jetzt“.
   Aufnahme = rote Linie bis zum Strich, Rest gestrichelt; Overdub = Doppellinie; wartender Stopp
   = gepunktetes Ocker-Feld bis zum Taktstrich mit Stoppmarke.
3. **Kolumnentitel im Rand** – „Bar 3 · Beat 2“ in 132 px, vier Schlag-Balken darunter.
4. **Die Karte trägt den Zustand mit:** rote Kopflinie und roter Hauch bei Aufnahme, doppelte
   orange Kopflinie bei Overdub, gestrichelter Ocker-Rahmen bei wartender Aktion, verblasste Linie
   bei Muted, schwarzer Rahmen + „Selected“ bei der gewählten Spur.

## Tokens

```css
:root {                     /* Papier (Standard für Proben, Video, helle Räume) */
  --paper: #f3eee4; --card: #f8f4ec; --ink: #1d1b18; --ink-2: #4a443b; --ink-3: #6d6457;
  --rule: rgba(29,27,24,.14); --rule-2: rgba(29,27,24,.30);
  --rec: #c4362c; --dub: #a8560c; --play: #2b5c8f; --pend: #94680a; --pend-line: #c99a1c;
  --hear: #1f6f69; --stop: #8a8174;
}
.night {                    /* Bühne */
  --paper: #16140f; --card: #1c1913; --ink: #ede6d6; --ink-2: #cbc2b0; --ink-3: #a19786;
  --rule: rgba(237,230,214,.13); --rule-2: rgba(237,230,214,.30);
  --rec: #ff6a5c; --dub: #f0a04b; --play: #8db8f0; --pend: #e9c25a; --pend-line: #e9c25a;
  --hear: #6fd0c6; --stop: #a19786;
}
```

Schrift (alle SIL Open Font License 1.1): **Fraunces** (Schlagzeilen, Spurnamen im Arrangement,
große Zahlen), **IBM Plex Sans** (Bedienung, Dachzeilen), **IBM Plex Mono** (Daten: „Bar 3 / 4 ·
mono“). Raster 4 px, Karten-Radius 4 px, Knöpfe 6 px, Haarlinien 1 px.

Bewegung: Die Loop-Linie wächst kontinuierlich (eine CSS-Variable `--pos` für alle Karten); der
Schlag-Balken im Rand springt pro Schlag ohne Blitz. Aufnahme: die rote Kopflinie atmet langsam
(Deckkraft 100 → 70 %, eine Periode pro Takt). Wartende Aktion: die Ocker-Ziffer zählt pro Schlag
herunter, der gestrichelte Rahmen läuft langsam (marching ants, bei reduzierter Bewegung statisch).
Loop-Umbruch: die Linie leert sich nach links in einem 120-ms-Wisch.

| Arrangement | Live · Night |
|---|---|
| ![](arrangement.jpg) | ![](live-night.jpg) |

## Machbarkeit

- **Bauen:** großteils Tokens und CSS. Die heutige `TrackTile` bleibt strukturell (Kopf, Zustand,
  „next“, Pegel, Knöpfe) – neu sind die Anordnung, die `LoopLine`-Komponente (ein `div` mit
  Takt-Strichen und einer Breite aus `--pos`) und der Rand-Kolumnentitel statt `PositionPanel`.
  Kein Canvas nötig; die Pegel bleiben die vorhandenen `HMeter`.
- **60 fps:** eine einzige CSS-Variable am `.live`-Element treibt alle sechs Linien (transform:
  scaleX statt width), keine React-Renderings pro Frame. Rahmen-Animationen nur bei wartenden
  Spuren.
- **Kontrast (geschätzt):** Tinte auf Papier ~15:1; Rot #c4362c auf Papier ~5:1, Tintenblau ~6:1,
  Ocker #94680a ~4.6:1 (für 48-px-Schlagzeilen reichlich). Night: Creme auf Fast-Schwarz ~14:1,
  Zustandsfarben 7–10:1. Weiße Schrift auf rotem Record-Knopf ~5:1.
- **Farbenblindheit:** jeder Zustand hat Wort + Icon + Linienform (durchgezogen, doppelt,
  gepunktet, Feld) + Kartenrahmen; Rot/Orange sind zusätzlich durch Einfach- vs. Doppellinie
  getrennt.
- **Risiken:** Bei 7–8 Spuren werden die Karten klein (Vorschlag: 4 × 2 mit Schlagzeile 36 px).
  Bei 1024 × 768 muss der Rand schmaler werden (Kolumnentitel oben quer). Papier ist auf dunkler
  Bühne zu hell – dort Night als Standard. Fraunces hat eigenwillige Ziffern (flache 3); wem das zu
  verspielt ist, nimmt für die großen Zahlen Plex Sans.

## Dateien

- `live.html` / `live.png` / `live.jpg` – Live, Papier, 1440 × 900
- `live-night.html` / `.png` / `.jpg` – Live, Bühne (Night)
- `arrangement.html` / `.png` / `.jpg` – Arrangement als Tabelle, 1440 × 900
- `folio.css` – gemeinsame Tokens und Bausteine
