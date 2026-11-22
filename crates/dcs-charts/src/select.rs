//! Selection and naming: port of review_entry() (build_charts.py) and the naming part of BaseChart.__init__
//! (render/common/base.py): which airfields get charts, code, title, file name stem, chart number, and the
//! reference point, elevation and grid convergence every sheet of an airfield shares.

use crate::py::pmod;
use dcs_core::pysum;
use serde::Serialize;
use serde_json::{json, Value};

/// review entry of one airfield (data: the airfield JSON, Null without data)
pub fn review_entry(d: &Value, min_length: f64, min_length_heli: f64, publish: bool) -> Value {
    let has = d.as_object().is_some_and(|o| !o.is_empty());
    let empty = vec![];
    let rw = d.get("runway_geometry").and_then(|v| v.as_array()).unwrap_or(&empty);
    let hard: Vec<&Value> = rw.iter().filter(|x| !x.get("grass").and_then(|g| g.as_bool()).unwrap_or(false)).collect();
    // max of the lengths; Python keeps the type of the largest one (int or float)
    let mut l = json!(0);
    for x in &hard {
        let v = x.get("length").cloned().unwrap_or(json!(0));
        if v.as_f64().unwrap_or(0.0) > l.as_f64().unwrap_or(0.0) {
            l = v;
        }
    }
    let lf = l.as_f64().unwrap_or(0.0);
    let stands: Vec<&str> = d
        .get("nodes")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty)
        .iter()
        .filter_map(|n| n.get("type").and_then(|t| t.as_str()))
        .filter(|t| t.contains("stand"))
        .collect();
    let heli_only = !stands.is_empty() && stands.iter().all(|t| t.contains("_heli"));
    let kind = if rw.is_empty() {
        "heliport"
    } else if hard.is_empty() {
        "grass"
    } else {
        "runway"
    };
    let short = kind == "runway" && lf < if heli_only { min_length_heli } else { min_length };
    let heli_short = short && heli_only && lf >= min_length;
    let ok = has && !short && (!publish || kind == "runway");
    let reason = if !has {
        "no data"
    } else if publish && kind != "runway" {
        kind
    } else if heli_short {
        "heli only"
    } else if short {
        "too short"
    } else {
        ""
    };
    json!({"data": has, "kind": kind, "grass": kind == "grass", "length": l, "heli_only": heli_only,
           "source": hard.iter().map(|x| x.get("length_source").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>(),
           "chart": ok, "reason": reason})
}

/// chart titles and file names without umlauts (DCS style), render/common/svg.ascii_only
pub fn ascii_only(t: &str) -> String {
    let mut s = t.to_string();
    for (a, b) in [("Ä", "A"), ("Ö", "O"), ("Ü", "U"), ("ä", "a"), ("ö", "o"), ("ü", "u"), ("ß", "ss")] {
        s = s.replace(a, b);
    }
    s
}

/// codes of the maps without a preset (render/common/base.py KNOWN)
fn known(airfield: &str) -> Option<(&'static str, &'static str)> {
    match airfield {
        "Senaki" => Some(("UGKS", "SENAKI - KOLKHI")),
        "KUTAISI" => Some(("UGKO", "KUTAISI - KOPITNARI")),
        _ => None,
    }
}

/// natural sort key: A1 < A9 < A10 < EDAD
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
enum NatPart {
    Text(String),
    Num(u64),
}

fn nat(c: &str) -> Vec<NatPart> {
    // Python: re.split(r'(\d+)', c) -> text, number, text, ... (texts possibly empty), ints compared as ints
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut digits = false;
    for ch in c.chars() {
        let d = ch.is_ascii_digit();
        if d != digits {
            out.push(if digits { NatPart::Num(cur.parse().unwrap_or(0)) } else { NatPart::Text(std::mem::take(&mut cur)) });
            cur.clear();
            digits = d;
        }
        cur.push(ch);
    }
    out.push(if digits { NatPart::Num(cur.parse().unwrap_or(0)) } else { NatPart::Text(cur) });
    if digits {
        out.push(NatPart::Text(String::new()));
    }
    out
}

#[derive(Serialize, Debug, Clone)]
pub struct Naming {
    pub icao: String,
    pub highway: String,
    pub code: String,
    pub second: String,
    /// title 'DCS NAME[ - SECOND NAME] (<code>)'
    pub name: String,
    /// '<DCS name>[ - <second name>]' for file names
    pub fname: String,
    /// chart number of the repository set ('00' when not charted)
    pub number: String,
    pub lat0: f64,
    pub lon0: f64,
    pub elev_m: Option<f64>,
    pub gamma: f64,
}

impl Naming {
    /// file name stem of a sheet: [NN_]<KIND>_<code>_<fname>[_Pn]
    pub fn filename(&self, kind: &str, page: Option<u32>, numbered: bool) -> String {
        let pre = if numbered { format!("{}_", self.number) } else { String::new() };
        format!("{pre}{kind}_{}_{}{}", self.code, self.fname, page.map(|p| format!("_P{p}")).unwrap_or_default())
    }
}

fn s<'a>(v: &'a Value, k: &str, key: &str) -> &'a str {
    v.get(k).and_then(|x| x.get(key)).and_then(|x| x.as_str()).unwrap_or("")
}

/// naming of one airfield (display name), its data and the map preset; charted: display names with a chart
/// in the repository set (for the number)
pub fn naming(airfield: &str, d: &Value, preset: &Value, charted: Option<&[String]>) -> Naming {
    let (mut icao, kname) = known(airfield).map(|(c, n)| (c.to_string(), n.to_string())).unwrap_or((String::new(), airfield.to_uppercase()));
    if icao.is_empty() {
        icao = s(preset, "icao", airfield).to_string();
    }
    let highway = s(preset, "highway", airfield).to_string();
    let code = if !icao.is_empty() {
        icao.clone()
    } else if !highway.is_empty() {
        highway.clone()
    } else {
        "XXXX".into()
    };
    let second = s(preset, "second_names", airfield).to_string();
    let name = if known(airfield).is_some() {
        kname
    } else {
        airfield.to_uppercase() + &if second.is_empty() { String::new() } else { format!(" - {}", second.to_uppercase()) }
    };
    let name = format!("{} ({})", ascii_only(&name), code);
    // chart number: charted airfields of the preset sorted by code (natural), then name
    let mut allc: Vec<(String, String)> = Vec::new();
    for k in ["icao", "highway"] {
        if let Some(o) = preset.get(k).and_then(|v| v.as_object()) {
            for (n, c) in o {
                let c = c.as_str().unwrap_or("").to_string();
                match allc.iter_mut().find(|e| e.0 == *n) {
                    Some(e) => e.1 = c,
                    None => allc.push((n.clone(), c)),
                }
            }
        }
    }
    let mut order: Vec<&(String, String)> = allc.iter().filter(|(n, _)| charted.map_or(true, |c| c.contains(n))).collect();
    order.sort_by(|a, b| (nat(&a.1), &a.0).cmp(&(nat(&b.1), &b.0)));
    let number = order.iter().position(|e| e.0 == airfield).map(|i| format!("{:02}", i + 1)).unwrap_or_else(|| "00".into());
    let fname = ascii_only(&(airfield.to_string() + &if second.is_empty() { String::new() } else { format!(" - {}", second.replace('/', "-")) }));
    // reference point and elevation
    let ab = d.get("airbase").filter(|v| !v.is_null());
    let f = |v: &Value, k: &str| v.get(k).and_then(|x| x.as_f64());
    let (mut lat0, mut lon0) = (
        ab.and_then(|a| f(a, "lat")).or_else(|| f(&d["center"], "lat")).unwrap_or(0.0),
        ab.and_then(|a| f(a, "lon")).or_else(|| f(&d["center"], "lon")).unwrap_or(0.0),
    );
    let empty = vec![];
    if ab.map_or(true, |a| a.as_object().is_none_or(|o| o.is_empty())) {
        let p: Vec<(f64, f64)> = d["network"]
            .as_array()
            .unwrap_or(&empty)
            .iter()
            .filter(|e| e["type"].as_str().is_some_and(|t| t.starts_with("runway") || t == "vpp"))
            .flat_map(|e| e["ll"].as_array().cloned().unwrap_or_default())
            .filter_map(|q| Some((q[0].as_f64()?, q[1].as_f64()?)))
            .collect();
        if !p.is_empty() {
            let (a0, a1) = p.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.0), a.1.max(q.0)));
            let (o0, o1) = p.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.1), a.1.max(q.1)));
            lat0 = (a0 + a1) / 2.0;
            lon0 = (o0 + o1) / 2.0;
        }
    }
    let mut elev_m = ab.and_then(|a| f(a, "alt"));
    let nodes = d["nodes"].as_array().unwrap_or(&empty);
    if elev_m.is_none() && !nodes.is_empty() {
        let mut h: Vec<f64> = nodes.iter().filter_map(|n| f(n, "h")).collect();
        h.sort_by(|a, b| a.partial_cmp(b).unwrap());
        elev_m = h.get(nodes.len() / 2).copied();
    }
    if elev_m.is_none_or(|e| e == 0.0) {
        let mut al: Vec<f64> = d["beacons"].as_array().unwrap_or(&empty).iter().filter_map(|b| f(b, "alt")).filter(|a| *a != 0.0).collect();
        if !al.is_empty() {
            al.sort_by(|a, b| a.partial_cmp(b).unwrap());
            elev_m = Some(al[al.len() / 2]);
        }
    }
    // grid convergence: grid bearing - true bearing of the hard runways
    let mut gs: Vec<f64> = Vec::new();
    for r in d["runway_geometry"].as_array().unwrap_or(&empty) {
        let (Some(a), Some(b), Some(hd)) = (r["end_a_ll"].as_array(), r["end_b_ll"].as_array(), f(r, "heading_grid")) else { continue };
        if r["grass"].as_bool().unwrap_or(false) {
            continue;
        }
        let (la1, lo1, la2, lo2) = (a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), b[0].as_f64().unwrap(), b[1].as_f64().unwrap());
        let tru = ((lo2 - lo1).to_radians().sin() * la2.to_radians().cos())
            .atan2(la1.to_radians().cos() * la2.to_radians().sin() - la1.to_radians().sin() * la2.to_radians().cos() * (lo2 - lo1).to_radians().cos())
            .to_degrees();
        gs.push(pmod(hd - tru + 180.0, 360.0) - 180.0);
    }
    let gamma = if gs.is_empty() { 0.0 } else { pysum(gs.iter().copied()) / gs.len() as f64 };
    Naming { icao, highway, code, second, name, fname, number, lat0, lon0, elev_m, gamma }
}
