//! A document's edits through its window's engine: the webview's edit session sends an
//! op log, an undo or a redo, and gets what changed back. The engine draws the pages from the
//! edited file from then on; the history (labels, the saved point) stays in the webview.

use laminapdf_desktop_protocol::{DocId, EditCall, EditReport, FromEngine, HistoryWay, Password, Reversal, ToEngine};
use serde::{Deserialize, Serialize};

use super::{Engines, PageMeta, ask, needs_password, unexpected};
use crate::DesktopError;

/// What the webview asks of a document's edits: the protocol's `EditCall` as JSON tags it. The
/// pipe's format can't read an internally tagged enum, so the two stay apart.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum EditRequest {
    /// Apply an op log (`{ "v": 1, "ops": [ … ] }`) as one transaction.
    Apply { log: String },
    /// Undo the newest transaction.
    Undo,
    /// Redo the newest undone one.
    Redo,
    /// What a sanitise of `categories` (a JSON list) would remove, with nothing removed.
    PreviewSanitise { categories: String },
    /// Drop the rewrite a sanitise that removed only earlier versions asked for.
    CancelRewrite,
    /// Undo the protect or removal of protection waiting for the save.
    CancelEncryption,
    /// Redo the one the last undo took back.
    RedoProtection,
    /// Give the document's permissions password (wiped when dropped, never shown by `Debug`).
    AuthenticateOwner { password: Password },
    /// How the document is protected now.
    Security,
    /// Undo or redo `steps` transactions, drawing the pages once after the last.
    Walk { way: HistoryWay, steps: u32 },
}

/// Never shows an op log (a protect's holds its passwords) nor a password.
impl std::fmt::Debug for EditRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Apply { log } => write!(f, "Apply {{ log: <{} bytes> }}", log.len()),
            Self::PreviewSanitise { categories } => write!(f, "PreviewSanitise {{ categories: {categories} }}"),
            Self::AuthenticateOwner { password } => write!(f, "AuthenticateOwner {{ password: {password:?} }}"),
            Self::Undo => f.write_str("Undo"),
            Self::Redo => f.write_str("Redo"),
            Self::CancelRewrite => f.write_str("CancelRewrite"),
            Self::CancelEncryption => f.write_str("CancelEncryption"),
            Self::RedoProtection => f.write_str("RedoProtection"),
            Self::Security => f.write_str("Security"),
            Self::Walk { way, steps } => write!(f, "Walk {{ way: {way:?}, steps: {steps} }}"),
        }
    }
}

/// What an edit did, as the webview reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EditOutcome {
    /// Whether the document changed.
    pub changed: bool,
    /// How an undo or redo went: `applied`, `partial` or `skipped`.
    pub reversal: Option<Reversal>,
    /// The IDs of the pages whose content or attributes changed.
    pub touched: Vec<String>,
    /// The page order an op log reports, when it changed the page list.
    pub page_order: Option<Vec<String>>,
    /// Every page after the edit, in page order.
    pub pages: Vec<PageMeta>,
    /// The bookmarks the op log added, by ID.
    pub created_outline_items: Vec<String>,
    /// The annotations the op log added, by ID.
    pub created_annotations: Vec<String>,
    /// The outline's links were rewritten: read it again.
    pub outline_repaired: bool,
    /// What a sanitise removed or would remove: the SDK's `SanitiseReport`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sanitised: Option<serde_json::Value>,
    /// How the document is protected, for a security call or a permissions password.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub security: Option<serde_json::Value>,
    /// How each undo or redo of a walk went, in order; left out for any other call.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub walked: Vec<Reversal>,
}

impl From<EditReport> for EditOutcome {
    fn from(report: EditReport) -> Self {
        Self {
            changed: report.changed,
            reversal: report.reversal,
            touched: report.touched,
            page_order: report.page_order,
            pages: report
                .pages
                .into_iter()
                .map(|page| PageMeta::new(page.id, &page.size))
                .collect(),
            created_outline_items: report.created_outline_items,
            created_annotations: report.created_annotations,
            outline_repaired: report.outline_repaired,
            // The engine wrote it; a report it can't read is left out rather than failing the edit.
            sanitised: report.sanitised.and_then(|json| serde_json::from_str(&json).ok()),
            security: report.security.and_then(|json| serde_json::from_str(&json).ok()),
            walked: report.walked,
        }
    }
}

impl Engines {
    /// Applies, undoes or redoes an edit of `doc`, one of `window`'s documents.
    ///
    /// # Errors
    /// `edit-refused` with the op's error code (nothing changed); the engine's other failures.
    pub(crate) fn edit(&self, window: &str, doc: DocId, request: EditRequest) -> Result<EditOutcome, DesktopError> {
        self.check(window, doc)?;
        let call = match request {
            EditRequest::Apply { log } => EditCall::Apply { log },
            EditRequest::Undo => EditCall::Undo,
            EditRequest::Redo => EditCall::Redo,
            EditRequest::PreviewSanitise { categories } => EditCall::PreviewSanitise { categories },
            EditRequest::CancelRewrite => EditCall::CancelRewrite,
            EditRequest::CancelEncryption => EditCall::CancelEncryption,
            EditRequest::RedoProtection => EditCall::RedoProtection,
            EditRequest::AuthenticateOwner { password } => EditCall::AuthenticateOwner { password },
            EditRequest::Security => EditCall::Security,
            EditRequest::Walk { way, steps } => EditCall::Walk { way, steps },
        };
        match ask(&self.engine(window)?, |req| ToEngine::Edit { req, doc, call })? {
            FromEngine::Edited { report, .. } => Ok(EditOutcome::from(*report)),
            FromEngine::NeedsPassword { .. } => Err(needs_password()),
            other => Err(unexpected(&other)),
        }
    }
}
