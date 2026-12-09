//! Lamina PDF: create, read, edit and save PDFs, in pure Rust, bytes in and bytes out.
//!
//! An invoice, built, saved, reopened, edited and saved again:
//!
//! ```
//! # #[cfg(feature = "text")] {
//! use laminapdf::{
//!     BuildOptions, Builder, CancelToken, Color, Document, FillRule, LinkTarget, MetadataPatch, Op, OpenOptions,
//!     PageSize, PointPt, Pt, RectPt, SaveMode, SaveOptions, SetMetadata, Standard14, StrokeStyle,
//! };
//!
//! let at = PointPt::from_points;
//! let mut b = Builder::new(BuildOptions::new().with_id(*b"invoice-0000-042"));
//! let font = b.font_bytes(include_bytes!("../../../fixtures/fonts/NotoSans-Regular.ttf").to_vec())?;
//! let bold = b.standard_font(Standard14::HelveticaBold)?;
//! let mut page = b.page(PageSize::A4);
//! let s = page.surface(); // page space: points from the top-left, y down; `at.y` is the baseline
//! s.text("Invoice 42", &bold, Pt::new(24.0), at(56.0, 80.0))?;
//! for (row, (item, amount)) in [("Widgets × 3", "€ 36.00"), ("Delivery", "€ 4.50")].iter().enumerate() {
//!     let y = 140.0 + 24.0 * row as f64;
//!     s.text(item, &font, Pt::new(11.0), at(56.0, y))?;
//!     s.text(amount, &font, Pt::new(11.0), at(460.0, y))?;
//! }
//! s.stroke_color(Color::gray(0.6))
//!     .path(|p| {
//!         p.move_to(at(56.0, 196.0)).line_to(at(539.0, 196.0));
//!     })
//!     .stroke(&StrokeStyle::default());
//! s.fill_color(Color::hex("#1e78c8")?)
//!     .path(|p| {
//!         p.rect(RectPt::from_xywh(Pt::new(0.0), Pt::new(0.0), Pt::new(595.0), Pt::new(12.0)));
//!     })
//!     .fill(FillRule::NonZero);
//! s
//!     .text("Pay online", &font, Pt::new(11.0), at(56.0, 230.0))?
//!     .link(LinkTarget::Uri("https://example.com/pay/42".into()), None);
//! page.finish()?;
//! let mut doc = b.finish()?; // a Document, not bytes
//! let bytes = doc.save(&SaveOptions::new())?.bytes;
//!
//! // Later: open the bytes, edit with ops (undoable, serialisable), save incrementally.
//! let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
//! assert_eq!((doc.page_count()?, doc.page_info(0)?.width.round()), (1, 595.0));
//! doc.apply(vec![Op::from(SetMetadata::new(MetadataPatch::new().subject(Some("Paid")), None))])?;
//! let options = SaveOptions::new().with_mode(SaveMode::Incremental);
//! let updated = doc.save(&options)?;
//! assert_eq!(doc.info()?.subject.as_deref(), Some("Paid"));
//! assert!(updated.bytes.len() > updated.report.append_offset().unwrap_or(0) as usize);
//! # }
//! # Ok::<(), laminapdf::Error>(())
//! ```
//!
//! # What is here
//!
//! * [`Document`]: [`open_bytes`](Document::open_bytes) → reads ([`page_count`](Document::page_count),
//!   [`page_info`](Document::page_info), [`info`](Document::info),
//!   [`metadata`](Document::metadata), [`warnings`](Document::warnings)) → edits
//!   ([`apply`](Document::apply) a list of [`Op`]s as one transaction, such as
//!   [`SetMetadata`] and [`RemoveMetadata`], which keep Info and XMP in step;
//!   [`undo`](Document::undo), [`redo`](Document::redo)) → [`plan`](Document::plan) shows how a
//!   save would go → [`save`](Document::save) with [`SaveOptions`] (incremental or a full
//!   rewrite, planned around signatures; [`SaveOptions::with_metadata_date`] stamps the
//!   save-time metadata).
//! * [`Builder`] (feature `text`, on by default): pages, paths, colour, images, shaped text in
//!   any script, text boxes, links, outlines, page labels and metadata, tagged PDF
//!   ([`Surface::tag`], [`Surface::figure`], [`Surface::artifact`]; [`Tag`], [`TagKind`]),
//!   finishing into a [`Document`].
//! * [`Error`]: one error type with a stable [`code`](Error::code), a [`kind`](Error::kind),
//!   a [`hint`](Error::hint), a [`location`](Error::location) and a
//!   [`docs_url`](Error::docs_url), serialising to the [ADR 0026] object ([`Diagnostic`]);
//!   [`Warning`] likewise.
//! * Jobs ([ADR 0028]): long work is a [`SaveJob`] stepped with a [`Budget`] of work units
//!   and stopped by a [`CancelToken`]; every step checks the document's revision.
//!
//! # Rules this API follows
//!
//! The façade is what every binding wraps one-to-one ([ADR 0028] §1): no lifetimes or
//! borrowed returns on [`Document`] (pages are addressed by index or [`PageId`]), no generics
//! or closures in its signatures, owned records of strings and numbers (`u32` counts), bytes
//! in and out as `Vec<u8>`, cursors instead of iterators ([`WarningCursor`]), one error type,
//! and jobs instead of callbacks. [`Document`] is `Send` but not `Sync`: the lock, when one
//! is needed, lives in the edge crate ([ADR 0028] §2). The [`Builder`] is the Rust form of
//! the builder (borrowed page builders, closures for paths); the edge crates define its
//! binding form.
//!
//! Coordinates are points from the top-left of the displayed page, y down ([ADR 0027]).
//! Output is byte-deterministic: the same calls give the same bytes on every platform.
//!
//! # Features
//!
//! * `build`: the builder without text (`laminapdf-build`): pages, paths, colour, images,
//!   links, navigation and metadata; the WASM base module's builder (ADR 0016 §4).
//! * `text` (default; implies `build`): fonts and text (`laminapdf-text`). Without either, the
//!   crate opens, reads, edits and saves only.
//!
//! This crate is part of Lamina PDF's pure core: no file system, network, clocks or threads.
//!
//! [ADR 0026]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0026-error-and-diagnostic-contract.md
//! [ADR 0027]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0027-coordinates-units-and-page-indexing.md
//! [ADR 0028]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0028-facade-rules-jobs-and-cancellation.md
#![forbid(unsafe_code)]

mod added_content;
mod annotations;
mod attachments;
#[cfg(feature = "build")]
mod builder;
mod codes;
mod comments;
#[cfg(feature = "content-edit")]
mod content;
mod contents_page;
mod data;
mod document;
mod encryption;
mod error;
#[cfg(feature = "extract")]
pub mod extract;
mod flatten;
mod fonts;
mod form_actions;
mod form_behaviour;
mod form_data;
mod forms;
/// Generated by `cargo xtask gen codes` from `fixtures/codes.json`; never edited by hand.
#[cfg(feature = "explain")]
mod generated {
    #[rustfmt::skip]
    pub(crate) mod explain;
}
mod drawing_marks;
mod initial_view;
mod inspect;
mod interchange;
mod job;
mod links;
mod marks;
mod metadata;
mod navigation;
mod navigation_export;
#[cfg(feature = "extract")]
mod page_bands;
#[cfg(feature = "content-edit")]
mod page_readings;
mod page_setup;
mod pages;
mod properties;
#[cfg(feature = "extract")]
mod redaction;
#[cfg(feature = "content-edit")]
mod redaction_review;
#[cfg(feature = "extract")]
pub mod reveal;
mod stamps;
mod text_boxes;
/// Flowing layout ([ADR 0032]): `laminapdf-build`'s flow layer, for [`Builder::flow`].
///
/// [ADR 0032]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0032-flowing-layout-and-document-inputs.md
#[cfg(feature = "text")]
pub mod flow {
    pub use laminapdf_build::flow::*;
}
/// Markdown in, flowing pages out ([ADR 0032] §6): `laminapdf-build`'s Markdown front end, for
/// [`Builder::markdown`].
///
/// [ADR 0032]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0032-flowing-layout-and-document-inputs.md
#[cfg(feature = "markdown")]
pub mod markdown {
    pub use laminapdf_build::markdown::*;
}
mod revisions;
mod save_plan;
#[cfg(feature = "sign")]
mod signing;
mod structure;
#[cfg(feature = "text")]
mod summary;
#[cfg(feature = "text")]
mod summary_warning;
#[cfg(feature = "text")]
mod summary_words;
#[cfg(feature = "sign")]
mod validation;
mod warning;
// What `fixtures/codes.json` lists, for the kind tests.
#[cfg(test)]
use laminapdf_test_fixtures::codes as test_codes;

pub use annotations::{AnnotationGeometry, PageAnnotation};
pub use comments::{CommentPart, PageComment};
#[cfg(feature = "content-edit")]
pub use content::{PageObject, PathDetails};
#[cfg(feature = "text")]
pub use contents_page::ContentsFonts;
pub use contents_page::{ContentsListing, ContentsOptions, ContentsPage, ListedEntry, PlacedEntry};
pub use document::{Document, DocumentInfo, Edited, PageInfo, ReferenceEdit, ReferenceEditKind, Saved};
pub use encryption::{EncryptionInfo, OpenedWith};
pub use error::{CoreError, Error, Result};
pub use flatten::FlattenScope;
pub use form_actions::{SubmitFormat, SubmitMethod, SubmitRequest, SubmitTarget, SubmittedField};
pub use form_behaviour::FieldCheck;
pub use form_data::{FORM_DATA_SCHEMA, FillOptions, FormDataFormat, FormDataReport, RefusedField};
pub use forms::{FieldInfo, FormFields, PageTabOrder, TabStop, WidgetInfo};
#[cfg(feature = "explain")]
pub use generated::explain::explain;
pub use initial_view::{ArticleThread, OpenTarget, OpeningView, ThreadPart};
pub use inspect::{CosValue, InspectedObject, StreamBytes, StreamFacts, StreamView};
pub use interchange::{
    CommentFormat, CommentMarkdownOptions, ExportComments, ExportCommentsOptions, ImportCommentsOptions, ImportMode,
    ImportSummary, ImportWarning, SkipCause, SkippedComment,
};
#[cfg(feature = "content-edit")]
pub use laminapdf_content::{ContentObjectKind, NotEditable};
pub use laminapdf_cos::Cipher;
pub use laminapdf_model::FontEncoding;
pub use links::{LinkTo, PageLink};
pub use metadata::XmpText;
pub use navigation::{NamedDestination, OutlineNode, PageTarget, PageTargetView};
#[cfg(feature = "schema")]
pub use navigation_export::navigation_schemas;
pub use navigation_export::{DocumentLink, LINKS_SCHEMA, OUTLINE_SCHEMA};
pub use page_setup::{OwnBoxes, PageGeometry};
pub use properties::{
    DocumentContents, DocumentPermissions, DocumentProperties, EncryptionSummary, FontSummary, ToUnicodeCoverage,
};
pub use revisions::RevisionSummary;
pub use structure::{StructureKid, StructureNode};
#[cfg(feature = "text")]
pub use summary::{SummaryLayout, SummaryOptions, SummaryPaper};
#[cfg(feature = "text")]
pub use summary_warning::{PageNotDrawn, SummaryWarning};
#[cfg(feature = "text")]
pub use summary_words::SummaryWords;

/// The JSON Schema of the error and warning object, `laminapdf.error/1` (ADR 0026 §1), as
/// `cargo xtask gen codes` writes it. Tools that embed it in schemas of their own, such as
/// `laminapdf mcp`'s output schemas, read it from here.
///
/// Added in 0.2.0.
pub const ERROR_SCHEMA: &str = include_str!("../schemas/error.schema.json");
pub use job::{Budget, CancelToken, Phase, SaveJob, Step};
/// The error of the builder's own methods (`Surface`, `PageBuilder` and the rest come from
/// `laminapdf-build` as they are, ADR 0028): `?` turns it into [`Error`].
#[cfg(feature = "build")]
pub use laminapdf_build::Error as BuildError;
pub use laminapdf_syntax::{DOCS_URL_BASE, DOCS_URL_SUFFIX, Diagnostic, ErrorCode, WarningCode, did_you_mean};
#[cfg(feature = "extract")]
pub use page_bands::{BandRun, PageBands};
pub use pages::{ExportJob, MergeJob};
#[cfg(feature = "extract")]
pub use redaction::RedactionWarning;
pub use text_boxes::{EditWarning, TextBox};
pub use warning::{Warning, WarningCursor};

pub use laminapdf_cos::{ByteSource, ErrorKind, Limit, Limits, Location, ObjectLocation, OpenOptions, Position};
pub use laminapdf_model::xmp::{ExtensionProperty, LangText, PdfaClaim, XmpReal, XmpValue};
pub use laminapdf_model::{
    ActionTrigger, FieldAction, FieldSelection, FormAction, HideTarget, NamedAction, SubmitFlags, SubmitForm,
};
pub use laminapdf_model::{
    AfRelationship, AttachedFile, AttachmentBytes, AttachmentHolder, AttachmentId, Checksum, Collection,
    CollectionField, CollectionFieldKind, CollectionFile, CollectionValue, CollectionView,
};
pub use laminapdf_model::{AnnotDetails, SoundEncoding, SoundFormat};
pub use laminapdf_model::{
    AnnotId, AnnotState, BrokenThread, ChoiceOption, FieldFlags, FieldId, FieldKind, FieldValue, LabelStyle, Matrix,
    PageId, PageLayout, PageMode, PagePosition, PageSize, PdfDate, PointPt, Pt, RectPt, Rotation, SiblingPosition,
    StateModel, UserSpaceRect, WindowPreferences,
};
pub use laminapdf_model::{
    Behaviour, CalculateFunction, DatePattern, FieldBehaviour, FieldTrigger, FormScript, InvalidValue, NegativeStyle,
    NumberFormat, PercentFormat, RangeValidate, ScriptLocation, ScriptState, SeparatorStyle, ShownValue,
    SimpleCalculate, SpecialFormat,
};
pub use laminapdf_model::{
    ColorProfile, ColorProfiles, ConformanceClaims, IccHeader, ObjectEntry, ObjectKind, OutputIntent, Referrer, Tabs,
};
pub use laminapdf_model::{LockAction, SeedEntry, SignatureLock, SignatureSeed};
pub use laminapdf_model::{XDP_PACKET, Xfa, XfaKind, XfaPacket, XfaSignal};
#[expect(deprecated, reason = "SetInfo stays public so v1 op logs still apply")]
pub use laminapdf_ops::{
    AddAnnot, AddLink, AddOutlineItem, AddReply, Anchor, AnnotColor, AnnotCommon, AnnotFont, AnnotSpec, AnnotSpecPatch,
    BlobId, Border, BorderStyle, Callout, Caret, CaretPatch, CaretSymbol, Carry, ChildItems, ConformanceWarning,
    CropMargins, CropPages, DeleteAnnot, DeleteLink, DeleteNamedDestination, DeleteOutlineItem, DeletePages,
    DestinationUse, DestinationView, DocumentMetadata, DuplicatePages, ExplicitDestination, FieldChange, FieldClash,
    FieldOutcome, FlattenAnnots, FlattenForm, FlattenIntent, FreeText, FreeTextIntent, FreeTextPatch, InfoPatch, Ink,
    InkPatch, InkStroke, InsertBlankPages, InsertPagesFrom, Leader, LineEnding, LineMark, LinePatch, MarkupKind,
    MergeDocuments, MergeInput, MergeOptions, MergeSource, MetadataKey, MetadataPatch, MetadataSource,
    ModificationClass, MoveOutlineItem, MovePages, Note, NoteIcon, NotePatch, Offset, Op, OpLog, Opacity, OpenAt,
    OpenZoom, OrientationMethod, OutlineMerge, OutlineStyle, OutlineTarget, PacketStatus, PageBoxes, PageLabelRange,
    PageOrientation, Poly, PolyKind, PolyPatch, PopupSpec, ReferenceOutcome, ReferencePolicy, RemoveConformanceClaims,
    RemoveMetadata, RemoveXfa, RemoveXmpProperty, RenameLinks, RenameNamedDestination, RenamedDestination,
    ReplacePages, ReplaceXmpPacket, ResizeMode, ResizePages, ReversePages, Reverted, ReviewState, Rgb, RichText,
    RotateMode, RotatePage, RotatePages, SetFieldValue, SetInfo, SetInitialView, SetMetadata, SetNamedDestination,
    SetOrientation, SetPageBoxes, SetPageLabels, SetReviewState, SetXmpProperty, Shape, ShapeKind, ShapePatch,
    SourceId, SplitBy, StandardFamily, StructureName, StructureRename, TextAlign, TextMarkup, TextMarkupPatch,
    TextSpan, UndoOutcome, UpdateAnnot, UpdateLink, UpdateOutlineItem, WindowPreferencesPatch,
};
pub use laminapdf_ops::{
    AddBackground, AddContentObject, AddText, AddWatermark, AddedObject, Alt, ApplyBates, BatesSpec, ContentId,
    ContentLayer, ContentObjectSpec, DeleteContentObject, DeletePageMark, HeaderFooterSpec, MarkContent, MarkMargins,
    PageMark, PageMarkInfo, PathSpec, SetHeaderFooter, Slot, Stroke, StrokeDash, TagChoice, TextBlock,
    UpdateContentObject, UpdatePageMark, WatermarkSpec,
};
pub use laminapdf_ops::{
    AddWidget, ButtonAction, CalculateSpec, CreateField, DeleteField, FieldOption, FieldSpec, FieldTextStyle,
    FormatSpec, FunctionSpec, LockSpec, MoveWidget, NegativeSpec, RemoveWidget, RenameField, SeedValue, SeparatorSpec,
    SetCalculationOrder, SetFieldBehaviour, SetTabOrder, SpecialSpec, SubmitEncoding, TabOrderSpec, UpdateFieldDef,
    ValidateSpec, WidgetSpec,
};
pub use laminapdf_ops::{
    AttachFile, AttachTarget, AttachmentHeld, DeleteAttachment, EmbeddedFileRight, UpdateAttachment,
};
pub use laminapdf_ops::{
    AttachmentIcon, DynamicStamp, FileAttachment, FileAttachmentPatch, FileToAttach, Stamp, StampKind, StampName,
    StampStyle,
};
#[cfg(feature = "content-edit")]
pub use laminapdf_ops::{
    Baseline, ContentEdit, ContentTextRun, EditContent, EditText, LineSetting, ObjectRef, PaintSetting, PathOutline,
    PathStep, ReplaceText, SetAlt, SetTextStyle, StackPosition, StripHiddenContent, TextReplacement, TextRunRef,
};
pub use laminapdf_ops::{DigestAlgorithm, DocMdpLevel, PadesLevel, Sign, SignParams, SignTarget, SubFilter};
pub use laminapdf_ops::{EncryptionPermissions, PrintPermission, RemoveEncryption, Secret, SetEncryption};
pub use laminapdf_ops::{Fidelity, SubstituteKind, TextEditReport, TextSubstitution};
pub use laminapdf_ops::{
    KeptItem, KeptKind, Removed, RemovedKind, Sanitise, SanitiseCategory, SanitiseReport, SanitiseWarning,
    StripActiveContent, StripAnnotations, StripAttachments, StripMetadata,
};
pub use laminapdf_ops::{MarkRedaction, Redact, RedactArea, RedactLook, RedactPatch};
#[cfg(feature = "content-edit")]
pub use laminapdf_ops::{MarkReview, RedactTerm, SelectionWarning, TermKind};
pub use laminapdf_save::{
    ConstraintKind, DocMdpPermission, IncrementalOutput, MetadataUpdate, Renumber, Restriction, RewriteReason,
    SaveMode, SaveOptions, SaveReport, SignatureInfo, SignatureKind, Violation, XrefEol, XrefKind,
};
#[cfg(feature = "software-signer")]
pub use laminapdf_sign::SoftwareSigner;
#[cfg(feature = "software-verifier")]
pub use laminapdf_sign::SoftwareVerifier;
#[cfg(feature = "sign")]
pub use laminapdf_sign::{
    AttackPattern, CertificateInfo, ChangeClass, ChangeReason, CryptoVerdict, HashAlgorithm, ModificationLevel,
    PreparedSignature, RecordingVerifier, ReplayVerifier, RevisionChange, RevocationData, RevocationStatus, SignError,
    SignatureAlgorithm, SignatureClaims, SignatureCoverage, SignatureFormat, SignatureIntegrity, SignatureReport,
    SignatureTrust, SignatureVerifier, Signer, SignerInfo, SigningTime, TrustAnchor, ValidateOptions, VerifyOutcome,
    VerifyRequest, VerifyScheme,
};
#[cfg(feature = "content-edit")]
pub use redaction_review::{PageRedactMark, PageRedactSelection, PageRedactStretch};
pub use save_plan::PlannedSave;

#[cfg(feature = "build")]
pub use builder::{Builder, images_to_pdf};
/// A font registered with a [`Builder`], to draw text with ([`Surface::text`]).
#[cfg(feature = "text")]
pub use laminapdf_build::FontHandle;
#[cfg(feature = "text")]
pub use laminapdf_build::{
    Alignment, Direction, EmbedPolicy, Feature, LineBox, Overflow, Standard14, TextBoxOptions, TextLayout,
    TextRenderMode, TextRun,
};
#[cfg(feature = "build")]
pub use laminapdf_build::{
    Artifact, ArtifactKind, Attachment, BlendMode, BuildOptions, Color, ContentKind, Dash, ElementId, FillRule, Fit,
    IccProfile, Image, ImageFormat, ImagePages, ImagesOptions, LineCap, LineJoin, LinkTarget, Metadata, Orientation,
    OutlineEntry, OutlineItemId, PageBuilder, PageEdge, PageLabel, PathBuilder, PdfVersion, PendingPath, PngOptions,
    Profile, StrokeStyle, Surface, TableScope, Tag, TagDiagnostic, TagKind, ViewerPreferences,
};
/// The error of [`Font`]'s own methods (`from_bytes`, `from_collection`, `instance`): `Font`
/// comes from `laminapdf-text` as it is, like the builder's types, and `?` turns it into
/// [`Error`].
#[cfg(feature = "text")]
pub use laminapdf_text::Error as TextError;
/// A font loaded from its bytes (TrueType, OpenType/CFF, collections, variable instances).
#[cfg(feature = "text")]
pub use laminapdf_text::Font;
/// A four-byte OpenType tag (`wght`, `liga`, `cv01`): a variation axis for [`Font::instance`] (`OpenTypeTag::WEIGHT`)
/// or a [`Feature`]'s.
#[cfg(feature = "text")]
pub use laminapdf_text::OpenTypeTag;
