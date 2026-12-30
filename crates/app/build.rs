fn main() {
    println!("cargo:rerun-if-changed=../../assets/lumen-cad.ico");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../../assets/lumen-cad.ico");
        r.set("ProductName", "Lumen CAD");
        r.set("FileDescription", "Lumen CAD – Elektropläne zeichnen");
        r.set("LegalCopyright", "MIT");
        r.compile().expect("Symbol und Versionsangaben einbetten");
    }
}
