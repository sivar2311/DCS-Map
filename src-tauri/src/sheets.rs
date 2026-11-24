//! Chart sheets in the viewer: drawn once (cache\<Map>\svg\, without variation); the variation of the chosen
//! year is set in when a sheet is shown or saved (dcs_charts::output::apply_var); state of an airfield's sheets
//! (fingerprints); saving as PNG, SVG, PDF. Cache names '<name>[_<code>]_<GND|PAR>_P<n>', saved files get the
//! year: '<name>[_<code>]_<year>_<GND|PAR>_P<n>'.

use crate::home;
use dcs_charts::output::{self, Job};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// everything a Job borrows, for one map
pub struct Own {
    pub name: String,
    preset: Value,
    models: Option<std::sync::Arc<Vec<dcs_core::magvar::Model>>>,
    datadir: PathBuf,
    pub out: PathBuf,
}

impl Own {
    pub fn new(name: &str, terrain: &Path) -> Own {
        Own { name: name.into(), preset: home::preset(name), models: models(terrain), datadir: home::data_dir(name), out: home::cache_dir(name) }
    }
    pub fn job(&self) -> Job<'_> {
        Job {
            map: &self.name,
            preset: &self.preset,
            charted: &[],
            datadir: &self.datadir,
            out: &self.out,
            numbered: false,
            year: None,
            models: self.models.as_deref().map(|v| v.as_slice()),
            force: false,
            viewer: true,
        }
    }
    pub fn fps(&self) -> Map<String, Value> {
        output::read_fps(&self.out)
    }
}

/// the IGRF model of a terrain's DCS installation, read once
fn models(terrain: &Path) -> Option<std::sync::Arc<Vec<dcs_core::magvar::Model>>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static M: OnceLock<Mutex<HashMap<PathBuf, Option<Arc<Vec<dcs_core::magvar::Model>>>>>> = OnceLock::new();
    let m = M.get_or_init(Default::default);
    if let Some(v) = m.lock().unwrap().get(terrain) {
        return v.clone();
    }
    let v = dcs_core::magvar::cof_path(terrain).and_then(|p| dcs_core::magvar::load(&p)).map(Arc::new);
    m.lock().unwrap().insert(terrain.to_path_buf(), v.clone());
    v
}

/// variation (east positive) of the airfield a sheet belongs to, for the year; None without IGRF model
fn variation(name: &str, terrain: &Path, fps: &Map<String, Value>, sheet: &str, year: i32) -> Option<f64> {
    let rec = fps.values().find(|r| r.get("sheets").and_then(|s| s.as_array()).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(sheet))))?;
    let r = rec.get("ref")?.as_array()?;
    let (lat, lon) = (r.first()?.as_f64()?, r.get(1)?.as_f64()?);
    let m = models(terrain)?;
    dcs_core::magvar::declination(lat, lon, home::decimal_year(name, year)?, &m, 0.0)
}

/// a cached sheet with the variation of the year set in
pub fn sheet_svg(name: &str, terrain: &Path, sheet: &str, year: i32) -> Option<String> {
    let cache = home::cache_dir(name);
    let fps = output::read_fps(&cache);
    let v = variation(name, terrain, &fps, sheet, year);
    if let Some(opts) = gnd_options(name, sheet, &fps) {
        if sheet.ends_with("_GND_P2") && !opts.table_visible() { return None; }
        let svg = gnd_svg(&cache, sheet, opts)?;
        return Some(crate::customizations::apply_gnd(&output::apply_var(&svg, v, year), opts));
    }
    let svg = output::apply_var(&output::read_sheet_svg(&cache, sheet)?, v, year);
    Some(match par_customization(name, sheet, &fps) {
        Some(doc) => {
            let alternate = output::read_par_without_table(&cache, sheet);
            crate::customizations::apply(alternate.as_deref().unwrap_or(&svg), terrain, sheet, &doc).unwrap_or(svg)
        }
        None => svg,
    })
}

fn gnd_svg(cache: &Path, sheet: &str, opts: crate::customizations::GndOptions) -> Option<String> {
    if !opts.table_visible() && sheet.ends_with("_GND_P1") {
        if let Some(svg) = output::read_gnd_without_table(cache, sheet) {
            return Some(svg);
        }
    }
    output::read_sheet_svg(cache, sheet)
}

fn sheet_airfield<'a>(sheet: &str, fps: &'a Map<String, Value>) -> Option<&'a str> {
    fps.iter().find(|(_, r)| {
        r["sheets"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(sheet)))
    }).map(|(airfield, _)| airfield.as_str())
}

fn gnd_options(name: &str, sheet: &str, fps: &Map<String, Value>) -> Option<crate::customizations::GndOptions> {
    if !sheet.ends_with("_GND_P1") && !sheet.ends_with("_GND_P2") { return None; }
    crate::customizations::read_gnd_options(name, sheet_airfield(sheet, fps)?).ok()
}

pub fn exportable(name: &str, mut sheets: Vec<String>) -> Vec<String> {
    if sheets.iter().any(|s| s.ends_with("_GND_P2")) {
        let fps = output::read_fps(&home::cache_dir(name));
        sheets.retain(|s| !s.ends_with("_GND_P2") || gnd_options(name, s, &fps).is_none_or(|o| o.table_visible()));
    }
    sheets
}

fn par_customization(name: &str, sheet: &str, fps: &Map<String, Value>) -> Option<crate::customizations::Customization> {
    if !sheet.rsplit_once('_')?.0.ends_with("_PAR") {
        return None;
    }
    let (airfield, _) = fps.iter().find(|(_, r)| {
        r["sheets"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(sheet)))
    })?;
    crate::customizations::load(&home::home().dir, name, airfield).ok().flatten().filter(|d| d.manual)
}

/// thumbnail of a cached sheet (made from the SVG when missing)
pub fn thumb_file(name: &str, sheet: &str) -> Option<Vec<u8>> {
    let cache = home::cache_dir(name);
    if sheet.ends_with("_GND_P1") || sheet.ends_with("_GND_P2") {
        if let Some(opts) = gnd_options(name, sheet, &output::read_fps(&cache)) {
            if !opts.table_visible() {
                if sheet.ends_with("_GND_P2") { return None; }
                let svg = gnd_svg(&cache, sheet, opts)?;
                let svg = crate::customizations::apply_gnd(&output::apply_var(&svg, None, 0), opts);
                return output::thumb(&svg, output::shared_options(), output::THUMB_W).ok();
            }
        }
    }
    if sheet.rsplit_once('_').is_some_and(|(s, _)| s.ends_with("_PAR")) {
        if let Some(doc) = par_customization(name, sheet, &output::read_fps(&cache)) {
            let svg = output::read_par_without_table(&cache, sheet).or_else(|| output::read_sheet_svg(&cache, sheet))?;
            if let Some(svg) = crate::customizations::apply(&svg, &home::terrains_dir().join(name), sheet, &doc) {
                return output::thumb(&svg, output::shared_options(), output::THUMB_W).ok();
            }
        }
    }
    let tf = output::thumb_path(&cache, sheet);
    if let Ok(b) = std::fs::read(&tf) {
        return Some(b);
    }
    let svg = output::read_sheet_svg(&cache, sheet)?;
    let b = output::thumb(&output::apply_var(&svg, None, 0), output::shared_options(), output::THUMB_W).ok()?;
    let _ = std::fs::create_dir_all(tf.parent()?);
    let _ = std::fs::write(&tf, &b);
    Some(b)
}

/// state of each airfield's sheets: ok, stale, missing, nodata
pub fn status(own: &Own, airfields: &[String]) -> Map<String, Value> {
    let job = own.job();
    let fps = own.fps();
    airfields.iter().map(|a| (a.clone(), json!(output::status(&job, a, &fps)))).collect()
}

/// cached sheets of one airfield (whatever their state)
pub fn cached_sheets(own: &Own, airfield: &str) -> Vec<String> {
    cached_visible(&own.job(), airfield, &own.fps())
}

pub fn cached_visible(job: &Job<'_>, airfield: &str, fps: &Map<String, Value>) -> Vec<String> {
    let mut sheets = output::cached(job, airfield, fps);
    if sheets.iter().any(|s| s.ends_with("_GND_P2"))
        && crate::customizations::read_gnd_options(job.map, airfield).is_ok_and(|o| !o.table_visible())
    {
        sheets.retain(|s| !s.ends_with("_GND_P2"));
    }
    sheets
}

// ---------------------------------------------------------------- drawing in the background
/// airfields to draw next (asked for in the info box or the sheet menu), ahead of the others
pub static PRIO: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// draw every sheet of the map that is missing or outdated, after the background extraction (the extracted
/// airfields: keys of overlay.json). Progress: event 'draw-progress' {map, n, total, what, left, done};
/// every finished airfield: event 'sheets-ready' {map, airfield}. Airfields in PRIO go first.
pub fn draw_all(app: &tauri::AppHandle, name: &str, terrain: &Path) {
    use tauri::Emitter;
    let names: Vec<String> = crate::extract_bg::overlay(name).as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
    let own = Own::new(name, terrain);
    let job = own.job();
    let mut fps = own.fps();
    let mut todo: Vec<String> = names.into_iter().filter(|a| output::status(&job, a, &fps) != "ok").collect();
    todo.sort();
    let total = todo.len();
    let emit = |n: usize, what: &str, left: Option<u64>, done: bool| {
        let _ = app.emit("draw-progress", json!({"map": name, "n": n, "total": total, "what": what, "left": left, "done": done}));
    };
    if total == 0 {
        emit(0, "", None, true);
        return;
    }
    let opt = output::shared_options();
    let t0 = std::time::Instant::now();
    let mut n = 0;
    while !todo.is_empty() {
        // next: the first asked-for airfield still to draw, else the next in order
        let pick = {
            let mut p = PRIO.lock().unwrap();
            let k = p.iter().find_map(|a| todo.iter().position(|t| t == a));
            p.retain(|a| todo.contains(a));
            k.unwrap_or(0)
        };
        let a = todo.remove(pick);
        n += 1;
        let left = (n > 1).then(|| (t0.elapsed().as_secs_f64() / (n - 1) as f64 * (total - n + 1) as f64) as u64);
        emit(n, &a, left, false);
        if output::render_airfield(&job, &a, opt, &mut fps).is_ok() {
            let _ = output::write_fps(&own.out, &fps);
        }
        let _ = app.emit("sheets-ready", json!({"map": name, "airfield": a}));
    }
    emit(total, "", None, true);
}

// ---------------------------------------------------------------- saving
/// what a save writes: (target file, source sheets); kind: png, svg, pdf_each, pdf_all; file names with the year
pub fn save_plan(sheets: &[String], path: &Path, kind: &str, year: i32, map: Option<&str>) -> Result<Vec<(PathBuf, Vec<String>)>, String> {
    for s in sheets {
        if s.contains("..") || s.contains('/') || s.contains('\\') {
            return Err(format!("invalid sheet name {s}"));
        }
    }
    let dir = if kind == "pdf_all" { path.parent().map(Path::to_path_buf).unwrap_or_default() } else { path_dir(path) };
    let ex = |s: &String| output::export_name(s, year);
    Ok(match kind {
        "png" | "svg" => sheets.iter().map(|s| (dir.join(format!("{}.{kind}", ex(s))), vec![s.clone()])).collect(),
        "pdf_each" => {
            // one PDF per airfield: the saved name without '_<GND|PAR>_P<n>'
            let mut groups: Vec<(String, Vec<String>)> = vec![];
            for s in sheets {
                let key = airfield_key(&ex(s));
                match groups.iter_mut().find(|g| g.0 == key) {
                    Some(g) => g.1.push(s.clone()),
                    None => groups.push((key, vec![s.clone()])),
                }
            }
            groups.into_iter().map(|(k, v)| (dir.join(format!("{k}.pdf")), v)).collect()
        }
        "pdf_all" => {
            let mut p = path.to_path_buf();
            // the name proposed for another file type (a sheet or airfield) becomes '<map>_<year>.pdf'
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let several = sheets.iter().map(|s| airfield_key(s)).collect::<std::collections::BTreeSet<_>>().len() > 1;
            if let Some(m) = map.filter(|_| several && sheets.iter().any(|s| {
                let e = output::export_name(s, year);
                stem == e || stem == airfield_key(&e)
            })) {
                p.set_file_name(format!("{m}_{year}.pdf"));
            }
            if p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("pdf")) {
                p.set_extension("pdf");
            }
            vec![(p, sheets.to_vec())]
        }
        k => return Err(format!("unknown file type {k}")),
    })
}

/// the folder of a path from the save dialog (the name typed there is not used for multi-file types)
fn path_dir(p: &Path) -> PathBuf {
    if p.is_dir() {
        p.to_path_buf()
    } else {
        p.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

/// the airfield part of a sheet name: 'Hamburg_EDDH_GND_P1' (cache) or 'Hamburg_EDDH_1999_P1_GND' (saved)
/// -> 'Hamburg_EDDH' / 'Hamburg_EDDH_1999'
pub fn airfield_key(sheet: &str) -> String {
    let parts: Vec<&str> = sheet.rsplitn(3, '_').collect();
    let kind = |s: &str| s == "GND" || s == "PAR";
    let page = |s: &str| s.len() > 1 && s.starts_with('P') && s[1..].chars().all(|c| c.is_ascii_digit());
    if parts.len() == 3 && ((page(parts[0]) && kind(parts[1])) || (kind(parts[0]) && page(parts[1]))) {
        parts[2].to_string()
    } else {
        sheet.to_string()
    }
}

/// set by save_cancel: the running save stops before its next page / file
pub static CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// bookmark title of a sheet, the title printed on it: 'Celle_ETHC_GND_P1' -> 'Aerodrome Chart (GND P1)'
fn sheet_title(sheet: &str) -> String {
    let parts: Vec<&str> = sheet.rsplitn(3, '_').collect();
    let (kind, page) = (parts.get(1).copied().unwrap_or(""), parts.first().copied().unwrap_or(""));
    match (kind, page) {
        ("GND", "P1") => "Aerodrome Chart (GND P1)".into(),
        ("GND", p) => format!("Hold Positions (GND {p})"),
        ("PAR", p) => format!("Aircraft Parking Positions (PAR {p})"),
        _ => sheet.into(),
    }
}

/// overview page builder: (airfield, first page in the PDF, 1-based) -> SVG and its links (rect, page 1-based)
pub type Overview<'a> = &'a dyn Fn(&[(String, usize)]) -> Result<(String, Vec<([f32; 4], usize, String)>), String>;

/// bookmarks of a PDF: one group per airfield ('Celle ETHC'), one entry per sheet
fn marks(sheets: &[String]) -> Vec<dcs_charts::pdf::Mark> {
    let mut out: Vec<dcs_charts::pdf::Mark> = vec![];
    for (k, s) in sheets.iter().enumerate() {
        let title = airfield_key(s).replace('_', " ");
        match out.iter_mut().find(|m| m.0 == title) {
            Some(m) => m.1.push((sheet_title(s), k)),
            None => out.push((title, vec![(sheet_title(s), k)])),
        }
    }
    out
}

/// write the planned files: the cached sheets with the variation of the year set in. progress(done, total, file)
/// is called per page; returns the files written (a cancelled save keeps the files finished before)
pub fn save_write(
    name: &str,
    terrain: &Path,
    plan: &[(PathBuf, Vec<String>)],
    kind: &str,
    year: i32,
    overview: Option<Overview>,
    progress: &mut dyn FnMut(usize, usize, &str),
) -> Result<(Vec<String>, bool), String> {
    use std::sync::atomic::Ordering;
    CANCEL.store(false, Ordering::SeqCst);
    let total: usize = plan.iter().map(|p| p.1.len()).sum();
    let mut done = 0;
    let mut saved = vec![];
    let read = |s: &String| sheet_svg(name, terrain, s, year).ok_or(format!("{s}: not in the cache"));
    for (dst, sheets) in plan {
        let file = dst.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
        if CANCEL.load(Ordering::SeqCst) {
            return Ok((saved, true));
        }
        let bytes = match kind {
            "svg" | "png" => {
                progress(done, total, &file);
                let svg = read(&sheets[0])?;
                done += 1;
                if kind == "svg" { svg.into_bytes() } else { output::png(&svg, output::shared_options())? }
            }
            _ => {
                let mut svgs = sheets.iter().map(read).collect::<Result<Vec<_>, _>>()?;
                let mut mk = marks(sheets);
                let mut links: Vec<dcs_charts::pdf::PageLink> = vec![];
                // several airfields in one PDF: an overview page with them comes first
                if let (Some(ov), true) = (overview, kind == "pdf_all" && mk.len() > 1) {
                    let fps = output::read_fps(&home::cache_dir(name));
                    let mut items: Vec<(String, usize)> = vec![];
                    for (k, s) in sheets.iter().enumerate() {
                        let af = fps
                            .iter()
                            .find(|(_, r)| r.get("sheets").and_then(|v| v.as_array()).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(s.as_str()))))
                            .map(|(a, _)| a.clone());
                        if let Some(af) = af {
                            if !items.iter().any(|i| i.0 == af) {
                                items.push((af, k + 2));
                            }
                        }
                    }
                    progress(done, total + 1, &file);
                    let (svg, ls) = ov(&items)?;
                    svgs.insert(0, svg);
                    links = ls.into_iter().map(|(r, p, t)| (0, r, p.saturating_sub(1), t)).collect();
                    for m in mk.iter_mut() {
                        for e in m.1.iter_mut() {
                            e.1 += 1;
                        }
                    }
                    mk.insert(0, ("Overview".into(), vec![("Overview".into(), 0)]));
                }
                let base = done;
                let r = dcs_charts::pdf::pdf_doc(&svgs, &mk, &links, &mut |k| {
                    progress(base + k, total, &file);
                    !CANCEL.load(Ordering::SeqCst)
                })?;
                done += sheets.len();
                match r {
                    Some(b) => b,
                    None => return Ok((saved, true)),
                }
            }
        };
        std::fs::write(dst, bytes).map_err(|e| format!("{}: {e}", dst.display()))?;
        saved.push(dst.to_string_lossy().to_string());
    }
    progress(total, total, "");
    Ok((saved, false))
}

#[derive(Serialize)]
pub struct Picked {
    pub path: String,
    /// png, svg, pdf_each, pdf_all
    pub kind: String,
}

pub const KINDS: [(&str, &str, &str); 4] = [
    ("png", "PNG (*.png)", "*.png"),
    ("svg", "SVG (*.svg)", "*.svg"),
    ("pdf_each", "PDF (*.pdf) (per airfield)", "*.pdf"),
    ("pdf_all", "PDF (*.pdf) (all in one)", "*.pdf"),
];

/// file types of a single airfield (info box): one PDF type
pub const KINDS_SINGLE: [(&str, &str, &str); 3] = [("png", "PNG (*.png)", "*.png"), ("svg", "SVG (*.svg)", "*.svg"), ("pdf_each", "PDF (*.pdf)", "*.pdf")];

/// the Windows save dialog (IFileSaveDialog) with the four file types (single: three); None when cancelled.
/// Runs on a thread of its own (COM, single-threaded apartment), modal to the viewer window.
#[cfg(windows)]
pub fn save_dialog(
    hwnd: isize,
    start: Option<&str>,
    file: &str,
    kind: &str,
    single: bool,
    labels: &std::collections::HashMap<String, String>,
) -> Result<Option<Picked>, String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{FileSaveDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, FOS_OVERWRITEPROMPT, SIGDN_FILESYSPATH};
    let kinds: &[(&str, &str, &str)] = if single { &KINDS_SINGLE } else { &KINDS };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = (|| -> windows::core::Result<Option<Picked>> {
            let dlg: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
            let names: Vec<HSTRING> = kinds.iter().map(|k| HSTRING::from(labels.get(k.0).map(String::as_str).unwrap_or(k.1))).collect();
            let specs: Vec<HSTRING> = kinds.iter().map(|k| HSTRING::from(k.2)).collect();
            let fs: Vec<COMDLG_FILTERSPEC> =
                names.iter().zip(&specs).map(|(n, s)| COMDLG_FILTERSPEC { pszName: PCWSTR(n.as_ptr()), pszSpec: PCWSTR(s.as_ptr()) }).collect();
            dlg.SetFileTypes(&fs)?;
            let idx = kinds.iter().position(|k| k.0 == kind).unwrap_or(0) as u32 + 1;
            dlg.SetFileTypeIndex(idx)?;
            dlg.SetDefaultExtension(&HSTRING::from(if kind.starts_with("pdf") { "pdf" } else { kind }))?;
            dlg.SetTitle(&HSTRING::from(labels.get("title").map(String::as_str).unwrap_or("Save as")))?;
            dlg.SetFileName(&HSTRING::from(file))?;
            // the viewer shows what will be overwritten afterwards; no second question from Windows
            dlg.SetOptions(dlg.GetOptions()? & !FOS_OVERWRITEPROMPT)?;
            if let Some(s) = start.filter(|s| Path::new(s).is_dir()) {
                if let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(s), None) {
                    dlg.SetFolder(&item)?;
                }
            }
            if dlg.Show(Some(HWND(hwnd as *mut _))).is_err() {
                return Ok(None); // cancelled
            }
            let item = dlg.GetResult()?;
            let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            let i = dlg.GetFileTypeIndex()?.max(1) as usize - 1;
            Ok(Some(Picked { path, kind: kinds.get(i).map(|k| k.0).unwrap_or("png").to_string() }))
        })();
        CoUninitialize();
        r.map_err(|e| e.to_string())
    }
}
