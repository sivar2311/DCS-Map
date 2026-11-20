// Navaid chart symbols (ICAO/FAA style), drawn as inline SVG; centre of every symbol = navaid position.
const NavSym = (() => {
  const BLUE = '#1b3f8f', NDB = '#8a2a74', LOC = '#1b3f8f';
  const R = 7;                                          // hexagon radius (px)
  const pt = (a, r) => [Math.cos(a * Math.PI / 180) * r, Math.sin(a * Math.PI / 180) * r];
  const poly = (ps) => ps.map((p) => p.map((v) => v.toFixed(2)).join(',')).join(' ');
  const hexPts = poly([0, 60, 120, 180, 240, 300].map((a) => pt(a, R)));   // flat top and bottom
  const hex = (fill = 'none') => `<polygon points="${hexPts}" fill="${fill}" stroke="${BLUE}" stroke-width="1.4"/>`;
  const dot = (c = BLUE, r = 1.4) => `<circle r="${r}" fill="${c}"/>`;
  // TACAN lobes: on the lower, upper-left and upper-right hexagon edges
  const lobes = (fill) => [90, 210, 330].map((a) => {
    const e = R * Math.cos(Math.PI / 6);                // distance centre -> edge
    return `<rect x="${(e).toFixed(2)}" y="${(-R / 2).toFixed(2)}" width="4" height="${R}" transform="rotate(${a})"
      fill="${fill}" stroke="${BLUE}" stroke-width="1.2"/>`;
  }).join('');
  const box = `<rect x="-9.5" y="-8" width="19" height="16" fill="none" stroke="${BLUE}" stroke-width="1.4"/>`;
  const ndb = (scale = 1) => {
    let s = dot(NDB, 1.8 * scale);
    for (const [r, n] of [[4.5, 10], [7.5, 16], [10.5, 22]]) {
      for (let i = 0; i < n; i++) {
        const [x, y] = pt(i * 360 / n, r * scale);
        s += `<circle cx="${x.toFixed(2)}" cy="${y.toFixed(2)}" r="${0.8 * scale}" fill="${NDB}"/>`;
      }
    }
    return s;
  };

  const svg = (inner, size = 28) =>
    `<svg width="${size}" height="${size}" viewBox="${-size / 2} ${-size / 2} ${size} ${size}" style="overflow:visible">${inner}</svg>`;

  // kind (beacons.lua BEACON_TYPE_…) -> symbol
  function symbol(kind) {
    switch (kind) {
      case 'VOR': return svg(hex() + dot());
      case 'VOR_DME': return svg(box + hex() + dot());
      case 'DME': return svg(box + dot());
      case 'TACAN': case 'AIRPORT_TACAN': return svg(hex() + lobes('#fff') + dot());
      case 'VORTAC': return svg(hex() + lobes(BLUE) + dot());
      case 'RSBN': return svg(hex() + lobes('#fff') + dot());               // Soviet TACAN counterpart
      case 'ILS_FAR_HOMER': case 'ILS_NEAR_HOMER': return svg(ndb(0.7));     // locators on the approach
      default: return svg(ndb());                                          // HOMER, AIRPORT_HOMER, …
    }
  }

  const isLoc = (kind) => kind.endsWith('LOCALIZER');

  // airfield symbols as on the general map (render/general/chart.py), plus grass strips and heliports
  const AF = '#1b3f8f';
  function airfield(kind) {
    switch (kind) {
      case 'military': return svg(`<circle r="6.5" fill="#fff" stroke="${AF}" stroke-width="2"/><circle r="2.6" fill="none" stroke="${AF}" stroke-width="1.2"/>`, 24);
      case 'soviet': return svg(`<circle r="6.5" fill="#fff" stroke="#b01010" stroke-width="2"/><circle r="2.6" fill="none" stroke="#b01010" stroke-width="1.2"/>`, 24);
      case 'civil': return svg([[0, -8], [0, 8], [-8, 0], [8, 0]].map(([x, y]) => `<rect x="${x - 2}" y="${y - 2}" width="4" height="4" fill="${AF}"/>`).join('')
        + `<circle r="6.5" fill="#fff" stroke="${AF}" stroke-width="2.4"/>`, 24);
      case 'road': return svg(`<rect x="-7" y="-2.5" width="14" height="5" fill="#fff" stroke="${AF}" stroke-width="1.6"/>`, 24);
      case 'grass': return svg(`<circle r="5.5" fill="#dcebc8" stroke="#3d7a2a" stroke-width="1.6"/>`, 24);
      case 'heli': return svg(`<circle r="6" fill="#fff" stroke="${AF}" stroke-width="1.4"/><text y="3.3" text-anchor="middle" font-size="9" font-weight="700" fill="${AF}" font-family="Segoe UI">H</text>`, 24);
      default: return svg(`<circle r="5.5" fill="#fff" stroke="${AF}" stroke-width="1.6"/>`, 24);
    }
  }
  return { symbol, isLoc, airfield };
})();
