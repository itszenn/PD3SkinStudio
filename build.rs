fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico").set("FileDescription", "PD3 Skin Studio").set("ProductName", "PD3 Skin Studio");
        r.compile().expect("Windows resources");
    }
}
