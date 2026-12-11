//! Windows: put the dictz icon into `dictz.exe`, so Explorer, the taskbar and
//! Alt+Tab show it (`dictz.ico` is rendered by `packaging/icons/make_icons.py`).
//! A failure only warns: the program works without the icon.
//!
//! Windows also gets a 16 MB main-thread stack (0.3.3): the default 1 MB
//! overflowed in the debug build (`dictz.exe --selftest` in CI) once the
//! command line grew; Linux and macOS start with 8 MB already.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=dictz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:16777216"),
            Ok("gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,16777216"),
            _ => {}
        }
    }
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
