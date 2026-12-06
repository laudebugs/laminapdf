//! The computer's fonts for Edit mode's font picker (E6h). The main process lists the faces in the
//! OS's font folders once, for the engines too (ADR 0008 §5, fonts), and hands the webview their
//! names and, for a face the person picks, its bytes. The webview never learns a path, and gets
//! the bytes only of a face whose licence lets a document embed it (`OS/2` `fsType`).

use std::sync::Arc;

use laminapdf_desktop_protocol::supervisor::FontServer as _;
use laminapdf_desktop_sandbox::{BackgroundFonts, PickableFace};
use serde::Serialize;
use tauri::Manager as _;

use crate::error::DesktopError;

/// The faces listed at start-up, shared with the engines.
pub(crate) struct SystemFontList(pub(crate) Arc<BackgroundFonts>);

/// One face as the webview sees it.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct SystemFont {
    id: u32,
    family: String,
    style: String,
    weight: u16,
    italic: bool,
    embeddable: bool,
}

impl From<PickableFace> for SystemFont {
    fn from(face: PickableFace) -> Self {
        Self {
            id: face.id,
            family: face.family,
            style: face.style,
            weight: face.weight,
            italic: face.italic,
            embeddable: face.embeddable,
        }
    }
}

/// Every face on the computer, once the scan at start-up has ended.
#[tauri::command]
pub(crate) async fn system_fonts(app: tauri::AppHandle) -> Result<Vec<SystemFont>, DesktopError> {
    let fonts = Arc::clone(&app.state::<SystemFontList>().0);
    let faces = tauri::async_runtime::spawn_blocking(move || fonts.pickable())
        .await
        .map_err(|error| DesktopError::Internal(error.to_string()))?;
    Ok(faces.into_iter().map(SystemFont::from).collect())
}

/// The bytes of face `id`, as a font file of its own; refused for a face whose licence forbids
/// embedding it.
#[tauri::command]
pub(crate) async fn system_font(app: tauri::AppHandle, id: u32) -> Result<tauri::ipc::Response, DesktopError> {
    let fonts = Arc::clone(&app.state::<SystemFontList>().0);
    let bytes = tauri::async_runtime::spawn_blocking(move || {
        let face = fonts.pickable().into_iter().find(|face| face.id == id);
        match face {
            None => Err(DesktopError::NoFont),
            Some(face) if !face.embeddable => Err(DesktopError::FontNotEmbeddable),
            Some(_) => fonts.read(id).map_err(DesktopError::Io),
        }
    })
    .await
    .map_err(|error| DesktopError::Internal(error.to_string()))??;
    Ok(tauri::ipc::Response::new(bytes))
}
