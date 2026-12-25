//! The dictz engine as a C library; `dictz.h` describes it.

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Mutex;

use dictz::index::IndexStore;
use dictz::query::QueryManager;
use dictz::serve::Service;

/// An open dictionary list.
pub struct Dictz(Mutex<Service>);

unsafe fn text(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
}

fn give(s: Option<String>) -> *mut c_char {
    s.and_then(|s| CString::new(s.replace('\0', "")).ok())
        .map_or(std::ptr::null_mut(), CString::into_raw)
}

/// # Safety
/// `data_dir` is NULL or a zero-terminated string.
#[no_mangle]
pub unsafe extern "C" fn dictz_open(data_dir: *const c_char) -> *mut Dictz {
    let dir = text(data_dir).map_or_else(dictz::paths::user_data_dir, PathBuf::from);
    catch_unwind(|| {
        let index = IndexStore::open(&dir.join(dictz::paths::INDEX_DB)).ok()?;
        let mut qm = QueryManager::new(Some(index));
        qm.restore_from_index();
        let service = Service {
            qm,
            data_dir: Some(dir),
            cutoff: 60.0,
            forms: None,
        };
        Some(Box::into_raw(Box::new(Dictz(Mutex::new(service)))))
    })
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}

unsafe fn with<T>(d: *mut Dictz, f: impl FnOnce(&mut Service) -> Option<T>) -> Option<T> {
    let d = d.as_ref()?;
    let mut s = d.0.lock().unwrap_or_else(|e| e.into_inner());
    catch_unwind(AssertUnwindSafe(|| f(&mut s))).ok().flatten()
}

/// # Safety
/// `d` comes from [`dictz_open`], `file` is a zero-terminated string.
#[no_mangle]
pub unsafe extern "C" fn dictz_add(d: *mut Dictz, file: *const c_char) -> *mut c_char {
    let Some(file) = text(file) else {
        return std::ptr::null_mut();
    };
    give(with(d, |s| s.qm.add_dictionary(PathBuf::from(file), false).ok()))
}

/// # Safety
/// `d` comes from [`dictz_open`], `address` is a zero-terminated string.
#[no_mangle]
pub unsafe extern "C" fn dictz_get(d: *mut Dictz, address: *const c_char) -> *mut c_char {
    let Some(address) = text(address).filter(|a| a.starts_with("/api/")) else {
        return std::ptr::null_mut();
    };
    give(with(d, |s| {
        let (status, _, body) = s.answer(&address);
        (status == 200).then(|| String::from_utf8_lossy(&body).into_owned())
    }))
}

/// # Safety
/// `text` was given by this library and is freed once.
#[no_mangle]
pub unsafe extern "C" fn dictz_free(text: *mut c_char) {
    if !text.is_null() {
        drop(CString::from_raw(text));
    }
}

/// # Safety
/// `d` comes from [`dictz_open`] and is not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn dictz_close(d: *mut Dictz) {
    if !d.is_null() {
        drop(Box::from_raw(d));
    }
}

/// The version of the engine.
#[no_mangle]
pub extern "C" fn dictz_version() -> *const c_char {
    static V: std::sync::OnceLock<CString> = std::sync::OnceLock::new();
    V.get_or_init(|| CString::new(dictz::VERSION).unwrap_or_default())
        .as_ptr()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_c() {
        let dir = std::env::temp_dir().join(format!("dictz-capi-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let c = |s: &str| CString::new(s).unwrap();
        let sample = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/data/parity/sample.dsl"
        );
        unsafe {
            let d = dictz_open(c(dir.to_str().unwrap()).as_ptr());
            assert!(!d.is_null());
            let name = dictz_add(d, c(sample).as_ptr());
            assert_eq!(text(name).unwrap(), "dictz parity sample");
            dictz_free(name);
            let json = dictz_get(d, c("/api/lookup?q=apple").as_ptr());
            assert!(text(json).unwrap().contains("\"headword\":\"apple\""));
            dictz_free(json);
            assert!(dictz_get(d, c("/").as_ptr()).is_null());
            assert!(dictz_add(d, c("/no/such.dsl").as_ptr()).is_null());
            dictz_close(d);
            assert!(dictz_get(std::ptr::null_mut(), c("/api/dicts").as_ptr()).is_null());
            assert_eq!(text(dictz_version()).unwrap(), dictz::VERSION);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
