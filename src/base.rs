//! The built-in pillow mod: the BodyPillowLoot model with plain textures.
use crate::error::{Result, fail, read_failed, write_failed};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const TOC: &[u8] = include_bytes!("../assets/base/base.utoc");
const CAS: &[u8] = include_bytes!("../assets/base/base.ucas.z");
const PAK: &[u8] = include_bytes!("../assets/base/base.pak");
const PLUGIN: &[u8] = include_bytes!("../assets/base/BodyPillowLoot.uplugin");
const ICON: &[u8] = include_bytes!("../assets/icon128.png");

/// The pillow in its original shape. Every other shape is made from it.
pub fn files() -> Result<(Vec<u8>, Vec<u8>)> {
    let mut cas = Vec::new();
    flate2::read::ZlibDecoder::new(CAS).read_to_end(&mut cas).map_err(|e| read_failed(&e))?;
    Ok((TOC.to_vec(), cas))
}

/// Whether the mod loader is next to this mod. Unknown outside the game folder.
pub fn loader(folder: &Path) -> Option<bool> {
    let mods = folder.parent().filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("mods")))?;
    let list = fs::read_dir(mods).ok()?;
    Some(list.flatten().any(|d| d.path().join("PDML.uplugin").is_file()))
}

/// Puts the pillow into the game's mod folder. Never writes over a folder that exists.
pub fn install(game: &Path) -> Result<PathBuf> {
    let to = game.join("Mods").join("BodyPillowLoot");
    if to.exists() {
        return fail(format!("{} already exists. Move or delete it first.", to.display()));
    }
    let (toc, cas) = crate::pillow::new_files()?;
    let write = || {
        for platform in ["Windows", "WinGDK"] {
            let paks = to.join("Content").join("Paks").join(platform);
            fs::create_dir_all(&paks)?;
            for (kind, data) in [("pak", PAK), ("ucas", &cas), ("utoc", &toc)] {
                fs::write(paks.join(format!("BodyPillowLoot_P.{kind}")), data)?;
            }
        }
        fs::create_dir_all(to.join("Resources"))?;
        fs::write(to.join("Resources").join("Icon128.png"), ICON)?;
        // Written last: without this file the game ignores the folder.
        fs::write(to.join("BodyPillowLoot.uplugin"), PLUGIN)
    };
    write().map_err(|e| {
        let _ = fs::remove_dir_all(&to); // did not exist before this call
        write_failed(&e)
    })?;
    Ok(to)
}
