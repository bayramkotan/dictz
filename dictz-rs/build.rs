//! Windows: put the dictz icon into `dictz.exe`, so Explorer, the taskbar and
//! Alt+Tab show it (`dictz.ico` is rendered by `packaging/icons/make_icons.py`).
//! A failure only warns: the program works without the icon.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=dictz.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_FEATURE_GUI").is_ok()
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("dictz.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=the dictz icon was not put into dictz.exe: {e}");
        }
    }
}
