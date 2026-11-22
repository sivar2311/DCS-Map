//! Extraction in the background when a map is opened: every airfield of AirfieldsTaxiways\ into data\<Map>\,
//! once per map. data\<Map>\manifest.json keeps a stamp of the terrain files, the extraction code and the preset;
//! a changed stamp extracts everything again, otherwise only missing airfields. data\<Map>\overlay.json holds the
//! simplified geometry the viewer draws as airfield layer (runways, taxiways, buildings, stand numbers).
//! Progress goes out as event 'extract-progress' {map, n, total, what, left, done}.

use crate::home;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// extraction code: part of the stamp
const CODE: [&str; 4] = [
    include_str!("../../crates/dcs-charts/src/extract.rs"),
    include_str!("../../crates/dcs-charts/src/runway.rs"),
    include_str!("../../crates/dcs-charts/src/signs.rs"),
    include_str!("extract_bg.rs"),
];

fn fnv(h: &mut u64, b: &[u8]) {
    for &x in b {
        *h ^= x as u64;
        *h = h.wrapping_mul(0x100_0000_01b3);
    }
}

/// stamp of what the extraction reads: terrain files (size, time), code, preset
pub fn stamp(terrain: &Path, map: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in CODE {
        fnv(&mut h, c.as_bytes());
    }
    fnv(&mut h, serde_json::to_string(&home::preset(map)).unwrap_or_default().as_bytes());
    let mut files: Vec<PathBuf> = vec![terrain.join("beacons.lua"), terrain.join("radio.lua")];
    for d in ["AirfieldsTaxiways", "Scenes", "surface"] {
        if let Ok(rd) = std::fs::read_dir(terrain.join(d)) {
            files.extend(rd.flatten().map(|e| e.path()));
        }
    }
    files.sort();
    for f in files {
        if let Ok(m) = std::fs::metadata(&f) {
            let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
            fnv(&mut h, format!("{}|{}|{t};", f.file_name().unwrap_or_default().to_string_lossy(), m.len()).as_bytes());
        }
    }
    format!("{h:016x}")
}

/// internal names of every taxi network of the map
pub fn networks(terrain: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(terrain.join("AirfieldsTaxiways"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "rn5"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().to_string()))
        .collect();
    v.sort();
    v
}

fn read(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

fn r1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// what the airfield layer draws, in DCS metres (x north, z east)
pub fn overlay_entry(d: &Value, proj: &dcs_core::projection::Projection) -> Value {
    let arr = |k: &str| d.get(k).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let xz = |v: &Value| -> Option<[f64; 2]> { Some([r1(v.get(0)?.as_f64()?), r1(v.get(1)?.as_f64()?)]) };
    let runways: Vec<Value> = arr("runway_geometry")
        .iter()
        .filter_map(|r| {
            Some(json!({"a": xz(r.get("end_a")?)?, "b": xz(r.get("end_b")?)?, "w": r.get("width").and_then(|w| w.as_f64()).unwrap_or(45.0),
                        "grass": r.get("grass").and_then(|g| g.as_bool()).unwrap_or(false),
                        "na": r.get("name_a"), "nb": r.get("name_b")}))
        })
        .collect();
    let taxi: Vec<Value> = arr("network")
        .iter()
        .filter(|e| !e.get("type").and_then(|t| t.as_str()).unwrap_or("").starts_with("runway"))
        .filter_map(|e| Some(Value::Array(e.get("xz")?.as_array()?.iter().filter_map(|q| xz(q).map(|p| json!(p))).collect())))
        .collect();
    let buildings: Vec<Value> = arr("buildings")
        .iter()
        .filter_map(|b| {
            let ll = b.get("ll")?.as_array()?;
            Some(Value::Array(
                ll.iter()
                    .filter_map(|q| {
                        let (x, z) = proj.from_ll(q.get(0)?.as_f64()?, q.get(1)?.as_f64()?);
                        Some(json!([r1(x), r1(z)]))
                    })
                    .collect(),
            ))
        })
        .collect();
    let stands: Vec<Value> = arr("nodes")
        .iter()
        .filter(|n| n.get("type").and_then(|t| t.as_str()).unwrap_or("").starts_with("stand"))
        .filter_map(|n| {
            let nm = n.get("name")?.as_str()?;
            if nm.is_empty() || nm.contains('#') {
                return None;
            }
            Some(json!([r1(n.get("x")?.as_f64()?), r1(n.get("z")?.as_f64()?), nm]))
        })
        .collect();
    json!({"runways": runways, "taxi": taxi, "buildings": buildings, "stands": stands})
}

/// add / replace airfields in data\<Map>\overlay.json
pub fn overlay_update(map: &str, items: Vec<(String, Value)>) {
    let f = home::data_dir(map).join("overlay.json");
    let mut o: Map<String, Value> = read(&f).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    for (k, v) in items {
        o.insert(k, v);
    }
    let _ = std::fs::write(f, serde_json::to_string(&Value::Object(o)).unwrap());
}

pub fn overlay(map: &str) -> Value {
    read(&home::data_dir(map).join("overlay.json")).unwrap_or_else(|| json!({}))
}

fn emit(app: &tauri::AppHandle, map: &str, n: usize, total: usize, what: &str, left: Option<u64>, done: bool) {
    use tauri::Emitter;
    let _ = app.emit("extract-progress", json!({"map": map, "n": n, "total": total, "what": what, "left": left, "done": done}));
}

/// extract what is missing or outdated; runs in its own thread (one per map at a time)
pub fn run(app: &tauri::AppHandle, terrain: &Path, map: &str) -> Result<(), String> {
    let dd = home::data_dir(map);
    std::fs::create_dir_all(&dd).map_err(|e| e.to_string())?;
    let mf = dd.join("manifest.json");
    let st = stamp(terrain, map);
    let man = read(&mf).unwrap_or(Value::Null);
    let same = man.get("stamp").and_then(|v| v.as_str()) == Some(&st);
    let nets = networks(terrain);
    let done_before: Vec<String> = if same {
        man.get("airfields").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
    } else {
        vec![]
    };
    let todo: Vec<&String> = nets.iter().filter(|n| !done_before.contains(n)).collect();
    if todo.is_empty() && dd.join("overlay.json").exists() {
        emit(app, map, 0, 0, "", None, true);
        return Ok(());
    }
    emit(app, map, 0, todo.len(), "@loading", None, false);
    let m = dcs_charts::extract::MapCtx::open(terrain, &home::home().dir)?;
    let t0 = std::time::Instant::now();
    let mut done: Vec<String> = done_before.clone();
    let mut items: Vec<(String, Value)> = vec![];
    for (k, net) in todo.iter().enumerate() {
        let left = (k > 0).then(|| (t0.elapsed().as_secs_f64() / k as f64 * (todo.len() - k) as f64) as u64);
        emit(app, map, k + 1, todo.len(), net, left, false);
        // a failing airfield (no usable data) is not tried again until the stamp changes
        if let Ok((disp, data)) = dcs_charts::extract::extract_one(&m, net) {
            let f = dd.join(format!("{}.json", disp.replace(' ', "_")));
            if std::fs::write(&f, serde_json::to_string_pretty(&data).unwrap_or_default()).is_ok() {
                items.push((disp, overlay_entry(&data, &m.proj)));
            }
        }
        done.push(net.to_string());
        if items.len() >= 20 {
            overlay_update(map, std::mem::take(&mut items));
            let _ = std::fs::write(&mf, serde_json::to_string_pretty(&json!({"stamp": st, "airfields": done})).unwrap());
        }
    }
    if !dd.join("overlay.json").exists() {
        // overlay lost: rebuild it from every data file of the map
        for e in std::fs::read_dir(&dd).into_iter().flatten().flatten() {
            let p = e.path();
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if p.extension().is_none_or(|x| x != "json") || stem == "manifest" || stem == "overlay" {
                continue;
            }
            if let Some(d) = read(&p) {
                let name = d.get("airfield").and_then(|v| v.as_str()).map(String::from).unwrap_or(stem.replace('_', " "));
                if !items.iter().any(|i| i.0 == name) {
                    items.push((name, overlay_entry(&d, &m.proj)));
                }
            }
        }
    }
    overlay_update(map, items);
    std::fs::write(&mf, serde_json::to_string_pretty(&json!({"stamp": st, "airfields": done})).unwrap()).map_err(|e| e.to_string())?;
    emit(app, map, todo.len(), todo.len(), "", None, true);
    Ok(())
}
