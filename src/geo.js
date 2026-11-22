// Geodesy helpers (WGS84 sphere approximation is enough for display).
const Geo = {
  // true bearing and great-circle distance between two lat/lon points
  inverse(lat1, lon1, lat2, lon2) {
    const r = Math.PI / 180, R = 6371008.8;
    const p1 = lat1 * r, p2 = lat2 * r, dl = (lon2 - lon1) * r;
    const y = Math.sin(dl) * Math.cos(p2);
    const x = Math.cos(p1) * Math.sin(p2) - Math.sin(p1) * Math.cos(p2) * Math.cos(dl);
    const brg = (Math.atan2(y, x) / r + 360) % 360;
    const a = Math.sin((p2 - p1) / 2) ** 2 + Math.cos(p1) * Math.cos(p2) * Math.sin(dl / 2) ** 2;
    return { bearing: brg, dist: 2 * R * Math.asin(Math.sqrt(a)) };
  },
  dm(v, pos, neg) {
    const h = v >= 0 ? pos : neg; v = Math.abs(v);
    const d = Math.floor(v), m = (v - d) * 60;
    return `${h}${String(d).padStart(pos === 'N' ? 2 : 3, '0')}°${m.toFixed(3).padStart(6, '0')}'`;
  },
};
