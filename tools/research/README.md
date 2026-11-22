# Research probes (format reverse engineering)

Throw-away Python probes from the 2026-11-22 sessions, kept so that a later agent can repeat the steps.
They are **not** part of the build or the checks. All read the DCS installation read-only; the paths are
hard-coded to `C:/Program Files/DCS World/Mods/terrains/GermanyColdWar` (edit them for another install or map).
Results and interpretation: `docs/clipmaps.md` (rn4, scenery) and `docs/airfield-surfaces.md` (onlay.sup4,
surface5 runway blocks, material-parameter table).

| Script | What it shows |
|---|---|
| `rn4_header.py` | rn4 header: class, version, edge type table, half-edge table |
| `rn4_edges.py` | finds edge records statistically in a window; header marker and type byte histogram (basis of `crates/dcs-core/src/rn4.rs`) |
| `onlay_strings.py` | onlay.sup4 header: descriptor names and string frequencies |
| `onlay_names.py` | the 3,467-name catalogue after the blocks |
| `onlay_blocks.py` | onlay.sup4 block attributes (`P`, `N`, `intensity`, `omni`, `materialParamsIndex`); total size = whole file → radar points |
| `surface5_categories.py` | block categories in the surface5 header (Runway5.1, RunwayOnlay5.1, OnlayMarks5.1, Splatmap5.1, …) |
| `surface5_runway_block.py` | fields of the first `Runway5.1` block and the preceding `Land` block |
| `surface5_param_table_start.py` | start of the material-parameter table (count `u32 398387`) and the texture lists before it |
| `surface5_param_entries.py` | first entries: kind, f64[16] matrix, f64[6], U/V bounds |
| `surface5_param_index.py` | builds `mpoffs.pkl` (offset of every entry, written to the current folder); needed by the next two |
| `surface5_uv_test.py` | applies an entry matrix to `parametricUVW` (local and world) → does not match yet |
| `surface5_param_props.py` | U/V bounds and matrices of neighbouring entries, tangents/binormals of the runway block |

Run from a scratch folder (e.g. `cd %TEMP% && python "D:/dev/DCS Map/tools/research/surface5_param_index.py"`),
so `mpoffs.pkl` does not land in the repository.
