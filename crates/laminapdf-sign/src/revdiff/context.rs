//! Where an object is reached from, which says what may change in it.

use laminapdf_cos::Dict;

/// The role an object has where it is reached. The same object may be reached in several; each
/// is judged ([`super::judge`]) and the worst verdict stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Ctx {
    /// Anything a viewer may show or follow that no rule below names: nothing may change.
    Free,
    /// The document information and the XMP metadata.
    Meta,
    /// The document catalog.
    Catalog,
    /// `/DSS` data.
    Dss,
    /// `/Extensions`.
    Ext,
    /// The interactive form dictionary.
    AcroForm,
    /// An array of fields (`/Fields`, `/Kids` of a field).
    FieldList,
    /// A form field, or a widget.
    Field,
    /// The form's default resources (`/DR`).
    FormDr,
    /// A resource category of them (`/Font`, `/XObject`, ...): a map of names to resources.
    FormDrCategory,
    /// A resource under a category, and what it holds: nothing in it may change.
    FormDrResource,
    /// A field's value.
    Value,
    /// A signature dictionary.
    SigValue,
    /// A page tree node, a page or `/Pages` (told apart by `/Kids`).
    PageNode,
    /// The `/Kids` array of a page tree node.
    PageKids,
    /// A page's `/Annots` array.
    AnnotList,
    /// An annotation in a list, a widget or not.
    Annot,
    /// What an annotation points to: its popup, replies, actions, appearance resources.
    AnnotData,
    /// What a page, a field or an annotation names as its `/Parent` or `/P` that is no role of the
    /// kinds below: it holds what the object inherits, so nothing in it may change.
    Ancestor,
    /// What a field or a widget names as its `/Parent`: judged as a field where it is one.
    FieldParent,
    /// What a page node names as its `/Parent`, or any annotation or field as its `/P`: judged as
    /// a page where it is one.
    PageParent,
    /// What a popup names as its `/Parent`: judged as an annotation where it is one.
    AnnotParent,
    /// A form field's appearance (`/AP`) and what it draws with.
    ApForm,
    /// An annotation's appearance and what it draws with.
    ApAnnot,
}

/// The annotation subtypes (ISO 32000-2 Table 171): an annotation is a dictionary with one of them.
const ANNOTATION_SUBTYPES: [&[u8]; 28] = [
    b"Text",
    b"Link",
    b"FreeText",
    b"Line",
    b"Square",
    b"Circle",
    b"Polygon",
    b"PolyLine",
    b"Highlight",
    b"Underline",
    b"Squiggly",
    b"StrikeOut",
    b"Stamp",
    b"Caret",
    b"Ink",
    b"Popup",
    b"FileAttachment",
    b"Sound",
    b"Movie",
    b"Widget",
    b"Screen",
    b"PrinterMark",
    b"TrapNet",
    b"Watermark",
    b"3D",
    b"Redact",
    b"RichMedia",
    b"Projection",
];

impl Ctx {
    /// Whether this is part of the document's structure (the catalog, the form, the page tree and
    /// the annotations), as against what hangs off it. The same object reached as structure and
    /// as something else is judged as structure.
    pub(super) const fn owning(self) -> bool {
        matches!(
            self,
            Self::Catalog
                | Self::AcroForm
                | Self::FieldList
                | Self::Field
                | Self::PageNode
                | Self::PageKids
                | Self::AnnotList
                | Self::Annot
        )
    }

    /// Whether this is what an object names as its parent.
    pub(super) const fn is_ancestor(self) -> bool {
        matches!(
            self,
            Self::Ancestor | Self::FieldParent | Self::PageParent | Self::AnnotParent
        )
    }

    /// Whether `object` has the shape the structure's role needs: an annotation is not a stream
    /// or a font, a page is a page. An object reached as structure that is not shaped for it is
    /// judged as anything else a viewer might follow: not at all changeable.
    pub(super) fn fits(self, object: &laminapdf_cos::Object) -> bool {
        use laminapdf_cos::Object;
        let dict = match object {
            Object::Dict(d) => Some(d),
            _ => None,
        };
        match self {
            Self::Catalog | Self::AcroForm => dict.is_some(),
            Self::FieldList | Self::PageKids | Self::AnnotList => matches!(object, Object::Array(_)),
            Self::Field => dict
                .is_some_and(|d| d.contains_key("FT") || d.contains_key("T") || d.contains_key("Kids") || is_widget(d)),
            Self::PageNode => {
                dict.is_some_and(|d| matches!(d.get_name("Type"), Some(b"Page" | b"Pages")) || d.contains_key("Kids"))
            }
            Self::Annot => {
                dict.is_some_and(|d| d.get_name("Subtype").is_some_and(|t| ANNOTATION_SUBTYPES.contains(&t)))
            }
            _ => true,
        }
    }

    /// Where the value under `key` of the dictionary `parent` (`None` for an array's element) is
    /// reached from, or `None` for an edge that is only a way back (`/Parent`, `/P`) and is not
    /// followed: its target is reached the way it belongs to the structure.
    #[expect(
        clippy::match_same_arms,
        reason = "the named arms say where each context's own keys lead; the generic ones keep the context"
    )]
    pub(super) fn descend(self, key: Option<&[u8]>, parent: &Dict) -> Option<Self> {
        let Some(key) = key else {
            return Some(match self {
                Self::FieldList => Self::Field,
                Self::PageKids => Self::PageNode,
                Self::AnnotList => Self::Annot,
                other => other,
            });
        };
        if matches!(key, b"Parent" | b"P")
            && (matches!(self, Self::Field | Self::PageNode | Self::Annot) || self.is_ancestor())
        {
            // The role the child gives it says what it may be judged as: a field's parent is a
            // field, never an annotation that happens to hold a field's keys.
            let popup = parent.get_name("Subtype") == Some(b"Popup");
            return Some(match (self, key) {
                (Self::Field, b"Parent") => Self::FieldParent,
                (Self::Annot, b"Parent") if is_widget(parent) => Self::FieldParent,
                (Self::Annot, b"Parent") if popup => Self::AnnotParent,
                (Self::PageNode, b"Parent") => Self::PageParent,
                (Self::Field | Self::Annot | Self::FieldParent | Self::AnnotParent, b"P") => Self::PageParent,
                (Self::FieldParent, b"Parent") => Self::FieldParent,
                (Self::PageParent, b"Parent") => Self::PageParent,
                _ => Self::Ancestor,
            });
        }
        // The calculation order names fields, and a structure element names the annotation it
        // marks up: each is reached where it belongs.
        if (self == Self::AcroForm && key == b"CO") || key == b"Obj" {
            return None;
        }
        if matches!(self, Self::SigValue | Self::Free) && key == b"Data" {
            // A `/Reference`'s `/Data` names the document the transform applies to: the catalog.
            return None;
        }
        let widget = is_widget(parent);
        Some(match (self, key) {
            (Self::Catalog, b"DSS") => Self::Dss,
            (Self::Catalog, b"Extensions") => Self::Ext,
            (Self::Catalog, b"AcroForm") => Self::AcroForm,
            (Self::Catalog, b"Pages") => Self::PageNode,
            (Self::Catalog, b"Metadata") => Self::Meta,
            // The certification and usage-rights signatures the catalog names.
            (Self::Catalog, b"Perms") => Self::SigValue,
            (Self::AcroForm, b"Fields") => Self::FieldList,
            (Self::AcroForm, b"DR") => Self::FormDr,
            (Self::Field, b"Kids") => Self::FieldList,
            (Self::Field, b"V") => value_of(parent),
            (Self::Annot, b"V") if widget => value_of(parent),
            (Self::Field, b"AP") => Self::ApForm,
            (Self::Annot, b"AP") if widget => Self::ApForm,
            (Self::Annot, b"AP") => Self::ApAnnot,
            (Self::PageNode, b"Kids") => Self::PageKids,
            (Self::PageNode, b"Annots") => Self::AnnotList,
            (Self::Annot, b"Popup" | b"IRT") if !widget => Self::Annot,
            (Self::Annot, _) if !widget => Self::AnnotData,
            (Self::Dss, _) => Self::Dss,
            (Self::Ext, _) => Self::Ext,
            (Self::FormDr, category) if is_category(category) => Self::FormDrCategory,
            (Self::FormDr | Self::FormDrCategory | Self::FormDrResource, _) => Self::FormDrResource,
            (Self::Value, _) => Self::Value,
            (Self::SigValue, _) => Self::SigValue,
            (Self::ApForm, _) => Self::ApForm,
            (Self::ApAnnot, _) => Self::ApAnnot,
            (Self::AnnotData, _) => Self::AnnotData,
            (Self::Meta, _) => Self::Meta,
            _ => Self::Free,
        })
    }
}

/// Whether `key` names a resource category.
fn is_category(key: &[u8]) -> bool {
    matches!(
        key,
        b"Font" | b"XObject" | b"ExtGState" | b"ColorSpace" | b"Pattern" | b"Shading" | b"Properties"
    )
}

/// Whether `dict` is a widget annotation.
pub(super) fn is_widget(dict: &Dict) -> bool {
    dict.get_name("Subtype") == Some(b"Widget")
}

/// A signature field's `/V` is a signature dictionary, any other field's a value.
fn value_of(parent: &Dict) -> Ctx {
    if parent.get_name("FT") == Some(b"Sig") {
        Ctx::SigValue
    } else {
        Ctx::Value
    }
}
