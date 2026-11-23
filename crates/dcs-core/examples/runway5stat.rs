//! cargo run --release --example runway5stat -- <surface5> [x z radius]: runway blocks of the map
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    let r = dcs_core::runway5::Runways::open(std::path::Path::new(&a[1])).unwrap();
    let mut c = std::collections::BTreeMap::new();
    for b in &r.blocks { *c.entry(format!("{:?}", b.kind)).or_insert(0) += 1; }
    println!("{} blocks in {:?}: {:?}", r.blocks.len(), t.elapsed(), c);
    if a.len() > 4 {
        let (x, z, rr): (f64, f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
        for b in r.blocks.iter().filter(|b| b.bbox[2] > x - rr && b.bbox[0] < x + rr && b.bbox[3] > z - rr && b.bbox[1] < z + rr) {
            let mut n = 0; r.triangles(b, |_| n += 1);
            println!("{:?} mat {} box {:?} tris {}", b.kind, b.material, b.bbox.map(|v| v.round()), n);
        }
    }
}
