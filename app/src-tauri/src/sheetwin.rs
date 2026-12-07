//! The sheet in a window of its own - for a second screen on stage, where the lyrics and chords
//! stand large and nothing else.
//!
//! ```text
//!  main window                         host (this module)                    sheet window
//!  ───────────                         ──────────────────                    ────────────
//!  sheet changes  ── sheet_publish ──► keeps the newest copy (seq) ── looper://sheet ──► draws it
//!                                       sheet_current ◄──────────────────── on start: no empty page
//!  Shift+L / button / MIDI ──────────► open · focus · close
//!  "Sheet is in its own window"  ◄──── looper://sheet-window {open} ───────► (both)
//!  status (20/s, app.emit) ────────────────────────────────────────────────► position, NOW / NEXT
//! ```
//!
//! # Why the host holds the sheet
//!
//! The sheet the stage shows is put together in the main window (the loaded score, or the open
//! document's sheet while its sections match - `ui/src/sheet/liveSheet.ts`). The main window hands
//! every change to the host, which keeps the newest one. So a sheet window that opens - by key, by
//! button or by a MIDI pad, possibly while the main window is busy - asks once and draws the current
//! sheet at once, and later changes reach it as events addressed to it alone (`emit_to`). The
//! status, on the other hand, goes to every window anyway (`app.emit`).
//!
//! # Where the window was
//!
//! Position, size, the screen and whether it was full screen are kept in `<config>/sheet-window.json`
//! and used the next time the window opens. Geometry is kept in physical pixels together with the
//! screen's name: a screen that is no longer there (the projector stayed at the venue) is not
//! guessed at - the window opens on the main screen instead, centred, and not full screen, so it
//! never covers the main window by surprise. See [`placement`].

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::logfile::log;

/// The label of the window; its capability (`capabilities/sheet-window.json`) names it.
pub const LABEL: &str = "sheet";
/// The label of the app's own window (`tauri.conf.json`).
pub const MAIN_LABEL: &str = "main";
/// Event to the sheet window: the newest [`Published`] sheet.
pub const SHEET_EVENT: &str = "looper://sheet";
/// Event to every window: [`WindowState`], whenever the sheet window opens or closes.
pub const WINDOW_EVENT: &str = "looper://sheet-window";

const FILE: &str = "sheet-window.json";
/// The window's size on a screen it has never been on, in logical pixels.
const DEFAULT_SIZE: (f64, f64) = (1280.0, 800.0);
const MIN_SIZE: (f64, f64) = (480.0, 360.0);
/// At least this much of a restored window has to lie on its screen, in physical pixels.
const MIN_VISIBLE: i64 = 120;

/// Where the window was, in physical pixels of the desktop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// The screen's name as the system reports it; `None` when it had none.
    #[serde(default)]
    pub monitor: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub fullscreen: bool,
}

/// A screen, as far as the placement needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

impl Screen {
    fn of(m: &tauri::Monitor) -> Self {
        Self {
            name: m.name().cloned(),
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor(),
        }
    }

    /// How many pixels of a rectangle lie on this screen, per axis (both > 0 = visible).
    fn overlap(&self, x: i32, y: i32, w: u32, h: u32) -> (i64, i64) {
        let ox = (i64::from(x) + i64::from(w)).min(i64::from(self.x) + i64::from(self.width))
            - i64::from(x).max(i64::from(self.x));
        let oy = (i64::from(y) + i64::from(h)).min(i64::from(self.y) + i64::from(self.height))
            - i64::from(y).max(i64::from(self.y));
        (ox, oy)
    }

    #[cfg(test)]
    fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && i64::from(x) < i64::from(self.x) + i64::from(self.width)
            && i64::from(y) < i64::from(self.y) + i64::from(self.height)
    }
}

/// Where a window opens.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
}

/// Where the sheet window opens, from where it was and the screens there are now.
///
/// * The saved screen is there (by name) and the window lies on it far enough to be grabbed: as it
///   was, full screen included. Larger than the screen (its resolution went down) it is shrunk to
///   it.
/// * The saved screen is there, but the window is off it: same size, centred on it.
/// * The saved screen is gone, or nothing was saved: centred on the main screen (`main`, else the
///   first one), the saved size if it fits, else the default size - and never full screen.
pub fn placement(saved: Option<&Saved>, screens: &[Screen], main: Option<&Screen>) -> Option<Placement> {
    let main = main.or_else(|| screens.first())?;
    if let Some(s) = saved
        && let Some(screen) = screens.iter().find(|m| m.name.is_some() && m.name == s.monitor)
    {
        let width = s.width.clamp(1, screen.width.max(1));
        let height = s.height.clamp(1, screen.height.max(1));
        let (ox, oy) = screen.overlap(s.x, s.y, width, height);
        if ox >= MIN_VISIBLE.min(i64::from(width)) && oy >= MIN_VISIBLE.min(i64::from(height)) {
            return Some(Placement {
                x: s.x,
                y: s.y,
                width,
                height,
                fullscreen: s.fullscreen,
            });
        }
        let (x, y) = centred(screen, width, height);
        return Some(Placement {
            x,
            y,
            width,
            height,
            fullscreen: s.fullscreen,
        });
    }
    let (dw, dh) = (
        (DEFAULT_SIZE.0 * main.scale).round() as u32,
        (DEFAULT_SIZE.1 * main.scale).round() as u32,
    );
    let (width, height) = match saved {
        Some(s) if s.width <= main.width && s.height <= main.height => (s.width, s.height),
        _ => (dw.min(main.width), dh.min(main.height)),
    };
    let (x, y) = centred(main, width, height);
    Some(Placement {
        x,
        y,
        width,
        height,
        fullscreen: false,
    })
}

fn centred(screen: &Screen, width: u32, height: u32) -> (i32, i32) {
    let x = i64::from(screen.x) + (i64::from(screen.width) - i64::from(width)).max(0) / 2;
    let y = i64::from(screen.y) + (i64::from(screen.height) - i64::from(height)).max(0) / 2;
    (x as i32, y as i32)
}

/// The geometry to keep after the window moved or changed size. Full screen keeps the rectangle it
/// came from (that is where it goes back to) and only notes the flag and the screen.
pub fn remember(previous: Option<&Saved>, now: Saved) -> Saved {
    if now.fullscreen
        && let Some(p) = previous
    {
        return Saved {
            monitor: now.monitor.or_else(|| p.monitor.clone()),
            fullscreen: true,
            ..p.clone()
        };
    }
    now
}

pub fn load(dir: &Path) -> Option<Saved> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn store(dir: &Path, saved: &Saved) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(saved).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, dir.join(FILE)).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------------
// The sheet, handed from the main window to the sheet window
// ---------------------------------------------------------------------------------------------

/// The newest sheet: whatever the main window sent (sheet, sections, title - the host does not
/// look inside), numbered so the sheet window can tell the newer of an event and an answer apart.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Published {
    pub seq: u64,
    pub data: serde_json::Value,
}

/// Open or closed, to every window.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct WindowState {
    pub open: bool,
}

/// The module's state, managed by Tauri.
pub struct SheetWindow {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// Held while the window is being opened, so two quick presses open one window.
    opening: Mutex<()>,
}

struct Inner {
    sheet: Option<Published>,
    saved: Option<Saved>,
    dirty: bool,
}

impl SheetWindow {
    pub fn new(dir: PathBuf) -> Self {
        let saved = load(&dir);
        Self {
            dir,
            inner: Mutex::new(Inner {
                sheet: None,
                saved,
                dirty: false,
            }),
            opening: Mutex::new(()),
        }
    }

    /// Keep a new sheet; the copy with its number.
    pub fn publish(&self, data: serde_json::Value) -> Published {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let seq = inner.sheet.as_ref().map_or(1, |p| p.seq + 1);
        let published = Published { seq, data };
        inner.sheet = Some(published.clone());
        published
    }

    pub fn current(&self) -> Option<Published> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).sheet.clone()
    }

    fn saved(&self) -> Option<Saved> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).saved.clone()
    }

    fn note(&self, now: Saved) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let next = remember(inner.saved.as_ref(), now);
        if inner.saved.as_ref() != Some(&next) {
            inner.saved = Some(next);
            inner.dirty = true;
        }
    }

    /// Write the geometry if it changed since the last write.
    fn flush(&self) {
        let saved = {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !inner.dirty {
                return;
            }
            inner.dirty = false;
            inner.saved.clone()
        };
        if let Some(saved) = saved
            && let Err(e) = store(&self.dir, &saved)
        {
            log!("Sheet window: could not keep its place: {e}");
        }
    }
}

fn state(app: &AppHandle) -> Option<tauri::State<'_, SheetWindow>> {
    app.try_state::<SheetWindow>()
}

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn is_open(app: &AppHandle) -> bool {
    window(app).is_some()
}

/// Open the sheet window where it was last time, or bring it to the front if it is open.
pub fn open(app: &AppHandle) -> Result<(), String> {
    let Some(st) = state(app) else {
        return Err("The sheet window is not set up.".into());
    };
    let _guard = st.opening.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(w) = window(app) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let screens: Vec<Screen> = app
        .available_monitors()
        .map(|ms| ms.iter().map(Screen::of).collect())
        .unwrap_or_default();
    let main = app.primary_monitor().ok().flatten().map(|m| Screen::of(&m));
    let place = placement(st.saved().as_ref(), &screens, main.as_ref());

    let url = WebviewUrl::App("index.html?window=sheet".into());
    let w = WebviewWindowBuilder::new(app, LABEL, url)
        .title("Sheet - Henrys Looper")
        .inner_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .resizable(true)
        .visible(false)
        .build()
        .map_err(|e| format!("The sheet window did not open: {e}"))?;
    if let Some(p) = &place {
        let _ = w.set_position(PhysicalPosition::new(p.x, p.y));
        let _ = w.set_size(PhysicalSize::new(p.width, p.height));
    }
    let _ = w.show();
    if place.as_ref().is_some_and(|p| p.fullscreen) {
        let _ = w.set_fullscreen(true);
    }
    let _ = w.set_focus();
    let _ = app.emit(WINDOW_EVENT, WindowState { open: true });
    Ok(())
}

/// Close the sheet window; the sheet goes back into the main window.
pub fn close(app: &AppHandle) {
    if let Some(w) = window(app) {
        if let Some(st) = state(app) {
            capture(&st, &w.as_ref().window());
            st.flush();
        }
        let _ = w.destroy();
    }
}

/// Open when closed, close when open - the key and the MIDI pad.
pub fn toggle(app: &AppHandle) -> Result<(), String> {
    if is_open(app) {
        close(app);
        Ok(())
    } else {
        open(app)
    }
}

/// Full screen on or off (`None`: the other way round). Answers the new state.
pub fn fullscreen(app: &AppHandle, on: Option<bool>) -> Result<bool, String> {
    let w = window(app).ok_or("The sheet window is not open.")?;
    let now = w.is_fullscreen().map_err(|e| e.to_string())?;
    let next = on.unwrap_or(!now);
    if next != now {
        w.set_fullscreen(next).map_err(|e| e.to_string())?;
    }
    if let Some(st) = state(app) {
        let mut saved = st.saved().unwrap_or_else(|| Saved {
            monitor: None,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            fullscreen: next,
        });
        saved.fullscreen = next;
        if let Ok(Some(m)) = w.current_monitor() {
            saved.monitor = m.name().cloned();
        }
        let mut inner = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.saved.as_ref() != Some(&saved) {
            inner.saved = Some(saved);
            inner.dirty = true;
        }
    }
    Ok(next)
}

/// Bring the main window to the front.
pub fn focus_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN_LABEL) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// A new sheet from the main window: kept, and passed on to the sheet window if it is open.
pub fn publish(app: &AppHandle, data: serde_json::Value) {
    let Some(st) = state(app) else { return };
    let published = st.publish(data);
    if is_open(app) {
        let _ = app.emit_to(LABEL, SHEET_EVENT, published);
    }
}

/// On the way out (⌘Q with the sheet window open): keep where it was last seen.
pub fn flush_on_exit(app: &AppHandle) {
    if let Some(st) = state(app) {
        st.flush();
    }
}

pub fn current(app: &AppHandle) -> Option<Published> {
    state(app).and_then(|st| st.current())
}

/// The window's geometry right now, into memory.
fn capture(st: &SheetWindow, w: &Window) {
    let Ok(position) = w.outer_position() else { return };
    let Ok(size) = w.inner_size() else { return };
    let fullscreen = w.is_fullscreen().unwrap_or(false);
    let monitor = w.current_monitor().ok().flatten().and_then(|m| m.name().cloned());
    if size.width == 0 || size.height == 0 {
        return;
    }
    st.note(Saved {
        monitor,
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        fullscreen,
    });
}

/// Every window event of the app passes here (`main.rs`).
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    match window.label() {
        LABEL => {
            let Some(st) = state(app) else { return };
            match event {
                WindowEvent::Moved(_) | WindowEvent::Resized(_) => capture(&st, window),
                WindowEvent::CloseRequested { .. } => {
                    capture(&st, window);
                    st.flush();
                }
                WindowEvent::Destroyed => {
                    st.flush();
                    let _ = app.emit(WINDOW_EVENT, WindowState { open: false });
                }
                _ => {}
            }
        }
        // The app ends with its main window: a sheet window left alone would keep it running.
        MAIN_LABEL => {
            if matches!(event, WindowEvent::Destroyed) {
                close(app);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(name: &str, x: i32, y: i32, width: u32, height: u32, scale: f64) -> Screen {
        Screen {
            name: Some(name.into()),
            x,
            y,
            width,
            height,
            scale,
        }
    }

    fn laptop() -> Screen {
        screen("Built-in Display", 0, 0, 3024, 1964, 2.0)
    }

    fn projector() -> Screen {
        screen("Stage Projector", 3024, 0, 1920, 1080, 1.0)
    }

    fn on_projector(fullscreen: bool) -> Saved {
        Saved {
            monitor: Some("Stage Projector".into()),
            x: 3124,
            y: 40,
            width: 1600,
            height: 900,
            fullscreen,
        }
    }

    /// The second screen is there: the window comes back exactly where it was, full screen too.
    #[test]
    fn the_window_comes_back_where_it_was() {
        let screens = [laptop(), projector()];
        let p = placement(Some(&on_projector(true)), &screens, Some(&laptop())).expect("Platz");
        assert_eq!(
            p,
            Placement {
                x: 3124,
                y: 40,
                width: 1600,
                height: 900,
                fullscreen: true
            }
        );
    }

    /// The projector stayed at the venue: the main screen, centred, the size kept, no full screen.
    #[test]
    fn a_missing_screen_falls_back_to_the_main_screen() {
        let screens = [laptop()];
        let p = placement(Some(&on_projector(true)), &screens, Some(&laptop())).expect("Platz");
        assert_eq!(p.width, 1600);
        assert_eq!(p.height, 900);
        assert_eq!((p.x, p.y), ((3024 - 1600) / 2, (1964 - 900) / 2));
        assert!(!p.fullscreen, "nie ungefragt Vollbild ueber dem Hauptfenster");
    }

    /// Nothing saved yet: the default size in the main screen's pixels, centred on it.
    #[test]
    fn the_first_time_it_opens_centred_on_the_main_screen() {
        let screens = [projector(), laptop()];
        let p = placement(None, &screens, Some(&laptop())).expect("Platz");
        assert_eq!((p.width, p.height), (2560, 1600));
        assert_eq!((p.x, p.y), ((3024 - 2560) / 2, (1964 - 1600) / 2));
        assert!(!p.fullscreen);
        // Without a main screen the first one is used.
        let p = placement(None, &[projector()], None).expect("Platz");
        assert_eq!((p.width, p.height), (1280, 800));
        assert_eq!((p.x, p.y), (3024 + 320, 140));
        // Without any screen there is nothing to say.
        assert_eq!(placement(None, &[], None), None);
    }

    /// The screen is there but the window would be off it (resolution or arrangement changed):
    /// centred on that screen, and too large a window is shrunk to the screen.
    #[test]
    fn a_window_off_its_screen_is_brought_back_onto_it() {
        let screens = [laptop(), projector()];
        let off = Saved {
            x: 9000,
            y: 3000,
            ..on_projector(false)
        };
        let p = placement(Some(&off), &screens, Some(&laptop())).expect("Platz");
        assert_eq!((p.x, p.y), (3024 + 160, 90));
        let huge = Saved {
            width: 4000,
            height: 3000,
            x: 3024,
            y: 0,
            ..on_projector(false)
        };
        let p = placement(Some(&huge), &screens, Some(&laptop())).expect("Platz");
        assert_eq!((p.width, p.height), (1920, 1080));
        assert!(projector().contains_point(p.x, p.y));
    }

    /// A saved size larger than the fallback screen is not taken over there.
    #[test]
    fn a_saved_size_too_large_for_the_main_screen_is_not_used_there() {
        let small = screen("Small", 0, 0, 1280, 800, 1.0);
        let big = Saved {
            monitor: Some("Gone".into()),
            x: 0,
            y: 0,
            width: 1900,
            height: 1000,
            fullscreen: false,
        };
        let p = placement(Some(&big), &[small.clone()], Some(&small)).expect("Platz");
        assert_eq!((p.width, p.height), (1280, 800));
    }

    /// Full screen keeps the rectangle it came from; leaving it records the new one.
    #[test]
    fn full_screen_keeps_the_window_it_came_from() {
        let before = on_projector(false);
        let full = Saved {
            monitor: Some("Stage Projector".into()),
            x: 3024,
            y: 0,
            width: 1920,
            height: 1080,
            fullscreen: true,
        };
        let kept = remember(Some(&before), full.clone());
        assert_eq!(kept, Saved { fullscreen: true, ..before.clone() });
        // Without anything before, the full-screen rectangle is all there is.
        assert_eq!(remember(None, full.clone()), full);
        let moved = Saved {
            x: 3200,
            ..before.clone()
        };
        assert_eq!(remember(Some(&kept), moved.clone()), moved);
    }

    /// What is written is read back; a broken or missing file is "nothing saved".
    #[test]
    fn the_place_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("looper-sheetwin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), None);
        store(&dir, &on_projector(true)).expect("schreiben");
        assert_eq!(load(&dir), Some(on_projector(true)));
        let state = SheetWindow::new(dir.clone());
        assert_eq!(state.saved(), Some(on_projector(true)));
        std::fs::write(dir.join(FILE), "{ kaputt").expect("schreiben");
        assert_eq!(load(&dir), None);
        // An older file without the newer fields still reads.
        std::fs::write(dir.join(FILE), r#"{"x":1,"y":2,"width":800,"height":600}"#).expect("schreiben");
        assert_eq!(
            load(&dir),
            Some(Saved {
                monitor: None,
                x: 1,
                y: 2,
                width: 800,
                height: 600,
                fullscreen: false
            })
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every published sheet gets the next number; the newest is what a new window gets.
    #[test]
    fn the_newest_sheet_is_kept_with_its_number() {
        let dir = std::env::temp_dir().join(format!("looper-sheetwin-pub-{}", std::process::id()));
        let state = SheetWindow::new(dir);
        assert_eq!(state.current(), None);
        let a = state.publish(serde_json::json!({ "title": "A" }));
        let b = state.publish(serde_json::json!({ "title": "B" }));
        assert_eq!((a.seq, b.seq), (1, 2));
        assert_eq!(state.current(), Some(b));
        let json = serde_json::to_string(&state.current()).expect("json");
        assert_eq!(json, r#"{"seq":2,"data":{"title":"B"}}"#);
    }

    /// Moving the window marks it for writing once; the same geometry again does not.
    #[test]
    fn only_a_change_is_written() {
        let dir = std::env::temp_dir().join(format!("looper-sheetwin-dirty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = SheetWindow::new(dir.clone());
        state.note(on_projector(false));
        assert!(state.inner.lock().unwrap().dirty);
        state.flush();
        assert!(!state.inner.lock().unwrap().dirty);
        assert_eq!(load(&dir), Some(on_projector(false)));
        state.note(on_projector(false));
        assert!(!state.inner.lock().unwrap().dirty);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
