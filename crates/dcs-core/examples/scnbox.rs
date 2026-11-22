//! cargo run --release --example scnbox -- <scn5> minx minz maxx maxz
use std::collections::BTreeMap;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<f64> = a[2..6].iter().map(|s| s.parse().unwrap()).collect();
    let s = dcs_core::scn5::Scene::open(std::path::Path::new(&a[1])).unwrap();
    let t = std::time::Instant::now();
    let r = s.query(v[0], v[1], v[2], v[3], None);
    let mut c: BTreeMap<String, usize> = BTreeMap::new();
    for i in &r { *c.entry(i.model.clone()).or_default() += 1; }
    let mut c: Vec<_> = c.into_iter().collect();
    c.sort_by(|a, b| b.1.cmp(&a.1));
    println!("{} instances in {:?}, {} nodes", r.len(), t.elapsed(), s.nodes().len());
    for (m, n) in c.iter().take(40) {
        let i = s.names.iter().position(|x| x == m);
        println!("{n:6} {m} {:?}", i.and_then(|i| s.bbox.get(i)));
    }
}
