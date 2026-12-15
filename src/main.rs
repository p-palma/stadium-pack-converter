// Stadium Pack Converter: the window (no arguments) or the test mode:
//   stadium-pack-converter --source <dir> [--source <dir> ...] [--out <folder>] [--report <file>] [--table <file>]
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod gui;

use stadium_pack_converter as conv;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() { gui::run() } else { cli(&args) }
}

fn cli(args: &[String]) -> ExitCode {
    let (mut sources, mut out, mut report, mut table_file) = (Vec::new(), None, None, None);
    for pair in args.as_chunks::<2>().0 {
        let v = &pair[1];
        match pair[0].as_str() {
            "--source" => sources.push(PathBuf::from(v)),
            "--out" => out = Some(PathBuf::from(v)),
            "--report" => report = Some(PathBuf::from(v)),
            "--table" => table_file = Some(PathBuf::from(v)),
            _ => {}
        }
    }
    let mut log = String::new();
    let result = (|| {
        let table = match &table_file {
            Some(f) => conv::load_table(&std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?),
            None => conv::embedded_table(),
        };
        let out = out.unwrap_or_else(conv::default_output);
        conv::run(&sources, &out, &table, &mut |_, _| {}, &mut |m| {
            log.push_str(&m);
            log.push('\n');
        })
    })();
    match result {
        Ok(r) => {
            log.push_str(&r.summary());
            match &report {
                Some(f) => { let _ = std::fs::write(f, &log); }
                None => { let _ = std::io::stdout().write_all(log.as_bytes()); }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            match &report {
                Some(f) => { let _ = std::fs::write(f, format!("ERROR: {e}")); }
                None => { let _ = writeln!(std::io::stderr(), "ERROR: {e}"); }
            }
            ExitCode::FAILURE
        }
    }
}
