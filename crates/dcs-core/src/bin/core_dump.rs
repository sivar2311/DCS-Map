//! core_dump <terrain dir> <internal airfield name> [code] [display name]
//! Everything dcs-core reads around one airfield, as JSON (numbers rounded to 6 decimals), for
//! tools/check_core.py, which writes the same from the Python readers and compares (rust-port-plan, phase 1).

use dcs_core::{lua, magvar, projection, rn5, scn5, sup5, surface};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let terrain = Path::new(&a[1]);
    let name = &a[2];
    let code = a.get(3).map(|s| s.as_str()).unwrap_or("");
    let disp = a.get(4).map(|s| s.as_str()).unwrap_or(name);
    let tname = terrain.file_name().unwrap().to_string_lossy().to_string();
    let rn5p = terrain.join("AirfieldsTaxiways").join(format!("{name}.rn5"));
    let (cx, cz) = rn5::net_center(&rn5p).expect("no network");
    let mut out = BTreeMap::<String, Value>::new();
    out.insert("net_center".into(), json!([r6(cx), r6(cz)]));

    // taxi network (nodes within 20 km, as the extraction)
    let net = rn5::read(&rn5p, cx, cz, 20000.0).unwrap();
    out.insert(
        "edges".into(),
        Value::Array(
            net.edges
                .iter()
                .map(|e| json!({"index": e.index, "type": e.kind, "node_a": e.node_a, "node_b": e.node_b,
                    "pts": e.pts.iter().map(|p| json!([r6(p.0), r6(p.1), r6(p.2)])).collect::<Vec<_>>()}))
                .collect(),
        ),
    );
    out.insert(
        "nodes".into(),
        Value::Array(
            net.nodes
                .iter()
                .map(|n| json!({"index": n.index, "type": n.kind, "name": n.name, "x": r6(n.x), "z": r6(n.z), "h": r6(n.h),
                    "heading_grid": n.heading_grid, "edges": n.edges}))
                .collect(),
        ),
    );
    let rn4p = terrain.join("AirfieldsTaxiways").join(format!("{name}.rn4"));
    out.insert(
        "rn4_ends".into(),
        Value::Array(rn5::rn4_ends(&rn4p).iter().map(|e| json!([e.0, r6(e.1), r6(e.2), r6(e.3)])).collect()),
    );

    // scene objects within 1500 m, sorted
    let scene_path = std::fs::read_dir(terrain.join("Scenes"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "scn5"))
        .unwrap();
    let sc = scn5::Scene::open(&scene_path).unwrap();
    let mut q = sc.query(cx - 1500.0, cz - 1500.0, cx + 1500.0, cz + 1500.0, None);
    q.sort_by(|a, b| a.model.cmp(&b.model).then(a.x.total_cmp(&b.x)).then(a.z.total_cmp(&b.z)).then(a.y.total_cmp(&b.y)));
    let inst: Vec<Value> = q.iter().map(|i| json!([i.model, r6(i.x), r6(i.y), r6(i.z), i.heading.map(r6)])).collect();
    out.insert("scene_version".into(), json!(sc.version));
    out.insert("scene_models".into(), json!(sc.names.len()));
    out.insert("scene".into(), Value::Array(inst));

    // ground mesh: triangles whose first vertex lies within 1000 m, by TRITYPE
    let surf_path = std::fs::read_dir(terrain.join("surface"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "surface5"))
        .unwrap();
    let s = surface::Surface::open(surf_path.to_str().unwrap()).unwrap();
    let (x0, z0, x1, z1) = (cx - 1000.0, cz - 1000.0, cx + 1000.0, cz + 1000.0);
    let mut tri: BTreeMap<u32, (usize, f64)> = BTreeMap::new();
    for bl in &s.blocks {
        if bl.maxx < x0 || bl.minx > x1 || bl.maxz < z0 || bl.minz > z1 {
            continue;
        }
        s.for_each_triangle(bl, |t, p| {
            if x0 <= p[0][0] && p[0][0] <= x1 && z0 <= p[0][2] && p[0][2] <= z1 {
                let e = tri.entry(t).or_insert((0, 0.0));
                e.0 += 1;
                e.1 += p[0][1] + p[1][1] + p[2][1];
            }
        });
    }
    out.insert(
        "surface".into(),
        Value::Object(tri.iter().map(|(t, (n, h))| (t.to_string(), json!([n, (h / 3.0 / *n as f64).round()]))).collect()),
    );

    // projection and magnetic variation at the centre
    let pr = projection::Projection::fit(&projection::beacon_samples(terrain.to_str().unwrap())).unwrap();
    let (lat, lon) = pr.to_ll(cx, cz);
    out.insert("to_ll".into(), json!([r6(lat), r6(lon)]));
    let cof = magvar::cof_path(terrain).unwrap();
    let models = magvar::load(&cof).unwrap();
    out.insert(
        "magvar".into(),
        json!([1985.0, 1999.41, 2016.5, 2024.4].iter().map(|y| r6(magvar::declination(lat, lon, *y, &models, 0.0).unwrap())).collect::<Vec<_>>()),
    );

    // lua tables
    let bc = lua::beacons(terrain);
    out.insert(
        "beacons".into(),
        Value::Array(
            bc.iter()
                .map(|b| json!([b.airfield, b.id, b.kind, b.callsign, b.freq_hz.map(r6), b.channel, b.direction.map(r6),
                    r6(b.x), r6(b.alt), r6(b.z), r6(b.lat), r6(b.lon)]))
                .collect(),
        ),
    );
    let keys: Vec<&str> = [code, disp].into_iter().filter(|k| !k.is_empty()).collect();
    let mut radio = lua::radio(terrain, disp, &keys);
    radio.sort_by(|a, b| a.0.cmp(&b.0));
    out.insert("radio".into(), Value::Object(radio.iter().map(|(k, v)| (k.clone(), json!(r6(*v)))).collect()));
    let tw = lua::towns(terrain);
    out.insert("towns".into(), json!([tw.len(), tw.iter().take(5).map(|t| json!([t.name, r6(t.lat), r6(t.lon)])).collect::<Vec<_>>()]));

    // ME map: blocks per category and colour
    let map_file = ["map", "Map"].iter().map(|d| terrain.join(d).join(format!("{tname}.sup5"))).find(|p| p.exists());
    if let Some(mp) = map_file {
        let layers = sup5::read_raw(mp.to_str().unwrap()).unwrap();
        out.insert("sup5".into(), Value::Object(layers.into_iter().map(|(k, v)| (k, json!(v))).collect()));
    }
    println!("{}", serde_json::to_string(&Value::Object(out.into_iter().collect())).unwrap());
}
