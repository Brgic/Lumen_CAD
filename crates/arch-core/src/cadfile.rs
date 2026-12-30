//! Dateien erkennen, lesen und als DXF schreiben.

use crate::builder::{self, DimParts};
use crate::scene::Scene;
use acadrust::{CadDocument, DwgReadOptions, DwgReader, DxfReader, DxfReaderConfiguration, DxfVersion, DxfWriter};
use std::io::Cursor;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Dwg,
    Dxf,
    Pdf,
    Unknown,
}

/// Erkennt das Format am Inhalt, nicht am Dateinamen.
pub fn detect(data: &[u8]) -> FileKind {
    let a = &data[..data.len().min(4096)];
    let has = |n: &[u8], to: usize| a[..a.len().min(to)].windows(n.len()).any(|w| w == n);
    if [&b"AC10"[..], b"AC1.", b"AC2."].iter().any(|p| a.starts_with(p)) {
        return FileKind::Dwg;
    }
    if has(b"%PDF-", 1024) {
        return FileKind::Pdf;
    }
    if a.starts_with(b"AutoCAD Binary DXF") {
        return FileKind::Dxf;
    }
    let skip = a.iter().take_while(|b| matches!(b, 0xEF | 0xBB | 0xBF | b' ' | b'\r' | b'\n' | b'\t')).count();
    let t = &a[skip..];
    if t.starts_with(b"999") || (t.starts_with(b"0") && has(b"SECTION", 4096)) {
        return FileKind::Dxf;
    }
    FileKind::Unknown
}

pub struct CadFile {
    pub doc: CadDocument,
    pub version: &'static str,
    pub warnings: usize,
    /// Namen der Planblätter in Reihenfolge der Reiter.
    pub layouts: Vec<String>,
    dims: DimParts,
}

impl CadFile {
    pub fn from_doc(mut doc: CadDocument) -> CadFile {
        let dims = builder::dimension_parts(&mut doc);
        let layouts = builder::layouts(&doc).iter().map(|l| l.name.clone()).collect();
        CadFile { version: year(doc.version), warnings: 0, layouts, dims, doc }
    }

    pub fn read(data: Vec<u8>) -> Result<CadFile, String> {
        let r10 = data.starts_with(b"AC1006") || data.starts_with(b"AC1004");
        let (doc, stats) = match detect(&data) {
            FileKind::Dwg => {
                let mut r = DwgReader::from_stream_with_options(Cursor::new(data), DwgReadOptions::failsafe().without_roundtrip_data());
                let o = r.read_with_stats().map_err(|e| e.to_string())?;
                (o.document, o.stats)
            }
            FileKind::Dxf => {
                let cfg = DxfReaderConfiguration { failsafe: true, ..Default::default() };
                let o = DxfReader::from_reader(Cursor::new(data))
                    .and_then(|r| r.with_configuration(cfg).read_with_stats())
                    .map_err(|e| e.to_string())?;
                (o.document, o.stats)
            }
            _ => return Err("Die Datei ist weder DWG noch DXF.".into()),
        };
        let mut f = CadFile::from_doc(doc);
        if r10 {
            f.version = "R10";
        }
        f.warnings = stats.diagnostics.len();
        Ok(f)
    }

    /// Modell (None) oder das Planblatt mit diesem Namen.
    pub fn scene(&self, layout: Option<&str>) -> Scene {
        let l = layout.and_then(|n| builder::layouts(&self.doc).into_iter().find(|l| l.name == n));
        builder::build(&self.doc, &self.dims, l)
    }

    /// Schreibt die Zeichnung als DXF; ältere Formate werden auf 2013 angehoben, weil sonst Tabellen verloren gehen.
    pub fn export_dxf(&self) -> Result<Vec<u8>, String> {
        let v = if self.doc.version < DxfVersion::AC1027 { DxfVersion::AC1027 } else { self.doc.version };
        DxfWriter::new(&self.doc).with_version(v).write_to_vec().map_err(|e| e.to_string())
    }
}

/// Schreibt erst daneben und tauscht dann aus, damit nie eine halbe Datei liegen bleibt.
pub fn write_safe(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)
}

fn year(v: DxfVersion) -> &'static str {
    match v {
        DxfVersion::AC1009 => "R11/R12",
        DxfVersion::AC1012 => "R13",
        DxfVersion::AC1014 => "R14",
        DxfVersion::AC1015 => "2000–2002",
        DxfVersion::AC1018 => "2004–2006",
        DxfVersion::AC1021 => "2007–2009",
        DxfVersion::AC1024 => "2010–2012",
        DxfVersion::AC1027 => "2013–2017",
        DxfVersion::AC1032 => "2018 und neuer",
        DxfVersion::Unknown => "",
    }
}
