# DCS Map Viewer

Local 2D map viewer for DCS World terrains, rendered live from the installed terrain files (read-only).
A [Tauri 2](https://tauri.app) app: Rust backend, Leaflet frontend. Nothing is published or uploaded.

## Run

Needs Rust, Node.js and a local DCS World installation.

```powershell
cd viewer
npm install          # Tauri CLI and Leaflet (copied to src/vendor)
npm run dev          # build and start
```

The DCS installation is found automatically (config, `DCS_TERRAINS`, registry, usual folders) and can be set under *Einstellungen*.

**Data folder** (shown under *Einstellungen*): next to the exe, or `%LOCALAPPDATA%\DCS Map Viewer` when that folder is not writable (`DCS_VIEWER_HOME` overrides it). It holds `config.json` (DCS folder, date per map), `presets\` (shipped in the exe, written when missing, editable), `data\<Map>\` (extracted airfields) and `cache\<Map>\` (sheets: `png\`, `svg\`, `reportsingerprints.json`).

## How it works

- `src-tauri/src/surface.rs`: reads the ground mesh `surface/<Map>.surface5` (port of `extract/surface5_reader.py`).
- `src-tauri/src/projection.rs`: DCS grid ↔ lat/lon, fitted on `beacons.lua` (port of `extract/projection.py`).
- `src-tauri/src/render.rs`: renders 256 px tiles live. Base styles `landuse`, `memap`, `topo` (hypsometric tint, contours), `chart`: colour from the TRITYPE bits (table in `AGENTS.md`) times hillshade. Overlays: vector layers of the ME map, drawn with tiny-skia.
- `src-tauri/src/sup5.rs`: reads `map/<Map>.sup5` into layers (roads, rail, water, towns, borders, power, mgrs, lines); per-map corrections from `me_map_layers` in `presets/<Map>.json`. native down to 0.25 m/px (zoom 15); triangles are rasterised at every zoom, so edges stay sharp.
- Tiles are served on the custom protocol `tile://localhost/<map>/<layer>/<z>/<x>/<y>.png` (`<layer>` = style or overlay) (`http://tile.localhost/…` on Windows).
- `src/`: plain HTML/JS, no bundler. Leaflet uses a simple CRS in DCS metres (lat = x north, lng = z east).

The file formats are documented in the repository's `AGENTS.md`. The Rust readers must stay in line with the Python readers in `extract/`.

## Features

- Map selection (every terrain with a `surface5`), live terrain tiles in four styles.
- Toggleable layers (remembered): ME map layers, place names (`towns.lua`), navaids (`beacons.lua`, without ILS/PRMG).
- Airfields from `AirfieldsTaxiways/*.rn5` (centre of the runway edges), names and codes from `presets/<Map>.json`, symbols as on the general map (plus grass strips and heliports); code from zoom 6, name from zoom 9, runway designators from zoom 11. Click: info box with elevation, runways, frequencies and chart sheets (from the chart generator's `data/` and `reports/`, where extracted).
- Search (Ctrl+F): airfields by name, ICAO code or internal name, and place names; jumps there.
- **Airfield layer** (*Flugplatzgrafik*, as on the charts): runways black (grass green, dashed) from zoom 9, designators and taxiways from 11, buildings from 12, stand numbers at the stand from 13. It comes from the extracted data: when a map is opened, every airfield is extracted once in the background (progress bar with remaining time; `data\<Map>\manifest.json` keeps a stamp of the terrain files, code and preset, a change extracts again), `data\<Map>\overlay.json` holds the drawn geometry.
- Charts: the info box (one airfield; sheets already in the cache are shown at once) and the sheet menu (*Blätter erstellen*, several airfields) draw unnumbered sheets in Rust (dcs-charts) into `cache\<Map>\` (fingerprints: unchanged airfields are not drawn again), with a sheet viewer with paging (← →) and *Speichern unter …* (PNG, optionally SVG). Both show the reference date of the magnetic variation of the map (default: `mission_date` of the preset; stored per map in `config.json`). `DCS_CHARTS_ENGINE=python` runs `build_charts.py --preview` instead (development).
- Cursor position as lat/lon and DCS x/z.
- Measure (M): distance in km and NM, true bearing.

Planned: airfields and buildings, rendering charts from the viewer, CLI commands for agents (`viewer.exe render-area|sample|charts`), tile cache.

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
