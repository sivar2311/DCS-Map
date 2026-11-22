//! cargo run --release --example scnmodels -- <scn5>: models passing the building size rule with their base height
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = dcs_core::scn5::Scene::open(std::path::Path::new(&a[1])).unwrap();
    for (n, b) in s.names.iter().zip(&s.bbox) {
        let (w, h, d) = (b[3] - b[0], b[4] - b[1], b[5] - b[2]);
        if h >= 2.5 && w >= 2.5 && d >= 2.5 && w * d >= 10.0 && !n.contains('@') && b[1] > -0.05 {
            println!("{:8.3} {:6.1} {:6.1} {:5.1} {n}", b[1], w, d, h);
        }
    }
}
