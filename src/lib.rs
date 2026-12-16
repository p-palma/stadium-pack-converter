//! stadium-pack-converter (Kojuro skin): turns any FM stadium picture pack into the Kojuro skin's format.
//!
//! The skin's stadium card asks FM for `graphics/pictures/continent/<club id>/logo`. FM27 only reads a photo that sits
//! next to the config.xml that maps it, so the photos are copied into one folder, `graphics/Stadium Pack`, as
//! `stadium_<club id>.<ext>`, with one config mapping each to its club.
//!
//! Sources: every config.xml under the folders the user picks. A record whose "to" is
//! `[graphics/]pictures/club/<id>/stadium` links a photo to a club (`team/<id>/stadium` is used only when no club
//! record exists for that id). Records to `pictures/stadium/<id>/stadium` (inside) or `/background` (outside), as in
//! sortitoutsi's packs, link a STADIUM: FM27 doesn't tell the skin a club's stadium, so a table taken from FM27's
//! database (stadium-clubs.csv, made by the make-stadium-table program) gives the photo to every club that plays
//! there; a club's own photo wins, an inside photo beats an outside one. Two exceptions: a stadium line with the id of
//! the club its photo is also linked to, for a club FM27 doesn't place there, is the club id in the wrong place and is
//! skipped; and a club whose own photo the pack ties to another ground than FM27's (an older pack: the club has moved)
//! gets the packs' photo of its FM27 ground instead, when they have one, since the card shows that ground's name.
//! The id always comes from the config's "to";
//! "from" only finds the file, so file names don't matter. Folders with "stadium" in their path and no config.xml in
//! them or above them also count files named `<club id>.<ext>` (a pack with a config says what its files are:
//! sortitoutsi's `images/<stadium id>.png` are not club ids). The first source in the list wins a club.
//!
//! Ported from the C# version (1.0) on 15 Dec 2026; it writes the same config.xml from the same packs.

use indexmap::IndexMap;
use regex::Regex;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

pub const OUT_NAME: &str = "Stadium Pack";
pub const MARKER: &str = "<!-- made by stadium-pack-converter (Kojuro skin) -->";
const EMBEDDED_TABLE: &str = include_str!(concat!(env!("OUT_DIR"), "/stadium-clubs.csv"));
const EXTS: [&str; 5] = [".jpg", ".jpeg", ".png", ".bmp", ".tga"];
/// FM27 on Steam (Linux players run it through Proton, inside this app's prefix).
const FM27_STEAM_APP: &str = "4530370";

static RECORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<record\b([^>]*)/?>").unwrap());
static ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\b(from|to)\s*=\s*(?:"([^"]*)"|'([^']*)')"#).unwrap());
static CLUB_TO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:graphics/)?pictures/(club|team)/([0-9]+)/stadium$").unwrap());
static STADIUM_TO: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:graphics/)?pictures/stadium/([0-9]+)/(stadium|background)$").unwrap());
static COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());

/// stadium id -> the clubs that play there ("~club": same_spot, a twin stadium record at the same spot, see [`load_table`]).
pub type Table = HashMap<String, Vec<String>>;

#[derive(Debug, Default, Clone)]
pub struct Report {
    pub clubs: usize,
    pub sources: usize,
    pub configs: usize,
    pub duplicates: usize,
    pub stadium_linked: usize,
    pub missing: usize,
    pub loose_files: usize,
    pub bad_ids: usize,
    pub from_stadium: usize,
    pub moved: usize,
    pub stadium_no_club: usize,
    pub stadium_no_photo: usize,
    pub notes: Vec<String>,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut s = format!("Done: {} clubs now have a stadium photo.\n", self.clubs);
        s += &format!("  {} config files read.\n", self.configs);
        let mut line = |n: usize, text: String| {
            if n > 0 {
                s += &format!("  {text}\n");
            }
        };
        line(self.loose_files, format!("{} of them from files named after the club ID.", self.loose_files));
        line(self.from_stadium, format!("{} of them from photos of the stadium the club plays in.", self.from_stadium));
        line(self.moved, format!("{} of those clubs moved ground since the pack was made: they get their FM27 ground, not the pack's photo for them.", self.moved));
        line(self.duplicates, format!("{} photos skipped: a pack higher in the list already had that club.", self.duplicates));
        line(self.stadium_no_club, format!("{} stadium photos skipped: no club in FM27's database plays there.", self.stadium_no_club));
        line(self.stadium_linked, format!("{} photos skipped: linked to a stadium, not a club (FM27 can't place those).", self.stadium_linked));
        line(self.bad_ids, format!("{} lines skipped: the club ID in the pack is malformed (starts with 0).", self.bad_ids));
        line(self.missing, format!("{} lines in the packs point to a photo file that isn't there.", self.missing));
        line(self.stadium_no_photo, format!("{} stadiums the packs list have no photo in them. Normal for a \"Latest Changes\" pack: unzip it over the complete pack, or add both (the changes first).", self.stadium_no_photo));
        for n in &self.notes {
            s += &format!("  {n}\n");
        }
        s += "Start FM27 and open a club page.\n";
        s
    }
}

/// The CSV make-stadium-table writes: `stadium_id,club_id,same_spot`, one row per club at a stadium. same_spot "yes":
/// the club's own stadium is another record at the same spot (FM keeps some grounds twice), used only when that one has
/// no photo; it becomes `~club` in the [`Table`]. The header, and any row that doesn't start with two ids, is skipped.
/// `;` works as well as `,` (a spreadsheet in some languages saves it so), and so do quotes and a byte order mark.
pub fn load_table(text: &str) -> Table {
    let mut t = Table::new();
    let id = |s: &str| !s.is_empty() && all_digits(s);
    for line in text.lines() {
        let f: Vec<&str> =
            line.trim_start_matches('\u{feff}').split([',', ';', '\t']).map(|s| s.trim().trim_matches('"').trim()).collect();
        if f.len() < 2 || !id(f[0]) || !id(f[1]) {
            continue;
        }
        let twin = f.get(2).is_some_and(|s| ["yes", "y", "1", "true"].contains(&s.to_ascii_lowercase().as_str()));
        let club = if twin { format!("~{}", f[1]) } else { f[1].to_string() };
        let l = t.entry(f[0].to_string()).or_default();
        if !l.contains(&club) {
            l.push(club);
        }
    }
    t
}

/// The table built into the app (empty when it was built without stadium-clubs.csv).
pub fn embedded_table() -> Table {
    load_table(EMBEDDED_TABLE)
}

/// FM27's graphics folder: Documents on Windows, Application Support on Mac, Proton's Documents on Linux.
pub fn default_graphics() -> PathBuf {
    let tail = Path::new("Sports Interactive").join("Football Manager 27").join("graphics");
    let home = dirs::home_dir().unwrap_or_default();
    if cfg!(windows) {
        dirs::document_dir().unwrap_or_else(|| home.join("Documents")).join(tail)
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support").join(tail)
    } else {
        // Proton keeps the game's Documents inside the Steam library that holds FM27.
        let prefix_docs = Path::new("steamapps").join("compatdata").join(FM27_STEAM_APP)
            .join("pfx/drive_c/users/steamuser/Documents");
        let mut libraries: Vec<PathBuf> = [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"]
            .iter().map(|r| home.join(r)).collect();
        let path = Regex::new(r#""path"\s+"([^"]+)""#).unwrap();
        for root in libraries.clone() {
            if let Ok(vdf) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
                libraries.extend(path.captures_iter(&vdf).map(|c| PathBuf::from(c[1].replace("\\\\", "\\"))));
            }
        }
        // the library where FM27 has already made its folder, else the one with FM27's Proton prefix, else the default
        let fm_folder = |l: &PathBuf| l.join(&prefix_docs).join(&tail).parent().is_some_and(Path::is_dir);
        let prefix = |l: &PathBuf| l.join("steamapps").join("compatdata").join(FM27_STEAM_APP).is_dir();
        let lib = libraries.iter().find(|l| fm_folder(l)).or_else(|| libraries.iter().find(|l| prefix(l)));
        lib.unwrap_or(&libraries[0]).join(&prefix_docs).join(&tail)
    }
}

pub fn default_output() -> PathBuf {
    default_graphics().join(OUT_NAME)
}

/// A pack already in the FM27 graphics folder (a folder with "stadium" in its name), if any.
pub fn suggest() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(default_graphics()).ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    dirs.sort_by_key(|d| upper(d));
    dirs.into_iter().find(|d| {
        let n = d.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        n.contains("stadium") && n != OUT_NAME.to_lowercase()
    })
}

/// true when the folder has a config.xml this app did not write (a pack's own): never overwrite it.
pub fn has_foreign_config(folder: &Path) -> bool {
    let cfg = folder.join("config.xml");
    if !cfg.is_file() {
        return false;
    }
    match fs::read(&cfg) {
        Ok(bytes) => {
            let head: String = decode(&bytes[..bytes.len().min(1600)]).chars().take(400).collect();
            !head.contains(MARKER)
        }
        Err(_) => true,
    }
}

/// Converts the packs in `sources` into `output` (the folder the photos and config go into).
pub fn run(
    sources: &[PathBuf],
    output: &Path,
    table: &Table,
    progress: &mut dyn FnMut(usize, usize),
    log: &mut dyn FnMut(String),
) -> Result<Report, String> {
    let mut r = Report::default();
    if has_foreign_config(output) {
        return Err("That folder already has a config.xml from another pack. Choose an empty folder.".into());
    }
    let photos = scan(sources, output, table, &mut r, log);

    fs::create_dir_all(output).map_err(|e| e.to_string())?;
    if output.join("config.xml").is_file() {
        // our own folder (another pack's config stops the run above): versions before 2.0 also wrote a CREDITS.txt
        let _ = fs::remove_file(output.join("CREDITS.txt"));
    }
    if let Ok(rd) = fs::read_dir(output) {
        for e in rd.filter_map(Result::ok) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.starts_with("stadium_") && e.path().is_file() {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    let mut cfg = format!(
        "<record>\n\t{MARKER}\n\t<boolean id=\"preload\" value=\"false\"/>\n\t<boolean id=\"amap\" value=\"false\"/>\n\t<list id=\"maps\">\n"
    );
    let mut items: Vec<(&String, &PathBuf)> = photos.iter().collect();
    items.sort_by(|a, b| num_cmp(a.0, b.0));
    let total = items.len();
    let mut written: HashSet<&str> = HashSet::new();
    let mut copied: HashMap<String, String> = HashMap::new(); // photo -> file written (shared grounds: one copy)
    for (done, (id, photo)) in items.into_iter().enumerate() {
        let done = done + 1;
        if written.contains(id.as_str()) {
            continue;
        }
        let name = match copied.get(&key(photo)) {
            Some(n) => n.clone(),
            None => {
                let name = format!("stadium_{id}");
                let ext = ext_lower(photo);
                if let Err(e) = fs::copy(photo, output.join(format!("{name}{ext}"))) {
                    r.notes.push(format!("Could not copy {}: {e}", photo.display()));
                    continue;
                }
                copied.insert(key(photo), name.clone());
                name
            }
        };
        written.insert(id);
        cfg += &format!("\t\t<record from=\"{name}\" to=\"graphics/pictures/continent/{id}/logo\"/>\n");
        cfg += &format!("\t\t<record from=\"{name}\" to=\"graphics/pictures/continent/{id}/icon\"/>\n");
        if done.is_multiple_of(50) {
            progress(done, total);
        }
    }
    cfg += "\t</list>\n</record>\n";
    fs::write(output.join("config.xml"), cfg).map_err(|e| e.to_string())?;
    r.clubs = written.len();
    progress(total, total);
    Ok(r)
}

/// Club id -> photo, in priority order.
pub fn scan(
    sources: &[PathBuf],
    output: &Path,
    table: &Table,
    r: &mut Report,
    log: &mut dyn FnMut(String),
) -> IndexMap<String, PathBuf> {
    let mut club: IndexMap<String, PathBuf> = IndexMap::new();
    let mut team: IndexMap<String, PathBuf> = IndexMap::new();
    // stadium id -> its photos in pack order (pictures/stadium/<id>/stadium inside, .../background outside)
    let mut inside: IndexMap<String, Vec<PathBuf>> = IndexMap::new();
    let mut outside: IndexMap<String, Vec<PathBuf>> = IndexMap::new();
    let mut photo_clubs: HashMap<String, Vec<String>> = HashMap::new(); // photo -> the clubs a pack links it to
    let mut photo_grounds: HashMap<String, Vec<String>> = HashMap::new(); // photo -> the stadiums a pack links it to
    let mut listed: HashSet<String> = HashSet::new(); // stadium ids the packs list, photo or not (update packs list them all)
    let skip = key(&full(output));
    let mut finder = Finder::default();

    for src in sources {
        if !src.is_dir() {
            r.notes.push(format!("Folder not found: {}", src.display()));
            continue;
        }
        let before = club.len();
        let mut dirs = Vec::new();
        walk(src, &skip, &mut dirs);
        let mut configured: HashSet<String> = HashSet::new(); // folders with a config.xml in them or above them
        for d in &dirs {
            let cfg = finder.file_in(d, "config.xml");
            if cfg.is_some() || d.parent().is_some_and(|p| configured.contains(&key(p))) {
                configured.insert(key(d));
            }
            if let Some(cfg) = cfg {
                r.configs += 1;
                let Ok(bytes) = fs::read(&cfg) else { continue };
                let text = decode(&bytes);
                let text = COMMENT.replace_all(&text, "");
                for m in RECORD.captures_iter(&text) {
                    let (mut from, mut to) = (None, None);
                    for a in ATTR.captures_iter(&m[1]) {
                        let v = a.get(2).or_else(|| a.get(3)).map_or("", |x| x.as_str());
                        if a[1].eq_ignore_ascii_case("from") { from = Some(v) } else { to = Some(v) }
                    }
                    let (Some(from), Some(to)) = (from, to) else { continue };
                    let to = to.trim().replace('\\', "/");
                    if let Some(cm) = CLUB_TO.captures(&to) {
                        let id = cm[2].to_string();
                        if id.len() > 1 && id.starts_with('0') {
                            r.bad_ids += 1; // a typo in the pack: FM never asks for it
                            continue;
                        }
                        let is_club = cm[1].eq_ignore_ascii_case("club");
                        let target = if is_club { &mut club } else { &mut team };
                        if target.contains_key(&id) {
                            if is_club {
                                r.duplicates += 1;
                            }
                            continue;
                        }
                        match finder.photo(d, from) {
                            Some(p) => {
                                photo_clubs.entry(key(&p)).or_default().push(id.clone());
                                target.insert(id, p);
                            }
                            None => r.missing += 1,
                        }
                    } else if let Some(sm) = STADIUM_TO.captures(&to) {
                        let sid = sm[1].to_string();
                        let into = if sm[2].eq_ignore_ascii_case("stadium") { &mut inside } else { &mut outside };
                        listed.insert(sid.clone());
                        // counted at the end if no pack has a photo for it
                        if let Some(p) = finder.photo(d, from) {
                            photo_grounds.entry(key(&p)).or_default().push(sid.clone());
                            into.entry(sid).or_default().push(p);
                        }
                    }
                }
            } else if !configured.contains(&key(d)) && d.to_string_lossy().to_lowercase().contains("stadium") {
                let Ok(rd) = fs::read_dir(d) else { continue };
                let mut files: Vec<PathBuf> = rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.is_file()).collect();
                files.sort_by_key(|f| upper(f));
                for f in files {
                    let name = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                    if !EXTS.contains(&ext_lower(&f).as_str()) || name.is_empty() || !all_digits(&name) {
                        continue;
                    }
                    if club.contains_key(&name) {
                        r.duplicates += 1;
                        continue;
                    }
                    club.insert(name, f);
                    r.loose_files += 1;
                }
            }
        }
        r.sources += 1;
        log(format!("{}: {} clubs", src.display(), club.len() - before));
    }
    for (k, v) in team {
        club.entry(k).or_insert(v);
    }

    // Stadium photos go to the clubs that play there (all of them when a ground is shared). A club's own photo wins;
    // an inside photo beats an outside one.
    r.stadium_no_photo = listed.iter().filter(|s| !inside.contains_key(*s) && !outside.contains_key(*s)).count();
    let plays = |c: &str, s: &str| table.get(s).is_some_and(|l| l.iter().any(|x| x.trim_start_matches('~') == c));
    // A stadium line with the id of a club its photo is also linked to, when FM27 doesn't place that club there, is
    // the club id in the wrong place (FM27's stadium with that number is another ground): not a stadium line.
    let real = |s: &str, p: &Path| !photo_clubs.get(&key(p)).is_some_and(|cs| cs.iter().any(|c| c == s && !plays(c, s)));
    let mut chosen: IndexMap<String, PathBuf> = IndexMap::new();
    for (sid, photos) in inside.iter().chain(outside.iter()) {
        if chosen.contains_key(sid) {
            continue;
        }
        if let Some(p) = photos.iter().find(|p| real(sid, p)) {
            chosen.insert(sid.clone(), p.clone());
        }
    }
    let mut grounds: Vec<(String, PathBuf)> = chosen.into_iter().collect();
    grounds.sort_by(|a, b| num_cmp(&a.0, &b.0));
    r.stadium_no_club =
        grounds.iter().filter(|(s, p)| !table.contains_key(s) && !photo_clubs.contains_key(&key(p))).count();

    // A club whose own photo the pack ties to another ground than FM27's has moved since the pack was made: when the
    // packs have a photo of its FM27 ground, it gets that one (the card shows that ground's name).
    let with_photo: HashSet<&str> = grounds.iter().map(|(s, _)| s.as_str()).collect();
    let mut home: HashMap<&str, Vec<&str>> = HashMap::new(); // club -> its FM27 grounds (twin records too)
    for (s, cs) in table {
        for c in cs {
            home.entry(c.trim_start_matches('~')).or_default().push(s);
        }
    }
    let moved: Vec<(String, PathBuf)> = club
        .iter()
        .filter(|(c, p)| {
            let tied: Vec<&String> = photo_grounds.get(&key(p)).into_iter().flatten().filter(|s| real(s, p)).collect();
            !tied.is_empty()
                && !tied.iter().any(|s| plays(c, s))
                && home.get(c.as_str()).is_some_and(|g| g.iter().any(|s| with_photo.contains(s)))
        })
        .map(|(c, p)| (c.clone(), p.clone()))
        .collect();
    for (c, _) in &moved {
        club.shift_remove(c);
    }
    for pass in 0..2 {
        // the club's own stadium first, then a twin record at the same spot
        for (sid, photo) in &grounds {
            let Some(clubs) = table.get(sid) else { continue };
            for entry in clubs {
                let twin = entry.starts_with('~');
                if twin != (pass == 1) {
                    continue;
                }
                let c = entry.trim_start_matches('~');
                if club.contains_key(c) {
                    continue; // the club's own photo, or a ground placed earlier
                }
                club.insert(c.to_string(), photo.clone());
                r.from_stadium += 1;
            }
        }
    }
    for (c, p) in moved {
        if club.contains_key(&c) {
            r.moved += 1;
        } else {
            club.insert(c, p);
        }
    }
    if table.is_empty() {
        r.stadium_linked += r.stadium_no_club;
        r.stadium_no_club = 0;
    }
    club
}

fn walk(dir: &Path, skip: &str, out: &mut Vec<PathBuf>) {
    if key(&full(dir)) == skip {
        return;
    }
    out.push(dir.to_path_buf());
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut subs: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !is_reparse_point(e))
        .map(|e| e.path())
        .collect();
    subs.sort_by_key(|s| upper(s));
    for s in subs {
        walk(&s, skip, out);
    }
}

/// Links and other reparse points (junctions, cloud placeholders) are not followed, as in the C# version.
#[cfg(windows)]
fn is_reparse_point(e: &fs::DirEntry) -> bool {
    use std::os::windows::fs::MetadataExt;
    e.metadata().map_or(true, |m| m.file_attributes() & 0x400 != 0)
}

#[cfg(not(windows))]
fn is_reparse_point(_: &fs::DirEntry) -> bool {
    false // DirEntry::file_type doesn't follow links, so a linked folder is never a dir here
}

/// Finds files the way Windows does: case doesn't matter. On Windows the file system already ignores case; elsewhere a
/// pack made on Windows may say `images/1440` for `Images/1440.JPG`, so a miss is retried against the folder listing.
#[derive(Default)]
struct Finder {
    listings: HashMap<PathBuf, HashMap<String, Vec<OsString>>>, // folder -> lowercase name -> real names
}

impl Finder {
    fn photo(&mut self, folder: &Path, from: &str) -> Option<PathBuf> {
        let rel = from.trim().replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR);
        if rel.is_empty() {
            return None;
        }
        let bas = folder.join(&rel);
        let ext = ext_lower(&bas);
        if EXTS.contains(&ext.as_str()) && bas.is_file() {
            return Some(bas);
        }
        for e in EXTS {
            let p = with_suffix(&bas, e);
            if p.is_file() {
                return Some(p);
            }
        }
        if cfg!(windows) {
            return None;
        }
        // the folder part, matched without case: every folder that matches (on Linux "photos" and "Photos" can both
        // exist, and the photo may be in either)
        let rel_path = Path::new(&rel);
        let mut dirs = vec![folder.to_path_buf()];
        for c in rel_path.parent().unwrap_or(Path::new("")).components() {
            dirs = match c {
                Component::Normal(n) => dirs.iter().flat_map(|d| self.matches(d, &n.to_string_lossy(), true)).collect(),
                Component::ParentDir => dirs.into_iter().map(|mut d| { d.pop(); d }).collect(),
                Component::CurDir => dirs,
                _ => return None,
            };
        }
        let name = rel_path.file_name()?.to_string_lossy().to_string();
        let mut names = Vec::new();
        if EXTS.contains(&ext.as_str()) {
            names.push(name.clone());
        }
        names.extend(EXTS.iter().map(|e| format!("{name}{e}")));
        for d in &dirs {
            for n in &names {
                if let Some(p) = self.matches(d, n, false).into_iter().next() {
                    return Some(p);
                }
            }
        }
        None
    }

    /// `dir/name` if it exists as a file, any case.
    fn file_in(&mut self, dir: &Path, name: &str) -> Option<PathBuf> {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
        if cfg!(windows) { None } else { self.matches(dir, name, false).into_iter().next() }
    }

    /// Everything in `dir` named `name` without regard to case (folders or files), in a fixed order.
    fn matches(&mut self, dir: &Path, name: &str, want_dir: bool) -> Vec<PathBuf> {
        let listing = self.listings.entry(dir.to_path_buf()).or_insert_with(|| {
            let mut m: HashMap<String, Vec<OsString>> = HashMap::new();
            if let Ok(rd) = fs::read_dir(dir) {
                for e in rd.filter_map(Result::ok) {
                    m.entry(e.file_name().to_string_lossy().to_lowercase()).or_default().push(e.file_name());
                }
            }
            for v in m.values_mut() {
                v.sort();
            }
            m
        });
        listing.get(&name.to_lowercase()).into_iter().flatten()
            .map(|n| dir.join(n))
            .filter(|p| if want_dir { p.is_dir() } else { p.is_file() })
            .collect()
    }
}

/// Text of a config file: UTF-8 (with or without BOM) or UTF-16 with a BOM, like .NET's File.ReadAllText.
fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| f([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

fn all_digits(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit())
}

/// Numeric order for id strings of any length (the C# version used long.Parse).
fn num_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// ".png" for x/y.PNG, "" without an extension.
fn ext_lower(p: &Path) -> String {
    p.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default()
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Sort key matching .NET's OrdinalIgnoreCase.
fn upper(p: &Path) -> String {
    p.to_string_lossy().to_uppercase()
}

pub fn full(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// A path as a comparable key: without a trailing separator, and without case where the file system ignores it.
pub fn key(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = s.trim_end_matches(['\\', '/']);
    if cfg!(any(windows, target_os = "macos")) { s.to_lowercase() } else { s.to_string() }
}
