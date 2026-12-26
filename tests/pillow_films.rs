//! Pillow pictures that move: next to still ones, in every place, and back to still ones.
use std::fs;
use std::path::{Path, PathBuf};
use studio::film::{Film, HEIGHT, coordinates};
use studio::iostore::{Store, find};
use studio::pillow::{Change, Mod, Picture, SIZE, new_files};
use studio::shape::Shape;
use studio::zen::{Open, chunk, wide};

const PAKS: &str = "Mods/BodyPillowLoot/Content/Paks/Windows/BodyPillowLoot_P.utoc";
const MASTER: &str = "/Game/Environment/_Common/Interactable/MobilePhone_01/Component/MM_AnimatedPhone";
const KIND: &str = "/Game/Gameplay/Player/Props/Moneybag_01/Component/MI_MoneyBag_PD3";
const MODELS: [&str; 3] = [
    "/Game/Gameplay/Player/Props/Moneybag_01/Meshes/SK_MoneyBag_01_World_PD3",
    "/Game/Gameplay/Player/Props/Moneybag_01/Meshes/SK_MoneyBag_01_PD3",
    "/Game/DLCs/00003-DLCHALLOW/Gameplay/Player/Props/Moneybag_01/Meshes/SK_MoneyBag_FP",
];

fn fresh(name: &str, loader: bool) -> (PathBuf, Mod) {
    let game = std::env::temp_dir().join(format!("pillow_films_{name}_{}", std::process::id()));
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
/// Page n has the colour (20 n, tint, 90).
fn film(frames: usize, tint: u8) -> Film {
    let mut f = Film::new(frames, 0.4).unwrap();
    for n in 0..3 {
        f.set_page(n, &[20 * n as u8, tint, 90].repeat(f.width() * HEIGHT)).unwrap();
    }
    f
}
fn pictures(list: Vec<Picture>) -> Change {
    Change { pictures: Some(list), ..Change::default() }
}
fn flat(c: [u8; 3]) -> Picture {
    Picture::New(c.repeat(SIZE * SIZE))
}
fn page(m: &Mod, n: usize, p: usize) -> [u8; 3] {
    m.pages(n, p..p + 1).unwrap().1[0][..3].try_into().unwrap()
}
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|i| a[i].abs_diff(b[i]) < 10)
}
struct Files(Store);
impl Files {
    fn new(game: &Path) -> Files {
        Files(Store::load(&game.join(PAKS)).unwrap())
    }
    fn get(&self, path: &str, kind: u8) -> Option<Vec<u8>> {
        let id = chunk(wide(path), kind);
        (0..self.0.count).find(|i| self.0.id(*i) == id).map(|i| self.0.read(i, usize::MAX).unwrap())
    }
    fn package(&self, path: &str) -> Open {
        Open::read(&self.get(path, 1).unwrap()).unwrap()
    }
    /// Both picture coordinates of the points of a model.
    fn coordinates(&self, model: &str) -> Vec<[f32; 4]> {
        let b = self.get(model, 1).unwrap();
        let at = find(&b, &[8u32, 2 * 7980].map(u32::to_le_bytes).concat(), 0).unwrap() + 8;
        let four = |v: &[u8]| std::array::from_fn(|k| f32::from_le_bytes(v[4 * k..4 * k + 4].try_into().unwrap()));
        b[at..at + 16 * 7980].chunks_exact(16).map(four).collect()
    }
}

#[test]
fn one_film_needs_no_script_loader() {
    let (game, m) = fresh("one", false);
    m.apply(&pictures(vec![Picture::Film(film(24, 200))])).unwrap();
    let s = m.state().unwrap();
    assert_eq!((s["pictures"].as_u64(), s["films"][0]["frames"].as_u64(), s["films"][0]["speed"].as_f64()), (Some(1), Some(24), Some(0.4)));
    assert_eq!((s["isDefault"].as_bool(), s["canReset"].as_bool(), s["master"].as_bool()), (Some(false), Some(true), None));
    assert!(near(page(&m, 0, 2), [40, 200, 90]));

    let f = Files::new(&game);
    let material = f.package("/BodyPillowLoot/Materials/M_BodyPillow");
    assert_eq!(material.packages, ["/BodyPillowLoot/Textures/T_BodyPillow", MASTER]);
    assert!(f.get("/BodyPillowLoot/Textures/T_BodyPillow", 2).is_none());
    // Nothing the game puts on a bag brings the old shader along.
    for kind in ["", "_Blue", "_Dye", "_Orange", "_Thermite", "_Yellow", "_Validated"] {
        assert!(f.get(&format!("{KIND}{kind}"), 1).unwrap().len() < 1000, "{kind}");
    }
    for model in MODELS {
        let points = f.coordinates(model);
        assert!(points.iter().all(|v| v[2..] == coordinates(v[0], v[1])), "{model}");
        assert!(points.iter().all(|v| v[2] <= 2.0 && v[3] <= 2.0), "{model}");
    }

    // Shape, size and speed change without the picture.
    let shape = Shape { width: 1.5, thickness: 0.6, flat: 0.4 };
    m.apply(&Change { shape: Some(shape), scales: vec![("worn".into(), 1.2)], stiff: vec![("world", true)], ..Change::default() }).unwrap();
    m.apply(&pictures(vec![Picture::Speed(0, 2.0)])).unwrap();
    let s = m.state().unwrap();
    assert_eq!((s["films"][0]["speed"].as_f64(), s["scales"]["worn"].as_f64(), s["rigid"].as_bool()), (Some(2.0), Some(1.2), Some(true)));
    assert!(near(page(&m, 0, 1), [20, 200, 90]));
    assert!(Files::new(&game).coordinates(MODELS[0]).iter().all(|v| v[2..] == coordinates(v[0], v[1])));

    // Back to a still picture: the normal packages are there again.
    m.apply(&pictures(vec![flat([200, 30, 30])])).unwrap();
    let f = Files::new(&game);
    assert_eq!(f.package("/BodyPillowLoot/Materials/M_BodyPillow").packages, ["/BodyPillowLoot/Textures/T_BodyPillow"]);
    assert!(f.get(&format!("{KIND}_Blue"), 1).unwrap().len() > 40_000);
    assert!(near(m.image(0).unwrap()[..3].try_into().unwrap(), [200, 30, 30]) && m.state().unwrap()["films"][0].is_null());

    m.apply(&pictures(vec![Picture::Film(film(12, 60))])).unwrap();
    m.reset().unwrap();
    let new = new_files().unwrap();
    let toc = game.join(PAKS);
    assert!(fs::read(&toc).unwrap() == new.0 && fs::read(toc.with_extension("ucas")).unwrap() == new.1);
    let _ = fs::remove_dir_all(game);
}

#[test]
fn films_and_still_pictures_mix() {
    let (game, m) = fresh("mix", true);
    let list = vec![flat([200, 30, 30]), Picture::Film(film(12, 200)), Picture::Film(film(128, 100))];
    m.apply(&Change { pictures: Some(list), random_worn: Some(true), ..Change::default() }).unwrap();
    let s = m.state().unwrap();
    assert!(s["films"][0].is_null() && s["films"][1]["frames"] == 12 && s["films"][2]["frames"] == 128 && s["randomWorn"] == true);
    assert!(near(page(&m, 1, 1), [20, 200, 90]) && near(page(&m, 2, 2), [40, 100, 90]));
    let f = Files::new(&game);
    assert!(f.get(&format!("{KIND}_Blue"), 1).unwrap().len() > 40_000); // the first one is still
    for name in ["C", "TurnedB", "TurnedC"] {
        assert_eq!(f.package(&format!("/BodyPillowLoot/Materials/M_BodyPillow{name}")).packages[1], MASTER);
    }

    // A film moves to the first place and back.
    let prints = |v: &serde_json::Value| v["prints"].as_array().unwrap().clone();
    let old = prints(&s);
    m.apply(&pictures(vec![Picture::Keep(2), Picture::Keep(0), Picture::Keep(1)])).unwrap();
    let s = m.state().unwrap();
    assert_eq!(prints(&s), [old[2].clone(), old[0].clone(), old[1].clone()]);
    assert!(s["films"][0]["frames"] == 128 && s["films"][1].is_null());
    m.apply(&pictures(vec![Picture::Keep(1), Picture::Keep(2), Picture::Keep(0)])).unwrap();
    assert_eq!(prints(&m.state().unwrap()), old);
    assert!(near(m.image(0).unwrap()[..3].try_into().unwrap(), [200, 30, 30]));

    assert!(m.apply(&pictures(vec![Picture::Speed(0, 1.0)])).is_err()); // not a film
    assert!(m.apply(&pictures(vec![Picture::Speed(1, 90.0)])).is_err());
    assert_eq!(prints(&m.state().unwrap()), old);
    let _ = fs::remove_dir_all(game);
}
