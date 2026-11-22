# Handover: satellite views (state 2026-11-22)

For the next agent. Read `AGENTS.md` first; this page only covers the satellite work of 2026-11-22
(Windows session after the Ubuntu sessions). Details of formats: `docs/clipmaps.md`,
`docs/airfield-surfaces.md`. Owner decisions are quoted where they set direction.

## Two satellite styles (owner decision)

> "Satellit (bleibt wie es jetzt ist, gemischt Pixel und Vektorgrafiken), und DCS-Satellit in der wir
> versuchen DCS getreu die Karte zu zeichnen."

| Style | Key | What it draws | Code |
|---|---|---|---|
| *Satellit* | `satellite` | DCS colour clipmaps + from zoom 11 drawn scenery: roads/rail (rn4), buildings and single trees (scn5), forests (surface5 bit 1024, generated crowns), pavement (bit 32) with rn5 runways/taxiways (centre lines, threshold bars) | `src-tauri/src/satellite.rs`, `scenery.rs`, `render.rs` (`pavement_path`, `forest_path`) |
| *DCS-Satellit* | `dcssat` | the clipmap ground only, for now. Goal: only what DCS renders, from DCS data (textures), **no vector imitations** | `lib.rs` tile handler (`layer == "dcssat"` skips `scenery`) |

Both hide the `towns` overlay (orange settlement fill) in `src/main.js`. In `satellite` from zoom 11 the
frontend's airfield layer (*Flugplatzgrafik*) leaves out its black runways, taxiway lines and buildings, so
the tiles' own pavement is visible (`satDetail` in `drawAirfields`); designators and stand numbers stay.

## Done and committed today

- `crates/dcs-core/src/rn4.rs`: road/rail network reader (marker scan, 1.6 M edges in ~1.5 s).
- `Scene::query_idx` (scn5) for fast tile queries.
- Building rule: size rule + (reaches below ground **or** chart building name `dcs_charts::extract::building_rx`).
  Owner report that led to it: static aircraft were drawn as buildings at EDDH stands.
- Status bar shows the zoom level (`map.zoom`), stand numbers from zoom 12 on all higher zooms; airfields are
  tested against their whole box, not only the centre (they vanished from zoom 14).
- Bug fixed on the way: `setStyle` called `applyLayers` before the map had a view → the whole app broke
  (guard `map._loaded`). Keep that guard.

## Paused: DCS-faithful runways (`dcssat`)

What is established (evidence in `docs/airfield-surfaces.md`, probes in `tools/research/`):

1. `surface/<Map>.onlay.sup4` = **radar points** (`RadarPointsOnlay5.1`), not runway surfaces. Ignore it for
   drawing. Earlier notes that treated it as the overlay geometry are superseded.
2. Runway surfaces are blocks of `surface/<Map>.surface5`: `Runway5.1`, `RunwayOnlay5.1`, `OnlayMarks5.1`
   (also `Splatmap5.1` for roads/rail/crossings/beaches, `Lake5.1`, `River`, `Sea5.1`). A block's field
   descriptors precede its category name (same grammar as sup5 / `surface.rs::descriptors_all`).
3. `Runway5.1` fields: `baseIndex` (vertices of the preceding `Land` block), `parametricUVW` (f32×3),
   `parametricTangent`, `parametricBinormal`, sometimes `borderUV`, `materialParamsIndex` (per vertex), `TRI`.
4. Materials/textures per block type: `surface/<Map>.tile` (`landscape5::SurfaceTile`), e.g. `RunwayOnlay5.1
   Runway` with `fabricPalette.tif`, markings `airfieldtaxiways.bmp`, `rwy_point_*.bmp`, `stand_*.bmp`
   (`vfsTextures/TaxiwaysTextures.zip`), splat materials with blend/mask/normal/palette textures.
5. Material-parameter table at the end of the surface5 header (398,387 entries; `u32 2`, f64 4×4, f64[6],
   string props `minU/maxU/minV/maxV`).

Open (the next concrete steps):

- How `materialParamsIndex` entries map `parametricUVW` to U/V: the obvious row-vector product does not land
  in the entry bounds (see the table section of `docs/airfield-surfaces.md`). Try: other input frames
  (Land vertex positions via `baseIndex`, block matrix), column-major product, and whether these entries are
  only the crack/dirt mask frames (texture lists `!cracksmask`, `!dirtmask` precede the table).
- Which `.tile` material a block uses (index after the category name?).
- Decode the DDS/BMP textures from the zips (DXT decoding exists in `clipmap.rs` for BC3).
- Then draw `Runway5.1` / `RunwayOnlay5.1` triangles textured in `dcssat`, compare with the ME.

## How to check visually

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
