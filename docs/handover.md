# Handover: satellite views (state 2026-11-23)

For the next agent. Read `AGENTS.md` first; this page covers the satellite work of 2026-11-22/23
(Windows sessions after the Ubuntu sessions). Details of formats: `docs/clipmaps.md`,
`docs/airfield-surfaces.md`. Owner decisions are quoted where they set direction.

## Two satellite styles (owner decision)

> "Satellit (bleibt wie es jetzt ist, gemischt Pixel und Vektorgrafiken), und DCS-Satellit in der wir
> versuchen DCS getreu die Karte zu zeichnen."

| Style | Key | What it draws | Code |
|---|---|---|---|
| *Satellit* | `satellite` | DCS colour clipmaps + from zoom 11 drawn scenery: roads/rail (rn4), buildings and single trees (scn5), forests (surface5 bit 1024, generated crowns), airfields from DCS runway blocks (`runway5.rs`: asphalt texture planar, markings / tyre marks in fixed colours; owner: "C wäre etwas für die andere Satellitenansicht"), fallback pavement + rn5 bands | `src-tauri/src/satellite.rs`, `scenery.rs`, `render.rs` (`pavement_path`, `forest_path`) |
| *DCS-Satellit* | `dcssat` | DCS ground imagery only, for now. Target: the visible **Mission Editor SAT view** in the owner's screenshots, not an imagery-only view as the finished result. Use DCS data; don't promote the approximate scenery renderer to this style. | `lib.rs` tile handler (`layer == "dcssat"` skips `scenery`) |

Both styles also support Caucasus via `VirtualTextures/colortexture.vti` and
`LandTexturesSummer.zip`. Batumi was verified at zoom 8 (ground imagery) and
zoom 11 (with scenery), both without coverage gaps in the sampled area. See
[clipmaps.md](clipmaps.md) for the index, coordinates and source selection.

Both hide the `towns` overlay (orange settlement fill) in `src/main.js`. In `satellite` from zoom 11 the
frontend's airfield layer (*Flugplatzgrafik*) leaves out its black runways, taxiway lines and buildings, so
the tiles' own pavement is visible (`satDetail` in `drawAirfields`); designators and stand numbers stay.

## Done and committed (2026-11-22)

- `crates/dcs-core/src/rn4.rs`: road/rail network reader (marker scan, 1.6 M edges in ~1.5 s).
- `Scene::query_idx` (scn5) for fast tile queries.
- Building rule: size rule + (reaches below ground **or** chart building name `dcs_charts::extract::building_rx`).
  Owner report that led to it: static aircraft were drawn as buildings at EDDH stands.
- Status bar shows the zoom level (`map.zoom`), stand numbers from zoom 12 on all higher zooms; airfields are
  tested against their whole box, not only the centre (they vanished from zoom 14).
- Bug fixed on the way: `setStyle` called `applyLayers` before the map had a view → the whole app broke
  (guard `map._loaded`). Keep that guard.

## In progress: DCS-faithful runways (`dcssat`)

See [the SAT layer plan](dcssat-layer-plan.md) for the full roadmap and visual
acceptance criteria.

The EDDH offline probe draws original pavement, markings and tyre marks using
resolved material bindings and U/V matrices. It was compared with the Mission
Editor screenshot `...164346`; the app still shows only ground imagery in
`dcssat`. See [airfield-surfaces.md](airfield-surfaces.md) for the verified format,
reproduction and remaining work. The modern Rust table reader works without
fixed offsets on GermanyColdWar and Syria; Caucasus needs a separate legacy
runway path. Verify masking and blending, then integrate the validated pass.

## How to check visually

The owner's SAT screenshots are the acceptance reference. `Screen_261122_164323.jpg`
shows the overview, `...164334` through `...164343` the Hamburg approach, and
`...164346`, `...164348`, `...164352` progressively closer views of EDDH runway 05.
On `...164346`, ground-only tiles retain the vegetation and track patterns but
lack the finished pavement, runway markings, and rendered buildings shown in DCS.
The approximate `satellite` preview adds them with visibly different roof colours
and simplified pavement, so it is not a substitute for the reference.
`RasterCharts/rasterCharts.zip` is not a SAT shortcut: a decoded GermanyColdWar
sample is a cartographic chart with printed text and contours.

Use `tools/research/compare_dcs_sat.py` to align a screenshot to a preview by
three or more shared landmarks and generate a side-by-side reference, preview
and difference image. Select a crop excluding the Mission Editor UI and reuse
the same landmark coordinates across candidates. Check the reported landmark
residual before interpreting pixel differences; screenshots are JPEGs and can
include UI and mission overlays.

`satellite_preview` renders tiles without the webview (with scenery; `NO_SCENERY=1` for bare ground):

```sh
cargo run --release --manifest-path src-tauri/Cargo.toml --example satellite_preview -- \
  "C:/Program Files/DCS World/Mods/terrains/GermanyColdWar" scratch/eddh_z13.png 13 -2711 244 6
```

Tile numbers: zoom z has `8192 / 2^z` m per pixel and 256-px tiles; `tx = floor(z_east / tile_m)`,
`ty = floor(-x_north / tile_m)`. Reference views at EDDH: zoom 12 `-1358 122`, zoom 13 `-2711 244`, zoom 14
apron `-5395 489`. The owner's ME screenshots are in `C:\Users\boris\Saved Games\DCS\ScreenShots` (EDDH,
ME cursor X -63317 Z -692857). `scratch/` is ignored by git.

Model and network probes: `crates/dcs-core/examples/scnbox.rs` (models in a box, `big` = building-size only),
`scnmodels.rs` (ground-standing models passing the size rule), `rn4stat.rs` (edge counts per type).

## Practical notes

- Release build: `cargo build --release` in `src-tauri`, copy the exe to `dist/DCS Map Viewer/` (stop the
  running viewer first; the exe is locked). The frontend is embedded at build time.
- Commits are GPG-signed (Gpg4win, `C:\Program Files (x86)\GnuPG`). If signing fails with "keyboxd",
  start it: `& "C:\Program Files (x86)\GnuPG\bin\gpgconf.exe" --launch keyboxd` (and `gpg-agent`).
- Only checked on GermanyColdWar around Hamburg; other maps untested for rn4 layout, the building rule and
  the 0.7 runway-core factor.
