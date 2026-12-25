//! Finds PAYDAY 3 in the Steam libraries.
use std::path::PathBuf;

/// `path` values of Steam's libraryfolders.vdf.
fn libraries(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|l| {
            let mut part = l.split('"').skip(1).step_by(2);
            (part.next()? == "path").then(|| part.next().map(|p| PathBuf::from(p.replace("\\\\", "\\"))))?
        })
        .collect()
}

#[cfg(windows)]
fn steam() -> Option<PathBuf> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok()?;
    key.get_value::<String, _>("SteamPath").ok().map(PathBuf::from)
}
#[cfg(not(windows))]
fn steam() -> Option<PathBuf> {
    None
}

/// `PAYDAY3/PAYDAY3` folders that exist.
pub fn games() -> Vec<PathBuf> {
    // For tests, and for games outside Steam: the inner PAYDAY3 folder.
    if let Some(game) = std::env::var_os("PD3_GAME") {
        return vec![game.into()];
    }
    let mut roots = vec![PathBuf::from("C:\\Program Files (x86)\\Steam")];
    roots.extend(steam());
    let mut all = roots.clone();
    for r in roots {
        all.extend(
            std::fs::read_to_string(r.join("steamapps").join("libraryfolders.vdf")).map(|t| libraries(&t)).unwrap_or_default(),
        );
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for lib in all {
        let game = lib.join("steamapps\\common\\PAYDAY3\\PAYDAY3");
        if game.is_dir() && !out.contains(&game) {
            out.push(game);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_library_paths() {
        let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Steam\"\n\t\t\"label\"\t\t\"path\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n";
        assert_eq!(super::libraries(text), [std::path::PathBuf::from("C:\\Steam"), "D:\\Games".into()]);
    }
}
