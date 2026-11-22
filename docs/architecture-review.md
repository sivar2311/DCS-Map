# Bestandsaufnahme: Generator, AGENTS.md und neuer Ansatz

> **Hinweis (2026-11-21):** Geschrieben, als der Viewer noch Teil des Generator-Repos war. Pfade wie `extract/`, `render/`, `build_charts.py`, `preview/` und `tools/` (Python) beziehen sich auf das Generator-Repo (`DCS_GENERATOR`); `viewer/…` ist heute die Wurzel dieses Repos.

Stand 2026-11-20. Grundlage: AGENTS.md, Code (`extract/`, `render/`, `build_charts.py`, `viewer/`) und ein Profiling-Lauf.
Nichts davon ist umgesetzt. Das Dokument dient der Entscheidung.

## Leitentscheidungen (bereits besprochen)

- Der jetzige Generator bleibt unangetastet und erzeugt weiter die veröffentlichten Karten.
- Neues entsteht **parallel auf `main`** in eigenen Ordnern. Einzelne Schritte laufen in kurzlebigen Worktree-Branches.
- Umgestellt wird erst, wenn der neue Weg eine Karte mindestens gleich gut erzeugt, und nur mit Freigabe des Owners.
- **SVG bleibt das Hauptformat**, PNG wird mit resvg daraus erzeugt. Der Viewer (Tauri/WebView2) zeigt SVG direkt an.

## 1. Messung: wo die Zeit hingeht

Hamburg (3 Blätter) und Ramstein (4 Blätter), GND + PAR, gesamt 18,9 s:

| Anteil | Zeit | Stelle | Ursache |
|---|---|---|---|
| 33 % | 6,2 s | resvg `svg_to_bytes` | große SVGs: Belag als Tausende Einzeldreiecke (Hamburg P1: 3231 Polygone; größtes PAR-Blatt 2,8 MB, Übersichtskarte 8,7 MB) |
| 23 % | 4,3 s | `Placer._hit` (`render/common/placer.py:29`) | jede Kandidatenbox wird linear gegen **alle** Hindernisboxen geprüft |
| 15 % | 2,8 s | `near()` in `BaseChart.__init__` (`render/common/base.py:81`) | Belagsfilter: Abstand jedes Dreiecks zu allen Netzpunkten der Nachbarzellen, Python-Schleife |
| ~10 % | ~2 s | `dseg`, `d_taxi`, `clear_for` (`render/gnd/chart.py`) | Abstandsrechnungen zu Rollwegsegmenten, ebenfalls linear |
| Rest | | JSON laden (1 MB pro Platz), Projektion `m()` | |

Folgerungen:

- **Der Engpass ist nicht die Sprache, sondern die Algorithmen und die SVG-Größe.** Ein räumlicher Index (Raster-Buckets) im Placer und in den Abstandsfunktionen sowie zusammengeführte Belagspolygone dürften den Lauf deutlich verkürzen, ohne eine Zeile Fachlogik zu ändern.
- Mit kleineren SVGs sinkt auch die resvg-Zeit, und der Viewer kann die Blätter flüssig darstellen.
- Ein Port nach Rust ist für die Geschwindigkeit **nicht nötig**.

## 2. AGENTS.md abschnittsweise

Legende: **B** = Fachwissen, behalten · **A** = technische Altlast · **N** = mit neuem Ansatz besser lösbar

| Abschnitt | Einordnung | Bemerkung |
|---|---|---|
| Ground rules (DCS-Daten zuerst, generische Regeln, DCS read-only, deterministisch) | B | Kern des Projekts, gilt auch für Viewer und neuen Code |
| Requirements: Pillow | A | prüfen, ob noch gebraucht |
| Requirements: Chrome/Edge-Fallback | A | resvg-py ist Pflicht und überall verfügbar; Fallback kann entfallen |
| Requirements: Natural Earth | N | sup5 (Küsten, Flüsse, Seen) und `towns.lua` liefern DCS-eigene Daten; Grenzen fehlen dort, siehe 3.4 |
| Pipeline und Code-Layout | B/N | Aufteilung extract → JSON → render ist gut; die JSON ist aber 1 MB pro Platz, weil der Belag als Dreiecksliste darin steht |
| Incremental runs (Fingerprints über Code, Fonts, resvg-Version) | A | entstanden, weil Läufe langsam sind. Nach den Beschleunigungen genügt ein vollständiger Lauf; `changes.json` (Release-Notes) bleibt, ermittelt über den SVG-Vergleich |
| Airfield list and names | B | |
| Extraction step | B/N | Formatwissen behalten; Implementierung doppelt (Python + Rust), siehe 3.1 |
| Rendering step, Naming, Nummerierung | B | |
| Magnetic courses (IGRF aus DCS) | B | |
| Per-map presets | B | einzige Quelle für Codes und Namen, beide Generatoren lesen sie |
| Selection rules (Gras, nutzbare Länge, Heli) | B | Grasregel basiert auf TRITYPE-Bit 32; mit der jetzt bekannten Bit-Tabelle evtl. präziser (Bit 7 Wiese neben der Piste) |
| Chart style rules | B | verbindlich vom Owner, unverändert |
| PAR-Regeln | B | |
| General map | B/N | Regeln behalten, Datengrundlage siehe 3.4 |
| DCS file formats | B | Wissen behalten; gehört in eine eigene Formatdoku |
| DCS airbase export | B | |
| Workflow neue Karte, Issue-Workflow | B | |
| Gesamtdokument | A | rund 300 Zeilen, mischt Spezifikation, Formatdoku und Abläufe; siehe 3.6 |

## 3. Vorschläge

### 3.1 Eine Implementierung der DCS-Formate
Die Reader gibt es jetzt doppelt: `extract/*.py` und `viewer/src-tauri/src/*.rs`. Ziel ist eine Rust-Bibliothek `dcs-core/` (surface5, sup5, scn5, rn4/rn5, Projektion, IGRF), die
- der Viewer direkt nutzt und
- Python als Modul (PyO3/maturin) oder über eine JSON-Ausgabe aufruft.

Schrittweise: zuerst surface5 und Projektion (existieren schon in Rust), Ergebnis gegen die Python-Reader prüfen, dann die übrigen Formate. Der alte Generator bleibt bis zur Umstellung auf seinen Python-Readern.

### 3.2 Belag als Polygone statt Dreiecke
Benachbarte Pavement-Dreiecke werden bei der Extraktion zu Umrissen (mit Löchern) zusammengefasst. Vorteile: kleinere JSON- und SVG-Dateien, schnelleres resvg, flüssige Anzeige im Viewer. Die Optik muss gleich bleiben; Vergleich über die PNGs (Pixeldifferenz), da sich der SVG-Text ändert.

### 3.3 Räumlicher Index für Placer und Abstände
Raster-Buckets für die Hindernisboxen in `Placer` und für die Segmente in `dseg`/`d_taxi`/`clear_for`/`near`. Rein technisch, Ausgabe muss **byte-identisch** bleiben (gleiche Kandidatenreihenfolge, gleiche Kosten). Das ist der risikoärmste und vermutlich lohnendste erste Schritt.

### 3.4 Übersichtskarte aus DCS-Daten
Küsten, Seen und Flüsse aus sup5/surface5, Orte aus `towns.lua`.

Ländergrenzen stehen in der sup5, aber nicht immer unter derselben Kategorie (der colorIndex ist eine Palette pro Karte):
- `Undef` auf Caucasus, Syria, PersianGulf, MarianasWWII,
- `Road` colorIndex 12 auf GermanyColdWar (mit innerdeutscher Grenze),
- `Line` colorIndex 13 auf Kola.

Die Zuordnung pro Karte steht in `presets/<Map>.json` unter `me_map_layers` (siehe AGENTS.md). Nevada und MarianaIslands haben keine Grenzlinien (dort auch nicht nötig). `ELT` ist vermutlich das Stromnetz, Road colorIndex 5 auf Germany das Autobahnnetz.

Folgerung: Die Übersichtskarte kann Küsten, Gewässer, Grenzen und Orte vollständig aus DCS-Daten beziehen; Natural Earth wird überflüssig.

### 3.5 SVG als Schnittstelle zum Viewer
Jedes Blatt bekommt Georeferenz-Metadaten (Mittelpunkt lat/lon, Maßstab, Drehung gegen das DCS-Gitter, Ausschnitt). Der Viewer legt die Karte damit halbtransparent über das Gelände; Labels (`<g id=… class=…>`) lassen sich anklicken. Ein MCP-Werkzeug (`render_area`, `sample_point`, Koordinaten) macht das auch für Agenten nutzbar.

### 3.6 Dokumentation aufteilen
- `AGENTS.md`: kurzer Einstieg, Grundregeln, Verweise
- `docs/chart-spec.md`: Auswahl-, Stil-, Benennungs- und PAR-Regeln (das Fachwissen, unabhängig vom Code)
- `docs/dcs-formats.md`: Dateiformate und TRITYPE-Bits
- `docs/workflows.md`: neue Karte, Issues, Releases

Reine Umstrukturierung, inhaltlich nichts streichen.

### 3.7 Kleinere Altlasten
Chrome-Fallback, Pillow (falls ungenutzt), `TERRAIN_VAR`-Fallback, `KNOWN`-Codes in `base.py` (gehören in Presets).

## 4. Reihenfolge (Vorschlag)

1. **Räumlicher Index** (3.3): byte-identische Ausgabe, sofort spürbar. Prüfung: ganzer Kartenlauf, `changes.json` zeigt nur `unchanged`.
   *Umgesetzt 2026-11-20:* `BoxList` mit Raster-Index in `placer.py`, exakter Schnelltest in `near()` (`base.py`), Bounding-Box-Vorfilter für den Rollweg-Abstand (`gnd/chart.py`). Python-Anteil der 5 Testplätze 27,9 s → 12,1 s; jetzt dominiert resvg (Schritt 3). Germany-Vollauf 59 s, 209 Blätter unverändert, 1 geändert (Sperenberg, Rufzeichen `CHC`, Folge eines älteren Commits).
2. **Doku aufteilen** (3.6): kein Code, erleichtert alles Weitere.
3. **Belagspolygone** (3.2): Prüfung über Pixeldifferenz der PNGs.
4. **Georeferenz im SVG + Overlay im Viewer** (3.5).
5. **`dcs-core` in Rust** (3.1): schrittweise, Python-Reader zuerst nur gegenprüfen.
6. Inkrementelle Läufe vereinfachen (A in Abschnitt 2), Übersichtskarte (3.4), kleinere Altlasten (3.7).

Schritte 1 bis 4 verändern keine Fachregel. Erst Schritt 5 berührt die Datenquelle, und dort laufen alt und neu parallel, bis sie übereinstimmen.

## 5. Offene Entscheidungen für den Owner

1. Reihenfolge wie in Abschnitt 4?
2. ~~Übersichtskarte: Grenzen aus Natural Earth?~~ Erledigt: Grenzen kommen aus der sup5 (3.4).
3. Sprache der neuen Doku-Dateien: Englisch wie AGENTS.md?
