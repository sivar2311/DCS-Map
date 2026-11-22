//! dcs_extract --terrain <Mods/terrains/Map> --airfield A [B ...] [--out data/<Map>]
//! Rust port of extract/dcs_extract.py: writes <out>/<display name with underscores>.json.

use dcs_charts::extract::{extract_one, MapCtx};
use std::path::PathBuf;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let terrain = PathBuf::from(get("--terrain").expect("--terrain"));
    let repo = std::env::var("DCS_GENERATOR").map(std::path::PathBuf::from).expect("set DCS_GENERATOR to the chart generator folder");
    let tname = terrain.file_name().unwrap().to_string_lossy().to_string();
    let out = get("--out").map(PathBuf::from).unwrap_or_else(|| repo.join("data").join(&tname));
    let i = a.iter().position(|x| x == "--airfield").expect("--airfield");
    let names: Vec<String> = a[i + 1..].iter().take_while(|x| !x.starts_with("--")).cloned().collect();
    let t = std::time::Instant::now();
    let m = MapCtx::open(&terrain, &repo).unwrap_or_else(|e| panic!("{e}"));
    eprintln!("map read in {:.1} s", t.elapsed().as_secs_f64());
    std::fs::create_dir_all(&out).unwrap();
    let mut failed = vec![];
    for (k, n) in names.iter().enumerate() {
        let t = std::time::Instant::now();
        match extract_one(&m, n) {
            Ok((disp, data)) => {
                let f = out.join(format!("{}.json", disp.replace(' ', "_")));
                std::fs::write(&f, serde_json::to_string_pretty(&data).unwrap()).unwrap();
                println!("extract {}/{} {} ({:.1} s) -> {}", k + 1, names.len(), disp, t.elapsed().as_secs_f64(), f.display());
            }
            Err(e) => {
                println!("FAILED {n}: {e}");
                failed.push(n.clone());
            }
        }
    }
    if !failed.is_empty() {
        println!("failed: {failed:?}");
        std::process::exit(1);
    }
}
