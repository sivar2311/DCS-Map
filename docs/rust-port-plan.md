# Plan: Kartengenerator in Rust (Viewer ohne Python, ohne DCS-Skript)

> **Hinweis (2026-11-21):** Geschrieben, als der Viewer noch Teil des Generator-Repos war. Pfade wie `extract/`, `render/`, `build_charts.py`, `preview/` und `tools/` (Python) beziehen sich auf das Generator-Repo (`DCS_GENERATOR`); `viewer/…` ist heute die Wurzel dieses Repos.

Stand 2026-11-20. Ergänzt [architecture-review.md](architecture-review.md), Schritt 5 (`dcs-core`).

> **Umzug (2026-11-20):** Der Viewer ist ein eigenes Projekt in `viewer/`. `dcs-core/` und `dcs-charts/` liegen jetzt in `viewer/crates/`, die Prüfskripte in `viewer/tools/`; Pfade unten sind relativ zum alten Stand. Der Viewer ruft Python nicht mehr auf (`DCS_CHARTS_ENGINE` entfällt); der Python-Generator bleibt nur Referenz für die Prüfungen.

## Ziel

Der Viewer soll an andere weitergegeben werden können:

- **eine EXE**, ohne Python und ohne weitere Installationen beim Anwender;
- **keine DCS-Daten im Paket**: der Viewer liest die DCS-Installation des Anwenders, extrahiert bei Bedarf und legt das Ergebnis in einen Cache im Benutzerprofil;
- **kein DCS-Skript beim Anwender**: der Airbase-Export bleibt ein Werkzeug des Pflegers;
- **jede Karte, die der Anwender besitzt, funktioniert**, auch ohne Preset (siehe Namensquellen).

Die Rollen trennen sich: der **Python-Generator** erzeugt weiter die veröffentlichten Kartensätze auf GitHub; der **Viewer** ist das Werkzeug für alle, die sich Karten selbst erzeugen.

## Grundsätze

1. **Python bleibt Referenz und Rückfall.** Der Python-Generator bleibt im Repo voll lauffähig und bleibt bis zu einer ausdrücklichen Entscheidung des Owners der Weg für die veröffentlichten Kartensätze. Git sichert jeden Zwischenstand; zur Laufzeit ist der Rückfall der Aufruf von Python.
2. **Gleiche Ausgabe.** Jede portierte Stufe muss für alle Karten dasselbe liefern wie Python: Extraktion dieselben Daten (Koordinaten innerhalb 1 mm, andere Gleitkommazahlen 1e-6, Ganzzahlen und Texte exakt), Kartenzeichnung **pixelgleiche Blätter** (PNG-Vergleich). Byte-Gleichheit der SVGs ist für Rust nicht nötig (Owner, 2026-11-20): sie gilt nur für die Python-Ausgabe des Kneeboard-Repositorys, das weiter Python bedient. Sichtbare Abweichungen werden einzeln begründet oder behoben, nie hingenommen.
3. **Fachregeln nur einmal.** Solange beide Generatoren existieren, wird eine neue Regel zuerst in Python umgesetzt (Referenz), dann in Rust nachgezogen; das Vergleichswerkzeug zeigt fehlende Nachzüge. Nach der Umstellung kehrt sich das um.
4. **Datenvertrag bleibt.** `data/<Map>/<Airfield>.json` bleibt das Format zwischen Extraktion und Zeichnung. Dadurch lassen sich die Stufen einzeln portieren und mischen (Rust-Extraktion + Python-Zeichnung und umgekehrt).
5. **Generisch, deterministisch** wie bisher (AGENTS.md).

## Umfang

| Teil | Python | Größe | im Viewer nötig |
|---|---|---|---|
| Leser surface5, sup5, scn5, rn4/rn5, Projektion, IGRF, Lua-Tabellen | `extract/*_reader.py`, `map_sup5.py`, `projection.py`, `magvar.py` | ≈ 25 KB | ja (surface5, sup5, Projektion, rn5 schon teilweise in Rust) |
| Extraktion, Pistenprüfung | `dcs_extract.py`, `runway_check.py` | ≈ 60 KB | ja |
| Auswahl (`runway_review`) | `build_charts.py` | klein | ja |
| SVG-Bausteine, Placer, BaseChart | `render/common/{svg,placer,base}.py` | ≈ 37 KB | ja |
| GND, Hold-Blatt | `render/gnd/chart.py` | ≈ 44 KB | ja |
| PAR | `render/park/chart.py` | ≈ 23 KB | ja |
| PNG | resvg-py | – | ja: das `resvg`-Crate (derselbe Renderer) |
| Übersichtskarte, READMEs, Social Preview, Release | `render/general`, `readme.py`, `social.py` | ≈ 27 KB | nein, bleibt Python |

## Laufzeit-Rückfall im Viewer

Eine Einstellung `engine` (Umgebungsvariable `DCS_CHARTS_ENGINE`, später im Menü):

- `auto` (Standard): Rust für jede Stufe, die als fertig markiert ist, sonst Python;
- `python`: alles über `build_charts.py --preview` (wie heute);
- `rust`: nur Rust (Fehler, wenn eine Stufe fehlt).

Ausgelieferte Builds kennen nur `rust`. Erst wenn alle Stufen fertig und auf allen Karten geprüft sind, wird ausgeliefert.

## Vergleichsverfahren

- **Stichprobe statt Vollvergleich** (Owner, 2026-11-20): `tools/compare_sample.json` enthält 15 Plätze auf 6 Karten, je einer für jeden schwierigen Fall (große Plätze mit PAR-Detailblättern, offizielle DCS-Referenz, Hubschrauberplätze, Rollweg-Schleife, ganzes Gelände als Belag, Pisten nur aus Halteschildern, Graspiste, Straßenstrecke, kurze Piste, nur Hubschrauber-Stellplätze). Ein Durchlauf dauert gut eine Minute. Der **Vollvergleich** aller Plätze (`--all`, über eine Stunde) nur zum Abschluss einer Phase. Neue schwierige Fälle (etwa aus Issues) kommen in die Stichprobe.
- **Referenzsatz:** Python rendert die Stichprobe nach `preview/_ref` (`--preview --unnumbered`, mit den verwendeten Daten-JSONs), einmal pro Generator-Stand.
- **Werkzeug `tools/compare_engines.py`:** lässt beide Generatoren dieselben Plätze erzeugen und vergleicht
  - Daten-JSON feldweise (Koordinaten mit Toleranz 1 mm, alles andere exakt),
  - Blätter über den Pixelvergleich der PNGs (Abnahme: 0 abweichende Pixel); SVGs zusätzlich byte-genau als Hinweis (Rundung der letzten Stellen ist erlaubt).
- Ergebnis als Bericht pro Karte; eine Stufe gilt als fertig, wenn alle Karten ohne Abweichung sind.
- Bekannte Stolperstellen: Gleitkomma-Formatierung (`%.1f` in Python vs. `{:.1}` in Rust, Rundung von Halbwerten), Reihenfolge von Dict/HashMap (in Rust nur geordnete Maps oder sortierte Ausgabe), `math`-Funktionen (atan2, hypot gleich; eigene Umsetzungen vermeiden).

## Namensquellen (Rückfallkette)

Presets bleiben die beste Quelle, sind aber optional. Reihenfolge je Platz:

1. `presets/<Map>.json` (Namen, Codes, Symbolarten, im Paket mitgeliefert);
2. `beacons.lua` `display_name` der Platz-Navaids, `radio.lua` Rufname und Kommentar, Zuordnung über Position;
3. Dateinamen der offiziellen DCS-Karten in `Mods/terrains/<Map>/Kneeboard` (Code und Name);
4. interner Name des Rollwegnetzes (bereinigt: Unterstriche, Großschreibung).

Fehlende Codes bekommen einen erkennbaren Platzhalter (Vorschlag `----`, nicht `XXXX`, um sie von echten Codes zu unterscheiden; zu klären).

Stichprobe (exakter Vergleich mit den DCS-Exporten, 2026-11-20; die Exportzahlen enthalten auch Hubschrauberplätze und FARPs):

| Karte | DCS-Namen | in radio/beacons gefunden |
|---|---|---|
| Caucasus | 21 | 20 |
| GermanyColdWar | 227 | 118 |
| Syria | 232 | 49 |
| Kola | 50 | 28 |
| PersianGulf | 30 | 4 |
| MarianaIslands | 16 | 0 |

Offen: Trefferquote mit normalisiertem Vergleich und nur für Flugplätze messen (Phase 6).

**Preset-Vorschlag aus dem Viewer:** wer eine Karte besitzt, die dem Pfleger fehlt, erzeugt mit einem Klick ein JSON (interne Namen, Positionen, gefundene Namen und Codes) und reicht es als Issue im Chart-Repository ein. Der Pfleger übernimmt es ins Preset, ohne die Karte selbst zu besitzen.

## Phasen

| Phase | Inhalt | fertig, wenn |
|---|---|---|
| 0 | **Grundlagen:** Referenzsatz, `tools/compare_engines.py`, Engine-Schalter im Viewer (nur `python`) | Vergleich Python gegen Python ohne Abweichung. **Erledigt 2026-11-20** (Stichprobe: 15 Plätze, 38 Blätter, keine Abweichung; dabei ein Absturz bei Guam behoben) |
| 1 | **`dcs-core`:** gemeinsames Rust-Crate mit allen Lesern (surface5, sup5, scn5, rn4/rn5, Projektion, IGRF, Lua-Tabellen); der Viewer nutzt es | Leser liefern dieselben Werte wie Python (Prüfprogramm). **Erledigt 2026-11-20:** `dcs-core/`, Prüfung `tools/check_core.py` (Rust `core_dump` gegen die Python-Leser) auf der Stichprobe ohne Abweichung; dabei im Rust-sup5-Leser behoben: bei doppelten Feldnamen gilt wie in Python der letzte (Nevada: MGRS und Ortsflächen fehlten im Viewer) |
| 2 | **Extraktion** (`dcs_extract`, `runway_check`) in Rust, schreibt dasselbe Daten-JSON | alle Karten: Daten gleich (Toleranz 1 mm); Python-Zeichnung aus Rust-Daten = Referenz. **Erledigt 2026-11-20:** `dcs-charts/` (`dcs_extract`), Stichprobe: Daten gleich, Blätter sogar byte-identisch (Pythons kompensiertes `sum()` als `dcs_core::pysum` nachgebaut, Potenzen mit `powf`); der Viewer extrahiert fehlende Plätze in Rust (Engine-Stufe `extract`) |
| 3 | **Auswahl** (`runway_review`), Nummerierung, Benennung | gleiche Review-Dateien, gleiche Dateinamen. **Erledigt 2026-11-20:** `dcs-charts/src/select.rs` (Einstufung für Viewer und Repository, Code, Titel, Dateiname, Nummer, Bezugspunkt, Höhe, Gitterkonvergenz), Prüfung `tools/check_select.py`: Stichprobe ohne Abweichung. Der Viewer nutzt es ab Phase 4 (bis dahin wählt und benennt Python beim Zeichnen); `build_charts.review_entry()` ist die Python-Referenz |
| 4 | **Zeichnung GND** (svg, Placer, BaseChart, GND, Hold-Blatt) + PNG über `resvg` | alle GND-SVGs byte-gleich. **Erledigt 2026-11-20:** `dcs-charts/src/{svg,placer,pilpoly,chart}.rs`, Binary `dcs_gnd` (SVG + PNG mit dem `resvg`-Crate), Prüfung `tools/check_gnd.py`: alle 17 GND- und Hold-Blätter der Stichprobe byte- und pixelgleich. Wichtig: `serde_json` braucht `float_roundtrip`, sonst weichen eingelesene Zahlen um 1 ulp ab. Die Pavement-Maske für die Stichstrecken bildet Pillows Polygonfüllung exakt nach (`pilpoly.rs`). |
| 5 | **Zeichnung PAR** (Übersicht, Insets, Detailblätter) | alle PAR-SVGs byte-gleich. **Erledigt 2026-11-20:** `dcs-charts/src/park.rs` (ParkChart, Insets, Detailblätter, `sheets()`); `dcs_gnd` zeichnet jetzt alle Blätter eines Platzes mit den richtigen Blattnummern. `tools/check_gnd.py`: alle 38 Blätter der Stichprobe byte- und pixelgleich. Der Viewer zeichnet seither in Rust (`dcs_charts::output`, Cache `preview/<Map>/single` mit eigenen Fingerabdrücken `rust-…`); `DCS_CHARTS_ENGINE=python` schaltet auf `build_charts.py --preview` zurück |
| 6 | **Namen ohne Preset** (Rückfallkette), Preset-Vorschlag | Viewer zeigt auf allen Karten sinnvolle Namen |
| 7 | **Auslieferung:** Cache in `%LOCALAPPDATA%`, DCS-Installation finden (Registry, übliche Pfade, Auswahl), Presets ins Paket, Schriften prüfen, Release-Build | Test auf einem Rechner ohne Python und ohne Repo. **Teilweise erledigt 2026-11-20 (Owner: Daten neben der exe statt `%LOCALAPPDATA%`):** Datenordner neben der exe (`config.json`, `presets\`, `data\<Map>\`, `cache\<Map>\`), Rückfall auf `%LOCALAPPDATA%\DCS Map Viewer` mit Hinweis, wenn nicht beschreibbar; Presets in der exe; DCS-Suche (Konfiguration, Registry, übliche Pfade) und Einstellungsdialog; Bezugsdatum der Missweisung pro Karte. Offen: Release-Build, Test auf fremdem Rechner |

Phase 1 und 6 hängen nicht von 2–5 ab und können vorgezogen oder parallel bearbeitet werden.

## Extraktion im Viewer (Owner, 2026-11-20)

- **Beim Öffnen einer Karte** extrahiert der Viewer alle Plätze dieser Karte im Hintergrund; die Karte ist dabei sofort benutzbar. Ein Platz, der gerade gebraucht wird (Karte erzeugen, Infobox), wird vorgezogen.
- **Ladebalken mit Erklärung** (Owner): gut sichtbar, solange die Extraktion läuft, mit
  - Balken und Zähler („Flugplatzdaten werden eingelesen: 43 / 227 · Hamburg“),
  - geschätzter Restzeit (aus der bisherigen Dauer pro Platz, wie die Fortschrittszeile des Generators),
  - dem Hinweis, dass dies **nur beim ersten Öffnen der Karte** (und nach einem DCS-Update der Karte) nötig ist und danach nur ein kurzer Abgleich stattfindet,
  - Möglichkeit zum Ausblenden (läuft weiter) und zum Abbrechen (wird beim nächsten Öffnen fortgesetzt, bereits extrahierte Plätze bleiben).
  Beim kurzen Abgleich ohne Änderungen erscheint kein Balken; werden nach einem DCS-Update einzelne Plätze neu eingelesen, zeigt der Balken das mit dem Grund („DCS-Update der Karte erkannt“).
- **Gespeichert mit Hashwerten** (Manifest pro Karte im Daten-Cache):
  - je Platz: Hash seiner eigenen Dateien (`AirfieldsTaxiways/<name>.rn5`, `.rn4`),
  - je Karte: die gemeinsamen Quellen (`surface5`, Szenen `scn5`, `beacons.lua`, `radio.lua`, `towns.lua`, `map/*.sup5`, IGRF-Datei),
  - die Version des Extractors.
- **Beim nächsten Start nur ein kurzer Abgleich:** große Dateien (surface5, Szenen; teils mehrere GB) zuerst über Größe + Änderungsdatum, der volle Hash nur, wenn sich davon etwas geändert hat; kleine Dateien direkt über den Hash. Neu extrahiert wird nur, was sich geändert hat: ein geänderter Platz einzeln, eine geänderte gemeinsame Quelle oder ein neuer Extractor die ganze Karte.
- DCS-Karten ändern sich selten; im Normalfall dauert der Abgleich Sekundenbruchteile.
- Der Karten-Cache (`preview/` bzw. später im Benutzerprofil) hängt über die Fingerabdrücke an den Daten und zieht automatisch nach.
- Ablage beim ausgelieferten Viewer: `%LOCALAPPDATA%\<Viewer>\data\<Map>` und `…\charts\<Map>`; im Repo weiter `data/` und `preview/`.
- Für den Pfleger bleiben die Kommandozeilenläufe (`build_charts.py`, ganze Karten) wie bisher.
- Das Manifest kann schon vor dem Rust-Port im Python-Extractor entstehen (hilft auch bei DCS-Updates); der Viewer startet dann `build_charts.py --no-render` beim Kartenöffnen, bis die Rust-Extraktion (Phase 2) fertig ist.

## Offene Entscheidungen

1. Platzhalter für fehlende Codes (`----`, `XXXX` oder leer).
2. ~~Ersatz des Python-Generators durch Rust~~ Entschieden (Owner, 2026-11-20): **nie**. Der Python-Generator ist das Hauptwerkzeug und die Obermenge: er bedient das Kneeboard-Repository unverändert (byte-identisch) und erzeugt zusätzlich Karten für den Viewer (`--preview`). Der Viewer ist ein eigenes Projekt; der Rust-Port bildet nur die Teilmenge nach, die der Viewer braucht.
3. Lizenz und Name des ausgelieferten Viewers; ob er in ein eigenes Repository wandert (das Repo `sivar2311/...` nur mit Bestätigung des Owners anlegen).
