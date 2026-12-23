//! Everything that touches libobs. Scenes and sources are only used on OBS's UI thread (`on_ui`).

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_longlong, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use crate::tipgg::Widget;

/// The setting that names the TipGG widget a Browser Source shows, so a renamed source is still found.
const WIDGET_ID: &CStr = c"tipgg_widget_id";
const DOCK_ID: &str = "tipggpanel";

/// Signatures from libobs and frontend/api of OBS 33.0.3. Every type is opaque to the plugin.
mod sys {
    use super::*;

    pub type Ptr = *mut c_void;

    // raw-dylib: Windows needs no OBS import library to build.
    #[cfg_attr(windows, link(name = "obs", kind = "raw-dylib"))]
    unsafe extern "C" {
        pub fn blog(level: c_int, format: *const c_char, ...);
        pub fn obs_get_locale() -> *const c_char;
        pub fn obs_queue_task(kind: c_int, task: extern "C" fn(Ptr), param: Ptr, wait: bool);
        pub fn obs_enum_sources(each: extern "C" fn(Ptr, Ptr) -> bool, param: Ptr);
        pub fn obs_source_create(
            id: *const c_char,
            name: *const c_char,
            settings: Ptr,
            hotkeys: Ptr,
        ) -> Ptr;
        pub fn obs_source_get_ref(source: Ptr) -> Ptr;
        pub fn obs_source_release(source: Ptr);
        pub fn obs_source_get_name(source: Ptr) -> *const c_char;
        pub fn obs_source_get_unversioned_id(source: Ptr) -> *const c_char;
        pub fn obs_source_get_settings(source: Ptr) -> Ptr;
        pub fn obs_source_update(source: Ptr, settings: Ptr);
        pub fn obs_source_properties(source: Ptr) -> Ptr;
        pub fn obs_properties_get(properties: Ptr, name: *const c_char) -> Ptr;
        pub fn obs_properties_destroy(properties: Ptr);
        pub fn obs_property_button_clicked(property: Ptr, object: Ptr) -> bool;
        pub fn obs_scene_from_source(source: Ptr) -> Ptr;
        pub fn obs_scene_add(scene: Ptr, source: Ptr) -> Ptr;
        pub fn obs_scene_find_source_recursive(scene: Ptr, name: *const c_char) -> Ptr;
        pub fn obs_sceneitem_visible(item: Ptr) -> bool;
        pub fn obs_sceneitem_set_visible(item: Ptr, visible: bool) -> bool;
        pub fn obs_data_create() -> Ptr;
        pub fn obs_data_release(data: Ptr);
        pub fn obs_data_get_string(data: Ptr, name: *const c_char) -> *const c_char;
        pub fn obs_data_set_string(data: Ptr, name: *const c_char, value: *const c_char);
        pub fn obs_data_set_int(data: Ptr, name: *const c_char, value: c_longlong);
        pub fn config_get_string(
            config: Ptr,
            section: *const c_char,
            name: *const c_char,
        ) -> *const c_char;
        pub fn config_set_string(
            config: Ptr,
            section: *const c_char,
            name: *const c_char,
            value: *const c_char,
        );
        pub fn config_remove_value(
            config: Ptr,
            section: *const c_char,
            name: *const c_char,
        ) -> bool;
        pub fn config_save(config: Ptr) -> c_int;
    }

    #[cfg_attr(windows, link(name = "obs-frontend-api", kind = "raw-dylib"))]
    unsafe extern "C" {
        pub fn obs_frontend_get_user_config() -> Ptr;
        pub fn obs_frontend_get_current_scene() -> Ptr;
        pub fn obs_frontend_add_event_callback(callback: extern "C" fn(c_int, Ptr), param: Ptr);
    }
}

fn c(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// A string libobs owns, copied. Null reads as "".
fn text(pointer: *const c_char) -> String {
    if pointer.is_null() {
        return String::new();
    }
    // SAFETY: libobs returns NUL-terminated strings that live until the object they came from changes.
    unsafe { CStr::from_ptr(pointer) }
        .to_string_lossy()
        .into_owned()
}

/// Never pass a token: OBS logs get shared.
pub fn log(message: &str) {
    const LOG_INFO: c_int = 300;
    // SAFETY: a "%s" format with one NUL-terminated argument.
    unsafe { sys::blog(LOG_INFO, c"[tipgg] %s".as_ptr(), c(message).as_ptr()) }
}

pub fn locale() -> String {
    // SAFETY: no arguments; the result is copied.
    text(unsafe { sys::obs_get_locale() })
}

#[derive(Clone, Copy)]
pub enum Event {
    Loaded,
    SceneCollectionChanged,
    Exit,
}

/// Set once OBS starts to shut down: its UI thread takes no more work from then on.
static EXITING: AtomicBool = AtomicBool::new(false);

/// Calls `handler` on the UI thread. Called once, at load.
pub fn on_frontend_events(handler: fn(Event)) {
    static HANDLER: std::sync::OnceLock<fn(Event)> = std::sync::OnceLock::new();
    extern "C" fn callback(event: c_int, _: sys::Ptr) {
        // `enum obs_frontend_event`; the values are part of OBS's stable plugin ABI.
        let event = match event {
            13 => Event::SceneCollectionChanged,
            17 => {
                EXITING.store(true, Ordering::Relaxed);
                Event::Exit
            }
            26 => Event::Loaded,
            _ => return,
        };
        if let Some(handler) = HANDLER.get() {
            let _ = std::panic::catch_unwind(|| handler(event));
        }
    }
    let _ = HANDLER.set(handler);
    // SAFETY: the callback is a static function and OBS never unloads the plugin.
    unsafe { sys::obs_frontend_add_event_callback(callback, std::ptr::null_mut()) }
}

/// Runs `work` on OBS's UI thread and waits for it. `None` when OBS is shutting down.
pub fn on_ui<R: Send>(work: impl FnOnce() -> R + Send) -> Option<R> {
    struct Job<F, R>(Option<F>, Option<R>);
    extern "C" fn run<R, F: FnOnce() -> R>(param: sys::Ptr) {
        // SAFETY: `param` is the job below, which outlives this call because the caller waits.
        let job = unsafe { &mut *param.cast::<Job<F, R>>() };
        if let Some(work) = job.0.take() {
            // A panic must not unwind into OBS.
            job.1 = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).ok();
        }
    }
    fn runner<R, F: FnOnce() -> R>(_: &Job<F, R>) -> extern "C" fn(sys::Ptr) {
        run::<R, F>
    }
    const OBS_TASK_UI: c_int = 0;
    if EXITING.load(Ordering::Relaxed) {
        return None;
    }
    let mut job = Job(Some(work), None);
    let run = runner(&job);
    // SAFETY: with `wait`, OBS returns only after the task ran, so the job stays valid and is not shared.
    unsafe { sys::obs_queue_task(OBS_TASK_UI, run, (&raw mut job).cast(), true) };
    job.1
}

/// A counted reference to a source, released on drop.
struct Source(sys::Ptr);

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: the reference is ours.
        unsafe { sys::obs_source_release(self.0) }
    }
}

/// A settings object, released on drop.
struct Settings(sys::Ptr);

impl Drop for Settings {
    fn drop(&mut self) {
        // SAFETY: the reference is ours.
        unsafe { sys::obs_data_release(self.0) }
    }
}

impl Settings {
    fn new() -> Self {
        // SAFETY: no arguments.
        Self(unsafe { sys::obs_data_create() })
    }

    fn string(&self, key: &CStr) -> String {
        // SAFETY: valid object and key; the result is copied.
        text(unsafe { sys::obs_data_get_string(self.0, key.as_ptr()) })
    }

    fn set(self, key: &CStr, value: &str) -> Self {
        // SAFETY: valid object and strings; libobs copies the value.
        unsafe { sys::obs_data_set_string(self.0, key.as_ptr(), c(value).as_ptr()) };
        self
    }

    fn set_int(self, key: &CStr, value: u32) -> Self {
        // SAFETY: valid object and key.
        unsafe { sys::obs_data_set_int(self.0, key.as_ptr(), value.into()) };
        self
    }
}

impl Source {
    fn settings(&self) -> Settings {
        // SAFETY: a valid source; the returned reference is ours.
        Settings(unsafe { sys::obs_source_get_settings(self.0) })
    }

    /// The TipGG widget this source shows, "" for any other source.
    fn widget_id(&self) -> String {
        // SAFETY: a valid source; the result is copied.
        if text(unsafe { sys::obs_source_get_unversioned_id(self.0) }) != "browser_source" {
            return String::new();
        }
        self.settings().string(WIDGET_ID)
    }

    /// The source's item in `scene`, groups included; null when it is not there.
    fn item_in(&self, scene: &Source) -> sys::Ptr {
        // SAFETY: valid sources; a scene's source always has a scene.
        unsafe {
            let scene = sys::obs_scene_from_source(scene.0);
            sys::obs_scene_find_source_recursive(scene, sys::obs_source_get_name(self.0))
        }
    }
}

fn current_scene() -> Option<Source> {
    // SAFETY: on the UI thread; the returned reference is ours.
    let scene = unsafe { sys::obs_frontend_get_current_scene() };
    (!scene.is_null()).then_some(Source(scene))
}

/// Every source that shows a TipGG widget, by widget ID.
fn widget_sources() -> HashMap<String, Source> {
    extern "C" fn each(found: sys::Ptr, source: sys::Ptr) -> bool {
        // SAFETY: `found` is the vector below; `source` is valid during the call, and gets its own reference.
        unsafe {
            let source = sys::obs_source_get_ref(source);
            if !source.is_null() {
                (*found.cast::<Vec<Source>>()).push(Source(source));
            }
        }
        true
    }
    let mut found: Vec<Source> = Vec::new();
    // SAFETY: the callback only runs during this call.
    unsafe { sys::obs_enum_sources(each, (&raw mut found).cast()) };
    found
        .into_iter()
        .map(|source| (source.widget_id(), source))
        .filter(|(id, _)| !id.is_empty())
        .collect()
}

/// Where a widget is in OBS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placement {
    /// Not in the current scene.
    Absent,
    Hidden,
    Visible,
}

/// The current scene's name and each widget's place in it.
pub fn placements() -> Option<(String, HashMap<String, Placement>)> {
    on_ui(|| {
        let scene = current_scene()?;
        // SAFETY: a valid source; the result is copied.
        let name = text(unsafe { sys::obs_source_get_name(scene.0) });
        let places = widget_sources().into_iter().map(|(id, source)| {
            let item = source.item_in(&scene);
            let place = if item.is_null() {
                Placement::Absent
            // SAFETY: a valid item of the scene held above.
            } else if unsafe { sys::obs_sceneitem_visible(item) } {
                Placement::Visible
            } else {
                Placement::Hidden
            };
            (id, place)
        });
        Some((name, places.collect()))
    })
    .flatten()
}

/// Gives every TipGG source its widget's current link, then adds the `wanted` widgets to the current scene. A widget
/// that already has a source is never duplicated. False when something is wanted and there is no scene.
pub fn place(widgets: &[Widget], wanted: impl Fn(&Widget) -> bool + Sync) -> bool {
    on_ui(|| {
        let mut sources = widget_sources();
        let scene = current_scene();
        let mut placed = true;
        for widget in widgets {
            let Some(page) = widget.page() else { continue };
            let source = sources.remove(&widget.id);
            if let Some(source) = &source
                && source.settings().string(c"url") != page
            {
                let change = Settings::new().set(c"url", &page);
                // SAFETY: valid objects; the update merges into the source's settings.
                unsafe { sys::obs_source_update(source.0, change.0) };
                log(&format!("updated the link of {}", widget.kind));
            }
            if !wanted(widget) {
                continue;
            }
            let Some(scene) = &scene else {
                placed = false;
                continue;
            };
            let source = source.unwrap_or_else(|| create(widget, &page));
            if source.item_in(scene).is_null() {
                // SAFETY: valid scene and source; the scene takes its own reference.
                unsafe { sys::obs_scene_add(sys::obs_scene_from_source(scene.0), source.0) };
            }
        }
        placed
    })
    .unwrap_or(false)
}

fn create(widget: &Widget, page: &str) -> Source {
    let settings = Settings::new()
        .set(c"url", page)
        .set_int(c"width", widget.frame.width)
        .set_int(c"height", widget.frame.height)
        .set(WIDGET_ID, &widget.id);
    let name = c(&format!("TipGG {}", title(&widget.kind)));
    // SAFETY: valid strings and settings; the returned reference is ours. OBS makes the name unique.
    Source(unsafe {
        sys::obs_source_create(
            c"browser_source".as_ptr(),
            name.as_ptr(),
            settings.0,
            std::ptr::null_mut(),
        )
    })
}

/// `tip_alert` as `Tip Alert`.
fn title(kind: &str) -> String {
    if kind == "qr" {
        return "QR".into();
    }
    let word = |word: &str| {
        let mut letters = word.chars();
        letters.next().map_or(String::new(), |first| {
            first.to_uppercase().chain(letters).collect()
        })
    };
    kind.split('_').map(word).collect::<Vec<_>>().join(" ")
}

/// Shows or hides a widget in the current scene.
pub fn set_visible(widget_id: &str, visible: bool) {
    on_ui(|| {
        if let (Some(source), Some(scene)) = (widget_sources().remove(widget_id), current_scene()) {
            let item = source.item_in(&scene);
            if !item.is_null() {
                // SAFETY: a valid item of the scene held above.
                unsafe { sys::obs_sceneitem_set_visible(item, visible) };
            }
        }
    });
}

/// Reloads a widget's page, for an overlay that froze: the Browser Source's own refresh button.
pub fn reload(widget_id: &str) {
    on_ui(|| {
        if let Some(source) = widget_sources().remove(widget_id) {
            // SAFETY: a valid source; the properties are ours to destroy.
            unsafe {
                let properties = sys::obs_source_properties(source.0);
                let button = sys::obs_properties_get(properties, c"refreshnocache".as_ptr());
                if !button.is_null() {
                    sys::obs_property_button_clicked(button, source.0);
                }
                sys::obs_properties_destroy(properties);
            }
        }
    });
}

/// A value of the plugin's section in OBS's user config. The device token lives here and not in the scene
/// collection, which streamers export and share.
pub fn setting(key: &CStr) -> Option<String> {
    // SAFETY: the config lives as long as OBS and locks itself; the result is copied.
    let value = text(unsafe {
        sys::config_get_string(
            sys::obs_frontend_get_user_config(),
            c"TipGG".as_ptr(),
            key.as_ptr(),
        )
    });
    (!value.is_empty()).then_some(value)
}

pub fn set_setting(key: &CStr, value: Option<&str>) {
    // SAFETY: as in `setting`; the config copies the value.
    unsafe {
        let config = sys::obs_frontend_get_user_config();
        match value {
            Some(value) => {
                sys::config_set_string(config, c"TipGG".as_ptr(), key.as_ptr(), c(value).as_ptr())
            }
            None => {
                sys::config_remove_value(config, c"TipGG".as_ptr(), key.as_ptr());
            }
        }
        sys::config_save(config);
    }
}

/// Lists the panel among OBS's custom browser docks, which OBS creates right after loading the plugins. The address
/// changes on every start (port and key), so the entry is rewritten; OBS remembers the dock's place by its title.
pub fn register_dock(url: &str) {
    const SECTION: &CStr = c"BasicWindow";
    const DOCKS: &CStr = c"ExtraBrowserDocks";
    // SAFETY: as in `setting`.
    unsafe {
        let config = sys::obs_frontend_get_user_config();
        match with_dock(
            &text(sys::config_get_string(
                config,
                SECTION.as_ptr(),
                DOCKS.as_ptr(),
            )),
            url,
        ) {
            Some(docks) => {
                sys::config_set_string(
                    config,
                    SECTION.as_ptr(),
                    DOCKS.as_ptr(),
                    c(&docks).as_ptr(),
                );
                sys::config_save(config);
            }
            None => {
                log("OBS's list of browser docks is not readable; the TipGG panel was not added")
            }
        }
    }
}

/// OBS's dock list with the panel's entry added or replaced. `None` when the list is not what OBS writes: the
/// streamer's own docks are in it, so it is left alone.
fn with_dock(docks: &str, url: &str) -> Option<String> {
    let mut docks: Vec<Value> = if docks.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(docks).ok()?
    };
    let entry = json!({ "title": "TipGG", "url": url, "uuid": DOCK_ID });
    match docks.iter_mut().find(|dock| dock["uuid"] == DOCK_ID) {
        Some(dock) => *dock = entry,
        None => docks.push(entry),
    }
    serde_json::to_string(&docks).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_joins_the_streamers_docks_once() {
        let own = r#"[{"title":"Chat","url":"https://a.co","uuid":"1"}]"#;
        let first = with_dock(own, "http://127.0.0.1:1/#a").unwrap();
        let second: Vec<Value> =
            serde_json::from_str(&with_dock(&first, "http://127.0.0.1:2/#b").unwrap()).unwrap();
        assert_eq!(second.len(), 2);
        assert_eq!(second[0]["title"], "Chat");
        assert_eq!(second[1]["url"], "http://127.0.0.1:2/#b");
        assert!(with_dock("", "u").is_some());
        assert_eq!(with_dock("not json", "u"), None);
    }

    #[test]
    fn sources_are_named_after_the_widget() {
        assert_eq!(title("tip_alert"), "Tip Alert");
        assert_eq!(title("qr"), "QR");
        assert_eq!(title("leaderboard"), "Leaderboard");
    }
}
