//! Viewer home: the folder with config.json, presets\, data\<Map>\ and cache\<Map>\.
//! Next to the exe; if that folder is not writable (e.g. C:\Program Files), %LOCALAPPDATA%\DCS Map Viewer.
//! DCS_VIEWER_HOME overrides both (development).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// presets shipped inside the exe; written to presets\ when missing there (users may edit them)
const PRESETS: [(&str, &str); 7] = [
    ("Caucasus", include_str!("../../../presets/Caucasus.json")),
    ("GermanyColdWar", include_str!("../../../presets/GermanyColdWar.json")),
    ("Kola", include_str!("../../../presets/Kola.json")),
    ("MarianaIslands", include_str!("../../../presets/MarianaIslands.json")),
    ("Nevada", include_str!("../../../presets/Nevada.json")),
    ("PersianGulf", include_str!("../../../presets/PersianGulf.json")),
    ("Syria", include_str!("../../../presets/Syria.json")),
];

pub struct Home {
    pub dir: PathBuf,
    /// true: the exe folder was not writable, the data went to %LOCALAPPDATA%
    pub fallback: bool,
}

fn writable(d: &Path) -> bool {
    if std::fs::create_dir_all(d).is_err() {
        return false;
    }
    let t = d.join(".write-test");
    let ok = std::fs::write(&t, b"x").is_ok();
    let _ = std::fs::remove_file(&t);
    ok
}

pub fn home() -> &'static Home {
    static H: OnceLock<Home> = OnceLock::new();
    H.get_or_init(|| {
        let h = if let Ok(d) = std::env::var("DCS_VIEWER_HOME") {
            Home { dir: PathBuf::from(d), fallback: false }
        } else {
            let exe = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."));
            if writable(&exe) {
                Home { dir: exe, fallback: false }
            } else {
                let la = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
                Home { dir: la.join("DCS Map Viewer"), fallback: true }
            }
        };
        let pd = h.dir.join("presets");
        let _ = std::fs::create_dir_all(&pd);
        for (n, txt) in PRESETS {
            let f = pd.join(format!("{n}.json"));
            if !f.exists() {
                let _ = std::fs::write(f, txt);
            }
        }
        h
    })
}

pub fn data_dir(map: &str) -> PathBuf {
    home().dir.join("data").join(map)
}

pub fn cache_dir(map: &str) -> PathBuf {
    home().dir.join("cache").join(map)
}

pub fn preset(map: &str) -> Value {
    std::fs::read(home().dir.join("presets").join(format!("{map}.json")))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .or_else(|| PRESETS.iter().find(|p| p.0 == map).and_then(|p| serde_json::from_str(p.1).ok()))
        .unwrap_or(Value::Null)
}

// ---------------------------------------------------------------- config.json
pub fn config() -> Value {
    std::fs::read(home().dir.join("config.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| json!({}))
}

pub fn save_config(c: &Value) -> Result<(), String> {
    std::fs::write(home().dir.join("config.json"), serde_json::to_string_pretty(c).unwrap()).map_err(|e| e.to_string())
}

/// reference date of the magnetic variation: config per map, else the preset's mission_date
pub fn map_date(map: &str) -> (Option<String>, Option<String>) {
    let pre = preset(map).get("mission_date").and_then(|v| v.as_str()).map(String::from);
    let own = config().get("dates").and_then(|d| d.get(map)).and_then(|v| v.as_str()).map(String::from);
    (own.or_else(|| pre.clone()), pre)
}

pub fn set_map_date(map: &str, date: Option<&str>) -> Result<(), String> {
    let mut c = config();
    if !c.get("dates").is_some_and(|d| d.is_object()) {
        c["dates"] = json!({});
    }
    match date {
        Some(d) => c["dates"][map] = json!(d),
        None => {
            c["dates"].as_object_mut().unwrap().remove(map);
        }
    }
    save_config(&c)
}

// ---------------------------------------------------------------- DCS installation
fn is_dcs(d: &Path) -> bool {
    d.join("Mods").join("terrains").is_dir()
}

/// installation folders DCS registers (standalone, open beta)
fn registry_paths() -> Vec<PathBuf> {
    let mut out = vec![];
    for key in [r"HKCU\Software\Eagle Dynamics\DCS World", r"HKCU\Software\Eagle Dynamics\DCS World OpenBeta"] {
        let mut cmd = std::process::Command::new("reg");
        cmd.args(["query", key, "/v", "Path"]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if let Ok(o) = cmd.output() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                if let Some(i) = line.find("REG_SZ") {
                    out.push(PathBuf::from(line[i + 6..].trim()));
                }
            }
        }
    }
    out
}

/// the DCS installation: config, DCS_TERRAINS, registry, usual folders
pub fn dcs_dir() -> Option<PathBuf> {
    if let Some(d) = config().get("dcs").and_then(|v| v.as_str()) {
        if is_dcs(Path::new(d)) {
            return Some(PathBuf::from(d));
        }
    }
    if let Ok(t) = std::env::var("DCS_TERRAINS") {
        let p = PathBuf::from(t);
        if let Some(d) = p.parent().and_then(|m| m.parent()) {
            if is_dcs(d) {
                return Some(d.to_path_buf());
            }
        }
    }
    let mut c = registry_paths();
    for drive in ["C", "D", "E", "F"] {
        for rel in [
            r"Program Files\Eagle Dynamics\DCS World",
            r"Program Files\Eagle Dynamics\DCS World OpenBeta",
            r"Program Files\DCS World",
            r"DCS World",
            r"Program Files (x86)\Steam\steamapps\common\DCSWorld",
            r"SteamLibrary\steamapps\common\DCSWorld",
        ] {
            c.push(PathBuf::from(format!(r"{drive}:\{rel}")));
        }
    }
    c.into_iter().find(|d| is_dcs(d))
}

pub fn terrains_dir() -> PathBuf {
    dcs_dir().map(|d| d.join("Mods").join("terrains")).unwrap_or_default()
}

pub fn is_dcs_dir(d: &str) -> bool {
    is_dcs(Path::new(d))
}
