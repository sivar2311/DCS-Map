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
| *DCS-Satellit* | `dcssat` | the clipmap ground only, for now. Goal: only what DCS renders, from DCS data (textures), **no vector imitations, no viewer-chosen colours** (owner 2026-11-23: "In der DCS Satelitenansicht möchte ich die echte Ansicht haben"); a layer is added only when its texture and U/V mapping are proven | `lib.rs` tile handler (`layer == "dcssat"` skips `scenery`) |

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

## In progress: DCS-faithful runways (`dcssat`) — state 2026-11-23

Nothing of this is drawn in the app yet; `dcssat` still shows the clipmap ground only. Evidence and every
tried approach: `docs/airfield-surfaces.md` (sections by date); probes: `tools/research/` (README lists them;
most need `mpoffs.pkl` / `params.npz`, built by `surface5_param_index.py` / `surface5_param_global.py`, run
from a scratch folder).

### Established

1. `surface/<Map>.onlay.sup4` is **radar points** (`RadarPointsOnlay5.1`), not runway surfaces. Ignore it.
2. The runway surfaces are blocks of `surface/<Map>.surface5`: `Runway5.1` (pavement), `RunwayOnlay5.1`
   (markings), `OnlayMarks5.1` (tyre marks), next to `Land`, `Splatmap5.1`, `Lake5.1`, `River`, `Sea5.1` …
   A block's field descriptors precede its category name (grammar of `surface.rs::descriptors_all`).
   After the category: `str category, str name, u32 0, u32 material index, u32 ?, u16 ?, f32[6] local box`;
   the block translation is the matrix before it. EDDH: 4 `Runway5.1` blocks (materials 377/378) at
   (-61440, 0, -692224), 5 `RunwayOnlay5.1` (materials 0/1), 2 `OnlayMarks5.1` (136).
3. **surface5 material table** (385 entries, `surface5_materials.py`): `Runway5.1` materials name the
   airfield texture `overlayTexture <airfield>.bmp` (`vfsTextures/Airfields.zip`); `hamburg.bmp` is the
   pavement plan of EDDH (fit: 39.75°, ≈ 3.65 m/px), an automapped opacity mask.
   (`surface/<Map>.tile` is only a material template file, not the map's table.)
4. **surface5 material-parameter table** at the end of the header (398,387 entries: `u32 2`, f64 4×4,
   f64[6], props `minU/maxU/minV/maxV`), referenced per vertex by `materialParamsIndex`.
5. **Export definitions: `misc/materials.lma.lua`** (plain Lua, the key document). `Runway5.1`: textures from
   texture arrays `!fabric`, `!fabric.nm`, `!fabric.mr`, `!cracksMask`, `!dirtMask` (list files like
   `Fabric.zip/!fabric.lua`), `overlayTexture` unique; streams `baseIndex`, `parametricUVW/Tangent/Binormal`,
   five **UV manifolds** `fabric`, `cracksMask`, `decal`, `dirtMask`, `overlay` (INT1 each), `borderUV`
   (FLOAT2, `invertV`, for `APPLY_AUTOMAPPED_OPACITY/DIFFUSE`). `RunwayOnlay5.1`: `P`, `N`,
   `parametricUVW…`, manifolds `fabricUV`, `fabricNormalUV`, `specularUV`, palette props (`paletteV/U`,
   `baseColor`). `OnlayMarks5.1`: `fabricTexCoord`, `cracksMaskTexCoord`. `MeshAssetManifold5`: `xyz2uvw`
   (FLOAT16 = a 4×4), `tangent`, `binormal` — i.e. the parameter entries are UV manifolds (xyz → uvw).
6. **Asset library `misc/assets.assets`** (`lAssetFile2.0`, 3,141 assets; `assets_dump.py`): e.g.
   `asphalt_crack_01` (category `AirfieldDecals`, material `asphalt_cracks_material`), runway markings
   `vpp_marking1/2`, `markingLetters`, `markingRunway`, `markingTaxiway`, `taxiways`, `taxiwayStands`,
   `runwayPoints`, `skidMarks`. Each asset has meshes with `parametricUVW`, `materialManifold[0..7]`,
   `materialParamsIndex`, U/V bounds. The 3,467-name catalogue before the surface5 material table is the
   same asset name list (`surface5_decal_names.py`).
7. **Textures** (`vfsTextures/`): `Fabric.zip` (`fabric.afb_asphalt*`, `fabric.afb_concrete*`, marking trim
   sheet `fabric.afb_marking*.tif.dds`, `fabric.afb_tire_tracks`, `!fabric.lua` = array order),
   `Fabric.nm/.mr/.si.zip`, `Palettes.zip/fabricpalette.tif` (32×50 colour palette, mostly buildings),
   `Airfields.zip`. All DDS decode with Pillow (DXT); Rust has BC3 in `clipmap.rs`.
8. **Reader in Rust** (2026-11-23): `crates/dcs-core/src/runway5.rs` (blocks, triangles; descriptors between
   the previous category record and the block's own) and `vfs.rs` (ZIP member, DXT5 DDS). Used by the
   `satellite` style only. Example `runway5stat` lists blocks near a point.
9. **Visual test** (`surface5_render_test.py`): planar `fabric.afb_asphalt` on the `Runway5.1` triangles
   looks plausible; `RunwayOnlay5.1` geometry sits exactly on the ME's threshold / touchdown / stand
   markings; `OnlayMarks5.1` follow the taxiway centre lines. Texture choice and U/V of the decals are wrong.

### Open, in order

- **Important (2026-11-23 late)**: in every test the mapped vertices fall outside the entries'
  `minU…maxV` bounds, even where the picture looks right (tyre marks), so the bounds are probably not the
  vertex U/V range and must not be used as the success criterion. Judge candidate rules visually.
  `assets.assets` has its own parameter table (8,791 entries) used by the asset meshes
  (`materialManifold[k]` = entry index per face-vertex, e.g. 6357 for `asphalt_crack_01`).
- **U/V manifolds**: how a vertex gets its manifold entries and how an entry maps the vertex. Tested and
  *not* working: row/column/inverse products with local, world or flattened positions; whole-table search;
  `borderUV` as input; "materialParamsIndex + k for manifold k" (`surface5_manifolds.py`: the steps between
  distinct indices vary 1…17, the products miss the bounds). Next ideas: the manifold count / layout per
  material from `materials.lma.lua` (preexport `parametricUVW`, `OffsetMapChannelIfNo`), the asset meshes in
  `assets.assets` (their own `materialManifold[k]` streams show how many INT1 per vertex are exported), and
  whether `parametricUVW` of `Runway5.1` equals the `Land` positions via `baseIndex`.
- **Texture per decal**: not in the entry (W translation is no slice, extras are zero), not in the block
  material (0/1 only), not in `assetIndex` (belongs to another block). Candidates: source asset materials
  in `assets.assets`, the pre-processors `paletteVRunway51` / `baseColorRunway51` of `materials.lma.lua`.
- **Block delimiting**: the descriptor range between two category names can hold several blocks' fields;
  a reader needs a proper block boundary (matrix + field count) before anything is drawn.
- Then a Rust reader in `dcs-core` and drawing in the `dcssat` tiles; compare with the ME screenshots.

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
