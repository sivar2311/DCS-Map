//! cargo run --release --example rn4stat -- <rn4>
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    let n = dcs_core::rn4::read(std::path::Path::new(&a[1])).unwrap();
    let mut c = std::collections::BTreeMap::new();
    for r in &n.roads { *c.entry((r.class, n.type_name(r).to_string())).or_insert(0usize) += 1; }
    println!("{} edges in {:?}", n.roads.len(), t.elapsed());
    for (k, v) in c { println!("{v:8} {k:?}"); }
    println!("near EDDH: {}", n.query(-64000., -694016., -62464., -692480.).len());
}
