//! Viewer home: the folder with config.json, presets\, data\<Map>\ and cache\<Map>\.
//! Next to the exe; if that folder is not writable (e.g. C:\Program Files), %LOCALAPPDATA%\DCS Map Viewer.
//! DCS_VIEWER_HOME overrides both (development).

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// presets shipped inside the exe; written to presets\ when missing there (users may edit them)
const PRESETS: [(&str, &str); 7] = [
    ("Caucasus", include_str!("../../presets/Caucasus.json")),
    ("GermanyColdWar", include_str!("../../presets/GermanyColdWar.json")),
    ("Kola", include_str!("../../presets/Kola.json")),
    ("MarianaIslands", include_str!("../../presets/MarianaIslands.json")),
    ("Nevada", include_str!("../../presets/Nevada.json")),
    ("PersianGulf", include_str!("../../presets/PersianGulf.json")),
    ("Syria", include_str!("../../presets/Syria.json")),
];

pub struct Home {
    pub dir: PathBuf,
    /// true: the exe folder was not writable, the data went to %LOCALAPPDATA%
    pub fallback: bool,
    /// true: chosen in the settings ('DCS Map Viewer.ini')
    pub custom: bool,
}

#[cfg(windows)]
fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(windows)]
fn local_dir() -> PathBuf {
    std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir()).join("DCS Map Viewer")
}

#[cfg(not(windows))]
fn local_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from).map(|p| p.join(".local/share")))
        .unwrap_or_else(std::env::temp_dir).join("dcs-map-viewer")
}

/// where the chosen data folder is noted: next to the exe, else in %LOCALAPPDATA%
fn ini_files() -> Vec<PathBuf> {
    vec![
        #[cfg(windows)]
        exe_dir().join("DCS Map Viewer.ini"),
        local_dir().join("DCS Map Viewer.ini"),
    ]
}

fn ini_dir() -> Option<PathBuf> {
    ini_files().iter().find_map(|f| {
        let t = std::fs::read_to_string(f).ok()?;
        t.lines().find_map(|l| l.strip_prefix("data=").map(|v| PathBuf::from(v.trim()))).filter(|p| !p.as_os_str().is_empty())
    })
}

/// the data folder without a choice: next to the exe, else %LOCALAPPDATA%
pub fn default_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let exe = exe_dir();
        if writable(&exe) { return exe; }
    }
    local_dir()
}

const INVALID_PATH: &str = "err.invalid_path";

pub(crate) fn safe_component(name: &str) -> bool {
    if name.is_empty() || name.ends_with(['.', ' '])
        || name.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '"' | '*' | '?' | '<' | '>' | '|')) {
        return false;
    }
    #[cfg(windows)]
    {
        let stem = name.split('.').next().unwrap().trim_end().to_ascii_uppercase();
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
            || ["COM", "LPT"].iter().any(|p| stem.strip_prefix(p)
                .is_some_and(|s| matches!(s, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))) {
            return false;
        }
    }
    true
}

pub(crate) fn user_directory(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() { return Err(INVALID_PATH.into()); }
    let dir = path.canonicalize().map_err(|_| INVALID_PATH)?;
    if !dir.is_dir() || dir.to_str().is_none_or(|s| s.chars().any(char::is_control))
        || dir.ancestors().any(is_dcs) {
        return Err(INVALID_PATH.into());
    }
    Ok(dir)
}

fn redirected(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // FILE_ATTRIBUTE_REPARSE_POINT also covers directory junctions.
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    { metadata.file_type().is_symlink() }
}

pub(crate) fn validate_regular_file(path: &Path) -> Result<(), String> {
    if !path.file_name().and_then(|s| s.to_str()).is_some_and(safe_component) {
        return Err(INVALID_PATH.into());
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !redirected(&meta) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        _ => Err(INVALID_PATH.into()),
    }
}

pub(crate) fn check_export_file(path: &Path) -> Result<(), String> {
    let dir = path.parent().ok_or(INVALID_PATH)?;
    if user_directory(dir)? != dir { return Err(INVALID_PATH.into()); }
    validate_regular_file(path)
}

pub(crate) fn write_export_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    check_export_file(path)?;
    let dir = path.parent().ok_or(INVALID_PATH)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    temp.write_all(bytes).map_err(|e| e.to_string())?;
    check_export_file(path)?;
    temp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}

fn copy_data(from: &Path, to: &Path) -> Result<(), String> {
    let meta = match std::fs::symlink_metadata(from) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    if redirected(&meta) { return Err(INVALID_PATH.into()); }
    if meta.is_dir() {
        match std::fs::symlink_metadata(to) {
            Ok(meta) if meta.is_dir() && !redirected(&meta) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir(to).map_err(|e| e.to_string())?;
            }
            _ => return Err(INVALID_PATH.into()),
        }
        for entry in std::fs::read_dir(from).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_data(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if meta.is_file() {
        use std::io::Write;
        let dir = to.parent().ok_or(INVALID_PATH)?;
        validate_regular_file(to)?;
        let mut dest = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        let mut source = std::fs::File::open(from).map_err(|e| e.to_string())?;
        std::io::copy(&mut source, &mut dest).map_err(|e| e.to_string())?;
        dest.flush().map_err(|e| e.to_string())?;
        dest.persist(to).map_err(|e| e.to_string())?;
    } else {
        return Err(INVALID_PATH.into());
    }
    Ok(())
}

/// Choose the data folder (empty resets the default) and optionally migrate local data.
pub fn set_data_dir(path: &str, copy: bool) -> Result<(), String> {
    let target = if path.is_empty() { default_dir() } else { PathBuf::from(path) };
    if path.is_empty() { std::fs::create_dir_all(&target).map_err(|e| e.to_string())?; }
    let target = user_directory(&target)?;
    let cur = home().dir.canonicalize().map_err(|_| INVALID_PATH)?;
    if target != cur && (target.starts_with(&cur) || cur.starts_with(&target)) {
        return Err(INVALID_PATH.into());
    }
    if !writable(&target) {
        return Err(format!("err.not_writable|{}", target.display()));
    }
    if copy && target != cur {
        for n in ["config.json", "presets", "data", "cache", "customizations"] {
            copy_data(&cur.join(n), &target.join(n))?;
        }
    }
    let text = if path.is_empty() { String::new() } else { format!("data={}\n", target.display()) };
    for f in ini_files() {
        let _ = std::fs::remove_file(&f);
    }
    if !text.is_empty() {
        let files = ini_files();
        let write = |p: &Path| -> std::io::Result<()> {
            std::fs::create_dir_all(p.parent().unwrap())?;
            std::fs::write(p, &text)
        };
        if !files.iter().any(|p| write(p).is_ok()) {
            return Err(format!("err.not_writable|{}", local_dir().display()));
        }
    }
    Ok(())
}

fn writable(d: &Path) -> bool {
    if d.ancestors().any(is_dcs) || std::fs::create_dir_all(d).is_err() {
        return false;
    }
    tempfile::NamedTempFile::new_in(d).is_ok()
}

pub fn home() -> &'static Home {
    static H: OnceLock<Home> = OnceLock::new();
    H.get_or_init(|| {
        let h = if let Ok(d) = std::env::var("DCS_VIEWER_HOME") {
            Home { dir: PathBuf::from(d), fallback: false, custom: true }
        } else if let Some(d) = ini_dir().filter(|d| writable(d)) {
            Home { dir: d, fallback: false, custom: true }
        } else {
            let dir = default_dir();
            Home { fallback: cfg!(windows) && dir == local_dir(), dir, custom: false }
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

/// mission_date of the preset (default date of a new mission on the map)
pub fn preset_date(map: &str) -> Option<String> {
    preset(map).get("mission_date").and_then(|v| v.as_str()).map(String::from)
}

/// reference year of the magnetic variation: config per map, else the preset's year (else 2020); and the
/// preset's year
pub fn map_year(map: &str) -> (i32, Option<i32>) {
    let pre = preset_date(map).and_then(|d| d.get(..4).and_then(|y| y.parse().ok()));
    let c = config();
    // 'dates' (date per map) of earlier versions counts with its year
    let own = c.get("years").and_then(|d| d.get(map)).and_then(|v| v.as_i64()).map(|v| v as i32).or_else(|| {
        c.get("dates").and_then(|d| d.get(map)).and_then(|v| v.as_str()).and_then(|d| d.get(..4)).and_then(|y| y.parse().ok())
    });
    (own.or(pre).unwrap_or(2020), pre)
}

/// own year of a map (None: back to the preset's year)
pub fn set_map_year(map: &str, year: Option<i32>) -> Result<(), String> {
    let mut c = config();
    if !c.get("years").is_some_and(|d| d.is_object()) {
        c["years"] = json!({});
    }
    if let Some(d) = c.get_mut("dates").and_then(|d| d.as_object_mut()) {
        d.remove(map);
    }
    match year.filter(|y| Some(*y) != map_year(map).1) {
        Some(y) => c["years"][map] = json!(y),
        None => {
            c["years"].as_object_mut().unwrap().remove(map);
        }
    }
    save_config(&c)
}

/// decimal year for the variation: the year on the day of the preset's mission date (else 1 June)
pub fn decimal_year(map: &str, year: i32) -> Option<f64> {
    let md = preset_date(map).and_then(|d| d.get(5..).map(String::from)).unwrap_or_else(|| "06-01".into());
    dcs_core::magvar::decimal_year(&format!("{year}-{md}"))
}

// ---------------------------------------------------------------- DCS installation
fn is_dcs(d: &Path) -> bool {
    d.join("Mods").join("terrains").is_dir()
}

/// installation folders DCS registers (standalone, open beta)
#[cfg(windows)]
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
    installation_candidates().into_iter().find(|d| is_dcs(d))
}

#[cfg(windows)]
fn installation_candidates() -> Vec<PathBuf> {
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
    c
}

#[cfg(not(windows))]
fn installation_candidates() -> Vec<PathBuf> {
    ["/mnt/c/Programme/DCS World", "/mnt/c/Program Files/DCS World",
     "/mnt/c/Program Files/Eagle Dynamics/DCS World"].into_iter().map(PathBuf::from).collect()
}

pub fn terrains_dir() -> PathBuf {
    dcs_dir().map(|d| d.join("Mods").join("terrains")).unwrap_or_default()
}

pub fn is_dcs_dir(d: &str) -> bool {
    is_dcs(Path::new(d))
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn export_stays_in_a_canonical_directory_and_replaces_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let file = root.join("A & B.pdf");
        write_export_file(&file, b"old").unwrap();
        let original = root.join("original.pdf");
        std::fs::hard_link(&file, &original).unwrap();
        write_export_file(&file, b"new").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"new");
        assert_eq!(std::fs::read(&original).unwrap(), b"old");
        assert!(check_export_file(&root).is_err());
        assert!(user_directory(Path::new("relative")).is_err());
        assert!(!safe_component("file.pdf:stream"));
        assert!(!safe_component(".."));
    }

    #[test]
    fn a_dcs_directory_is_never_an_export_or_migration_target() {
        let temp = tempfile::tempdir().unwrap();
        let terrains = temp.path().join("Mods").join("terrains");
        std::fs::create_dir_all(&terrains).unwrap();
        assert!(user_directory(&terrains).is_err());
        assert!(!writable(&terrains));
    }

    #[test]
    fn migration_copies_data_to_the_selected_directory() {
        let from = tempfile::tempdir().unwrap();
        let to = tempfile::tempdir().unwrap();
        let src = from.path().join("data");
        let dst = to.path().join("data");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(src.join("map.json"), b"map").unwrap();
        copy_data(&src, &dst).unwrap();
        assert_eq!(std::fs::read(dst.join("map.json")).unwrap(), b"map");
        assert!(validate_regular_file(&dst).is_err());
    }
}
