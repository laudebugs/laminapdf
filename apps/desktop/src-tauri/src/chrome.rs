//! The window chrome the OS draws, following the palette (design language §7.33).
//!
//! - **macOS:** an overlay title bar. The window has no title bar of its own: its buttons sit in
//!   the webview's topmost bar, which drags the window (src/window-chrome.ts) and asks Rust what a
//!   double-click does ([`title_bar_double_click`]). The window is transparent over the sidebar
//!   material, which the tab strip, the top bar and the rail let through unless Settings ›
//!   Transparency is Off, or is "Match this device" with Reduce transparency on
//!   ([`REDUCE_TRANSPARENCY_EVENT`]); then the webview paints them solid.
//! - **Windows 11:** the native caption takes the palette's `ground`, its title the palette's
//!   `text` ([`paint_caption`]). Windows 10 refuses the colour and keeps its light or dark bar.
//! - **Linux:** the GTK header bar keeps following light or dark.

use tauri::{AppHandle, Emitter as _, Theme, WebviewWindow, WebviewWindowBuilder, Wry};

use crate::prefs::Palette;

/// Reduce transparency changed: carries whether it is on. Repeated in `src/transparency.ts`.
pub(crate) const REDUCE_TRANSPARENCY_EVENT: &str = "chrome://reduce-transparency";

/// Where the window buttons sit, in logical pixels: `x` is the close button's left edge, 20 px in
/// as in a native window; tao makes the title-bar area the buttons' height plus `y` tall, so `y`
/// sets how far down they sit, here meant to centre them in the 34 px document tab strip
/// (`document-tab-strip-height`). The webview keeps the strip's first 80 px clear of them.
#[cfg(target_os = "macos")]
const WINDOW_BUTTONS: tauri::LogicalPosition<f64> = tauri::LogicalPosition { x: 20.0, y: 17.0 };

/// The macOS window: an overlay title bar with a hidden title, which still names the window to
/// Mission Control, the Window menu and `VoiceOver`, over the sidebar material. Elsewhere, returns
/// `builder` unchanged.
pub(crate) fn overlay_title_bar(
    builder: WebviewWindowBuilder<'_, Wry, AppHandle>,
) -> WebviewWindowBuilder<'_, Wry, AppHandle> {
    #[cfg(target_os = "macos")]
    {
        use tauri::utils::config::WindowEffectsConfig;
        use tauri::window::{Effect, EffectState};

        builder
            .title_bar_style(tauri::TitleBarStyle::Overlay)
            .hidden_title(true)
            .traffic_light_position(WINDOW_BUTTONS)
            .transparent(true)
            .effects(WindowEffectsConfig {
                effects: vec![Effect::Sidebar],
                // Like Finder's sidebar: vibrant while the window is in front, flat behind.
                state: Some(EffectState::FollowsWindowActiveState),
                radius: None,
                color: None,
                // Liquid Glass's response to presses: the sidebar material isn't glass.
                interactive: false,
            })
    }
    #[cfg(not(target_os = "macos"))]
    {
        builder
    }
}

/// Windows 11: paints `window`'s caption in `palette`'s `ground` for `theme`, its title in the
/// palette's `text`. Does nothing elsewhere; Windows 10 refuses, and keeps its light or dark bar.
pub(crate) fn paint_caption(window: &WebviewWindow, palette: Palette, theme: Theme) {
    #[cfg(windows)]
    {
        use crate::windows::palette_colours;

        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let colours = palette_colours(palette, theme);
        if let Err(error) = laminapdf_desktop_os::set_caption_colour(hwnd.0 as isize, colours.ground, colours.text) {
            tracing::debug!("the caption keeps the system's colour: {error}");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (window, palette, theme);
    }
}

/// Tells every window when the user turns Reduce transparency on or off (macOS). Call once, at start-up.
pub(crate) fn watch_transparency(app: &AppHandle) {
    let app = app.clone();
    let watched = laminapdf_desktop_os::watch_transparency(move |reduces| {
        if let Err(error) = app.emit(REDUCE_TRANSPARENCY_EVENT, reduces) {
            tracing::warn!("could not tell the windows Reduce transparency changed: {error}");
        }
    });
    if let Err(error) = watched {
        tracing::warn!("Reduce transparency changes won't show until a restart: {error}");
    }
}

/// Whether the user turned on Reduce transparency, which Settings' Transparency follows when it is
/// "Match this device" (`src/transparency.ts`). `WKWebView` doesn't report
/// `prefers-reduced-transparency`, so Rust reads the setting. `None` off macOS: no material lies
/// behind the window there, so its bars stay solid whatever Settings says.
#[tauri::command]
pub(crate) fn system_transparency() -> Option<bool> {
    cfg!(target_os = "macos").then(laminapdf_desktop_os::reduces_transparency)
}

/// A double-click on the overlay title bar's empty parts: what the user's setting says (macOS:
/// Desktop & Dock › "Double-click a window's title bar to"). Nothing in full screen, as natively.
#[tauri::command]
#[expect(clippy::needless_pass_by_value, reason = "Tauri hands a command its window by value")]
pub(crate) fn title_bar_double_click(window: WebviewWindow) -> Result<(), crate::DesktopError> {
    use laminapdf_desktop_os::TitleBarDoubleClick;

    if window.is_fullscreen()? {
        return Ok(());
    }
    match laminapdf_desktop_os::title_bar_double_click() {
        TitleBarDoubleClick::Zoom if window.is_maximized()? => window.unmaximize()?,
        TitleBarDoubleClick::Zoom => window.maximize()?,
        TitleBarDoubleClick::Minimize => window.minimize()?,
        TitleBarDoubleClick::Nothing => {}
    }
    Ok(())
}
