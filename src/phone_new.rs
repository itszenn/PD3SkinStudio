//! The phone screen mod this tool makes: one picture atlas, and the settings that make the
//! material of "Animated phone Master" play it.
//!
//! More picture sets are more pairs of the same kind. The settings of each set have those of the next set as
//! their parent, and the last ones the material, so the game loads and keeps every set with the first one.
//! A set gives a value for everything it can inherit, so the parent does not show.
use crate::error::{Result, fail, write_failed};
use crate::iostore::{commit, pair};
use crate::zen::{Asset, Package, container, empty_pak, external, script, wide};
use std::path::{Path, PathBuf};

macro_rules! folder {
    ($name:literal) => {
        concat!("/Game/Environment/_Common/Interactable/MobilePhone_01/Component/", $name)
    };
}
const ATLAS: &str = folder!("PGST_atlas");
const SCREEN: &str = folder!("MI_PlayerPhoneScreen");
pub const MASTER: &str = folder!("MM_AnimatedPhone");

pub const FOLDER: &str = "PD3SkinStudio_Phone";
/// `_9_P` puts the mod above other phone mods, whose names end in `_P`.
const FILE: &str = "PD3SkinStudioPhone_9_P";
/// The smallest picture: 12 frames.
const SIZE: [u32; 2] = [2048, 3072];

/// Picture and settings of a set. A number at the end would be split from the name by the game, so it is a letter.
pub fn paths(set: usize) -> [String; 2] {
    let end = if set == 0 { String::new() } else { char::from(b'A' + set as u8).to_string() };
    [ATLAS, SCREEN].map(|p| format!("{p}{end}"))
}
pub fn short(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or_default()
}

pub fn id() -> u64 {
    wide(FILE)
}

pub fn atlas(set: usize) -> Vec<u8> {
    let [path, _] = paths(set);
    let unique = if set == 0 { FILE.to_string() } else { format!("{FILE}{set}") };
    let pixels = SIZE[0] as usize * SIZE[1] as usize / 2;
    let size = SIZE.map(u32::to_le_bytes).concat();
    let mut d = vec![4, 4, 0x16, 3]; // which properties follow
    d.extend(&size);
    d.extend(&blake3::hash(unique.as_bytes()).as_bytes()[..16]); // id of the picture
    d.extend([1, 0, 0, 0, 0, 5, 0, 5, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    d.extend((pixels as u64 + 76).to_le_bytes());
    d.extend([0; 16]);
    d.extend(&size);
    d.extend([1, 0, 0, 0, 8, 0, 0, 0]);
    d.extend(b"PF_DXT1\0");
    d.extend([0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]); // one mip
    let at = d.len();
    d.resize(at + pixels, 0);
    d.extend(&size);
    d.extend([1, 0, 0, 0]);
    d.extend([0; 12]);
    Package {
        names: &["None", "PF_DXT1", short(&path), &path],
        imports: &[script("/Script/Engine/Texture2D"), script("/Script/Engine"), script("/Script/Engine/Default__Texture2D")],
        class: 0,
        template: 2,
        flags: 3,
        needs: &[],
        packages: &[],
        objects: &[],
        bulk: Some((at as u64, pixels as u64)),
        cooked: 0x329,
    }
    .write(&d)
}

/// Reference to a setting of the material, by name number.
pub fn setting(name: u8) -> Vec<u8> {
    [&[0, 7, name, 0, 0, 0, 0, 0, 0, 0, 2][..], &[0xff; 4]].concat()
}

fn number(name: u8, value: f32, id: u128) -> Vec<u8> {
    let head: &[u8] = if value == 0.0 { &[0x80, 7, 2] } else { &[0, 7] };
    let value = if value == 0.0 { Vec::new() } else { value.to_le_bytes().to_vec() };
    [head, &setting(name), &value, &id.to_be_bytes()].concat()
}

/// The ids are those of the settings inside the material.
pub fn screen(set: usize, sets: usize) -> Vec<u8> {
    let [atlas, path] = paths(set);
    let parent = parent(set, sets);
    let mut d = vec![0x0a, 2, 7, 2, 2, 2, 5, 2, 8, 3]; // which properties follow
    d.extend((!1u32).to_le_bytes()); // parent: the material
    d.extend(6u32.to_le_bytes());
    d.extend(number(4, 2.0, 0x45fd76cc_e4f25d4e_ac0c1ce1_70f03c28));
    d.extend(number(2, 12.0, 0xa536c0e0_b400fe44_ba1f34c3_0ad2a526));
    d.extend(number(6, 3.0, 0x50d03b32_018cc64c_9245a211_56904f48));
    d.extend(number(1, 4.0, 0x56dfc292_b3edba4f_b5d13aa3_5bdc29fd));
    d.extend(number(5, 0.0, 0x9a618a4a_4cafd149_9e1cb889_90b2d482));
    d.extend([0x80, 7, 6]); // no value and no id
    d.extend(setting(3));
    d.extend([1, 0, 0, 0, 0, 7]);
    d.extend(setting(0));
    d.extend((!6u32).to_le_bytes()); // the atlas
    d.extend(0x66f905f4_78d0d44b_98d1d7b2_fa5f2ad7_u128.to_be_bytes());
    d.extend([0x18, 3]);
    d.extend(0.3333f32.to_le_bytes()); // mask clip value, the default
    d.extend([1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 3, 0, 0, 0, 0]);
    Package {
        names: &["Atlas", "Columns", "Frames", "RefractionDepthBias", "ReplaySpeed", "Roughtness", "Rows", short(&path), &path],
        imports: &[
            script("/Script/Engine/MaterialInstanceConstant"),
            external(1, 0),
            script("/Script/Engine/Default__MaterialInstanceConstant"),
            u64::MAX,
            u64::MAX,
            script("/Script/Engine"),
            external(0, 1),
        ],
        class: 0,
        template: 2,
        flags: 11,
        needs: &[1, 6],
        packages: &[&atlas, &parent],
        objects: &[short(&parent), short(&atlas)],
        bulk: None,
        cooked: 0x513,
    }
    .write(&d)
}

/// What the settings of a set are based on.
fn parent(set: usize, sets: usize) -> String {
    if set + 1 < sets { paths(set + 1)[1].clone() } else { MASTER.to_string() }
}

/// The mod with an empty picture.
pub fn files() -> (Vec<u8>, Vec<u8>) {
    pack(vec![(atlas(0), screen(0, 1))])
}

/// The mod with these pictures and settings, one pair for each set.
pub fn pack(sets: Vec<(Vec<u8>, Vec<u8>)>) -> (Vec<u8>, Vec<u8>) {
    let names: Vec<_> = (0..sets.len()).map(|n| (paths(n), parent(n, sets.len()))).collect();
    let mut assets = Vec::new();
    for (([atlas, screen], parent), (picture, settings)) in names.iter().zip(sets) {
        assets.push(Asset { path: atlas, uses: vec![], data: picture });
        assets.push(Asset { path: screen, uses: vec![atlas, parent], data: settings });
    }
    container(id(), &assets)
}

/// Where the mod is, or would be.
pub fn base(game: &Path) -> PathBuf {
    game.join("Content").join("Paks").join("~mods").join(FOLDER).join(FILE).with_extension("utoc")
}

/// Puts a finished mod into the game. Never writes over a folder that exists.
pub fn install(game: &Path, toc: Vec<u8>, cas: Vec<u8>) -> Result<PathBuf> {
    let base = base(game);
    let to = base.parent().map(Path::to_path_buf).unwrap_or_default();
    if to.exists() {
        return fail(format!("{} already exists. Move or delete it first.", to.display()));
    }
    std::fs::create_dir_all(&to).map_err(|e| write_failed(&e))?;
    let mut all = pair(&base, toc, cas).to_vec();
    all.push((base.with_extension("pak"), empty_pak()));
    commit(&all).inspect_err(|_| {
        let _ = std::fs::remove_dir(&to); // empty again after a failure
    })?;
    Ok(to)
}
