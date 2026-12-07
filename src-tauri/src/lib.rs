//! DCS Map Viewer: Tauri backend. Reads the DCS terrain files read-only and renders map tiles live.
//! Tiles are served on the custom protocol `tile://localhost/<map>/<layer>/<z>/<x>/<y>.png`,
//! <layer> = a base style (render::STYLES) or a vector overlay (render::OVERLAYS)
//! (on Windows the webview sees it as `http://tile.localhost/...`).

mod extract_bg;
mod home;
mod object_pass;
mod overview;
mod render;
mod runway_pass;
mod satellite;
mod scenery;
mod sheets;
mod customizations;
mod vector_colours;

use dcs_core::{projection, rn5, sup5, surface};

use projection::Projection;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use surface::Surface;


struct MapData {
    dir: PathBuf,
    surface: Surface,
    projection: Option<Projection>,
    /// Mission Editor vector map, read on first use
    layers: OnceLock<HashMap<&'static str, sup5::Layer>>,
    satellite: OnceLock<satellite::Satellite>,
    vector_colours: vector_colours::Colours,
    runway_pass: OnceLock<Option<runway_pass::RunwayPass>>,
    /// buildings and trees of the scene file, drawn over the satellite ground
    scenery: OnceLock<Option<scenery::Scenery>>,
    /// boxes (min x, min z, max x, max z) of airfields the chart generator classified as grass
    grass: Vec<[f64; 4]>,
}

impl MapData {
    fn satellite(&self) -> &satellite::Satellite {
        self.satellite.get_or_init(|| satellite::Satellite::open(&self.dir))
    }

    fn scenery(&self) -> Option<&scenery::Scenery> {
        self.scenery.get_or_init(|| scenery::Scenery::open(&self.dir)).as_ref()
    }

    fn layers(&self) -> &HashMap<&'static str, sup5::Layer> {
        self.layers.get_or_init(|| {
            let name = self.dir.file_name().unwrap().to_string_lossy().to_string();
            // the folder is 'map' or 'Map' depending on the terrain
            ["map", "Map"]
                .iter()
                .map(|d| self.dir.join(d).join(format!("{name}.sup5")))
                .find(|p| p.exists())
                .and_then(|p| sup5::read(p.to_str().unwrap(), &me_map_overrides(&name)).ok())
                .unwrap_or_default()
        })
    }

    /// a file of the map folder ('map' or 'Map')
    fn map_file(&self, file: &str) -> Option<Vec<u8>> {
        ["map", "Map"].iter().find_map(|d| std::fs::read(self.dir.join(d).join(file)).ok())
    }
}

/// presets/<Map>.json of the chart project (the viewer lives in <repo>/viewer)
fn preset(map: &str) -> serde_json::Value {
    home::preset(map)
}

/// grass-only airfields (chart selection 'grass') from the extracted data in data/<Map>
fn grass_kinds(map: &str) -> HashMap<String, serde_json::Value> {
    let mut out = HashMap::new();
    for e in std::fs::read_dir(home::data_dir(map)).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let Some(d) = read_json(p.clone()) else { continue };
        let Some(name) = d.get("airfield").and_then(|v| v.as_str()).map(String::from) else { continue };
        if dcs_charts::select::review_entry(&d, 0.0, 0.0, false)["kind"] == "grass" {
            out.insert(name, d);
        }
    }
    out
}

/// DCS flags whole grass airfields with the airfield bit (32), like pavement. For airfields the extraction
/// classified as grass, the box of their taxi network nodes plus 600 m is drawn as grass.
fn grass_boxes(map: &str) -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    for d in grass_kinds(map).values() {
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for n in d.get("nodes").and_then(|n| n.as_array()).into_iter().flatten() {
            let (Some(x), Some(z)) = (n.get("x").and_then(|v| v.as_f64()), n.get("z").and_then(|v| v.as_f64())) else { continue };
            b = [b[0].min(x), b[1].min(z), b[2].max(x), b[3].max(z)];
        }
        if b[0] <= b[2] {
            out.push([b[0] - 600., b[1] - 600., b[2] + 600., b[3] + 600.]);
        }
    }
    out
}

fn me_map_overrides(map: &str) -> HashMap<String, String> {
    preset(map)
        .get("me_map_layers")
        .and_then(|v| v.as_object())
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

#[derive(Default)]
struct AppState {
    terrains: Mutex<PathBuf>,
    picked: Mutex<Option<sheets::Picked>>,
    export: Mutex<Option<ExportPlan>>,
    saved: Mutex<Option<(PathBuf, bool)>>,
    save_running: Mutex<()>,
    data_destination: Mutex<Option<PathBuf>>,
    maps: Mutex<HashMap<String, Arc<MapData>>>,
    /// maps whose background extraction is running
    extracting: Arc<Mutex<std::collections::HashSet<String>>>,
}

struct ExportPlan {
    name: String,
    year: i32,
    kind: String,
    files: Vec<(PathBuf, Vec<String>)>,
}

fn invalid_path() -> String { "err.invalid_path".into() }

fn terrains_dir() -> PathBuf {
    home::terrains_dir()
}

fn load(state: &AppState, name: &str) -> Result<Arc<MapData>, String> {
    if !home::safe_component(name) { return Err(invalid_path()); }
    if let Some(m) = state.maps.lock().unwrap().get(name) {
        return Ok(m.clone());
    }
    let dir = state.terrains.lock().unwrap().join(name);
    let path = dir.join("surface").join(format!("{name}.surface5"));
    let surface = Surface::open(path.to_str().unwrap()).map_err(|e| format!("{}: {e}", path.display()))?;
    let projection = Projection::fit(&projection::beacon_samples(dir.to_str().unwrap()));
    let grass = grass_boxes(name);
    let md = Arc::new(MapData { dir, surface, projection, layers: OnceLock::new(), satellite: OnceLock::new(), vector_colours: Default::default(), runway_pass: OnceLock::new(), scenery: OnceLock::new(), grass });
    state.maps.lock().unwrap().insert(name.to_string(), md.clone());
    Ok(md)
}

#[derive(Serialize)]
struct MapInfo {
    name: String,
    blocks: usize,
    /// min x, min z, max x, max z (metres)
    extent: [f64; 4],
    max_zoom: u32,
    dcs_sat_max_zoom: u32,
    top_mpp: f64,
    styles: Vec<&'static str>,
    projection: Option<Projection>,
}

#[tauri::command]
fn list_maps(state: tauri::State<AppState>) -> Vec<String> {
    let dir = state.terrains.lock().unwrap().clone();
    let mut out: Vec<String> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().to_string();
                    if !home::safe_component(&n) { return None; }
                    e.path().join("surface").join(format!("{n}.surface5")).exists().then_some(n)
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

#[tauri::command]
async fn open_map(name: String, state: tauri::State<'_, AppState>) -> Result<MapInfo, String> {
    let md = load(&state, &name)?;
    let e = md.surface.extent();
    Ok(MapInfo {
        name,
        blocks: md.surface.blocks.len(),
        extent: [e.0, e.1, e.2, e.3],
        max_zoom: render::MAX_ZOOM,
        dcs_sat_max_zoom: render::DCS_SAT_MAX_ZOOM,
        top_mpp: render::TOP_MPP,
        styles: render::STYLES.iter().copied().filter(|s| *s != "satellite" || md.satellite().available()).collect(),
        projection: md.projection.clone(),
    })
}

/// overlay layers this map has data for (reads the vector map on first call)
#[tauri::command]
async fn map_layers(name: String, state: tauri::State<'_, AppState>) -> Result<Vec<&'static str>, String> {
    let md = load(&state, &name)?;
    let l = md.layers();
    Ok(render::OVERLAYS.iter().copied().filter(|k| l.contains_key(k)).collect())
}

#[tauri::command]
fn to_ll(name: String, x: f64, z: f64, state: tauri::State<AppState>) -> Option<(f64, f64)> {
    let md = state.maps.lock().unwrap().get(&name)?.clone();
    md.projection.as_ref().map(|p| p.to_ll(x, z))
}

/// command line: --map <Map> --center <x>,<z> | --ll <lat>,<lon> --zoom <n> --style <style> --layers <a,b,...>
#[derive(Serialize, Default)]
struct StartArgs {
    map: Option<String>,
    center: Option<(f64, f64)>,
    ll: Option<(f64, f64)>,
    zoom: Option<u32>,
    style: Option<String>,
    layers: Option<Vec<String>>,
}

#[tauri::command]
fn start_args() -> StartArgs {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let pair = |v: Option<String>| -> Option<(f64, f64)> {
        let v = v?;
        let (p, q) = v.split_once(',')?;
        Some((p.trim().parse().ok()?, q.trim().parse().ok()?))
    };
    StartArgs {
        map: get("--map"),
        center: pair(get("--center")),
        ll: pair(get("--ll")),
        zoom: get("--zoom").and_then(|v| v.parse().ok()),
        style: get("--style"),
        layers: get("--layers").map(|v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()),
    }
}

#[tauri::command]
fn from_ll(name: String, lat: f64, lon: f64, state: tauri::State<AppState>) -> Option<(f64, f64)> {
    let md = state.maps.lock().unwrap().get(&name)?.clone();
    md.projection.as_ref().map(|p| p.from_ll(lat, lon))
}

#[derive(Serialize)]
struct Place {
    name: String,
    x: f64,
    z: f64,
}

/// place names of map/towns.lua in grid metres
#[tauri::command]
fn towns(name: String, state: tauri::State<AppState>) -> Vec<Place> {
    let Some(md) = state.maps.lock().unwrap().get(&name).cloned() else { return vec![] };
    let Some(pr) = md.projection.as_ref() else { return vec![] };
    let txt = md.map_file("towns.lua").unwrap_or_default();
    let txt = String::from_utf8_lossy(&txt);
    let re = regex::Regex::new(
        r#"\[\s*"([^"]+)"\s*\]\s*=\s*\{\s*latitude\s*=\s*([-\d.]+)\s*,\s*longitude\s*=\s*([-\d.]+)(?:\s*,\s*display_name\s*=\s*_\(\s*"([^"]*)"\s*\))?"#,
    )
    .unwrap();
    re.captures_iter(&txt)
        .filter_map(|c| {
            let (x, z) = pr.from_ll(c[2].parse().ok()?, c[3].parse().ok()?);
            let n = c.get(4).map(|d| d.as_str()).filter(|d| !d.is_empty()).unwrap_or(&c[1]);
            Some(Place { name: n.to_string(), x, z })
        })
        .collect()
}

#[derive(Serialize)]
struct AirfieldInfo {
    /// display name (presets/<Map>.json "names", otherwise the internal name)
    name: String,
    internal: String,
    /// ICAO code or motorway designator from the preset, if any
    code: Option<String>,
    second_name: Option<String>,
    x: f64,
    z: f64,
    runway: bool,
    /// symbol: military, civil, road, airfield (preset general_map.kinds, as on the general map;
    /// road also for every airfield of the preset's 'highway' section),
    /// grass (chart generator: grass strip), heli (no runway edges)
    kind: String,
    /// the chart generator made charts for it
    chart: bool,
}

fn read_json(p: std::path::PathBuf) -> Option<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

/// every taxi network of AirfieldsTaxiways/ with its centre (runway edges) and the preset names
#[tauri::command]
fn airfields(name: String, state: tauri::State<AppState>) -> Vec<AirfieldInfo> {
    let Some(md) = state.maps.lock().unwrap().get(&name).cloned() else { return vec![] };
    let pre = preset(&name);
    let s = |k: &str, key: &str| pre.get(k).and_then(|v| v.get(key)).and_then(|v| v.as_str()).map(String::from);
    let grass = grass_kinds(&name);
    let kinds = pre.get("general_map").and_then(|g| g.get("kinds")).and_then(|k| k.as_object()).cloned().unwrap_or_default();
    let kind_of = |code: &Option<String>, disp: &str, runway: bool| -> String {
        if !runway {
            return "heli".into();
        }
        if grass.contains_key(disp) {
            return "grass".into();
        }
        // the preset's 'highway' section marks road/motorway strips (their code is the road designator)
        if s("highway", disp).is_some() {
            return "road".into();
        }
        if let Some(c) = code {
            for (k, pats) in &kinds {
                if !matches!(k.as_str(), "military" | "civil" | "road" | "airfield") {
                    continue;
                }
                if pats.as_array().is_some_and(|a| a.iter().filter_map(|p| p.as_str()).any(|p| c.starts_with(p))) {
                    return k.clone();
                }
            }
        }
        "airfield".into()
    };
    let mut out: Vec<AirfieldInfo> = std::fs::read_dir(md.dir.join("AirfieldsTaxiways"))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter(|e| e.path().extension().is_some_and(|x| x == "rn5"))
                .filter_map(|e| rn5::airfield(&e.path()))
                .map(|a| {
                    let disp = s("names", &a.name).unwrap_or_else(|| a.name.clone());
                    let code = s("icao", &disp).or_else(|| s("highway", &disp));
                    AirfieldInfo {
                        kind: kind_of(&code, &disp, a.runway),
                        chart: false,
                        code,
                        second_name: s("second_names", &disp),
                        internal: a.name,
                        name: disp,
                        x: a.x,
                        z: a.z,
                        runway: a.runway,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// details of one airfield from the chart generator (data/<Map>/<Airfield>.json, runway_review.json,
/// fingerprints.json); null for airfields the generator has not extracted
#[tauri::command]
fn airfield_details(name: String, airfield: String) -> serde_json::Value {
    let Some(d) = read_json(home::data_dir(&name).join(format!("{}.json", airfield.replace(' ', "_")))) else {
        return serde_json::Value::Null;
    };
    let keep = ["name_a", "name_b", "length", "width", "grass", "length_source", "thr_a", "thr_b", "end_a", "end_b"];
    let runways: Vec<serde_json::Value> = d
        .get("runway_geometry")
        .and_then(|r| r.as_array())
        .into_iter()
        .flatten()
        .map(|r| serde_json::Value::Object(keep.iter().filter_map(|k| Some((k.to_string(), r.get(*k)?.clone()))).collect()))
        .collect();
    serde_json::json!({
        "elevation_m": d.get("airbase").and_then(|a| a.get("alt")),
        "arp": d.get("airbase").map(|a| serde_json::json!([a.get("x"), a.get("z")])),
        "radio_mhz": d.get("radio_mhz"),
        "runways": runways,
    })
}

#[derive(Serialize)]
struct Navaid {
    kind: String,
    callsign: String,
    name: String,
    freq_mhz: f64,
    channel: Option<u32>,
    /// beacons.lua direction in degrees (localizers: beam direction out to the approach = landing course + 180)
    direction: Option<f64>,
    x: f64,
    z: f64,
}

/// navaids of beacons.lua (glide slopes included: they mark the touchdown end for the localizer symbol)
#[tauri::command]
fn navaids(name: String, state: tauri::State<AppState>) -> Vec<Navaid> {
    let Some(md) = state.maps.lock().unwrap().get(&name).cloned() else { return vec![] };
    let txt = std::fs::read(md.dir.join("beacons.lua")).unwrap_or_default();
    let txt = String::from_utf8_lossy(&txt);
    // one beacon per '{ ... };' entry
    let field = |e: &str, key: &str| -> Option<String> {
        let re = regex::Regex::new(&format!(r"{key}\s*=\s*([^;]+);")).ok()?;
        re.captures(e).map(|c| c[1].trim().to_string())
    };
    let pos = regex::Regex::new(r"position\s*=\s*\{\s*([-\d.]+),\s*[-\d.]+,\s*([-\d.]+)").unwrap();
    // entries end with '};' on a line of its own ('position = { … };' must not split them)
    let end = regex::Regex::new(r"\n\s*\};").unwrap();
    end.split(&txt)
        .filter_map(|e| {
            let kind = field(e, "type")?.trim_start_matches("BEACON_TYPE_").to_string();
            let p = pos.captures(e)?;
            let unq = |s: String| s.trim_start_matches("_(").trim_end_matches(')').trim_matches('\'').trim_matches('"').to_string();
            Some(Navaid {
                kind,
                callsign: unq(field(e, "callsign")?),
                name: field(e, "display_name").map(unq).unwrap_or_default(),
                freq_mhz: field(e, "frequency")?.parse::<f64>().ok()? / 1e6,
                channel: field(e, "channel").and_then(|v| v.parse().ok()),
                direction: field(e, "direction").and_then(|v| v.parse().ok()),
                x: p[1].parse().ok()?,
                z: p[2].parse().ok()?,
            })
        })
        .collect()
}

#[derive(Serialize)]
struct RenderResult {
    ok: bool,
    /// sheet names (file stems) of the requested airfields in the cache
    sheets: Vec<String>,
    /// last lines of the generator output
    log: String,
}

/// Draw the sheets of some airfields into the cache: airfields without data are extracted first (Rust,
/// dcs-charts); unchanged airfields come from the cache (fingerprints). Progress goes out as event 'chart-progress'.
fn run_charts(app: &tauri::AppHandle, terrain: &std::path::Path, name: &str, airfields: &[String]) -> Result<RenderResult, String> {
    use tauri::Emitter;
    let ddir = home::data_dir(name);
    let datafile = |a: &String| ddir.join(format!("{}.json", a.replace(' ', "_")));
    let todo: Vec<&String> = airfields.iter().filter(|a| !datafile(a).exists()).collect();
    if !todo.is_empty() {
        let m = dcs_charts::extract::MapCtx::open(terrain, &home::home().dir)?;
        let t0 = std::time::Instant::now();
        std::fs::create_dir_all(&ddir).map_err(|e| e.to_string())?;
        for (k, a) in todo.iter().enumerate() {
            let pct = 100 * k / todo.len().max(1);
            let bar = "#".repeat(20 * k / todo.len().max(1));
            let el = t0.elapsed().as_secs();
            let _ = app.emit("chart-progress", format!("extract [{bar:<20}] {}/{}  {pct:3} %  {:02}:{:02} elapsed  {a}", k + 1, todo.len(), el / 60, el % 60));
            let (disp, data) = dcs_charts::extract::extract_one(&m, a)?;
            let f = ddir.join(format!("{}.json", disp.replace(' ', "_")));
            std::fs::write(&f, serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            extract_bg::overlay_update(name, vec![(disp.clone(), extract_bg::overlay_entry(&data, &m.proj))]);
        }
    }
    draw_rust(app, terrain, name, airfields)
}

/// all sheets of the airfields for the map's current year into cache\<Map>\<year>\; unchanged airfields come
/// from the cache (fingerprints)
fn draw_rust(app: &tauri::AppHandle, terrain: &std::path::Path, name: &str, airfields: &[String]) -> Result<RenderResult, String> {
    use tauri::Emitter;
    let own = sheets::Own::new(name, terrain);
    let job = own.job();
    let opt = dcs_charts::output::options();
    let mut fps = own.fps();
    let (mut out, mut log) = (Vec::new(), Vec::new());
    let t0 = std::time::Instant::now();
    for (k, a) in airfields.iter().enumerate() {
        let pct = 100 * k / airfields.len().max(1);
        let bar = "#".repeat(20 * k / airfields.len().max(1));
        let el = t0.elapsed().as_secs();
        let _ = app.emit("chart-progress", format!("render  [{bar:<20}] {}/{}  {pct:3} %  {:02}:{:02} elapsed  {a}", k + 1, airfields.len(), el / 60, el % 60));
        match dcs_charts::output::render_airfield(&job, a, &opt, &mut fps) {
            Ok(s) => out.extend(s),
            Err(e) => log.push(format!("{a}: {e}")),
        }
    }
    dcs_charts::output::write_fps(&own.out, &fps)?;
    Ok(RenderResult { ok: !out.is_empty(), sheets: out, log: log.join("\n") })
}

/// single airfield, unnumbered (info box)
#[tauri::command]
async fn render_charts(app: tauri::AppHandle, name: String, airfield: String, state: tauri::State<'_, AppState>) -> Result<RenderResult, String> {
    let md = load(&state, &name)?;
    tauri::async_runtime::spawn_blocking(move || run_charts(&app, &md.dir, &name, &[airfield]))
        .await
        .map_err(|e| e.to_string())?
}

/// several airfields at once, unnumbered like the info box (sheet menu); numbered sets come from the chart repository
#[tauri::command]
async fn render_batch(app: tauri::AppHandle, name: String, airfields: Vec<String>, state: tauri::State<'_, AppState>) -> Result<RenderResult, String> {
    let md = load(&state, &name)?;
    tauri::async_runtime::spawn_blocking(move || run_charts(&app, &md.dir, &name, &airfields))
        .await
        .map_err(|e| e.to_string())?
}

/// airfields with sheets in the cache of the map's current year
#[tauri::command]
fn cached_airfields(name: String, state: tauri::State<AppState>) -> Result<Vec<String>, String> {
    let md = load(&state, &name)?;
    let own = sheets::Own::new(&name, &md.dir);
    let fps = own.fps();
    let job = own.job();
    Ok(fps.keys().filter(|a| !dcs_charts::output::cached(&job, a, &fps).is_empty()).cloned().collect())
}

/// cached sheets of one airfield for the map's current year (shown without a new run)
#[tauri::command]
fn cached_sheets(name: String, airfield: String, state: tauri::State<AppState>) -> Result<Vec<String>, String> {
    let md = load(&state, &name)?;
    Ok(sheets::cached_sheets(&sheets::Own::new(&name, &md.dir), &airfield))
}

/// cached sheets of several airfields for the map's current year: {airfield: [sheet, ...]} (only those with sheets)
#[tauri::command]
fn cached_sheets_many(name: String, airfields: Vec<String>, state: tauri::State<AppState>) -> Result<serde_json::Value, String> {
    let md = load(&state, &name)?;
    let own = sheets::Own::new(&name, &md.dir);
    let (job, fps) = (own.job(), own.fps());
    Ok(serde_json::Value::Object(
        airfields
            .iter()
            .filter_map(|a| {
                let s = sheets::cached_visible(&job, a, &fps);
                (!s.is_empty()).then(|| (a.clone(), serde_json::json!(s)))
            })
            .collect(),
    ))
}

/// state of the airfields' sheets for the map's current year: {airfield: ok | stale | missing | nodata}
#[tauri::command]
fn sheet_status(name: String, airfields: Vec<String>, state: tauri::State<AppState>) -> Result<serde_json::Value, String> {
    let md = load(&state, &name)?;
    Ok(serde_json::Value::Object(sheets::status(&sheets::Own::new(&name, &md.dir), &airfields)))
}

/// reference year of the map {year, preset} and the years in its cache with their state for a set of airfields
#[tauri::command]
fn map_years(name: String, airfields: Vec<String>, state: tauri::State<AppState>) -> Result<serde_json::Value, String> {
    let md = load(&state, &name)?;
    let (year, preset) = home::map_year(&name);
    let _ = (&md, &airfields);
    Ok(serde_json::json!({"year": year, "preset": preset}))
}

/// own reference year of a map (None: the preset's year)
#[tauri::command]
fn set_map_year(name: String, year: Option<i32>) -> Result<(), String> {
    home::set_map_year(&name, year)
}

/// the Windows save dialog with the file types PNG, SVG, PDF per airfield, PDF in one file
#[tauri::command]
/// labels: texts of the UI language, keyed by file type ('png', 'pdf_each' …) plus 'title'
async fn save_dialog(
    window: tauri::WebviewWindow,
    start: Option<String>,
    file: String,
    kind: String,
    single: bool,
    labels: Option<std::collections::HashMap<String, String>>,
    state: tauri::State<'_, AppState>,
) -> Result<Option<sheets::Picked>, String> {
    if !home::safe_component(&file) { return Err(invalid_path()); }
    state.picked.lock().unwrap().take();
    state.export.lock().unwrap().take();
    state.saved.lock().unwrap().take();
    let picked = async {
        #[cfg(windows)]
        {
            let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
            tauri::async_runtime::spawn_blocking(move || sheets::save_dialog(hwnd, start.as_deref(), &file, &kind, single, &labels.unwrap_or_default()))
                .await
                .map_err(|e| e.to_string())?
        }
        #[cfg(not(windows))]
        {
            use tauri_plugin_dialog::DialogExt;
            let kinds: &[_] = if single { &sheets::KINDS_SINGLE } else { &sheets::KINDS };
            let &(kind, label, pattern) = kinds.iter().find(|k| k.0 == kind).ok_or_else(|| "err.save_kind".to_string())?;
            let ext = &pattern[2..];
            let labels = labels.unwrap_or_default();
            let mut dialog = window.dialog().file()
                .set_title(labels.get("title").cloned().unwrap_or_default())
                .set_file_name(file)
                .add_filter(labels.get(kind).map(String::as_str).unwrap_or(label), &[ext]);
            if let Some(dir) = start.filter(|s| std::path::Path::new(s).is_dir()) {
                dialog = dialog.set_directory(dir);
            }
            Ok(dialog.blocking_save_file().and_then(|p| p.into_path().ok()).map(|mut path| {
                if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext)) {
                    path.as_mut_os_string().push(format!(".{ext}"));
                }
                sheets::Picked { path: path.to_string_lossy().into_owned(), kind: kind.into() }
            }))
        }
    }.await?;
    *state.picked.lock().unwrap() = picked.clone();
    Ok(picked)
}

#[derive(Serialize)]
struct PlanItem {
    file: String,
    exists: bool,
}

/// the files a save would write (with those that exist already); names with the map's current year
#[tauri::command]
fn save_plan(name: String, sheets: Vec<String>, state: tauri::State<'_, AppState>) -> Result<Vec<PlanItem>, String> {
    if !home::safe_component(&name) || sheets.iter().any(|s| !home::safe_component(s)) {
        return Err(invalid_path());
    }
    let picked = state.picked.lock().unwrap().take().ok_or_else(invalid_path)?;
    let path = Path::new(&picked.path);
    let basename = path.file_name().and_then(|s| s.to_str()).filter(|s| home::safe_component(s)).ok_or_else(invalid_path)?;
    let parent = home::user_directory(path.parent().ok_or_else(invalid_path)?)?;
    let path = parent.join(basename);
    home::validate_regular_file(&path)?;
    let year = home::map_year(&name).0;
    let sheets = sheets::exportable(&name, sheets);
    let files = sheets::save_plan(&sheets, &path, &picked.kind, year, Some(&name))?;
    for (file, _) in &files {
        if file.parent() != Some(&parent) { return Err(invalid_path()); }
        home::validate_regular_file(file)?;
    }
    let result = files.iter().map(|(p, _)| PlanItem {
        exists: p.exists(),
        file: p.to_string_lossy().into_owned(),
    }).collect();
    *state.export.lock().unwrap() = Some(ExportPlan { name, kind: picked.kind, year, files });
    Ok(result)
}

#[derive(Serialize)]
struct Saved {
    files: Vec<String>,
    cancelled: bool,
}

/// write the sheets with the variation of the map's current year: PNG, SVG or vector PDF (with bookmarks);
/// progress per page as event 'save-progress' {done, total, file}; save_cancel stops it
#[tauri::command]
async fn save_write(app: tauri::AppHandle, state: tauri::State<'_, AppState>) -> Result<Saved, String> {
    use tauri::Emitter;
    let ExportPlan { name, year, kind, files: plan } = state.export.lock().unwrap().take().ok_or_else(invalid_path)?;
    let md = load(&state, &name)?;
    let list = airfields(name.clone(), state.clone());
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let state = app.state::<AppState>();
        let _running = state.save_running.try_lock().map_err(|_| "err.save_busy")?;
        // overview page of 'PDF (gesamt)': the airfields in the chart style with their pages
        let ov = |items: &[(String, usize)]| -> Result<(String, Vec<overview::Link>), String> {
            let its: Vec<overview::Item> = items
                .iter()
                .filter_map(|(n, p)| {
                    let a = list.iter().find(|a| &a.name == n)?;
                    Some(overview::Item { name: a.name.clone(), code: a.code.clone(), kind: a.kind.clone(), x: a.x, z: a.z, page: *p })
                })
                .collect();
            overview::overview_svg(&md, &name, year, &its)
        };
        let (files, cancelled) = sheets::save_write(&name, &md.dir, &plan, &kind, year, Some(&ov), &mut |done, total, file| {
            let _ = app.emit("save-progress", serde_json::json!({"done": done, "total": total, "file": file}));
        })?;
        if let Some(first) = files.first().filter(|_| !cancelled) {
            *state.saved.lock().unwrap() = Some((PathBuf::from(first), files.len() == 1 && kind.starts_with("pdf")));
        }
        Ok(Saved { files, cancelled })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Open only the result of the last successful export.
#[tauri::command]
fn open_saved(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let (first, single_pdf) = state.saved.lock().unwrap().take().ok_or_else(invalid_path)?;
    home::check_export_file(&first)?;
    if !first.is_file() { return Err(invalid_path()); }
    let target = if single_pdf { &first } else { first.parent().ok_or_else(invalid_path)? };
    #[cfg(windows)]
    {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let target = target.to_str().ok_or_else(invalid_path)?;
        // Canonical Windows paths use a verbatim prefix, which ShellExecute may reject.
        let shell_path = if let Some(unc) = target.strip_prefix("\\\\?\\UNC\\") {
            format!("\\\\{unc}")
        } else {
            target.strip_prefix("\\\\?\\").unwrap_or(target).to_owned()
        };
        let path = HSTRING::from(shell_path);
        // Pass the path as a filename, separately from any command-line arguments.
        let result = unsafe { ShellExecuteW(None, &HSTRING::from("open"), &path, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if result.0 as isize <= 32 { return Err(invalid_path()); }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(target).spawn().map_err(|_| invalid_path())?;
    }
    Ok(())
}

#[tauri::command]
fn set_data_dir(app: tauri::AppHandle, path: String, copy: bool, state: tauri::State<'_, AppState>) -> Result<(), String> {
    let picked = state.data_destination.lock().unwrap().take();
    if !path.is_empty() && picked.as_deref() != Some(Path::new(&path)) { return Err(invalid_path()); }
    home::set_data_dir(&path, copy)?;
    app.restart();
}

/// stop a running save before its next page
#[tauri::command]
fn save_cancel() {
    sheets::CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// draw these airfields next in the background run (shown in the info box or ticked in the sheet menu)
#[tauri::command]
fn prioritize(airfields: Vec<String>) {
    let mut p = sheets::PRIO.lock().unwrap();
    for a in airfields.into_iter().rev() {
        p.retain(|x| *x != a);
        p.insert(0, a);
    }
}

/// start the background extraction of a map (no-op while one runs for it); progress: event 'extract-progress'
#[tauri::command]
fn extract_map(app: tauri::AppHandle, name: String, state: tauri::State<AppState>) {
    let ex = state.extracting.clone();
    if !ex.lock().unwrap().insert(name.clone()) {
        return;
    }
    let terrain = state.terrains.lock().unwrap().join(&name);
    let md = load(&state, &name).ok();
    std::thread::spawn(move || {
        if let Err(e) = extract_bg::run(&app, &terrain, &name) {
            use tauri::Emitter;
            let _ = app.emit("extract-progress", serde_json::json!({"map": name, "error": e, "done": true}));
        }
        // overview background of 'PDF (gesamt)': once per map and DCS update (stamp of the terrain files)
        if let Some(md) = md {
            let _ = overview::ensure_background(&md, &name, &extract_bg::stamp(&terrain, &name));
        }
        // then every sheet of the map that is missing or outdated: no 'generate' step for the user
        sheets::draw_all(&app, &name, &terrain);
        ex.lock().unwrap().remove(&name);
    });
}

/// geometry of the airfield layer (runways, taxiways, buildings, stand numbers) of every extracted airfield
#[tauri::command]
fn airfield_overlay(name: String) -> serde_json::Value {
    extract_bg::overlay(&name)
}

/// settings: DCS installation (configured or found), data folder, fallback to %LOCALAPPDATA%
#[tauri::command]
fn settings() -> serde_json::Value {
    let h = home::home();
    serde_json::json!({
        "dcs": home::dcs_dir().map(|d| d.to_string_lossy().to_string()),
        "configured": home::config().get("dcs").cloned(),
        "home": h.dir.to_string_lossy(),
        "fallback": h.fallback,
        "custom": h.custom,
        "default": home::default_dir().to_string_lossy(),
        "lang": home::config().get("lang").cloned(),
    })
}

/// set the DCS installation folder (empty: find it automatically)
#[tauri::command]
fn set_dcs_dir(path: String, state: tauri::State<AppState>) -> Result<(), String> {
    let mut c = home::config();
    if path.trim().is_empty() {
        c.as_object_mut().unwrap().remove("dcs");
    } else if home::is_dcs_dir(path.trim()) {
        c["dcs"] = serde_json::json!(path.trim());
    } else {
        return Err("err.no_dcs".into());
    }
    home::save_config(&c)?;
    *state.terrains.lock().unwrap() = home::terrains_dir();
    state.maps.lock().unwrap().clear();
    Ok(())
}

/// language of the interface ('de', 'en' …), stored in config.json; empty: the Windows language
#[tauri::command]
fn set_lang(lang: String) -> Result<(), String> {
    let mut c = home::config();
    if lang.is_empty() {
        c.as_object_mut().unwrap().remove("lang");
    } else {
        c["lang"] = serde_json::json!(lang);
    }
    home::save_config(&c)
}

/// folder dialog; None when cancelled
#[tauri::command]
async fn pick_folder(app: tauri::AppHandle, start: Option<String>, title: Option<String>, for_data: Option<bool>, state: tauri::State<'_, AppState>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut d = app.dialog().file().set_title(title.unwrap_or_default());
    if let Some(s) = start.filter(|s| std::path::Path::new(s).is_dir()) {
        d = d.set_directory(s);
    }
    let folder = d.blocking_pick_folder().and_then(|p| p.into_path().ok());
    if for_data == Some(true) {
        *state.data_destination.lock().unwrap() = folder.clone();
    }
    Ok(folder.map(|p| p.to_string_lossy().into_owned()))
}

fn decode_protocol_path(path: &str) -> Option<String> {
    let mut decoded = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(byte) = bytes.next() {
        let byte = if byte == b'%' {
            ((bytes.next()? as char).to_digit(16)? * 16 + (bytes.next()? as char).to_digit(16)?) as u8
        } else {
            byte
        };
        decoded.push(byte);
    }
    String::from_utf8(decoded).ok()
}

/// Locally generated chart previews, loaded as images by the viewer.
fn preview_response(path: &str) -> tauri::http::Response<Vec<u8>> {
    let Some(path) = decode_protocol_path(path) else {
        return tauri::http::Response::builder().status(400).body(Vec::new()).unwrap();
    };
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let ok = parts.len() == 4
        && parts[2].parse::<i32>().is_ok()
        && parts.iter().all(|p| home::safe_component(p));
    // '<sheet>.thumb.png': thumbnail (made when missing); '<sheet>.svg': the sheet
    let year: i32 = parts.get(2).and_then(|p| p.parse().ok()).unwrap_or(0);
    let (body, ctype) = if !ok {
        (None, "image/svg+xml")
    } else if let Some(stem) = parts[3].strip_suffix(".thumb.png") {
        (sheets::thumb_file(parts[1], stem), "image/png")
    } else if let Some(stem) = parts[3].strip_suffix(".svg") {
        (sheets::sheet_svg(parts[1], &home::terrains_dir().join(parts[1]), stem, year).map(String::into_bytes), "image/svg+xml")
    } else {
        (None, "image/svg+xml")
    };
    match body {
        Some(b) => tauri::http::Response::builder()
            .header("Content-Type", ctype)
            .header("Content-Security-Policy", "sandbox; default-src 'none'; img-src data:; style-src 'unsafe-inline'")
            .header("X-Content-Type-Options", "nosniff")
            .header("Cache-Control", "no-store")
            .body(b)
            .unwrap(),
        None => tauri::http::Response::builder().status(404).body(Vec::new()).unwrap(),
    }
}

fn tile_response(state: &AppState, path: &str) -> tauri::http::Response<Vec<u8>> {
    if path.trim_start_matches('/').starts_with("__preview/") {
        return preview_response(path);
    }
    // <map>/<layer>/<z>/<x>/<y>.png
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let bad = |code: u16| {
        tauri::http::Response::builder().status(code).body(Vec::new()).unwrap()
    };
    if parts.len() != 5 {
        return bad(400);
    }
    let Some(name) = decode_protocol_path(parts[0]) else { return bad(400) };
    let layer = parts[1];
    let (Ok(z), Ok(x), Ok(y)) = (
        parts[2].parse::<u32>(),
        parts[3].parse::<i64>(),
        parts[4].trim_end_matches(".png").parse::<i64>(),
    ) else {
        return bad(400);
    };
    let max_zoom = if layer == "satellite" { render::DCS_SAT_MAX_ZOOM } else { render::MAX_ZOOM };
    if z > max_zoom { return bad(400); }
    let Ok(md) = load(state, &name) else { return bad(404) };
    let t = std::time::Instant::now();
    let (pm, triangles) = if layer == "satellite" {
        let (x0, z0, x1, z1, m) = render::tile_box(z, x, y);
        let mut pixels = md.satellite().render(x0, z0, x1, z1, m);
        let mut triangles = 0;
        if pixels.chunks_exact(4).any(|p| p[3] == 0) {
            let (fallback, st) = render::render_tile(&md.surface, &md.grass, "landuse", z, x, y);
            triangles = st.triangles;
            for (p, f) in pixels.chunks_exact_mut(4).zip(fallback.data().chunks_exact(4)) {
                if p[3] == 0 { p.copy_from_slice(f); }
            }
        }
        let mut pm = tiny_skia::Pixmap::new(256, 256).unwrap();
        pm.data_mut().copy_from_slice(&pixels);
        let mut draw_materials = |pm: &mut tiny_skia::Pixmap| {
            if m <= scenery::MAX_MPP {
                if let Some(pass) = md.runway_pass.get_or_init(|| runway_pass::RunwayPass::open(&md.dir).ok()) {
                    let count = pass.draw(runway_pass::View { side: 256, mpp: m, north: x1, west: z0 }, pm.data_mut());
                    triangles += count;
                    return count > 0;
                }
            }
            false
        };
        if m <= scenery::OVERVIEW_MAX_MPP {
            if let Some(sc) = md.scenery() {
                let pave = render::pavement_path(&md.surface, &md.grass, z, x, y);
                let forest = render::forest_path(&md.surface, z, x, y);
                sc.draw(&mut pm, pave.as_ref(), forest.as_ref(), x0, z0, x1, z1, m, draw_materials);
            } else {
                draw_materials(&mut pm);
            }
        }
        (pm, triangles)
    } else if render::STYLES.contains(&layer) {
        let (mut pm, st) = if layer == "vectorsat" {
            md.vector_colours.tile(&md.surface, &md.grass, md.satellite(), z, x, y)
        } else {
            render::render_tile(&md.surface, &md.grass, layer, z, x, y)
        };
        if layer == "vectorsat" {
            let (x0, z0, x1, z1, m) = render::tile_box(z, x, y);
            if m <= scenery::OVERVIEW_MAX_MPP {
                if let Some(sc) = md.scenery() {
                    let pave = render::pavement_path(&md.surface, &md.grass, z, x, y);
                    let forest = render::forest_path(&md.surface, z, x, y);
                    sc.draw(&mut pm, pave.as_ref(), forest.as_ref(), x0, z0, x1, z1, m, |_| false);
                }
            }
        }
        (pm, st.triangles)
    } else if render::OVERLAYS.contains(&layer) {
        let Some(l) = md.layers().get(layer) else { return bad(404) };
        (render::render_overlay(l, layer, z, x, y), 0)
    } else {
        return bad(404);
    };
    let png = render::encode_png(&pm);
    tauri::http::Response::builder()
        .header("Content-Type", "image/png")
        .header("X-Render-Ms", format!("{}", t.elapsed().as_millis()))
        .header("X-Triangles", format!("{triangles}"))
        .body(png)
        .unwrap()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState { terrains: Mutex::new(terrains_dir()), ..Default::default() };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri::plugin::Builder::<tauri::Wry>::new("local-navigation")
            .on_navigation(|_, url| {
                let origin = if cfg!(windows) { ("http", "tauri.localhost") } else { ("tauri", "localhost") };
                (url.scheme(), url.host_str()) == (origin.0, Some(origin.1))
                    && url.port().is_none() && url.username().is_empty() && url.password().is_none()
            })
            .build())
        .manage(state)
        .register_asynchronous_uri_scheme_protocol("tile", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let state = tauri::Manager::state::<AppState>(&app);
                responder.respond(tile_response(&state, &path));
            });
        })
        .invoke_handler(tauri::generate_handler![list_maps, open_map, map_layers, to_ll, from_ll, towns, navaids, airfields, airfield_details, render_charts, render_batch, cached_airfields,
            cached_sheets, pick_folder, settings, set_dcs_dir, extract_map, airfield_overlay, map_years, set_map_year, sheet_status, cached_sheets_many, save_dialog, save_plan, save_write, save_cancel, prioritize, open_saved, set_data_dir, start_args, set_lang,
            customizations::load_par_customization, customizations::save_par_customization,
            customizations::par_editor_preview, customizations::par_editor_position, customizations::par_editor_auto_labels,
            customizations::reset_par_customization, customizations::load_gnd_options, customizations::save_gnd_options])
        .run(tauri::generate_context!())
        .expect("error while running the DCS map viewer");
}
