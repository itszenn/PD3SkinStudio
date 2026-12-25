//! Runs requests against the engine without a window, for tests:
//! `call <data> <folder to choose, or none> <METHOD> <path[?query]> [body file] [output file]`
use std::path::{Path, PathBuf};
use studio::studio::{Dialogs, Studio};

struct Fixed(PathBuf);
impl Dialogs for Fixed {
    fn folder(&self, _: &str, _: Option<&Path>) -> Option<PathBuf> {
        Some(self.0.clone())
    }
    fn save(&self, _: &str) -> Option<PathBuf> {
        None
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut s = Studio::new(a[0].clone().into(), Box::new(Fixed(a[1].clone().into())));
    let (path, query) = a[3].split_once('?').unwrap_or((&a[3], ""));
    let editor = path.split('/').nth(2).unwrap_or_default();
    let chosen = a[1] == "none" || s.handle(true, &format!("/api/{editor}/folder"), "", b"").status == 200;
    if !chosen {
        let r = s.handle(true, &format!("/api/{editor}/folder"), "", b"");
        println!("{} {}", r.status, String::from_utf8_lossy(&r.body));
        return;
    }
    let body = a.get(4).filter(|p| *p != "-").map(|p| std::fs::read(p).expect("body")).unwrap_or_default();
    let t = std::time::Instant::now();
    let r = s.handle(a[2] == "POST", path, query, &body);
    eprintln!("{:?}", t.elapsed());
    match a.get(5) {
        Some(out) => std::fs::write(out, &r.body).expect("output"),
        None => println!("{} {}", r.status, String::from_utf8_lossy(&r.body)),
    }
}
