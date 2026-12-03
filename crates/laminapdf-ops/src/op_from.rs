//! `From<…> for Op` for every op, so `Document::apply` and a transaction take an op by its own
//! type.
#![expect(
    deprecated,
    reason = "SetInfo is converted here; it stays, deprecated, so v1 op logs still apply"
)]

use crate::added::{
    AddBackground, AddContentObject, AddText, AddWatermark, ApplyBates, DeleteContentObject, DeletePageMark,
    SetHeaderFooter, UpdateContentObject, UpdatePageMark,
};
use crate::annot::{AddAnnot, AddReply, DeleteAnnot, FlattenAnnots, MarkRedaction, SetReviewState, UpdateAnnot};
use crate::attachments::{AttachFile, DeleteAttachment, UpdateAttachment};
#[cfg(feature = "content-edit")]
use crate::content::{EditContent, EditText, ReplaceText, SetAlt, SetTextStyle};
use crate::forms::{
    AddWidget, CreateField, DeleteField, FlattenForm, MoveWidget, RemoveWidget, RemoveXfa, RenameField,
    SetCalculationOrder, SetFieldBehaviour, SetFieldHidden, SetFieldValue, SetTabOrder, UpdateFieldDef,
};
use crate::info::SetInfo;
use crate::initial_view::SetInitialView;
use crate::labels::SetPageLabels;
use crate::link::{AddLink, DeleteLink, UpdateLink};
use crate::metadata::{
    RemoveConformanceClaims, RemoveMetadata, RemoveXmpProperty, ReplaceXmpPacket, SetMetadata, SetXmpProperty,
    UpdateSaveMetadata,
};
use crate::op::Op;
use crate::outline::{
    AddOutlineItem, DeleteNamedDestination, DeleteOutlineItem, MoveOutlineItem, RenameNamedDestination,
    SetNamedDestination, UpdateOutlineItem,
};
use crate::pages::{
    CropPages, DeletePages, DuplicatePages, InsertBlankPages, InsertPagesFrom, MergeDocuments, MovePages, ReplacePages,
    ResizePages, ReversePages, RotatePages, SetOrientation, SetPageBoxes,
};
use crate::rotate::RotatePage;
use crate::sanitise::{Sanitise, StripActiveContent, StripAnnotations, StripAttachments, StripMetadata};
use crate::security::{RemoveEncryption, SetEncryption};
use crate::sign::Sign;

impl From<SetInfo> for Op {
    fn from(op: SetInfo) -> Self {
        Self::SetInfo(op)
    }
}

impl From<SetMetadata> for Op {
    fn from(op: SetMetadata) -> Self {
        Self::SetMetadata(op)
    }
}

impl From<RemoveEncryption> for Op {
    fn from(op: RemoveEncryption) -> Self {
        Self::RemoveEncryption(op)
    }
}

impl From<SetEncryption> for Op {
    fn from(op: SetEncryption) -> Self {
        Self::SetEncryption(op)
    }
}

impl From<RemoveMetadata> for Op {
    fn from(op: RemoveMetadata) -> Self {
        Self::RemoveMetadata(op)
    }
}

impl From<RemoveConformanceClaims> for Op {
    fn from(op: RemoveConformanceClaims) -> Self {
        Self::RemoveConformanceClaims(op)
    }
}

impl From<UpdateSaveMetadata> for Op {
    fn from(op: UpdateSaveMetadata) -> Self {
        Self::UpdateSaveMetadata(op)
    }
}

macro_rules! op_from {
    ($($name:ident),*) => {
        $(impl From<$name> for Op {
            fn from(op: $name) -> Self {
                Self::$name(op)
            }
        })*
    };
}

op_from!(
    SetFieldValue,
    SetFieldHidden,
    CreateField,
    DeleteField,
    UpdateFieldDef,
    RenameField,
    MoveWidget,
    AddWidget,
    RemoveWidget,
    SetFieldBehaviour,
    SetCalculationOrder,
    SetTabOrder,
    FlattenForm,
    RemoveXfa,
    Sign,
    SetInitialView,
    AddOutlineItem,
    UpdateOutlineItem,
    MoveOutlineItem,
    DeleteOutlineItem,
    SetNamedDestination,
    RenameNamedDestination,
    DeleteNamedDestination,
    SetXmpProperty,
    RemoveXmpProperty,
    ReplaceXmpPacket,
    InsertBlankPages,
    DeletePages,
    MovePages,
    RotatePages,
    ReversePages,
    DuplicatePages,
    AddAnnot,
    InsertPagesFrom,
    ReplacePages,
    MergeDocuments,
    SetPageBoxes,
    CropPages,
    ResizePages,
    SetOrientation,
    UpdateAnnot,
    DeleteAnnot,
    AddReply,
    SetReviewState,
    FlattenAnnots,
    AddLink,
    UpdateLink,
    DeleteLink,
    AttachFile,
    UpdateAttachment,
    DeleteAttachment,
    AddContentObject,
    UpdateContentObject,
    DeleteContentObject,
    AddText,
    AddWatermark,
    AddBackground,
    SetHeaderFooter,
    ApplyBates,
    UpdatePageMark,
    DeletePageMark
);

#[cfg(feature = "content-edit")]
impl From<EditContent> for Op {
    fn from(op: EditContent) -> Self {
        Self::EditContent(op)
    }
}

#[cfg(feature = "content-edit")]
impl From<EditText> for Op {
    fn from(op: EditText) -> Self {
        Self::EditText(op)
    }
}

#[cfg(feature = "content-edit")]
impl From<ReplaceText> for Op {
    fn from(op: ReplaceText) -> Self {
        Self::ReplaceText(op)
    }
}

#[cfg(feature = "content-edit")]
impl From<SetTextStyle> for Op {
    fn from(op: SetTextStyle) -> Self {
        Self::SetTextStyle(op)
    }
}

#[cfg(feature = "content-edit")]
impl From<SetAlt> for Op {
    fn from(op: SetAlt) -> Self {
        Self::SetAlt(op)
    }
}

impl From<SetPageLabels> for Op {
    fn from(op: SetPageLabels) -> Self {
        Self::SetPageLabels(op)
    }
}

impl From<RotatePage> for Op {
    fn from(op: RotatePage) -> Self {
        Self::RotatePage(op)
    }
}

impl From<StripMetadata> for Op {
    fn from(op: StripMetadata) -> Self {
        Self::StripMetadata(op)
    }
}

impl From<StripAnnotations> for Op {
    fn from(op: StripAnnotations) -> Self {
        Self::StripAnnotations(op)
    }
}

impl From<StripAttachments> for Op {
    fn from(op: StripAttachments) -> Self {
        Self::StripAttachments(op)
    }
}

impl From<StripActiveContent> for Op {
    fn from(op: StripActiveContent) -> Self {
        Self::StripActiveContent(op)
    }
}

#[cfg(feature = "content-edit")]
impl From<crate::sanitise::StripHiddenContent> for Op {
    fn from(op: crate::sanitise::StripHiddenContent) -> Self {
        Self::StripHiddenContent(op)
    }
}

impl From<Sanitise> for Op {
    fn from(op: Sanitise) -> Self {
        Self::Sanitise(op)
    }
}

#[cfg(all(feature = "content-edit", laminapdf_unstable_redaction))]
impl From<crate::redaction::ApplyRedactions> for Op {
    fn from(op: crate::redaction::ApplyRedactions) -> Self {
        Self::ApplyRedactions(op)
    }
}

impl From<MarkRedaction> for Op {
    fn from(op: MarkRedaction) -> Self {
        Self::MarkRedaction(op)
    }
}
