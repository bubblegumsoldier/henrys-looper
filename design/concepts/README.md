# Drei Redesign-Konzepte für Henrys Looper

Ziel: eine Oberfläche, bei der man auf einen Blick sagt „das ist Henrys Looper“ – nicht drei
Farbpaletten desselben Layouts, sondern drei eigenständige Identitäten. Jede leitet ihr
Erkennungszeichen aus dem ab, was ein Looper *ist*, und jede zeigt Loops und Zeit auf eine eigene
Weise.

Alle drei Mockups zeigen **denselben Moment**, damit man sie vergleichen kann: freies Loopen,
96 BPM, 4/4, Loop 4 Takte, Uhr läuft bei Takt 3 · Schlag 2, Click an. Sechs Spuren:
Guitar spielt, Voice nimmt auf, Choir overdubbt Ebene 3, Bass spielt mit wartendem
„Stop in 3 beats“, Perc ist gemutet, Drums ist eine Instrument-Spur mit MIDI-Loop (Monitor an,
ausgewählt). Jede Spur hat die echten Bedienelemente: Record, Overdub, Play, den geteilten Stop
(„at bar end“ / „cancel“ plus kleines rotes „Stop now“), Monitor, Undo, Mute, Clear track, More.

Jeder Ordner enthält die HTML-Mockups (eigenständig, Fonts von Google Fonts), PNGs und kleine
JPEGs (alle < 1 MB) und ein README mit System (Tokens, Schrift mit Lizenz, Formen, Icons,
Bewegung) und Machbarkeit. Neu rendern: `sh design/concepts/render.sh <datei.html> <breite> <höhe>`.

## Heute (zum Vergleich)

![Aktuelle Live-Ansicht](0-current/live-current.jpg)

Screenshot der echten App vom 15.11.2026 (`design/screenshots/app/live-6-tracks-1440x900.png`) –
noch ohne geteilten Stop, Undo und Mute auf der Kachel, sonst der heutige Stil: dunkle Kacheln,
Zustandsfarben, große Zustandswörter. Sauber und gut lesbar, aber ohne eigenes Gesicht – so sieht
„dunkle DAW“ allgemein aus.

## 1 · Manuscript – der Looper als lebende Partitur

![Manuscript Live](1-manuscript/live.jpg)

Henrys Looper ist ein Looper, den man *durch eine Partitur* spielt – also sieht er aus wie ein
handannotiertes Notenmanuskript: warmes Papier, gestochene schwarze Linien, ein roter Stift.
Jede Spur ist ein Notensystem, die Zeit läuft von links nach rechts; Aufnahme ist rote Tinte, die
bis zum Abspielstrich geschrieben wird, jede Overdub-Ebene eine weitere Notenlinie, eine wartende
Aktion eine handschriftliche Notiz mit Fermate am Taktstrich.

**Erkennungszeichen:** jeder Loop steht zwischen **Wiederholungszeichen** (‖: :‖) – dasselbe
Zeichen rahmt die Wortmarke und die Sektionen, die bis Release loopen. Dazu die riesige
Takt·Schlag-Zahl in Mediävalziffern und „♩ = 96“.
Hell (Papier) ist Standard, „Night ink“ die dunkle Variante für die Bühne.
Zweiter Bildschirm: das Arrangement als echte Partiturseite mit Studienbuchstaben A–F.
→ [1-manuscript/README.md](1-manuscript/README.md)

| Arrangement | Telefon (Night ink) |
|---|---|
| ![](1-manuscript/arrangement.jpg) | ![](1-manuscript/thumb.jpg) |

## 2 · Downbeat – der Loop als Quadrat aus Schlägen

![Downbeat Live](2-downbeat/live.jpg)

Ein Looper ist quantisierte Zeit, und ein 4-Takt-Loop in 4/4 ist buchstäblich ein **4×4-Quadrat**
aus Schlägen (Zeilen = Takte, Spalten = Schläge). Jede Spur zeigt ihren Loop als dieses Quadrat:
Aufnahme füllt es Zelle für Zelle rot, Overdub legt orange Streifen darüber, ein wartender Stop
schraffiert die Zellen bis zum Taktstrich gelb mit Countdown, gemutet ist das Quadrat
durchgestrichen. Die aktuelle Schlag-Spalte leuchtet auf allen Spuren gleichzeitig – der ganze
Bildschirm atmet im Takt. Plakativ, nur dunkel (bewusst), harte Ecken, riesige schmale „3.2“.

**Erkennungszeichen:** das Loop-Quadrat; das App-Zeichen ist ein 4×4-Raster mit einer hellen
Zelle. Zweiter Bildschirm: der Mixer, Fader und Pegel aus denselben Zellen.
→ [2-downbeat/README.md](2-downbeat/README.md)

| Mixer | Kachel 600×600 |
|---|---|
| ![](2-downbeat/mixer.jpg) | ![](2-downbeat/thumb.jpg) |

## 3 · Splice – Tonband, das am Kopf vorbeiläuft

![Splice Live](3-splice/live.jpg)

Ein Loop ist ein Stück Band, zum Ring geklebt, das an einem festen Kopf vorbeiläuft. Eine
**feste senkrechte „NOW“-Linie** geht durch alle Spuren; jedes Band läuft von rechts nach links
hindurch – links das gerade Gespielte, rechts das Kommende. Weil die Zukunft sichtbar ist, wird
eine wartende Aktion zu etwas, das man kommen sieht: der Bass-Stop ist eine bernsteinfarbene Fahne
auf dem nächsten Taktstrich, drei Schläge vor dem Kopf. Loop-Grenzen sind **Klebestellen**
(schräger Schnitt unter durchsichtigem Klebeband), Spurnamen stehen auf **Prägeband**.
Warm-analog, „Studio“ (dunkel) als Standard, „Daylight“ (creme) als zweiter Modus.

**Erkennungszeichen:** Kopf-Linie + Klebestellen + Prägeband. Zweiter Bildschirm: Setup als
Steckfeld („Tracks and inputs“ mit Kabeln von In 1/In 2/MIDI zu den Spuren), in Daylight.
→ [3-splice/README.md](3-splice/README.md)

| Setup (Daylight) | Kachel 600×600 |
|---|---|
| ![](3-splice/setup.jpg) | ![](3-splice/thumb.jpg) |

## Vergleich

| | Manuscript | Downbeat | Splice |
|---|---|---|---|
| Zeit/Loop als … | Notensystem zwischen Wiederholungszeichen, wandernder Strich | 4×4-Raster aus Schlägen, springt pro Schlag | Band, das an festem Kopf vorbeifließt |
| Material, Stimmung | Papier, Tinte, Bleistift – ruhig, persönlich | Plakat, Schwarz/Weiß, Signalfarben – rhythmisch, hart | Tonband, Prägeband, Messing – warm, körperlich |
| Schrift | Fraunces, IBM Plex Sans/Mono, Caveat | Big Shoulders Display, Barlow Condensed, JetBrains Mono | Bricolage Grotesque, Martian Mono |
| Modi | hell (Standard) + Night ink | nur dunkel | Studio (dunkel) + Daylight |
| Wartende Aktion | Bleistiftnotiz + Fermate am Taktstrich | gelb schraffierte Zellen + Ziffer | Fahne auf dem Band, fährt auf den Kopf zu |
| Lesbarkeit aus 2–3 m | gut (große Zahl, Zustandswort kursiv) | sehr gut (Quadrate, Kontrast) | gut, aber Wellenformen sind Detail |
| Aufwand im echten UI | mittel: Notensystem-Zeile ersetzt Kachel, sonst CSS | gering–mittel: eine `LoopSquare`-Komponente, Takt über eine CSS-Variable | hoch: Canvas für fließende Wellenformen, Peaks aus der Engine |
| Risiko | Papier auf dunkler Bühne blendet (→ Night ink); viel Feinlinie | lange Loops (8/16 Takte) und ungerade Takte brauchen eine Regel; Takt-Puls darf nicht nerven | Dauerbewegung kostet GPU und kann ablenken; braucht Reduced-Motion-Fassung |
| Auf Social-Media-Video | sehr eigen, sofort erkennbar | sehr plakativ, gut als Overlay | sehr schön in Bewegung |

## Empfehlung

**Downbeat.** Es ist das Konzept, dessen Erkennungszeichen *gleichzeitig* das beste
Bedienelement ist: Das Quadrat beantwortet die Bühnenfrage „wo im Loop bin ich, und wann passiert
das Wartende?“ in einem Blick, ohne Lesen – Zellen bis zum Taktstrich sind exakt die
Quantisierung, mit der die Engine arbeitet. Es ist aus der Ferne am besten lesbar, Aufnahme und
Overdub unterscheiden sich durch Füllung statt nur durch Farbe, und es ist am billigsten zu bauen:
Daten sind alle schon im Status, der Takt läuft über eine CSS-Variable statt über
React-Renderings, kein Canvas nötig. Das 4×4-Zeichen funktioniert als App-Icon, als Thumbnail und
als Video-Overlay. Offene Punkte: eine Regel für lange Loops (z. B. 8 Takte als zwei Quadrate,
16 als Zeilen-Stauchung) und Ungerades (3/4 → 4×3 ist natürlich, 7/8 wird breit).

**Manuscript** ist die eigenständigste und persönlichste Idee – sie passt am genauesten zu
„Looper, der eine Partitur spielt“, und das Arrangement als Partiturseite ist das stärkste
Einzelbild der drei. Wer die App eher als Komponier- und Probenwerkzeug sieht, sollte diese nehmen;
für die Bühne braucht sie Night ink als Standard.
**Splice** zeigt als einzige die Zukunft (wartende Aktionen fahren sichtbar auf den Kopf zu) – das
ist ein echter Bedien-Gewinn, aber auch der teuerste und unruhigste Weg. Die Idee „Zukunft rechts
vom Jetzt“ lässt sich auch in Downbeat übernehmen (die schraffierten Zellen tun das schon im
Kleinen).

Mischen ist möglich, aber nur im Detail: Die Identität kommt jeweils davon, eine Idee
konsequent durchzuziehen.
