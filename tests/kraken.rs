//! Compares our decoder with an independent one on real mod files.
//! Set PD3_SAMPLES to a folder with .utoc/.ucas pairs; without it there is nothing to compare.
use std::path::PathBuf;
use studio::{iostore, kraken};

#[test]
fn matches_another_decoder() {
    let Some(folder) = std::env::var_os("PD3_SAMPLES").map(PathBuf::from) else { return };
    let (mut blocks, mut skipped) = (0, 0);
    for base in iostore::walk(&folder, 6, &|p| iostore::has_ext(p, "utoc")) {
        let Ok(s) = iostore::Store::load(&base) else { continue };
        for i in 0..s.count {
            let (first, last, _) = s.span(i);
            for b in (first..last).map(|k| s.block(k).unwrap()).filter(|b| b.method != 0) {
                let data = &s.cas[b.at..b.at + b.packed];
                let mut want = vec![0; b.raw];
                oozextract::Extractor::new().read_from_slice(data, &mut want).unwrap();
                match kraken::decompress(data, b.raw) {
                    Some(got) => assert!(got == want, "{base:?} chunk {i}"),
                    None => skipped += 1,
                }
                blocks += 1;
                // Damaged input must be refused or decoded to something, never panic.
                for at in (0..data.len()).step_by(data.len() / 12 + 1) {
                    let mut bad = data.to_vec();
                    bad[at] ^= 0x5a;
                    let _ = kraken::decompress(&bad, b.raw);
                    let _ = kraken::decompress(&data[..at], b.raw);
                }
            }
        }
    }
    println!("{blocks} blocks, {skipped} not supported");
    assert!(blocks > 0 && skipped == 0);
}
