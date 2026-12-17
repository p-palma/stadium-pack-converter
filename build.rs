// Embeds resources/stadium-clubs.csv (made by `cargo run --release --bin make-stadium-table`) when it is there: without it the
// app still converts club-keyed packs, but photos named by stadium id are only counted. On Windows it also gives the
// exe its icon and file properties (an exe with none looks suspicious to antivirus heuristics).
use std::{env, fs, path::Path};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    let table = Path::new("resources/stadium-clubs.csv");
    let text = if table.exists() { fs::read_to_string(table).expect("stadium-clubs.csv") } else { String::new() };
    fs::write(Path::new(&out).join("stadium-clubs.csv"), text).unwrap();
    println!("cargo:rerun-if-changed=resources/stadium-clubs.csv");
    println!("cargo:rerun-if-changed=resources/app.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("resources/app.ico")
            .set("FileDescription", "Stadium Pack Converter")
            .set("ProductName", "Kojuro Skin for FM27")
            .set("CompanyName", "KojuroPP")
            .set("LegalCopyright", "Free and unofficial. twitch.tv/kojuropp")
            .set("OriginalFilename", "stadium-pack-converter.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon or file properties in the exe: {e}");
        }
    }
}
