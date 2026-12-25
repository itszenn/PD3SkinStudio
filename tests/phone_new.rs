//! Compares the files we write with real ones that work in the game.
//! Set PD3_PHONE to the .utoc of an animated phone mod with 12 frames at speed 2.
use studio::{iostore::Store, phone_new, zen};

fn chunk(s: &Store, path: &str) -> Vec<u8> {
    let id = [&zen::wide(path).to_le_bytes()[..], &[0, 0, 0, 1]].concat();
    s.read((0..s.count).find(|i| s.id(*i) == id).expect(path), usize::MAX).unwrap()
}

#[test]
fn packages_are_the_same_as_cooked_ones() {
    let Some(real) = std::env::var_os("PD3_PHONE") else { return };
    let real = Store::load(real.as_ref()).unwrap();
    let (toc, cas) = phone_new::files();
    let own = Store::new(toc, cas).unwrap();
    let folder = "/Game/Environment/_Common/Interactable/MobilePhone_01/Component/";
    let screen = format!("{folder}MI_PlayerPhoneScreen");
    assert_eq!(chunk(&own, &screen), chunk(&real, &screen));
    let (mut a, mut b) = [&own, &real].map(|s| chunk(s, &format!("{folder}PGST_atlas"))).into();
    assert_eq!(a.len(), b.len());
    let head = u32::from_le_bytes(a[4..8].try_into().unwrap()) as usize;
    for d in [&mut a, &mut b] {
        d[head + 12..head + 28].fill(0); // the id of the picture
        let end = d.len() - 28;
        d[head + 113..end].fill(0); // the picture
    }
    assert!(a == b, "first difference at {:?}", a.iter().zip(&b).position(|(x, y)| x != y));
}

#[test]
fn every_chunk_is_found_by_its_hash() {
    let mut files = vec![phone_new::files()];
    if let Some(real) = std::env::var_os("PD3_PHONE") {
        let real = std::path::PathBuf::from(real);
        files.push((std::fs::read(&real).unwrap(), std::fs::read(real.with_extension("ucas")).unwrap()));
    }
    for (toc, cas) in files {
        let u = |at: usize| u32::from_le_bytes(toc[at..at + 4].try_into().unwrap()) as usize;
        let (count, seeds) = (u(24), u(84));
        let at = 144 + 22 * count;
        let seeds: Vec<i32> = (0..seeds).map(|i| u(at + 4 * i) as u32 as i32).collect();
        let s = Store::new(toc.clone(), cas).unwrap();
        for i in 0..count {
            // Unreal searches the list instead when the answer is outside the table.
            match zen::lookup(&seeds, count, s.id(i)) {
                Some(p) if p < count => assert_eq!(p, i),
                other => println!("chunk {i}: {other:?}"),
            }
        }
    }
}

/// Set PD3_PAK to the empty .pak of a mod that works in the game.
#[test]
fn empty_pak_is_like_a_cooked_one() {
    let Some(real) = std::env::var_os("PD3_PAK") else { return };
    let (mut own, mut real) = (zen::empty_pak(), std::fs::read(real).unwrap());
    assert_eq!(own.len(), real.len());
    for b in [&mut own, &mut real] {
        b[10..18].fill(0); // seed made from the file name
        b[159..179].fill(0); // hash of the index, which holds the seed
    }
    assert_eq!(own, real);
}
