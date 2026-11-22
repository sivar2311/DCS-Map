//! dcs_gnd --map <Map> --terrain <dir> --out <dir> [--unnumbered] [--year Y] [--force] --airfield A [B ...]
//! All sheets of airfields (GND, hold positions, PAR) as SVG and PNG (2x, resvg), from data/<Map> (or $CHART_DATA).
//! Unchanged airfields are skipped (<out>/reports/fingerprints.json).

use dcs_charts::output::{options, read_fps, render_airfield, write_fps, Job};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn read(p: PathBuf) -> Value {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let m = get("--map").expect("--map");
    let out = PathBuf::from(get("--out").expect("--out"));
    let i = a.iter().position(|x| x == "--airfield").expect("--airfield");
    let names: Vec<String> = a[i + 1..].iter().take_while(|x| !x.starts_with("--")).cloned().collect();
    let repo = std::env::var("DCS_GENERATOR").map(std::path::PathBuf::from).expect("set DCS_GENERATOR to the chart generator folder");
    let preset = read(repo.join("presets").join(format!("{m}.json")));
    let review = read(repo.join("reports").join(&m).join("runway_review.json"));
    let charted: Vec<String> = review
        .as_object()
        .map(|o| o.iter().filter(|(_, v)| v["chart"].as_bool() == Some(true)).map(|(k, _)| k.clone()).collect())
        .unwrap_or_default();
    let datadir = std::env::var("CHART_DATA").map(PathBuf::from).unwrap_or_else(|_| repo.join("data").join(&m));
    let year = get("--year")
        .and_then(|y| y.parse::<f64>().ok())
        .or_else(|| preset.get("mission_date").and_then(|v| v.as_str()).and_then(dcs_core::magvar::decimal_year));
    let models = get("--terrain").and_then(|t| dcs_core::magvar::cof_path(Path::new(&t))).and_then(|p| dcs_core::magvar::load(&p));
    let job = Job {
        map: &m,
        preset: &preset,
        charted: &charted,
        datadir: &datadir,
        out: &out,
        numbered: !a.iter().any(|x| x == "--unnumbered"),
        year,
        models: models.as_deref(),
        force: a.iter().any(|x| x == "--force"),
        viewer: false,
    };
    let opt = options();
    let mut fps = read_fps(&out);
    let mut failed = 0;
    for n in names {
        match render_airfield(&job, &n, &opt, &mut fps) {
            Ok(s) => println!("{n}: {}", s.join(", ")),
            Err(e) => {
                eprintln!("{n}: {e}");
                failed += 1;
            }
        }
    }
    write_fps(&out, &fps).unwrap();
    std::process::exit(if failed > 0 { 1 } else { 0 });
}
