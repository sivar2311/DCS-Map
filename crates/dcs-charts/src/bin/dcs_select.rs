//! dcs_select --map <Map> --airfield A [B ...]: selection and naming of airfields from data/<Map>/*.json and the
//! preset, as JSON (for tools/check_select.py). The chart number counts the airfields charted in the repository
//! (reports/<Map>/runway_review.json, 'chart').

use dcs_charts::select::{naming, review_entry};
use serde_json::{json, Map, Value};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let m = get("--map").expect("--map");
    let i = a.iter().position(|x| x == "--airfield").expect("--airfield");
    let names: Vec<String> = a[i + 1..].iter().take_while(|x| !x.starts_with("--")).cloned().collect();
    let repo = std::env::var("DCS_GENERATOR").map(std::path::PathBuf::from).unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.."));
    let read = |p: std::path::PathBuf| -> Value { std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null) };
    let preset = read(repo.join("presets").join(format!("{m}.json")));
    let review = read(repo.join("reports").join(&m).join("runway_review.json"));
    let charted: Vec<String> = review
        .as_object()
        .map(|o| o.iter().filter(|(_, v)| v["chart"].as_bool() == Some(true)).map(|(k, _)| k.clone()).collect())
        .unwrap_or_default();
    let mut out = Map::new();
    for n in names {
        let d = read(repo.join("data").join(&m).join(format!("{}.json", n.replace(' ', "_"))));
        let nm = naming(&n, &d, &preset, Some(&charted));
        out.insert(
            n.clone(),
            json!({"review_preview": review_entry(&d, 0.0, 0.0, false), "review_repo": review_entry(&d, 1000.0, 1500.0, true),
                   "naming": nm, "gnd_numbered": nm.filename("GND", Some(1), true), "gnd_single": nm.filename("GND", None, false)}),
        );
    }
    println!("{}", serde_json::to_string(&Value::Object(out)).unwrap());
}
