//! The window chrome the OS draws, where it follows Lamina's palette: macOS's Reduce transparency
//! setting and its title-bar double-click action, for the overlay title bar, and the colour of
//! Windows 11's caption.
#![cfg_attr(
    any(target_os = "macos", windows),
    expect(unsafe_code, reason = "AppKit's notification block and DWM's window attributes")
)]

use crate::OsError;

/// What a double-click on a window's title bar does, as System Settings › Desktop & Dock ›
/// "Double-click a window's title bar to" sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleBarDoubleClick {
    /// Zoom the window to fill the screen, or back (also macOS 15's "Fill").
    Zoom,
    /// Minimize the window into the Dock.
    Minimize,
    /// Nothing ("Do Nothing").
    Nothing,
}

impl TitleBarDoubleClick {
    /// The action from the global defaults: `AppleActionOnDoubleClick` (`Maximize`, `Fill`,
    /// `Minimize` or `None`), else the older `AppleMiniaturizeOnDoubleClick`; Zoom when neither is set.
    #[must_use]
    pub fn from_defaults(action: Option<&str>, miniaturize: bool) -> Self {
        match action {
            Some("Minimize") => Self::Minimize,
            Some("None") => Self::Nothing,
            None if miniaturize => Self::Minimize,
            // "Maximize", "Fill", anything newer, or nothing set.
            Some(_) | None => Self::Zoom,
        }
    }
}

/// What a double-click on the title bar does, from the user's settings. Zoom off macOS.
#[must_use]
pub fn title_bar_double_click() -> TitleBarDoubleClick {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSString, NSUserDefaults};
        // `NSUserDefaults` is thread-safe; the standard defaults search the global domain.
        let defaults = NSUserDefaults::standardUserDefaults();
        let action = defaults
            .stringForKey(&NSString::from_str("AppleActionOnDoubleClick"))
            .map(|action| action.to_string());
        let miniaturize = defaults.boolForKey(&NSString::from_str("AppleMiniaturizeOnDoubleClick"));
        TitleBarDoubleClick::from_defaults(action.as_deref(), miniaturize)
    }
    #[cfg(not(target_os = "macos"))]
    {
        TitleBarDoubleClick::Zoom
    }
}

/// Whether the user turned on Reduce transparency (macOS: System Settings › Accessibility ›
/// Display). `false` elsewhere.
#[must_use]
pub fn reduces_transparency() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// Calls `on_change` with [`reduces_transparency`]'s new answer each time the user changes the
/// accessibility display options, on the main thread, for as long as the app runs. Call it once.
/// Does nothing off macOS.
///
/// # Errors
/// [`OsError::NotMainThread`] off the main thread.
pub fn watch_transparency(on_change: impl Fn(bool) + 'static) -> Result<(), OsError> {
    #[cfg(target_os = "macos")]
    {
        use std::ptr::NonNull;

        use block2::RcBlock;
        use objc2::MainThreadMarker;
        use objc2_app_kit::{NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification};
        use objc2_foundation::{NSNotification, NSOperationQueue};

        MainThreadMarker::new().ok_or(OsError::NotMainThread)?;
        let workspace = NSWorkspace::sharedWorkspace();
        let block = RcBlock::new(move |_: NonNull<NSNotification>| on_change(reduces_transparency()));
        // SAFETY: the name is AppKit's own constant, the object is nil (any sender), and the main
        // queue runs the block on the main thread, the one this call was made on (checked above),
        // so the block needn't be `Send`.
        let observer = unsafe {
            workspace
                .notificationCenter()
                .addObserverForName_object_queue_usingBlock(
                    Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                    None,
                    Some(&NSOperationQueue::mainQueue()),
                    &block,
                )
        };
        // The observer lasts as long as the app: nothing ever removes it.
        std::mem::forget(observer);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = on_change;
        Ok(())
    }
}

/// Windows 11: paints the caption of the window `hwnd` (an `HWND` as an integer) in `caption`, with
/// its title in `text`, each `[r, g, b]`. Windows 10 has no caption colour and refuses; elsewhere
/// this does nothing.
///
/// # Errors
/// [`OsError::Refused`] when Windows refused a colour (Windows 10, or a window that is gone).
pub fn set_caption_colour(hwnd: isize, caption: [u8; 3], text: [u8; 3]) -> Result<(), OsError> {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Dwm::{
            DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
        };

        /// A `COLORREF`'s size in bytes, as DWM wants it.
        const COLORREF_SIZE: u32 = 4;
        let window = HWND(hwnd as *mut core::ffi::c_void);
        let set = |attribute: DWMWINDOWATTRIBUTE, colour: [u8; 3]| {
            let value = colorref(colour);
            // SAFETY: DWM reads a COLORREF (`u32`) through the pointer, whose size is passed with
            // it, while `value` lives; a stale `hwnd` makes DWM fail, not read anything else.
            unsafe { DwmSetWindowAttribute(window, attribute, std::ptr::from_ref(&value).cast(), COLORREF_SIZE) }
                .map_err(|error| OsError::Refused(error.message()))
        };
        set(DWMWA_CAPTION_COLOR, caption)?;
        set(DWMWA_TEXT_COLOR, text)
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, caption, text);
        Ok(())
    }
}

/// `[r, g, b]` as Windows' `COLORREF`: `0x00BBGGRR`.
#[cfg(any(windows, test))]
fn colorref([r, g, b]: [u8; 3]) -> u32 {
    u32::from_le_bytes([r, g, b, 0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_should_follow_the_action_the_user_chose() {
        let cases = [
            (Some("Maximize"), TitleBarDoubleClick::Zoom),
            (Some("Fill"), TitleBarDoubleClick::Zoom),
            (Some("Minimize"), TitleBarDoubleClick::Minimize),
            (Some("None"), TitleBarDoubleClick::Nothing),
        ];
        for (action, expected) in cases {
            assert_eq!(
                TitleBarDoubleClick::from_defaults(action, false),
                expected,
                "{action:?}"
            );
        }
    }

    #[test]
    fn double_click_should_fall_back_to_the_older_setting_then_zoom() {
        assert_eq!(
            TitleBarDoubleClick::from_defaults(None, true),
            TitleBarDoubleClick::Minimize
        );
        assert_eq!(
            TitleBarDoubleClick::from_defaults(None, false),
            TitleBarDoubleClick::Zoom
        );
    }

    #[test]
    fn colorref_should_put_red_in_the_low_byte() {
        assert_eq!(colorref([0x24, 0x14, 0x1F]), 0x001F_1424);
    }
}
