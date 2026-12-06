# Konzept 1 — Manuscript

![Live-Ansicht](live.jpg)

## Idee

Henrys Looper ist ein Looper, den man **durch eine Partitur** spielt: Man schreibt vorher auf,
was in welcher Sektion passiert, und steppt live hindurch. *Manuscript* nimmt das wörtlich. Die
App sieht aus wie ein lebendiges, von Hand annotiertes Notenblatt: warmes Papier, schwarzer
Notenstich, ein Rotstift. Jede Spur ist ein **Notensystem**, die Zeit läuft von links nach
rechts, und jeder Loop steht zwischen **Wiederholungszeichen** — ein Loop *ist* eine
Wiederholung. Was gerade aufgenommen wird, schreibt der Rotstift ins System; Overdubs kommen als
weitere Notenlinien dazu; was auf den Taktstrich wartet, steht als Bleistiftnotiz mit Fermate am
Taktstrich. Dadurch fühlt sich die App weniger wie ein Gerät an und mehr wie das eigene
Notenheft auf dem Pult — ruhig, lesbar, musikalisch. Man erkennt sie an einem einzigen Zeichen:
`‖: :‖`.

## Signatur

1. **Das Wiederholungszeichen** (dicker Strich, dünner Strich, zwei Punkte) rahmt jeden Loop —
   in der Live-Ansicht, im Arrangement um Sektionen, die bis *Release* loopen, im Logo
   (`‖: Henrys Looper :‖`) und im App-Icon.
2. **Ebenen als Notenlinien:** ein System hat so viele Linien wie der Loop Ebenen hat. Drei
   Ebenen = drei Tintenspuren übereinander.
3. **Der Rotstift:** Aufnahme ist Tinte, die bis zum Spielkopf geschrieben ist, dahinter nur eine
   punktierte Linie; die Bleistiftspitze sitzt am Spielkopf.
4. **Handschriftliche Annotationen** (nur für Wartendes): „Stop here · in 3 beats“, Fermate über
   dem Taktstrich, ein Pfeil vom Spielkopf dorthin.
5. **Die große Takt·Schlag-Ziffer** in Mediävalziffern (Fraunces, `onum`) und Schläge als
   Viertelnoten, der aktuelle rot eingekreist. Das Tempo steht als Metronomangabe `♩ = 96`.

## System

### Farben

Papier ist Standard, *Night ink* die dunkle Variante (umschaltbar; folgt optional dem
System-Erscheinungsbild).

| Token | Paper (Standard) | Night ink | Bedeutung |
|---|---|---|---|
| `--paper` | `#F2ECDF` | `#15130F` | Seitengrund |
| `--paper-2` | `#EBE3D2` | `#1D1A15` | Seitenleisten, Inspektor |
| `--paper-hi` | `#F8F4EA` | `#211D17` | Stempel-Knöpfe |
| `--ink` | `#1C1A17` | `#EDE6D6` (Kreide) | Stich, Text, Taktstriche |
| `--ink-2` | `#4A443B` | `#C9C0AE` | sekundärer Text |
| `--ink-3` | `#6F6658` | `#9C9384` | Beschriftungen, Einheiten |
| `--ink-4` | `#A39886` | `#6B6356` | deaktiviert |
| `--rule` / `--rule-2` | Tinte 16 % / 32 % | Kreide 14 % / 30 % | Linien |
| `--rec` | `#C8322B` Rotstift | `#FF6A5C` | Record |
| `--dub` | `#A8560C` Kupfer | `#F0A04B` | Overdub, Stack |
| `--play` | `#2B5C8F` blaue Tinte | `#8DB8F0` | Play |
| `--pend` | `#8A6206` Ocker | `#E9C25A` | wartet auf Taktstrich/Release |
| `--hear` | `#1F6F69` | `#6FD0C6` | Monitor |
| `--stop` | `#8A8174` | `#9C9384` | Stop, Muted |
| `--fx` | `#5B4A8A` | — | Effekt-Buchstaben |

Warum Papier als Standard? Henry spielt meist zu Hause und nimmt für Social Media auf — in
hellen Räumen, oft mit Tageslicht; eine helle Seite spiegelt weniger als ein Schwarzbild mit
Neon und sieht im Video ruhig aus. Für dunkle Bühnen gibt es *Night ink* mit identischer
Struktur (nur Tokens tauschen); das Handy-Mockup zeigt sie.

### Schrift (alle frei, im App-Bundle auslieferbar)

| Rolle | Schrift | Lizenz |
|---|---|---|
| Namen, Zustandswörter (kursiv), Takt·Schlag-Ziffer, Probenziffern | **Fraunces** (variabel, opsz 9–144, kursiv) | SIL OFL 1.1 |
| Kleine Daten, Beschriftungen in Versalien | **IBM Plex Sans** | SIL OFL 1.1 |
| Zahlen-Daten (kHz, Tasten, Taktzahl im Lineal) | **IBM Plex Mono** | SIL OFL 1.1 |
| Nur Bleistift-Annotationen (Wartendes, Notizen) | **Caveat** | SIL OFL 1.1 |

Regeln: Zustände stehen immer als *kursives Fraunces-Wort* in Zustandsfarbe mit Icon
(„*Record*“, „*Overdub · layer 3*“). Caveat nie für Bedienelemente, nur für Dinge, die
*noch passieren werden*. Versalien-Beschriftungen mit 0,1–0,14 em Sperrung.

### Form und Abstand

- Keine Rundungen über 2 px: alles ist gestochen. Knöpfe sind **Stempel**: 1,5 px Tintenrand,
  Papierfüllung, 1,5 px versetzter „Druck“-Schatten; aktiv = vollflächig in Zustandsfarbe.
- Trennung durch Haarlinien (`--rule`), nie durch Kästen; Seiten-Gefühl statt Panels.
- Ein System = eine Zeile mit drei Spalten: Kopf (Name, Eingang, Effekte, Zustand) ·
  Notensystem · Bedienung. 4er-Raster, Live-Zeilenhöhe ~104 px, Knöpfe 50 px hoch.
- Ausgewählte Spur: eine eckige Akkolade links am Rand (wie die Klammer eines Systems).

### Ikonografie

Zwei Familien: (1) die vorhandenen Zustands-Icons (Kreis, Ring mit Punkt, Dreieck, Quadrat,
Mikrofon, Sanduhr) als gefüllte, gestochene Formen; (2) Notationszeichen als Bedeutungsträger:
Wiederholungszeichen (Loop), Fermate (wartet/Release), Pause (Stop im Arrangement), Viertelnoten
(Schläge), Kreuz-Notenköpfe (Schlagzeug-MIDI), Metronomangabe (Tempo), Probenziffern im Kasten
(Sektionen).

### Bewegung

- **Schlag:** Die Viertelnote des aktuellen Schlags füllt sich mit Tinte (80 ms ease-out), der
  rote Kringel springt weiter; auf Schlag 1 zieht sich zusätzlich der Taktstrich im Lineal
  einmal kurz dicker. Kein Pulsieren ganzer Flächen.
- **Aufnahme:** Die Tinte wächst mit dem Spielkopf; die Bleistiftspitze zittert minimal
  (±0,5 px, 12 Hz), damit „schreibt gerade“ auch ohne Farbe lesbar ist.
- **Overdub:** Eine neue Notenlinie gleitet ins System (180 ms), dann wird sie beschrieben.
- **Wartende Aktion:** Die Notiz wird beim Armieren „geschrieben“ (SVG-Strich-Animation, 250 ms);
  der Countdown zählt in Caveat herunter; die schraffierte Fläche zwischen Spielkopf und
  Zieltaktstrich schrumpft mit jedem Schlag. Beim Eintreffen wird die Notiz durchgestrichen und
  blendet aus.
- **Loop-Umbruch:** Am rechten Wiederholungszeichen blinken die beiden Punkte einmal auf, der
  Spielkopf springt nach links; vorher ein 60 ms-Nachleuchten des Strichs (kein Wischen).
- `prefers-reduced-motion`: keine Zitter- und Schreibanimationen, nur Zustandswechsel.

## Zweiter Bildschirm: Arrangement als Partiturseite

![Arrangement](arrangement.jpg)

Die Partitur ist eine Seite: Titel, Metronomangabe, Probenziffern **A–F** mit Taktzahl, je Spur
ein System, Zustände als Vortragsbezeichnungen (*Record*, *Overdub*, *Stack*, *Play*, *Monitor*;
*Stop* als Ganztaktpause). Eine Sektion, die bis *Release* loopt, steht zwischen
Wiederholungszeichen mit Fermate; „NOW“ und „UP NEXT“ als Etiketten unter den Probenziffern,
die kommende Sektion schraffiert, vergangene ausgeblichen. Der Inspektor rechts ist ein
Notizrand.

## Handy / Thumbnail (Night ink)

![Handy](thumb.jpg)

## Machbarkeit

**Aufwand.** Mittel bis groß. Tokens, Schriften, Stempel-Knöpfe und der Titelblock sind reines
CSS (ein Tag). Das Neue ist das **Notensystem pro Spur**: eine eigene Komponente
(`StaffLane`), die heute nicht existiert — die Kachel-Anordnung (`.tiles`, fünf Spalten) wird zu
Zeilen. Ebenen, Wiederholungszeichen, Taktstriche und Annotationen sind statisches SVG, das nur
bei Strukturänderung neu rendert (passt zum vorhandenen `memo`-Muster in `TrackTile`).
Wellenformen brauchen Spitzenwerte pro Ebene vom Engine-Status (heute nicht vorhanden; ersatzweise
eine stilisierte Tintenlinie ohne echte Daten — sieht gleich gut aus). Das Arrangement-Raster
(`Grid.tsx`) behält seine Logik, bekommt aber eine neue Darstellung der Zellen
(Vortragsbezeichnung statt Clip-Kasten).

**60 fps.** Bewegt sind nur: ein Spielkopf (eine `transform: translateX` für alle Systeme
gemeinsam, GPU), das Wachsen der Aufnahme-Tinte (`clip-path`/Maske auf dem vorgezeichneten
Pfad, kein Neu-Zeichnen) und die Pegel (bestehende `HMeter`, nur umgestylt). Wellenformen als
Canvas-Bitmap pro Ebene zwischenspeichern. Unkritisch.

**Barrierefreiheit.** Kontraste (Paper): Tinte 15:1, `--ink-3` ≈ 5:1, Rotstift ≈ 4,9:1, blaue
Tinte ≈ 6:1, Ocker ≈ 4,5:1, Kupfer ≈ 4,4:1 (nur fett/kursiv ≥ 15 px verwenden). Night ink:
Kreide ≈ 15:1, alle Zustandsfarben ≥ 7:1. Farbenblindheit: Record (Rot) und Overdub (Kupfer)
sind für Deuteranopie ähnlich — getrennt durch Icon (Kreis vs. Ring), Wort und Form (neue Linie
vs. weitere Linie im System); Play ist Blau (sicher gegen Rot/Orange); Wartendes trägt immer
Sanduhr, gestrichelten Rand, Schraffur, Fermate und Handschrift. Farbe trägt nie allein.

**Risiken.**
- Helles Thema auf dunkler Bühne blendet → *Night ink* muss gleichwertig gepflegt werden.
- Notationsmetaphern sind für Nicht-Notenleser erklärungsbedürftig (Fermate, Pause) — deshalb
  stehen überall zusätzlich die echten Wörter.
- Handschrift (Caveat) kann verspielt wirken, wenn sie sich ausbreitet: strikt auf Wartendes
  beschränken.
- Aus 2–3 m Entfernung sind die kursiven Zustandswörter (19 px) kleiner als heute (25 px
  Versalien); Live-Zeilen brauchen bei wenigen Spuren mehr Höhe — die Systeme skalieren mit.
- Bei 8 Spuren werden die Zeilen ~78 px hoch; dann Knöpfe einzeilig ohne Beschriftung.

## Dateien

- `live.html` → `live.png`, `live.jpg` — Live-Ansicht, 1440 × 900
- `arrangement.html` → `arrangement.png`, `arrangement.jpg` — Arrangement als Partiturseite, 1440 × 900
- `thumb.html` → `thumb.png`, `thumb.jpg` — Handy 390 × 844, *Night ink*
- Rendern: `sh design/concepts/render.sh design/concepts/1-manuscript/live.html 1440 900`
