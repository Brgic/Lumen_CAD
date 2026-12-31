//! Schreibt das Beispielprojekt als Projekt, PDF, DXF und CSV in den angegebenen Ordner,
//! dazu alle Symbole auf je einem Blatt.
use lumen_cad_core::arch::geom::p2;
use lumen_cad_core::model::*;
use lumen_cad_core::*;

fn main() {
    lumen_arch_gpu::font::install();
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let (p, b) = demo::project();
    let put = |n: &str, d: Vec<u8>| std::fs::write(dir.join(n), d).unwrap();
    put("Beispiel.lumencad", store::save(&p, &b).unwrap());
    put("Beispiel.pdf", pdf::export(&p, &b, &[0, 1], false).unwrap());
    put("Bauherr.pdf", pdf::export(&p, &b, &[0], true).unwrap());
    put("Beispiel.dxf", dxf::export(&p, &b, 0).unwrap());
    put("Schema.dxf", dxf::export(&p, &b, 1).unwrap());
    put("Material.csv", material::csv(&material::list(&p, None, 10.0), p.norm).into_bytes());
    let (h, b) = demo::project_for(Norm::Croatian);
    put("Kroatien.lumencad", store::save(&h, &b).unwrap());
    put("Kroatien.pdf", pdf::export(&h, &b, &[0, 1], false).unwrap());
    for (norm, schema, file) in [(Norm::Swiss, false, "Symbole-Plan.pdf"), (Norm::Swiss, true, "Symbole-Schema.pdf"), (Norm::Croatian, false, "Symbole-Kroatien.pdf")] {
        let mut q = Project { norm, ..Project::default() };
        q.set_black(norm == Norm::Croatian);
        q.sheets[0] = Sheet { paper: if schema { Paper::A2 } else { Paper::A3 }, ..Sheet::new("Symbole", SheetKind::Schema) };
        let (dx, dy, cols) = if schema { (42.0, 34.0, 13) } else { (22.0, 21.0, 17) };
        for (i, d) in symbols::library(norm, schema).enumerate() {
            let at = p2(28.0 + (i % cols) as f64 * dx, if schema { 392.0 } else { 276.0 } - (i / cols) as f64 * dy);
            q.add(0, d.trade, Data::Symbol(Symbol { height: d.height, ..Symbol::new(d.key, at, d.label_in(norm), "") }));
            let text = d.title(norm).chars().take(30).collect();
            q.add(0, Trade::Note, Data::Text { at: at - p2(0.0, if schema { 14.0 } else { 6.5 }), rot: 0.0, height: 1.2, align: Align::Center, text });
        }
        put(file, pdf::export(&q, &b, &[0], false).unwrap());
    }
}
