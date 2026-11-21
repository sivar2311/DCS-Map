# AGENTS.md: DCS Map Viewer (guide for AI coding agents)

The DCS Map Viewer is a project of its own: a Windows app (Tauri 2, Rust backend, Leaflet frontend) that shows the
terrains of a local DCS World installation and draws aerodrome charts (GND / PAR) for any airfield. It is meant to be
handed to other users as a single exe: no Python, no DCS script, no extracted DCS data in the package.

Read this file and `README.md` before you change anything. Plans and decisions: `docs/rust-port-plan.md`,
`docs/architecture-review.md`. Open points: `TODO.md`.

## Relation to the chart generator

The folder above `viewer/` holds the **Python chart generator** (`build_charts.py`, `extract/`, `render/`, its own
`AGENTS.md`). It produces the published kneeboard chart sets and is the **reference** for this port.

- **Never change the generator** from viewer work (owner, 2026-11-20). The viewer reads nothing from it at run time
  and builds without it.
- Only the check tools in `tools/` use it, read-only, to compare the Rust port with the Python reference
  (generator folder: `DCS_GENERATOR`, default the parent of `viewer/`).
- A chart rule that changes in the generator is ported here afterwards and checked with the tools below.
  The file formats of DCS (surface5, sup5, scn5, rn4/rn5, Lua tables, TRITYPE bits) are documented in the generator's
  `AGENTS.md`; the Rust readers must read them the same way.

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
| `python viewer/tools/check_core.py` | dcs-core readers against the Python readers |
| `python viewer/tools/check_select.py` | selection and naming (`select.rs`) |
| `python viewer/tools/check_gnd.py` | every sheet of the sample (GND, hold, PAR) against `preview/_ref` of the generator: SVG bytes, PNG pixels |
| `python viewer/tools/compare_engines.py render/compare` | extraction: reference set `preview/_ref` (Python), Rust set, comparison |

## Release

`cargo build --release` in `src-tauri`, then copy `target/release/dcs-map-viewer.exe` into `../dist/DCS Map Viewer/`
next to `Liesmich.txt` (German user notes). The folder must not contain test data when it is passed on.
