//! Installs and removes the UE4SS script that shows a random side of each thrown pillow.
use crate::error::{Result, fail, write_failed};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const NAME: &str = "PillowRandomFlip";
const SOURCE: &str = include_str!("../assets/flip.lua");
const MARK: &str = "0 --[[THICKNESS]]";

/// UE4SS mod folders of the game this mod is installed in (`PAYDAY3/Mods/<mod>`).
fn places(folder: &Path) -> Vec<PathBuf> {
    let Some(game) = folder.parent().and_then(Path::parent) else { return Vec::new() };
    ["Win64/ue4ss/Mods", "Win64/Mods", "WinGDK/ue4ss/Mods", "WinGDK/Mods"]
        .iter()
        .map(|p| game.join("Binaries").join(p))
        .filter(|p| p.is_dir())
        .collect()
}

fn files(mods: &Path) -> [PathBuf; 2] {
    [mods.join(NAME).join("Scripts/main.lua"), mods.join(NAME).join("enabled.txt")]
}

/// `None` when UE4SS is not installed.
pub fn installed(folder: &Path) -> Option<bool> {
    let p = places(folder);
    (!p.is_empty()).then(|| p.iter().all(|m| files(m).iter().all(|f| f.is_file())))
}

pub fn check(folder: &Path) -> Result<()> {
    if places(folder).is_empty() {
        return fail("UE4SS was not found in the game folder, so the random side option cannot be used.");
    }
    Ok(())
}

pub fn install(folder: &Path, thickness: f64) -> Result<()> {
    check(folder)?;
    let text = SOURCE.replace(MARK, &format!("{thickness:.3}"));
    for m in places(folder) {
        let [script, enabled] = files(&m);
        fs::create_dir_all(m.join(NAME).join("Scripts"))
            .and_then(|_| fs::write(script, &text))
            .and_then(|_| fs::write(enabled, ""))
            .map_err(|e| write_failed(&e))?;
    }
    Ok(())
}

/// Deletes only the two files this tool wrote, and folders that are empty afterwards.
pub fn remove(folder: &Path) -> Result<()> {
    for m in places(folder) {
        for f in files(&m).iter().rev() {
            match fs::remove_file(f) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(write_failed(&e)),
                _ => {}
            }
        }
        for d in [m.join(NAME).join("Scripts"), m.join(NAME)] {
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
