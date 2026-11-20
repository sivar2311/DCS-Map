//! Airfield positions from the taxi networks `AirfieldsTaxiways/<name>.rn5` (read-only).
//! Format as in `extract/dcs_extract.py` read_rn5: 't5::rn5file', u32, two length-prefixed string tables
//! (edge types, node types), u32 edge count, u32 0, then per edge 8 x u32
//! (index, type, nodeA, flagA, nodeB, flagB, 0, npts), npts x 3 doubles (x, h, z), u32 k, k*84 bytes, 44 bytes.

pub struct Airfield {
    /// internal name (file name)
    pub name: String,
    pub x: f64,
    pub z: f64,
    /// the network has runway edges (heliports have none)
    pub runway: bool,
}

fn u32le(b: &[u8], p: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(p..p + 4)?.try_into().ok()?))
}
fn f64le(b: &[u8], p: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(p..p + 8)?.try_into().ok()?))
}

/// centre of the runway edge points (of all edge points without runways)
pub fn read(path: &std::path::Path) -> Option<Airfield> {
    let b = std::fs::read(path).ok()?;
    let mut o = memchr::memmem::find(&b, b"rn5file")? + 7 + 4;
    let mut tables: Vec<Vec<String>> = Vec::new();
    for _ in 0..2 {
        let n = u32le(&b, o)? as usize;
        o += 4;
        let mut t = Vec::with_capacity(n);
        for _ in 0..n {
            let k = u32le(&b, o)? as usize;
            o += 4;
            t.push(String::from_utf8_lossy(b.get(o..o + k)?).to_string());
            o += k;
        }
        tables.push(t);
    }
    let types = &tables[0];
    let ne = u32le(&b, o)? as usize;
    o += 8;
    let (mut all, mut rwy) = ((0f64, 0f64, 0usize), (0f64, 0f64, 0usize));
    for _ in 0..ne {
        let typ = u32le(&b, o + 4)? as usize;
        let n = u32le(&b, o + 28)? as usize;
        o += 32;
        let is_rwy = types.get(typ).is_some_and(|t| t.starts_with("runway") || t.starts_with("vpp"));
        for j in 0..n {
            let (x, z) = (f64le(&b, o + 24 * j)?, f64le(&b, o + 24 * j + 16)?);
            all = (all.0 + x, all.1 + z, all.2 + 1);
            if is_rwy {
                rwy = (rwy.0 + x, rwy.1 + z, rwy.2 + 1);
            }
        }
        o += 24 * n;
        let k = u32le(&b, o)? as usize;
        o += 4 + 84 * k + 44;
    }
    let c = if rwy.2 > 0 { rwy } else { all };
    if c.2 == 0 {
        return None;
    }
    Some(Airfield {
        name: path.file_stem()?.to_string_lossy().to_string(),
        x: c.0 / c.2 as f64,
        z: c.1 / c.2 as f64,
        runway: rwy.2 > 0,
    })
}
