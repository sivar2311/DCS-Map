//! DCS Map Viewer: Tauri backend. Reads the DCS terrain files read-only and renders map tiles live.
//! Tiles are served on the custom protocol `tile://localhost/<map>/<layer>/<z>/<x>/<y>.png`,
//! <layer> = a base style (render::STYLES) or a vector overlay (render::OVERLAYS)
//! (on Windows the webview sees it as `http://tile.localhost/...`).

mod projection;
mod render;
mod sup5;
mod surface;

use projection::Projection;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use surface::Surface;

const DEFAULT_TERRAINS: &str = "C:/Program Files/DCS World/Mods/terrains";

struct MapData {
    dir: PathBuf,
    surface: Surface,
    projection: Option<Projection>,
    /// Mission Editor vector map, read on first use
    layers: OnceLock<HashMap<&'static str, sup5::Layer>>,
}

impl MapData {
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
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../presets").join(format!("{map}.json"));
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(serde_json::Value::Null)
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
    maps: Mutex<HashMap<String, Arc<MapData>>>,
}

fn terrains_dir() -> PathBuf {
    std::env::var("DCS_TERRAINS").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(DEFAULT_TERRAINS))
}

fn load(state: &AppState, name: &str) -> Result<Arc<MapData>, String> {
    if let Some(m) = state.maps.lock().unwrap().get(name) {
        return Ok(m.clone());
    }
    let dir = state.terrains.lock().unwrap().join(name);
    let path = dir.join("surface").join(format!("{name}.surface5"));
    let surface = Surface::open(path.to_str().unwrap()).map_err(|e| format!("{}: {e}", path.display()))?;
    let projection = Projection::fit(&projection::beacon_samples(dir.to_str().unwrap()));
    let md = Arc::new(MapData { dir, surface, projection, layers: OnceLock::new() });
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
        top_mpp: render::TOP_MPP,
        styles: render::STYLES.to_vec(),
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
struct Navaid {
    kind: String,
    callsign: String,
    name: String,
    freq_mhz: f64,
    channel: Option<u32>,
    x: f64,
    z: f64,
}

/// navaids of beacons.lua (without the ILS and PRMG parts)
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
    txt.split("};")
        .filter_map(|e| {
            let kind = field(e, "type")?.trim_start_matches("BEACON_TYPE_").to_string();
            if kind.starts_with("ILS") || kind.starts_with("PRMG") {
                return None;
            }
            let p = pos.captures(e)?;
            let unq = |s: String| s.trim_start_matches("_(").trim_end_matches(')').trim_matches('\'').trim_matches('"').to_string();
            Some(Navaid {
                kind,
                callsign: unq(field(e, "callsign")?),
                name: field(e, "display_name").map(unq).unwrap_or_default(),
                freq_mhz: field(e, "frequency")?.parse::<f64>().ok()? / 1e6,
                channel: field(e, "channel").and_then(|v| v.parse().ok()),
                x: p[1].parse().ok()?,
                z: p[2].parse().ok()?,
            })
        })
        .collect()
}

fn tile_response(state: &AppState, path: &str) -> tauri::http::Response<Vec<u8>> {
    // <map>/<layer>/<z>/<x>/<y>.png
    let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    let bad = |code: u16| {
        tauri::http::Response::builder().status(code).header("Access-Control-Allow-Origin", "*").body(Vec::new()).unwrap()
    };
    if parts.len() != 5 {
        return bad(400);
    }
    let (name, layer) = (parts[0], parts[1]);
    let (Ok(z), Ok(x), Ok(y)) = (
        parts[2].parse::<u32>(),
        parts[3].parse::<i64>(),
        parts[4].trim_end_matches(".png").parse::<i64>(),
    ) else {
        return bad(400);
    };
    let Ok(md) = load(state, name) else { return bad(404) };
    let t = std::time::Instant::now();
    let (pm, triangles) = if render::STYLES.contains(&layer) {
        let (pm, st) = render::render_tile(&md.surface, layer, z, x, y);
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
        .header("Access-Control-Allow-Origin", "*")
        .header("X-Render-Ms", format!("{}", t.elapsed().as_millis()))
        .header("X-Triangles", format!("{triangles}"))
        .header("Access-Control-Expose-Headers", "X-Render-Ms, X-Triangles")
        .body(png)
        .unwrap()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState { terrains: Mutex::new(terrains_dir()), ..Default::default() };
    tauri::Builder::default()
        .manage(state)
        .register_asynchronous_uri_scheme_protocol("tile", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_string();
            std::thread::spawn(move || {
                let state = tauri::Manager::state::<AppState>(&app);
                responder.respond(tile_response(&state, &path));
            });
        })
        .invoke_handler(tauri::generate_handler![list_maps, open_map, map_layers, to_ll, towns, navaids])
        .run(tauri::generate_context!())
        .expect("error while running the DCS map viewer");
}
