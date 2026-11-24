//! Output: all sheets of airfields as SVG and PNG (2x, resvg), with an incremental cache like build_charts.py
//! (port of render/common/output.py and the render loop of build_charts.py, viewer subset).
//! <out>/svg/<sheet>.svg, <out>/png/<sheet>.png, <out>/reports/fingerprints.json {airfield: {fp, sheets}}.

use crate::chart::Chart;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// the chart fonts (Segoe UI, Segoe UI Symbol, Arial); empty when Segoe UI is missing (then system fonts)
pub fn fonts() -> Vec<PathBuf> {
    let d = PathBuf::from(std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into())).join("Fonts");
    if !d.join("segoeui.ttf").exists() {
        return vec![];
    }
    ["segoeui.ttf", "segoeuib.ttf", "seguisym.ttf", "arial.ttf", "arialbd.ttf"].iter().map(|n| d.join(n)).filter(|p| p.exists()).collect()
}

pub fn options() -> resvg::usvg::Options<'static> {
    let mut opt = resvg::usvg::Options::default();
    let f = fonts();
    if f.is_empty() {
        opt.fontdb_mut().load_system_fonts();
    }
    for p in &f {
        let _ = opt.fontdb_mut().load_font_file(p);
    }
    opt
}

/// the resvg options with the chart fonts, built once (loading the fonts costs time)
pub fn shared_options() -> &'static resvg::usvg::Options<'static> {
    static O: std::sync::OnceLock<resvg::usvg::Options<'static>> = std::sync::OnceLock::new();
    O.get_or_init(options)
}

/// small PNG preview of a sheet SVG, `width` pixels wide (thumbnails of the map viewer)
pub fn thumb(svg: &str, opt: &resvg::usvg::Options, width: u32) -> Result<Vec<u8>, String> {
    let tree = resvg::usvg::Tree::from_str(svg, opt).map_err(|e| e.to_string())?;
    let sz = tree.size();
    let k = width as f32 / sz.width();
    let mut pix = resvg::tiny_skia::Pixmap::new(width, (sz.height() * k).round() as u32).ok_or("pixmap")?;
    pix.fill(resvg::tiny_skia::Color::WHITE);
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pix.as_mut());
    pix.encode_png().map_err(|e| e.to_string())
}

/// width of the viewer's thumbnails (shown at about 100 px, sharp on 2x displays)
pub const THUMB_W: u32 = 240;

/// thumbnail of a sheet in <cache>/thumb/
pub fn thumb_path(cache: &Path, sheet: &str) -> PathBuf {
    cache.join("thumb").join(format!("{sheet}.png"))
}

/// saved file name of a viewer sheet: year and page before the kind, so that a folder lists the sheets of an
/// airfield in page order ('Celle_ETHC_GND_P1' -> 'Celle_ETHC_1999_P1_GND')
pub fn export_name(sheet: &str, year: i32) -> String {
    match sheet.rfind("_GND_P").or_else(|| sheet.rfind("_PAR_P")) {
        Some(i) => format!("{}_{year}_{}_{}", &sheet[..i], &sheet[i + 5..], &sheet[i + 1..i + 4]),
        None => format!("{sheet}_{year}"),
    }
}

/// set the variation into a viewer sheet: magnetic course numbers and the north arrow (v: east positive,
/// None: no variation known, grid courses and 'DCS grid, VAR 0°' as the generator draws them)
pub fn apply_var(svg: &str, v: Option<f64>, year: i32) -> String {
    use crate::chart::{north_arrow_svg, CRS_TOKEN, NA_TOKEN};
    let mut out = String::with_capacity(svg.len() + 2000);
    let mut rest = svg;
    loop {
        let i = rest.find(CRS_TOKEN);
        let j = rest.find(NA_TOKEN);
        let (k, crs) = match (i, j) {
            (Some(a), Some(b)) => if a < b { (a, true) } else { (b, false) },
            (Some(a), None) => (a, true),
            (None, Some(b)) => (b, false),
            (None, None) => break,
        };
        out.push_str(&rest[..k]);
        rest = &rest[k..];
        if crs {
            let end = rest.find("}}").unwrap_or(rest.len());
            let hd: f64 = rest[CRS_TOKEN.len()..end].parse().unwrap_or(0.0);
            let m = match v { Some(v) => crate::py::pmod(hd - v, 360.0), None => hd };
            let mut c = crate::py::round0(m).rem_euclid(360);
            if c == 0 {
                c = 360;
            }
            out.push_str(&format!("{c:03}°"));
            rest = &rest[(end + 2).min(rest.len())..];
        } else {
            let end = rest.find("-->").unwrap_or(rest.len());
            let xy: Vec<i64> = rest[NA_TOKEN.len()..end].split(':').filter_map(|t| t.parse().ok()).collect();
            if xy.len() == 2 {
                out.push_str(&north_arrow_svg(xy[0], xy[1], v, year as i64));
            }
            rest = &rest[(end + 3).min(rest.len())..];
        }
    }
    out.push_str(rest);
    out
}

/// write <out>/svg/<name>.svg and <out>/png/<name>.png (2x) when the SVG changed; new / changed / unchanged
pub fn render(svg: &str, name: &str, out: &Path, opt: &resvg::usvg::Options) -> Result<&'static str, String> {
    let (sd, pd) = (out.join("svg"), out.join("png"));
    std::fs::create_dir_all(&sd).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&pd).map_err(|e| e.to_string())?;
    let (sf, png) = (sd.join(format!("{name}.svg")), pd.join(format!("{name}.png")));
    let old = std::fs::read_to_string(&sf).ok();
    if old.as_deref() == Some(svg) && png.exists() {
        return Ok("unchanged");
    }
    std::fs::write(&sf, svg).map_err(|e| e.to_string())?;
    let tree = resvg::usvg::Tree::from_str(svg, opt).map_err(|e| e.to_string())?;
    let sz = tree.size();
    let mut pix = resvg::tiny_skia::Pixmap::new((sz.width() * 2.0).round() as u32, (sz.height() * 2.0).round() as u32).ok_or("pixmap")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(2.0, 2.0), &mut pix.as_mut());
    pix.save_png(&png).map_err(|e| e.to_string())?;
    Ok(if old.is_none() { "new" } else { "changed" })
}

/// PNG (2x) of a sheet SVG
pub fn png(svg: &str, opt: &resvg::usvg::Options) -> Result<Vec<u8>, String> {
    let tree = resvg::usvg::Tree::from_str(svg, opt).map_err(|e| e.to_string())?;
    let sz = tree.size();
    let mut pix = resvg::tiny_skia::Pixmap::new((sz.width() * 2.0).round() as u32, (sz.height() * 2.0).round() as u32).ok_or("pixmap")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(2.0, 2.0), &mut pix.as_mut());
    pix.encode_png().map_err(|e| e.to_string())
}

/// a sheet of the map viewer cache: <cache>/svg/<name>.svgz (gzip, about a tenth of the SVG); an older plain
/// <name>.svg is read too
pub fn read_sheet_svg(cache: &Path, name: &str) -> Option<String> {
    use std::io::Read;
    let d = cache.join("svg");
    if let Ok(b) = std::fs::read(d.join(format!("{name}.svgz"))) {
        let mut s = String::new();
        flate2::read::GzDecoder::new(&b[..]).read_to_string(&mut s).ok()?;
        return Some(s);
    }
    std::fs::read_to_string(d.join(format!("{name}.svg"))).ok()
}

pub fn read_gnd_without_table(cache: &Path, name: &str) -> Option<String> {
    read_sheet_svg(&cache.join("gnd-no-table"), name)
}

pub fn read_par_without_table(cache: &Path, name: &str) -> Option<String> {
    read_sheet_svg(&cache.join("par-expanded"), name)
}

/// write <out>/svg/<name>.svgz only (map viewer cache: PNG and PDF are made when saving); new / changed / unchanged
pub fn write_svg(svg: &str, name: &str, out: &Path) -> Result<&'static str, String> {
    use std::io::Write;
    let sd = out.join("svg");
    std::fs::create_dir_all(&sd).map_err(|e| e.to_string())?;
    let old = read_sheet_svg(out, name);
    let _ = std::fs::remove_file(sd.join(format!("{name}.svg"))); // plain SVG of an older version
    let sf = sd.join(format!("{name}.svgz"));
    if old.as_deref() == Some(svg) && sf.exists() {
        return Ok("unchanged");
    }
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::new(6));
    z.write_all(svg.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::write(&sf, z.finish().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(if old.is_none() { "new" } else { "changed" })
}

/// FNV-1a 64 (stable across runs and builds)
fn fnv(h: &mut u64, b: &[u8]) {
    for &x in b {
        *h ^= x as u64;
        *h = h.wrapping_mul(0x100_0000_01b3);
    }
}

/// generator code, part of every fingerprint
const CODE: [&str; 9] = [
    include_str!("svg.rs"),
    include_str!("placer.rs"),
    include_str!("pilpoly.rs"),
    include_str!("chart.rs"),
    include_str!("park.rs"),
    include_str!("select.rs"),
    include_str!("py.rs"),
    include_str!("output.rs"),
    env!("CARGO_PKG_VERSION"),
];

pub struct Job<'a> {
    pub map: &'a str,
    pub preset: &'a Value,
    /// airfields charted in the repository (chart numbers)
    pub charted: &'a [String],
    pub datadir: &'a Path,
    pub out: &'a Path,
    pub numbered: bool,
    pub year: Option<f64>,
    pub models: Option<&'a [dcs_core::magvar::Model]>,
    pub force: bool,
    /// map viewer: names '<name>[_<code>]_<GND|PAR>_P<n>', SVG only, variation as placeholders (set in when a
    /// sheet is shown or saved: apply_var); false: the generator's names and sheets (checks against Python)
    pub viewer: bool,
}

/// file name stem of a sheet in the map viewer cache: '<name>[_<code>]_<kind>_P<n>' (no code: left out);
/// saved files get the year: export_name
pub fn viewer_name(c: &Chart, kind: &str) -> String {
    let code = if !c.nm.icao.is_empty() { c.nm.icao.clone() } else { c.nm.highway.clone() };
    let mut n = c.nm.fname.clone();
    if !code.is_empty() {
        n += &format!("_{code}");
    }
    let n = format!("{n}_{kind}_P{}", c.sheet.unwrap_or(1));
    n.chars().map(|ch| if r#"\/:*?"<>|"#.contains(ch) { '-' } else { ch }).collect()
}

/// fingerprint of an airfield's sheets: data, preset, options, generator code, fonts
/// hash of the generator code and the chart fonts (the same for the whole run)
fn base_hash() -> u64 {
    static B: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *B.get_or_init(|| {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for c in CODE {
            fnv(&mut h, c.as_bytes());
        }
        for f in fonts() {
            fnv(&mut h, format!("{}:{}", f.display(), std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0)).as_bytes());
        }
        h
    })
}

/// hash of a data file, remembered by path, size and modification time (a map has some 100 MB of data:
/// reading all of it for every state check would be slow)
fn file_hash(p: &Path) -> Result<u64, String> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static M: OnceLock<Mutex<HashMap<PathBuf, (u64, std::time::SystemTime, u64)>>> = OnceLock::new();
    let meta = std::fs::metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let (len, t) = (meta.len(), meta.modified().unwrap_or(std::time::UNIX_EPOCH));
    let m = M.get_or_init(Default::default);
    if let Some(&(l, tt, h)) = m.lock().unwrap().get(p) {
        if l == len && tt == t {
            return Ok(h);
        }
    }
    let raw = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    fnv(&mut h, &raw);
    m.lock().unwrap().insert(p.to_path_buf(), (len, t, h));
    Ok(h)
}

/// data file of an airfield
fn data_file(job: &Job, af: &str) -> PathBuf {
    job.datadir.join(format!("{}.json", af.replace(' ', "_")))
}

/// fingerprint of an airfield's sheets: data, preset, options, generator code, fonts
pub fn fingerprint(job: &Job, af: &str) -> Result<String, String> {
    let mut h = base_hash();
    fnv(&mut h, serde_json::to_string(job.preset).unwrap_or_default().as_bytes());
    // the viewer draws without variation: its sheets do not depend on the year
    let year = if job.viewer { None } else { job.year };
    fnv(&mut h, format!("{}|{:?}|{:?}|{}|{}", job.numbered, year, job.charted, job.models.is_some(), job.viewer).as_bytes());
    fnv(&mut h, &file_hash(&data_file(job, af))?.to_le_bytes());
    Ok(format!("rust-{h:016x}"))
}

/// cached sheets of an airfield (their files exist: SVG in the viewer cache, PNG for the generator names),
/// whatever their state
pub fn cached(job: &Job, af: &str, fps: &serde_json::Map<String, Value>) -> Vec<String> {
    let sheets: Vec<String> = fps.get(af).and_then(|r| r.get("sheets")).and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or_default();
    let (sub, ext) = if job.viewer { ("svg", "svgz") } else { ("png", "png") };
    if !sheets.is_empty() && sheets.iter().all(|s| job.out.join(sub).join(format!("{s}.{ext}")).exists()) {
        sheets
    } else {
        vec![]
    }
}

/// state of an airfield's sheets in the cache: 'ok' (current), 'stale' (inputs changed), 'missing', 'nodata'
pub fn status(job: &Job, af: &str, fps: &serde_json::Map<String, Value>) -> &'static str {
    let Ok(fp) = fingerprint(job, af) else { return "nodata" };
    if cached(job, af, fps).is_empty() {
        "missing"
    } else if fps.get(af).and_then(|r| r.get("fp")).and_then(|v| v.as_str()) == Some(&fp) {
        "ok"
    } else {
        "stale"
    }
}

/// all sheets of one airfield; returns the sheet names. Unchanged airfields (fingerprint) are skipped.
pub fn render_airfield(job: &Job, af: &str, opt: &resvg::usvg::Options, fps: &mut serde_json::Map<String, Value>) -> Result<Vec<String>, String> {
    let fp = fingerprint(job, af)?;
    let old = cached(job, af, fps);
    if !job.force && !old.is_empty() && fps.get(af).and_then(|r| r.get("fp")).and_then(|v| v.as_str()) == Some(&fp) {
        return Ok(old);
    }
    let raw = std::fs::read(data_file(job, af)).map_err(|e| e.to_string())?;
    let d: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
    let ch = Some(job.charted);
    let mut probe = Chart::new(af, d.clone(), job.preset, ch, job.numbered, None);
    probe.holds_layout();
    let hs = probe.holds_sheet;
    let par = crate::park::sheets(af, &d, job.preset, ch, job.numbered, if hs { 3 } else { 2 });
    let total = 1 + hs as u32 + par.len() as u32;
    let mut sheets = vec![Chart::new(af, d.clone(), job.preset, ch, job.numbered, if !par.is_empty() || hs { Some(1) } else { None })];
    if hs {
        sheets.push(Chart::new(af, d.clone(), job.preset, ch, job.numbered, Some(2)));
    }
    let ngnd = sheets.len();
    sheets.extend(par);
    let mut names = vec![];
    for (k, c) in sheets.iter_mut().enumerate() {
        c.total = Some(total);
        c.deferred = job.viewer;
        if let (Some(y), false) = (job.year, job.viewer) {
            c.set_magvar(y, job.models);
        }
        let svg = if k == 0 { c.gnd_page() } else if k < ngnd { c.holds_page() } else { c.par_page() };
        let name = if job.viewer { viewer_name(c, if k < ngnd { "GND" } else { "PAR" }) } else { c.filename.clone() };
        if job.viewer {
            // viewer cache: the SVG (variation as placeholders) and its thumbnail
            let tf = thumb_path(job.out, &name);
            if write_svg(&svg, &name, job.out)? != "unchanged" || !tf.exists() {
                std::fs::create_dir_all(tf.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(&tf, thumb(&apply_var(&svg, None, 0), shared_options(), THUMB_W)?).map_err(|e| e.to_string())?;
            }
            if k == 0 {
                if let Some(svg) = c.gnd_page_without_table() {
                    write_svg(&svg, &name, &job.out.join("gnd-no-table"))?;
                } else {
                    remove_variant(job.out, "gnd-no-table", &name)?;
                }
            } else if k >= ngnd {
                if let Some(svg) = c.par_page_without_table() {
                    write_svg(&svg, &name, &job.out.join("par-expanded"))?;
                } else {
                    remove_variant(job.out, "par-expanded", &name)?;
                }
            }
        } else {
            render(&svg, &name, job.out, opt)?;
        }
        names.push(name);
    }
    // remove sheets of earlier runs that this run no longer writes: the ones recorded for this airfield, and
    // (generator names) every file of its code and name
    let prev: Vec<String> = fps.get(af).and_then(|r| r.get("sheets")).and_then(|s| serde_json::from_value(s.clone()).ok()).unwrap_or_default();
    let stem = format!("_{}_{}", sheets[0].nm.code, sheets[0].nm.fname);
    for (sub, ext) in [("png", ".png"), ("svg", ".svg"), ("svg", ".svgz"), ("thumb", ".png")] {
        if let Ok(rd) = std::fs::read_dir(job.out.join(sub)) {
            for e in rd.flatten() {
                let f = e.file_name().to_string_lossy().to_string();
                let Some(b) = f.strip_suffix(ext) else { continue };
                let base = match b.rfind("_P") {
                    Some(i) if b[i + 2..].chars().all(|c| c.is_ascii_digit()) && i + 2 < b.len() => &b[..i],
                    _ => b,
                };
                let ours = prev.iter().any(|p| p == b) || (!job.viewer && base.ends_with(&stem));
                if ours && !names.iter().any(|n| n == b) {
                    let _ = std::fs::remove_file(e.path());
                    if job.viewer && sub == "svg" && ext == ".svgz" {
                        remove_variant(job.out, "gnd-no-table", b)?;
                        remove_variant(job.out, "par-expanded", b)?;
                    }
                }
            }
        }
    }
    // reference point: the viewer computes the variation of the airfield from it when showing / saving
    fps.insert(af.to_string(), json!({"fp": fp, "sheets": names, "map": job.map, "ref": [sheets[0].nm.lat0, sheets[0].nm.lon0]}));
    Ok(names)
}

fn remove_variant(cache: &Path, variant: &str, name: &str) -> Result<(), String> {
    match std::fs::remove_file(cache.join(variant).join("svg").join(format!("{name}.svgz"))) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// fingerprints of a cache folder
pub fn read_fps(out: &Path) -> serde_json::Map<String, Value> {
    std::fs::read(out.join("reports").join("fingerprints.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

pub fn write_fps(out: &Path, fps: &serde_json::Map<String, Value>) -> Result<(), String> {
    std::fs::create_dir_all(out.join("reports")).map_err(|e| e.to_string())?;
    std::fs::write(out.join("reports").join("fingerprints.json"), serde_json::to_string_pretty(&Value::Object(fps.clone())).unwrap()).map_err(|e| e.to_string())
}
