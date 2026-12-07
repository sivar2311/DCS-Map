# Satellite rendering: developer notes

The viewer offers two terrain styles: `satellite` uses local DCS ground textures where supported, while `vectorsat` uses land-use colours and terrain shading. Both draw scenery at higher zoom levels. The viewer reads the installed terrain; original textures and comparison screenshots are not included.

- [Colour clipmaps and virtual textures](clipmaps.md): coordinate system, mip selection, coverage fallback, and preview commands.
- [Airfield surfaces](airfield-surfaces.md), [transport surfaces](transport-surfaces.md), and [scenery objects](scenery-objects.md): format notes and rendering checks.
- [Research scripts](../tools/research/README.md): optional tools for reproducing individual tests. To compare with the Mission Editor, capture your own reference at the same location and zoom, then align it with `compare_dcs_sat.py` using at least three shared landmarks.

From the repository root, set `DCS_TERRAIN` to the path to your installed Germany Cold War terrain:

```sh
mkdir -p scratch
cargo run --release --manifest-path src-tauri/Cargo.toml --example satellite_preview -- \
  "$DCS_TERRAIN" scratch/eddh_z13.png 13 -2711 244 6
```

Set `NO_SCENERY=1` for the ground imagery alone. Save local references and preview output under `scratch/`, which Git ignores.
