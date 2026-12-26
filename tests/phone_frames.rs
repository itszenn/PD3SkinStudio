//! Every frame count can be saved and read back.
use std::path::PathBuf;
use studio::phone::{CELL_H, CELL_W, Mod, install};

#[test]
fn many_frames_survive() {
    let dir: PathBuf = std::env::temp_dir().join(format!("pd3-frames-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let folder = install(&dir).unwrap();
    let m = Mod::open(&folder, &dir.join("backup")).unwrap();
    for frames in [96usize, 128, 64, 12] {
        // Each frame of each screen has its own grey value.
        let value = |s: usize, f: usize| (s * 60 + f * 50 / frames + 5) as u8;
        let screens = [0, 1, 2, 3].map(|s| Some((0..frames).map(|f| vec![value(s, f); CELL_W * CELL_H * 3]).collect()));
        for gloss in [true, false] {
            m.apply(&screens, 1.0, frames, gloss).unwrap();
            let state = m.state().unwrap();
            assert_eq!((state["frames"].as_u64(), state["gloss"].as_bool()), (Some(frames as u64), Some(gloss)));
        }
        let (counts, h, px) = m.sheet(0).unwrap();
        let (width, mut n) = (px.len() / h as usize / 3, 0);
        let across = width / CELL_W;
        for s in 0..4 {
            for k in 0..counts[s] as usize {
                let at = ((n / across * CELL_H + CELL_H / 2) * width + n % across * CELL_W + CELL_W / 2) * 3;
                // Frames with the same picture may be stored once, so only full lists are compared.
                if counts[s] as usize == frames {
                    assert!(
                        (px[at] as i32 - value(s, k) as i32).abs() <= 8,
                        "{frames} frames, screen {s}, frame {k}: {}",
                        px[at]
                    );
                }
                n += 1;
            }
            assert_eq!(counts[s] as usize, frames);
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
