# TODO: DCS Map Viewer

- [ ] **Names without a preset** (port plan phase 6): fallback chain preset → `beacons.lua` / `radio.lua` → kneeboard
      file names of the terrain → internal name; export a preset proposal users can submit.
- [ ] **Test on a computer without Python and without the generator** (release folder `dist/`).
- [ ] Fallback to `%LOCALAPPDATA%` when the exe folder is not writable: not tried yet.
- [ ] Airfield layer: checked on GermanyColdWar only (other maps, grass strips).
- [ ] CLI commands for agents in the same exe (`render-area`, `sample`, `charts`), decided earlier.
- [ ] Localizer / glide slope symbols were removed (feather arrows wrong); redo when the geometry is clear.
- [ ] Cache management: "Cache leeren" in the settings (the cache grows with every year tried).
- [ ] Thumbnails are SVGs (0.6-5 MB): if scrolling stutters, write small preview PNGs when drawing.
- [ ] Compare the SVG display in the viewer with the saved resvg PNG on a few sheets.
- [ ] Placeholder for missing codes (`XXXX` or `----`), name and licence of the viewer: owner decisions.
- [ ] **DCS satellite (`dcssat`), paused 2026-11-22**: draw what DCS itself renders, from DCS's own layers.
      Runway surfaces are `Runway5.1` / `RunwayOnlay5.1` / `OnlayMarks5.1` blocks of `surface5` (not
      `onlay.sup4`, which is radar points). Material-parameter table found; the mapping of `parametricUVW`
      to texture U/V is still open. State, evidence and next steps: `docs/handover.md`,
      `docs/airfield-surfaces.md`; probes: `tools/research/`.
- [ ] **SAT airfields**: DCS runway blocks drawn with planar asphalt (16 m repeat assumed) and fixed marking
      colours; checked at EDDH only. Fallback rn5 bands: asphalt width 0.7 × type width.
- [ ] **SAT forests**: drawn from TRITYPE bit 1024 with generated crowns; `surfaceDetails/<Map>.sd5` (real
      tree placement / species) is not read. Compare density and colour with the ME on more areas.
- [ ] **SAT scenery on other maps**: rn4 layout and scn5 size rule checked on GermanyColdWar (Hamburg) only.
- [ ] **SAT seasons**: default-season directories only for now; add explicit season selection later.
