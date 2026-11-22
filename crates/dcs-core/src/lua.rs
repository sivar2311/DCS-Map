//! Lua tables of a terrain, read as text: `beacons.lua` (navaids), `radio.lua` (ATC frequencies),
//! `map/towns.lua` (place names). Ports of `read_beacons`, `read_radio` (extract/dcs_extract.py) and
//! `read_towns` (extract/map_sup5.py); the same regular expressions, so the results match.

use regex::Regex;
use serde::Serialize;
use std::path::Path;
use std::sync::OnceLock;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

fn read_text(p: &Path) -> String {
    std::fs::read(p).map(|b| String::from_utf8_lossy(&b).to_string()).unwrap_or_default()
}

#[derive(Clone, Debug, Serialize)]
pub struct Beacon {
    /// display_name of the beacon (usually the airfield)
    pub airfield: String,
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub callsign: Option<String>,
    pub freq_hz: Option<f64>,
    pub channel: Option<i64>,
    pub direction: Option<f64>,
    pub x: f64,
    pub alt: f64,
    pub z: f64,
    pub lat: f64,
    pub lon: f64,
}

pub fn beacons(terrain: &Path) -> Vec<Beacon> {
    static BLOCK: OnceLock<Regex> = OnceLock::new();
    static POS: OnceLock<Regex> = OnceLock::new();
    static GEO: OnceLock<Regex> = OnceLock::new();
    static ID: OnceLock<Regex> = OnceLock::new();
    static TYPE: OnceLock<Regex> = OnceLock::new();
    static CS: OnceLock<Regex> = OnceLock::new();
    static FREQ: OnceLock<Regex> = OnceLock::new();
    static CH: OnceLock<Regex> = OnceLock::new();
    static DIR: OnceLock<Regex> = OnceLock::new();
    let txt = read_text(&terrain.join("beacons.lua"));
    let block = re(&BLOCK, r"(?s)\{\s*display_name\s*=\s*_\('([^']*)'\);(.*?)\n\t\};");
    let pos = re(&POS, r"position\s*=\s*\{\s*([-\d.]+),\s*([-\d.]+),\s*([-\d.]+)");
    let geo = re(&GEO, r"latitude\s*=\s*([-\d.]+),\s*longitude\s*=\s*([-\d.]+)");
    let s = |r: &Regex, body: &str| r.captures(body).map(|c| c[1].to_string());
    let f = |r: &Regex, body: &str| r.captures(body).and_then(|c| c[1].parse::<f64>().ok());
    let mut out = Vec::new();
    for c in block.captures_iter(&txt) {
        let (name, body) = (&c[1], &c[2]);
        let (Some(p), Some(g)) = (pos.captures(body), geo.captures(body)) else { continue };
        let (Ok(x), Ok(alt), Ok(z), Ok(lat), Ok(lon)) = (p[1].parse(), p[2].parse(), p[3].parse(), g[1].parse(), g[2].parse()) else {
            continue;
        };
        out.push(Beacon {
            airfield: name.to_string(),
            id: s(re(&ID, r"beaconId\s*=\s*'([^']*)'"), body),
            kind: s(re(&TYPE, r"type\s*=\s*BEACON_TYPE_(\w+)"), body),
            callsign: s(re(&CS, r"callsign\s*=\s*'([^']*)'"), body),
            freq_hz: f(re(&FREQ, r"frequency\s*=\s*([-\d.]+)"), body),
            channel: re(&CH, r"channel\s*=\s*(\d+)").captures(body).and_then(|c| c[1].parse().ok()),
            direction: f(re(&DIR, r"direction\s*=\s*([-\d.]+)"), body),
            x,
            alt,
            z,
            lat,
            lon,
        });
    }
    out
}

/// ATC frequencies (MHz per band) of an airfield: the '-- <name>' comment block, otherwise (PersianGulf) the
/// longest common callsign matching one of `keys` (code or name)
pub fn radio(terrain: &Path, airfield: &str, keys: &[&str]) -> Vec<(String, f64)> {
    static CALL: OnceLock<Regex> = OnceLock::new();
    static BAND: OnceLock<Regex> = OnceLock::new();
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    let txt = read_text(&terrain.join("radio.lua"));
    let own = Regex::new(&format!(r"(?s)--\s*{}\s*\n(.*?)\n\t\}};", regex::escape(airfield))).unwrap();
    let mut body: Option<String> = own.captures(&txt).map(|c| c[1].to_string());
    if body.is_none() && !keys.is_empty() {
        let norm = |t: &str| t.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect::<String>();
        let ks: Vec<String> = keys.iter().filter(|k| !k.is_empty()).map(|k| norm(k)).collect();
        let call = re(&CALL, r#"callsign\s*=\s*\{\{\["common"\]\s*=\s*\{_\("([^"]+)"\)"#);
        let mut best = 0usize;
        for blk in re(&SPLIT, r"\n\t\{").split(&txt).skip(1) {
            let cs = call.captures(blk).map(|c| norm(&c[1])).unwrap_or_default();
            if cs.chars().count() >= 4
                && cs.chars().count() > best
                && ks.iter().any(|k| cs == *k || k.contains(&cs) || (k.chars().count() >= 5 && cs.starts_with(k.as_str())))
            {
                best = cs.chars().count();
                body = Some(blk.to_string());
            }
        }
    }
    let Some(body) = body else { return vec![] };
    re(&BAND, r"\[(\w+)\]\s*=\s*\{MODULATIONTYPE_\w+,\s*([\d.]+)\}")
        .captures_iter(&body)
        .filter_map(|c| Some((c[1].to_string(), c[2].parse::<f64>().ok()? / 1e6)))
        .collect()
}

#[derive(Clone, Debug, Serialize)]
pub struct Town {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

/// place names of map/towns.lua (display name if given)
pub fn towns(terrain: &Path) -> Vec<Town> {
    static TOWN: OnceLock<Regex> = OnceLock::new();
    let txt = ["map", "Map"].iter().map(|d| read_text(&terrain.join(d).join("towns.lua"))).find(|t| !t.is_empty()).unwrap_or_default();
    re(
        &TOWN,
        r#"\[\s*"([^"]+)"\s*\]\s*=\s*\{\s*latitude\s*=\s*([-\d.]+)\s*,\s*longitude\s*=\s*([-\d.]+)(?:\s*,\s*display_name\s*=\s*_\(\s*"([^"]*)"\s*\))?"#,
    )
    .captures_iter(&txt)
    .filter_map(|c| {
        let n = c.get(4).map(|d| d.as_str()).filter(|d| !d.is_empty()).unwrap_or(&c[1]);
        Some(Town { name: n.to_string(), lat: c[2].parse().ok()?, lon: c[3].parse().ok()? })
    })
    .collect()
}
