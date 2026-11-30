//! Certification and locking: what `Sign`'s `certify` and `lock` write into the signature
//! dictionary and the catalog ([ISO 32000-2] §12.8.2.2 and §12.8.2.4).
//!
//! A certification is a `DocMDP` signature reference in the first signature, and the catalog's
//! `/Perms /DocMDP` pointing at that signature. A lock is a `FieldMDP` reference, made from the
//! `/Lock` the field holds or the one the request gives.
//!
//! [ISO 32000-2]: https://www.iso.org/standard/75839.html

use laminapdf_cos::{Dict, ObjRef, Object};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// What a certification signature allows to change afterwards (`DocMDP`'s `/P`, ISO 32000-2
/// §12.8.2.2, Table 257).
///
/// On the wire: `"noChanges"`, `"formFill"` or `"annotate"`.
///
/// Added in 0.7.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
#[non_exhaustive]
pub enum DocMdpLevel {
    /// `/P 1`: no changes at all.
    NoChanges,
    /// `/P 2`: filling in forms, instantiating page templates and signing.
    FormFill,
    /// `/P 3`: as `formFill`, plus creating, deleting and modifying annotations.
    Annotate,
}

impl DocMdpLevel {
    /// Every level, in the order of its `/P`.
    ///
    /// Added in 0.7.0.
    pub const ALL: [Self; 3] = [Self::NoChanges, Self::FormFill, Self::Annotate];

    /// The `/P` value the file holds: 1, 2 or 3. The match is exhaustive, so a new level can't
    /// be left without one.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub const fn p(self) -> u8 {
        match self {
            Self::NoChanges => 1,
            Self::FormFill => 2,
            Self::Annotate => 3,
        }
    }

    /// The level a `/P` value names; `None` for anything but 1, 2 and 3.
    ///
    /// Added in 0.7.0.
    #[must_use]
    pub fn from_p(p: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.p() == p)
    }
}

/// `/V /1.2`: the transform parameters' version, which every transform method of the standard
/// uses.
fn version() -> Object {
    Object::name("1.2")
}

/// The signature reference dictionary (Table 256) for `method`, with its transform parameters;
/// `/Data` is the document catalog, the object a transform applies to.
fn reference(method: &str, params: Dict, catalog: Option<ObjRef>) -> Object {
    let mut dict = Dict::new();
    dict.insert("Type", Object::name("SigRef"));
    dict.insert("TransformMethod", Object::name(method));
    dict.insert("TransformParams", Object::Dict(params));
    if let Some(catalog) = catalog {
        dict.insert("Data", Object::Ref(catalog));
    }
    Object::Dict(dict)
}

/// The `DocMDP` signature reference for `level`.
pub(super) fn doc_mdp_reference(level: DocMdpLevel, catalog: Option<ObjRef>) -> Object {
    let mut params = Dict::new();
    params.insert("Type", Object::name("TransformParams"));
    params.insert("P", Object::Integer(i64::from(level.p())));
    params.insert("V", version());
    reference("DocMDP", params, catalog)
}

/// The `FieldMDP` signature reference for the lock `params` describes.
pub(super) fn field_mdp_reference(params: Dict, catalog: Option<ObjRef>) -> Object {
    reference("FieldMDP", params, catalog)
}

/// Makes `signature` the catalog's `/Perms /DocMDP`, keeping the other entries of `/Perms`. The
/// entries are copied into a dictionary of the catalog's own, so an object other things refer to
/// is never edited; a `/Perms` that isn't a dictionary is refused rather than replaced.
pub(super) fn set_doc_mdp(doc: &mut laminapdf_model::Document, signature: ObjRef) -> Result<()> {
    let held = doc.catalog()?.get("Perms").cloned();
    let mut perms = match &held {
        None => Dict::new(),
        Some(value) => match laminapdf_cos::tolerant(doc.deref(value))? {
            Some(found) if matches!(*found, Object::Null) => Dict::new(),
            Some(found) => found.as_dict().cloned().ok_or(Error::InvalidOp(
                "the catalog's /Perms is not a dictionary, and it is not replaced",
            ))?,
            None => {
                return Err(Error::InvalidOp(
                    "the catalog's /Perms can't be read, and it is not replaced",
                ));
            }
        },
    };
    perms.insert("DocMDP", Object::Ref(signature));
    Ok(laminapdf_model::set_catalog_entry(
        &mut doc.cos_mut().edit(),
        "Perms",
        Some(Object::Dict(perms)),
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_should_have_the_p_the_standard_gives_it() {
        assert_eq!(DocMdpLevel::ALL.map(DocMdpLevel::p), [1, 2, 3]);
        assert_eq!(DocMdpLevel::from_p(2), Some(DocMdpLevel::FormFill));
        assert_eq!((DocMdpLevel::from_p(0), DocMdpLevel::from_p(4)), (None, None));
    }

    #[test]
    fn the_wire_names_should_be_the_names_the_bindings_list() {
        let names = DocMdpLevel::ALL.map(|l| serde_json::to_string(&l).expect("a level serialises"));
        assert_eq!(names, [r#""noChanges""#, r#""formFill""#, r#""annotate""#]);
    }

    fn doc(perms: &str) -> laminapdf_model::Document {
        let catalog = format!("<< /Type /Catalog /Pages 2 0 R /Perms {perms} /Other 4 0 R >>");
        let objects: [&[u8]; 4] = [
            catalog.as_bytes(),
            b"<< /Type /Pages /Kids [] /Count 0 >>",
            b"<< >>",
            b"<< /Kept true >>",
        ];
        let bytes = laminapdf_test_fixtures::classic(&objects, "<< /Size 5 /Root 1 0 R >>");
        laminapdf_model::Document::open(bytes, laminapdf_cos::OpenOptions::default()).unwrap()
    }

    #[test]
    fn a_perms_object_other_things_refer_to_should_be_copied_not_edited() {
        let mut d = doc("4 0 R");
        set_doc_mdp(&mut d, ObjRef::new(9, 0)).unwrap();
        let catalog = d.catalog().unwrap();
        let perms = d
            .deref(catalog.get("Perms").unwrap())
            .unwrap()
            .as_dict()
            .cloned()
            .unwrap();
        let other = d
            .deref(catalog.get("Other").unwrap())
            .unwrap()
            .as_dict()
            .cloned()
            .unwrap();
        assert!(perms.contains_key("DocMDP") && perms.contains_key("Kept"));
        assert!(other.contains_key("Kept") && !other.contains_key("DocMDP"));
    }

    #[test]
    fn a_perms_that_is_not_a_dictionary_should_be_refused_and_left_as_it_was() {
        for held in ["7", "(text)", "[ 1 ]"] {
            let mut d = doc(held);
            let error = set_doc_mdp(&mut d, ObjRef::new(9, 0)).unwrap_err();
            assert_eq!(error.code(), "invalid-op", "{held}");
            assert!(
                d.catalog()
                    .unwrap()
                    .get("Perms")
                    .is_some_and(|p| !matches!(p, Object::Dict(_)))
            );
        }
        // An absent or null one is made.
        let mut d = doc("null");
        set_doc_mdp(&mut d, ObjRef::new(9, 0)).unwrap();
        assert!(matches!(d.catalog().unwrap().get("Perms"), Some(Object::Dict(p)) if p.contains_key("DocMDP")));
    }
}
