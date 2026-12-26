//! A new pillow and a reset pillow start in the same shape.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use studio::pillow::{Change, Mod};
use studio::shape::Shape;

fn game(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pd3-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files(folder: &Path) -> Vec<Vec<u8>> {
    ["Windows", "WinGDK"]
        .iter()
        .flat_map(|p| {
            ["ucas", "utoc"].map(|k| std::fs::read(folder.join(format!("Content/Paks/{p}/BodyPillowLoot_P.{k}"))).unwrap())
        })
        .collect()
}

#[test]
fn new_and_reset_pillows_match() {
    let dir = game("default");
    let folder = studio::base::install(&dir).unwrap();
    let m = Mod::open(&folder, &dir.join("backup")).unwrap();
    let fresh = files(&folder);
    let state = m.state().unwrap();
    assert_eq!(state["shape"], json!({ "width": 1.3, "thickness": 0.7, "flat": 0.5 }));
    assert_eq!(state["isDefault"], Value::Bool(true));
    assert_eq!(state["canReset"], Value::Bool(true));
    assert!(state["scales"].as_object().unwrap().values().all(|v| v == 1.0), "{state}");
    let mesh = m.preview(Shape::START).unwrap();

    // The original shape is still there to choose, and going back gives the same bytes.
    let original = Change { shape: Some(Shape::default()), ..Change::default() };
    m.apply(&original).unwrap();
    assert_eq!(m.state().unwrap()["isDefault"], Value::Bool(false));
    assert_ne!(files(&folder), fresh);
    let start = Change { shape: Some(Shape::START), ..Change::default() };
    m.apply(&start).unwrap();
    assert_eq!(m.preview(Shape::START).unwrap(), mesh);
    assert_eq!(m.state().unwrap()["isDefault"], Value::Bool(true));

    m.reset().unwrap();
    assert_eq!(files(&folder), fresh);
    std::fs::remove_dir_all(&dir).unwrap();
}
