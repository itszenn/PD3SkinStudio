#![windows_subsystem = "windows"]
//! The window: shows the page in WebView2 and passes its requests to the engine.
//! Nothing is sent over the network and no port is opened.
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use studio::error::err;
use studio::studio::{Dialogs, Reply, Studio, refuse};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, Window, WindowBuilder};
use wry::http::{Method, Request, Response};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

const ORIGIN: &str = "http://studio.localhost/";
const POLICY: &str =
    "default-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src blob:; connect-src 'self'; object-src 'none'";

/// Work for the main thread, where dialogs have to run.
type Job = Box<dyn FnOnce(&Window) + Send>;

struct Native(Mutex<EventLoopProxy<Job>>);

impl Native {
    fn ask(&self, dialog: impl FnOnce(rfd::FileDialog) -> Option<PathBuf> + Send + 'static) -> Option<PathBuf> {
        let (tx, rx) = mpsc::channel();
        let job: Job = Box::new(move |w| {
            let _ = tx.send(dialog(rfd::FileDialog::new().set_parent(w)));
        });
        self.0.lock().unwrap_or_else(PoisonError::into_inner).send_event(job).ok()?;
        rx.recv().ok().flatten()
    }
}

impl Dialogs for Native {
    fn folder(&self, title: &str, start: Option<&Path>) -> Option<PathBuf> {
        let (title, start) = (title.to_string(), start.map(Path::to_path_buf));
        self.ask(move |d| {
            let d = d.set_title(title);
            if let Some(s) = start { d.set_directory(s) } else { d }.pick_folder()
        })
    }
    fn save(&self, name: &str) -> Option<PathBuf> {
        let name = name.to_string();
        self.ask(move |d| d.set_file_name(name).add_filter("PNG picture", &["png"]).save_file())
    }
}

fn answer(studio: &Mutex<Studio>, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (uri, post) = (request.uri(), request.method() == Method::POST);
    // A failed request must not take the window down, or lock out the next one.
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        studio.lock().unwrap_or_else(PoisonError::into_inner).handle(post, uri.path(), uri.query().unwrap_or(""), request.body())
    }))
    .unwrap_or_else(|_| refuse(500, &err("Something went wrong inside the tool. The mod files were not changed.")));
    let Reply { status, kind, body } = r;
    Response::builder()
        .status(status)
        .header("Content-Type", kind)
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", POLICY)
        .body(Cow::Owned(body))
        .unwrap_or_default()
}

fn stop(text: String) -> ! {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("PD3 Skin Studio").set_description(text).show();
    std::process::exit(1)
}

fn folder(variable: &str) -> PathBuf {
    std::env::var_os(variable).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("PD3SkinStudio")
}

fn main() {
    let events = EventLoopBuilder::<Job>::with_user_event().build();
    let icon = image::load_from_memory(include_bytes!("../assets/icon256.png")).ok().and_then(|i| {
        let i = i.into_rgba8();
        let (w, h) = i.dimensions();
        Icon::from_rgba(i.into_raw(), w, h).ok()
    });
    let window = WindowBuilder::new()
        .with_title("PD3 Skin Studio")
        .with_inner_size(LogicalSize::new(1280.0, 850.0))
        .with_min_inner_size(LogicalSize::new(980.0, 680.0))
        .with_window_icon(icon)
        .with_background_color((21, 23, 28, 255))
        .build(&events)
        .unwrap_or_else(|e| stop(format!("The window could not be opened: {e}")));

    let dialogs = Native(Mutex::new(events.create_proxy()));
    // Backups live in the user's folder, so they stay when the tool or the mod is moved or replaced.
    let data = std::env::var_os("PD3_DATA").map(PathBuf::from).unwrap_or_else(|| folder("USERPROFILE"));
    let studio = Arc::new(Mutex::new(Studio::new(data, Box::new(dialogs))));
    let mut context = WebContext::new(Some(folder("LOCALAPPDATA").join("WebView")));
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_asynchronous_custom_protocol("studio".into(), move |_, request, responder| {
            let studio = studio.clone();
            std::thread::spawn(move || responder.respond(answer(&studio, &request)));
        })
        .with_navigation_handler(|url| url.starts_with(ORIGIN) || url.starts_with("studio://localhost"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_background_color((21, 23, 28, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_url("studio://localhost/")
        .build(&window);
    let view = view.unwrap_or_else(|e| {
        stop(format!(
            "The Microsoft Edge WebView2 Runtime is needed to show this tool. \
             Windows 11 has it; on Windows 10 install it from Microsoft and start the tool again.\n\n{e}"
        ))
    });

    events.run(move |event, _, flow| {
        let _ = &view; // lives as long as the window
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(job) => job(&window),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            _ => {}
        }
    });
}
