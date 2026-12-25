//! Makes the built-in pillow mod from an original one: `make_base <original.utoc> <output folder>`.
//! Keeps the model and replaces every picture with one colour. The file is packed again,
//! so nothing of the old pictures stays behind.
use flate2::{Compression, write::ZlibEncoder};
use std::io::Write;
use studio::{bc1, iostore};

const COLOUR: [u8; 3] = [232, 227, 218];

/// Replaces the picture data that sits inside a texture asset (64 pixels and smaller).
fn clear_inline(asset: &mut [u8], block: &[u8]) {
    let mut sizes = Vec::new();
    for (n, s) in [1024u32, 512, 256, 128].into_iter().enumerate() {
        sizes.extend([s, s, 1, n as u32 + 1].map(u32::to_le_bytes).concat());
    }
    let mut at = iostore::find(asset, &sizes, 0).expect("mip table") + sizes.len();
    for s in [64usize, 32, 16, 8, 4, 2, 1] {
        let n = (s / 4).max(1).pow(2) * block.len();
        asset[at..at + n].copy_from_slice(&block.repeat(n / block.len()));
        at += n;
        assert_eq!(asset[at..at + 8], [s as u32, s as u32].map(u32::to_le_bytes).concat());
        at += 16;
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let store = iostore::Store::load(a[1].as_ref()).unwrap();
    let ids: Vec<Vec<u8>> = (0..store.count).map(|i| store.id(i).to_vec()).collect();
    let cleared = std::cell::Cell::new(0);
    let (toc, mut cas) = store
        .rebuild(|i| {
            let mut data = store.read(i, usize::MAX)?;
            // The four 1024-pixel textures: DXT1 (pillow) and DXT5 (bag). The rest hold no picture.
            let format =
                |d: &[u8]| [(&b"PF_DXT1"[..], 8), (b"PF_DXT5", 16)].into_iter().find(|f| iostore::find(d, f.0, 0).is_some());
            let asset = (0..store.count).find(|j| ids[*j][..8] == ids[i][..8] && ids[*j][11] == 1);
            // The container's own header belongs to no asset.
            let Some(asset) = asset else { return Ok(data) };
            if let Some((_, unit)) = format(&store.read(asset, usize::MAX)?) {
                let old =
                    store.read((0..store.count).find(|j| ids[*j][..8] == ids[i][..8] && ids[*j][11] == 2).unwrap(), 65536)?;
                let mut block = bc1::encode_rgb8(&COLOUR.repeat(16), 4, 4);
                if unit == 16 {
                    // Alpha is the roughness and is the same everywhere.
                    assert!(old.chunks_exact(16).all(|b| b[..8] == old[..8]));
                    block = [&old[..8], &block].concat();
                }
                cleared.set(cleared.get() + 1);
                if ids[i][11] == 2 {
                    data = block.repeat(data.len() / unit);
                } else {
                    clear_inline(&mut data, &block);
                }
            }
            Ok(data)
        })
        .unwrap();
    assert_eq!(cleared.get(), 8);
    // The same note the tool writes after a reset, so the pillow counts as unchanged.
    let note = br#"{"image":"plain"}"#;
    cas.extend(note);
    cas.extend((note.len() as u32).to_le_bytes());
    cas.extend(b"PillowSkinStudio");
    std::fs::write(format!("{}/base.utoc", a[2]), &toc).unwrap();
    let mut z = ZlibEncoder::new(Vec::new(), Compression::best());
    z.write_all(&cas).unwrap();
    let z = z.finish().unwrap();
    println!("{} bytes, {} packed", cas.len(), z.len());
    std::fs::write(format!("{}/base.ucas.z", a[2]), z).unwrap();
}
