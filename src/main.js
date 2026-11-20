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
const LABELS = [['afmap', 'Flugplatzgrafik'], ['airfields', 'Flugplätze'], ['placenames', 'Ortsnamen'], ['navaids', 'Navaids']];
const DEFAULT_ON = ['water', 'roads', 'rail', 'borders', 'afmap', 'airfields', 'placenames'];

const store = {
  get(k, d) { try { const v = localStorage.getItem(k); return v === null ? d : JSON.parse(v); } catch (e) { return d; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* ignore */ } },
};
let enabled = new Set(store.get('layers', DEFAULT_ON));
let style = store.get('style', 'landuse');
const overlayLayers = {}, labelLayers = {};
let available = [], places = [], navs = [], fields = [];
let overlay = {};                                    // airfield layer: geometry per airfield (extraction)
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

const KINDS = [['civil', 'Zivil'], ['military', 'Militär'], ['soviet', 'Ehem. sowjetisch'], ['airfield', 'Flugplatz'],
  ['road', 'Straßenstrecke'], ['grass', 'Graspiste'], ['heli', 'Hubschrauber']];
let kindsOn = new Set(store.get('kinds', KINDS.map((k) => k[0])));
const kindOk = (a) => kindsOn.has(a.kind);

function renderLayerPanel() {
  const row = ([k, n], ok) => `<label class="${ok ? '' : 'na'}"><input type="checkbox" data-k="${k}" ${enabled.has(k) ? 'checked' : ''} ${ok ? '' : 'disabled'}> ${n}</label>`;
  $('layers').innerHTML = '<h4>Ebenen (ME-Karte)</h4>' + OVERLAYS.map((o) => row(o, available.includes(o[0]))).join('')
    + '<h4>Beschriftung</h4>' + LABELS.map((o) => row(o, true)).join('')
    + '<h4>Flugplatztypen</h4>' + KINDS.map(([k, n]) => {
      const c = fields.filter((a) => a.kind === k).length;
      return `<label class="${c ? '' : 'na'}"><input type="checkbox" data-kind="${k}" ${kindsOn.has(k) ? 'checked' : ''} ${c ? '' : 'disabled'}> ${n} <small>${c}</small></label>`;
    }).join('');
  $('layers').querySelectorAll('input[data-k]').forEach((cb) => {
    cb.onchange = () => { cb.checked ? enabled.add(cb.dataset.k) : enabled.delete(cb.dataset.k); applyLayers(); };
  });
  $('layers').querySelectorAll('input[data-kind]').forEach((cb) => {
    cb.onchange = () => {
      cb.checked ? kindsOn.add(cb.dataset.kind) : kindsOn.delete(cb.dataset.kind);
      store.set('kinds', [...kindsOn]); updateLabels();
    };
  });
}

// labels: only those in view, at a zoom where they do not clutter
function updateLabels() {
  if (!map) return;
  // layer choices stored by an older version have no 'airfields' key: switch it on once
  if (!store.get('airfields-seen', false)) { enabled.add('airfields'); store.set('airfields-seen', true); store.set('layers', [...enabled]); }
  if (!store.get('afmap-seen', false)) { enabled.add('afmap'); store.set('afmap-seen', true); store.set('layers', [...enabled]); }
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
  show('airfields', 0, fields.filter(kindOk).sort((a, c) => order[a.kind] - order[c.kind]), (a) => {
    let text = z >= 9 ? `${a.name}${a.code ? ' ' + a.code : ''}` : z >= 6 ? (a.code || a.name) : '';
    if (text && !afFree(a, text.length * 6.6)) text = '';
    const html = NavSym.airfield(a.kind) + (text ? `<span class="af-label">${text}</span>` : '');
    const m = L.marker([a.x, a.z], { keyboard: false, icon: L.divIcon({ className: 'airfield', html, iconSize: [24, 24], iconAnchor: [12, 12] }) });
    m.on('click', (e) => { L.DomEvent.stopPropagation(e); showInfo(a); });
    m.on('mouseover', (e) => showHover(a, e.originalEvent));
    m.on('mouseout', hideHover);
    m.on('dblclick', (e) => { L.DomEvent.stop(e); goTo({ kind: 'af', it: a }); });   // zoom onto it, as the search does
    return m;
  });
  drawAirfields(b, z);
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

// airfield layer as on the charts, from the extracted data: runways black (grass green, dashed) from zoom 9,
// runway designators and taxiways from 11, buildings from 12, stand numbers (at the stand, no placement) from 13
let afVec = null, afCanvas = null;
function drawAirfields(b, z) {
  if (!afCanvas) afCanvas = L.canvas({ padding: 0.3 });
  if (!afVec) afVec = L.layerGroup().addTo(map);
  afVec.clearLayers();
  if (!labelLayers.afmap) labelLayers.afmap = L.layerGroup().addTo(map);
  const lab = labelLayers.afmap;
  lab.clearLayers();
  const on = enabled.has('afmap');
  if (!on && !(enabled.has('airfields') && z >= 11)) return;
  const pos = Object.fromEntries(fields.map((a) => [a.name, a]));
  let n = 0;
  for (const [name, o] of Object.entries(overlay)) {
    const a = pos[name];
    if (a && !kindOk(a)) continue;
    const c = a ? [a.x, a.z] : (o.runways[0] && o.runways[0].a) || (o.stands[0] && [o.stands[0][0], o.stands[0][1]]);
    if (!c || !b.pad(0.5).contains(c)) continue;
    for (const r of o.runways) {
      const dx = r.b[0] - r.a[0], dz = r.b[1] - r.a[1], L_ = Math.hypot(dx, dz) || 1;
      if (on && z >= 9) {
        const nx = -dz / L_ * r.w / 2, nz = dx / L_ * r.w / 2;
        const poly = [[r.a[0] + nx, r.a[1] + nz], [r.b[0] + nx, r.b[1] + nz], [r.b[0] - nx, r.b[1] - nz], [r.a[0] - nx, r.a[1] - nz]];
        L.polygon(poly, r.grass ? { renderer: afCanvas, interactive: false, color: '#2f6b1f', weight: 1.2, dashArray: '5,3', fillColor: '#a9cf8a', fillOpacity: 1 }
          : { renderer: afCanvas, interactive: false, stroke: false, fillColor: '#000', fillOpacity: 1 }).addTo(afVec);
      }
      if (enabled.has('airfields') && z >= 11) {
        // designators centred in front of the runway ends, 120 m out along the axis
        for (const [nm, e, s] of [[r.na, r.a, -1], [r.nb, r.b, 1]]) {
          if (!nm) continue;
          L.marker([e[0] + s * dx / L_ * 120, e[1] + s * dz / L_ * 120], { interactive: false, keyboard: false,
            icon: L.divIcon({ className: 'rwy-label', html: `<span>${nm}</span>`, iconSize: [0, 0] }) }).addTo(lab);
        }
      }
    }
    if (!on) continue;
    if (z >= 11) for (const t of o.taxi) L.polyline(t, { renderer: afCanvas, interactive: false, color: '#7a7a7a', weight: 1 }).addTo(afVec);
    if (z >= 12) for (const bl of o.buildings) L.polygon(bl, { renderer: afCanvas, interactive: false, stroke: false, fillColor: '#000', fillOpacity: 1 }).addTo(afVec);
    if (z >= 13) {
      for (const [x, zz, nm] of o.stands) {
        if (!b.contains([x, zz]) || ++n > 2000) continue;
        L.marker([x, zz], { interactive: false, keyboard: false,
          icon: L.divIcon({ className: 'stand-label', html: `<span>${esc(nm)}</span>`, iconSize: [0, 0] }) }).addTo(lab);
      }
    }
  }
}

// background extraction when a map is opened (once per map): progress bar with a note
async function loadOverlay(name) {
  overlay = await invoke('airfield_overlay', { name });
  if (info && info.name === name) updateLabels();
}
let xLast = 0;
window.__TAURI__.event.listen('extract-progress', async (e) => {
  const p = e.payload;
  if (!info || p.map !== info.name) return;
  const bar = $('xbar');
  if (p.done) {
    bar.classList.remove('open');
    if (p.error) { $('status').textContent = `Einlesen fehlgeschlagen: ${p.error}`; return; }
    if (p.total) {                                   // something was extracted: names, kinds and layer are new
      fields = await invoke('airfields', { name: info.name });
      for (const k in details) delete details[k];
      renderLayerPanel();
    }
    loadOverlay(info.name);
    return;
  }
  bar.classList.add('open');
  const mmss = (s) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  bar.querySelector('.t').textContent = p.n
    ? `Flugplatzdaten werden eingelesen: ${p.n} / ${p.total} · ${p.what}${p.left != null ? ` · noch ca. ${mmss(p.left)}` : ''}`
    : `${p.what} …`;
  bar.querySelector('.pbar div').style.width = `${p.total ? 100 * p.n / p.total : 0}%`;
  bar.querySelector('.sub').textContent = 'Das geschieht nur einmal pro Karte (und nach einem DCS-Update). Die Karte ist währenddessen benutzbar.';
  if (p.n - xLast >= 20) { xLast = p.n; loadOverlay(info.name); }
});

// view: start view from the command line {center: [x, z] | ll: [lat, lon], zoom}
async function openMap(name, view = null) {
  $('status').textContent = `${name} wird geladen …`;
  info = await invoke('open_map', { name });
  $('status').textContent = '';
  store.set('map', name);
  $('batch').classList.remove('open'); $('batch-btn').classList.remove('active'); batchSel = new Set();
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
  afVec = null; afCanvas = null; overlay = {}; xLast = 0;
  renderLayerPanel();
  updateLabels();
  loadOverlay(name);
  invoke('extract_map', { name });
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
  $('settings-btn').onclick = () => openSettings();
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
  $('batch-btn').onclick = () => { if (info) openBatch(); };
  document.addEventListener('keydown', (e) => {
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT') return;
    if (e.key === 'm' || e.key === 'M') toggleMeasure();
  });
  if (maps.length) openMap(sel.value, args);
  else { $('status').textContent = NO_DCS; openSettings(); }
}
init();

// ---------------------------------------------------------------- airfield details, info box, search
async function loadDetails(a) {
  if (!(a.name in details)) details[a.name] = await invoke('airfield_details', { name: info.name, airfield: a.name });
  return details[a.name];
}

const KIND_NAMES = { civil: 'Ziviler Flughafen', military: 'Militärflugplatz', soviet: 'Ehem. sowjetischer Flugplatz',
  airfield: 'Flugplatz', road: 'Straßenstrecke', grass: 'Graspiste', heli: 'Hubschrauberlandeplatz' };

// name, kind and data table of an airfield: the hover card and the top of the info box
function infoHead(a, d) {
  const row = (k, v) => (v ? `<tr><th>${k}</th><td>${v}</td></tr>` : '');
  let h = `<h3>${a.name}${a.code ? ` <span>${a.code}</span>` : ''}</h3>`;
  if (a.second_name) h += `<div class="sub">${a.second_name}</div>`;
  h += `<div class="sub">${KIND_NAMES[a.kind] || a.kind}</div><table>`;
  if (d) {
    if (d.elevation_m != null) h += row('Höhe', `${Math.round(d.elevation_m * 3.28084)} ft (${Math.round(d.elevation_m)} m)`);
    for (const r of d.runways || []) {
      const len = r.length ? `${Math.round(r.length)} m (${Math.round(r.length * 3.28084)} ft)` : '';
      h += row(`Piste ${r.name_a}/${r.name_b}`, `${len}${r.width ? ` × ${Math.round(r.width)} m` : ''}${r.grass ? ' · Gras' : ''}`);
    }
    const f = d.radio_mhz || {};
    h += row('Frequenzen', ['VHF_HI', 'UHF', 'VHF_LOW', 'HF'].filter((k) => f[k]).map((k) => f[k].toFixed(3)).join(' · '));
  } else {
    h += row('Daten', 'noch nicht eingelesen');
  }
  return h + '</table>';
}

// hover card: shown while the mouse is over an airfield symbol
let hoverOn = null;
async function showHover(a, ev) {
  hoverOn = a;
  const d = await loadDetails(a);
  if (hoverOn !== a) return;
  const el = $('hover');
  el.innerHTML = infoHead(a, d);
  el.classList.add('open');
  const r = $('map').getBoundingClientRect(), w = el.offsetWidth, hh = el.offsetHeight;
  let x = ev.clientX - r.left + 16, y = ev.clientY - r.top + 16;
  if (x + w > r.width - 8) x = ev.clientX - r.left - w - 16;
  if (y + hh > r.height - 8) y = Math.max(8, r.height - hh - 8);
  el.style.left = `${x + r.left}px`; el.style.top = `${y + r.top}px`;
}
function hideHover() { hoverOn = null; $('hover').classList.remove('open'); }

async function showInfo(a) {
  hideHover();
  const d = await loadDetails(a);
  let h = `<button class="close" title="Schließen">×</button>` + infoHead(a, d);
  h += `<div class="render">${dateField()}<button class="gen" title="schreibt nach preview/${info.name}/single">Karten erzeugen</button>
    <div class="gen-out"></div></div>`;
  $('info').innerHTML = h;
  $('info').classList.add('open');
  $('info').querySelector('.close').onclick = () => $('info').classList.remove('open');
  bindDate($('info'));
  const gen = $('info').querySelector('.gen');
  if (gen) gen.onclick = () => renderCharts(a, gen, $('info').querySelector('.gen-out'));
  // sheets already in the cache: show them at once (the button renders them again if anything changed)
  const cached = await invoke('cached_sheets', { name: info.name, numbered: false, airfield: a.name });
  if (cached.length && $('info').querySelector('.gen') === gen) {
    gen.textContent = 'Karten neu erzeugen';
    showSheets($('info').querySelector('.gen-out'), 'single', cached, '');
  }
}

// search: airfields (name, code, second name, internal name) and place names, accents ignored
const norm = (s) => (s || '').normalize('NFD').replace(/[̀-ͯ]/g, '').toLowerCase();
function searchHits(q) {
  q = norm(q.trim());
  if (!q) {
    return [...fields].sort((a, b) => a.name.localeCompare(b.name))
      .map((a) => ({ s: 0, kind: 'af', label: `✈ ${a.name}${a.code ? ' ' + a.code : ''}`, it: a }));
  }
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
  return hits.sort((a, b) => b.s - a.s || a.label.localeCompare(b.label)).slice(0, 200);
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
    const s = list.querySelector('.sel');
    if (s) s.scrollIntoView({ block: 'nearest' });
  };
  const openAll = () => { hits = searchHits(inp.value); sel = 0; render(); };
  inp.oninput = () => { hits = searchHits(inp.value); sel = 0; render(); };
  inp.onkeydown = (e) => {
    if (e.key === 'ArrowDown') { sel = Math.min(sel + 1, hits.length - 1); render(); e.preventDefault(); }
    else if (e.key === 'ArrowUp') { sel = Math.max(sel - 1, 0); render(); e.preventDefault(); }
    else if (e.key === 'Enter' && hits[sel]) { goTo(hits[sel]); inp.blur(); }
    else if (e.key === 'Escape') { list.classList.remove('open'); inp.blur(); }
  };
  inp.onblur = () => list.classList.remove('open');
  inp.onfocus = openAll;
  inp.onclick = () => { if (!list.classList.contains('open')) openAll(); };
  $('search-drop').onmousedown = (e) => {
    e.preventDefault();
    if (list.classList.contains('open')) { list.classList.remove('open'); inp.blur(); } else { inp.focus(); openAll(); }
  };
  document.addEventListener('keydown', (e) => {
    if (e.ctrlKey && (e.key === 'f' || e.key === 'F')) { e.preventDefault(); inp.focus(); inp.select(); }
  });
}
initSearch();

// ---------------------------------------------------------------- chart preview (generator into the cache preview/<Map>/<variant>)
// variants: 'single' = one airfield from the info box, unnumbered; 'set' = batch from the sheet menu, numbered
const PREVIEW_BASE = `${TILE_BASE}/__preview`;
const sheetUrl = (variant, s, stamp) => `${PREVIEW_BASE}/${encodeURIComponent(info.name)}/${variant}/${encodeURIComponent(s)}.png?t=${stamp}`;
const esc = (t) => String(t).replace(/&/g, '&amp;').replace(/</g, '&lt;');

// progress lines of the generator ('render  [###   ] 3/10  20 %  00:05 elapsed, ~00:20 left  Hamburg')
let progressSink = null;
window.__TAURI__.event.listen('chart-progress', (e) => {
  const m = /^(\w+)\s+\[[# ]*\]\s+(\d+)\/(\d+)\s+(\d+) %.*(?:left|elapsed|total)\s{2,}(.*)$/.exec(e.payload);
  if (progressSink && m) progressSink({ phase: m[1], n: +m[2], total: +m[3], pct: +m[4], what: m[5] });
});

// thumbnails, preview and 'save as' below a finished run
function showSheets(out, variant, sheets, note) {
  const stamp = Date.now();
  out.innerHTML = (note ? `<div class="sub">${note}</div>` : '') + '<div class="thumbs">'
    + sheets.map((s, i) => `<img src="${sheetUrl(variant, s, stamp)}" title="${s}" data-i="${i}" loading="lazy">`).join('') + '</div>'
    + `<div class="save"><button class="save-btn">Speichern unter …</button>
       <label><input type="checkbox" class="save-svg"> mit SVG</label><div class="save-out sub"></div></div>`;
  out.querySelectorAll('.thumbs img').forEach((img) => { img.onclick = () => openSheets(variant, sheets, +img.dataset.i, stamp); });
  out.querySelector('.save-btn').onclick = () => saveCharts(variant === 'set', sheets, out);
}

async function renderCharts(a, btn, out) {
  btn.disabled = true;
  const t = performance.now();
  btn.textContent = 'Erzeuge Karten …';
  out.innerHTML = '<div class="sub">Der Generator läuft (bei neuen Plätzen mit Extraktion etwas länger).</div>';
  let r;
  try {
    r = await invoke('render_charts', { name: info.name, airfield: a.name });
  } catch (e) {
    r = { ok: false, sheets: [], log: String(e) };
  }
  btn.disabled = false;
  btn.textContent = 'Karten neu erzeugen';
  const secs = ((performance.now() - t) / 1000).toFixed(0);
  if (!r.ok) {
    out.innerHTML = `<div class="err">Fehlgeschlagen nach ${secs} s</div><pre>${esc(r.log)}</pre>`;
    return;
  }
  if (!details[a.name]) { delete details[a.name]; showInfo(a); return; }   // data were just extracted: show them
  showSheets(out, 'single', r.sheets, '');
}

// sheet viewer with paging (arrow buttons, ← →, Esc)
let sheetNav = null;
function openSheets(variant, sheets, i, stamp) {
  const v = $('sheet-view');
  const show = (k) => {
    i = (k + sheets.length) % sheets.length;
    v.innerHTML = `<div class="bar"><span>${i + 1} / ${sheets.length} · ${esc(sheets[i])}</span><span>
        <button class="prev" title="Vorheriges Blatt (←)">‹</button><button class="next" title="Nächstes Blatt (→)">›</button>
        <button class="close" title="Schließen (Esc)">×</button></span></div>
      <div class="pic"><img src="${sheetUrl(variant, sheets[i], stamp)}"></div>`;
    v.querySelector('.prev').onclick = () => show(i - 1);
    v.querySelector('.next').onclick = () => show(i + 1);
    v.querySelector('.close').onclick = () => { v.classList.remove('open'); sheetNav = null; };
    const im = v.querySelector('.pic img');
    im.onclick = () => im.classList.toggle('full');           // click: full resolution (scroll), click again: fit
    v.querySelectorAll('.prev, .next').forEach((b) => { b.disabled = sheets.length < 2; });
  };
  sheetNav = (d) => show(i + d);
  v.classList.add('open');
  show(i);
}
document.addEventListener('keydown', (e) => {
  if (!$('sheet-view').classList.contains('open')) return;
  if (e.key === 'Escape') { $('sheet-view').classList.remove('open'); sheetNav = null; }
  else if (e.key === 'ArrowLeft' && sheetNav) sheetNav(-1);
  else if (e.key === 'ArrowRight' && sheetNav) sheetNav(1);
});

// save cached sheets into a folder of the user's choice
async function saveCharts(numbered, sheets, out) {
  const msg = out.querySelector('.save-out'), svg = out.querySelector('.save-svg').checked;
  const dir = await invoke('pick_folder', { start: store.get('save-dir', null) });
  if (!dir) return;
  store.set('save-dir', dir);
  try {
    let r = await invoke('save_charts', { name: info.name, numbered, sheets, dir, svg, overwrite: false });
    if (r.exists.length) {
      const list = r.exists.length > 12 ? r.exists.slice(0, 12).join('\n') + `\n… (${r.exists.length} Dateien)` : r.exists.join('\n');
      if (!confirm(`Im Ordner gibt es schon:\n${list}\n\nÜberschreiben?`)) { msg.textContent = 'Nicht gespeichert.'; return; }
      r = await invoke('save_charts', { name: info.name, numbered, sheets, dir, svg, overwrite: true });
    }
    msg.innerHTML = `${r.saved.length} Dateien gespeichert in<br>${esc(dir)}`;
  } catch (e) {
    msg.innerHTML = `<span class="err">Fehler: ${esc(e)}</span>`;
  }
}

// ---------------------------------------------------------------- reference date of the magnetic variation, per map
// (default: mission_date of the preset); shown where sheets are made, stored in config.json
function dateField() {
  return `<div class="mdate"><span title="Bezugsdatum der Missweisung (magnetische Kurse, VAR im Nordpfeil)">Missweisung zum</span>
    <input type="date" class="mdate-in"><button class="mdate-reset" title="Datum aus dem Preset">↺</button></div>`;
}
async function bindDate(root) {
  const inp = root.querySelector('.mdate-in'), rst = root.querySelector('.mdate-reset');
  if (!inp) return;
  const load = async () => {
    const d = await invoke('map_date', { name: info.name });
    inp.value = d.date || '';
    rst.disabled = !d.preset || d.date === d.preset;
    rst.title = d.preset ? `Datum aus dem Preset: ${d.preset}` : 'kein Datum im Preset';
  };
  inp.onchange = async () => { await invoke('set_map_date', { name: info.name, date: inp.value || null }); load(); };
  rst.onclick = async () => { await invoke('set_map_date', { name: info.name, date: null }); load(); };
  load();
}

// ---------------------------------------------------------------- settings: DCS installation, data folder
const NO_DCS = 'DCS nicht gefunden: unter „Einstellungen“ den DCS-Ordner wählen';
async function openSettings() {
  const p = $('settings');
  const s = await invoke('settings');
  p.innerHTML = `<div class="box"><div class="head"><b>Einstellungen</b><button class="close" title="Schließen">×</button></div>
    <label class="sub">DCS-Installation (Ordner mit Mods\\terrains)</label>
    <div class="row"><input class="dcs" type="text" spellcheck="false" value="${esc(s.configured || s.dcs || '')}" placeholder="nicht gefunden">
      <button class="browse">Durchsuchen …</button></div>
    <div class="sub">${s.configured ? 'Selbst gewählt.' : s.dcs ? 'Automatisch gefunden.' : 'Nicht gefunden: bitte wählen.'}
      Leer lassen = automatisch suchen.</div>
    <label class="sub">Datenordner (Einstellungen, Presets, extrahierte Daten, erzeugte Blätter)</label>
    <div class="path">${esc(s.home)}</div>
    ${s.fallback ? '<div class="warn">Der Ordner des Programms ist nicht beschreibbar (z. B. unter C:\\Program Files): die Daten liegen deshalb hier.</div>' : ''}
    <div class="err"></div>
    <div class="go"><button class="save">Übernehmen</button></div></div>`;
  p.classList.add('open');
  const close = () => p.classList.remove('open');
  p.querySelector('.close').onclick = close;
  p.querySelector('.browse').onclick = async () => {
    const d = await invoke('pick_folder', { start: p.querySelector('.dcs').value || null, title: 'DCS-Installation wählen' });
    if (d) p.querySelector('.dcs').value = d;
  };
  p.querySelector('.save').onclick = async () => {
    try {
      await invoke('set_dcs_dir', { path: p.querySelector('.dcs').value });
    } catch (e) {
      p.querySelector('.err').textContent = String(e);
      return;
    }
    close();
    const maps = await invoke('list_maps');
    const sel = $('map-select');
    const cur = sel.value;
    sel.innerHTML = maps.map((m) => `<option>${m}</option>`).join('');
    if (maps.length) { sel.value = maps.includes(cur) ? cur : maps[0]; openMap(sel.value); }
    else $('status').textContent = NO_DCS;
  };
}

// ---------------------------------------------------------------- sheet menu: several airfields at once, numbered
let batchSel = new Set();
async function openBatch() {
  const p = $('batch');
  if (p.classList.contains('open')) { p.classList.remove('open'); $('batch-btn').classList.remove('active'); return; }
  p.classList.add('open'); $('batch-btn').classList.add('active');
  const cached = new Set(await invoke('cached_airfields', { name: info.name, numbered: false }));
  const list = [...fields].sort((a, b) => a.name.localeCompare(b.name));
  batchSel = new Set([...batchSel].filter((n) => list.some((a) => a.name === n)));
  p.innerHTML = `<div class="head"><b>Blätter erstellen · ${esc(info.name)}</b><button class="close" title="Schließen">×</button></div>
    <div class="sub">GND- und PAR-Blätter ohne Nummer. ● = im Cache. Typen wie unter „Ebenen“.</div>
    <div class="kinds">${KINDS.filter(([k]) => list.some((a) => a.kind === k)).map(([k, n]) =>
      `<label><input type="checkbox" data-kind="${k}" ${kindsOn.has(k) ? 'checked' : ''}> ${n}</label>`).join('')}</div>
    <div class="tools"><input class="filter" type="search" placeholder="Filter" spellcheck="false">
      <button class="all">Alle</button><button class="none">Keine</button></div>
    <div class="list">${list.map((a) => `<label data-n="${esc(a.name)}" data-kind="${a.kind}">
      <input type="checkbox" ${batchSel.has(a.name) ? 'checked' : ''}>
      <span>${esc(a.name)}</span><small>${a.code || ''}</small><i>${cached.has(a.name) ? '●' : ''}</i></label>`).join('')}</div>
    ${dateField()}<div class="go"><button class="run">Erzeugen</button></div><div class="bar-wrap"><div class="pbar"><div></div></div><div class="ptext sub"></div></div>
    <div class="result"></div>`;
  bindDate(p);
  const rows = [...p.querySelectorAll('.list label')];
  const count = () => { p.querySelector('.run').textContent = `Erzeugen (${batchSel.size})`; p.querySelector('.run').disabled = !batchSel.size; };
  rows.forEach((r) => {
    const cb = r.querySelector('input');
    cb.onchange = () => { cb.checked ? batchSel.add(r.dataset.n) : batchSel.delete(r.dataset.n); count(); };
  });
  const visible = () => rows.filter((r) => r.style.display !== 'none' && !r.classList.contains('na'));
  const refilter = () => {
    const q = norm(p.querySelector('.filter').value);
    rows.forEach((r) => {
      const show = kindsOn.has(r.dataset.kind) && (!q || norm(r.textContent).includes(q));
      r.style.display = show ? '' : 'none';
      if (!show && batchSel.delete(r.dataset.n)) r.querySelector('input').checked = false;   // hidden = not selected
    });
    count();
  };
  p.querySelector('.filter').oninput = refilter;
  p.querySelectorAll('.kinds input').forEach((cb) => {
    cb.onchange = () => {
      cb.checked ? kindsOn.add(cb.dataset.kind) : kindsOn.delete(cb.dataset.kind);
      store.set('kinds', [...kindsOn]); renderLayerPanel(); updateLabels(); refilter();
    };
  });
  p.querySelector('.all').onclick = () => { visible().forEach((r) => { r.querySelector('input').checked = true; batchSel.add(r.dataset.n); }); count(); };
  p.querySelector('.none').onclick = () => { visible().forEach((r) => { r.querySelector('input').checked = false; batchSel.delete(r.dataset.n); }); count(); };
  p.querySelector('.close').onclick = () => { p.classList.remove('open'); $('batch-btn').classList.remove('active'); };
  p.querySelector('.run').onclick = () => runBatch(p);
  refilter();
}

async function runBatch(p) {
  const names = [...batchSel].sort();
  const run = p.querySelector('.run'), bar = p.querySelector('.pbar div'), txt = p.querySelector('.ptext'), res = p.querySelector('.result');
  run.disabled = true; run.textContent = 'Läuft …';
  p.querySelector('.bar-wrap').classList.add('on');
  bar.style.width = '0%'; txt.textContent = 'Start …'; res.innerHTML = '';
  const t = performance.now();
  progressSink = (g) => {
    bar.style.width = `${g.phase === 'extract' ? g.pct / 2 : g.pct}%`;
    txt.textContent = `${g.phase === 'extract' ? 'Extraktion' : 'Karten'} ${g.n}/${g.total} · ${g.what}`;
  };
  let r;
  try {
    r = await invoke('render_batch', { name: info.name, airfields: names });
  } catch (e) {
    r = { ok: false, sheets: [], log: String(e) };
  }
  progressSink = null;
  bar.style.width = '100%';
  const secs = ((performance.now() - t) / 1000).toFixed(0);
  run.disabled = false; run.textContent = `Erzeugen (${batchSel.size})`;
  if (!r.ok) {
    txt.textContent = '';
    res.innerHTML = `<div class="err">Fehlgeschlagen nach ${secs} s</div><pre>${esc(r.log)}</pre>`;
    return;
  }
  txt.textContent = `${names.length} Plätze, ${r.sheets.length} Blätter in ${secs} s (unveränderte aus dem Cache)`;
  showSheets(res, 'single', r.sheets, '');
  const cached = new Set(await invoke('cached_airfields', { name: info.name, numbered: false }));
  p.querySelectorAll('.list label').forEach((l) => { l.querySelector('i').textContent = cached.has(l.dataset.n) ? '●' : ''; });
}
