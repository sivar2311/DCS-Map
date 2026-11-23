# AGENTS.md: DCS Map Viewer (guide for AI coding agents)

The DCS Map Viewer is a project of its own: a Windows app (Tauri 2, Rust backend, Leaflet frontend) that shows the
terrains of a local DCS World installation and draws aerodrome charts (GND / PAR) for any airfield. It is meant to be
handed to other users as a single exe: no Python, no DCS script, no extracted DCS data in the package.

Read this file and `README.md` before you change anything. Plans and decisions: `docs/rust-port-plan.md`,
`docs/architecture-review.md`. Open points: `TODO.md`. State of the satellite work and what to do next:
`docs/handover.md`. Format probes (not built, not checks): `tools/research/`.

## Relation to the chart generator

A separate repository holds the **Python chart generator** (`build_charts.py`, `extract/`, `render/`, its own
`AGENTS.md`). It produces the published kneeboard chart sets and is the **reference** for this port.

- **Never change the generator** from viewer work (owner, 2026-11-20). The viewer reads nothing from it at run time
  and builds without it.
- Only the check tools in `tools/` use it, read-only, to compare the Rust port with the Python reference
  (env `DCS_GENERATOR`: path of a local checkout of the generator, required by the tools).
- A chart rule that changes in the generator is ported here afterwards and checked with the tools below.
  The file formats of DCS (surface5, sup5, scn5, rn4/rn5, Lua tables) are documented in detail in the generator's
  `AGENTS.md`; the Rust readers must read them the same way.

**surface5 TRITYPE bits** (same on all maps; checked against the Mission Editor's ALT and SAT views):

| Bit | Value | Meaning |
|---|---|---|
| 0 | 1 | sea, large rivers |
| 1 | 2 | lake |
| 2 | 4 | river, stream |
| 3 | 8 | road |
| 4 | 16 | rail |
| 5 | 32 | runway, apron |
| 6 | 64 | settlement |
| 7 | 128 | field, meadow (no bit set: field too) |
| 9 | 512 | shrub (likely; Nevada, Persian Gulf, Syria) |
| 10 | 1024 | forest |
| 27 | 0x8000000 | unknown (Kola, Nevada); not shown by the ME |

## Layout

| Path | Content |
|---|---|
| `src-tauri/` | Tauri app (`dcs-map-viewer`): `lib.rs` (commands, tile protocol), `render.rs` (tiles), `home.rs` (data folder, config, presets, DCS search), `extract_bg.rs` (background extraction, airfield layer data) |
| `src/` | Frontend: plain HTML/JS/CSS, no bundler (`main.js`, `navsym.js`, `geo.js`, Leaflet in `vendor/`) |
| `crates/dcs-core/` | DCS readers: surface5, sup5, scn5, rn4/rn5, projection, IGRF, Lua tables (ports of the generator's `extract/*` readers) |
| `crates/dcs-charts/` | Chart generator in Rust: extraction (`extract.rs`, `runway.rs`, `signs.rs`), selection and naming (`select.rs`), drawing (`svg.rs`, `placer.rs`, `pilpoly.rs`, `chart.rs` GND / hold sheet, `park.rs` PAR), output with fingerprint cache (`output.rs`). Check binaries: `dcs_extract`, `dcs_select`, `dcs_gnd` |
| `presets/` | The viewer's own map presets (names, ICAO codes, `mission_date`, `me_map_layers`), built into the exe |
| `tools/` | Checks against the Python reference (see below), sample `compare_sample.json` |
| `docs/` | Port plan and architecture review (German) |

## How it works (map tiles)

- `crates/dcs-core/src/surface.rs`: reads the ground mesh `surface/<Map>.surface5`.
- `crates/dcs-core/src/projection.rs`: DCS grid ↔ lat/lon, fitted on `beacons.lua`.
- `crates/dcs-core/src/clipmap.rs` reads the colour clipmap mip rasters and BC3 blocks; `src-tauri/src/satellite.rs`
  serves the SAT ground imagery with a bounded decoded-tile cache, mip selection and sparse-coverage fallback.
  Header coordinates are authoritative (not filenames). Format and checks: `docs/clipmaps.md`.
- `src-tauri/src/scenery.rs`: from zoom 11 the SAT tiles get the scenery the clipmaps lack: roads and rail of
  `roads/<Map>.rn4` (`crates/dcs-core/src/rn4.rs`, bands by edge type), buildings of `Scenes/<Map>.scn5`
  (rotated model footprint, size rule), single trees (`surfaceDetails/*.ref` species), forests (TRITYPE bit 1024,
  generated crowns on a world-anchored grid), airfields from DCS's own runway blocks of surface5
  (`crates/dcs-core/src/runway5.rs`: `Runway5.1` triangles with `Fabric.zip/fabric.afb_asphalt` world-planar,
  16 m repeat assumed; `RunwayOnlay5.1` markings light and `OnlayMarks5.1` tyre marks dark in fixed colours,
  their textures are not decoded; textures via `crates/dcs-core/src/vfs.rs`, ZIP + DXT5). Fallback without
  runway blocks: paved area (bit 32) with rn5 bands (runway core 0.7 of the type width).
  The ME's own runway materials/markings (surface5 `Runway5.1` / `RunwayOnlay5.1` blocks, see `docs/handover.md`) are not read yet. The `towns` overlay is hidden on SAT.
  Buildings: size rule plus "reaches below ground (box bottom < -0.05 m) or named like a building"
  (`dcs_charts::extract::building_rx`), so static aircraft, vehicles and ships are not drawn as buildings.
- Style `dcssat` (*DCS-Satellit*): the same clipmap ground without `scenery.rs`; meant to grow into a
  DCS-faithful rendering from DCS's own layers (surface5 runway/onlay blocks, `misc/materials.lma.lua`, `misc/assets.assets`, `vfsTextures`), no vector imitations.
- `src-tauri/src/render.rs`: renders 256 px tiles live. Base styles `landuse`, `memap`, `topo` (hypsometric tint, contours), `chart`: colour from the TRITYPE bits (table in `AGENTS.md`) times hillshade. Overlays: vector layers of the ME map, drawn with tiny-skia.
- `crates/dcs-core/src/sup5.rs`: reads `map/<Map>.sup5` into layers (roads, rail, water, towns, borders, power, mgrs, lines); per-map corrections from `me_map_layers` in the preset. native down to 0.25 m/px (zoom 15); triangles are rasterised at every zoom, so edges stay sharp.
- Tiles are served on the custom protocol `tile://localhost/<map>/<layer>/<z>/<x>/<y>.png` (`<layer>` = style or overlay) (`http://tile.localhost/…` on Windows).
- `src/`: plain HTML/JS, no bundler. Leaflet uses a simple CRS in DCS metres (lat = x north, lng = z east).

## Feature details (implementation)

- Map selection (every terrain with a `surface5`), live terrain tiles in four styles.
- Additional `satellite` style when supported colour clipmaps exist: default-season ground textures, coarser
  imagery for coverage gaps, land-use fallback outside imagery; from zoom 11 roads, rail, buildings, trees, forests,
  pavement, runways and taxiways on top. The ME's exact runway materials/markings are still an open task; the existing vector/airfield overlays remain independently toggleable.
- Toggleable layers (remembered): ME map layers, place names (`towns.lua`), navaids (`beacons.lua`, without ILS/PRMG).
- Airfields from `AirfieldsTaxiways/*.rn5` (centre of the runway edges), names and codes from the preset (`presets/<Map>.json`, built into the exe), symbols as on the general map (plus grass strips and heliports); code from zoom 6, name from zoom 9, runway designators from zoom 11. Hover: name, elevation, runways and frequencies; click: info box with chart generation.
- Search (Ctrl+F): dropdown of every airfield, filtered while typing (name, ICAO code, internal name, place names); jumps there.
- **Airfield layer** (*Flugplatzgrafik*, as on the charts): runways black (grass green, dashed) from zoom 9, designators and taxiways from 11, buildings and stand numbers at the stand from 12 (all higher zooms too; on SAT from zoom 11 only the labels, the tiles draw the pavement). It comes from the extracted data: when a map is opened, every airfield is extracted once in the background (progress bar with remaining time; `data\<Map>\manifest.json` keeps a stamp of the terrain files, code and preset, a change extracts again), `data\<Map>\overlay.json` holds the drawn geometry.
- Header: second row with the **year of the magnetic variation** (dropdown, preset year on top; stored per map in `config.json`) and the **airfield types** (filter for the whole map: symbols, airfield layer, search, export list; only the types the map has are shown). **⤓ Export …** (right) opens the export window, **Einstellungen**: DCS folder and data folder (noted in `DCS Map Viewer.ini` next to the exe or in `%LOCALAPPDATA%`; existing data can be taken along; the viewer restarts).
- Charts: after the extraction, every sheet of the map is drawn once in the background (second part of the progress bar; again only for missing or outdated sheets, fingerprints), **without magnetic variation**: cache `cache\<Map>\svg\*.svgz` (gzip), `thumb\` (PNG previews), `reports\fingerprints.json`; names `<name>[_<code>]_<GND|PAR>_P<n>`. No "generate" step: the info box and the export window (several airfields, grouped preview, height adjustable with the grip) show the sheets at once; airfields not drawn yet are moved ahead. The variation of the chosen year is set in when a sheet is shown or exported (GND P1: course numbers, north arrow with MN and `VAR`; PAR: north arrow without variation). *Exportieren …*: the Windows save dialog with PNG (resvg, 2x), SVG, PDF (vector, bookmarks): from the info box one PDF type, from the export window PDF per airfield or in one file (`<Map>_<year>.pdf`, overview page first: the whole map in chart style, made once per map, the airfields of the PDF linked to their pages, tooltip "Name CODE"). Progress dialog with cancel; afterwards a single PDF opens, otherwise the Explorer shows the folder. Saved names: `<name>[_<code>]_<year>_P<n>_<GND|PAR>` (page order).
- Cursor position as lat/lon and DCS x/z.
- Measure (M): distance in km and NM, true bearing.

## Rules

- **The DCS installation is read-only.** Never write into it.
- **Same output as the reference.** Extraction: same data (coordinates within 1 mm, other floats 1e-6, ints and
  texts exact). Sheets: pixel-identical PNGs; the SVGs are byte-identical today, keep it that way where possible.
- **Python number semantics** where the port must match: `sum()` is compensated (`dcs_core::pysum`), `**` is C `pow`
  (`powf`), float `%` (`py::pmod`), `round()` halves to even (`py::round0`), first min / max wins
  (`py::min_by_key`), strings are sliced by characters, Python `repr` of floats (`svg::pyf`, `svg::N`).
  serde_json needs `float_roundtrip`, otherwise numbers are read 1 ulp off. Pillow's polygon fill is reproduced in
  `pilpoly.rs` (pavement mask of the GND sheet).
- **Deterministic output**: no random numbers, dates, salted hashes or unordered iteration in sheets.
- **Generic rules only**, no special cases for single airfields (same rule as the generator).
- **Languages of the interface** (`src/i18n.js`, `src/i18n/<lang>.json`): no user-visible text in code; use `t('key')` / `tn('key', n)` in JS and `data-i18n` / `data-i18n-title` / `data-i18n-placeholder` in `index.html`. New keys go into every language file; `python tools/check_i18n.py` must report 0 problems. The backend sends no texts: errors are codes (`err.<code>` or `err.<code>|<path>`), dialog texts come from the frontend. Sheets and file names stay English (DCS chart style). A new language: one JSON file plus a line in `LANGS` (`i18n.js`). The choice is `lang` in `config.json` (empty: Windows language, else English).
- **READMEs**: `README.md` (English) and `README.de.md` (German) are user texts; keep both in sync.
- **Presets**: `presets/*.json` are the viewer's copies. When the generator's presets change (new names or codes),
  copy them over; keep keys compatible.
- Owner instructions about building and committing apply per request (e.g. "nichts bauen und nichts committen").

## Data folder (at run time)

Next to the exe, or `%LOCALAPPDATA%\DCS Map Viewer` when that folder is not writable (`DCS_VIEWER_HOME` overrides):
`config.json` (DCS folder, magnetic variation date per map), `presets\` (written from the exe when missing),
`data\<Map>\` (extracted airfields, `manifest.json` with the stamp of terrain files / code / preset, `overlay.json`
for the airfield layer), `cache\<Map>\` (`svg\` sheets without variation, `thumb\` previews, `reports\fingerprints.json` with the reference point per airfield).

**Magnetic variation in the viewer:** sheets are drawn once without it (`Job.viewer`, `Chart.deferred`): the course numbers of GND P1 are placeholders `{{CRS:<grid heading>}}` and its north arrow `<!--NA:x:y-->`; `output::apply_var` sets in the variation of the chosen year when a sheet is shown or saved. PAR sheets get a north arrow without variation (`north_arrow_tn`). The check mode (`viewer: false`) still draws like the generator.

## Checks against the Python reference

Build the crates first (`cargo build --release` in `crates/dcs-core` and `crates/dcs-charts`). Use the sample
(`tools/compare_sample.json`, 15 airfields of all maps), not full runs, except at the end of a larger step.

| Command | Checks |
|---|---|
| `python tools/check_core.py` | dcs-core readers against the Python readers |
| `python tools/check_select.py` | selection and naming (`select.rs`) |
| `python tools/check_gnd.py` | every sheet of the sample (GND, hold, PAR) against `preview/_ref` of the generator: SVG bytes, PNG pixels |
| `python tools/compare_engines.py render/compare` | extraction: reference set `preview/_ref` (Python), Rust set, comparison |

## Release

`cargo build --release` in `src-tauri`, then copy `target/release/dcs-map-viewer.exe` into `dist/DCS Map Viewer/`
next to `Liesmich.txt` (German user notes). The folder must not contain test data when it is passed on.
