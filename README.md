# DCS Map Viewer

Local 2D map viewer for DCS World terrains, rendered live from the installed terrain files (read-only).
A [Tauri 2](https://tauri.app) app: Rust backend, Leaflet frontend. Nothing is published or uploaded.
A project of its own: it needs nothing from the separate Python chart generator (see `AGENTS.md`).

## Run

Needs Rust, Node.js and a local DCS World installation.

```powershell
npm install          # Tauri CLI and Leaflet (copied to src/vendor)
npm run dev          # build and start
```

The DCS installation is found automatically (config, `DCS_TERRAINS`, registry, usual folders) and can be set under *Einstellungen*.

**Data folder** (shown under *Einstellungen*): next to the exe, or `%LOCALAPPDATA%\DCS Map Viewer` when that folder is not writable (`DCS_VIEWER_HOME` overrides it). It holds `config.json` (DCS folder, date per map), `presets\` (shipped in the exe, written when missing, editable), `data\<Map>\` (extracted airfields) and `cache\<Map>\` (sheets: `png\`, `svg\`, `reports\fingerprints.json`).

## How it works

- `src-tauri/src/surface.rs`: reads the ground mesh `surface/<Map>.surface5` (port of `extract/surface5_reader.py`).
- `src-tauri/src/projection.rs`: DCS grid ↔ lat/lon, fitted on `beacons.lua` (port of `extract/projection.py`).
- `src-tauri/src/render.rs`: renders 256 px tiles live. Base styles `landuse`, `memap`, `topo` (hypsometric tint, contours), `chart`: colour from the TRITYPE bits (table in `AGENTS.md`) times hillshade. Overlays: vector layers of the ME map, drawn with tiny-skia.
- `src-tauri/src/sup5.rs`: reads `map/<Map>.sup5` into layers (roads, rail, water, towns, borders, power, mgrs, lines); per-map corrections from `me_map_layers` in the preset. native down to 0.25 m/px (zoom 15); triangles are rasterised at every zoom, so edges stay sharp.
- Tiles are served on the custom protocol `tile://localhost/<map>/<layer>/<z>/<x>/<y>.png` (`<layer>` = style or overlay) (`http://tile.localhost/…` on Windows).
- `src/`: plain HTML/JS, no bundler. Leaflet uses a simple CRS in DCS metres (lat = x north, lng = z east).

The DCS readers are in `crates/dcs-core`, the chart generator in `crates/dcs-charts`. The file formats are documented in the `AGENTS.md` of the Python chart generator (separate repository, `DCS_GENERATOR`); the Rust readers must read them like the Python reference.

## Features

- Map selection (every terrain with a `surface5`), live terrain tiles in four styles.
- Toggleable layers (remembered): ME map layers, place names (`towns.lua`), navaids (`beacons.lua`, without ILS/PRMG).
- Airfields from `AirfieldsTaxiways/*.rn5` (centre of the runway edges), names and codes from the preset (`presets/<Map>.json`, built into the exe), symbols as on the general map (plus grass strips and heliports); code from zoom 6, name from zoom 9, runway designators from zoom 11. Hover: name, elevation, runways and frequencies; click: info box with chart generation.
- Search (Ctrl+F): dropdown of every airfield, filtered while typing (name, ICAO code, internal name, place names); jumps there.
- **Airfield layer** (*Flugplatzgrafik*, as on the charts): runways black (grass green, dashed) from zoom 9, designators and taxiways from 11, buildings from 12, stand numbers at the stand from 13. It comes from the extracted data: when a map is opened, every airfield is extracted once in the background (progress bar with remaining time; `data\<Map>\manifest.json` keeps a stamp of the terrain files, code and preset, a change extracts again), `data\<Map>\overlay.json` holds the drawn geometry.
- Header: second row with the **year of the magnetic variation** (dropdown, preset year on top; stored per map in `config.json`) and the **airfield types** (filter for the whole map: symbols, airfield layer, search, export list). **⤓ Export …** (right) opens the export window, **Einstellungen**: DCS folder and data folder (noted in `DCS Map Viewer.ini` next to the exe or in `%LOCALAPPDATA%`; existing data can be taken along; the viewer restarts).
- Charts: after the extraction, every sheet of the map is drawn once in the background (second part of the progress bar; again only for missing or outdated sheets, fingerprints), **without magnetic variation**: cache `cache\<Map>\svg\*.svgz` (gzip), `thumb\` (PNG previews), `reports\fingerprints.json`; names `<name>[_<code>]_<GND|PAR>_P<n>`. No "generate" step: the info box and the export window (several airfields, grouped preview, height adjustable with the grip) show the sheets at once; airfields not drawn yet are moved ahead. The variation of the chosen year is set in when a sheet is shown or exported (GND P1: course numbers, north arrow with MN and `VAR`; PAR: north arrow without variation). *Exportieren …*: the Windows save dialog with PNG (resvg, 2x), SVG, PDF (vector, bookmarks): from the info box one PDF type, from the export window PDF per airfield or in one file (`<Map>_<year>.pdf`, overview page first: the whole map in chart style, made once per map, the airfields of the PDF linked to their pages, tooltip "Name CODE"). Progress dialog with cancel; afterwards a single PDF opens, otherwise the Explorer shows the folder. Saved names: `<name>[_<code>]_<year>_P<n>_<GND|PAR>` (page order).
- Cursor position as lat/lon and DCS x/z.
- Measure (M): distance in km and NM, true bearing.

Planned: see `TODO.md`.

## Command line

```
dcs-map-viewer.exe --map GermanyColdWar --ll 53.630,9.988 --zoom 12 --style memap --layers water,roads,borders,navaids
```

| Option | Meaning |
|---|---|
| `--map` | terrain folder name |
| `--ll <lat>,<lon>` or `--center <x>,<z>` | map centre (WGS84 or DCS grid metres) |
| `--zoom <n>` | zoom level, 0 = 8192 m/px … 15 = 0.25 m/px |
| `--style` | `landuse`, `memap`, `topo`, `chart` |
| `--layers` | comma list: `water`, `towns`, `power`, `rail`, `roads`, `borders`, `mgrs`, `lines`, `placenames`, `navaids` |
