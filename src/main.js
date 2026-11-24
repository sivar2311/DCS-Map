// DCS Map Viewer frontend: Leaflet on a simple CRS in DCS metres (lat = x north, lng = z east).
const { invoke } = window.__TAURI__.core;
const IS_WINDOWS = navigator.userAgent.includes('Windows');
const TILE_BASE = IS_WINDOWS ? 'http://tile.localhost' : 'tile://localhost';

const $ = (id) => document.getElementById(id);
let map, base, info, measuring = false, mPts = [], mLayer;

// drawing order bottom to top
// texts: layer.<key> in src/i18n/*.json
const OVERLAYS = ['water', 'towns', 'power', 'rail', 'roads', 'borders', 'mgrs', 'lines'].map((k) => [k]);
const LABELS = ['afmap', 'airfields', 'placenames', 'navaids'].map((k) => [k]);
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

function tileOpts(z, layer) {
  const closeUp = layer === 'satellite';
  const native = closeUp ? info.dcs_sat_max_zoom : info.max_zoom;
  return { maxNativeZoom: native, maxZoom: closeUp || !layer ? info.dcs_sat_max_zoom : native + 1,
    tileSize: 256, noWrap: true, keepBuffer: 1, zIndex: z };
}

function setStyle(s) {
  style = s; store.set('style', s);
  if (base) map.removeLayer(base);
  const opts = tileOpts(1, s);
  map.setMaxZoom(opts.maxZoom);
  base = L.tileLayer(tileUrl(s), opts).addTo(map);
  if (map && map._loaded) applyLayers();   // overlays depend on the style
}

const vectorLayerAvailable = (k) => available.includes(k)
  && !((style === 'satellite' || style === 'vectorsat') && k === 'towns');

function applyLayers() {
  store.set('layers', [...enabled]);
  OVERLAYS.forEach(([k], i) => {
    const on = enabled.has(k) && vectorLayerAvailable(k);
    if (on && !overlayLayers[k]) overlayLayers[k] = L.tileLayer(tileUrl(k), tileOpts(10 + i));
    if (overlayLayers[k]) {
      if (on && !map.hasLayer(overlayLayers[k])) overlayLayers[k].addTo(map);
      if (!on && map.hasLayer(overlayLayers[k])) map.removeLayer(overlayLayers[k]);
    }
  });
  for (const [k] of OVERLAYS) {
    const cb = $('layers').querySelector(`input[data-k="${k}"]`);
    if (!cb) continue;
    cb.disabled = !vectorLayerAvailable(k);
    cb.closest('label').classList.toggle('na', cb.disabled);
  }
  updateLabels();
}

// texts: kind.<key> (filter), kindname.<key> (info box)
const KINDS = ['civil', 'military', 'airfield', 'road', 'grass', 'heli'].map((k) => [k]);
let kindsOn = new Set(store.get('kinds', KINDS.map((k) => k[0])));
const kindOk = (a) => kindsOn.has(a.kind);

function renderLayerPanel() {
  const row = ([k], ok) => `<label class="${ok ? '' : 'na'}"><input type="checkbox" data-k="${k}" ${enabled.has(k) ? 'checked' : ''} ${ok ? '' : 'disabled'}> ${t(`layer.${k}`)}</label>`;
  $('layers').innerHTML = `<h4>${t('layers.me')}</h4>` + OVERLAYS.map((o) => row(o, vectorLayerAvailable(o[0]))).join('')
    + `<h4>${t('layers.labels')}</h4>` + LABELS.map((o) => row(o, true)).join('');
  $('layers').querySelectorAll('input[data-k]').forEach((cb) => {
    cb.onchange = () => { cb.checked ? enabled.add(cb.dataset.k) : enabled.delete(cb.dataset.k); applyLayers(); };
  });
  renderSubbar();
}

// second header row: year of the magnetic variation (for shown and exported sheets) and the airfield types
// (they filter the whole map: symbols, airfield layer, search, export list). hooks.year / hooks.kinds: callbacks
// of the open info box and export window
const hooks = { year: {}, kinds: {} };
const runHooks = (h) => Object.values(h).forEach((f) => f && f());
function renderSubbar() {
  const bar = $('subbar');
  if (!info) { bar.innerHTML = ''; return; }
  if (!bar.querySelector('.ypick')) {
    bar.innerHTML = yearField() + '<div class="kinds"></div>';
    bindYear(bar, () => runHooks(hooks.year));
  }
  const k = bar.querySelector('.kinds');
  // only the types this map has (kinds missing from its preset, e.g. no 'road', are not shown at all)
  const counts = new Map();
  for (const a of fields) counts.set(a.kind, (counts.get(a.kind) || 0) + 1);
  k.innerHTML = KINDS.filter(([kk]) => counts.has(kk)).map(([kk]) => {
    const c = counts.get(kk);
    return `<label><input type="checkbox" data-kind="${kk}" ${kindsOn.has(kk) ? 'checked' : ''}> ${t(`kind.${kk}`)} <small>${c}</small></label>`;
  }).join('');
  k.querySelectorAll('input[data-kind]').forEach((cb) => {
    cb.onchange = () => {
      cb.checked ? kindsOn.add(cb.dataset.kind) : kindsOn.delete(cb.dataset.kind);
      store.set('kinds', [...kindsOn]); updateLabels(); runHooks(hooks.kinds);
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
  const order = { civil: 0, military: 1, airfield: 2, road: 3, grass: 4, heli: 5 };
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
// runway designators and taxiways from 11, buildings and stand numbers (at the stand, no placement) from 12
let afVec = null, afCanvas = null;
function drawAirfields(b, z) {
  if (!afCanvas) afCanvas = L.canvas({ padding: 0.3 });
  if (!afVec) afVec = L.layerGroup().addTo(map);
  afVec.clearLayers();
  if (!labelLayers.afmap) labelLayers.afmap = L.layerGroup().addTo(map);
  const lab = labelLayers.afmap;
  lab.clearLayers();
  const on = enabled.has('afmap');
  // Neither satellite style needs chart geometry over its own pavement.
  const vectorGeometry = !((style === 'satellite' || style === 'vectorsat') && z >= 8);
  if (!on && !(enabled.has('airfields') && z >= 11)) return;
  const pos = Object.fromEntries(fields.map((a) => [a.name, a]));
  let n = 0;
  for (const [name, o] of Object.entries(overlay)) {
    const a = pos[name];
    if (a && !kindOk(a)) continue;
    const c = a ? [a.x, a.z] : (o.runways[0] && o.runways[0].a) || (o.stands[0] && [o.stands[0][0], o.stands[0][1]]);
    if (!c) continue;
    // whole airfield box, not only its centre: zoomed in, the centre is often outside the view
    if (!o._bb) {
      const pts = [c, ...o.runways.flatMap((r) => [r.a, r.b]), ...o.stands.map((s) => [s[0], s[1]]), ...o.taxi.flat()];
      o._bb = L.latLngBounds(pts).pad(0.1);
    }
    if (!b.intersects(o._bb)) continue;
    for (const r of o.runways) {
      const dx = r.b[0] - r.a[0], dz = r.b[1] - r.a[1], L_ = Math.hypot(dx, dz) || 1;
      if (on && z >= 9 && vectorGeometry) {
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
    if (z >= 11 && vectorGeometry) for (const t of o.taxi) L.polyline(t, { renderer: afCanvas, interactive: false, color: '#7a7a7a', weight: 1 }).addTo(afVec);
    if (z >= 12 && vectorGeometry) for (const bl of o.buildings) L.polygon(bl, { renderer: afCanvas, interactive: false, stroke: false, fillColor: '#000', fillOpacity: 1 }).addTo(afVec);
    if (z >= 12) {
      for (const [x, zz, nm] of o.stands) {
        if (!b.contains([x, zz]) || ++n > 2000) continue;
        L.marker([x, zz], { interactive: false, keyboard: false,
          icon: L.divIcon({ className: 'stand-label', html: `<span>${esc(nm)}</span>`, iconSize: [0, 0] }) }).addTo(lab);
      }
    }
  }
}

// remaining time of a progress bar (' · about 1:05 left'), empty when unknown
const leftText = (s) => (s == null ? '' : t('progress.left', { time: `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }));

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
    if (p.error) { $('status').textContent = t('extract.failed', { error: I18n.err(p.error) }); return; }
    if (p.total) {                                   // something was extracted: names, kinds and layer are new
      fields = await invoke('airfields', { name: info.name });
      for (const k in details) delete details[k];
      renderLayerPanel();
      openBatch();                                   // the airfield list with the new names and kinds
    }
    loadOverlay(info.name);
    return;
  }
  bar.classList.add('open');
  const what = p.what === '@loading' ? t('extract.loading') : p.what;
  bar.querySelector('.t').textContent = p.n
    ? t('extract.progress', { n: p.n, total: p.total, what, left: leftText(p.left) })
    : `${what} …`;
  bar.querySelector('.pbar div').style.width = `${p.total ? 100 * p.n / p.total : 0}%`;
  bar.querySelector('.sub').textContent = t('extract.note');
  if (p.n - xLast >= 20) { xLast = p.n; loadOverlay(info.name); }
});

// background drawing of every sheet (after the extraction, once per map and update): same progress bar
window.__TAURI__.event.listen('draw-progress', (e) => {
  const p = e.payload;
  if (!info || p.map !== info.name) return;
  const bar = $('xbar');
  if (p.done) { bar.classList.remove('open'); return; }
  bar.classList.add('open');
  bar.querySelector('.t').textContent = t('draw.progress', { n: p.n, total: p.total, what: p.what, left: leftText(p.left) });
  bar.querySelector('.pbar div').style.width = `${p.total ? 100 * p.n / p.total : 0}%`;
  bar.querySelector('.sub').textContent = t('draw.note');
});

// view: start view from the command line {center: [x, z] | ll: [lat, lon], zoom}
async function openMap(name, view = null) {
  $('status').textContent = t('map.loading', { name });
  info = await invoke('open_map', { name });
  $('status').textContent = '';
  store.set('map', name);
  batchSel = new Set();
  $('subbar').innerHTML = ''; hooks.year = {}; hooks.kinds = {};
  if (map) map.remove();
  for (const k in overlayLayers) delete overlayLayers[k];
  for (const k in labelLayers) delete labelLayers[k];
  base = null;
  map = L.map('map', { crs: crsFor(info.top_mpp), minZoom: 0, maxZoom: info.max_zoom + 1, zoomSnap: 1, attributionControl: false });
  if (!info.styles.includes(style)) style = info.styles[0];
  renderStyles();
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
  const showZoom = () => { $('zoom').textContent = t('map.zoom', { z: map.getZoom() }); };
  map.on('zoomend', showZoom); showZoom();
  mLayer = L.layerGroup().addTo(map);
  mPts = [];
  available = []; renderLayerPanel();
  [places, navs, fields] = await Promise.all([invoke('towns', { name }), invoke('navaids', { name }), invoke('airfields', { name })]);
  for (const k in details) delete details[k];
  afVec = null; afCanvas = null; overlay = {}; xLast = 0;
  renderLayerPanel();
  updateLabels();
  openBatch();
  loadOverlay(name);
  invoke('extract_map', { name });
  available = await invoke('map_layers', { name });   // reads the ME vector map (first time: a few seconds)
  renderLayerPanel();
  applyLayers();
}

function renderStyles() {
  const sel = $('style-select');
  sel.innerHTML = info.styles.map((s) => `<option value="${s}">${t(`style.${s}`)}</option>`).join('');
  sel.value = style;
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
      txt = `${(g.dist / 1000).toFixed(2)} km  ${(g.dist / 1852).toFixed(2)} NM  ${t('measure.bearing', { deg: g.bearing.toFixed(0).padStart(3, '0') })}`;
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
  await I18n.use((await invoke('settings')).lang);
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
  $('batch-btn').onclick = () => { if (info && exportSel.length) saveCharts(exportSel, $('batch')); };
  document.addEventListener('keydown', (e) => {
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT') return;
    if (e.key === 'm' || e.key === 'M') toggleMeasure();
  });
  if (maps.length) openMap(sel.value, args);
  else { $('status').textContent = t('map.no_dcs'); openSettings(); }
}
init();

// ---------------------------------------------------------------- airfield details, info box, search
async function loadDetails(a) {
  if (!(a.name in details)) details[a.name] = await invoke('airfield_details', { name: info.name, airfield: a.name });
  return details[a.name];
}

// name, kind and data table of an airfield: the hover card and the top of the info box
function infoHead(a, d) {
  const row = (k, v) => (v ? `<tr><th>${k}</th><td>${v}</td></tr>` : '');
  let h = `<h3>${a.name}${a.code ? ` <span>${a.code}</span>` : ''}</h3>`;
  if (a.second_name) h += `<div class="sub">${a.second_name}</div>`;
  h += `<div class="sub">${t(`kindname.${a.kind}`)}</div><table>`;
  if (d) {
    if (d.elevation_m != null) h += row(t('info.elev'), `${Math.round(d.elevation_m * 3.28084)} ft (${Math.round(d.elevation_m)} m)`);
    for (const r of d.runways || []) {
      const len = r.length ? `${Math.round(r.length)} m (${Math.round(r.length * 3.28084)} ft)` : '';
      h += row(t('info.runway', { name: `${r.name_a}/${r.name_b}` }), `${len}${r.width ? ` × ${Math.round(r.width)} m` : ''}${r.grass ? ` · ${t('info.grass')}` : ''}`);
    }
    const f = d.radio_mhz || {};
    h += row(t('info.freq'), ['VHF_HI', 'UHF', 'VHF_LOW', 'HF'].filter((k) => f[k]).map((k) => f[k].toFixed(3)).join(' · '));
  } else {
    h += row(t('info.data'), t('info.not_read'));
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

// ---------------------------------------------------------------- chart sheets: cache per year (cache\<Map>\<year>\svg)
// names '<name>[_<code>]_<year>_<GND|PAR>_P<n>'; the cache holds SVG only, PNG / PDF are made when saving
const PREVIEW_BASE = `${TILE_BASE}/__preview`;
const thumbUrl = (year, s, stamp) => `${PREVIEW_BASE}/${encodeURIComponent(info.name)}/${year}/${encodeURIComponent(s)}.thumb.png?t=${stamp}`;
const sheetUrl = (year, s, stamp) => `${PREVIEW_BASE}/${encodeURIComponent(info.name)}/${year}/${encodeURIComponent(s)}.svg?t=${stamp}`;
const esc = (t) => String(t).replace(/&/g, '&amp;').replace(/</g, '&lt;');
const afKey = (s) => s.replace(/_(GND|PAR)_P\d+$/, '');
// saved file name: year and page before the kind ('Celle_ETHC_GND_P1' -> 'Celle_ETHC_1999_P1_GND'), so that a
// folder lists the sheets of an airfield in page order
const exportName = (s, y) => s.replace(/_(GND|PAR)_P(\d+)$/, `_${y}_P$2_$1`);
let curYear = null;                                  // year of the variation set into shown and saved sheets

// progress lines of the generator ('render  [###   ] 3/10  20 %  00:05 elapsed  Hamburg')
let progressSink = null;
window.__TAURI__.event.listen('chart-progress', (e) => {
  const m = /^(\w+)\s+\[[# ]*\]\s+(\d+)\/(\d+)\s+(\d+) %.*(?:left|elapsed|total)\s{2,}(.*)$/.exec(e.payload);
  if (progressSink && m) progressSink({ phase: m[1], n: +m[2], total: +m[3], pct: +m[4], what: m[5] });
});

// thumbnails (grouped per airfield when asked), sheet viewer and 'save as' for a list of sheets
// saveHost: where the 'save as' bar goes (the sheet menu keeps it below its scrolling preview)
function showSheets(out, sheets, grouped, saveHost = out) {
  if (saveHost && saveHost !== out) saveHost.innerHTML = '';
  if (!sheets.length) { out.innerHTML = ''; return; }
  const stamp = Date.now(), year = curYear;
  const thumb = (s, i) => `<img src="${thumbUrl(year, s, stamp)}" title="${esc(s)}" data-i="${i}" loading="lazy">`;
  let body = '';
  if (grouped) {
    let i = 0;
    const groups = [];
    for (const s of sheets) {
      const k = afKey(s);
      if (!groups.length || groups[groups.length - 1].k !== k) groups.push({ k, list: [] });
      groups[groups.length - 1].list.push([s, i++]);
    }
    body = groups.map((g) => `<div class="tgroup"><div class="sub">${esc(g.k.replace(/_/g, ' '))}</div><div class="thumbs">`
      + g.list.map(([s, j]) => thumb(s, j)).join('') + '</div></div>').join('');
  } else {
    body = '<div class="thumbs">' + sheets.map(thumb).join('') + '</div>';
  }
  const bar = `<div class="save"><button class="save-btn">${t('save.button')}</button><div class="save-out sub"></div></div>`;
  out.innerHTML = body + (saveHost === out ? bar : '');
  if (saveHost && saveHost !== out) saveHost.innerHTML = bar;
  out.querySelectorAll('.thumbs img').forEach((img) => { img.onclick = () => openSheets(year, sheets, +img.dataset.i, stamp); });
  if (saveHost) saveHost.querySelector('.save-btn').onclick = () => saveCharts(sheets, saveHost);
}

// sheet viewer with paging (arrow buttons, ← →, Esc)
let sheetNav = null;
function openSheets(year, sheets, i, stamp) {
  const v = $('sheet-view');
  const show = (k) => {
    i = (k + sheets.length) % sheets.length;
    v.innerHTML = `<div class="bar"><span>${i + 1} / ${sheets.length} · ${esc(sheets[i])}</span><span>
        <button class="prev" title="${t('sheet.prev')}">‹</button><button class="next" title="${t('sheet.next')}">›</button>
        <button class="close" title="${t('sheet.close')}">×</button></span></div>
      <div class="pic"><img src="${sheetUrl(year, sheets[i], stamp)}"></div>`;
    v.querySelector('.prev').onclick = () => show(i - 1);
    v.querySelector('.next').onclick = () => show(i + 1);
    v.querySelector('.close').onclick = () => { v.classList.remove('open'); sheetNav = null; };
    const im = v.querySelector('.pic img');
    im.onclick = () => im.classList.toggle('full');           // click: full size (scroll), click again: fit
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

// ---------------------------------------------------------------- save: Windows save dialog, then a confirmation
// file types PNG, SVG, PDF (je Flugplatz), PDF (gesamt); the viewer lists what will be written (new / overwritten)
async function saveCharts(sheets, out) {
  const msg = out.querySelector('.save-out');
  const several = new Set(sheets.map(afKey)).size > 1;
  let kind = store.get('save-kind', 'png');
  if (!several && kind === 'pdf_all') kind = 'pdf_each';     // one airfield: a single PDF type
  if (!IS_WINDOWS) {
    kind = await chooseSaveKind(kind, several);
    if (!kind) return;
  }
  const file = kind === 'pdf_all' ? `${info.name}_${curYear}.pdf`
    : kind.startsWith('pdf') ? `${afKey(sheets[0])}_${curYear}.pdf` : `${exportName(sheets[0], curYear)}.${kind}`;
  let picked;
  try {
    picked = await invoke('save_dialog', { start: store.get('save-dir', null), file, kind, single: !several,
      labels: { title: t('dialog.save_as'), pdf_each: several ? t('dialog.pdf_each') : 'PDF (*.pdf)', pdf_all: t('dialog.pdf_all') } });
  } catch (e) { msg.innerHTML = `<span class="err">${t('ui.error', { e: esc(I18n.err(e)) })}</span>`; return; }
  if (!picked) return;
  const dir = picked.path.replace(/[\\/][^\\/]*$/, '');
  store.set('save-dir', dir);
  if (several || picked.kind !== 'pdf_each') store.set('save-kind', picked.kind);
  let plan;
  try {
    plan = await invoke('save_plan', { name: info.name, sheets, path: picked.path, kind: picked.kind });
  } catch (e) { msg.innerHTML = `<span class="err">${t('ui.error', { e: esc(I18n.err(e)) })}</span>`; return; }
  const ok = await confirmSave(plan, dir);
  if (!ok) { msg.textContent = t('save.not_saved'); return; }
  msg.textContent = '';
  const box = $('save-progress');
  box.innerHTML = `<div class="box"><div class="head"><b>${t('save.title')}</b></div><div class="t sub">${t('save.start')}</div>
    <div class="pbar"><div></div></div><div class="go"><button class="cancel">${t('ui.cancel')}</button></div></div>`;
  box.classList.add('open');
  box.querySelector('.cancel').onclick = () => { invoke('save_cancel'); box.querySelector('.t').textContent = t('save.cancelling'); };
  saveSink = (g) => {
    box.querySelector('.pbar div').style.width = `${g.total ? 100 * g.done / g.total : 0}%`;
    if (g.file) box.querySelector('.t').textContent = t('save.sheet', { file: g.file, n: Math.min(g.done + 1, g.total), total: g.total });
  };
  try {
    const r = await invoke('save_write', { name: info.name, sheets, path: picked.path, kind: picked.kind });
    const n = r.files.length;
    msg.innerHTML = (r.cancelled ? `${t('save.cancelled')} ` : '') + `${tn('save.done', n)}<br>${esc(dir)}`;
    if (!r.cancelled && n) invoke('open_saved', { files: r.files });   // a single PDF opens, else the folder
  } catch (e) { msg.innerHTML = `<span class="err">${t('ui.error', { e: esc(I18n.err(e)) })}</span>`; }
  saveSink = null;
  box.classList.remove('open');
}
let saveSink = null;
window.__TAURI__.event.listen('save-progress', (e) => { if (saveSink) saveSink(e.payload); });

function chooseSaveKind(kind, several) {
  return new Promise((resolve) => {
    const p = $('save-confirm');
    p.innerHTML = `<div class="box"><div class="head"><b>${t('dialog.save_as')}</b></div>
      <select aria-label="${esc(t('dialog.save_format'))}"><option value="png">PNG</option><option value="svg">SVG</option>
      <option value="pdf_each">${several ? t('dialog.pdf_each') : 'PDF'}</option>
      ${several ? `<option value="pdf_all">${t('dialog.pdf_all')}</option>` : ''}</select>
      <div class="go"><button class="cancel">${t('ui.cancel')}</button><button class="ok">${t('dialog.save_as')}</button></div></div>`;
    const select = p.querySelector('select');
    select.value = kind;
    p.classList.add('open');
    const done = (v) => { p.classList.remove('open'); document.removeEventListener('keydown', key, true); resolve(v); };
    const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); done(null); } };
    document.addEventListener('keydown', key, true);
    p.querySelector('.cancel').onclick = () => done(null);
    p.querySelector('.ok').onclick = () => done(select.value);
    select.focus();
  });
}

function confirmSave(plan, dir) {
  return new Promise((resolve) => {
    const p = $('save-confirm');
    const n = plan.filter((f) => f.exists).length;
    p.innerHTML = `<div class="box"><div class="head"><b>${t('save.title')}</b></div>
      <div class="sub">${tn('save.files', plan.length, { dir: esc(dir) })}${n ? ` · ${tn('save.overwritten', n)}` : ''}</div>
      <div class="files">${plan.map((f) => `<div class="${f.exists ? 'over' : 'new'}"><span>${esc(f.file.replace(/^.*[\\/]/, ''))}</span>
        <small>${f.exists ? t('save.overwrite') : t('save.new')}</small></div>`).join('')}</div>
      <div class="go"><button class="cancel">${t('ui.cancel')}</button><button class="ok">${t('save.title')}</button></div></div>`;
    p.classList.add('open');
    const done = (v) => { p.classList.remove('open'); document.removeEventListener('keydown', key, true); resolve(v); };
    const key = (e) => { if (e.key === 'Escape') { e.stopPropagation(); done(false); } else if (e.key === 'Enter') { e.stopPropagation(); done(true); } };
    document.addEventListener('keydown', key, true);
    p.querySelector('.cancel').onclick = () => done(false);
    p.querySelector('.ok').onclick = () => done(true);
    p.querySelector('.ok').focus();
  });
}

// ---------------------------------------------------------------- year of the magnetic variation, per map
// the sheets are drawn without variation; it is set in for this year when they are shown or saved (GND: course
// numbers and north arrow). Dropdown: preset year on top, then every year down to 1900; typing a year jumps to it
function yearField() {
  return `<div class="mdate"><span title="${t('year.tip')}">${t('year.label')}</span>
    <div class="ypick"><button class="ycur" type="button"></button><div class="ylist"></div></div></div>`;
}
async function bindYear(root, onChange) {
  const btn = root.querySelector('.ycur'), list = root.querySelector('.ylist');
  if (!btn) return () => {};
  let st = null, typed = '', typedAt = 0, sel = -1;
  const refresh = async () => {
    st = await invoke('map_years', { name: info.name, airfields: [] });
    curYear = st.year;
    btn.innerHTML = `${st.year}${st.year === st.preset ? ` <small>${t('year.preset')}</small>` : ''} ▾`;
  };
  const rows = () => {
    const out = [];
    if (st.preset != null) out.push({ y: st.preset, label: `${st.preset} <small>${t('year.preset')}</small>` }, { sep: true });
    for (let y = new Date().getFullYear(); y >= 1900; y--) if (y !== st.preset) out.push({ y, label: `${y}` });
    return out;
  };
  const choose = async (y) => {
    close();
    await invoke('set_map_year', { name: info.name, year: y });
    await refresh();
    onChange();
  };
  const render = () => {
    list.innerHTML = rows().map((x) => (x.sep ? '<hr>' : `<div data-y="${x.y}" class="${x.y === st.year ? 'cur' : ''}">${x.label}</div>`)).join('');
    list.querySelectorAll('div[data-y]').forEach((d) => { d.onmousedown = (e) => { e.preventDefault(); choose(+d.dataset.y); }; });
  };
  const items = () => [...list.querySelectorAll('div[data-y]')];
  const mark = (i) => {
    const it = items();
    if (!it.length) return;
    sel = Math.max(0, Math.min(it.length - 1, i));
    it.forEach((d, k) => d.classList.toggle('sel', k === sel));
    it[sel].scrollIntoView({ block: 'nearest' });
  };
  const open = () => { render(); list.classList.add('open'); mark(items().findIndex((d) => +d.dataset.y === st.year)); };
  function close() { list.classList.remove('open'); }
  btn.onclick = () => (list.classList.contains('open') ? close() : open());
  btn.onblur = () => setTimeout(close, 150);
  btn.onkeydown = (e) => {
    const isOpen = list.classList.contains('open');
    if (/^\d$/.test(e.key)) {                         // type a year: jump there
      if (!isOpen) open();
      typed = (performance.now() - typedAt > 1200 ? '' : typed) + e.key; typedAt = performance.now();
      const k = items().findIndex((d) => d.dataset.y.startsWith(typed));
      if (k >= 0) mark(k);
      e.preventDefault();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (!isOpen) open(); else mark(sel + (e.key === 'ArrowDown' ? 1 : -1));
      e.preventDefault();
    } else if (e.key === 'Enter' && isOpen && sel >= 0) { choose(+items()[sel].dataset.y); e.preventDefault(); }
    else if (e.key === 'Escape' && isOpen) { close(); e.stopPropagation(); }
  };
  await refresh();
  return refresh;
}

// ---------------------------------------------------------------- info box: sheets of one airfield for the year
let infoAf = null;                                  // airfield of the open info box (redrawn on a language change)
async function showInfo(a) {
  hideHover();
  infoAf = a;
  const d = await loadDetails(a);
  let h = `<button class="close" title="${t('ui.close')}">×</button>` + infoHead(a, d);
  h += `<div class="render"><div class="gen-note sub"></div><div class="gen-out"></div></div>`;
  $('info').innerHTML = h;
  $('info').classList.add('open');
  $('info').querySelector('.close').onclick = () => $('info').classList.remove('open');
  const box = $('info').querySelector('.render'), out = box.querySelector('.gen-out'), note = box.querySelector('.gen-note');
  const update = async () => {
    const [cached, status] = await Promise.all([
      invoke('cached_sheets', { name: info.name, airfield: a.name }),
      invoke('sheet_status', { name: info.name, airfields: [a.name] }),
    ]);
    if ($('info').querySelector('.render') !== box) return;    // another airfield was opened meanwhile
    const st = status[a.name];
    note.textContent = st === 'ok' ? '' : st === 'nodata' ? t('info.wait_data')
      : cached.length ? t('info.updating') : t('info.drawing');
    if (st !== 'ok') invoke('prioritize', { airfields: [a.name] });
    showSheets(out, cached, false);
  };
  sheetsReady.info = (af) => { if (af === a.name) update(); };
  hooks.year.info = update;
  update();
}

// background drawing: callbacks of the open info box / sheet menu, called when an airfield's sheets are ready
const sheetsReady = {};
window.__TAURI__.event.listen('sheets-ready', (e) => {
  if (!info || e.payload.map !== info.name) return;
  Object.values(sheetsReady).forEach((f) => f && f(e.payload.airfield));
});

// ---------------------------------------------------------------- settings: DCS installation, data folder
async function openSettings() {
  const p = $('settings');
  const s = await invoke('settings');
  const langs = [['', t('settings.lang_auto')], ...Object.entries(I18n.LANGS)];
  p.innerHTML = `<div class="box"><div class="head"><b>${t('ui.settings')}</b><button class="close" title="${t('ui.close')}">×</button></div>
    <label class="sub">${t('settings.lang')}</label>
    <div class="row"><select class="lang">${langs.map(([k, n]) => `<option value="${k}" ${k === (s.lang || '') ? 'selected' : ''}>${esc(n)}</option>`).join('')}</select></div>
    <label class="sub">${esc(t('settings.dcs'))}</label>
    <div class="row"><input class="dcs" type="text" spellcheck="false" value="${esc(s.configured || s.dcs || '')}" placeholder="${t('settings.not_found')}">
      <button class="browse-dcs">${t('settings.browse')}</button></div>
    <div class="sub">${s.configured ? t('settings.chosen') : s.dcs ? t('settings.found') : t('settings.missing')} ${t('settings.empty_auto')}</div>
    <label class="sub">${t('settings.data')}</label>
    <div class="row"><input class="data" type="text" spellcheck="false" value="${esc(s.home)}">
      <button class="browse-data">${t('settings.browse')}</button></div>
    <div class="sub">${s.custom ? t('settings.chosen') : t('settings.default')} ${t('settings.empty_default', { dir: esc(s.default) })}</div>
    <label class="sub"><input type="checkbox" class="copy" checked> ${t('settings.copy')}</label>
    ${s.fallback ? `<div class="warn">${esc(t('settings.fallback'))}</div>` : ''}
    <div class="sub">${t('settings.restart')}</div>
    <div class="err"></div>
    <div class="go"><button class="save">${t('settings.apply')}</button></div></div>`;
  // the language applies at once, without 'Apply'
  p.querySelector('.lang').onchange = async (e) => {
    await invoke('set_lang', { lang: e.target.value });
    await I18n.use(e.target.value);
    relabel();
    openSettings();
  };
  p.classList.add('open');
  const close = () => p.classList.remove('open');
  p.querySelector('.close').onclick = close;
  const browse = (cls, title) => async () => {
    const d = await invoke('pick_folder', { start: p.querySelector(cls).value || null, title });
    if (d) p.querySelector(cls).value = d;
  };
  p.querySelector('.browse-dcs').onclick = browse('.dcs', t('settings.pick_dcs'));
  p.querySelector('.browse-data').onclick = browse('.data', t('settings.pick_data'));
  p.querySelector('.save').onclick = async () => {
    const err = p.querySelector('.err');
    try {
      await invoke('set_dcs_dir', { path: p.querySelector('.dcs').value });
      const data = p.querySelector('.data').value.trim();
      if (data !== s.home) {
        err.textContent = t('settings.moving');
        await invoke('set_data_dir', { path: data === s.default ? '' : data, copy: p.querySelector('.copy').checked });
        return;
      }
    } catch (e) {
      err.textContent = I18n.err(e);
      return;
    }
    close();
    const maps = await invoke('list_maps');
    const sel = $('map-select');
    const cur = sel.value;
    sel.innerHTML = maps.map((m) => `<option>${m}</option>`).join('');
    if (maps.length) { sel.value = maps.includes(cur) ? cur : maps[0]; openMap(sel.value); }
    else $('status').textContent = t('map.no_dcs');
  };
}

// language changed: redraw every text that is built in code (index.html is done by I18n.use)
function relabel() {
  if (!info) return;
  renderStyles();
  $('subbar').innerHTML = '';                          // year field and kinds are built again
  renderLayerPanel();
  openBatch();
  if (infoAf && $('info').classList.contains('open')) showInfo(infoAf);
}

// ---------------------------------------------------------------- sheet menu: save the sheets of several airfields
// every sheet is drawn in the background when a map is read in; ticked airfields show their sheets at once
// (grouped per airfield), airfields still to draw are moved ahead and appear when ready
let batchSel = new Set();
let exportSel = [];                                   // sheets of the ticked airfields: what 'Export …' writes
// fixed airfield list left of the map: tick airfields (a click on the name ticks too), their sheets show below;
// 'Export …' in the header exports them
async function openBatch() {
  const p = $('batch');
  const list = [...fields].sort((a, b) => a.name.localeCompare(b.name));
  batchSel = new Set([...batchSel].filter((n) => list.some((a) => a.name === n)));
  p.innerHTML = `<div class="head"><b>${t('batch.head', { map: esc(info.name) })}</b></div>
    <div class="tools"><input class="filter" type="search" placeholder="${t('batch.filter')}" spellcheck="false">
      <button class="all">${t('batch.all')}</button><button class="none">${t('batch.none')}</button></div>
    <div class="list">${list.map((a) => `<label data-n="${esc(a.name)}" data-kind="${a.kind}">
      <input type="checkbox" ${batchSel.has(a.name) ? 'checked' : ''}>
      <span>${esc(a.name)}</span><small>${a.code || ''}</small><i class="dot none"></i></label>`).join('')}</div>
    <div class="grip" title="${t('batch.grip')}"></div>
    <div class="pending sub"></div>
    <div class="result"></div><div class="save-out sub"></div>`;
  const rows = [...p.querySelectorAll('.list label')];
  const res = p.querySelector('.result'), pend = p.querySelector('.pending');
  // the grip is the lower edge of the list: dragging it sets the list height, the preview fills the rest
  const lst = p.querySelector('.list');
  lst.style.height = `${store.get('side-list-h', 320)}px`;
  p.querySelector('.grip').onpointerdown = (e) => {
    const g = e.currentTarget, y0 = e.clientY, h0 = lst.offsetHeight;
    const max = p.clientHeight - 200;
    g.setPointerCapture(e.pointerId);
    g.onpointermove = (m) => { lst.style.height = `${Math.max(100, Math.min(max, h0 + m.clientY - y0))}px`; };
    g.onpointerup = () => { g.onpointermove = g.onpointerup = null; store.set('side-list-h', lst.offsetHeight); };
  };
  let status = {}, timer = null;
  const sorted = () => [...batchSel].sort((a, b) => a.localeCompare(b));
  // dots in the list: green = sheets ready, orange = outdated (being drawn again), none = not drawn yet
  const dot = (r) => {
    const s = status[r.dataset.n];
    r.querySelector('i').className = `dot ${s === 'ok' ? 'g' : s === 'stale' ? 'o' : 'none'}`;
  };
  const loadStatus = async (names = list.map((a) => a.name)) => {
    Object.assign(status, await invoke('sheet_status', { name: info.name, airfields: names }));
    rows.forEach(dot);
  };
  const showPending = () => {
    const n = sorted().filter((a) => status[a] !== 'ok').length;
    pend.textContent = n ? tn('batch.pending', n) : '';
  };
  // sheets of the ticked airfields, at once; those still to draw go first in the background run
  const showCached = async () => {
    const names = sorted();
    const waiting = names.filter((a) => status[a] !== 'ok');
    if (waiting.length) invoke('prioritize', { airfields: waiting });
    const m = names.length ? await invoke('cached_sheets_many', { name: info.name, airfields: names }) : {};
    exportSel = names.flatMap((n) => m[n] || []);
    showSheets(res, exportSel, true, null);
    showPending();
    const b = $('batch-btn');
    b.disabled = !exportSel.length;
    b.title = exportSel.length ? t('batch.export_tip', { n: exportSel.length, m: names.length }) : t('batch.hint');
  };
  const changed = () => { showPending(); clearTimeout(timer); timer = setTimeout(showCached, 150); };
  rows.forEach((r) => {
    const cb = r.querySelector('input');
    cb.onchange = () => { cb.checked ? batchSel.add(r.dataset.n) : batchSel.delete(r.dataset.n); changed(); };
  });
  const visible = () => rows.filter((r) => r.style.display !== 'none' && !r.classList.contains('na'));
  const refilter = () => {
    const q = norm(p.querySelector('.filter').value);
    rows.forEach((r) => {
      const show = kindsOn.has(r.dataset.kind) && (!q || norm(r.textContent).includes(q));
      r.style.display = show ? '' : 'none';
      if (!show && batchSel.delete(r.dataset.n)) r.querySelector('input').checked = false;   // hidden = not selected
    });
    changed();
  };
  p.querySelector('.filter').oninput = refilter;
  hooks.kinds.batch = refilter;
  hooks.year.batch = () => showCached();
  p.querySelector('.all').onclick = () => { visible().forEach((r) => { r.querySelector('input').checked = true; batchSel.add(r.dataset.n); }); changed(); };
  p.querySelector('.none').onclick = () => { visible().forEach((r) => { r.querySelector('input').checked = false; batchSel.delete(r.dataset.n); }); changed(); };
  // an airfield finished in the background: its dot, and the preview when it is ticked
  sheetsReady.batch = async (af) => {
    await loadStatus([af]);
    if (batchSel.has(af)) changed(); else showPending();
  };
  await loadStatus();
  refilter();
}
