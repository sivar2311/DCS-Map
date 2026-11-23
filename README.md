# DCS Map Viewer

**English** · [Deutsch](README.de.md)

A map of every DCS World terrain installed on your computer, with ready-made aerodrome charts for every airfield,
for your kneeboard or for printing.

The viewer reads the terrain files of your own DCS installation. It needs no internet connection, no DCS mission
and no extra tools, and it changes nothing in DCS. DCS does not need to be running.

## What it can do

**Browse the maps**
- Every installed terrain, in four looks: land use, Mission Editor map, topographic map with contour lines, and
  chart style.
- **Satellite** view for terrains with supported colour clipmaps: DCS's own ground textures, selected by zoom,
  with coarser imagery filling gaps and land use where no imagery is available. Streets and roof patterns may
  already be part of the texture. From zoom 11 the roads, railways, buildings, trees and forests are drawn on
  top, and the airfields from DCS's own runway geometry (asphalt texture, markings and tyre marks; the
  markings in a uniform colour), similar to the Mission Editor; water effects are not included. The settlement areas of the map layers are hidden here.
- **DCS satellite**: the same DCS ground imagery without the drawn scenery. It is meant to show only what DCS
  itself renders and gains more DCS layers over time; today it shows the ground textures alone. The default-season textures are used. Existing overlays can be toggled on top;
  turn off the water, road and airfield graphics layers to inspect the ground texture itself.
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
- **Export** one airfield or many at once as PNG, SVG or PDF. A PDF of a whole map starts with an overview page,
  and every airfield on it links to its charts.

The charts are drawn in the background the first time you open a map. A progress bar shows how far it has got.
After that they are there immediately, and only drawn again after a DCS update.

## Getting started

1. Unpack the folder and start `dcs-map-viewer.exe`.
2. The viewer finds your DCS installation by itself. If not, set it under *Einstellungen*.
3. Pick a map. The first opening takes a while (the airfields are read and the charts drawn); later openings are
   quick.

The viewer keeps its data (settings, extracted airfields, drawn charts) next to the exe, or in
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
| `--style` | `landuse`, `memap`, `topo`, `chart`, `satellite`, `dcssat` (when available) |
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

## Building from source on Windows

Needs Rust and Node.js:

```powershell
npm install
npm run dev
```

Developer notes are in `AGENTS.md`, open points in `TODO.md`.
