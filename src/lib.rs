//! TipGG for OBS Studio: a dock with the profile's live tips, and its widgets as Browser Sources.
//!
//! `panel` serves the dock's page to OBS's own browser, `session` keeps the TipGG account and its realtime
//! connection on a background thread, `tipgg` is the HTTP client, and `obs` is everything that touches libobs.

mod obs;
mod panel;
mod session;
mod tipgg;

use std::ffi::{c_char, c_void};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The state behind these locks is plain values, never left half-written, so a poisoned lock is still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `N` random bytes as hex.
fn random_hex<const N: usize>() -> Result<String, getrandom::Error> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_set_pointer(_module: *mut c_void) {}

/// The oldest OBS this runs on: 31.0 is the first with `obs_frontend_get_user_config`.
#[unsafe(no_mangle)]
pub extern "C" fn obs_module_ver() -> u32 {
    31 << 24
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_name() -> *const c_char {
    c"TipGG".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_description() -> *const c_char {
    c"Live tips and TipGG overlay widgets".as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn obs_module_load() -> bool {
    let started = std::panic::catch_unwind(|| {
        // OBS creates its browser docks after it has loaded the plugins, so the panel's entry must exist by now.
        match panel::start() {
            Ok(url) => obs::register_dock(&url),
            Err(error) => {
                obs::log(&format!("the panel could not start: {error}"));
                return false;
            }
        }
        obs::on_frontend_events(|event| match event {
            obs::Event::Loaded => session::start(),
            obs::Event::SceneCollectionChanged => session::relink(),
            obs::Event::Exit => session::stop(),
        });
        true
    });
    started.unwrap_or(false)
}
