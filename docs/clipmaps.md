# Colour clipmaps: verified layout and viewer integration

2026-11-22. DCS data is read-only. No DCS textures are distributed with the viewer.

## Evidence and corrections

The owner confirmed the reconstructed Hamburg airport and the coordinate mapping.
The Hamburg city render shows streets and roof patterns embedded in the ground image.
Finished runway pavement and markings are absent in the airport ground texture.
These observations do not identify the additional Mission Editor rendering resources.

The index grammar was checked against all 527 GermanyColdWar colour clipmap files.
An independently wrapped DXT5/DDS tile decoded by Pillow matched the corrected Python
decoder byte-for-byte. Rust has synthetic decoder, coordinate and parser checks;
local-artifact smoke checks can be run without the Python chart generator.

The Rust SAT sampler reproduced the 2048×2048 Hamburg city reference with **zero
different RGB pixels** (4,194,304 pixels). Catalogue loading and opaque sample
renders succeeded for GermanyColdWar, Kola, MarianaIslands, MarianasWWII, Nevada,
PersianGulf and Syria. These smoke checks establish supported parsing/decoding;
geographical agreement with the Mission Editor has only been visually confirmed
at Hamburg, not independently on all seven terrains.

Earlier guesses in the investigation were incorrect:

- Not fixed 12-byte records across the whole index: nested arrays have length fields.
- Not a quadtree traversal: six mip rasters of 32², 16², 8², 4², 2², 1² entries
  in GermanyColdWar. Kola uses 512-pixel tiles and five mips.
- The first two payloads need no special metadata interpretation.
- No filename calibration or fitted world origin is needed.
- BC3 colours use thirds, not quarters, and always four palette entries.
- A sequence of 4×4 blocks cannot simply be reshaped to a full pixel image.
- The outer table axis is north; the inner axis is east. Swapping these tile axes
  caused the discontinuous mosaics. Morton-order rearrangement was also incorrect.
- Several old previews averaged each 4×4 block into one pixel, losing detail.
  The old FFT matching results use invalid assumptions and are obsolete.

## Version 3, colour format 3

All integers are little-endian. File header (24 bytes):

| Offset | Type | Meaning |
|---|---|---|
| 0 | u32 | version, observed 3 |
| 4 | f32 | finest metres per pixel |
| 8 | u32 | tile side in pixels |
| 12 | u32 | format, observed 3 (BC3/DXT5) |
| 16 | u32 | observed 20144994; purpose not established |
| 20 | u32 | mip count |

Each mip follows immediately:

1. `u32 1`, `i32 tile_x`, `i32 tile_z`, `u32 tile_pixel_side`, `u32 x_count`.
2. For each x: `u32 z_count`, followed by z_count entries.
3. Each entry: `u32 1`, `u64 payload_offset`.

The arrays observed are rectangular. Each mip's origin is explicit; use it directly
(important for terrains whose coordinates are not multiples of 32). Unknown tags or
formats are rejected rather than guessed. There is a trailer before the first payload,
including a name and opaque bytes, which is not required for rendering.

At each payload offset: `u32 compressed_length`, then exactly that many zlib bytes.
The decoded length is `side * side` bytes for BC3 (16 bytes per 4×4-pixel block).
Block positions are row-major. RGB565 endpoints are bytes 8–11; colour indices are
bytes 12–15. The RGB565 expansion replicates the high bits. Palette entries:
`A`, `B`, `floor((2A+B)/3)`, `floor((A+2B)/3)`, independent of endpoint order.
The viewer uses the colour plane as an opaque ground layer.

At mip L, metres per pixel = header resolution × 2^L.
Tile extent = pixel side × metres per pixel.
World north x = (tile_x + outer index) × tile extent + pixel column × metres per pixel.
World east z = (tile_z + inner index) × tile extent + pixel row × metres per pixel.
Sampling uses pixel centres. For a north-up image, transpose pixel axes and reverse
the output row axis. Bounds are half-open; use floor for negative world coordinates.

## Runtime

`dcs-core/src/clipmap.rs` retains only indices and reads individual payloads on demand.
`src-tauri/src/satellite.rs` discovers `clipmaps/colortexture` case-insensitively,
including Nevada's `Clipmaps`. Only resolution directories named `<number>m` are used;
seasonal siblings are deliberately excluded from this default-season view.

Caucasus has no `clipmaps/colortexture` directory in the checked DCS installation.
Its `VirtualTextures/colortexture.vti` identifies itself as `lVirtualTextureIndexFile4`.
All 12,679 `land_*.png` names in that index match members with an added `.dds` suffix
in `vfstextures/LandTexturesSummer.zip`. The viewer uses this archive in both styles
when no supported clipmaps are present. Its central directory is indexed once, and
only requested entries are inflated.

For the supported v4 land/sea layout, the count at byte 172 is followed by that
many four-byte lookup entries. Next come the page count and records: tag `2`,
length-prefixed name, signed x/z indices, two other words, and six `f32` bounds
`[min_x, min_y, min_z, max_x, max_y, max_z]`. The observed land bounds place
the 256×256 DXT5 DDS pages on zero-origin grids with spans of 9,828 and 39,312 m.
As with clipmaps, DDS columns run north and rows east. Grid placement and
orientation were checked on the rendered Batumi coast. The coarser grid serves
overviews and fills gaps; DDS mips are selected by zoom.

The best mip no coarser than the display pixel is preferred, with finer base sources
breaking ties. Coarser sources fill missing coverage or unreadable payloads. Uncovered
pixels fall back to the existing land-use renderer. Decoded RGB tiles use a bounded
32 MiB FIFO cache per terrain; failures are cached too. Zooming closer than the
finest imagery uses nearest-neighbour sampling and does not create additional detail.

The frontend receives `satellite` among a map's styles only if at least one supported
colour clipmap index or supported virtual-texture source was found. Existing labels and vector overlays remain toggleable.
The source catalogue/cache lasts for the app session; restart after changing DCS files.

## Checks

```sh
cargo test --manifest-path crates/dcs-core/Cargo.toml clipmap
cargo test --manifest-path src-tauri/Cargo.toml --example satellite_preview
python tools/check_i18n.py
cargo build --manifest-path src-tauri/Cargo.toml
```

Reproduce the Hamburg city mosaic through the Rust sampler (no webview). Set
`DCS_TERRAIN` to the path to your installed Germany Cold War terrain:

```sh
mkdir -p scratch
cargo run --manifest-path src-tauri/Cargo.toml --example satellite_preview -- \
  "$DCS_TERRAIN" scratch/hamburg_city_rust_4m.png 11 -678 66 8
```

Arguments after the terrain/output paths are zoom, Leaflet tile x, Leaflet tile y,
and square tile count. The preview preserves missing imagery as transparent pixels;
the app additionally fills those pixels using the existing land-use terrain renderer.

## Scenery over the ground (2026-11-22)

The 1 m patches contain bare ground only (no houses), the 4 m imagery has coarse baked-in houses; mixing
them produced hard edges. The Mission Editor draws roads and scene objects on top of the ground, so the
viewer does the same from zoom 11 (`src-tauri/src/scenery.rs`):

- **Roads and rail**: `roads/<Map>.rn4` (`crates/dcs-core/src/rn4.rs`). Edge record marker
  `u32 0, u32 0x00063F80`, then `u8 0, u8 0, u8 class (2 road, 1 rail), u8 edge type index`, `u32 node a`,
  `u32 node b`, `u32 0`, `u32 n`, `n × f64[3]` points (x, height, z), `u32 n` again, `n × f64[3]` tangents,
  variable data. GermanyColdWar: 1,614,537 edges, read in ~1.5 s. Records with other headers (a few hundred)
  are skipped. Bands by type (motorway 16 m, primary 8 m with dashes, secondary/link 6 m, track 3 m unpaved,
  rail 3.5 m ballast; tunnels not drawn).
- **Buildings**: every `scn5` instance whose model box is ≥ 2.5 m high, both sides ≥ 2.5 m and ≥ 10 m²,
  drawn as the model box footprint rotated by the instance heading, with roof colour and shadow.
- **Trees**: instances whose model name is a species of `surfaceDetails/*.ref`.
- **Forests**: TRITYPE bit 1024 of `surface5`, a dark canopy base plus generated crowns on a world-anchored,
  hash-jittered 7 m grid (deterministic, seamless across tiles), clipped to the forest triangles.
  `surfaceDetails/<Map>.sd5` (the real placement) is not read.
- **Airfields (since 2026-11-23)**: DCS's runway blocks of surface5 (`dcs_core::runway5`, 2,395 blocks on
  GermanyColdWar in 0.4 s, LOD repeats dropped by world box): `Runway5.1` triangles with
  `fabric.afb_asphalt` (`dcs_core::vfs`: ZIP member + DXT5) projected world-planar, 16 m per repeat (assumed);
  `OnlayMarks5.1` dark (rgba 58,58,58,200), `RunwayOnlay5.1` light (236,236,228) – the real decal textures and
  U/V are open (docs/handover.md). The geometry alone shows threshold bars, designators ("05"), arrows,
  touchdown zones, centre and edge lines, taxiway lines and stand marks. Without runway blocks in a tile the
  older rule below applies.
- **Airfields (fallback)**: the paved area (bit 32, grass airfields excluded) as concrete; runways and taxiways of
  `AirfieldsTaxiways/*.rn5` as bands of their type width (`taxiway_10_25m` = 10.25 m) clipped to the pavement.
  Runway types include the shoulders (EDDH `runway_65m`, 45 m asphalt), so the asphalt core is 0.7 × the type
  width; white dashed centre line and threshold bars at runway ends (nodes with one runway edge); taxiways
  with a yellow centre line. The ME's own materials and markings (`onlay.sup4`) are not read yet.

Check against the ME screenshots at EDDH: roads lie on the road beds of the imagery, house rows match.
`satellite_preview` draws the scenery too (`NO_SCENERY=1` for the bare ground).
