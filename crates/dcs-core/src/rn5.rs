//! Taxi networks `AirfieldsTaxiways/<name>.rn5` and runway ends `<name>.rn4` (read-only).
//! Ports of `read_rn5`, `net_center` and `read_rn4_ends` in `extract/dcs_extract.py` (see AGENTS.md):
//! header 't5::rn5file', u32, two length-prefixed string tables (edge types, node types), u32 edge count, u32 0,
//! per edge 8 x u32 (index, type, nodeA, flagA, nodeB, flagB, 0, npts), npts x 3 doubles (x, h, z), u32 k,
//! k*84 bytes, 44 bytes; then u32 0 and the nodes: u32 index, u32 type, u32 n, n x u32 edges, 16 doubles world
//! matrix (row 3 = x, h, z, 1), 16 doubles, u32 len + name (stand name as shown in DCS), u32 m + m x (u32, f32), u32 0.

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct Edge {
    pub index: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub node_a: u32,
    pub node_b: u32,
    /// (x, z, h) world points
    pub pts: Vec<(f64, f64, f64)>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Node {
    pub index: u32,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub x: f64,
    pub z: f64,
    pub h: f64,
    pub heading_grid: f64,
    pub edges: Vec<u32>,
    /// original type of a named helicopter pad outside the stand types (then kind = 'stand_<type>_heli')
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_rn5: Option<String>,
}

pub struct Network {
    pub edges: Vec<Edge>,
    /// nodes within `half` of the given centre (others are skipped, the index keeps running)
    pub nodes: Vec<Node>,
    pub edge_types: Vec<String>,
    pub node_types: Vec<String>,
}

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}
fn f64le(b: &[u8], p: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?))
}

fn strtab(b: &[u8], o: &mut usize) -> Option<Vec<String>> {
    let n = u32le(b, *o)? as usize;
    *o += 4;
    let mut t = Vec::with_capacity(n);
    for _ in 0..n {
        let k = u32le(b, *o)? as usize;
        *o += 4;
        t.push(b.get(*o..*o + k)?.iter().map(|&c| c as char).collect()); // latin-1
        *o += k;
    }
    Some(t)
}

/// Python's round(v, 2) for the headings (both round the exact binary value to the nearest decimal)
fn round2(v: f64) -> f64 {
    format!("{v:.2}").parse().unwrap_or(v)
}

/// a named helicopter pad that is not a stand type ('hellicopter_no_taxiway' at Tbilisi-Lochini): r'hel+icopter'
fn heli_pad(kind: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| regex::Regex::new("hel+icopter").unwrap()).is_match(kind)
}

pub fn read(path: &std::path::Path, cx: f64, cz: f64, half: f64) -> Option<Network> {
    let b = std::fs::read(path).ok()?;
    let mut o = memchr::memmem::find(&b, b"rn5file")? + 7 + 4;
    let edge_types = strtab(&b, &mut o)?;
    let node_types = strtab(&b, &mut o)?;
    let ne = u32le(&b, o)? as usize;
    o += 8;
    let mut edges = Vec::with_capacity(ne);
    for _ in 0..ne {
        let h: Vec<u32> = (0..8).map(|k| u32le(&b, o + 4 * k)).collect::<Option<_>>()?;
        o += 32;
        let n = h[7] as usize;
        let mut pts = Vec::with_capacity(n);
        for j in 0..n {
            let (x, hh, z) = (f64le(&b, o + 24 * j)?, f64le(&b, o + 24 * j + 8)?, f64le(&b, o + 24 * j + 16)?);
            pts.push((x, z, hh));
        }
        o += 24 * n;
        let k = u32le(&b, o)? as usize;
        o += 4 + 84 * k + 44;
        let kind = edge_types.get(h[1] as usize).cloned().unwrap_or_else(|| h[1].to_string());
        edges.push(Edge { index: h[0], kind, node_a: h[2], node_b: h[4], pts });
    }
    let mut nodes = Vec::new();
    let mut count = 0u32;
    let mut q = o + 4;
    while q + 16 <= b.len() {
        let (Some(idx), Some(typ), Some(ne_)) = (u32le(&b, q), u32le(&b, q + 4), u32le(&b, q + 8)) else { break };
        if idx != count || typ as usize >= node_types.len() || ne_ > 16 {
            break;
        }
        let conn: Vec<u32> = (0..ne_ as usize).map(|k| u32le(&b, q + 12 + 4 * k)).collect::<Option<_>>()?;
        let mut r = q + 12 + 4 * ne_ as usize;
        let m: Vec<f64> = (0..16).map(|k| f64le(&b, r + 8 * k)).collect::<Option<_>>()?;
        if m[15] != 1.0 {
            break;
        }
        r += 256;
        let l = u32le(&b, r)? as usize;
        if l > 64 {
            break;
        }
        let name: String = b.get(r + 4..r + 4 + l)?.iter().map(|&c| c as char).collect();
        r += 4 + l;
        let na = u32le(&b, r)? as usize;
        if na > 4096 {
            break;
        }
        q = r + 4 + 8 * na + 4;
        count += 1;
        let (x, h, z) = (m[12], m[13], m[14]);
        if (x - cx).abs() > half || (z - cz).abs() > half {
            continue;
        }
        let heading = m[2].atan2(m[0]).to_degrees().rem_euclid(360.0);
        let mut kind = node_types[typ as usize].clone();
        let mut type_rn5 = None;
        if !name.is_empty() && !kind.starts_with("stand") && heli_pad(&kind) {
            type_rn5 = Some(kind.clone());
            kind = format!("stand_{kind}_heli");
        }
        nodes.push(Node { index: idx, kind, name, x, z, h, heading_grid: round2(heading), edges: conn, type_rn5 });
    }
    Some(Network { edges, nodes, edge_types, node_types })
}

/// centre (x, z) of the bounding box of all edges; helipads (no edges): of the pad nodes
pub fn net_center(path: &std::path::Path) -> Option<(f64, f64)> {
    let n = read(path, 0.0, 0.0, 1e9)?;
    let mut pts: Vec<(f64, f64)> = n.edges.iter().flat_map(|e| e.pts.iter().map(|p| (p.0, p.1))).collect();
    if pts.is_empty() {
        pts = n.nodes.iter().map(|q| (q.x, q.z)).collect();
    }
    if pts.is_empty() {
        return None;
    }
    let (mut x0, mut x1, mut z0, mut z1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for (x, z) in pts {
        x0 = x0.min(x);
        x1 = x1.max(x);
        z0 = z0.min(z);
        z1 = z1.max(z);
    }
    Some(((x0 + x1) / 2.0, (z0 + z1) / 2.0))
}

/// primary runway ends of <name>.rn4: nodes named 'k#DD' (e.g. '1#23', '2#25R'); (designator, x, z, heading).
/// The node's local X axis is perpendicular to the runway: runway heading (grid) = X-axis angle - 90.
pub fn rn4_ends(path: &std::path::Path) -> Vec<(String, f64, f64, f64)> {
    let Ok(b) = std::fs::read(path) else { return vec![] };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 136 < b.len() {
        if f64le(&b, i + 120) == Some(1.0) {
            let m: Vec<f64> = (0..16).map(|k| f64le(&b, i + 8 * k).unwrap_or(f64::NAN)).collect();
            if m[3] == 0.0
                && m[7] == 0.0
                && m[11] == 0.0
                && m[..11].iter().all(|v| v.abs() <= 1.0001)
                && 1.0 < m[12].abs()
                && m[12].abs() < 1e6
                && m[14].abs() < 2e6
                && -500.0 < m[13]
                && m[13] < 6000.0
            {
                for l in 1..40usize {
                    if i >= l + 4 && u32le(&b, i - l - 4) == Some(l as u32) && b[i - l..i].iter().all(|&c| (32..127).contains(&c)) {
                        let n = String::from_utf8_lossy(&b[i - l..i]).to_string();
                        if let Some((_, des)) = n.split_once('#') {
                            let hd = (m[2].atan2(m[0]).to_degrees() - 90.0).rem_euclid(360.0);
                            out.push((des.to_string(), m[12], m[14], hd));
                        }
                        break;
                    }
                }
                i += 128;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// airfield position for the viewer: centre of the runway edge points (of all edge points without runways)
pub struct Airfield {
    /// internal name (file name)
    pub name: String,
    pub x: f64,
    pub z: f64,
    /// the network has runway edges (heliports have none)
    pub runway: bool,
}

pub fn airfield(path: &std::path::Path) -> Option<Airfield> {
    let n = read(path, 0.0, 0.0, 1e9)?;
    let (mut all, mut rwy) = ((0f64, 0f64, 0usize), (0f64, 0f64, 0usize));
    for e in &n.edges {
        let is_rwy = e.kind.starts_with("runway") || e.kind.starts_with("vpp");
        for p in &e.pts {
            all = (all.0 + p.0, all.1 + p.1, all.2 + 1);
            if is_rwy {
                rwy = (rwy.0 + p.0, rwy.1 + p.1, rwy.2 + 1);
            }
        }
    }
    let c = if rwy.2 > 0 {
        rwy
    } else if all.2 > 0 {
        all
    } else {
        // helipad: the pads
        let k = n.nodes.len();
        if k == 0 {
            return None;
        }
        (n.nodes.iter().map(|q| q.x).sum(), n.nodes.iter().map(|q| q.z).sum(), k)
    };
    Some(Airfield {
        name: path.file_stem()?.to_string_lossy().to_string(),
        x: c.0 / c.2 as f64,
        z: c.1 / c.2 as f64,
        runway: rwy.2 > 0,
    })
}
