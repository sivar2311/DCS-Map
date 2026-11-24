//! cargo run --release --example rn4stat -- <rn4> [x z radius]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = std::time::Instant::now();
    let n = dcs_core::rn4::read(std::path::Path::new(&a[1])).unwrap();
    let mut c = std::collections::BTreeMap::new();
    for r in &n.roads { *c.entry((r.class, n.type_name(r).to_string())).or_insert(0usize) += 1; }
    println!("{} edges in {:?}", n.roads.len(), t.elapsed());
    for (k, v) in c { println!("{v:8} {k:?}"); }
    if a.len() == 5 {
        let (x, z, r): (f64, f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
        let mut nearby = Vec::new();
        for i in n.query(x-r, z-r, x+r, z+r) {
            let edge = &n.roads[i];
            let distance = edge.pts.windows(2).map(|p| {
                let ((ax, az), (bx, bz)) = (p[0], p[1]);
                let (dx, dz) = (bx-ax, bz-az);
                let len = dx*dx + dz*dz;
                let t = if len == 0. { 0. } else { ((x-ax)*dx + (z-az)*dz) / len };
                let t = t.clamp(0., 1.);
                (x-ax-t*dx).hypot(z-az-t*dz)
            }).fold(f64::INFINITY, f64::min);
            if distance <= r { nearby.push((distance, edge)); }
        }
        nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (d, edge) in nearby {
            println!("{d:7.2} m class {} {} nodes {:?} {:?} -> {:?}", edge.class, n.type_name(edge), edge.nodes,
                edge.pts.first(), edge.pts.last());
        }
    }
}
