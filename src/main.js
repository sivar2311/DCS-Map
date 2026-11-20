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
const LABELS = [['airfields', 'Flugplätze'], ['placenames', 'Ortsnamen'], ['navaids', 'Navaids']];
const DEFAULT_ON = ['water', 'roads', 'rail', 'borders', 'airfields', 'placenames'];

const store = {
  get(k, d) { try { const v = localStorage.getItem(k); return v === null ? d : JSON.parse(v); } catch (e) { return d; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* ignore */ } },
};
let enabled = new Set(store.get('layers', DEFAULT_ON));
let style = store.get('style', 'landuse');
const overlayLayers = {}, labelLayers = {};
let available = [], places = [], navs = [], fields = [];
const details = {};                                  // airfield details by name (null: no generator data)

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

// labels: only those in view, at a zoom where they do not clutter
function updateLabels() {
  if (!map) return;
  // layer choices stored by an older version have no 'airfields' key: switch it on once
  if (!store.get('airfields-seen', false)) { enabled.add('airfields'); store.set('airfields-seen', true); store.set('layers', [...enabled]); }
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
  // airfields: symbol everywhere; code from zoom 6, name from zoom 9; runway designators from zoom 11
  const afBoxes = [];
  const afFree = (p, w) => {
    const q = map.latLngToContainerPoint([p.x, p.z]), r = [q.x + 10, q.y - 9, q.x + 14 + w, q.y + 9];
    if (afBoxes.some((c) => r[0] < c[2] && c[0] < r[2] && r[1] < c[3] && c[1] < r[3])) return false;
    afBoxes.push(r); return true;
  };
  const order = { civil: 0, military: 1, soviet: 2, airfield: 3, road: 4, grass: 5, heli: 6 };
  show('airfields', 0, [...fields].sort((a, c) => order[a.kind] - order[c.kind]), (a) => {
    let text = z >= 9 ? `${a.name}${a.code ? ' ' + a.code : ''}` : z >= 6 ? (a.code || a.name) : '';
    if (text && !afFree(a, text.length * 6.6)) text = '';
    const html = NavSym.airfield(a.kind) + (text ? `<span class="af-label">${text}</span>` : '');
    const m = L.marker([a.x, a.z], { keyboard: false, icon: L.divIcon({ className: 'airfield', html, iconSize: [24, 24], iconAnchor: [12, 12] }) });
    m.on('click', (e) => { L.DomEvent.stopPropagation(e); showInfo(a); });
    m.on('dblclick', (e) => { L.DomEvent.stop(e); goTo({ kind: 'af', it: a }); });   // zoom onto it, as the search does
    return m;
  });
  if (enabled.has('airfields') && z >= 11) {
    for (const a of fields) {
      if (!b.contains([a.x, a.z])) continue;
      if (!(a.name in details)) { loadDetails(a).then(updateLabels); continue; }
      for (const r of (details[a.name] && details[a.name].runways) || []) {
        for (const [nm, thr, end] of [[r.name_a, r.thr_a || r.end_a, r.end_b], [r.name_b, r.thr_b || r.end_b, r.end_a]]) {
          if (!thr || !end) continue;
          // designator in front of the runway end, 120 m out along the axis
          const dx = thr[0] - end[0], dz = thr[1] - end[1], L_ = Math.hypot(dx, dz) || 1;
          L.marker([thr[0] + dx / L_ * 120, thr[1] + dz / L_ * 120], { interactive: false, keyboard: false,
            icon: L.divIcon({ className: 'rwy-label', html: `<span>${nm}</span>`, iconSize: [0, 0] }) }).addTo(labelLayers.airfields);
        }
      }
    }
  }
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
  // localizers and glide slopes are left out for now (feather symbol not reliable yet)
  const sorted = navs.filter((n) => !n.kind.endsWith('GLIDESLOPE') && !n.kind.endsWith('LOCALIZER')).sort((a, b) => rank(a.kind) - rank(b.kind));
  show('navaids', 5, sorted, (n) => {
    const f = n.channel ? `${n.channel}X` : (n.freq_mhz < 2 ? `${(n.freq_mhz * 1000).toFixed(0)} kHz` : n.freq_mhz.toFixed(2));
    const kind = n.kind.replaceAll('_', ' ').replace('AIRPORT ', '');
    const label = `<span class="navaid-label">${n.callsign} ${f}<br><small>${n.name ? n.name + ' ' : ''}${kind}</small></span>`;
    const text = `${n.callsign} ${f}`, sub = `${n.name ? n.name + ' ' : ''}${kind}`;
    const wantLabel = free(n, 6.2 * Math.max(text.length, sub.length * 0.85) + 8, 26);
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
  [places, navs, fields] = await Promise.all([invoke('towns', { name }), invoke('navaids', { name }), invoke('airfields', { name })]);
  for (const k in details) delete details[k];
  updateLabels();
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

// ---------------------------------------------------------------- airfield details, info box, search
async function loadDetails(a) {
  if (!(a.name in details)) details[a.name] = await invoke('airfield_details', { name: info.name, airfield: a.name });
  return details[a.name];
}

const KIND_NAMES = { civil: 'Ziviler Flughafen', military: 'Militärflugplatz', soviet: 'Ehem. sowjetischer Flugplatz',
  airfield: 'Flugplatz', road: 'Straßenstrecke', grass: 'Graspiste', heli: 'Hubschrauberlandeplatz' };

async function showInfo(a) {
  const d = await loadDetails(a);
  const row = (k, v) => (v ? `<tr><th>${k}</th><td>${v}</td></tr>` : '');
  let h = `<button class="close" title="Schließen">×</button><h3>${a.name}${a.code ? ` <span>${a.code}</span>` : ''}</h3>`;
  if (a.second_name) h += `<div class="sub">${a.second_name}</div>`;
  h += `<div class="sub">${KIND_NAMES[a.kind] || a.kind}${a.internal !== a.name ? ` · intern: ${a.internal}` : ''}</div><table>`;
  if (d) {
    if (d.elevation_m != null) h += row('Höhe', `${Math.round(d.elevation_m * 3.28084)} ft (${Math.round(d.elevation_m)} m)`);
    for (const r of d.runways || []) {
      const len = r.length ? `${Math.round(r.length)} m (${Math.round(r.length * 3.28084)} ft)` : '';
      h += row(`Piste ${r.name_a}/${r.name_b}`, `${len}${r.width ? ` × ${Math.round(r.width)} m` : ''}${r.grass ? ' · Gras' : ''}`);
    }
    const f = d.radio_mhz || {};
    h += row('Frequenzen', ['VHF_HI', 'UHF', 'VHF_LOW', 'HF'].filter((k) => f[k]).map((k) => f[k].toFixed(3)).join(' · '));
    if (d.sheets && d.sheets.length) h += row('Karten', d.sheets.join('<br>'));
    else if (d.review && d.review.reason) h += row('Karte', `keine (${d.review.reason})`);
  } else {
    h += row('Daten', 'noch nicht vom Generator extrahiert');
  }
  h += '</table>';
  $('info').innerHTML = h;
  $('info').classList.add('open');
  $('info').querySelector('.close').onclick = () => $('info').classList.remove('open');
}

// search: airfields (name, code, second name, internal name) and place names, accents ignored
const norm = (s) => (s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
function searchHits(q) {
  q = norm(q.trim());
  if (!q) return [];
  const score = (keys) => {
    let best = 0;
    for (const k of keys.map(norm)) {
      if (!k) continue;
      if (k === q) best = Math.max(best, 3);
      else if (k.startsWith(q)) best = Math.max(best, 2);
      else if (k.includes(q)) best = Math.max(best, 1);
    }
    return best;
  };
  const hits = [];
  for (const a of fields) {
    const s = score([a.name, a.code, a.second_name, a.internal]);
    if (s) hits.push({ s: s + 0.5, kind: 'af', label: `✈ ${a.name}${a.code ? ' ' + a.code : ''}`, it: a });
  }
  for (const p of places) {
    const s = score([p.name]);
    if (s) hits.push({ s, kind: 'town', label: `● ${p.name}`, it: p });
  }
  return hits.sort((a, b) => b.s - a.s || a.label.localeCompare(b.label)).slice(0, 12);
}

let flash = null;
function goTo(h) {
  const it = h.it;
  map.setView([it.x, it.z], 11);
  if (flash) map.removeLayer(flash);
  flash = L.circleMarker([it.x, it.z], { radius: 22, color: '#e0a040', weight: 3, fill: false, interactive: false }).addTo(map);
  setTimeout(() => { if (flash) { map.removeLayer(flash); flash = null; } }, 3000);
  if (h.kind === 'af') showInfo(it);
  $('search-list').classList.remove('open');
}

function initSearch() {
  const inp = $('search'), list = $('search-list');
  let hits = [], sel = 0;
  const render = () => {
    list.innerHTML = hits.map((h, i) => `<div class="${i === sel ? 'sel' : ''}" data-i="${i}">${h.label}</div>`).join('');
    list.classList.toggle('open', hits.length > 0);
    list.querySelectorAll('div').forEach((d) => { d.onmousedown = (e) => { e.preventDefault(); goTo(hits[+d.dataset.i]); }; });
  };
  inp.oninput = () => { hits = searchHits(inp.value); sel = 0; render(); };
  inp.onkeydown = (e) => {
    if (e.key === 'ArrowDown') { sel = Math.min(sel + 1, hits.length - 1); render(); e.preventDefault(); }
    else if (e.key === 'ArrowUp') { sel = Math.max(sel - 1, 0); render(); e.preventDefault(); }
    else if (e.key === 'Enter' && hits[sel]) { goTo(hits[sel]); inp.blur(); }
    else if (e.key === 'Escape') { list.classList.remove('open'); inp.blur(); }
  };
  inp.onblur = () => list.classList.remove('open');
  inp.onfocus = () => { if (hits.length) list.classList.add('open'); };
  document.addEventListener('keydown', (e) => {
    if (e.ctrlKey && (e.key === 'f' || e.key === 'F')) { e.preventDefault(); inp.focus(); inp.select(); }
  });
}
initSearch();
