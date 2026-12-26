//! Several picture sets in one phone mod: adding, moving, editing and removing them.
use std::path::PathBuf;
use studio::phone::{CELL_H, CELL_W, Draft, Mod, Pick, SETS, install};

type Screens = [Option<Vec<Vec<u8>>>; 4];

fn grey(value: u8, frames: usize) -> Screens {
    std::array::from_fn(|s| {
        Some((0..frames).map(|f| vec![value + 10 * s as u8 + (f % 2) as u8 * 4; CELL_W * CELL_H * 3]).collect())
    })
}
fn first(m: &Mod, set: usize) -> u8 {
    m.thumb(set).unwrap()[0]
}
fn near(a: u8, b: u8) -> bool {
    a.abs_diff(b) <= 4
}

#[test]
fn sets_are_added_moved_and_removed() {
    let game: PathBuf = std::env::temp_dir().join(format!("pd3-phone-sets-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&game);
    std::fs::create_dir_all(&game).unwrap();
    let m = Mod::open(&install(&game).unwrap(), &game.join("backup")).unwrap();
    let sample = m.sheet(0).unwrap();
    let new = |v, frames, speed, gloss| m.draft(None, &grey(v, frames), speed, frames, gloss).unwrap();
    let state = |k: &str| m.state().unwrap()[k].clone();
    let script = game.join("Binaries/Win64/ue4ss/Mods/PhonePictureSets/Scripts/main.lua");

    // Without the script loader only one set is possible.
    assert!(m.commit(&[Pick::Keep(0), Pick::Draft(0)], &[new(60, 12, 1.0, false)]).is_err());
    std::fs::create_dir_all(game.join("Binaries/Win64/ue4ss/Mods")).unwrap();
    assert!(state("ue4ss") == true && state("most") == SETS);

    let drafts: [Draft; 2] = [new(60, 12, 1.5, false), new(150, 48, 0.7, true)];
    m.commit(&[Pick::Keep(0), Pick::Draft(0), Pick::Draft(1)], &drafts).unwrap();
    assert!(script.is_file());
    let sets = state("sets");
    assert_eq!(
        (sets[1]["frames"].as_u64(), sets[1]["speed"].as_f64(), sets[1]["gloss"].as_bool()),
        (Some(12), Some(1.5), Some(false))
    );
    assert_eq!(
        (sets[2]["frames"].as_u64(), sets[2]["speed"].as_f64(), sets[2]["gloss"].as_bool()),
        (Some(48), Some(0.7), Some(true))
    );
    assert!(m.sheet(0).unwrap() == sample && near(first(&m, 1), 60) && near(first(&m, 2), 150));

    // The first set can be edited without the others, and sets can move.
    m.apply(&grey(200, 24), 2.0, 24, false).unwrap();
    assert!(near(first(&m, 0), 200) && near(first(&m, 1), 60) && near(first(&m, 2), 150));
    let before = m.sheet(2).unwrap();
    m.commit(&[Pick::Keep(2), Pick::Keep(0)], &[]).unwrap();
    assert!(m.sheet(0).unwrap() == before && near(first(&m, 1), 200) && state("sets").as_array().unwrap().len() == 2);
    assert_eq!(state("frames"), 48);

    // One screen of the second set.
    let mut one: Screens = Default::default();
    one[0] = Some(vec![vec![90; CELL_W * CELL_H * 3]]);
    let d = m.draft(Some(1), &one, 2.0, 24, false).unwrap();
    m.commit(&[Pick::Keep(0), Pick::Draft(0)], &[d]).unwrap();
    assert!(near(first(&m, 1), 90) && m.sheet(1).unwrap().0 == [1, 24, 24, 24]);

    let many: Vec<_> = (0..=SETS).map(|_| Pick::Keep(0)).collect();
    assert!(m.commit(&many, &[]).is_err() && m.commit(&[], &[]).is_err() && m.commit(&[Pick::Keep(5)], &[]).is_err());
    m.commit(&many[1..], &[]).unwrap();
    assert_eq!(state("sets").as_array().unwrap().len(), SETS);

    m.reset().unwrap();
    assert!(!script.is_file() && m.sheet(0).unwrap() == sample && state("sets").as_array().unwrap().len() == 1);
    std::fs::remove_dir_all(&game).unwrap();
}
