//! Several pictures in one pillow mod: writing, reading back, changing and removing them.
use std::fs;
use std::path::{Path, PathBuf};
use studio::pillow::{Change, Mod, Picture, SIZE, new_files};
use studio::shape::Shape;

const PAKS: &str = "Mods/BodyPillowLoot/Content/Paks/Windows/BodyPillowLoot_P.utoc";

fn fresh(name: &str, loader: bool) -> (PathBuf, Mod) {
    let game = std::env::temp_dir().join(format!("pillow_pictures_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&game);
    let toc = game.join(PAKS);
    fs::create_dir_all(toc.parent().unwrap()).unwrap();
    let files = new_files().unwrap();
    fs::write(&toc, files.0).unwrap();
    fs::write(toc.with_extension("ucas"), files.1).unwrap();
    if loader {
        fs::create_dir_all(game.join("Binaries/Win64/ue4ss/Mods")).unwrap();
    }
    let m = Mod::open(&game.join("Mods/BodyPillowLoot"), &game.join("backup")).unwrap();
    (game, m)
}
fn flat(c: [u8; 3]) -> Picture {
    Picture::New(c.repeat(SIZE * SIZE))
}
fn colour(m: &Mod, n: usize) -> [u8; 3] {
    m.image(n).unwrap()[..3].try_into().unwrap()
}
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) < 10)
}
fn pictures(list: Vec<Picture>) -> Change {
    Change { pictures: Some(list), ..Change::default() }
}
fn script(game: &Path) -> bool {
    game.join("Binaries/Win64/ue4ss/Mods/PillowRandomPicture/Scripts/main.lua").is_file()
}
const RED: [u8; 3] = [200, 30, 30];
const GREEN: [u8; 3] = [30, 180, 40];
const BLUE: [u8; 3] = [20, 40, 210];

#[test]
fn pictures_are_kept_moved_and_removed() {
    let (game, m) = fresh("list", true);
    m.apply(&pictures(vec![flat(RED), flat(GREEN), flat(BLUE)])).unwrap();
    assert_eq!(m.state().unwrap()["pictures"], 3);
    assert!(near(colour(&m, 0), RED) && near(colour(&m, 1), GREEN) && near(colour(&m, 2), BLUE));
    assert!(script(&game));

    // Shape and size still work, and leave the pictures alone.
    let shape = Shape { width: 1.5, thickness: 0.6, flat: 0.4 };
    m.apply(&Change {
        shape: Some(shape),
        scales: vec![("world".into(), 1.2)],
        stiff: vec![("world", true), ("worn", true)],
        ..Change::default()
    })
    .unwrap();
    let s = m.state().unwrap();
    assert_eq!((s["pictures"].as_u64(), s["scales"]["world"].as_f64(), s["rigid"].as_bool()), (Some(3), Some(1.2), Some(true)));
    assert_eq!(s["rigidWorn"], true);
    assert!(near(colour(&m, 2), BLUE));

    // One can bend again without the other.
    m.apply(&Change { stiff: vec![("world", false)], ..Change::default() }).unwrap();
    let s = m.state().unwrap();
    assert_eq!((s["rigid"].as_bool(), s["rigidWorn"].as_bool()), (Some(false), Some(true)));

    // Without the first one, and in another order.
    m.apply(&pictures(vec![Picture::Keep(2), Picture::Keep(1)])).unwrap();
    assert!(near(colour(&m, 0), BLUE) && near(colour(&m, 1), GREEN));

    m.apply(&pictures(vec![Picture::Keep(1)])).unwrap();
    assert_eq!(m.state().unwrap()["pictures"], 1);
    assert!(near(colour(&m, 0), GREEN) && !script(&game));
    m.apply(&Change { shape: Some(Shape::START), ..Change::default() }).unwrap();

    m.apply(&pictures(vec![Picture::Keep(0), flat(RED)])).unwrap();
    m.reset().unwrap();
    let toc = game.join(PAKS);
    let new = new_files().unwrap();
    assert!(fs::read(&toc).unwrap() == new.0 && fs::read(toc.with_extension("ucas")).unwrap() == new.1);
    assert!(!script(&game));
    let _ = fs::remove_dir_all(game);
}

#[test]
fn several_pictures_need_the_script_loader() {
    let (game, m) = fresh("loader", false);
    let before = fs::read(game.join(PAKS)).unwrap();
    assert!(m.apply(&pictures(vec![flat(RED), flat(BLUE)])).is_err());
    assert!(m.apply(&pictures(vec![])).is_err());
    assert!(m.apply(&pictures(vec![Picture::Keep(3)])).is_err());
    assert!(fs::read(game.join(PAKS)).unwrap() == before);
    m.apply(&pictures(vec![flat(RED)])).unwrap();
    let _ = fs::remove_dir_all(game);
}

#[test]
fn as_many_pictures_as_allowed() {
    let (game, m) = fresh("many", true);
    let most = m.state().unwrap()["most"].as_u64().unwrap() as usize;
    m.apply(&pictures((0..most).map(|n| flat([n as u8 * 20, 90, 90])).collect())).unwrap();
    assert!((0..most).all(|n| near(colour(&m, n), [n as u8 * 20, 90, 90])));
    assert!(m.apply(&pictures((0..=most).map(|_| flat(RED)).collect())).is_err());
    let _ = fs::remove_dir_all(game);
}

#[test]
fn a_carried_pillow_can_show_either_side() {
    let (game, m) = fresh("turned", true);
    let toc = game.join(PAKS);
    let first = fs::read(toc.with_extension("ucas")).unwrap().len();
    let side = |on| Change { random_worn: Some(on), ..Change::default() };

    // One picture is enough, and it stays as it was.
    let before = m.image(0).unwrap();
    m.apply(&side(true)).unwrap();
    let s = m.state().unwrap();
    assert_eq!((s["randomWorn"].as_bool(), s["pictures"].as_u64(), s["isDefault"].as_bool()), (Some(true), Some(1), Some(false)));
    assert!(script(&game) && m.image(0).unwrap() == before);
    assert!(fs::read(toc.with_extension("ucas")).unwrap().len() > first);

    // It stays on while pictures come and go, and with the most pictures.
    m.apply(&pictures(vec![flat(RED), flat(GREEN)])).unwrap();
    m.apply(&pictures((0..12).map(|n| Picture::Keep(n % 2)).collect())).unwrap();
    assert_eq!((m.state().unwrap()["randomWorn"].as_bool(), m.state().unwrap()["pictures"].as_u64()), (Some(true), Some(12)));
    assert!(near(colour(&m, 10), RED) && near(colour(&m, 11), GREEN));
    m.apply(&pictures(vec![Picture::Keep(1)])).unwrap();
    assert!(script(&game) && near(colour(&m, 0), GREEN));

    m.apply(&side(false)).unwrap();
    assert!(!script(&game) && m.state().unwrap()["randomWorn"] == false);
    m.apply(&side(true)).unwrap();
    m.reset().unwrap();
    assert!(!script(&game) && m.state().unwrap()["isDefault"] == true);
    fs::remove_dir_all(game).unwrap();
}
