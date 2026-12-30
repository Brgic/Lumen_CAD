//! Rechenkern von Lumen Arch: Lesen, Umwandeln, Fang und Messen, ohne Oberfläche und einzeln testbar.

pub mod aci;
pub mod builder;
pub mod cadfile;
pub mod cadtext;
pub mod geom;
pub mod measure;
pub mod pdf;
pub mod scene;
pub mod snap;

/// Beispielplan: kleine Wohnung in Millimetern, erzeugt mit der Android-App.
pub const DEMO: &[u8] = include_bytes!("demo.dxf");
