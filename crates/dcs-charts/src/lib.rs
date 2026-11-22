//! dcs-charts: Rust port of the chart generator for the map viewer (docs/rust-port-plan.md).
//! Phase 2: extraction (extract/dcs_extract.py, extract/runway_check.py) -> data/<Map>/<Airfield>.json,
//! the same data the Python generator writes (checked with tools/compare_engines.py).
//! Phase 5: PAR sheets (render/park).
//! Phase 4: GND sheets (render/common, render/gnd) -> SVG and PNG (resvg).
//! Phase 3: selection and naming (review_entry in build_charts.py, BaseChart naming in render/common/base.py).

pub mod chart;
pub mod output;
pub mod extract;
pub mod park;
pub mod pdf;
pub mod pilpoly;
pub mod placer;
pub mod py;
pub mod runway;
pub mod select;
pub mod signs;
pub mod svg;
