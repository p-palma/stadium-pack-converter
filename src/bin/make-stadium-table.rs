//! Makes stadium-clubs.csv (stadium id -> the clubs that play there) from FM27's own database.
//!
//! Stadium packs such as sortitoutsi's name their photos after FM's STADIUM id, but the Kojuro skin can only ask for a
//! picture by CLUB id. This table lets the converter give each stadium photo to the clubs that play there.
//!
//!     cargo run --release --bin make-stadium-table -- ["<FM27 folder>"] [--out resources/stadium-clubs.csv]
//!
//! The CSV has one row per club at a stadium: `stadium_id,club_id,same_spot`, ids only (a spreadsheet opens it).
//!
//! Reads only; nothing in the game folder changes. Run it again after an FM update that changes the database (a new
//! FM version for sure), then rebuild the app, which embeds the table.
//!
//! What it reads (worked out 14 Dec 2026 on FM27 build 59904472-1795563149; Python first, Rust since 15 Dec):
//! - shared/data/database/db/2700/2700_fm/server_db.dat: a header, then plain zstd frames back to back.
//! - Sections start with 03 01 "tad." a0 0f and an int32 count. Table records end <row i32><id i32><id i32>, rows
//!   0, 1, 2, ... in file order. References between tables are ROW numbers, not ids.
//! - Stadium table: each record ends 01 00 6c 07 <lat f32><lon f32><row><id><id>.
//! - Team table (one record per club, plus the national sides): a club's record starts 0a 00, and the int32 at +17 is
//!   the row of its home stadium (-1 = none). Braga -> 741568, Roma and Lazio -> 1211 (Olimpico), checked.
//! - FM keeps some grounds twice (San Siro: 1205 for Inter, 156312 for Milan, same coordinates). Stadiums at the same
//!   spot count as one ground: their clubs are added with same_spot "yes" (used only when the club's own stadium has
//!   no photo).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_FM: &str = r"D:\program files\steam\steamapps\common\Football Manager 27";
const MAGIC: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd];
const SECTION: &[u8] = b"\x03\x01tad.";
const STADIUM_SIG: &[u8] = &[0x01, 0x00, 0x6c, 0x07];

fn main() -> ExitCode {
    let mut fm = PathBuf::from(DEFAULT_FM);
    let mut out = PathBuf::from("resources/stadium-clubs.csv");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--out" && i + 1 < args.len() {
            out = PathBuf::from(&args[i + 1]);
            i += 2;
        } else {
            fm = PathBuf::from(&args[i]);
            i += 1;
        }
    }
    match make(&fm, &out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

fn make(fm: &Path, out: &Path) -> Result<(), String> {
    let src = fm.join("shared/data/database/db/2700/2700_fm/server_db.dat");
    let raw = std::fs::read(&src).map_err(|e| format!("{}: {e}", src.display()))?;
    let data = unpack(&raw);
    eprintln!("server_db: {} bytes unpacked", data.len());

    let mut stadiums: Option<Vec<(i32, String, String)>> = None; // id, lat, lon (rounded to 4 places)
    let mut teams: Option<Vec<Rec>> = None;
    for (s, e, n) in sections(&data) {
        if !(1000..=2_000_000).contains(&n) {
            continue;
        }
        let n = n as usize;
        let head = &data[s + 12..(s + 4000).min(data.len())];
        // cheap signatures before the full read
        if stadiums.is_none() && find(head, STADIUM_SIG, 0).is_some() {
            if let Some(t) = read_table(&data, s, e, n) {
                // tail: 01 00 6c 07 <lat><lon><row><id><id>, ending at te
                if t.iter().take(200).filter(|r| &data[r.te - 24..r.te - 20] == STADIUM_SIG).count() > 150 {
                    let rows = t.iter().map(|r| (r.id, f32_at(&data, r.te - 20), f32_at(&data, r.te - 16)))
                        .map(|(id, lat, lon)| (id, round4(lat), round4(lon)))
                        .collect::<Vec<_>>();
                    eprintln!("stadium table: {} rows", rows.len());
                    stadiums = Some(rows);
                    continue;
                }
            }
        }
        if teams.is_none() && stadiums.is_some() {
            if let Some(t) = read_table(&data, s, e, n) {
                let clubs = t[1..].iter().filter(|r| &data[r.rs..r.rs + 2] == b"\x0a\x00" && data[r.rs + 13..r.rs + 17] == [0xff; 4]).count();
                if clubs as f64 > 0.9 * t.len() as f64 {
                    eprintln!("team table: {} rows", t.len());
                    teams = Some(t);
                    break;
                }
            }
        }
    }
    let (Some(stadiums), Some(teams)) = (stadiums, teams) else {
        return Err("Could not find the stadium and team tables: the database layout changed (see the notes at the top).".into());
    };

    // club -> stadium id ("0a 00" records are clubs; national sides use another layout)
    let mut plays: HashMap<i32, i32> = HashMap::new();
    for r in teams.iter().skip(1) {
        if &data[r.rs..r.rs + 2] != b"\x0a\x00" {
            continue;
        }
        let row = i32_at(&data, r.rs + 17);
        if row >= 0 && (row as usize) < stadiums.len() {
            plays.insert(r.id, stadiums[row as usize].0);
        }
    }

    // grounds stored twice: stadiums at the same spot
    let mut spot: HashMap<(&str, &str), Vec<i32>> = HashMap::new();
    for (sid, lat, lon) in &stadiums {
        if lat != "0.0000" || lon != "0.0000" {
            spot.entry((lat, lon)).or_default().push(*sid);
        }
    }
    let mut twin: HashMap<i32, Vec<i32>> = HashMap::new();
    for group in spot.values().filter(|g| g.len() > 1) {
        for &sid in group {
            twin.insert(sid, group.iter().copied().filter(|&o| o != sid).collect());
        }
    }

    let mut clubs_at: BTreeMap<i32, BTreeSet<i32>> = BTreeMap::new();
    let mut near: BTreeMap<i32, BTreeSet<i32>> = BTreeMap::new();
    for (&cid, &sid) in &plays {
        clubs_at.entry(sid).or_default().insert(cid);
        for &o in twin.get(&sid).into_iter().flatten() {
            near.entry(o).or_default().insert(cid);
        }
    }

    // self-check on grounds checked by hand (fmref.com / FM27, 14 Dec 2026)
    for (cid, sid, name) in [(1488, 741568, "Braga"), (1489, 741565, "Sporting CP"), (1100, 1211, "Roma"),
        (1140, 1211, "Lazio"), (1135, 1205, "Inter"), (1028, 1440, "PSV"), (603, 603, "Aston Villa")] {
        let got = plays.get(&cid);
        let verdict = if got == Some(&sid) { "ok" } else { "DIFFERENT (FM data changed?)" };
        eprintln!("  check {name}: {} {verdict}", got.map_or("none".into(), |g| g.to_string()));
    }

    let stamp = std::fs::metadata(&src).and_then(|m| m.modified()).map(utc_date).unwrap_or_default();
    // one row per club at a stadium; same_spot "yes": the club's own stadium is another record at the same spot
    let mut text = String::from("stadium_id,club_id,same_spot\n");
    let all: BTreeSet<i32> = clubs_at.keys().chain(near.keys()).copied().collect();
    let empty = BTreeSet::new();
    let mut rows = 0;
    for sid in all {
        let own = clubs_at.get(&sid).unwrap_or(&empty);
        for c in own {
            text += &format!("{sid},{c},\n");
            rows += 1;
        }
        for c in near.get(&sid).unwrap_or(&empty).iter().filter(|c| !own.contains(c)) {
            text += &format!("{sid},{c},yes\n");
            rows += 1;
        }
    }
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(out, text).map_err(|e| format!("{}: {e}", out.display()))?;
    let shared = clubs_at.values().filter(|v| v.len() > 1).count();
    let pairs: usize = twin.values().map(Vec::len).sum::<usize>() / 2;
    eprintln!("{} clubs have a home stadium; {} stadiums used, {shared} by more than one club; {pairs} same-spot stadium pairs.",
        plays.len(), clubs_at.len());
    eprintln!("Wrote {} ({rows} rows) from server_db.dat of {stamp}.", out.display());
    Ok(())
}

/// The zstd frames back to back, unpacked one by one (anything between frames is skipped).
fn unpack(raw: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut pos = 0;
    while let Some(at) = find(raw, MAGIC, pos) {
        let mut src: &[u8] = &raw[at..];
        let ok = ruzstd::decoding::StreamingDecoder::new_with_max_window_size(&mut src, 1 << 30)
            .ok()
            .and_then(|mut d| {
                let mut out = Vec::new();
                std::io::Read::read_to_end(&mut d, &mut out).ok().map(|_| out)
            });
        match ok {
            Some(out) => {
                data.extend_from_slice(&out);
                pos = raw.len() - src.len();
            }
            None => pos = at + 4,
        }
    }
    data
}

/// (start, end, record count) of each section.
fn sections(data: &[u8]) -> Vec<(usize, usize, i32)> {
    let mut marks = Vec::new();
    let mut p = 0;
    while let Some(at) = find(data, SECTION, p) {
        marks.push(at);
        p = at + 1;
    }
    marks.iter().enumerate().map(|(i, &s)| {
        let end = marks.get(i + 1).copied().unwrap_or(data.len());
        (s, end, i32_at(data, s + 8))
    }).collect()
}

struct Rec {
    rs: usize, // record start
    te: usize, // end of its <row><id><id> tail
    id: i32,
}

/// Records ending <row><id><id>, rows 0..count-1 in order; None when the section isn't such a table.
fn read_table(data: &[u8], start: usize, end: usize, count: usize) -> Option<Vec<Rec>> {
    const MAX_RECORD: usize = 60000;
    let mut out = Vec::with_capacity(count);
    let mut pos = start + 12;
    for row in 0..count {
        let key = (row as i32).to_le_bytes();
        let limit = end.min(pos + MAX_RECORD);
        let mut q = find_in(data, &key, pos, limit);
        while let Some(at) = q {
            let (a, b) = (&data[at + 4..at + 8], &data[at + 8..at + 12]);
            if a == b && i32_at(data, at + 4) > 0 {
                break;
            }
            q = find_in(data, &key, at + 1, limit);
        }
        let at = q?;
        out.push(Rec { rs: pos, te: at + 12, id: i32_at(data, at + 4) });
        pos = at + 12;
    }
    Some(out)
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    find_in(hay, needle, from, hay.len())
}

/// Like Python's bytes.find(needle, from, to): the needle must lie wholly inside [from, to).
fn find_in(hay: &[u8], needle: &[u8], from: usize, to: usize) -> Option<usize> {
    let to = to.min(hay.len());
    if from >= to || to - from < needle.len() {
        return None;
    }
    hay[from..to].windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}

fn i32_at(d: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

fn f32_at(d: &[u8], at: usize) -> f32 {
    f32::from_le_bytes(d[at..at + 4].try_into().unwrap())
}

/// The coordinate rounded to 4 places, as text (so equal spots compare equal; -0.0000 is 0.0000).
fn round4(v: f32) -> String {
    let s = format!("{:.4}", v as f64);
    if s == "-0.0000" { "0.0000".into() } else { s }
}

/// YYYY-MM-DD (UTC) of a file time.
fn utc_date(t: SystemTime) -> String {
    let days = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0) as i64;
    // civil-from-days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}
