//! Pictures for Edit mode from outside the webview (E6j): one dropped on a window from Finder,
//! Explorer or a file manager, and one on the OS clipboard, a copied picture or a copied picture
//! file. Tauri takes the OS's file drops before the webview sees them, and the webview can't read
//! a copied file, so the main process keeps each picture for its window under an id, and the
//! webview takes its bytes with `take_picture`: it never learns a path (ADR 0008 §6). The webview
//! decides what the picture is for: Edit mode takes and places it, converting a format the core
//! can't read, and any other mode names it as a file that doesn't open, without reading it.
//!
//! The main process decodes no file: a dropped or copied file's bytes go to the webview as they
//! are. A picture the clipboard holds as an image, rather than as a file, is decoded by arboard
//! (`AppKit` and `ImageIO` on macOS; the `image` crate's PNG and BMP decoders, which are
//! memory-safe Rust, on Linux and Windows) and written as PNG with the `png` crate. Neither links
//! a parser or a renderer of documents (ADR 0008 §3).

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::Serialize;
use tauri::{Emitter as _, EventTarget, Manager as _};

use crate::error::DesktopError;
use crate::open::file_name;

/// Sent to the window a picture was dropped on: [`Dropped`].
pub(crate) const PICTURE_EVENT: &str = "open://picture";

/// The largest picture read, in bytes: a photo from a phone or a camera is far smaller.
const LARGEST: u64 = 100 * 1024 * 1024;

/// How many pictures a window keeps that it hasn't taken: one it refuses (dropped outside Edit
/// mode) is never taken, and goes once newer ones come.
const KEPT: usize = 4;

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

/// A picture kept for a window until it takes it: a file, read only when the window asks for it,
/// or the clipboard's pixels as PNG, which the clipboard may not hold by then.
#[derive(Debug, PartialEq)]
enum Kept {
    File(PathBuf),
    Bytes(Vec<u8>),
}

/// One window's pictures, each under the id its event or answer named.
#[derive(Default)]
struct Kepts {
    next: u64,
    kept: VecDeque<(u64, Kept)>,
}

/// The pictures of each window, by its label.
#[derive(Default)]
pub(crate) struct Pictures(Mutex<BTreeMap<String, Kepts>>);

impl Pictures {
    /// Keeps `picture` for `label`, forgetting its oldest past [`KEPT`]; answers its id.
    fn keep(&self, label: &str, picture: Kept) -> u64 {
        let mut windows = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let window = windows.entry(label.to_owned()).or_default();
        let id = window.next;
        window.next += 1;
        window.kept.push_back((id, picture));
        while window.kept.len() > KEPT {
            window.kept.pop_front();
        }
        id
    }

    fn take(&self, label: &str, id: u64) -> Option<Kept> {
        let mut windows = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let window = windows.get_mut(label)?;
        let at = window.kept.iter().position(|(kept, _)| *kept == id)?;
        window.kept.remove(at).map(|(_, picture)| picture)
    }

    /// Forgets `label`'s pictures: its window closed.
    pub(crate) fn forget(&self, label: &str) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).remove(label);
    }
}

/// What [`PICTURE_EVENT`] carries: the file's name, the id `take_picture` takes it by, and where it
/// was dropped, in the window's CSS pixels.
#[derive(Debug, Clone, Serialize)]
struct Dropped {
    name: String,
    id: u64,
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

/// Keeps the picture `path`, dropped on `window` at `position` (physical pixels), and tells the
/// window. Its file is read only if the window takes it: in Edit mode, and not otherwise.
pub(crate) fn dropped(window: &tauri::Window, path: PathBuf, position: tauri::PhysicalPosition<f64>) {
    let at = position.to_logical::<f64>(window.scale_factor().unwrap_or(1.0));
    let name = file_name(&path);
    let id = window.state::<Pictures>().keep(window.label(), Kept::File(path));
    let target = EventTarget::webview_window(window.label());
    if let Err(error) = window.emit_to(
        target,
        PICTURE_EVENT,
        Dropped {
            name,
            id,
            x: at.x,
            y: at.y,
        },
    ) {
        tracing::warn!("could not tell the window about a dropped picture: {error}");
    }
}

/// The window's picture `id` as raw bytes: one dropped on it, or one `clipboard_picture` kept.
/// Taking it forgets it.
///
/// # Errors
/// [`DesktopError::NoPicture`] when the window keeps no picture `id`; [`DesktopError::Io`] when its
/// file can't be read, or is over 100 MiB.
#[tauri::command]
pub(crate) async fn take_picture(window: tauri::WebviewWindow, id: u64) -> Result<tauri::ipc::Response, DesktopError> {
    let picture = window
        .state::<Pictures>()
        .take(window.label(), id)
        .ok_or(DesktopError::NoPicture)?;
    let bytes = match picture {
        Kept::Bytes(bytes) => bytes,
        Kept::File(path) => tauri::async_runtime::spawn_blocking(move || read_picture(&path))
            .await
            .map_err(|error| DesktopError::Internal(error.to_string()))??,
    };
    Ok(tauri::ipc::Response::new(bytes))
}

/// What `clipboard_picture` found: a picture's name, and the id `take_picture` takes it by; or,
/// without an id, the name of a copied file that isn't a picture.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Clipped {
    name: String,
    id: Option<u64>,
}

/// Reads the OS clipboard's picture for the window and keeps it for `take_picture`: the first
/// copied picture file, else a copied picture, written as PNG. Answers `None` when the clipboard
/// holds neither.
///
/// # Errors
/// [`DesktopError::Internal`] when the clipboard can't be opened or its pixels can't be written.
#[tauri::command]
pub(crate) async fn clipboard_picture(window: tauri::WebviewWindow) -> Result<Option<Clipped>, DesktopError> {
    let read = tauri::async_runtime::spawn_blocking(read_clipboard)
        .await
        .map_err(|error| DesktopError::Internal(error.to_string()))??;
    Ok(read.map(|clip| match clip {
        Clip::Picture(name, picture) => Clipped {
            name,
            id: Some(window.state::<Pictures>().keep(window.label(), picture)),
        },
        Clip::NotPicture(name) => Clipped { name, id: None },
    }))
}

/// What the clipboard holds, for Edit mode.
enum Clip {
    /// A picture, by its name.
    Picture(String, Kept),
    /// Copied files, none of them a picture: the first one's name.
    NotPicture(String),
}

/// The clipboard's picture: a copied picture file, or a copied picture as PNG. Copied files that
/// aren't pictures are named, never read as pixels: macOS offers a copied file's icon as an image.
fn read_clipboard() -> Result<Option<Clip>, DesktopError> {
    let mut clipboard = arboard::Clipboard::new().map_err(|error| DesktopError::Internal(error.to_string()))?;
    if let Ok(files) = clipboard.get().file_list()
        && let Some(first) = files.first()
    {
        let name = file_name(first);
        return Ok(Some(match files.into_iter().find(|path| is_picture(path)) {
            Some(path) => Clip::Picture(file_name(&path), Kept::File(path)),
            None => Clip::NotPicture(name),
        }));
    }
    match clipboard.get_image() {
        Ok(image) => {
            let png = encode_png(&image).map_err(|error| DesktopError::Internal(error.to_string()))?;
            Ok(Some(Clip::Picture(PASTED.to_owned(), Kept::Bytes(png))))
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
    fn a_window_should_take_each_of_its_own_pictures_once_by_its_id() {
        let pictures = Pictures::default();
        let first = pictures.keep("main", Kept::Bytes(vec![1]));
        let second = pictures.keep("main", Kept::Bytes(vec![2]));
        let other = pictures.keep("other", Kept::Bytes(vec![9]));
        let taken = [
            pictures.take("main", second),
            pictures.take("main", first),
            pictures.take("main", first),
            pictures.take("main", other),
        ];
        assert_eq!(
            taken,
            [Some(Kept::Bytes(vec![2])), Some(Kept::Bytes(vec![1])), None, None]
        );
    }

    #[test]
    fn a_window_should_keep_only_its_newest_pictures() {
        let pictures = Pictures::default();
        let ids: Vec<u64> = (0..=KEPT)
            .map(|_| pictures.keep("main", Kept::Bytes(vec![1])))
            .collect();
        let oldest = ids.first().map(|id| pictures.take("main", *id));
        let newest = ids.last().map(|id| pictures.take("main", *id));
        assert_eq!((oldest, newest), (Some(None), Some(Some(Kept::Bytes(vec![1])))));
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
