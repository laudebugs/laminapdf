//! [`SavePlanner`] and [`SavePlan`] ([ADR 0007] §1–§3): what restricts a save, and how it
//! goes.
//!
//! [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md

use std::collections::BTreeMap;

use laminapdf_model::{AnnotId, AttachmentHolder, AttachmentId, FieldId};
use laminapdf_ops::{AnnotRight, AuthoredField, ConformanceWarning, ModificationClass, Op};

use crate::constraint::{Restriction, RewriteReason, SaveConstraint, SignatureInfo, Violation};
use crate::detect::{self, Patches, Signatures};
use crate::error::{Result, SaveError};
use crate::lock::at_or_below;
use crate::options::{SaveMode, SaveOptions};
use crate::resolve::resolve;
#[cfg(feature = "page-checks")]
use crate::widgets::WidgetIndex;

/// Inspects a document for everything that restricts saving it ([ADR 0007] §2): its
/// signatures and their `DocMDP`, `FieldMDP` and UR3 restrictions, why only a full rewrite would
/// be safe, and which pending changes the restrictions forbid. Planning is separate from
/// writing, so the UI can show every restriction and every signature at risk first;
/// [`Save::save`](crate::Save::save) plans again itself.
///
/// ```
/// use laminapdf_ops::{Document, MetadataPatch, Origin, SetMetadata};
/// use laminapdf_save::{ConstraintKind, SaveMode, SaveOptions, SavePlanner};
/// # use laminapdf_cos::{Dict, Object};
/// # use laminapdf_save::test_support::Writer;
/// # let mut w = Writer::new(1, 7);
/// # let pages = w.add([("Type", Object::name("Pages")), ("Kids", Vec::new().into()), ("Count", 0.into())].into_iter().collect::<Dict>());
/// # let root = w.add([("Type", Object::name("Catalog")), ("Pages", pages.into())].into_iter().collect::<Dict>());
/// # let bytes = w.finish(&[("Root", root)].into_iter().collect())?;
///
/// let mut doc = Document::open(bytes, Default::default())?;
/// doc.apply_all(Origin::Local, [SetMetadata::new(MetadataPatch::new().title(Some("Report")), None).into()])?;
///
/// let planner = SavePlanner::new(&doc)?;
/// assert_eq!(planner.constraint().kind(), ConstraintKind::Free);
/// let plan = planner.plan(&SaveOptions::new())?;
/// assert_eq!((plan.mode(), plan.would_invalidate().len()), (SaveMode::Incremental, 0));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
///
/// Added in 0.2.0.
#[derive(Debug, Clone)]
pub struct SavePlanner {
    signatures: Signatures,
    /// Which fields have widgets on which pages: read only when a signature has a field or a
    /// field lock, for the field-level checks of page ops.
    #[cfg(feature = "page-checks")]
    widgets: Option<WidgetIndex>,
    constraint: SaveConstraint,
    conformance: Vec<ConformanceWarning>,
    packet_rewritten: bool,
    /// A sanitising op removed the metadata, which the save-time stamp must not write back.
    metadata_stripped: bool,
    /// Under usage rights, the attachments whose deletion would rewrite a page's `/AF`, then
    /// those whose deletion would rewrite an annotation's (read only when a usage-rights
    /// signature exists; a list, as documents hold few).
    held_by_pages: Vec<AttachmentId>,
    held_by_annotations: Vec<AttachmentId>,
    /// Under a field lock or a signed field, every form field's fully qualified name (a field
    /// sharing its name with another listed under each ID), for the field-level checks of form
    /// and authoring ops.
    field_names: BTreeMap<FieldId, String>,
    /// Under the same condition, the field each widget belongs to, for authoring ops that name a
    /// widget (`MoveWidget`, `RemoveWidget`).
    widget_fields: BTreeMap<AnnotId, FieldId>,
    /// What the document's encryption allows the save.
    protection: Protection,
}

/// The document's encryption as the planner sees it (E11 plan §2.2, §5).
#[derive(Debug, Clone, Copy)]
struct Protection {
    /// The document is encrypted and no new handler is pending: dropping the protection
    /// (`remove_encryption`) then needs a full rewrite.
    kept: bool,
    /// A [`RemoveEncryption`](laminapdf_ops::RemoveEncryption) is pending: the save drops the
    /// protection whatever the options say.
    removing: bool,
    /// The document is encrypted and whoever opened it may not change its protection
    /// ([`laminapdf_cos::Document::may_change_security`]).
    locked: bool,
}

impl Protection {
    /// `doc`'s encryption as a save sees it.
    fn of(doc: &laminapdf_ops::Document) -> Self {
        let cos = doc.cos();
        Self {
            kept: cos.is_encrypted() && doc.pending_encryption().is_none(),
            removing: doc.removes_encryption(),
            locked: cos.is_encrypted() && !cos.may_change_security(),
        }
    }

    /// The plan for `constraint` under `options`, as this protection allows: refuses what the
    /// writers would, and adds the full rewrite that dropping the protection needs.
    fn resolve_plan(self, mut constraint: SaveConstraint, options: &SaveOptions) -> Result<SavePlan> {
        let Self { kept, removing, locked } = self;
        if locked && (options.remove_encryption() || removing || !kept) {
            // What the writers refuse (E11 plan §2.2), said before a mode is picked.
            return Err(SaveError::Ops(laminapdf_ops::Error::OwnerPasswordRequired));
        }
        if (options.remove_encryption() || removing) && kept {
            // Only a rewrite can drop the protection.
            constraint.rewrite_reasons.push(RewriteReason::EncryptedBase);
        }
        SavePlan::resolve(constraint, options)
    }
}

/// What a save of the document's changes must do, read from the document alone.
struct PendingSave {
    /// Why only a full rewrite is safe.
    rewrite_reasons: Vec<RewriteReason>,
    /// Whether there is anything to save: an object changed, protection set or removed, or a
    /// rewrite requested.
    dirty: bool,
}

/// What a save of `doc`'s changes must do.
fn pending_save(doc: &laminapdf_ops::Document) -> PendingSave {
    let cos = doc.cos();
    let mut reasons = Vec::new();
    if cos.source().is_empty() {
        reasons.push(RewriteReason::NoBase);
    }
    if cos.was_repaired() {
        reasons.push(RewriteReason::RepairedBase);
    }
    // A pending `SetEncryption` or `RemoveEncryption` changes no object, but the save has
    // something to write.
    let encrypting = doc.pending_encryption().is_some();
    // A sanitising op that found nothing to remove still asks for the rewrite that drops the
    // file's history.
    let requested = doc.rewrite_requested().is_some();
    let dirty = cos.is_dirty() || encrypting || doc.removes_encryption() || requested;
    if dirty && (doc.pending_changes().requires_rewrite() || requested) {
        reasons.push(RewriteReason::OpRequiresRewrite);
    }
    PendingSave {
        rewrite_reasons: reasons,
        dirty,
    }
}

impl SavePlanner {
    /// Inspects `doc` as it is now (base plus overlay, and the classes of its pending
    /// changes, [`laminapdf_ops::Document::pending_changes`]).
    ///
    /// # Errors
    /// [`SaveError::Ops`](crate::SaveError::Ops) with
    /// [`NestedTransaction`](laminapdf_ops::Error::NestedTransaction) while a transaction is open
    /// (its changes are in the overlay but not yet in the pending classes);
    /// [`SaveError::Cos`](crate::SaveError::Cos) when the catalog, the form or a signature
    /// dictionary can't be read: a signature that can't be read is not assumed absent.
    ///
    /// Added in 0.2.0.
    pub fn new(doc: &laminapdf_ops::Document) -> Result<Self> {
        if doc.in_transaction() {
            return Err(SaveError::Ops(laminapdf_ops::Error::NestedTransaction));
        }
        let cos = doc.cos();
        let pending = doc.pending_changes();
        // A field the changes deleted can't show it was signed: its signature is found in the
        // base the changes started from, which holds every signature the file has.
        // A field the session made isn't in the base, and a file with no base has none: neither
        // needs the base read again.
        let floor = cos.size_floor();
        let from_base = cos.is_dirty()
            && !cos.source().is_empty()
            && pending.authored_fields().iter().any(|a| {
                a.names_existing_field()
                    && a.field
                        .as_ref()
                        .and_then(|f| f.as_lamina_id().obj_ref())
                        .is_none_or(|r| i64::from(r.num) < floor)
            });
        let signatures = if from_base {
            detect::signatures(&base_of(cos)?)?
        } else {
            detect::signatures(cos)?
        };
        let PendingSave { rewrite_reasons, dirty } = pending_save(doc);
        // The categories a requested rewrite sanitises, for whether the metadata was stripped.
        let requested = doc.rewrite_requested();
        let (field_names, widget_fields) = if signatures.has_field_rules() {
            field_index(doc)?
        } else {
            (BTreeMap::new(), BTreeMap::new())
        };
        let violations = if dirty {
            pending_violations(&signatures, pending, &field_names)
        } else {
            Vec::new()
        };
        // Only the widget checks of `page-checks` add to the list.
        #[cfg(feature = "page-checks")]
        let mut violations = violations;
        #[cfg(feature = "page-checks")]
        let widgets = if signatures.has_field_rules() {
            if dirty {
                pending_widget_violations(doc, &signatures, pending, &mut violations)?;
            }
            Some(WidgetIndex::new(doc)?)
        } else {
            None
        };
        let constraint = SaveConstraint {
            signatures: signatures.infos(),
            doc_mdp: signatures.doc_mdp(),
            rewrite_reasons,
            violations,
            signatures_unknown: signatures.unknown,
            unchanged: !dirty,
        };
        // Warnings only: a packet that can't be read (or read yet) claims nothing to break,
        // and the save itself reports any error reading the document.
        let conformance = if dirty {
            laminapdf_ops::pending_conformance_warnings(doc, pending).unwrap_or_default()
        } else {
            Vec::new()
        };
        let (held_by_pages, held_by_annotations) = if signatures.has_usage_rights() {
            held_by_pages_and_annotations(doc)?
        } else {
            (Vec::new(), Vec::new())
        };
        Ok(Self {
            signatures,
            #[cfg(feature = "page-checks")]
            widgets,
            constraint,
            conformance,
            packet_rewritten: dirty && pending.packet_rewritten(),
            metadata_stripped: pending
                .sanitised()
                .iter()
                .chain(requested.into_iter().flatten())
                .any(|c| *c == laminapdf_ops::SanitiseCategory::Metadata),
            held_by_pages,
            held_by_annotations,
            field_names,
            widget_fields,
            protection: Protection::of(doc),
        })
    }

    /// The PDF/A and PDF/UA claims the document's metadata, as edited, no longer meets (E1 plan
    /// §3): for the UI to warn before the save. They never block it, since the user may mean to
    /// drop the claim. Empty for a document with no changes.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn conformance_warnings(&self) -> &[ConformanceWarning] {
        &self.conformance
    }

    /// Everything that restricts saving the document.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn constraint(&self) -> &SaveConstraint {
        &self.constraint
    }

    /// How a save with `options` would go: the mode resolved per [ADR 0007] §3 and the
    /// signatures it would invalidate. An incremental update that removes any signature's
    /// value changes the document in a way no certification, usage-rights signature or field
    /// lock permits, so those signatures are invalidated (and removed) too.
    ///
    /// # Errors
    /// `owner-password-required` ([`SaveError::Ops`](crate::SaveError::Ops)) when the save
    /// would drop or replace the protection of an encrypted document whoever opened it may not
    /// change, as the writers would;
    /// [`SaveError::WouldInvalidateSignatures`](crate::SaveError::WouldInvalidateSignatures)
    /// and [`SaveError::RequiresRewrite`](crate::SaveError::RequiresRewrite) as the table says.
    ///
    /// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
    ///
    /// Added in 0.2.0.
    pub fn plan(&self, options: &SaveOptions) -> Result<SavePlan> {
        let mut plan = self.protection.resolve_plan(self.constraint.clone(), options)?;
        if plan.mode == SaveMode::Incremental && !plan.would_invalidate.is_empty() {
            for signature in self.signatures.restricting() {
                if !plan.would_invalidate.contains(signature) {
                    plan.would_invalidate.push(signature.clone());
                }
            }
        }
        plan.metadata = self.metadata_update(options, &plan.would_invalidate);
        plan.packet_rewritten = self.packet_rewritten;
        Ok(plan)
    }

    /// The plan of a copy that is only drawn ([`Save::draw_copy`](crate::Save::draw_copy)): its
    /// mode and protection as a save's, from the document alone. The signatures, the form and
    /// the metadata aren't read: none changes how a page draws, and with signatures overridden
    /// ([`SaveOptions::with_invalidate_signatures`]) none changes the mode either. The plan
    /// invalidates nothing (its constraint holds no signature) and stamps nothing. The caller
    /// has already refused an open transaction.
    pub(crate) fn drawing_plan(doc: &laminapdf_ops::Document, options: &SaveOptions) -> Result<SavePlan> {
        let PendingSave { rewrite_reasons, dirty } = pending_save(doc);
        let constraint = SaveConstraint {
            rewrite_reasons,
            unchanged: !dirty,
            ..SaveConstraint::default()
        };
        Protection::of(doc).resolve_plan(constraint, options)
    }

    /// Whether a save with `options` stamps the save-time metadata ([E1 plan §2]): only when
    /// the options ask for it and there are changes to save, and only when the stamp (class
    /// `Metadata`) adds no violation the pending changes don't already have, besides those of
    /// signatures the save invalidates anyway. Such a stamp also leaves the constraint's kind
    /// as it was.
    ///
    /// [E1 plan §2]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e1-editing-foundation.md#2-the-operations
    fn metadata_update(&self, options: &SaveOptions, invalidated: &[SignatureInfo]) -> MetadataUpdate {
        // The stamp would write back the metadata a sanitising op removed.
        if !options.stamps_metadata() || self.constraint.unchanged || self.metadata_stripped {
            return MetadataUpdate::None;
        }
        let added: Vec<Violation> = self
            .would_violate_class(ModificationClass::Metadata)
            .into_iter()
            .filter(|v| !self.constraint.violations.contains(v) && !invalidated.contains(&v.signature))
            .collect();
        if added.is_empty() {
            MetadataUpdate::Stamp
        } else {
            MetadataUpdate::Skipped { violations: added }
        }
    }

    /// The changes that remove `plan`'s invalidated signatures from `doc` (the document this
    /// planner inspected).
    pub(crate) fn patches(&self, doc: &laminapdf_cos::Document, plan: &SavePlan) -> Result<Patches> {
        if plan.would_invalidate.is_empty() {
            return Ok(Patches::default());
        }
        self.signatures.patches(doc, &plan.would_invalidate)
    }

    /// The restrictions `op` would break if it were applied and saved, for the editor to block
    /// or warn before the edit ([ADR 0007] §2): those of its class (a form op's field locks only
    /// when they cover a field it names, [`Op::form_fields`]; an attachment op's held to
    /// a UR3 signature's `/EF` rights, [`Op::embedded_file_right`]); for an op that needs a
    /// full rewrite ([`Op::requires_rewrite`]), every signature ([`Restriction::SignedBytes`]);
    /// and for a page op ([`Op::page_changes`]) that deletes or reshows a page, those of the
    /// widgets on it ([`Restriction::SignedWidget`], [`Restriction::FieldMdp`]); for a
    /// certifying [`Sign`](laminapdf_ops::Sign), every signature the file holds
    /// ([`Restriction::CertifyNotFirst`]); for an
    /// authoring op, the usage right it needs ([`Op::form_right`]) and the locks and signed
    /// fields each field it authors meets ([`Op::authored_fields`], [ADR 0007] §13). The planner
    /// stays the authority at save time.
    ///
    /// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn would_violate(&self, op: &Op) -> Vec<Violation> {
        let authored = op.authored_fields();
        let mut out = match (op.judged_by_own_right(), op.form_fields()) {
            (true, _) => self
                .signatures
                .attachment_violations(&op.embedded_file_right().into_iter().collect())
                .collect(),
            // An authoring op names its fields too, which the loop below holds to the locks.
            (false, []) if !authored.is_empty() => self.signatures.violations_besides_locks(op.class()).collect(),
            (false, []) => self.would_violate_class(op.class()),
            // A form op, or a flattening, held to the lock on each field it names.
            (false, fields) => {
                let mut out: Vec<Violation> = self.signatures.violations_besides_locks(op.class()).collect();
                for field in fields {
                    let name = self.field_names.get(field).map(String::as_str);
                    push_new(&mut out, self.signatures.field_violations(field, name, op.class()));
                }
                out
            }
        };
        if let Some(right) = op.annot_right() {
            push_new(&mut out, self.signatures.annot_violations(right));
        }
        if let Some(right) = op.form_right() {
            push_new_per_signature(&mut out, self.signatures.form_violations(right));
        }
        for authored in &authored {
            // An op that names a widget is held through the field the widget belongs to.
            let field = authored
                .widget
                .as_ref()
                .and_then(|w| self.widget_fields.get(w))
                .cloned();
            let authored = match field {
                Some(field) if authored.field.is_none() => {
                    AuthoredField::new(Some(field), authored.names.clone(), authored.class)
                }
                _ => authored.clone(),
            };
            push_new(
                &mut out,
                authored_violations(&self.signatures, &authored, &self.field_names),
            );
        }
        // Deleting a file also rewrites the `/AF` of the pages and annotations it is associated
        // with, held to the rule for attaching to them.
        if let Op::DeleteAttachment(delete) = op {
            if self.held_by_pages.contains(&delete.attachment) {
                push_new(&mut out, self.signatures.usage_rights_violations());
            }
            if self.held_by_annotations.contains(&delete.attachment) {
                push_new(&mut out, self.signatures.annot_violations(AnnotRight::Modify));
            }
        }
        // A certification must be the first signature: every signature the file holds is a
        // reason it can't be one (§12.8.2.2).
        if op.certification().is_some() {
            out.extend(
                self.constraint
                    .signatures
                    .iter()
                    .map(|s| Violation::new(op.class(), Restriction::CertifyNotFirst, s.clone())),
            );
        }
        if op.requires_rewrite() {
            out.extend(
                self.constraint
                    .signatures
                    .iter()
                    .map(|s| Violation::new(op.class(), Restriction::SignedBytes, s.clone())),
            );
        }
        #[cfg(feature = "page-checks")]
        if let Some(index) = &self.widgets {
            for change in op.page_changes() {
                for field in index.on_page(&change.page) {
                    let name = index.name(field);
                    for v in self
                        .signatures
                        .widget_violations(field, name, change.change, op.class())
                    {
                        if !out.contains(&v) {
                            out.push(v);
                        }
                    }
                }
            }
        }
        out
    }

    /// [`SavePlanner::would_violate`] for any change of `class`.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn would_violate_class(&self, class: ModificationClass) -> Vec<Violation> {
        self.signatures.violations(class).collect()
    }
}

/// The restrictions the pending changes break, judged class by class, then right by right and
/// field by field.
fn pending_violations(
    signatures: &Signatures,
    pending: &laminapdf_ops::PendingChanges,
    field_names: &BTreeMap<FieldId, String>,
) -> Vec<Violation> {
    let mut violations: Vec<Violation> = Vec::new();
    for &class in pending.classes() {
        // Changes of class `Document` that are all attachment ops or field creations and
        // deletions are held to a UR3 signature's `/EF` and `/Form` rights, op by op,
        // rather than to the class.
        if class == ModificationClass::Document && !pending.document_besides_attachments() {
            violations.extend(signatures.attachment_violations(pending.embedded_file_rights()));
        } else if class == ModificationClass::FormFill && !pending.is_unknown() && !pending.form_fill_besides_named() {
            // Form ops name their fields: a lock counts only against those it covers.
            violations.extend(signatures.violations_besides_locks(class));
            for field in pending.filled_fields() {
                let name = field_names.get(field).map(String::as_str);
                push_new(&mut violations, signatures.field_violations(field, name, class));
            }
        } else if class == ModificationClass::Annotation
            && !pending.annotations_besides_hiding()
            && !pending.is_unknown()
        {
            // Hiding names its fields too (E8 plan §5).
            violations.extend(signatures.violations_besides_locks(class));
            for field in pending.hidden_fields() {
                let name = field_names.get(field).map(String::as_str);
                push_new(&mut violations, signatures.field_violations(field, name, class));
            }
        } else {
            violations.extend(signatures.violations(class));
        }
    }
    for &right in pending.annot_rights() {
        push_new(&mut violations, signatures.annot_violations(right));
    }
    for &right in pending.form_rights() {
        push_new_per_signature(&mut violations, signatures.form_violations(right));
    }
    for authored in pending.authored_fields() {
        push_new(&mut violations, authored_violations(signatures, authored, field_names));
    }
    // Flattening is class `Content`, which approval signatures allow; a lock on a field it
    // removes still counts, by the name the field had.
    for (field, name) in pending.flattened_fields() {
        push_new(
            &mut violations,
            signatures.field_violations(field, Some(name), ModificationClass::Content),
        );
    }
    violations
}

/// The document as its base was before the session's changes: the same bytes opened again, with
/// the options it was opened with. Read once per planner, and only when a change names a field the
/// base had.
fn base_of(cos: &laminapdf_cos::Document) -> Result<laminapdf_cos::Document> {
    Ok(laminapdf_cos::Document::open(
        laminapdf_cos::Source::from(cos.source().clone()),
        cos.reopen_options(),
    )?)
}

/// Every form field's fully qualified name, by the ID of each object that holds it, and the
/// field each widget belongs to.
fn field_index(doc: &laminapdf_ops::Document) -> Result<(BTreeMap<FieldId, String>, BTreeMap<AnnotId, FieldId>)> {
    let (mut names, mut widgets) = (BTreeMap::new(), BTreeMap::new());
    for field in doc.form()?.fields {
        for id in field.shared {
            names.insert(id, field.name.clone());
        }
        for widget in field.widgets {
            widgets.insert(widget.id, field.id.clone());
        }
        names.insert(field.id, field.name);
    }
    Ok((names, widgets))
}

/// The restrictions authoring `authored` breaks: those of each name the op gives or takes away,
/// or, for an op that keeps the name, of the field's name now (`None`, which every lock covers,
/// when it can't be read), and of every field the form has below one of those names.
fn authored_violations(
    signatures: &Signatures,
    authored: &AuthoredField,
    field_names: &BTreeMap<FieldId, String>,
) -> Vec<Violation> {
    let mut names: Vec<Option<&str>> = if authored.names.is_empty() {
        vec![
            authored
                .field
                .as_ref()
                .and_then(|f| field_names.get(f))
                .map(String::as_str),
        ]
    } else {
        // An op that renames names the new name; the old one is the document's to say.
        let mut names: Vec<Option<&str>> = authored.names.iter().map(|n| Some(n.as_str())).collect();
        let now = authored
            .field
            .as_ref()
            .and_then(|f| field_names.get(f))
            .map(String::as_str);
        if now.is_some() && !names.contains(&now) {
            names.push(now);
        }
        names
    };
    // Authoring a field authors the fields below it too, which a lock may name partially.
    let below: Vec<&str> = field_names
        .values()
        .map(String::as_str)
        .filter(|n| names.iter().flatten().any(|name| at_or_below(n, name) && n != name))
        .collect();
    names.extend(below.into_iter().map(Some));
    signatures
        .authored_violations(authored, &names, |f| field_names.get(f).map(String::as_str))
        .collect()
}

/// The attachments a page's `/AF` holds, and those an annotation's does.
fn held_by_pages_and_annotations(doc: &laminapdf_ops::Document) -> Result<(Vec<AttachmentId>, Vec<AttachmentId>)> {
    let (mut pages, mut annotations) = (Vec::new(), Vec::new());
    for attachment in doc.attachments()? {
        if attachment
            .holders
            .iter()
            .any(|h| matches!(h, AttachmentHolder::Page(_)))
        {
            pages.push(attachment.id.clone());
        }
        if attachment
            .holders
            .iter()
            .any(|h| matches!(h, AttachmentHolder::Annotation { .. }))
        {
            annotations.push(attachment.id);
        }
    }
    Ok((pages, annotations))
}

/// Adds each of `more` that `violations` doesn't hold yet.
fn push_new(violations: &mut Vec<Violation>, more: impl IntoIterator<Item = Violation>) {
    for v in more {
        if !violations.contains(&v) {
            violations.push(v);
        }
    }
}

/// Adds each of `more` whose signature `violations` doesn't already hold to its restriction:
/// a signature-field creation on a file whose usage rights grant neither signing nor `/Form
/// /Add` breaks the one usage-rights signature once.
fn push_new_per_signature(violations: &mut Vec<Violation>, more: impl IntoIterator<Item = Violation>) {
    for v in more {
        if !violations
            .iter()
            .any(|held| held.restriction == v.restriction && held.signature == v.signature)
        {
            violations.push(v);
        }
    }
}

/// Adds to `violations` those of the widgets the pending page ops touched. Names come from
/// each field's own `/Parent` chain, not the pages: a deleted page's widgets are on no page any
/// more.
#[cfg(feature = "page-checks")]
fn pending_widget_violations(
    doc: &laminapdf_ops::Document,
    signatures: &Signatures,
    pending: &laminapdf_ops::PendingChanges,
    violations: &mut Vec<Violation>,
) -> Result<()> {
    for w in pending.widgets() {
        let name = match w.field.as_lamina_id().obj_ref() {
            Some(r) => doc.field_name(r)?,
            None => None,
        };
        for v in signatures.widget_violations(&w.field, name.as_deref(), w.change, w.class) {
            if !violations.contains(&v) {
                violations.push(v);
            }
        }
    }
    Ok(())
}

/// What a save does with the save-time metadata ([`SaveOptions::with_metadata_date`]).
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum MetadataUpdate {
    /// Nothing to stamp: the options gave no date or ID, or the save writes no changes.
    #[default]
    None,
    /// The save stamps `xmp:MetadataDate`, the modification dates and `xmpMM:InstanceID`.
    Stamp,
    /// The stamp would break these restrictions, which the changes saved keep, so the save
    /// leaves it out ([`SaveReport::metadata_not_updated`](crate::SaveReport::metadata_not_updated)).
    Skipped {
        /// What the stamp would have broken.
        violations: Vec<Violation>,
    },
}

/// A resolved save: the constraint, the mode and the signatures it would invalidate.
///
/// Added in 0.2.0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePlan {
    constraint: SaveConstraint,
    mode: SaveMode,
    would_invalidate: Vec<SignatureInfo>,
    removes_encryption: bool,
    metadata: MetadataUpdate,
    packet_rewritten: bool,
}

impl SavePlan {
    /// Resolves `constraint` with `options` ([ADR 0007] §3): the table, for any constraint.
    /// (The planner's [`SavePlanner::plan`] also adds the restricting signatures an
    /// overridden incremental update breaks.)
    ///
    /// ```
    /// use laminapdf_save::{SaveError, SaveMode, SaveOptions, SavePlan, SaveConstraint, SignatureInfo, SignatureKind};
    ///
    /// let mut signed = SaveConstraint::default();
    /// signed.signatures.push(SignatureInfo::new(SignatureKind::Approval));
    /// let full = SaveOptions::new().with_mode(SaveMode::FullRewrite);
    /// assert_eq!(SavePlan::resolve(signed.clone(), &full).map_err(|e| e.code()), Err("would-invalidate-signatures"));
    /// let plan = SavePlan::resolve(signed, &full.with_invalidate_signatures(true))?;
    /// assert_eq!((plan.mode(), plan.would_invalidate().len()), (SaveMode::FullRewrite, 1));
    /// # Ok::<(), SaveError>(())
    /// ```
    ///
    /// # Errors
    /// As [`SavePlanner::plan`].
    ///
    /// [ADR 0007]: https://github.com/laudebugs/laminapdf/blob/main/docs/decisions/0007-save-planner.md
    ///
    /// Added in 0.2.0.
    pub fn resolve(constraint: SaveConstraint, options: &SaveOptions) -> Result<Self> {
        let (mode, would_invalidate) = resolve(&constraint, *options)?;
        let removes_encryption =
            mode == SaveMode::FullRewrite && constraint.rewrite_reasons.contains(&RewriteReason::EncryptedBase);
        Ok(Self {
            constraint,
            mode,
            would_invalidate,
            removes_encryption,
            metadata: MetadataUpdate::None,
            packet_rewritten: false,
        })
    }

    /// Everything that restricts the save.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn constraint(&self) -> &SaveConstraint {
        &self.constraint
    }

    /// The resolved mode: [`SaveMode::Incremental`] or [`SaveMode::FullRewrite`].
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn mode(&self) -> SaveMode {
        self.mode
    }

    /// The signatures this save would invalidate: empty unless the options override.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub fn would_invalidate(&self) -> &[SignatureInfo] {
        &self.would_invalidate
    }

    /// Whether the save writes the encrypted document as plaintext.
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn removes_encryption(&self) -> bool {
        self.removes_encryption
    }

    /// What the save does with the save-time metadata ([`SavePlanner::plan`] fills it in).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn metadata_update(&self) -> &MetadataUpdate {
        &self.metadata
    }

    /// Whether an edit to save rewrote the XMP packet whole (UTF-16, or `end="r"`).
    ///
    /// Added in 0.2.0.
    #[must_use]
    pub const fn packet_rewritten(&self) -> bool {
        self.packet_rewritten
    }
}

#[cfg(test)]
mod tests {
    use laminapdf_cos::OpenOptions;
    use laminapdf_test_fixtures::fixture;

    use super::*;
    use crate::constraint::ConstraintKind;

    /// The planner of a `DocMDP` P2 file whose pending changes break nothing: what a form fill
    /// leaves (no form-filling op exists yet, so the changes are stood in for by marking the
    /// constraint changed).
    fn p2_after_an_allowed_change() -> SavePlanner {
        let doc = laminapdf_ops::Document::open(fixture("signed/certified-p2.pdf"), OpenOptions::default()).unwrap();
        let mut planner = SavePlanner::new(&doc).unwrap();
        planner.constraint.unchanged = false;
        planner
    }

    #[test]
    fn a_form_fill_on_a_p2_file_saves_append_only_without_the_stamp() {
        let planner = p2_after_an_allowed_change();
        let options = SaveOptions::new().with_metadata_date("D:20261110093000Z".parse().unwrap());
        let plan = planner.plan(&options).unwrap();
        let MetadataUpdate::Skipped { violations } = plan.metadata_update() else {
            panic!("stamped: {:?}", plan.metadata_update());
        };
        assert_eq!(
            (plan.constraint().kind(), plan.mode(), violations.len()),
            (ConstraintKind::AppendOnly, SaveMode::Incremental, 1)
        );
    }
}
