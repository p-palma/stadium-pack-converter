// Packs built on the fly in the temp folder; each test checks one rule of the converter.
use stadium_pack_converter::{load_table, run, Report, Table, MARKER};
use std::fs;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("spc-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn put(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn config(records: &[(&str, &str)]) -> String {
    let mut s = String::from("<record>\n\t<boolean id=\"preload\" value=\"false\"/>\n\t<list id=\"maps\">\n");
    for (from, to) in records {
        s += &format!("\t\t<record from=\"{from}\" to=\"{to}\"/>\n");
    }
    s + "\t</list>\n</record>\n"
}

fn convert(sources: &[PathBuf], out: &Path, table: &Table) -> Report {
    run(sources, out, table, &mut |_, _| {}, &mut |_| {}).unwrap()
}

/// club id -> (file it points to, that file's content)
fn result(out: &Path) -> Vec<(String, String, String)> {
    let cfg = fs::read_to_string(out.join("config.xml")).unwrap();
    let re = regex::Regex::new(r#"from="([^"]+)" to="graphics/pictures/continent/(\d+)/logo""#).unwrap();
    re.captures_iter(&cfg)
        .map(|c| {
            let file = fs::read_dir(out).unwrap().filter_map(Result::ok)
                .find(|e| e.path().file_stem().unwrap().to_string_lossy() == c[1])
                .unwrap().path();
            (c[2].to_string(), c[1].to_string(), fs::read_to_string(file).unwrap())
        })
        .collect()
}

fn ids(out: &Path) -> Vec<String> {
    result(out).into_iter().map(|(c, _, _)| c).collect()
}

// the CSV make-stadium-table writes (Milan and Inter: San Siro is two records at the same spot)
const TABLE: &str = "stadium_id,club_id,same_spot
1205,1135,
1205,1099,yes
156312,1099,
156312,1135,yes
1211,1100,
1211,1140,
1440,1028,
741568,1488,
1488,2395,
603,603,
603,2000104563,
";

fn sortitoutsi(root: &Path) {
    let ins = root.join("sortitoutsi Stadium Backgrounds/stadium_insides");
    let out = root.join("sortitoutsi Stadium Backgrounds/stadium_backgrounds");
    put(&ins.join("config.xml"), &config(&[
        ("images/1205", "graphics/pictures/stadium/1205/stadium"),
        ("images/1211", "graphics/pictures/stadium/1211/stadium"),
        ("images/741568", "graphics/pictures/stadium/741568/stadium"),
        ("images/1150", "graphics/pictures/stadium/1150/stadium"),
        ("images/9999", "graphics/pictures/stadium/9999/stadium"), // listed, no photo
    ]));
    for id in ["1205", "1211", "741568", "1150"] {
        put(&ins.join(format!("images/{id}.png")), &format!("inside-{id}"));
    }
    put(&out.join("config.xml"), &config(&[
        ("images/1205", "graphics/pictures/stadium/1205/background"),
        ("images/1440", "graphics/pictures/stadium/1440/background"),
    ]));
    put(&out.join("images/1205.jpg"), "outside-1205");
    put(&out.join("images/1440.jpg"), "outside-1440");
}

#[test]
fn stadium_ids_go_to_every_club_that_plays_there() {
    let d = tmp("sortitoutsi");
    sortitoutsi(&d.join("pack"));
    let out = d.join("out");
    let r = convert(&[d.join("pack")], &out, &load_table(TABLE));
    let got = result(&out);
    let want = [
        ("1028", "stadium_1028", "outside-1440"),   // only an outside photo: used
        ("1099", "stadium_1099", "inside-1205"),    // Milan: San Siro through the twin record
        ("1100", "stadium_1100", "inside-1211"),
        ("1135", "stadium_1099", "inside-1205"),    // Inter shares Milan's copy, and inside beats outside
        ("1140", "stadium_1100", "inside-1211"),    // Lazio shares Roma's
        ("1488", "stadium_1488", "inside-741568"),
    ];
    let want: Vec<(String, String, String)> = want.iter().map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string())).collect();
    assert_eq!(got, want);
    assert_eq!((r.clubs, r.from_stadium, r.stadium_no_club, r.stadium_no_photo, r.missing), (6, 6, 1, 1, 0));
    assert_eq!(fs::read_dir(&out).unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("stadium_")).count(), 4);
    assert!(fs::read_to_string(out.join("config.xml")).unwrap().contains(MARKER));
    assert!(!out.join("CREDITS.txt").exists());
}

#[test]
fn without_a_table_stadium_photos_are_only_counted() {
    let d = tmp("notable");
    sortitoutsi(&d.join("pack"));
    let out = d.join("out");
    let r = convert(&[d.join("pack")], &out, &Table::new());
    assert_eq!(r.clubs, 0);
    assert_eq!(r.stadium_linked, 5); // 1150 1205 1211 1440 741568
    assert!(ids(&out).is_empty());
}

#[test]
fn a_clubs_own_photo_wins_and_its_stadium_line_is_not_a_stadium_id() {
    // A pack that writes the club id 1488 in its stadium line too. Stadium 1488 is another club's ground (2395), and
    // FM27 doesn't place Braga there, so that line is the club id in the wrong place: 2395 must not get Braga's photo.
    let d = tmp("mini");
    put(&d.join("pack/portugal/config.xml"), &config(&[
        ("braga", "graphics/pictures/club/1488/stadium"),
        ("braga", "graphics/pictures/team/1488/stadium"),
        ("braga", "graphics/pictures/stadium/1488/stadium"),
    ]));
    put(&d.join("pack/portugal/braga.png"), "braga");
    let out = d.join("out");
    convert(&[d.join("pack")], &out, &load_table(TABLE));
    assert_eq!(ids(&out), ["1488"]);

    // together with the sortitoutsi pack, Braga keeps its own photo
    sortitoutsi(&d.join("pack2"));
    convert(&[d.join("pack"), d.join("pack2")], &out, &load_table(TABLE));
    let braga = result(&out).into_iter().find(|(c, _, _)| c == "1488").unwrap();
    assert_eq!(braga.2, "braga");
}

#[test]
fn a_club_keyed_packs_stadium_lines_reach_the_other_clubs_at_that_ground() {
    // Mini Stadiums (FM24): each photo has stadium, team and club lines, and the stadium id is the real ground's.
    // Braga's women (2000500000 here) play at Braga's ground in FM27 and get its photo through the stadium line.
    let d = tmp("mini-ground");
    put(&d.join("pack/portugal/config.xml"), &config(&[
        ("braga", "graphics/pictures/stadium/741568/stadium"),
        ("braga", "graphics/pictures/team/1488/stadium"),
        ("braga", "graphics/pictures/club/1488/stadium"),
        // FM's oldest grounds have their club's id: FM27 places Aston Villa (603) at 603, so it's a real ground
        ("villa", "graphics/pictures/stadium/603/stadium"),
        ("villa", "graphics/pictures/club/603/stadium"),
    ]));
    put(&d.join("pack/portugal/braga.png"), "braga");
    put(&d.join("pack/portugal/villa.png"), "villa");
    let out = d.join("out");
    let r = convert(&[d.join("pack")], &out, &load_table(&format!("{TABLE}741568,2000500000,\n")));
    let got: Vec<(String, String)> = result(&out).into_iter().map(|(c, _, t)| (c, t)).collect();
    assert_eq!(got, [
        ("603".into(), "villa".into()),
        ("1488".into(), "braga".into()),
        ("2000104563".into(), "villa".into()),
        ("2000500000".into(), "braga".into()),
    ]);
    assert_eq!((r.from_stadium, r.stadium_no_club), (2, 0));
}

#[test]
fn a_club_that_moved_since_the_pack_gets_its_fm27_grounds_photo() {
    // An older pack ties club 1028's photo to stadium 5555, its ground then. FM27 has 1028 at 1440, and the card
    // shows 1440's name, so the pack's photo of 1440 (another club's then) is the one to use.
    let d = tmp("moved");
    put(&d.join("pack/config.xml"), &config(&[
        ("old", "graphics/pictures/stadium/5555/stadium"),
        ("old", "graphics/pictures/club/1028/stadium"),
        ("new", "graphics/pictures/stadium/1440/stadium"),
        ("new", "graphics/pictures/club/4242/stadium"),
    ]));
    put(&d.join("pack/old.png"), "old-ground");
    put(&d.join("pack/new.png"), "fm27-ground");
    let out = d.join("out");
    let r = convert(&[d.join("pack")], &out, &load_table(TABLE));
    let got: Vec<(String, String)> = result(&out).into_iter().map(|(c, _, t)| (c, t)).collect();
    assert_eq!(got, [("1028".into(), "fm27-ground".into()), ("4242".into(), "fm27-ground".into())]);
    assert_eq!((r.moved, r.from_stadium), (1, 1));

    // with no photo of its FM27 ground in the packs, it keeps the pack's photo
    fs::remove_file(d.join("pack/new.png")).unwrap();
    let r = convert(&[d.join("pack")], &out, &load_table(TABLE));
    let got: Vec<(String, String)> = result(&out).into_iter().map(|(c, _, t)| (c, t)).collect();
    assert_eq!(got, [("1028".into(), "old-ground".into())]);
    assert_eq!(r.moved, 0);
}

#[test]
fn team_lines_are_a_fallback_and_the_first_pack_wins() {
    let d = tmp("order");
    put(&d.join("a/config.xml"), &config(&[("x", "pictures/team/10/stadium"), ("y", "graphics/pictures/club/11/stadium")]));
    put(&d.join("a/x.jpg"), "a-team-10");
    put(&d.join("a/y.jpg"), "a-club-11");
    put(&d.join("b/config.xml"), &config(&[("x", "graphics/pictures/club/10/stadium"), ("y", "graphics/pictures/club/11/stadium"), ("z", "graphics/pictures/club/0123/stadium")]));
    put(&d.join("b/x.jpg"), "b-club-10");
    put(&d.join("b/y.jpg"), "b-club-11");
    let out = d.join("out");
    let r = convert(&[d.join("a"), d.join("b")], &out, &Table::new());
    let got: Vec<(String, String)> = result(&out).into_iter().map(|(c, _, t)| (c, t)).collect();
    assert_eq!(got, [("10".into(), "b-club-10".into()), ("11".into(), "a-club-11".into())]);
    assert_eq!((r.duplicates, r.bad_ids), (1, 1));
}

#[test]
fn loose_files_only_count_outside_packs_with_a_config() {
    let d = tmp("loose");
    put(&d.join("pack/my stadiums/1489.png"), "sporting");
    put(&d.join("pack/my stadiums/readme.txt"), "not a photo");
    put(&d.join("pack/stadium_insides/config.xml"), &config(&[("images/603", "graphics/pictures/stadium/603/stadium")]));
    put(&d.join("pack/stadium_insides/images/603.png"), "villa");
    put(&d.join("pack/stadium_insides/images/1100.png"), "not listed: must not become club 1100");
    let out = d.join("out");
    let r = convert(&[d.join("pack")], &out, &load_table(TABLE));
    assert_eq!(ids(&out), ["603", "1489", "2000104563"]);
    assert_eq!((r.loose_files, r.from_stadium), (1, 2));
}

#[test]
fn an_update_pack_listed_first_wins_and_the_complete_pack_fills_the_rest() {
    let d = tmp("update");
    let cfg = config(&[("images/603", "graphics/pictures/stadium/603/stadium"), ("images/1211", "graphics/pictures/stadium/1211/stadium")]);
    put(&d.join("update/stadium_insides/config.xml"), &cfg);
    put(&d.join("update/stadium_insides/images/1211.jpg"), "new-olimpico");
    put(&d.join("complete/stadium_insides/config.xml"), &cfg);
    put(&d.join("complete/stadium_insides/images/1211.jpg"), "old-olimpico");
    put(&d.join("complete/stadium_insides/images/603.jpg"), "villa");
    let out = d.join("out");
    let r = convert(&[d.join("update"), d.join("complete")], &out, &load_table(TABLE));
    let got: Vec<(String, String)> = result(&out).into_iter().map(|(c, _, t)| (c, t)).collect();
    assert_eq!(got, [
        ("603".into(), "villa".into()),
        ("1100".into(), "new-olimpico".into()),
        ("1140".into(), "new-olimpico".into()),
        ("2000104563".into(), "villa".into()),
    ]);
    assert_eq!(r.stadium_no_photo, 0);
}

#[test]
fn file_names_dont_matter_and_case_and_backslashes_are_forgiven() {
    let d = tmp("names");
    put(&d.join("pack/My Grounds/config.xml"), &config(&[
        ("photos/san siro night", "graphics/pictures/stadium/1205/stadium"),
        ("photos\\olimpico", "Graphics/Pictures/Stadium/1211/Stadium"),
        ("PHOTOS/Braga-Pedreira", " pictures\\stadium\\741568\\stadium "),
    ]));
    put(&d.join("pack/My Grounds/photos/san siro night.png"), "san siro");
    put(&d.join("pack/My Grounds/photos/olimpico.JPG"), "olimpico");
    put(&d.join("pack/My Grounds/Photos/braga-pedreira.png"), "braga");
    let out = d.join("out");
    convert(&[d.join("pack")], &out, &load_table(TABLE));
    let got: Vec<(String, String)> = result(&out).into_iter().map(|(c, _, t)| (c, t)).collect();
    assert_eq!(got, [
        ("1099".into(), "san siro".into()),
        ("1100".into(), "olimpico".into()),
        ("1135".into(), "san siro".into()),
        ("1140".into(), "olimpico".into()),
        ("1488".into(), "braga".into()),
    ]);
    assert!(out.join("stadium_1100.jpg").is_file()); // extension lowercased
}

#[test]
fn never_overwrites_another_packs_config_but_reruns_its_own() {
    let d = tmp("guard");
    put(&d.join("pack/config.xml"), &config(&[("a", "graphics/pictures/club/1/stadium")]));
    put(&d.join("pack/a.png"), "one");
    let foreign = d.join("foreign");
    put(&foreign.join("config.xml"), "<record><list id=\"maps\"/></record>");
    let err = run(&[d.join("pack")], &foreign, &Table::new(), &mut |_, _| {}, &mut |_| {}).unwrap_err();
    assert!(err.contains("another pack"));

    let out = d.join("out");
    put(&out.join("stadium_999.png"), "stale");
    convert(&[d.join("pack")], &out, &Table::new());
    assert!(!out.join("stadium_999.png").exists());
    put(&out.join("CREDITS.txt"), "written by 1.0"); // a rerun over an older version's folder tidies it
    convert(&[d.join("pack")], &out, &Table::new());
    assert!(!out.join("CREDITS.txt").exists());
    convert(&[d.join("pack")], &out, &Table::new()); // its own config: fine
    assert_eq!(ids(&out), ["1"]);
}

#[test]
fn the_pack_being_written_is_not_read() {
    let d = tmp("self");
    put(&d.join("graphics/pack/config.xml"), &config(&[("a", "graphics/pictures/club/7/stadium")]));
    put(&d.join("graphics/pack/a.png"), "seven");
    let out = d.join("graphics/Stadium Pack");
    convert(&[d.join("graphics")], &out, &Table::new());
    let r = convert(&[d.join("graphics")], &out, &Table::new()); // its own folder is inside the source
    assert_eq!((r.configs, r.clubs), (1, 1));
}

#[test]
fn table_csv_rows() {
    // as written, and as a spreadsheet saves it again: a byte order mark, ";" in some languages, quotes, spaces
    let t = load_table("\u{feff}stadium_id,club_id,same_spot\n1,2,\n1,3\n1,4,yes\n1,2,\n5,\n6,x,\n,7,\n7;8;\n\"7\"; 9 ;Yes\n\n");
    assert_eq!(t.len(), 2);
    assert_eq!(t["1"], ["2", "3", "~4"]);
    assert_eq!(t["7"], ["8", "~9"]);
}

#[test]
fn a_pack_inside_a_stadium_folder_given_with_forward_slashes_keeps_its_config_rule() {
    // the C# prototype lost track of configured folders when the path used "/": sortitoutsi's images/<stadium id>.png
    // then became club ids (wrong grounds). The parent folder's name contains "stadium", so the loose rule is tempting.
    let d = tmp("slashes").join("my stadium packs");
    sortitoutsi(&d.join("pack"));
    let src = PathBuf::from(d.join("pack").to_string_lossy().replace('\\', "/"));
    let out = d.join("out");
    let r = convert(&[src], &out, &load_table(TABLE));
    assert_eq!((r.loose_files, r.clubs), (0, 6));
}
