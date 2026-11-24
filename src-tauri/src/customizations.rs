//! User-authored PAR labels, independent of extracted airfield data and chart caches.

use serde::{Deserialize, Serialize};
use dcs_core::projection::{self, Projection};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

const MAX_BYTES: u64 = 64 * 1024;
const INVALID: &str = "err.chart_customization_invalid";
const IO: &str = "err.chart_customization_io";

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Position {
    x: f64,
    z: f64,
}

impl Position {
    fn valid(self) -> bool {
        self.x.abs() <= 10_000_000.0 && self.z.abs() <= 10_000_000.0
    }
}

#[derive(Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct PageLabel {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    position: Option<Position>,
    #[serde(default)]
    hidden: bool,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub text: String,
    pub x: f64,
    pub z: f64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pages: BTreeMap<u32, PageLabel>,
}

impl Label {
    fn default_position(&self) -> Position {
        Position { x: self.x, z: self.z }
    }

    fn on_page(&self, page: u32) -> Option<Position> {
        match self.pages.get(&page) {
            Some(p) if p.hidden => None,
            Some(p) => Some(p.position.unwrap_or_else(|| self.default_position())),
            None => Some(self.default_position()),
        }
    }
}

fn par_page(sheet: &str) -> Option<u32> {
    sheet.rsplit_once("_PAR_P")?.1.parse::<u32>().ok().filter(|&p| p > 0)
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Customization {
    pub version: u32,
    pub terrain: String,
    pub airfield: String,
    pub manual: bool,
    pub labels: Vec<Label>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
}

// Encode the internal names rather than using display names or accepting path components.
fn key(s: &str) -> Result<String, String> {
    if s.is_empty() || s.len() > 120 || s.chars().any(char::is_control) {
        return Err(INVALID.into());
    }
    Ok(s.bytes().map(|b| format!("{b:02x}")).collect())
}

fn file(root: &Path, terrain: &str, airfield: &str) -> Result<PathBuf, String> {
    Ok(root.join("customizations").join(key(terrain)?).join(format!("{}.json", key(airfield)?)))
}

impl Customization {
    pub fn validate(&self, terrain: &str, airfield: &str) -> Result<(), String> {
        self.validate_inner(terrain, airfield, false)
    }

    fn validate_inner(&self, terrain: &str, airfield: &str, draft: bool) -> Result<(), String> {
        if self.version != 1 || self.terrain != terrain || self.airfield != airfield
            || self.labels.len() > 100
            || self.layout.as_ref().is_some_and(|s| s.len() != 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()))
            || self.labels.iter().any(|l| {
                (!draft && l.text.trim().is_empty()) || l.text.chars().count() > 80
                    || l.text.chars().any(char::is_control)
                    || !l.default_position().valid() || l.pages.len() > 32
                    || l.pages.iter().any(|(p, l)| *p == 0 || l.position.is_some_and(|p| !p.valid()))
            })
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

pub fn load(root: &Path, terrain: &str, airfield: &str) -> Result<Option<Customization>, String> {
    let f = match fs::File::open(file(root, terrain, airfield)?) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(IO.into()),
    };
    let mut bytes = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|_| IO)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(INVALID.into());
    }
    let doc: Customization = serde_json::from_slice(&bytes).map_err(|_| INVALID)?;
    doc.validate(terrain, airfield)?;
    Ok(Some(doc))
}

pub fn save(root: &Path, terrain: &str, airfield: &str, doc: &Customization) -> Result<(), String> {
    doc.validate(terrain, airfield)?;
    write_document(&file(root, terrain, airfield)?, doc)
}

fn write_document(target: &Path, doc: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(doc).map_err(|_| INVALID)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(INVALID.into());
    }
    let dir = target.parent().ok_or(IO)?;
    fs::create_dir_all(dir).map_err(|_| IO)?;
    // Write beside the destination, then replace it in one rename. Never truncate a saved document.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (temp, mut f) = loop {
        let p = dir.join(format!(".write-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => break (p, f),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(IO.into()),
        }
    };
    let result = f.write_all(&bytes).and_then(|()| f.sync_all());
    drop(f);
    let result = result.and_then(|()| fs::rename(&temp, target));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|_| IO.into())
}

#[tauri::command]
pub fn load_par_customization(name: String, airfield: String) -> Result<Option<Customization>, String> {
    load(&crate::home::home().dir, &name, &airfield)
}

#[tauri::command]
pub fn save_par_customization(name: String, airfield: String, doc: Customization) -> Result<(), String> {
    save(&crate::home::home().dir, &name, &airfield, &doc)
}

fn reset(root: &Path, terrain: &str, airfield: &str) -> Result<(), String> {
    match fs::remove_file(file(root, terrain, airfield)?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(_) => Err(IO.into()),
    }
}

#[tauri::command]
pub fn reset_par_customization(name: String, airfield: String) -> Result<(), String> {
    reset(&crate::home::home().dir, &name, &airfield)
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Debug)]
pub struct GndOptions {
    pub points: bool,
    pub table: bool,
}

impl Default for GndOptions {
    fn default() -> Self { Self { points: true, table: true } }
}

impl GndOptions {
    pub fn table_visible(self) -> bool { self.points && self.table }
}

fn gnd_file(name: &str, airfield: &str) -> Result<PathBuf, String> {
    Ok(crate::home::home().dir.join("customizations").join("gnd")
        .join(key(name)?).join(format!("{}.json", key(airfield)?)))
}

#[tauri::command]
pub fn load_gnd_options(name: String, airfield: String) -> Result<GndOptions, String> {
    read_gnd_options(&name, &airfield)
}

pub fn read_gnd_options(name: &str, airfield: &str) -> Result<GndOptions, String> {
    match fs::read(gnd_file(name, airfield)?) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| INVALID.into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(GndOptions::default()),
        Err(_) => Err(IO.into()),
    }
}

#[tauri::command]
pub fn save_gnd_options(name: String, airfield: String, options: GndOptions) -> Result<(), String> {
    write_document(&gnd_file(&name, &airfield)?, &options)
}

pub fn apply_gnd(svg: &str, opts: GndOptions) -> String {
    let mut result = svg.to_owned();
    if !opts.points {
        result = without_section(&result, "<!--GND-POINT-->", "<!--/GND-POINT-->");
    }
    if !opts.table_visible() {
        result = without_section(&result, "<!--GND-TABLE-->", "<!--/GND-TABLE-->");
    }
    result
}

#[derive(Clone, Copy)]
struct Grid([f64; 6]);

impl Grid {
    fn read(svg: &str) -> Option<Self> {
        let (_, tail) = svg.split_once("<!--PAR-GRID:")?;
        let (data, _) = tail.split_once("-->")?;
        let v: Vec<f64> = data.split(',').map(str::parse).collect::<Result<_, _>>().ok()?;
        Some(Self(v.try_into().ok()?))
    }

    fn ll(self, x: f64, y: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        (a + (c - a) * x / 100.0 + (e - a) * y / 100.0,
         b + (d - b) * x / 100.0 + (f - b) * y / 100.0)
    }

    fn xy(self, lat: f64, lon: f64) -> (f64, f64) {
        let [a, b, c, d, e, f] = self.0;
        let (u, v, w, q) = (c - a, e - a, d - b, f - b);
        let det = u * q - v * w;
        (100.0 * ((lat - a) * q - (lon - b) * v) / det,
         100.0 * ((lon - b) * u - (lat - a) * w) / det)
    }
}

fn projection(terrain: &Path) -> Option<Projection> {
    use std::{collections::HashMap, sync::{Mutex, OnceLock}};
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Option<Projection>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    cache.entry(terrain.to_owned())
        .or_insert_with(|| terrain.to_str().and_then(|p| Projection::fit(&projection::beacon_samples(p))))
        .clone()
}

fn without_auto(svg: &str) -> String {
    without_section(svg, "<!--PAR-AUTO-->", "<!--/PAR-AUTO-->")
}

fn without_section(mut svg: &str, start: &str, end: &str) -> String {
    let mut out = String::new();
    while let Some((before, tail)) = svg.split_once(start) {
        let Some((_, after)) = tail.split_once(end) else { break };
        out.push_str(before);
        svg = after;
    }
    out.push_str(svg);
    out
}

pub fn apply(svg: &str, terrain: &Path, sheet: &str, doc: &Customization) -> Option<String> {
    use dcs_charts::svg::{self, MX0, MX1, MY0};
    let bottom = par_bottom(svg);
    let grid = Grid::read(svg)?;
    let page = par_page(sheet)?;
    let mut labels = String::new();
    if !doc.labels.is_empty() {
        let proj = projection(terrain)?;
        for l in &doc.labels {
            let Some(pos) = l.on_page(page) else { continue };
            let (lat, lon) = proj.to_ll(pos.x, pos.z);
            let (x, y) = grid.xy(lat, lon);
            if x > MX0 as f64 && x < MX1 as f64 && y > MY0 as f64 && y < bottom as f64 {
                labels.push_str(&svg::tc(x, y, &l.text, 9.5, "bold", "#000", None));
            }
        }
    }
    if !labels.is_empty() {
        labels = format!(
            "<clipPath id=\"par-manual-clip\"><rect x=\"{MX0}\" y=\"{MY0}\" width=\"{}\" height=\"{}\"/></clipPath><g clip-path=\"url(#par-manual-clip)\">{labels}</g>",
            MX1 - MX0, bottom - MY0
        );
    }
    Some(without_auto(svg).replace("<!--PAR-LABELS-->", &labels))
}

fn safe_component(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':'])
}

fn editor_pages(name: &str, airfield: &str) -> Result<Vec<String>, String> {
    if !safe_component(name) {
        return Err(INVALID.into());
    }
    let cache = crate::home::cache_dir(name);
    let fps = dcs_charts::output::read_fps(&cache);
    let sheets = fps.get(airfield).and_then(|r| r["sheets"].as_array()).ok_or(INVALID)?;
    Ok(sheets.iter().filter_map(|s| s.as_str())
        .filter(|s| safe_component(s) && par_page(s).is_some()).map(str::to_owned).collect())
}

fn cached_par(cache: &Path, sheet: &str) -> Result<(String, Grid), String> {
    let svg = dcs_charts::output::read_sheet_svg(cache, sheet).ok_or(IO)?;
    let grid = Grid::read(&svg).ok_or(IO)?;
    Ok((svg, grid))
}

fn par_bottom(svg: &str) -> i64 {
    svg.split_once("<!--PAR-BOTTOM:")
        .and_then(|(_, tail)| tail.split_once("-->"))
        .and_then(|(value, _)| value.parse().ok())
        .unwrap_or(dcs_charts::svg::MY1)
}

fn editor_sheet(name: &str, airfield: &str, sheet: &str, expanded: bool) -> Result<(String, Grid), String> {
    if !editor_pages(name, airfield)?.iter().any(|s| s == sheet) {
        return Err(INVALID.into());
    }
    let cache = crate::home::cache_dir(name);
    if expanded {
        if let Some(svg) = dcs_charts::output::read_par_without_table(&cache, sheet) {
            if let Some(grid) = Grid::read(&svg) {
                return Ok((svg, grid));
            }
        }
    }
    cached_par(&cache, sheet)
}

fn seed_points(svg: &str) -> impl Iterator<Item = (String, f64, f64)> + '_ {
    svg.split("<!--PAR-SEED:").skip(1).filter_map(|tail| {
        let (data, _) = tail.split_once("-->")?;
        serde_json::from_str(data).ok()
    })
}

#[tauri::command]
pub fn par_editor_auto_labels(name: String, airfield: String) -> Result<Vec<Label>, String> {
    use dcs_charts::svg::{MX0, MX1, MY0, MY1};
    use std::collections::btree_map::Entry;
    let sheets = editor_pages(&name, &airfield)?;
    let cache = crate::home::cache_dir(&name);
    let proj = projection(&crate::home::terrains_dir().join(&name)).ok_or(IO)?;
    let mut labels: BTreeMap<String, Label> = BTreeMap::new();
    let mut pages = Vec::new();
    for sheet in sheets {
        let page = par_page(&sheet).ok_or(INVALID)?;
        pages.push(page);
        let (svg, grid) = cached_par(&cache, &sheet)?;
        for (text, x, y) in seed_points(&svg) {
            if !(MX0 as f64..MX1 as f64).contains(&x) || !(MY0 as f64..MY1 as f64).contains(&y) {
                continue;
            }
            let (lat, lon) = grid.ll(x, y);
            let (x, z) = proj.from_ll(lat, lon);
            let label = match labels.entry(text.clone()) {
                Entry::Vacant(e) => e.insert(Label { text, x, z, pages: BTreeMap::new() }),
                Entry::Occupied(e) => e.into_mut(),
            };
            label.pages.entry(page).or_insert(PageLabel { position: Some(Position { x, z }), hidden: false });
        }
    }
    for label in labels.values_mut() {
        for page in &pages {
            label.pages.entry(*page).or_insert(PageLabel { position: None, hidden: true });
        }
    }
    Ok(labels.into_values().collect())
}

#[tauri::command]
pub fn par_editor_preview(name: String, airfield: String, sheet: String, doc: Customization, draft: bool) -> Result<(String, Vec<Option<(f64, f64)>>, Option<String>, i64), String> {
    doc.validate_inner(&name, &airfield, draft)?;
    let page = par_page(&sheet).ok_or(INVALID)?;
    let (svg, grid) = editor_sheet(&name, &airfield, &sheet, doc.manual)?;
    let bottom = par_bottom(&svg);
    let proj = projection(&crate::home::terrains_dir().join(&name)).ok_or(IO)?;
    let points = doc.labels.iter().map(|l| {
        let p = l.on_page(page)?;
        let (lat, lon) = proj.to_ll(p.x, p.z);
        Some(grid.xy(lat, lon))
    }).collect();
    let layout = svg.split_once("<!--PAR-LAYOUT:").and_then(|(_, tail)| tail.split_once("-->")).map(|(s, _)| s.to_owned());
    Ok((if doc.manual { without_auto(&svg) } else { svg }, points, layout, bottom))
}

#[tauri::command]
pub fn par_editor_position(name: String, airfield: String, sheet: String, x: f64, y: f64, map_bottom: i64) -> Result<(f64, f64), String> {
    use dcs_charts::svg::{MX0, MX1, MY0, MY1};
    let (svg, grid) = editor_sheet(&name, &airfield, &sheet, map_bottom != MY1)?;
    if map_bottom != par_bottom(&svg)
        || !(MX0 as f64..MX1 as f64).contains(&x)
        || !(MY0 as f64..map_bottom as f64).contains(&y)
    {
        return Err(INVALID.into());
    }
    let proj = projection(&crate::home::terrains_dir().join(&name)).ok_or(IO)?;
    let (lat, lon) = grid.ll(x, y);
    Ok(proj.from_ll(lat, lon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnd_table_requires_points_without_removing_taxiway_labels() {
        let svg = "<svg><!--GND-POINT-->P1 marker<!--/GND-POINT-->TWY A<!--GND-TABLE-->see P2<!--/GND-TABLE--><!--GND-POINT-->P2 marker<!--/GND-POINT--></svg>";
        assert_eq!(apply_gnd(svg, GndOptions::default()), svg);
        let without_table = apply_gnd(svg, GndOptions { points: true, table: false });
        assert!(without_table.contains("P1 marker") && without_table.contains("P2 marker"));
        assert!(without_table.contains("TWY A") && !without_table.contains("see P2"));
        assert_eq!(apply_gnd(svg, GndOptions { points: false, table: true }), "<svg>TWY A</svg>");
    }

    #[test]
    fn labels_use_legacy_position_unless_a_page_overrides_it() {
        let mut l: Label = serde_json::from_str(r#"{"text":"APRON","x":1.0,"z":2.0}"#).unwrap();
        let p = Position { x: 9.0, z: 8.0 };
        l.pages.insert(3, PageLabel { position: Some(p), hidden: false });
        assert_eq!(l.on_page(2), Some(Position { x: 1.0, z: 2.0 }));
        assert_eq!(l.on_page(3), Some(p));
        l.pages.get_mut(&3).unwrap().hidden = true;
        let s = serde_json::to_string(&l).unwrap();
        let mut l: Label = serde_json::from_str(&s).unwrap();
        assert_eq!(l.on_page(3), None);
        l.pages.get_mut(&3).unwrap().hidden = false;
        assert_eq!(l.on_page(3), Some(p));
        assert_eq!(par_page("Example_PAR_P3"), Some(3));
        assert_eq!(par_page("Example_GND_P3"), None);
    }

    #[test]
    fn seed_metadata_reads_text_and_placement() {
        let svg = r#"<!--PAR-SEED:["A\u002d\u002dB",100.0,200.0]--><!--PAR-AUTO--><text>ignored</text><!--/PAR-AUTO--><!--PAR-SEED:["EAST",300,400]-->"#;
        assert_eq!(seed_points(svg).collect::<Vec<_>>(), vec![
            ("A--B".into(), 100.0, 200.0), ("EAST".into(), 300.0, 400.0),
        ]);
    }

    #[test]
    fn manual_empty_removes_auto_labels_and_table_without_removing_stands() {
        let doc = Customization {
            version: 1, terrain: "Kola".into(), airfield: "Rovaniemi".into(),
            manual: true, labels: vec![], layout: None,
        };
        let svg = "<svg><!--PAR-GRID:66,25,66,25.1,65.9,25--><!--PAR-AUTO--><text>RAMP NORTH</text><!--/PAR-AUTO--><text>42</text><!--PAR-LABELS--><!--PAR-AUTO--><text>RAMP TABLE</text><!--/PAR-AUTO--></svg>";
        let result = apply(svg, Path::new(""), "Rovaniemi_PAR_P2", &doc).unwrap();
        assert!(!result.contains("RAMP"));
        assert!(result.contains("<text>42</text>"));
        let grid = Grid::read(svg).unwrap();
        let (lat, lon) = grid.ll(500.0, 600.0);
        let (x, y) = grid.xy(lat, lon);
        assert!((x - 500.0).abs() < 1e-8 && (y - 600.0).abs() < 1e-8);
    }

    #[test]
    fn round_trip_and_reject_mismatched_replacement() {
        let root = std::env::temp_dir().join(format!(
            "dcs-viewer-customizations-{}-{:?}", std::process::id(), std::thread::current().id()
        ));
        let mut doc = Customization {
            version: 1, terrain: "Kola".into(), airfield: "Rovaniemi".into(),
            manual: true, labels: vec![], layout: None,
        };
        assert_eq!(load(&root, "Kola", "Rovaniemi").unwrap(), None);
        save(&root, "Kola", "Rovaniemi", &doc).unwrap();
        doc.labels.push(Label { text: "MIL APRON 1".into(), x: -123.25, z: 456.5, pages: BTreeMap::new() });
        save(&root, "Kola", "Rovaniemi", &doc).unwrap();
        assert_eq!(load(&root, "Kola", "Rovaniemi").unwrap().as_ref(), Some(&doc));
        doc.airfield = "Other".into();
        assert!(save(&root, "Kola", "Rovaniemi", &doc).is_err());
        assert_eq!(load(&root, "Kola", "Rovaniemi").unwrap().unwrap().airfield, "Rovaniemi");
        reset(&root, "Kola", "Rovaniemi").unwrap();
        assert_eq!(load(&root, "Kola", "Rovaniemi").unwrap(), None);
        reset(&root, "Kola", "Rovaniemi").unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
