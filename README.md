# DCS Map Viewer

**English** · [Deutsch](README.de.md) · [Changelog](CHANGELOG.md)

A map of every DCS World terrain installed on your computer, with ready-made aerodrome charts for every airfield,
for your kneeboard or for printing.

The viewer reads the terrain files of your own DCS installation. It needs no internet connection, no DCS mission
and no extra tools, and it changes nothing in DCS. DCS does not need to be running.

## What it can do

**Browse the maps**
- Every installed terrain, in four looks: land use, Mission Editor map, topographic map with contour lines, and
  chart style.
- **Satellite** view for terrains with supported colour clipmaps or virtual textures: DCS's own ground textures, selected by zoom,
  with coarser imagery filling gaps and land use where no imagery is available. Streets and roof patterns may
  already be part of the texture. At zooms 8–10, simplified roads, railways, forests, airfield pavement and
  settlement areas derived from building placements are drawn on top. From zoom 11, roads, railways,
   individual buildings, trees and forests are drawn in more detail.
   Supported road and rail bridges use their original textured models instead of roof rectangles.
   Supported modern and legacy runways and taxiways use original DCS material textures,
   with native close-ups through zoom 21. Other airfields retain the simplified rendering. Water effects
  are not included, and the settlement overlay is hidden here.
   Default-season textures are used; on Caucasus these are the summer virtual textures.
- **Vector terrain**: land-use colours and subtle terrain shading instead of satellite ground textures, with the
  same zoom-dependent scenery as Satellite. Available even on terrains without supported satellite imagery.
- Layers you can switch on and off: roads, railways, water, borders, power lines, MGRS grid, place names, navaids.
- The airfields as symbols, as on a general map. Closer in, the airfield itself appears: runways with their
  designators, taxiways, buildings and the parking stand numbers.
- Hover over an airfield for its name, elevation, runways and frequencies. Click it for the info box with its
  charts.
- Search (Ctrl+F) by name, ICAO code or place name.
- Interface in English or German (*Settings*), switched at once; by default the Windows language.
- Cursor position as latitude/longitude and DCS coordinates. Measure (M) distances in km and NM, with the bearing.

**Aerodrome charts**
- For every airfield, in the style of the official DCS charts: an aerodrome chart (GND) with taxiways, holding
  points, runway courses and declared distances, plus parking position sheets (PAR) with every stand number.
- Choose the year: the magnetic variation and the magnetic runway courses follow it, as in a DCS mission of
  that date.
- Filter by airfield type (airports, grass strips, heliports …).
- Click a chart thumbnail in the airfield info box or left-hand selection panel to edit it. Browse with **‹ / ›**;
  from the selection panel the buttons cover all checked airfields. Drag the sheet to pan and click the zoom
  percentage to fit the whole sheet.
  On GND, the coordinate table can be shown only when holding-point markers are visible.
  With the table hidden, the airfield is recentered and enlarged where the map frame allows.
  On PAR, add, rename or remove apron labels, or move or hide a label on an individual sheet.
  In manual PAR mode the automatic stand table is hidden and the map uses the freed space.
  Overview sheets with insets keep their layout so existing labels stay aligned.
  Changes save automatically and apply to previews and exports. **Reset** restores automatic PAR labeling.
- **Export** one airfield or many at once as PNG, SVG or PDF. A PDF of a whole map starts with an overview page,
  and every airfield on it links to its charts.

The charts are drawn in the background the first time you open a map. A progress bar shows how far it has got.
After that they are available immediately. Editing labels does not require extracting the airfield again.

## Getting started

1. Unpack the folder and start `dcs-map-viewer.exe`.
2. The viewer finds your DCS installation by itself. If not, set it under *Einstellungen*.
3. Pick a map. The first opening takes a while (the airfields are read and the charts drawn); later openings are
   quick.

The viewer keeps its data (settings, chart customizations, extracted airfields, drawn charts) next to the exe, or in
`%LOCALAPPDATA%\DCS Map Viewer` if that folder is not writable. *Einstellungen* shows where, and lets you move it.

## Command line

The viewer can also open straight at a place:

```
dcs-map-viewer.exe --map GermanyColdWar --ll 53.630,9.988 --zoom 12 --style memap --layers water,roads,borders,navaids
```

| Option | Meaning |
|---|---|
| `--map` | terrain folder name |
| `--ll <lat>,<lon>` or `--center <x>,<z>` | map centre (latitude/longitude or DCS coordinates in metres) |
| `--zoom <n>` | zoom level, 0 = 8192 m/px … 15 = 0.25 m/px |
| `--style` | `landuse`, `memap`, `topo`, `chart`, `vectorsat`, `satellite` (when available) |
| `--layers` | comma list: `water`, `towns`, `power`, `rail`, `roads`, `borders`, `mgrs`, `lines`, `placenames`, `navaids` |

## Running on Ubuntu

The native Linux viewer reads the Windows DCS installation directly. On WSL it searches
`/mnt/c/Programme/DCS World` automatically; other paths can be set in *Settings*.
The DCS installation is not modified. Viewer data defaults to `$XDG_DATA_HOME/dcs-map-viewer`
or `~/.local/share/dcs-map-viewer`. WSL requires a graphical environment such as WSLg.

With Rust and Node.js installed:

```sh
sudo apt update
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev xdg-utils
npm ci
npm run dev
```

`npm run build` creates the release executable `src-tauri/target/release/dcs-map-viewer`.
Use `npm run build -- --bundles deb` to also create a Debian package.
Each release build through npm gets a new version (`YYYY.MMDD.build`, using the UTC date and a local counter),
so the package can upgrade an earlier build. Keep `.build-version/` between builds.

## Building from source on Windows

Needs Rust and Node.js:

```powershell
npm install
npm run dev
```

Use `npm run build` for a versioned Windows release.

Developer notes are in `AGENTS.md`, open points in `TODO.md`.
