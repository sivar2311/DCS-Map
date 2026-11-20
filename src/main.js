// DCS Map Viewer frontend: Leaflet on a simple CRS in DCS metres (lat = x north, lng = z east).
const { invoke } = window.__TAURI__.core;
const TILE_BASE = navigator.userAgent.includes('Windows') ? 'http://tile.localhost' : 'tile://localhost';

const $ = (id) => document.getElementById(id);
let map, base, info, measuring = false, mPts = [], mLayer;

const STYLE_NAMES = { landuse: 'Landnutzung', memap: 'ME-Karte', topo: 'Topografisch', chart: 'Kartenstil' };
// drawing order bottom to top
const OVERLAYS = [
  ['water', 'Gewässer'], ['towns', 'Ortsflächen'], ['power', 'Stromleitungen'], ['rail', 'Bahn'],
  ['roads', 'Straßen'], ['borders', 'Grenzen'], ['mgrs', 'MGRS-Gitter'], ['lines', 'ME-Linien'],
];
const LABELS = [['placenames', 'Ortsnamen'], ['navaids', 'Navaids']];
const DEFAULT_ON = ['water', 'roads', 'rail', 'borders', 'placenames'];

const store = {
  get(k, d) { try { const v = localStorage.getItem(k); return v === null ? d : JSON.parse(v); } catch (e) { return d; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* ignore */ } },
};
let enabled = new Set(store.get('layers', DEFAULT_ON));
let style = store.get('style', 'landuse');
const overlayLayers = {}, labelLayers = {};
let available = [], places = [], navs = [];

function crsFor(topMpp) {
  return L.extend({}, L.CRS.Simple, { transformation: new L.Transformation(1 / topMpp, 0, -1 / topMpp, 0) });
}

async function toLL(x, z) {
  return info && info.projection ? invoke('to_ll', { name: info.name, x, z }) : null;
}

function tileUrl(layer) {
  return `${TILE_BASE}/${encodeURIComponent(info.name)}/${layer}/{z}/{x}/{y}.png`;
}

function tileOpts(z) {
  return { maxNativeZoom: info.max_zoom, maxZoom: info.max_zoom + 1, tileSize: 256, noWrap: true, keepBuffer: 1, zIndex: z };
}

function setStyle(s) {
  style = s; store.set('style', s);
  if (base) map.removeLayer(base);
  base = L.tileLayer(tileUrl(s), tileOpts(1)).addTo(map);
}

function applyLayers() {
  store.set('layers', [...enabled]);
  OVERLAYS.forEach(([k], i) => {
    const on = enabled.has(k) && available.includes(k);
    if (on && !overlayLayers[k]) overlayLayers[k] = L.tileLayer(tileUrl(k), tileOpts(10 + i));
    if (overlayLayers[k]) {
      if (on && !map.hasLayer(overlayLayers[k])) overlayLayers[k].addTo(map);
      if (!on && map.hasLayer(overlayLayers[k])) map.removeLayer(overlayLayers[k]);
    }
  });
  updateLabels();
}

function renderLayerPanel() {
  const row = ([k, n], ok) => `<label class="${ok ? '' : 'na'}"><input type="checkbox" data-k="${k}" ${enabled.has(k) ? 'checked' : ''} ${ok ? '' : 'disabled'}> ${n}</label>`;
  $('layers').innerHTML = '<h4>Ebenen (ME-Karte)</h4>' + OVERLAYS.map((o) => row(o, available.includes(o[0]))).join('')
    + '<h4>Beschriftung</h4>' + LABELS.map((o) => row(o, true)).join('');
  $('layers').querySelectorAll('input').forEach((cb) => {
    cb.onchange = () => { cb.checked ? enabled.add(cb.dataset.k) : enabled.delete(cb.dataset.k); applyLayers(); };
  });
}

// Localizer feather tip: the antenna stands beyond the far end of the runway; the feather starts at the
// touchdown end. beacons.lua 'direction' is the beam direction from the antenna out to the approach
// (landing course + 180; checked on all maps: the glide slope always lies in that direction).
// The touchdown end comes from the glide slope antenna of the same approach (0.5 to 6 km along the beam,
// less than 300 m to the side, same callsign preferred), projected onto the beam axis.
function locTip(n) {
  const a = n.direction * Math.PI / 180, ux = Math.cos(a), uz = Math.sin(a);   // beam direction, x north, z east
  let best = null;
  for (const g of navs) {
    if (!g.kind.endsWith('GLIDESLOPE')) continue;
    const dx = g.x - n.x, dz = g.z - n.z;
    const along = dx * ux + dz * uz, side = Math.abs(-dx * uz + dz * ux);
    if (along < 500 || along > 6000 || side > 300) continue;
    // same callsign as the localizer first (runways with ILS both ways have two glide slopes on the axis;
    // the reciprocal one stands near this localizer), otherwise the farthest one
    const score = (g.callsign === n.callsign ? 1e6 : 0) + along;
    if (!best || score > best.score) best = { along, side, score };
  }
  return best ? [n.x + ux * best.along, n.z + uz * best.along] : [n.x, n.z];
}

// labels: only those in view, at a zoom where they do not clutter
function updateLabels() {
  if (!map) return;
  const b = map.getBounds().pad(0.2), z = map.getZoom();
  const show = (key, minZoom, items, make) => {
    if (!labelLayers[key]) labelLayers[key] = L.layerGroup().addTo(map);
    const g = labelLayers[key];
    g.clearLayers();
    if (!enabled.has(key) || z < minZoom) return;
    let n = 0;
    for (const it of items) {
      if (!b.contains([it.x, it.z])) continue;
      make(it).addTo(g);
      if (++n > 600) break;
    }
  };
  show('placenames', 7, places, (p) => L.tooltip({ permanent: true, direction: 'center', className: 'town-label', interactive: false })
    .setLatLng([p.x, p.z]).setContent(p.name));
  // navaid labels: greedy, a label that would overlap one already placed is left out (the symbol stays)
  const boxes = [];
  const free = (n, w, h) => {
    const p = map.latLngToContainerPoint([n.x, n.z]);
    const b = [p.x + 28, p.y - 12, p.x + 30 + w, p.y - 12 + h];
    if (boxes.some((c) => b[0] < c[2] && c[0] < b[2] && b[1] < c[3] && c[1] < b[3])) return false;
    boxes.push(b); return true;
  };
  // major navaids first, so that they keep their labels
  const rank = (k) => (/VOR|TACAN|RSBN|DME/.test(k) ? 0 : k.endsWith('LOCALIZER') ? 1 : k.startsWith('ILS') ? 3 : 2);
  const sorted = navs.filter((n) => !n.kind.endsWith('GLIDESLOPE')).sort((a, b) => rank(a.kind) - rank(b.kind));
  show('navaids', 5, sorted, (n) => {
    const f = n.channel ? `${n.channel}X` : (n.freq_mhz < 2 ? `${(n.freq_mhz * 1000).toFixed(0)} kHz` : n.freq_mhz.toFixed(2));
    const kind = n.kind.replaceAll('_', ' ').replace('AIRPORT ', '');
    const loc = NavSym.isLoc(n.kind) && n.direction != null;
    const label = `<span class="navaid-label">${n.callsign} ${f}<br><small>${n.name ? n.name + ' ' : ''}${kind}</small></span>`;
    const text = `${n.callsign} ${f}`, sub = `${n.name ? n.name + ' ' : ''}${kind}`;
    const wantLabel = (z >= 9 || !loc) && free(n, 6.2 * Math.max(text.length, sub.length * 0.85) + 8, 26);
    if (loc) {
      // feather in map coordinates: tip at the touchdown end, tail out along the beam ('direction' is a
      // bearing clockwise from grid north = DCS x; on screen north is -y and east (DCS z) is +x)
      const tip = locTip(n), tp = map.latLngToContainerPoint(tip);
      const b = n.direction * Math.PI / 180, d = [Math.sin(b), -Math.cos(b)], nr = [Math.cos(b), Math.sin(b)];
      // tip at the threshold: the glide slope antenna stands about 300 m behind it, on the runway
      const mpx = info.top_mpp / 2 ** map.getZoom(), off = 300 / mpx;
      const P = (along, side) => map.containerPointToLatLng([tp.x + d[0] * (along + off) + nr[0] * side, tp.y + d[1] * (along + off) + nr[1] * side]);
      // 9 km long (approach sector as on charts), 60 to 600 px; width in proportion
      const L_ = Math.min(600, Math.max(60, 9000 / mpx)), W = Math.min(40, Math.max(6, L_ * 0.05)), col = '#1b3f8f';
      const g = L.layerGroup([
        L.polygon([P(0, 0), P(L_, -W), P(L_ - W * 1.4, 0)], { color: col, weight: 1, fillColor: col, fillOpacity: 0.85, interactive: false }),
        L.polygon([P(0, 0), P(L_, W), P(L_ - W * 1.4, 0)], { color: col, weight: 1, fillColor: '#fff', fillOpacity: 1, interactive: false }),
      ]);
      if (wantLabel) {
        g.addLayer(L.marker(P(Math.min(L_ * 0.5, 120), 0), { interactive: false, keyboard: false,
          icon: L.divIcon({ className: 'navaid', html: label, iconSize: [0, 0], iconAnchor: [20, 14] }) }));
      }
      return g;
    }
    const html = NavSym.symbol(n.kind) + (wantLabel ? label : '');
    return L.marker([n.x, n.z], {
      interactive: false, keyboard: false,
      icon: L.divIcon({ className: 'navaid', html, iconSize: [28, 28], iconAnchor: [14, 14] }),
    });
  });
}

// view: start view from the command line {center: [x, z] | ll: [lat, lon], zoom}
async function openMap(name, view = null) {
  $('status').textContent = `${name} wird geladen …`;
  const t = performance.now();
  info = await invoke('open_map', { name });
  $('status').textContent = `${name}: ${info.blocks} Gelände-Blöcke, geladen in ${((performance.now() - t) / 1000).toFixed(1)} s`;
  store.set('map', name);
  if (map) map.remove();
  for (const k in overlayLayers) delete overlayLayers[k];
  for (const k in labelLayers) delete labelLayers[k];
  base = null;
  map = L.map('map', { crs: crsFor(info.top_mpp), minZoom: 0, maxZoom: info.max_zoom + 1, zoomSnap: 1, attributionControl: false });
  const sel = $('style-select');
  sel.innerHTML = info.styles.map((s) => `<option value="${s}">${STYLE_NAMES[s] || s}</option>`).join('');
  if (!info.styles.includes(style)) style = info.styles[0];
  sel.value = style;
  setStyle(style);
  const [x0, z0, x1, z1] = info.extent;
  map.fitBounds([[x0, z0], [x1, z1]]);
  if (view && (view.center || view.ll || view.zoom != null)) {
    let c = view.center;
    if (!c && view.ll) c = await invoke('from_ll', { name, lat: view.ll[0], lon: view.ll[1] });
    map.setView(c || map.getCenter(), view.zoom ?? map.getZoom());
  }
  L.control.scale({ imperial: true, metric: true }).addTo(map);
  map.on('mousemove', onMove);
  map.on('click', onClick);
  map.on('moveend', updateLabels);
  mLayer = L.layerGroup().addTo(map);
  mPts = [];
  available = []; renderLayerPanel();
  [places, navs] = await Promise.all([invoke('towns', { name }), invoke('navaids', { name })]);
  available = await invoke('map_layers', { name });   // reads the ME vector map (first time: a few seconds)
  renderLayerPanel();
  applyLayers();
}

let pending = null;
function onMove(e) {
  pending = e.latlng;
  requestAnimationFrame(async () => {
    if (!pending) return;
    const p = pending; pending = null;
    const ll = await toLL(p.lat, p.lng);
    const xz = `X ${p.lat.toFixed(0).padStart(8)}  Z ${p.lng.toFixed(0).padStart(8)}`;
    $('coords').textContent = ll ? `${Geo.dm(ll[0], 'N', 'S')} ${Geo.dm(ll[1], 'E', 'W')}   ${xz}` : xz;
  });
}

async function onClick(e) {
  if (!measuring) return;
  mPts.push(e.latlng);
  if (mPts.length > 2) { mPts = [e.latlng]; mLayer.clearLayers(); }
  L.circleMarker(e.latlng, { radius: 4, color: '#e0a040' }).addTo(mLayer);
  if (mPts.length === 2) {
    const [a, b] = mPts;
    L.polyline([a, b], { color: '#e0a040', weight: 2 }).addTo(mLayer);
    const la = await toLL(a.lat, a.lng), lb = await toLL(b.lat, b.lng);
    const grid = Math.hypot(b.lat - a.lat, b.lng - a.lng);
    let txt = `${(grid / 1000).toFixed(2)} km  ${(grid / 1852).toFixed(2)} NM`;
    if (la && lb) {
      const g = Geo.inverse(la[0], la[1], lb[0], lb[1]);
      txt = `${(g.dist / 1000).toFixed(2)} km  ${(g.dist / 1852).toFixed(2)} NM  ${g.bearing.toFixed(0).padStart(3, '0')}° rw`;
    }
    $('measure-out').textContent = txt;
    L.tooltip({ permanent: true, className: 'measure-label', direction: 'center' })
      .setLatLng([(a.lat + b.lat) / 2, (a.lng + b.lng) / 2]).setContent(txt).addTo(mLayer);
  }
}

function toggleMeasure() {
  measuring = !measuring;
  $('measure').classList.toggle('active', measuring);
  if (!measuring && mLayer) { mLayer.clearLayers(); mPts = []; $('measure-out').textContent = ''; }
}

async function init() {
  const maps = await invoke('list_maps');
  const sel = $('map-select');
  sel.innerHTML = maps.map((m) => `<option>${m}</option>`).join('');
  // command line: --map --center x,z | --ll lat,lon --zoom --style --layers
  const args = await invoke('start_args');
  if (args.style) style = args.style;
  if (args.layers) enabled = new Set(args.layers);
  const last = args.map || store.get('map', null);
  if (last && maps.includes(last)) sel.value = last;
  sel.onchange = () => openMap(sel.value);
  $('style-select').onchange = (e) => setStyle(e.target.value);
  $('layers-btn').onclick = () => { $('layers').classList.toggle('open'); $('layers-btn').classList.toggle('active'); };
  $('measure').onclick = toggleMeasure;
  document.addEventListener('keydown', (e) => {
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT') return;
    if (e.key === 'm' || e.key === 'M') toggleMeasure();
  });
  if (maps.length) openMap(sel.value, args);
  else $('status').textContent = 'Keine DCS-Karten gefunden (DCS_TERRAINS setzen)';
}
init();
