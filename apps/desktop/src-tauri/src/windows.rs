//! The app's windows: each shows the documents of its tabs, and a tab can move to a
//! new window or another one. Rust makes every window, with the labels the capability allows
//! (`main` first, then `doc-<n>`), keeps track of the frontmost one, which the OS's open requests
//! go to, and hands a moved tab to its new window once that window's webview is ready.
//!
//! The tabs themselves (their order, the active one, each one's view) live in the webview: Rust
//! knows only which window owns each document (`DocumentRegistry`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use laminapdf_desktop_protocol::DocId;
use serde::{Deserialize, Serialize};
use tauri::window::Color;
use tauri::{AppHandle, Emitter as _, EventTarget, Manager as _, Position, Theme, WebviewUrl, WebviewWindowBuilder};

use crate::engine::{DocumentMeta, Engines};
use crate::prefs::{Palette, Preferences, Prefs, UiTheme};
use crate::{DesktopError, MAIN_WINDOW};

/// A tab moved to this window: its document, opened in this window's engine, and the view it
/// had. The event's name is repeated in `src/tabs/window-tabs.ts`.
pub(crate) const ARRIVED_EVENT: &str = "tab://arrived";
/// Show the tab of this document (the same file was opened again).
pub(crate) const ACTIVATE_EVENT: &str = "tab://activate";
/// A window opened, closed or changed its title: every window reads `window_list` again.
pub(crate) const CHANGED_EVENT: &str = "windows://changed";

/// The view a tab had (page, offset, zoom, rotation), as the webview saved it: Rust passes it
/// on to the tab's new window and never reads it.
pub(crate) type View = serde_json::Value;

/// What [`ARRIVED_EVENT`] carries.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Arrived {
    pub(crate) document: DocumentMeta,
    pub(crate) view: View,
}

/// Another window, for "Move tab to window ▸".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct WindowEntry {
    pub(crate) label: String,
    pub(crate) title: String,
}

/// Where a moved tab goes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", tag = "to", content = "label")]
pub(crate) enum MoveTo {
    /// A new window, made for it.
    NewWindow,
    /// An open window, by label.
    Window(String),
}

/// The windows' shared state.
#[derive(Debug, Default)]
pub(crate) struct Windows(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    /// The last number given to a `doc-<n>` window.
    last: u32,
    /// The windows by when they were last focused, the last one first: open requests go to the
    /// first, and a dragged tab's drop finds the window in front where windows overlap.
    focus: Vec<String>,
    /// Tabs moved to windows whose webview hasn't taken them yet.
    arriving: BTreeMap<String, Vec<Arrived>>,
    /// Windows whose webview has taken its arrivals: later ones are sent at once.
    ready: Vec<String>,
    /// The last OS light/dark theme observed before an explicit app override, used on Linux where
    /// `tao`'s `set_theme(None)` forces Light instead of restoring the portal's dark preference.
    os_theme: Option<Theme>,
}

impl Windows {
    fn state(&self) -> MutexGuard<'_, State> {
        // Labels and queues: nothing a panic could leave half-done.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records the latest OS light/dark theme seen from the platform.
    pub(crate) fn set_os_theme(&self, theme: Theme) {
        self.state().os_theme = Some(theme);
    }

    /// The latest OS light/dark theme observed from the platform, if any.
    pub(crate) fn os_theme(&self) -> Option<Theme> {
        self.state().os_theme
    }

    /// A label for a new window: `doc-1`, `doc-2`, … never reused.
    pub(crate) fn next_label(&self) -> String {
        let mut state = self.state();
        state.last += 1;
        format!("doc-{}", state.last)
    }

    /// New windows' numbers count on from `last` (the restored windows' highest).
    pub(crate) fn count_from(&self, last: u32) {
        let mut state = self.state();
        state.last = state.last.max(last);
    }

    /// `label` came to the front.
    pub(crate) fn focused(&self, label: &str) {
        let mut state = self.state();
        state.focus.retain(|focused| focused != label);
        state.focus.insert(0, label.to_owned());
    }

    /// `label` closed: it is no longer frontmost, and anything waiting for it is dropped.
    pub(crate) fn closed(&self, label: &str) {
        let mut state = self.state();
        state.focus.retain(|focused| focused != label);
        state.arriving.remove(label);
        state.ready.retain(|ready| ready != label);
    }

    /// The open window focused last; `None` before any was focused or once all closed.
    pub(crate) fn frontmost(&self) -> Option<String> {
        self.state().focus.first().cloned()
    }

    /// The windows focused so far, the one focused last first.
    pub(crate) fn front_to_back(&self) -> Vec<String> {
        self.state().focus.clone()
    }

    /// Queues `arrived` for `label` until its webview takes it (`None`), or hands it back to send
    /// now when that webview is ready. One lock covers the check and the push, as for open requests.
    fn offer(&self, label: &str, arrived: Arrived) -> Option<Arrived> {
        let mut state = self.state();
        if state.ready.iter().any(|ready| ready == label) {
            return Some(arrived);
        }
        state.arriving.entry(label.to_owned()).or_default().push(arrived);
        None
    }

    /// What arrived for `label` before its webview was ready; from now on arrivals go at once.
    fn take(&self, label: &str) -> Vec<Arrived> {
        let mut state = self.state();
        if !state.ready.iter().any(|ready| ready == label) {
            state.ready.push(label.to_owned());
        }
        state.arriving.remove(label).unwrap_or_default()
    }
}

/// The window the OS's open requests go to: the frontmost one, else the first open window, else a new
/// one (macOS keeps running with no windows).
pub(crate) fn target_window(app: &AppHandle) -> Result<String, DesktopError> {
    let windows = app.state::<Windows>();
    if let Some(label) = windows
        .frontmost()
        .filter(|label| app.get_webview_window(label).is_some())
    {
        return Ok(label);
    }
    if let Some(label) = app
        .webview_windows()
        .into_keys()
        .min_by_key(|label| window_order(label))
    {
        return Ok(label);
    }
    new_window(app, None)
}

/// Makes a window labelled `label`: the app's page, a title, a size that fits the screen, and its
/// top-left corner at `corner` when given.
pub(crate) fn build_window(app: &AppHandle, label: &str, corner: Option<Position>) -> Result<(), DesktopError> {
    let monitor = app.primary_monitor().ok().flatten();
    let (width, height) = crate::first_window_size(monitor);
    let Preferences { theme, palette, .. } = app.state::<Prefs>().get();
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::default())
        .title(title(None))
        .inner_size(width, height)
        .min_inner_size(640.0, 480.0);
    let builder = crate::chrome::overlay_title_bar(builder);
    // Only pass an explicit theme on build: leaving it unset lets GTK / macOS / Windows inherit
    // the OS's theme without `tao`'s Linux `SetTheme(None)` forcing Light mode.
    let builder = match theme.window_theme() {
        Some(explicit) => builder.theme(Some(explicit)),
        None => builder,
    };
    // The first window is centred; a tab dropped outside every window opens one where it was
    // dropped; other windows open where the OS cascades them.
    let builder = match corner {
        Some(Position::Logical(at)) => builder.position(at.x, at.y),
        None if label == MAIN_WINDOW => builder.center(),
        // The builder takes logical pixels at a scale it guesses before the window has a screen:
        // a physical corner is set once it has one, before it shows.
        _ => builder,
    };
    // Every window is built hidden and shows once it has the chosen theme (or the OS's) and its
    // ground colour, so a dark window never shows a white frame first.
    let window = builder.visible(false).build()?;
    if theme.window_theme().is_none()
        && let Ok(os_theme) = window.theme()
    {
        app.state::<Windows>().set_os_theme(os_theme);
    }
    paint_native_chrome(&window, theme, palette, None);
    let physical = corner.filter(|at| matches!(at, Position::Physical(_)));
    if let Some(at) = physical
        && let Err(error) = window.set_position(at)
    {
        tracing::warn!("could not place a new window under the cursor: {error}");
    }
    // A window that can't be placed still shows, where the OS put it: a hidden one would count as
    // a window ("Move tab to window ▸") that nobody can see.
    if let Err(error) = window.show() {
        let _ = window.destroy();
        return Err(error.into());
    }
    // X11 window managers may place a window as it maps, whatever it asked for; a move once it
    // shows is a request they follow.
    if cfg!(target_os = "linux")
        && let Some(at) = physical
        && let Err(error) = window.set_position(at)
    {
        tracing::warn!("could not place a new window under the cursor: {error}");
    }
    Ok(())
}

/// The colours of a palette's mode that the window draws natively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PaletteColours {
    /// `ground` (`[r, g, b]`): the window before the webview paints, and Windows 11's caption.
    pub(crate) ground: [u8; 3],
    /// `text`: the caption's title on Windows 11.
    pub(crate) text: [u8; 3],
}

/// The palette's `ground` and `text` (packages/tokens) in `theme`: a dark Forest window opens dark
/// green, not white (motion plan §5), and its Windows 11 caption is the top bar's colour.
pub(crate) const fn palette_colours(palette: Palette, theme: Theme) -> PaletteColours {
    // [light, dark].
    let [light, dark] = match palette {
        Palette::Paper => [
            PaletteColours {
                ground: [0xF7, 0xF4, 0xEE],
                text: [0x1F, 0x1D, 0x1A],
            },
            PaletteColours {
                ground: [0x1E, 0x1D, 0x1A],
                text: [0xEC, 0xE7, 0xDE],
            },
        ],
        Palette::Clay => [
            PaletteColours {
                ground: [0xFA, 0xF3, 0xE8],
                text: [0x2A, 0x1E, 0x16],
            },
            PaletteColours {
                ground: [0x2A, 0x1E, 0x16],
                text: [0xF4, 0xEA, 0xDC],
            },
        ],
        Palette::Plum => [
            PaletteColours {
                ground: [0xF6, 0xEE, 0xF2],
                text: [0x33, 0x20, 0x2C],
            },
            PaletteColours {
                ground: [0x24, 0x14, 0x1F],
                text: [0xF3, 0xE4, 0xEC],
            },
        ],
        Palette::Amethyst => [
            PaletteColours {
                ground: [0xF4, 0xEB, 0xFB],
                text: [0x2A, 0x12, 0x40],
            },
            PaletteColours {
                ground: [0x1C, 0x0F, 0x2B],
                text: [0xF0, 0xE3, 0xFB],
            },
        ],
        Palette::Forest => [
            PaletteColours {
                ground: [0xEE, 0xF3, 0xEC],
                text: [0x16, 0x24, 0x1B],
            },
            PaletteColours {
                ground: [0x14, 0x20, 0x1A],
                text: [0xE3, 0xEB, 0xE1],
            },
        ],
        Palette::HighContrast => [
            PaletteColours {
                ground: [0xFF, 0xFF, 0xFF],
                text: [0x00, 0x00, 0x00],
            },
            PaletteColours {
                ground: [0x00, 0x00, 0x00],
                text: [0xFF, 0xFF, 0xFF],
            },
        ],
    };
    if matches!(theme, Theme::Dark) { dark } else { light }
}

/// The palette's `ground` in `theme`, as the window's colour.
const fn ground(palette: Palette, theme: Theme) -> Color {
    let [r, g, b] = palette_colours(palette, theme).ground;
    Color(r, g, b, 0xFF)
}

/// Gives a window, and its webview, the ground colour of `palette` in `theme` (or `os_theme` /
/// the OS's theme when following the system) until the webview paints, and Windows 11's caption
/// that colour too: as it is built, on a theme or palette preference change, and when the OS's
/// theme changes (`lib.rs`'s window events). A macOS window stays transparent: the material
/// behind it shows until the webview paints (chrome.rs).
pub(crate) fn paint_native_chrome(
    window: &tauri::WebviewWindow,
    theme: UiTheme,
    palette: Palette,
    os_theme: Option<Theme>,
) {
    let effective = theme
        .window_theme()
        .or(os_theme)
        .or_else(|| window.theme().ok())
        .unwrap_or(Theme::Light);
    if !cfg!(target_os = "macos")
        && let Err(error) = window.set_background_color(Some(ground(palette, effective)))
    {
        tracing::warn!("could not set the window's background colour: {error}");
    }
    crate::chrome::paint_caption(window, palette, effective);
}

/// Applies the mode `theme` to a window's native chrome (title bar on Windows/macOS, GTK dark variant on
/// Linux where supported) and `palette`'s ground colour.
pub(crate) fn apply_look(app: &AppHandle, window: &tauri::WebviewWindow, theme: UiTheme, palette: Palette) {
    // On Linux, `tao`'s `set_theme(None)` forces `gtk_application_prefer_dark_theme(false)` (Light)
    // instead of following the desktop portal; restore the last observed OS theme when available.
    let target = match theme.window_theme() {
        Some(explicit) => Some(explicit),
        None if cfg!(target_os = "linux") => app.state::<Windows>().os_theme(),
        None => None,
    };
    if let Err(error) = window.set_theme(target) {
        tracing::warn!("could not set the window's theme: {error}");
    }
    if target.is_some() {
        paint_native_chrome(window, theme, palette, target);
    } else {
        // `set_theme(None)` runs asynchronously on the main thread; read `window.theme()` after it
        // settles so `paint_native_chrome` never sees the previous explicit theme on macOS/Windows.
        let win = window.clone();
        if let Err(error) = app.run_on_main_thread(move || paint_native_chrome(&win, theme, palette, None)) {
            tracing::warn!("could not schedule ground update: {error}");
            paint_native_chrome(window, theme, palette, None);
        }
    }
}

/// Applies the mode `theme` and `palette` to every open window.
pub(crate) fn apply_look_to_all(app: &AppHandle, theme: UiTheme, palette: Palette) {
    for window in app.webview_windows().values() {
        apply_look(app, window, theme, palette);
    }
}

/// Handles `WindowEvent::ThemeChanged`: tracks the OS theme, updates the window ground colour, and
/// on Linux re-asserts an explicit Light/Dark choice if the desktop portal pushed an OS change.
pub(crate) fn on_theme_changed(app: &AppHandle, label: &str, os_theme: Theme) {
    let Some(webview) = app.get_webview_window(label) else {
        return;
    };
    let Preferences { theme, palette, .. } = app.state::<Prefs>().get();
    match theme.window_theme() {
        None => {
            app.state::<Windows>().set_os_theme(os_theme);
            paint_native_chrome(&webview, theme, palette, Some(os_theme));
        }
        Some(wanted) => {
            if cfg!(target_os = "linux") && os_theme != wanted {
                app.state::<Windows>().set_os_theme(os_theme);
                if let Err(error) = webview.set_theme(Some(wanted)) {
                    tracing::warn!("could not re-apply the window's theme: {error}");
                }
            }
            paint_native_chrome(&webview, theme, palette, Some(wanted));
        }
    }
}

/// A new, empty window (File ▸ New Window, or a tab moved out), with its corner at `corner` when
/// given. Returns its label.
pub(crate) fn new_window(app: &AppHandle, corner: Option<Position>) -> Result<String, DesktopError> {
    let label = app.state::<Windows>().next_label();
    build_window(app, &label, corner)?;
    changed(app);
    Ok(label)
}

/// A window's title: the shown document's name, or the app's alone.
pub(crate) fn title(document: Option<&str>) -> String {
    match document.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => format!("{name} — Lamina PDF"),
        None => "Lamina PDF".to_owned(),
    }
}

/// Moves `doc` from `from` to `to`: the engine re-homes it (keeping a kept password), the file
/// watch follows it, and the new window gets it with `view`, at once or when its webview is
/// ready. A new window opens with its corner at `corner` when given (a tab dropped outside every
/// window). Returns the label of the window the tab went to.
pub(crate) fn move_tab(
    app: &AppHandle,
    from: &str,
    doc: DocId,
    to: &MoveTo,
    view: View,
    corner: Option<Position>,
) -> Result<String, DesktopError> {
    let target = match to {
        MoveTo::NewWindow => new_window(app, corner)?,
        MoveTo::Window(label) if label != from && app.get_webview_window(label).is_some() => label.clone(),
        MoveTo::Window(_) => return Err(DesktopError::UnknownWindow),
    };
    let engines = Arc::clone(&app.state::<Arc<Engines>>());
    let moved = engines.move_doc(doc, from, &target);
    let document = match moved {
        Ok(document) => document,
        Err(error) => {
            if *to == MoveTo::NewWindow
                && let Some(window) = app.get_webview_window(&target)
            {
                let _ = window.close();
            }
            return Err(error);
        }
    };
    crate::opened::move_watch(app, doc, from, &target);
    let arrived = Arrived { document, view };
    if let Some(arrived) = app.state::<Windows>().offer(&target, arrived) {
        send_arrived(app, &target, &arrived);
    }
    crate::open::bring_forward(app, &target);
    Ok(target)
}

fn send_arrived(app: &AppHandle, label: &str, arrived: &Arrived) {
    if let Err(error) = app.emit_to(EventTarget::webview_window(label), ARRIVED_EVENT, arrived) {
        tracing::warn!("could not hand a window its moved tab: {error}");
    }
}

/// Tells `label` to show `doc`'s tab, and brings it to the front.
pub(crate) fn activate(app: &AppHandle, label: &str, doc: DocId) {
    crate::open::bring_forward(app, label);
    if let Err(error) = app.emit_to(EventTarget::webview_window(label), ACTIVATE_EVENT, doc.0) {
        tracing::warn!("could not tell a window to show a tab: {error}");
    }
}

/// The other windows and their titles, for "Move tab to window ▸", in label order.
pub(crate) fn others(app: &AppHandle, except: &str) -> Vec<WindowEntry> {
    let mut list: Vec<WindowEntry> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label != except)
        .map(|(label, window)| WindowEntry {
            title: window.title().unwrap_or_default(),
            label,
        })
        .collect();
    list.sort_by_key(|entry| window_order(&entry.label));
    list
}

/// `main` first, then `doc-<n>` by number.
pub(crate) fn window_order(label: &str) -> (u8, u32) {
    match label.strip_prefix("doc-").and_then(|n| n.parse().ok()) {
        Some(n) => (1, n),
        None => (0, 0),
    }
}

/// Tells every window, and the Window menu, that the windows or their titles changed.
pub(crate) fn changed(app: &AppHandle) {
    crate::menu::rebuild(app);
    if let Err(error) = app.emit(CHANGED_EVENT, ()) {
        tracing::warn!("could not tell the windows they changed: {error}");
    }
}

/// Hands a new window's webview the tabs moved to it before it was ready; later ones come at once.
pub(crate) fn take_arrivals(app: &AppHandle, label: &str) {
    for arrived in app.state::<Windows>().take(label) {
        send_arrived(app, label, &arrived);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrived(doc: u32) -> Arrived {
        Arrived {
            document: DocumentMeta {
                doc,
                name: "a.pdf".into(),
                size: 1,
                page_count: 1,
                encrypted: false,
                needs_password: false,
                repaired: false,
                pages: Vec::new(),
            },
            view: serde_json::Value::Null,
        }
    }

    #[test]
    fn labels_count_up_and_are_never_reused() {
        let windows = Windows::default();
        assert_eq!(windows.next_label(), "doc-1");
        windows.closed("doc-1");
        assert_eq!(windows.next_label(), "doc-2");
    }

    #[test]
    fn a_closed_frontmost_window_hands_the_front_to_the_one_focused_before() {
        let windows = Windows::default();
        windows.focused("doc-1");
        windows.focused("main");
        assert_eq!(windows.frontmost().as_deref(), Some("main"));
        windows.closed("main");
        assert_eq!(windows.frontmost().as_deref(), Some("doc-1"));
        windows.closed("doc-1");
        assert_eq!(windows.frontmost(), None);
    }

    #[test]
    fn windows_go_front_to_back_by_when_they_were_focused() {
        let windows = Windows::default();
        windows.focused("main");
        windows.focused("doc-1");
        windows.focused("doc-2");
        windows.focused("doc-1");
        windows.closed("doc-2");
        assert_eq!(windows.front_to_back(), ["doc-1", "main"]);
    }

    #[test]
    fn tabs_wait_for_their_window_then_go_at_once() {
        let windows = Windows::default();
        assert!(windows.offer("doc-1", arrived(1)).is_none());
        assert!(windows.offer("doc-1", arrived(2)).is_none());
        let taken: Vec<u32> = windows.take("doc-1").iter().map(|a| a.document.doc).collect();
        assert_eq!(taken, [1, 2]);
        assert!(windows.offer("doc-1", arrived(3)).is_some());
        // Another window still waits for its own webview.
        assert!(windows.offer("doc-2", arrived(4)).is_none());
    }

    #[test]
    fn a_closed_window_drops_what_waited_for_it() {
        let windows = Windows::default();
        assert!(windows.offer("doc-1", arrived(1)).is_none());
        windows.closed("doc-1");
        assert!(windows.take("doc-1").is_empty());
    }

    #[test]
    fn titles_name_the_shown_document() {
        assert_eq!(title(Some("report.pdf")), "report.pdf — Lamina PDF");
        assert_eq!(title(Some("  ")), "Lamina PDF");
        assert_eq!(title(None), "Lamina PDF");
    }

    #[test]
    fn windows_list_main_first_then_by_number() {
        let mut labels = ["doc-10", "doc-2", "main"];
        labels.sort_by_key(|label| window_order(label));
        assert_eq!(labels, ["main", "doc-2", "doc-10"]);
    }

    #[test]
    fn a_move_names_its_target_as_the_webview_sends_it() {
        let new: MoveTo = serde_json::from_str(r#"{ "to": "newWindow" }"#).unwrap();
        let other: MoveTo = serde_json::from_str(r#"{ "to": "window", "label": "doc-3" }"#).unwrap();
        assert_eq!((new, other), (MoveTo::NewWindow, MoveTo::Window("doc-3".into())));
    }

    /// WCAG 2.x contrast of two opaque colours.
    fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
        let luminance = |rgb: [u8; 3]| {
            let [r, g, b] = rgb.map(|c| {
                let s = f64::from(c) / 255.0;
                if s <= 0.040_45 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    fn the_captions_title_should_be_readable_on_every_palettes_ground() {
        let palettes = [
            Palette::Paper,
            Palette::Clay,
            Palette::Plum,
            Palette::Amethyst,
            Palette::Forest,
            Palette::HighContrast,
        ];
        for palette in palettes {
            for theme in [Theme::Light, Theme::Dark] {
                let PaletteColours { ground, text } = palette_colours(palette, theme);
                assert!(
                    contrast(text, ground) >= 4.5,
                    "{palette:?} {theme:?}'s title is hard to read"
                );
            }
        }
    }

    #[test]
    fn the_native_colours_should_be_the_tokens_ground_and_text() {
        let tokens = include_str!("../../../../packages/tokens/src/generated/tokens.css");
        // The declarations of the block that opens with `selector`.
        let block = |selector: &str| {
            let start = tokens
                .find(&format!("{selector} {{"))
                .unwrap_or_else(|| panic!("no block {selector}"));
            let rest = &tokens[start..];
            &rest[..rest.find('}').unwrap()]
        };
        // Paper's blocks are the themes'; each other palette's carry its data-palette.
        let mut palettes = vec![(
            Palette::Paper,
            ":where(:root, [data-theme=\"light\"])".to_owned(),
            ":where([data-theme=\"dark\"])".to_owned(),
        )];
        for (palette, name) in [
            (Palette::Clay, "clay"),
            (Palette::Plum, "plum"),
            (Palette::Amethyst, "amethyst"),
            (Palette::Forest, "forest"),
            (Palette::HighContrast, "high-contrast"),
        ] {
            palettes.push((
                palette,
                format!(":where([data-palette=\"{name}\"])"),
                format!(":where([data-theme=\"dark\"][data-palette=\"{name}\"])"),
            ));
        }
        for (palette, light, dark) in palettes {
            for (theme, selector) in [(Theme::Light, &light), (Theme::Dark, &dark)] {
                let PaletteColours { ground, text } = palette_colours(palette, theme);
                for (token, [r, g, b]) in [("ground", ground), ("text", text)] {
                    let wanted = format!("--paper-{token}: #{r:02X}{g:02X}{b:02X};");
                    assert!(block(selector).contains(&wanted), "{selector} has no {wanted}");
                }
            }
        }
    }
}
