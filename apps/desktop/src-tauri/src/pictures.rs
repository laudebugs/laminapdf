//! Pictures for Edit mode from outside the webview (E6j): one dropped on a window from Finder,
//! Explorer or a file manager, and one on the OS clipboard, a copied picture or a copied picture
//! file. Tauri takes the OS's file drops before the webview sees them, and the webview can't read
//! a copied file, so the main process reads each picture and keeps the latest one per window. The
//! webview takes its bytes with `take_picture`, so it never learns a path (ADR 0008 §6), and it
//! decides what the picture is: Edit mode places it, converting a format the core can't read, and
//! any other mode names it as a file that doesn't open.
//!
//! The main process decodes no file: a dropped or copied file's bytes go to the webview as they
//! are. A picture the clipboard holds as an image, rather than as a file, is decoded by arboard
//! (`AppKit` on macOS; the `image` crate's PNG and BMP decoders, which are memory-safe Rust, on Linux
//! and Windows) and written as PNG with the `png` crate. Neither links a parser or a renderer of
//! documents (ADR 0008 §3).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::{Emitter as _, EventTarget, Manager as _};

use crate::error::DesktopError;

/// Sent to the window a picture was dropped on: [`Dropped`].
pub(crate) const PICTURE_EVENT: &str = "open://picture";

/// The largest picture read, in bytes: a photo from a phone or a camera is far smaller.
const LARGEST: u64 = 100 * 1024 * 1024;

/// The extensions of the pictures a window takes: those the core reads, and those the webview's
/// decoder may convert for it.
const EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "avif",
];

/// The name a picture the clipboard holds as pixels gets: the stem of its first alternative text.
const PASTED: &str = "Pasted picture.png";

/// Whether `path` names a picture a window may take, by its extension.
pub(crate) fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
        && !path.is_dir()
}

/// A picture kept for a window until it takes it.
struct Picture {
    bytes: Vec<u8>,
}

/// The latest picture of each window, by its label.
#[derive(Default)]
pub(crate) struct Pictures(Mutex<BTreeMap<String, Picture>>);

impl Pictures {
    fn keep(&self, label: &str, bytes: Vec<u8>) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.insert(label.to_owned(), Picture { bytes });
    }

    fn take(&self, label: &str) -> Option<Picture> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(label)
    }

    /// Forgets `label`'s picture: its window closed.
    pub(crate) fn forget(&self, label: &str) {
        drop(self.take(label));
    }
}

/// What [`PICTURE_EVENT`] carries: the file's name and where it was dropped, in the window's
/// CSS pixels.
#[derive(Debug, Clone, Serialize)]
struct Dropped {
    name: String,
    x: f64,
    y: f64,
}

/// The bytes of the picture at `path`, refused past [`LARGEST`].
fn read_picture(path: &Path) -> std::io::Result<Vec<u8>> {
    let size = std::fs::metadata(path)?.len();
    if size > LARGEST {
        return Err(std::io::Error::new(
            std::io::ErrorKind::FileTooLarge,
            "the picture is too large",
        ));
    }
    std::fs::read(path)
}

/// The name of the file at `path`, without its folder.
fn name_of(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Reads the picture `path`, dropped on `window` at `position` (physical pixels), off the event
/// loop, keeps it, and tells the window. One that can't be read is named as a refused file.
pub(crate) fn dropped(window: &tauri::Window, path: PathBuf, position: tauri::PhysicalPosition<f64>) {
    let label = window.label().to_owned();
    let app = window.app_handle().clone();
    let scale = window.scale_factor().unwrap_or(1.0);
    let at = position.to_logical::<f64>(scale);
    tauri::async_runtime::spawn_blocking(move || {
        let name = name_of(&path);
        let target = EventTarget::webview_window(&label);
        let sent = match read_picture(&path) {
            Ok(bytes) => {
                app.state::<Pictures>().keep(&label, bytes);
                app.emit_to(target, PICTURE_EVENT, Dropped { name, x: at.x, y: at.y })
            }
            Err(error) => {
                tracing::warn!("could not read a dropped picture: {error}");
                app.emit_to(target, crate::open::REFUSED_EVENT, [name])
            }
        };
        if let Err(error) = sent {
            tracing::warn!("could not tell the window about a dropped picture: {error}");
        }
    });
}

/// The window's latest picture, as raw bytes: one dropped on it, or the one `clipboard_picture`
/// read. Taking it forgets it.
#[tauri::command]
#[expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands a command its window and state by value"
)]
pub(crate) fn take_picture(
    window: tauri::WebviewWindow,
    pictures: tauri::State<'_, Pictures>,
) -> Result<tauri::ipc::Response, DesktopError> {
    let picture = pictures.take(window.label()).ok_or(DesktopError::NoPicture)?;
    Ok(tauri::ipc::Response::new(picture.bytes))
}

/// Reads the OS clipboard's picture for the window and keeps it for `take_picture`: the first
/// copied picture file, else a copied picture, written as PNG. Answers its name, or `None` when the
/// clipboard holds neither.
#[tauri::command]
pub(crate) async fn clipboard_picture(window: tauri::WebviewWindow) -> Result<Option<String>, DesktopError> {
    let read = tauri::async_runtime::spawn_blocking(read_clipboard)
        .await
        .map_err(|error| DesktopError::Internal(error.to_string()))??;
    Ok(read.map(|(name, bytes)| {
        window.state::<Pictures>().keep(window.label(), bytes);
        name
    }))
}

/// The clipboard's picture: a copied file's name and bytes, or a copied picture as PNG.
fn read_clipboard() -> Result<Option<(String, Vec<u8>)>, DesktopError> {
    let mut clipboard = arboard::Clipboard::new().map_err(|error| DesktopError::Internal(error.to_string()))?;
    if let Ok(files) = clipboard.get().file_list()
        && let Some(path) = files.into_iter().find(|path| is_picture(path))
    {
        return Ok(Some((name_of(&path), read_picture(&path)?)));
    }
    match clipboard.get_image() {
        Ok(image) => {
            let png = encode_png(&image).map_err(|error| DesktopError::Internal(error.to_string()))?;
            Ok(Some((PASTED.to_owned(), png)))
        }
        Err(_) => Ok(None),
    }
}

/// `image`'s RGBA pixels as a PNG file.
fn encode_png(image: &arboard::ImageData<'_>) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let width = u32::try_from(image.width).map_err(|_| png::EncodingError::LimitsExceeded)?;
    let height = u32::try_from(image.height).map_err(|_| png::EncodingError::LimitsExceeded)?;
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&image.bytes)?;
    writer.finish()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;

    #[test]
    fn is_picture_should_take_the_formats_a_webview_may_decode_in_any_case() {
        let named = ["a.png", "b.JPG", "c.heic", "d.WebP", "e.tiff", "f.pdf", "g.txt", "h"];
        let pictures: Vec<_> = named.iter().filter(|name| is_picture(Path::new(name))).collect();
        assert_eq!(pictures, [&"a.png", &"b.JPG", &"c.heic", &"d.WebP", &"e.tiff"]);
    }

    #[test]
    fn a_window_should_take_its_own_picture_once() {
        let pictures = Pictures::default();
        pictures.keep("main", vec![1, 2, 3]);
        pictures.keep("other", vec![9]);
        let first = pictures.take("main").map(|p| p.bytes);
        let again = pictures.take("main").map(|p| p.bytes);
        assert_eq!((first, again), (Some(vec![1, 2, 3]), None));
    }

    #[test]
    fn encode_png_should_write_a_png_of_the_pixels_size() {
        let image = arboard::ImageData {
            width: 2,
            height: 1,
            bytes: Cow::Owned(vec![255, 0, 0, 255, 0, 0, 255, 255]),
        };
        let png = encode_png(&image).unwrap_or_default();
        let decoder = png::Decoder::new(std::io::Cursor::new(png));
        let size = decoder
            .read_info()
            .map(|reader| (reader.info().width, reader.info().height));
        assert_eq!(size.ok(), Some((2, 1)));
    }
}
