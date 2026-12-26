//! Installs and removes the UE4SS scripts: front and back in turn, and the picture sets in turn.
use crate::error::{Result, fail, write_failed};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const NAME: &str = "PillowRandomFlip";
const SOURCE: &str = include_str!("../assets/flip.lua");
const PICTURES: &str = "PillowRandomPicture";
const PICTURES_SOURCE: &str = include_str!("../assets/sets.lua");
const PHONE: &str = "PhonePictureSets";
const PHONE_SOURCE: &str = include_str!("../assets/phone.lua");
const MARK: &str = "0 --[[THICKNESS]]";

/// UE4SS mod folders of the game this mod is installed in (`PAYDAY3/Mods/<mod>` or below `PAYDAY3/Content`).
fn places(folder: &Path) -> Vec<PathBuf> {
    let content = folder.ancestors().find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("content")));
    let Some(game) = content.or(folder.parent()).and_then(Path::parent) else { return Vec::new() };
    ["Win64/ue4ss/Mods", "Win64/Mods", "WinGDK/ue4ss/Mods", "WinGDK/Mods"]
        .iter()
        .map(|p| game.join("Binaries").join(p))
        .filter(|p| p.is_dir())
        .collect()
}

fn files(mods: &Path, name: &str) -> [PathBuf; 2] {
    [mods.join(name).join("Scripts/main.lua"), mods.join(name).join("enabled.txt")]
}

/// `None` when UE4SS is not installed.
pub fn installed(folder: &Path) -> Option<bool> {
    let p = places(folder);
    (!p.is_empty()).then(|| p.iter().all(|m| files(m, NAME).iter().all(|f| f.is_file())))
}

/// Whether UE4SS is there. Unknown outside a game folder.
pub fn ready(folder: &Path) -> Option<bool> {
    folder.ancestors().any(|p| p.join("Binaries").is_dir()).then(|| !places(folder).is_empty())
}

pub fn check(folder: &Path) -> Result<()> {
    if places(folder).is_empty() {
        return fail(
            "UE4SS was not found in the game folder, so sides and picture sets cannot take turns. Use one picture set and turn those options off.",
        );
    }
    Ok(())
}

pub fn install(folder: &Path, thickness: f64) -> Result<()> {
    put(folder, NAME, &SOURCE.replace(MARK, &format!("{thickness:.3}")))
}
pub fn install_pictures(folder: &Path) -> Result<()> {
    put(folder, PICTURES, PICTURES_SOURCE)
}
pub fn install_phone(folder: &Path) -> Result<()> {
    put(folder, PHONE, PHONE_SOURCE)
}
pub fn remove_phone(folder: &Path) -> Result<()> {
    take(folder, PHONE)
}
pub fn remove(folder: &Path) -> Result<()> {
    take(folder, NAME)
}
pub fn remove_pictures(folder: &Path) -> Result<()> {
    take(folder, PICTURES)
}

fn put(folder: &Path, name: &str, text: &str) -> Result<()> {
    check(folder)?;
    for m in places(folder) {
        let [script, enabled] = files(&m, name);
        fs::create_dir_all(m.join(name).join("Scripts"))
            .and_then(|_| fs::write(script, text))
            .and_then(|_| fs::write(enabled, ""))
            .map_err(|e| write_failed(&e))?;
    }
    Ok(())
}

/// Deletes only the two files this tool wrote, and folders that are empty afterwards.
fn take(folder: &Path, name: &str) -> Result<()> {
    for m in places(folder) {
        for f in files(&m, name).iter().rev() {
            match fs::remove_file(f) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(write_failed(&e)),
                _ => {}
            }
        }
        for d in [m.join(name).join("Scripts"), m.join(name)] {
            let _ = fs::remove_dir(d); // fails, as wanted, when something else is inside
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn script_has_one_place_for_the_thickness() {
        assert_eq!(super::SOURCE.matches(super::MARK).count(), 1);
    }
}
