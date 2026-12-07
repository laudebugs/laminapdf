//! Attached files going in and out of a document (O14): the main process picks the files and reads
//! or writes them, and the engine keeps their bytes for the edit session or hands them back. A path
//! never reaches the webview, and neither do an attached file's bytes: Add file… answers each file's
//! name, size and date with the ID the engine keeps its bytes by, which an `attachFile` op names;
//! Save… asks the engine for the file, exactly as attached, and writes it where the person chooses.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use laminapdf_desktop_protocol::{DocId, MAX_FRAME, Query};
use serde::Serialize;
#[cfg(feature = "e2e")]
use tauri::Manager as _;
use tauri_plugin_dialog::DialogExt as _;

use crate::DesktopError;
use crate::engine::Engines;
use crate::save::write;

/// Room a request's header takes in a frame, so a file's bytes plus it stay under [`MAX_FRAME`].
const HEADER_ROOM: u64 = 1024;

/// One file the person picked to attach, as the webview reads it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PickedAttachment {
    /// The file's name, without its folder.
    name: String,
    /// The file's size in bytes.
    size: u64,
    /// When the file changed, in milliseconds since 1970, when the system says.
    #[serde(skip_serializing_if = "Option::is_none")]
    modified_ms: Option<u64>,
    /// The ID the engine keeps its bytes by, which an `attachFile` op names the file by; absent
    /// for a file too large to attach.
    #[serde(skip_serializing_if = "Option::is_none")]
    blob: Option<String>,
    /// The file is larger than the document can read back out (or a frame can carry): it isn't read.
    too_large: bool,
    /// The largest file, in bytes, that applied to this pick: the document's limit, or what one
    /// frame to the engine can carry when that is smaller. It is what a too large file is told.
    limit: u64,
}

/// Runs `work` off the async runtime's threads: it reads and writes files, and may wait for a dialog.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DesktopError> + Send + 'static,
) -> Result<T, DesktopError> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| DesktopError::Internal(error.to_string()))?
}

/// The files the person picks to attach, any kind, none when they cancel.
fn pick_files(window: &tauri::WebviewWindow) -> Result<Vec<PathBuf>, DesktopError> {
    // End-to-end builds: a scenario's queued fixture stands in for the dialog.
    #[cfg(feature = "e2e")]
    if let Some(path) = window.state::<crate::e2e::QueuedPick>().take() {
        return Ok(vec![path]);
    }
    window
        .dialog()
        .file()
        .set_parent(window)
        .blocking_pick_files()
        .unwrap_or_default()
        .into_iter()
        .map(|picked| {
            picked
                .into_path()
                .map_err(|error| DesktopError::Internal(error.to_string()))
        })
        .collect()
}

/// The file the person chooses to save an attached file as, suggested `name`, or `None` when they
/// cancel.
fn pick_target(window: &tauri::WebviewWindow, name: &str) -> Result<Option<PathBuf>, DesktopError> {
    // End-to-end builds: a scenario's queued path stands in for the dialog.
    #[cfg(feature = "e2e")]
    if let Some(path) = window.state::<crate::e2e::QueuedSaveAs>().take() {
        return Ok(Some(path));
    }
    let mut dialog = window.dialog().file().set_parent(window);
    if !name.is_empty() {
        dialog = dialog.set_file_name(name);
    }
    dialog
        .blocking_save_file()
        .map(tauri_plugin_dialog::FilePath::into_path)
        .transpose()
        .map_err(|error| DesktopError::Internal(error.to_string()))
}

/// Lets the person pick files to attach to this window's document `doc`, reads each one, and has
/// the engine keep its bytes for the edit session. A file the document couldn't read back out is
/// listed but not read. The bytes never go through the webview.
#[tauri::command]
pub(crate) async fn pick_attachments(
    window: tauri::WebviewWindow,
    engines: tauri::State<'_, Arc<Engines>>,
    doc: u32,
) -> Result<Vec<PickedAttachment>, DesktopError> {
    let engines = Arc::clone(&engines);
    blocking(move || {
        let label = window.label();
        let doc = DocId(doc);
        let limit: u64 = serde_json::from_str(&engines.query(label, doc, Query::AttachmentLimit)?)
            .map_err(|error| DesktopError::Internal(error.to_string()))?;
        let room = limit.min(u64::from(MAX_FRAME) - HEADER_ROOM);
        let mut picked = Vec::new();
        for path in pick_files(&window)? {
            let meta = std::fs::metadata(&path)?;
            let size = meta.len();
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
                .and_then(|since| u64::try_from(since.as_millis()).ok());
            let name = crate::opened::file_name(&path);
            if size > room {
                picked.push(PickedAttachment {
                    name,
                    size,
                    modified_ms,
                    blob: None,
                    too_large: true,
                    limit: room,
                });
                continue;
            }
            // Read no more than the room allows, plus one byte to see a file that grew since its size
            // was read: it is then too large, not a frame the engine would refuse.
            let mut bytes = Vec::new();
            std::fs::File::open(&path)?.take(room + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > room {
                picked.push(PickedAttachment {
                    name,
                    size: bytes.len() as u64,
                    modified_ms,
                    blob: None,
                    too_large: true,
                    limit: room,
                });
                continue;
            }
            let blob = engines.add_attachment(label, doc, &bytes.into())?;
            picked.push(PickedAttachment {
                name,
                size,
                modified_ms,
                blob: Some(blob),
                too_large: false,
                limit: room,
            });
        }
        Ok(picked)
    })
    .await
}

/// Writes the attached file `id` of this window's document `doc`, exactly as attached, to a file
/// the person chooses, suggested the name `suggested`. Returns the file's name, or `None` when the
/// dialog was cancelled. The engine reads the file out of the document and the main process puts it
/// in place, as a save does: the bytes never go through the webview.
#[tauri::command]
pub(crate) async fn save_attachment(
    window: tauri::WebviewWindow,
    engines: tauri::State<'_, Arc<Engines>>,
    doc: u32,
    id: String,
    suggested: String,
) -> Result<Option<String>, DesktopError> {
    let engines = Arc::clone(&engines);
    blocking(move || {
        let label = window.label();
        let doc = DocId(doc);
        let from = canonical(&engines.path_in(label, doc).ok_or(DesktopError::UnknownDocument)?);
        let Some(chosen) = pick_target(&window, &suggested)? else {
            return Ok(None);
        };
        // Compared as the file system sees them, so a link or a `..` can't name the open file twice.
        let to = canonical(&chosen);
        // A file open in the app is never replaced behind its document's back.
        if to == from || engines.open_from(&to).is_some() || engines.open_from(&chosen).is_some() {
            return Err(DesktopError::AlreadyOpen);
        }
        let written = engines.write_attachment(label, doc, id)?;
        let mut fill = |out: &mut dyn std::io::Write| engines.copy_save(label, doc, written.len, out);
        let result = write::create(&to, None, &mut fill);
        engines.drop_save(label, doc);
        result.map_err(DesktopError::Write)?;
        Ok(Some(crate::opened::file_name(&chosen)))
    })
    .await
}

/// `path` as the file system names it, links resolved; a file that doesn't exist yet by its folder's
/// name and its own, so the target of a save compares equal to a file already there.
fn canonical(path: &Path) -> PathBuf {
    if let Ok(found) = path.canonicalize() {
        return found;
    }
    match (path.parent(), path.file_name()) {
        (Some(folder), Some(name)) => folder
            .canonicalize()
            .map_or_else(|_| path.to_path_buf(), |folder| folder.join(name)),
        _ => path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own under the system's, removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("lamina-attachments-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&path).expect("makes the folder");
            Self(path)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_dot_dot_should_name_the_same_file_as_the_plain_path() {
        let scratch = Scratch::new("dots");
        let file = scratch.0.join("a.pdf");
        std::fs::write(&file, b"x").expect("writes");
        let roundabout = scratch.0.join("sub").join("..").join("a.pdf");
        std::fs::create_dir_all(scratch.0.join("sub")).expect("makes the folder");
        assert_eq!(canonical(&roundabout), canonical(&file));
    }

    #[test]
    fn a_file_that_does_not_exist_yet_should_be_named_by_its_folder() {
        let scratch = Scratch::new("new");
        let target = scratch.0.join("new.bin");
        assert_eq!(
            canonical(&target),
            scratch.0.canonicalize().expect("exists").join("new.bin")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_should_name_the_file_it_points_at() {
        let scratch = Scratch::new("link");
        let file = scratch.0.join("open.pdf");
        std::fs::write(&file, b"x").expect("writes");
        let link = scratch.0.join("alias.pdf");
        std::os::unix::fs::symlink(&file, &link).expect("links");
        assert_eq!(canonical(&link), canonical(&file));
    }
}
