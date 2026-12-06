# Manuscript v2 – drei Varianten

Zweite Runde, aufbauend auf [Manuscript](../1-manuscript/README.md). Was blieb: Papier und Tinte,
die Ruhe, das Arrangement als eine Seite, die sich wie der Plan des Songs liest (Sektionen als
Spalten, Spuren als Zeilen, NOW / UP NEXT, schlanker Inspektor rechts), ein einziger starker
Akzent (Aufnahme-Rot) und die Typografie (Fraunces mit Versalziffern, IBM Plex Sans/Mono – alle
SIL OFL 1.1).

Was wegfiel: Wiederholungszeichen (auch in der Wortmarke – jetzt schlicht „Henrys Looper“),
Fermate, „♩ = 96“ (jetzt „96 BPM“), Notenlinien, Pausen, Notenköpfe, Handschrift. Die Identität
kommt jetzt aus dem ruhigen, redaktionellen, arrangement-zentrierten Charakter.

Alle drei zeigen denselben Moment wie Runde 1 (freies Loopen, 96 BPM, 4/4, Takt 3 · Schlag 2;
Guitar spielt, Voice nimmt auf, Choir overdubbt, Bass mit „Stop in 3 beats“, Perc gemutet,
Drums MIDI mit Monitor). Je Variante: Live (Papier), Live „Night“ für die Bühne, Arrangement –
das Arrangement zeigt eine erfundene Partitur „Evening Song“, die gerade in Sektion C läuft.
Zustände tragen immer Icon + Wort + Farbe/Form: Record rot, Overdub ocker mit Doppellinie,
Play tintenblau, wartend bernstein gepunktet mit Countdown, Monitor petrol, Muted grau
durchgestrichen.

## 1a · Now & Next – Live ist die aktuelle Spalte des Arrangements, vergrößert

![](1a-now-next/live.jpg)

Live und Arrangement haben dieselbe Grammatik: Spuren sind Zeilen, Zeit sind Spalten. Live zeigt
nur zwei Spalten, groß: **NOW** (großes Zustandswort und eine dünne Loop-Linie mit vier
Taktstrichen bis zum Abspielpunkt) und **NEXT** (was als Nächstes passiert – „Stop in 3 beats“
im gepunkteten Kasten, „Overdub next“, sonst „—“). Rechts in jeder Zeile die Knöpfe. Im
Arrangement markiert eine Klammer über C und D: „Live shows these two columns, enlarged“.
→ [README](1a-now-next/README.md)

| Arrangement | Night |
|---|---|
| ![](1a-now-next/arrangement.jpg) | ![](1a-now-next/live-night.jpg) |

## 1b · Folio – sechs gleichwertige Seiten, der Zustand als Schlagzeile

![](1b-folio/live.jpg)

Eine Zeitschriftendoppelseite: sechs Karten im 3×2-Raster, jede führt mit dem Zustand als großer
Fraunces-Schlagzeile („Playing“, „Recording“, „Overdub“ doppelt unterstrichen, „Stopping“ mit
großem „3 beats“, „Muted“ durchgestrichen). Darunter eine Loop-Linie – der Abspielpunkt steht auf
allen sechs Karten an derselben Stelle. Die Position steht nicht in einem Panel, sondern riesig
im linken Rand („3 of 4 / 2 of 4“), darunter Tempo, Click, Transport wie ein Impressum.
→ [README](1b-folio/README.md)

| Arrangement | Night |
|---|---|
| ![](1b-folio/arrangement.jpg) | ![](1b-folio/live-night.jpg) |

## 1c · Lead Sheet – eine Spur groß, alle als Liste

![](1c-lead-sheet/live.jpg)

Seite plus Seitenliste, wie Arrangement plus Inspektor. Links (58 %) die ausgewählte Spur groß:
Name, Zustand, breite Loop-Linie, alle sieben Knöpfe in 104 px Höhe, darüber die riesige „3·2“.
Rechts (42 %) alle sechs Spuren als ruhige Liste mit Zustandswort, wartender Aktion, Mini-Linie
und drei Knöpfen (Record/Overdub · Play · Stop). Wer mit Pedal oder Tasten spielt, arbeitet fast
immer an einer Spur; die Liste beantwortet „was machen die anderen?“.
→ [README](1c-lead-sheet/README.md)

| Arrangement | Night |
|---|---|
| ![](1c-lead-sheet/arrangement.jpg) | ![](1c-lead-sheet/live-night.jpg) |

## Vergleich

| | 1a Now & Next | 1b Folio | 1c Lead Sheet |
|---|---|---|---|
| Live gliedert sich nach … | Zeilen wie im Arrangement, Spalten NOW / NEXT | sechs gleiche Karten | eine Spur im Fokus + Liste |
| Verwandtschaft zum Arrangement | am engsten: dieselbe Zeile, dieselbe Zelle, nur vergrößert | gleiche Typo-Grammatik (Kicker, Schlagzeile, Linie) | gleiche Aufteilung Seite + Seitenleiste |
| Wartende Aktion | eigene Spalte, sofort zu finden | Karte gepunktet umrandet, große Ziffer | Notiz in der Listenzeile |
| Lesbarkeit aus 1–2 m | gut (Zustandswörter ~34 px) | sehr gut (Schlagzeilen ~50 px) | ausgewählte Spur sehr gut, Liste gut |
| Alle Knöpfe aller Spuren | ja | ja | nein – Monitor/Undo/Mute nur für die ausgewählte |
| Schwäche | NEXT-Spalte ist oft leer („—“) | Karten haben Leerraum, Bezug zum Arrangement lockerer | andere Spuren nur mit drei Knöpfen |
| Aufwand | gering: Zeilen-Komponente, Tokens, CSS | gering: Kachel neu gesetzt, Tokens, CSS | mittel: zwei Ansichten einer Spur (groß, Listenzeile) |

## Empfehlung

**1a Now & Next.** Es ist die Variante, in der Live und Arrangement am deutlichsten ein Produkt
sind: Beim Umschalten zoomt man buchstäblich in die aktuelle Spalte, dieselben Zeilen, dieselben
Zellen. Die NEXT-Spalte löst das Bühnenproblem „was passiert gleich?“ besser als jede der
anderen – der wartende Stop steht an einem festen Ort statt irgendwo in einer Kachel. Alle Knöpfe
aller Spuren bleiben direkt erreichbar, und das Ganze ist im echten UI vor allem Tokens und CSS
plus eine Zeilen-Komponente.

Zwei Dinge würde ich aus den anderen übernehmen: aus **Folio** die größeren Zustandswörter als
Schlagzeilen (1a darf in NOW mutiger setzen), und aus **Lead Sheet** die Idee, dass die
ausgewählte Spur auf Wunsch (Taste `I`) groß aufgeht – das ist heute schon das Spur-Detail.
Folio ist die schönste der drei und eine gute Wahl, wenn die Gleichwertigkeit aller Spuren
wichtiger ist als die Nähe zum Arrangement; Lead Sheet passt am besten, wenn fast nur per
Pedal/Tasten an einer Spur gearbeitet wird.

Neu rendern: `sh design/concepts/render.sh <datei.html> 1440 900`.
