//! dcs-core: read-only readers for the files of a DCS World terrain (Mods/terrains/<Map>).
//! Ports of the Python readers in extract/ (see AGENTS.md, "DCS file formats" and docs/rust-port-plan.md, phase 1).
//! Shared by the map viewer and, later, the Rust chart generator. The DCS installation is never written.

pub mod clipmap;
pub mod lua;
pub mod magvar;
pub mod projection;
pub mod rn4;
pub mod rn5;
pub mod runway5;
pub mod runway_material;
pub mod scn5;
pub mod sup5;
pub mod surface;
pub mod vfs;
pub mod virtual_texture;

/// Python's sum() of floats (3.12+): Neumaier compensated summation, as CPython's builtin sum.
/// Every sum() of the Python readers and generator must use it to match to the last bit.
pub fn pysum<I: IntoIterator<Item = f64>>(it: I) -> f64 {
    let (mut f, mut c) = (0.0f64, 0.0f64);
    for x in it {
        let t = f + x;
        if f.abs() >= x.abs() {
            c += (f - t) + x;
        } else {
            c += (x - t) + f;
        }
        f = t;
    }
    if c != 0.0 && c.is_finite() {
        f += c;
    }
    f
}
