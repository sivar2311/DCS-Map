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

  // localizer feather: tip at the touchdown end, tail out along the beam (beacons.lua 'direction')
  function feather(beam) {
    const L = 80, W = 7;
    return `<svg width="2" height="2" viewBox="-1 -1 2 2" style="overflow:visible">
      <g transform="rotate(${(beam + 180).toFixed(1)})">
        <polygon points="0,0 ${-W},${L} 0,${L - 10}" fill="${LOC}" opacity=".85"/>
        <polygon points="0,0 ${W},${L} 0,${L - 10}" fill="#fff" stroke="${LOC}" stroke-width="1.1"/>
        <line x1="0" y1="0" x2="0" y2="${L - 10}" stroke="${LOC}" stroke-width="1"/>
      </g></svg>`;
  }

  const isLoc = (kind) => kind.endsWith('LOCALIZER');
  return { symbol, feather, isLoc };
})();
