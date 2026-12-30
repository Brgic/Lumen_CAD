//! Projektdatei `.lumencad`: ein ZIP mit `projekt.json` und den hinterlegten Plänen.

use crate::model::{Project, VERSION};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::sync::Arc;
use zip::write::SimpleFileOptions;

pub type Blobs = BTreeMap<String, Arc<Vec<u8>>>;

const MAIN: &str = "projekt.json";
/// Schutz vor kaputten oder böswilligen Dateien, die sich riesig entpacken.
const LIMIT: u64 = 2 << 30;

pub fn save(p: &Project, blobs: &Blobs) -> Result<Vec<u8>, String> {
    let used: BTreeSet<&str> = p
        .sheets
        .iter()
        .filter_map(|s| s.underlay.as_ref())
        .flat_map(|u| [u.file.as_str(), u.picture.as_str()])
        .filter(|n| !n.is_empty())
        .collect();
    let err = |e: &dyn std::fmt::Display| format!("Das Projekt lässt sich nicht schreiben: {e}");
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    z.start_file(MAIN, opt).map_err(|e| err(&e))?;
    z.write_all(&serde_json::to_vec_pretty(p).map_err(|e| err(&e))?).map_err(|e| err(&e))?;
    for n in used {
        if let Some(b) = blobs.get(n) {
            z.start_file(format!("plaene/{n}"), opt).map_err(|e| err(&e))?;
            z.write_all(b).map_err(|e| err(&e))?;
        }
    }
    Ok(z.finish().map_err(|e| err(&e))?.into_inner())
}

pub fn load(data: &[u8]) -> Result<(Project, Blobs), String> {
    let bad = "Das ist keine Lumen-CAD-Datei oder sie ist beschädigt.";
    let mut z = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| bad)?;
    let mut json = Vec::new();
    z.by_name(MAIN).map_err(|_| bad)?.take(LIMIT).read_to_end(&mut json).map_err(|_| bad)?;
    let v: serde_json::Value = serde_json::from_slice(&json).map_err(|_| bad)?;
    if v["version"].as_u64().unwrap_or(0) > VERSION as u64 {
        return Err("Das Projekt stammt aus einer neueren Version von Lumen CAD. Bitte das Programm aktualisieren.".into());
    }
    let p: Project = serde_json::from_value(v).map_err(|e| format!("{bad} ({e})"))?;
    if p.sheets.is_empty() {
        return Err(bad.into());
    }
    let mut blobs = Blobs::new();
    let mut left = LIMIT;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|_| bad)?;
        let name = f.name().ok().and_then(|n| n.strip_prefix("plaene/").map(str::to_string));
        if let Some(n) = name {
            let mut b = Vec::new();
            f.take(left).read_to_end(&mut b).map_err(|_| bad)?;
            left -= b.len() as u64;
            blobs.insert(n, Arc::new(b));
        }
    }
    Ok((p, blobs))
}
