//! The desktop app's own preferences, kept in `preferences.json` in the app's config folder:
//! whether it remembers recent files and whether it reloads files that change on disk, where files
//! open, Settings › Appearance and accessibility (mode, palette, accent, page appearance, motion,
//! transparency), View › Page layout and, on Linux, Settings › Graphics (`graphics.rs`, read before the app starts).
//! Settings and the View menu show and change them all (`src/settings.tsx`).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::Theme;

use crate::graphics::Graphics;
use crate::store::{read_json, write_json};

/// The preferences, as the webview reads and sets them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is one independent switch in Settings, not a state an enum would name"
)]
pub(crate) struct Preferences {
    /// Record opened files in the app's and the OS's recent lists. Off clears both.
    pub remember_recent: bool,
    /// Reload an open document when its file changes on disk.
    pub reload_on_change: bool,
    /// Where a file the OS hands the app opens: a new tab of the frontmost window, or a new window.
    pub open_in: OpenIn,
    /// Open a file that is open already again, in another tab, instead of showing its tab.
    pub allow_duplicates: bool,
    /// Bring back the last session's windows and tabs on launch; kept only while
    /// `remember_recent` is on too (D4d's privacy rule).
    pub reopen_last: bool,
    /// Settings › Appearance: the mode (`light`, `dark`, or `system`).
    pub theme: UiTheme,
    /// Settings › Appearance: the palette (`paper`, `clay`, `plum`, `amethyst`, `forest`, or
    /// `high-contrast`).
    pub palette: Palette,
    /// Settings › Appearance: the accent colour (`teal`, `blue`, `plum`, or `green`).
    pub accent: Accent,
    /// Settings › Appearance: how document pages are drawn (`None` before the user chooses, so
    /// `forced-colors: active` defaults to High contrast and otherwise Original).
    #[serde(deserialize_with = "deserialize_page_appearance")]
    pub page_appearance: Option<PageAppearance>,
    /// View ▸ Page layout: one page at a time, two side by side, or one continuous column.
    pub page_layout: PageLayout,
    /// Settings › Motion: follow the system, or reduce motion whatever it says.
    pub motion: Motion,
    /// Settings › Transparency (macOS): whether the bars let the desktop show through.
    pub transparency: Transparency,
    /// Settings › Appearance: whether single-key shortcuts are on (WCAG 2.1.4).
    pub single_keys: bool,
    /// Settings › Appearance: whether menu items show a line saying what they do.
    pub menu_descriptions: bool,
    /// Settings › Graphics (Linux): the `WebKitGTK` workarounds the next start runs with.
    pub graphics: Graphics,
}

/// Settings › Appearance: the mode (matches `@laminapdf/ui`'s `UiTheme`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UiTheme {
    /// The palette's light colours.
    Light,
    /// The palette's dark colours.
    Dark,
    /// Follow the OS's light or dark theme; also any value a later version wrote, so the other
    /// preferences still load (serde's `other` variant, which must come last).
    #[default]
    #[serde(other)]
    System,
}

impl UiTheme {
    /// The native window theme to request (`None` lets the window follow the OS).
    pub(crate) const fn window_theme(self) -> Option<Theme> {
        match self {
            Self::Light => Some(Theme::Light),
            Self::Dark => Some(Theme::Dark),
            Self::System => None,
        }
    }
}

/// Settings › Appearance: the palette (matches `@laminapdf/ui`'s `Palette`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Palette {
    /// Warm clay and cream (design language §2.9).
    Clay,
    /// Plum and pink.
    Plum,
    /// Violet.
    Amethyst,
    /// Moss green.
    Forest,
    /// Black on white, or white on black.
    HighContrast,
    /// Lamina's own look (default); also any value a later version wrote.
    #[default]
    #[serde(other)]
    Paper,
}

/// Settings › Appearance: the accent colour (matches `@laminapdf/ui`'s `Accent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Accent {
    /// Blue accent.
    Blue,
    /// Plum accent.
    Plum,
    /// Green accent.
    Green,
    /// Teal accent (default); also any value a later version wrote.
    #[default]
    #[serde(other)]
    Teal,
}

/// Settings › Appearance: how document pages are drawn (matches `@laminapdf/tokens`'s `PageAppearance`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PageAppearance {
    /// The document's own colours.
    Original,
    /// Warm sepia paper.
    Sepia,
    /// Dark paper with inverted text.
    Dark,
    /// System high-contrast ink and paper.
    HighContrast,
}

/// Reads an optional [`PageAppearance`], turning unknown future values into `None` so the rest of
/// `preferences.json` still loads.
fn deserialize_page_appearance<'de, D>(deserializer: D) -> Result<Option<PageAppearance>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(rename_all = "kebab-case")]
    enum Wire {
        Original,
        Sepia,
        Dark,
        HighContrast,
        #[serde(other)]
        Unknown,
    }
    Ok(match Option::<Wire>::deserialize(deserializer)? {
        Some(Wire::Original) => Some(PageAppearance::Original),
        Some(Wire::Sepia) => Some(PageAppearance::Sepia),
        Some(Wire::Dark) => Some(PageAppearance::Dark),
        Some(Wire::HighContrast) => Some(PageAppearance::HighContrast),
        Some(Wire::Unknown) | None => None,
    })
}

/// View ▸ Page layout: how the viewer arranges pages (matches `@laminapdf/viewer`'s
/// `PageArrangement`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PageLayout {
    /// One page at a time.
    Single,
    /// Two pages side by side, as a book opens.
    TwoUp,
    /// One scrolling column (the default); also any value a later version wrote, so the other
    /// preferences still load (serde's `other` variant, which must come last).
    #[default]
    #[serde(other)]
    Continuous,
}

/// Settings › Motion (motion plan §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Motion {
    /// Nothing slides or grows; fades stay.
    Reduce,
    /// The system's setting, read by the webview and, where it misses it, by `motion.rs`; also
    /// any value a later version wrote, so the other preferences still load (serde's `other`
    /// variant, which must come last).
    #[default]
    #[serde(other)]
    System,
}

/// Settings › Transparency (macOS): whether the tab strip, the top bar and the rail let the
/// desktop show through (`src/transparency.ts`). Elsewhere the window has nothing behind it to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Transparency {
    /// Translucent whatever Reduce transparency says.
    On,
    /// Solid whatever Reduce transparency says.
    Off,
    /// Translucent unless Reduce transparency is on; also any value a later version wrote, so
    /// the other preferences still load (serde's `other` variant, which must come last).
    #[default]
    #[serde(other)]
    System,
}

/// Where the files the OS hands the app open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum OpenIn {
    /// In a new tab of the frontmost window.
    #[default]
    Tabs,
    /// Each in a new window of its own.
    Windows,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            remember_recent: true,
            reload_on_change: true,
            open_in: OpenIn::Tabs,
            allow_duplicates: false,
            reopen_last: true,
            theme: UiTheme::System,
            palette: Palette::Paper,
            accent: Accent::Teal,
            page_appearance: None,
            page_layout: PageLayout::Continuous,
            motion: Motion::System,
            transparency: Transparency::System,
            single_keys: true,
            menu_descriptions: false,
            graphics: Graphics::Automatic,
        }
    }
}

impl Preferences {
    /// The preferences a saved file holds. A `high-contrast` theme, saved before the palettes,
    /// becomes the High contrast palette in the OS's mode.
    fn from_saved(mut saved: serde_json::Value) -> Self {
        if saved.get("theme").and_then(serde_json::Value::as_str) == Some("high-contrast")
            && let Some(fields) = saved.as_object_mut()
        {
            fields.insert("theme".to_owned(), "system".into());
            fields.insert("palette".to_owned(), "high-contrast".into());
        }
        serde_json::from_value(saved).unwrap_or_else(|error| {
            tracing::warn!("the preferences were damaged; starting afresh: {error}");
            Self::default()
        })
    }

    /// Whether going from these to `next` turns "Remember recent files" off, which clears the
    /// app's and the OS's recent lists.
    pub(crate) const fn stops_remembering(self, next: Self) -> bool {
        self.remember_recent && !next.remember_recent
    }
}

/// The preferences and where they are saved.
pub(crate) struct Prefs {
    file: PathBuf,
    value: Mutex<Preferences>,
}

impl Prefs {
    /// The preferences saved at `file`, or the defaults.
    pub(crate) fn load(file: PathBuf) -> Self {
        let value = read_json(&file, "preferences").map_or_else(Preferences::default, Preferences::from_saved);
        Self {
            file,
            value: Mutex::new(value),
        }
    }

    pub(crate) fn get(&self) -> Preferences {
        *self.lock()
    }

    /// Replaces the preferences atomically, writes them to disk while holding the lock, and
    /// returns the previous value.
    pub(crate) fn replace(&self, value: Preferences) -> Preferences {
        let mut guard = self.lock();
        let was = std::mem::replace(&mut *guard, value);
        if let Err(error) = write_json(&self.file, &value) {
            tracing::warn!("could not save the preferences: {error}");
        }
        was
    }

    fn lock(&self) -> MutexGuard<'_, Preferences> {
        self.value.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_keys_should_take_their_defaults() {
        let read: Preferences = serde_json::from_str(r#"{ "reloadOnChange": false }"#).unwrap();
        assert_eq!(
            read,
            Preferences {
                remember_recent: true,
                reload_on_change: false,
                ..Preferences::default()
            }
        );
    }

    #[test]
    fn an_unknown_motion_should_read_as_the_system_and_keep_the_rest() {
        let read: Preferences = serde_json::from_str(r#"{ "rememberRecent": false, "motion": "full" }"#).unwrap();
        assert_eq!((read.motion, read.remember_recent), (Motion::System, false));
    }

    #[test]
    fn an_unknown_transparency_should_read_as_the_system_and_keep_the_rest() {
        let read: Preferences =
            serde_json::from_str(r#"{ "rememberRecent": false, "transparency": "frosted" }"#).unwrap();
        assert_eq!((read.transparency, read.remember_recent), (Transparency::System, false));
    }

    #[test]
    fn the_settings_page_should_offer_exactly_the_transparency_choices_rust_reads() {
        let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../src/transparency.ts")).unwrap();
        let line = source
            .lines()
            .find(|line| line.starts_with("export const TRANSPARENCIES = ["))
            .unwrap();
        let offered: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        // A new choice stops this compiling until it joins the list below.
        let in_list = |choice: Transparency| match choice {
            Transparency::System | Transparency::On | Transparency::Off => (),
        };
        let all = [Transparency::System, Transparency::On, Transparency::Off];
        all.iter().copied().for_each(in_list);
        let rust: Vec<String> = all
            .iter()
            .map(|choice| serde_json::to_value(choice).unwrap().as_str().unwrap().to_owned())
            .collect();
        assert_eq!(offered, rust);
    }

    #[test]
    fn a_saved_transparency_should_read_back() {
        let read: Preferences = serde_json::from_str(r#"{ "transparency": "off" }"#).unwrap();
        assert_eq!(read.transparency, Transparency::Off);
    }

    #[test]
    fn old_preferences_without_view_fields_should_load_with_defaults() {
        let old = r#"{
            "rememberRecent": true,
            "reloadOnChange": false,
            "openIn": "windows",
            "allowDuplicates": true,
            "reopenLast": false,
            "motion": "reduce",
            "graphics": "automatic"
        }"#;
        let read: Preferences = serde_json::from_str(old).unwrap();
        assert_eq!(
            (
                read.theme,
                read.accent,
                read.page_appearance,
                read.single_keys,
                read.menu_descriptions
            ),
            (UiTheme::System, Accent::Teal, None, true, false)
        );
        assert_eq!(
            (read.reload_on_change, read.open_in, read.motion),
            (false, OpenIn::Windows, Motion::Reduce)
        );
    }

    #[test]
    fn unknown_view_choices_should_fall_back_to_defaults_and_keep_the_rest() {
        let read: Preferences = serde_json::from_str(
            r#"{ "rememberRecent": false, "theme": "solarized", "accent": "red", "pageAppearance": "neon" }"#,
        )
        .unwrap();
        assert_eq!(
            (read.remember_recent, read.theme, read.accent, read.page_appearance),
            (false, UiTheme::System, Accent::Teal, None)
        );
    }

    #[test]
    fn view_choices_should_serialise_in_kebab_case_under_camel_case_keys() {
        let prefs = Preferences {
            theme: UiTheme::Dark,
            palette: Palette::HighContrast,
            accent: Accent::Plum,
            page_appearance: Some(PageAppearance::HighContrast),
            single_keys: false,
            menu_descriptions: true,
            ..Preferences::default()
        };
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(json["theme"], "dark");
        assert_eq!(json["palette"], "high-contrast");
        assert_eq!(json["accent"], "plum");
        assert_eq!(json["pageAppearance"], "high-contrast");
        assert_eq!(json["singleKeys"], false);
        assert_eq!(json["menuDescriptions"], true);
        assert_eq!(serde_json::from_value::<Preferences>(json).unwrap(), prefs);
    }

    #[test]
    fn view_choice_enums_should_match_menus_json() {
        fn ser<T: Serialize>(value: &T) -> String {
            serde_json::to_value(value).unwrap().as_str().unwrap().to_owned()
        }
        let menus: serde_json::Value = serde_json::from_str(include_str!("../menus.json")).unwrap();
        let choices_for = |command_id: &str| -> Vec<String> {
            menus["menus"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|menu| menu["items"].as_array().unwrap())
                .find(|item| item["id"].as_str() == Some(command_id))
                .and_then(|item| item["choices"].as_array())
                .unwrap()
                .iter()
                .map(|choice| choice["value"].as_str().unwrap().to_owned())
                .collect()
        };

        let themes: Vec<String> = [UiTheme::Light, UiTheme::Dark, UiTheme::System]
            .iter()
            .map(ser)
            .collect();
        let palettes: Vec<String> = [
            Palette::Paper,
            Palette::Clay,
            Palette::Plum,
            Palette::Amethyst,
            Palette::Forest,
            Palette::HighContrast,
        ]
        .iter()
        .map(ser)
        .collect();
        let accents: Vec<String> = [Accent::Teal, Accent::Blue, Accent::Plum, Accent::Green]
            .iter()
            .map(ser)
            .collect();
        let pages: Vec<String> = [
            PageAppearance::Original,
            PageAppearance::Sepia,
            PageAppearance::Dark,
            PageAppearance::HighContrast,
        ]
        .iter()
        .map(ser)
        .collect();

        assert_eq!(themes, choices_for("view.theme"));
        assert_eq!(palettes, choices_for("view.palette"));
        assert_eq!(accents, choices_for("view.accent"));
        assert_eq!(pages, choices_for("view.page-appearance"));
        let layouts: Vec<String> = [PageLayout::Single, PageLayout::TwoUp, PageLayout::Continuous]
            .iter()
            .map(ser)
            .collect();
        assert_eq!(layouts, choices_for("view.page-layout"));
    }

    #[test]
    fn the_page_layout_should_round_trip_and_read_an_unknown_one_as_continuous() {
        let prefs = Preferences {
            page_layout: PageLayout::TwoUp,
            ..Preferences::default()
        };
        let json = serde_json::to_value(prefs).unwrap();
        assert_eq!(json["pageLayout"], "two-up");
        assert_eq!(serde_json::from_value::<Preferences>(json).unwrap(), prefs);
        let later: Preferences =
            serde_json::from_str(r#"{ "pageLayout": "facing-cover", "singleKeys": false }"#).unwrap();
        assert_eq!((later.page_layout, later.single_keys), (PageLayout::Continuous, false));
    }

    #[test]
    fn window_theme_follows_os_for_system() {
        assert_eq!(UiTheme::Light.window_theme(), Some(Theme::Light));
        assert_eq!(UiTheme::Dark.window_theme(), Some(Theme::Dark));
        assert_eq!(UiTheme::System.window_theme(), None);
    }

    #[test]
    fn a_saved_high_contrast_theme_should_open_as_the_high_contrast_palette() {
        let saved = serde_json::json!({ "theme": "high-contrast", "accent": "blue" });
        let read = Preferences::from_saved(saved);
        assert_eq!(
            (read.theme, read.palette, read.accent),
            (UiTheme::System, Palette::HighContrast, Accent::Blue)
        );
    }

    #[test]
    fn an_unknown_palette_should_read_as_paper() {
        let read: Preferences = serde_json::from_str(r#"{ "palette": "neon", "theme": "dark" }"#).unwrap();
        assert_eq!((read.palette, read.theme), (Palette::Paper, UiTheme::Dark));
    }

    #[test]
    fn turning_remember_off_should_clear_the_lists() {
        let on = Preferences::default();
        let off = Preferences {
            remember_recent: false,
            ..on
        };
        assert_eq!(
            [
                on.stops_remembering(off),
                off.stops_remembering(off),
                off.stops_remembering(on)
            ],
            [true, false, false]
        );
    }

    #[test]
    fn saved_preferences_should_load_again() {
        let file = std::env::temp_dir().join(format!("laminapdf-prefs-{}/preferences.json", std::process::id()));
        let off = Preferences {
            remember_recent: false,
            open_in: OpenIn::Windows,
            theme: UiTheme::Dark,
            accent: Accent::Green,
            page_appearance: Some(PageAppearance::Sepia),
            motion: Motion::Reduce,
            single_keys: false,
            ..Preferences::default()
        };
        let was = Prefs::load(file.clone()).replace(off);
        assert_eq!(was, Preferences::default());
        let loaded = Prefs::load(file.clone()).get();
        let _ = std::fs::remove_dir_all(file.parent().unwrap_or(&file));
        assert_eq!(loaded, off);
    }
}
