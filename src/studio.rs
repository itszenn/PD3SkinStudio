//! Answers the requests of the page: static files, and both editors under `/api`.
use crate::base;
use crate::error::{Error, Result, err, fail};
use crate::film::{self, Film};
use crate::phone::{self, CELL_H, CELL_W, Draft, Pick, SCREENS, SHEET};
use crate::phone_new;
use crate::pillow::{self, Change, Picture, SIZE};
use crate::shape::Shape;
use crate::{sets, steam};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const JSON: &str = "application/json";
const BINARY: &str = "application/octet-stream";
const PNG: &str = "image/png";

/// Native dialogs, so the engine does not depend on a window.
pub trait Dialogs: Send {
    fn folder(&self, title: &str, start: Option<&Path>) -> Option<PathBuf>;
    fn save(&self, name: &str) -> Option<PathBuf>;
}

pub struct Reply {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

fn ok(kind: &'static str, body: Vec<u8>) -> Result<Reply> {
    Ok(Reply { status: 200, kind, body })
}

fn say(value: Value) -> Result<Reply> {
    ok(JSON, value.to_string().into_bytes())
}

pub fn refuse(status: u16, e: &Error) -> Reply {
    Reply { status, kind: JSON, body: json!({ "error": e.0 }).to_string().into_bytes() }
}

pub struct Studio {
    data: PathBuf,
    settings: Value,
    dialogs: Box<dyn Dialogs>,
    pillow: Option<PathBuf>,
    phone: Option<PathBuf>,
    /// Edited phone sets on their way into the mod.
    drafts: Vec<Draft>,
    /// Moving pillow pictures on their way into the mod, and how many pages each has so far.
    films: Vec<(Film, usize)>,
    /// Rows of phone pictures for the next draft.
    rows: Vec<image::RgbImage>,
}

/// Most pages of a moving picture in one answer.
const PAGES: usize = 8;

fn png(px: &[u8], w: usize, h: usize, colour: ExtendedColorType) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Up)
        .write_image(px, w as u32, h as u32, colour)
        .map_err(|e| err(format!("Could not create the picture: {e}")))?;
    Ok(out)
}

fn bad_picture() -> Error {
    err("The picture could not be read.")
}

/// A PNG, or plain pixels: `RAW0`, width, height, RGB. The editors send many frames as pixels, because it is much faster.
fn picture(body: &[u8]) -> Result<image::RgbImage> {
    if let Some(rest) = body.strip_prefix(b"RAW0") {
        let (w, rest) = rest.split_first_chunk().ok_or_else(bad_picture)?;
        let (h, px) = rest.split_first_chunk().ok_or_else(bad_picture)?;
        let (w, h) = (u32::from_le_bytes(*w), u32::from_le_bytes(*h));
        if u64::from(w) * u64::from(h) * 3 != px.len() as u64 {
            return Err(bad_picture());
        }
        return image::RgbImage::from_raw(w, h, px.to_vec()).ok_or_else(bad_picture);
    }
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(body), image::ImageFormat::Png);
    r.no_limits();
    Ok(r.decode().map_err(|_| bad_picture())?.into_rgb8())
}

/// `list` has an entry for each picture: `k2` keeps number 2, `n5000` is a new PNG with 5000 bytes in `body`,
/// `f0` is the first of `films`, `s2:0.4` keeps the moving number 2 at another speed.
fn pillow_pictures(list: &str, mut body: &[u8], films: &[(Film, usize)]) -> Result<Vec<Picture>> {
    list.split(',')
        .map(|p| {
            let number = |t: &str| t.parse::<usize>().map_err(|_| bad_picture());
            if let Some(n) = p.strip_prefix('k') {
                return Ok(Picture::Keep(number(n)?));
            }
            if let Some(n) = p.strip_prefix('f') {
                let (film, pages) = films.get(number(n)?).ok_or_else(bad_picture)?;
                return if *pages == film.frames() { Ok(Picture::Film(film.clone())) } else { Err(bad_picture()) };
            }
            if let Some((n, speed)) = p.strip_prefix('s').and_then(|p| p.split_once(':')) {
                return Ok(Picture::Speed(number(n)?, speed.parse().map_err(|_| bad_picture())?));
            }
            let size = number(p.strip_prefix('n').ok_or_else(bad_picture)?)?;
            let (png, rest) = body.split_at_checked(size).ok_or_else(bad_picture)?;
            body = rest;
            Ok(Picture::New(pillow_picture(png)?))
        })
        .collect()
}

fn pillow_picture(body: &[u8]) -> Result<Vec<u8>> {
    let img = picture(body)?;
    if img.dimensions() != (SIZE as u32, SIZE as u32) { Err(bad_picture()) } else { Ok(img.into_raw()) }
}

/// `a=1&b=2` as pairs. Every value this app sends is plain ASCII, except commas and colons.
fn pairs(query: &str) -> Vec<(String, String)> {
    let plain = |s: &str| s.replace("%3A", ":").replace("%2C", ",");
    query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), plain(v))).collect()
}

/// Which picture set a request is about.
fn set_number(query: &str) -> Result<usize> {
    Ok(take(&mut numbers(query)?, "n").unwrap_or(0.0) as usize)
}

fn numbers(query: &str) -> Result<Vec<(String, f64)>> {
    let wrong = || err("A size or shape value is not valid.");
    pairs(query)
        .into_iter()
        .map(|(k, v)| v.parse().ok().filter(|v: &f64| v.is_finite()).map(|v| (k, v)).ok_or_else(wrong))
        .collect()
}

fn take(values: &mut Vec<(String, f64)>, key: &str) -> Option<f64> {
    values.iter().position(|v| v.0 == key).map(|i| values.remove(i).1)
}

fn take_shape(values: &mut Vec<(String, f64)>) -> Option<Shape> {
    let d = Shape::default();
    let [w, t, f] = ["width", "thickness", "flat"].map(|k| take(values, k));
    [w, t, f].iter().any(Option::is_some).then(|| Shape {
        width: w.unwrap_or(d.width),
        thickness: t.unwrap_or(d.thickness),
        flat: f.unwrap_or(d.flat),
    })
}

fn find_pillow() -> Option<PathBuf> {
    steam::games().iter().find_map(|g| pillow::locate(&g.join("Mods")))
}

/// Only the mod made by this tool. Mods of other people are changed only when the user picks one.
fn find_phone() -> Option<PathBuf> {
    steam::games().iter().map(|g| phone_new::base(g)).find(|p| p.is_file()).and_then(|p| Some(p.parent()?.to_path_buf()))
}

fn first_game() -> Result<PathBuf> {
    steam::games().into_iter().next().ok_or_else(|| err("PAYDAY 3 was not found in your Steam libraries."))
}

impl Studio {
    pub fn new(data: PathBuf, dialogs: Box<dyn Dialogs>) -> Studio {
        let settings: Value =
            fs::read(data.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({}));
        let settings = if settings.is_object() { settings } else { json!({}) };
        let saved = |k: &str| settings[k].as_str().map(PathBuf::from);
        let pillow = saved("pillow").filter(|p| pillow::locate(p).as_deref() == Some(p)).or_else(find_pillow);
        let phone = saved("phone").filter(|p| phone::locate(p).is_some()).or_else(find_phone);
        Studio { data, settings, dialogs, pillow, phone, drafts: Vec::new(), films: Vec::new(), rows: Vec::new() }
    }

    fn remember(&mut self, key: &str, value: &str) {
        self.settings[key] = json!(value);
        // Not worth an error: the choice still holds until the app closes.
        let _ =
            fs::create_dir_all(&self.data).and_then(|_| fs::write(self.data.join("settings.json"), self.settings.to_string()));
    }

    fn pillow(&self) -> Result<pillow::Mod> {
        match &self.pillow {
            Some(p) => pillow::Mod::open(p, &self.data.join("backup\\pillow")),
            None => fail("The BodyPillowLoot mod was not found."),
        }
    }

    fn phone(&self) -> Result<phone::Mod> {
        match &self.phone {
            Some(p) => phone::Mod::open(p, &self.data.join("backup\\phone")),
            None => fail("No animated phone screen mod was found."),
        }
    }

    /// `missing` tells the page to show how to install the mod instead of an editor.
    fn state(&self, editor: &str) -> Value {
        let (folder, state) = match editor {
            "pillow" => (&self.pillow, self.pillow().and_then(|m| m.state())),
            _ => (&self.phone, self.phone().and_then(|m| m.state())),
        };
        state.unwrap_or_else(
            |e| json!({ "folder": folder.as_ref().map(|p| p.display().to_string()), "error": e.0, "missing": true, "game": !steam::games().is_empty() }),
        )
    }

    pub fn handle(&mut self, post: bool, path: &str, query: &str, body: &[u8]) -> Reply {
        let answer = match path.strip_prefix("/api/") {
            Some(name) => self.api(post, name, query, body),
            None if !post => return Self::file(path),
            None => fail("Unknown request."),
        };
        answer.unwrap_or_else(|e| refuse(400, &e))
    }

    fn api(&mut self, post: bool, name: &str, query: &str, body: &[u8]) -> Result<Reply> {
        match (post, name) {
            (false, "pillow/state") => say(self.state("pillow")),
            (false, "phone/state") => say(self.state("phone")),
            (true, "pillow/search") => {
                self.pillow = find_pillow();
                say(self.state("pillow"))
            }
            (true, "phone/install") => {
                let folder = match find_phone() {
                    Some(made) => made, // go back to it
                    None => phone::install(&first_game()?)?,
                };
                self.remember("phone", &folder.display().to_string());
                self.phone = Some(folder);
                say(self.state("phone"))
            }
            (true, "pillow/folder" | "phone/folder") => self.choose(name.trim_end_matches("/folder")),

            (false, "pillow/texture") => {
                let n = take(&mut numbers(query)?, "n").unwrap_or(0.0) as usize;
                ok(PNG, png(&self.pillow()?.image(n)?, SIZE, SIZE, ExtendedColorType::Rgb8)?)
            }
            (false, "pillow/mesh") => {
                let shape = take_shape(&mut numbers(query)?).unwrap_or_default();
                if !shape.valid() {
                    return fail("The pillow shape is out of range.");
                }
                ok(BINARY, self.pillow()?.preview(shape)?)
            }
            // Pages lie side by side.
            (false, "pillow/pages") => {
                let mut q = numbers(query)?;
                let [n, from, to] = ["n", "from", "to"].map(|k| take(&mut q, k).unwrap_or(0.0) as usize);
                let (w, pages) = self.pillow()?.pages(n, from..to.min(from + PAGES))?;
                let all = w * pages.len();
                let mut px = vec![0; all * film::HEIGHT * 3];
                for (k, page) in pages.iter().enumerate() {
                    for (y, line) in page.chunks_exact(w * 3).enumerate() {
                        let at = (y * all + k * w) * 3;
                        px[at..at + w * 3].copy_from_slice(line);
                    }
                }
                ok(PNG, png(&px, all, film::HEIGHT, ExtendedColorType::Rgb8)?)
            }
            // Starts film number `n`. Number 0 starts a new list.
            (true, "pillow/film") => {
                let mut q = numbers(query)?;
                let mut get = |k| take(&mut q, k).ok_or_else(bad_picture);
                let (n, frames, speed) = (get("n")? as usize, get("frames")? as usize, get("speed")?);
                self.films.truncate(n);
                if self.films.len() != n || n > sets::MAX {
                    return Err(bad_picture());
                }
                let film = Film::new(frames, speed as f32)?;
                let width = film.width();
                self.films.push((film, 0));
                say(json!({ "width": width }))
            }
            // The next pages of the last film.
            (true, "pillow/page") => {
                let (film, done) = self.films.last_mut().ok_or_else(bad_picture)?;
                let (sheet, w) = (picture(body)?, film.width());
                let all = sheet.width() as usize;
                if all == 0 || all % w != 0 || sheet.height() as usize != film::HEIGHT {
                    return Err(bad_picture());
                }
                for k in 0..all / w {
                    let page: Vec<u8> = sheet.chunks_exact(all * 3).flat_map(|line| &line[k * w * 3..(k + 1) * w * 3]).copied().collect();
                    film.set_page(*done, &page)?;
                    *done += 1;
                }
                ok(JSON, b"{}".to_vec())
            }
            (true, "pillow/apply") => {
                let (list, rest): (Vec<_>, Vec<_>) = query.split('&').partition(|p| p.starts_with("pictures="));
                let films = std::mem::take(&mut self.films);
                let pictures = pairs(&list.join("&")).first().map(|p| pillow_pictures(&p.1, body, &films)).transpose()?;
                drop(films);
                let mut v = numbers(&rest.join("&"))?;
                let [rigid, worn, random, random_worn] =
                    ["rigid", "rigidWorn", "random", "randomWorn"].map(|k| take(&mut v, k).map(|x| x > 0.5));
                let stiff = [("world", rigid), ("worn", worn)].into_iter().filter_map(|(k, on)| Some((k, on?))).collect();
                let shape = take_shape(&mut v);
                self.pillow()?.apply(&Change { pictures, scales: v, shape, stiff, random, random_worn })?;
                say(self.state("pillow"))
            }
            (true, "pillow/install") => {
                self.pillow = Some(base::install(&first_game()?)?);
                say(self.state("pillow"))
            }
            (true, "pillow/reset") => {
                self.pillow()?.reset()?;
                say(self.state("pillow"))
            }
            (true, "pillow/export") => {
                pillow_picture(body)?;
                let path = self.dialogs.save("body-pillow.png");
                if let Some(p) = &path {
                    fs::write(p, body).map_err(|e| crate::error::write_failed(&e))?;
                }
                say(json!({ "saved": path.is_some() }))
            }

            (false, "phone/thumb") => {
                let px = self.phone()?.thumb(set_number(query)?)?;
                ok(PNG, png(&px, CELL_W, CELL_H, ExtendedColorType::Rgb8)?)
            }
            (false, "phone/sheet") => {
                let (counts, h, px) = self.phone()?.sheet(set_number(query)?)?;
                ok(BINARY, [&counts[..], &png(&px, SHEET * CELL_W, h, ExtendedColorType::Rgb8)?].concat())
            }
            (false, "phone/smudge") => {
                let px: Vec<u8> = phone::smudge()?.into_iter().flat_map(|a| [255, 255, 255, a]).collect();
                ok(PNG, png(&px, CELL_W, CELL_H, ExtendedColorType::Rgba8)?)
            }
            // Row `n` of the pictures of the next draft. Row 0 starts again.
            (true, "phone/row") => {
                let (n, row) = (set_number(query)?, picture(body)?);
                self.rows.truncate(n);
                if self.rows.len() != n || n >= SCREENS * phone::MAX_FRAMES / SHEET {
                    return Err(bad_picture());
                }
                self.rows.push(row);
                ok(JSON, b"{}".to_vec())
            }
            (true, "phone/draft") => self.draft_phone(query),
            (true, "phone/apply") => self.apply_phone(query),
            (true, "phone/reset") => {
                self.phone()?.reset()?;
                say(self.state("phone"))
            }
            _ => fail("Unknown request."),
        }
    }

    /// Puts the sets into the mod: `k0,d0,d1` keeps the first one and adds two drafts.
    fn apply_phone(&mut self, query: &str) -> Result<Reply> {
        let drafts = std::mem::take(&mut self.drafts);
        let list = pairs(query).into_iter().find(|p| p.0 == "sets").map(|p| p.1).ok_or_else(bad_picture)?;
        let pick = |t: &str| {
            let n = t.get(1..).and_then(|n| n.parse().ok()).ok_or_else(bad_picture)?;
            if t.starts_with('k') { Ok(Pick::Keep(n)) } else { Ok(Pick::Draft(n)) }
        };
        self.phone()?.commit(&list.split(',').map(pick).collect::<Result<Vec<_>>>()?, &drafts)?;
        say(self.state("phone"))
    }

    /// Makes one edited set of the rows sent before. Draft 0 starts a new list.
    fn draft_phone(&mut self, query: &str) -> Result<Reply> {
        let q = pairs(query);
        let get = |k: &str| q.iter().find(|p| p.0 == k).map(|p| p.1.as_str()).ok_or_else(bad_picture);
        let speed = get("speed")?.parse().map_err(|_| bad_picture())?;
        let frames = get("frames")?.parse().map_err(|_| bad_picture())?;
        let gloss = get("gloss")? == "1";
        let mut screens: [Option<Vec<Vec<u8>>>; SCREENS] = Default::default();
        let list = get("screens")?; // "1:24,3:1"
        if !list.is_empty() {
            let rows = std::mem::take(&mut self.rows);
            let mut n = 0;
            for part in list.split(',') {
                let (name, count) = part.split_once(':').ok_or_else(bad_picture)?;
                let name: usize = name.parse().map_err(|_| bad_picture())?;
                let count: usize = count.parse().map_err(|_| bad_picture())?;
                let slot = name.checked_sub(1).and_then(|i| screens.get_mut(i)).ok_or_else(bad_picture)?;
                let mut own = Vec::new();
                for _ in 0..count.min(phone::MAX_FRAMES) {
                    let (x, row) = ((n % SHEET * CELL_W) as u32, rows.get(n / SHEET).ok_or_else(bad_picture)?);
                    if x + CELL_W as u32 > row.width() || row.height() != CELL_H as u32 {
                        return Err(bad_picture());
                    }
                    own.push(image::imageops::crop_imm(row, x, 0, CELL_W as u32, CELL_H as u32).to_image().into_raw());
                    n += 1;
                }
                *slot = Some(own);
            }
        }
        let n: usize = get("draft")?.parse().map_err(|_| bad_picture())?;
        self.drafts.truncate(n);
        if self.drafts.len() != n {
            return Err(bad_picture());
        }
        let draft = self.phone()?.draft(get("from")?.parse().ok(), &screens, speed, frames, gloss)?;
        self.drafts.push(draft);
        ok(JSON, b"{}".to_vec())
    }

    fn choose(&mut self, editor: &str) -> Result<Reply> {
        let (now, title) = match editor {
            "pillow" => (&self.pillow, "Choose the BodyPillowLoot mod folder"),
            _ => (&self.phone, "Choose the phone screen mod folder"),
        };
        let start = now.clone().or_else(|| steam::games().first().cloned());
        let Some(picked) = self.dialogs.folder(title, start.as_deref()) else { return say(json!({ "cancelled": true })) };
        // Only a folder that works replaces the current one.
        let folder = if editor == "pillow" { pillow::locate(&picked) } else { Some(picked.clone()) }.unwrap_or(picked);
        if editor == "pillow" {
            pillow::Mod::open(&folder, &self.data.join("backup\\pillow"))?.state()?;
            self.pillow = Some(folder.clone());
        } else {
            phone::Mod::open(&folder, &self.data.join("backup\\phone"))?.state()?;
            self.phone = Some(folder.clone());
        }
        self.remember(editor, &folder.display().to_string());
        say(self.state(editor))
    }

    fn file(path: &str) -> Reply {
        const HTML: &str = "text/html; charset=utf-8";
        const CSS: &str = "text/css; charset=utf-8";
        const JS: &str = "text/javascript; charset=utf-8";
        const TEXT: &str = "text/plain; charset=utf-8";
        let (kind, text) = match path {
            "/" => (HTML, include_str!("../web/index.html")),
            "/pillow.html" => (HTML, include_str!("../web/pillow.html")),
            "/phone.html" => (HTML, include_str!("../web/phone.html")),
            "/style.css" => (CSS, include_str!("../web/style.css")),
            "/phone.css" => (CSS, include_str!("../web/phone.css")),
            "/common.js" => (JS, include_str!("../web/common.js")),
            "/originals.js" => (JS, include_str!("../web/originals.js")),
            "/film.css" => (CSS, include_str!("../web/film.css")),
            "/film.js" => (JS, include_str!("../web/film.js")),
            "/mp4.js" => (JS, include_str!("../web/mp4.js")),
            "/glass.js" => (JS, include_str!("../web/glass.js")),
            "/model.js" => (JS, include_str!("../web/model.js")),
            "/pillow.js" => (JS, include_str!("../web/pillow.js")),
            "/phone.js" => (JS, include_str!("../web/phone.js")),
            // The zip holds only the program, so the notices of the packages it uses have to be inside it.
            "/licenses.txt" => (TEXT, concat!(include_str!("../LICENSE"), "\n\n", include_str!("../THIRD-PARTY.txt"))),
            _ => return refuse(404, &err("Not found.")),
        };
        Reply { status: 200, kind, body: text.as_bytes().to_vec() }
    }
}
