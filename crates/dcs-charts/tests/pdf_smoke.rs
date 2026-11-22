//! PDF export: two sheets of the generator's reference set (preview/_ref) into one PDF (skipped without them)
#[test]
fn pdf_two_pages() {
    let Ok(g) = std::env::var("DCS_GENERATOR") else { return };
    let d = std::path::Path::new(&g).join("preview/_ref/Caucasus/svg");
    let a = d.join("GND_UGKO_Kutaisi_P1.svg");
    let b = d.join("PAR_UGKO_Kutaisi_P2.svg");
    if !a.exists() || !b.exists() {
        return;
    }
    let svgs = vec![std::fs::read_to_string(a).unwrap(), std::fs::read_to_string(b).unwrap()];
    let marks = vec![("Kutaisi UGKO".to_string(), vec![("Flugplatzkarte (GND P1)".to_string(), 0), ("Parkpositionen (PAR P2)".to_string(), 1)])];
    let pdf = dcs_charts::pdf::pdf_doc(&svgs, &marks, &[], &mut |_| true).unwrap().unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    std::fs::write(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/pdf_smoke.pdf"), pdf).unwrap();
}
