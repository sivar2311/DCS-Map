//! Inspect a region, or list the model catalogue with `scnbox <scn5> --inventory`.
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = dcs_core::scn5::Scene::open(std::path::Path::new(&a[1])).unwrap();
    if a.get(2).is_some_and(|s| s == "--inventory") {
        println!("{}", serde_json::to_string(&s.names).expect("serialize scene model names"));
        return;
    }
    if a.get(2).is_some_and(|s| s == "--sample") {
        let chosen = s.nodes().iter().filter(|node| {
            let [x0, _, z0, x1, _, z1] = node.bbox;
            [x0, z0, x1, z1].iter().all(|v| v.is_finite())
                && (0. ..=2048.).contains(&(x1-x0)) && (0. ..=2048.).contains(&(z1-z0))
        }).max_by_key(|node| node.instance_count());
        let point = chosen.map(|node| {
            let [x0, _, z0, x1, _, z1] = node.bbox;
            [(x0+x1)*0.5, (z0+z1)*0.5]
        });
        println!("{}", serde_json::to_string(&point).expect("serialize scene sample"));
        return;
    }
    let v: Vec<f64> = a[2..6].iter().map(|s| s.parse().unwrap()).collect();
    let t = std::time::Instant::now();
    let r = s.query(v[0], v[1], v[2], v[3], None);
    if a.get(6).is_some_and(|s| s == "--placements") {
        println!("{}", serde_json::to_string(&r).expect("serialize scene placements"));
        return;
    }
    if a.get(6).is_some_and(|s| s == "--model") {
        let model = a.get(7).expect("missing model name");
        for i in r.iter().filter(|i| i.model.eq_ignore_ascii_case(model)) {
            println!("{} x={:.3} z={:.3} heading={:?}", i.model, i.x, i.z, i.heading);
        }
        return;
    }
    let mut c: BTreeMap<String, usize> = BTreeMap::new();
    for i in &r { *c.entry(i.model.clone()).or_default() += 1; }
    let mut c: Vec<_> = c.into_iter().collect();
    c.sort_by(|a, b| b.1.cmp(&a.1));
    println!("{} instances in {:?}, {} nodes", r.len(), t.elapsed(), s.nodes().len());
    let only_big = a.get(6).is_some();
    for (m, n) in c.iter().filter(|(m, _)| {
        let i = s.names.iter().position(|x| x == m);
        let b = i.and_then(|i| s.bbox.get(i));
        !only_big || b.is_some_and(|b| b[4] - b[1] >= 2.5 && b[3] - b[0] >= 2.5 && b[5] - b[2] >= 2.5 && (b[3] - b[0]) * (b[5] - b[2]) >= 10.0 && !m.contains('@'))
    }).take(60) {
        let i = s.names.iter().position(|x| x == m);
        println!("{n:6} {m} {:?}", i.and_then(|i| s.bbox.get(i)));
    }
}
