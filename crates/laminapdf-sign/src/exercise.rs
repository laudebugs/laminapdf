//! The validator's parsers run over hostile bytes, for the `signature_parse` fuzz target and its
//! regression tests: certificates, CMS `SignedData`, timestamp tokens, OCSP responses and CRLs,
//! signature dictionaries, and whole files. Nothing here is for callers.

use laminapdf_cos::{Dict, Object};
use laminapdf_ops::Document;
use laminapdf_save::{SignatureInfo, SignatureKind};
use laminapdf_syntax::PdfString;

use crate::chain::{Entry, Pool};
use crate::check::{check_signer, tst_info};
use crate::inspect::describe;
use crate::report::{ModificationLevel, RevocationStatus, ValidateOptions};
use crate::revdiff::analyse;
use crate::revocation::{Evidence, Sources};
use crate::signed_data::{self, ID_DATA};
use crate::structure;
use crate::validate::collect_checks;
use crate::validate::validate_signatures;
use crate::verify::{RecordingVerifier, ReplayVerifier, SignatureVerifier, VerifyOutcome, VerifyRequest};
use crate::x509::{Certificate, name_to_string};

/// Reads `data` as each kind of input the validator takes from outside.
///
/// # Panics
/// On a violated invariant, which is what the fuzzer looks for: a signature is never valid
/// when the verifier cannot vouch for any signature value.
#[doc(hidden)]
pub fn signature_parse(data: &[u8]) {
    if let Some(cert) = Certificate::parse(data) {
        let info = describe(&cert, RevocationStatus::NotChecked);
        assert_eq!(info.fingerprint.len(), 64);
        let _ = name_to_string(cert.subject);
    }
    let verifier = RecordingVerifier::new();
    if let Some(sd) = signed_data::parse(data) {
        let mut entries: Vec<Entry<'_>> = Vec::new();
        for cert in &sd.certificates {
            Pool::add(&mut entries, cert, None);
        }
        let pool = Pool::link(entries, &verifier);
        let _ = check_signer(&sd, &pool, &[data], ID_DATA, true, &verifier);
        if let Some(content) = sd.content {
            let _ = tst_info(content);
        }
    }
    let pool = Pool::link(Vec::new(), &verifier);
    let both = Sources {
        caller: &[data],
        file: &[data],
    };
    let _ = Evidence::gather(&pool, both, both, &verifier);
    // A signature dictionary from the first bytes: a `/ByteRange` of four numbers, then the
    // `/Contents` string; the file is the input.
    if let Some((head, rest)) = data.split_at_checked(8) {
        let number = |i: usize| {
            head.get(i * 2..i * 2 + 2)
                .map_or(0, |p| i64::from(u16::from_be_bytes(p.try_into().unwrap_or([0, 0]))))
        };
        let mut dict = Dict::new();
        dict.insert(
            "ByteRange",
            Object::Array((0..4).map(|i| Object::Integer(number(i))).collect()),
        );
        dict.insert("Contents", Object::String(PdfString::hex(rest.to_vec())));
        let _ = structure::read(&dict, data, &[u64::try_from(data.len()).unwrap_or(0)]);
    }
    if let Ok(doc) = Document::open(data.to_vec(), laminapdf_cos::OpenOptions::default()) {
        let options = ValidateOptions::new(1_796_083_200);
        // The checks asked do not depend on the answers: a verifier that says "no" to everything
        // is asked the same ones, in the same order, as one that says "yes".
        if let Ok(listed) = collect_checks(&doc, &options) {
            let expected: Vec<[u8; 32]> = listed.iter().map(VerifyRequest::fingerprint).collect();
            for every in [true, false] {
                let verifier = Turns {
                    asked: core::cell::RefCell::default(),
                    every,
                };
                let _ = validate_signatures(&doc, &options, &verifier);
                assert_eq!(verifier.asked.into_inner(), expected);
            }
        }
        // With a verifier that vouches for nothing, no signature validates.
        if let Ok(reports) = validate_signatures(&doc, &options, &ReplayVerifier::new(Vec::new())) {
            assert!(reports.iter().all(|r| !r.is_valid()));
        }
    }
}

/// Answers "invalid" to every check (`every`), or "valid" and "invalid" by turns, and keeps what it
/// was asked.
struct Turns {
    asked: core::cell::RefCell<Vec<[u8; 32]>>,
    every: bool,
}

impl SignatureVerifier for Turns {
    fn verify(&self, request: &VerifyRequest) -> VerifyOutcome {
        let at = self.asked.borrow().len();
        self.asked.borrow_mut().push(request.fingerprint());
        if self.every || at % 2 == 1 {
            VerifyOutcome::Invalid
        } else {
            VerifyOutcome::Valid
        }
    }
}

/// The revision classifier on hostile bytes: the input is two control bytes and a file, and the
/// first `n / 65536` of the file is taken as the signed revision of a signature, for any file
/// (one that holds no signature too). Whatever the file does, the answer is a verdict, the same
/// one when asked twice, and `Other` whenever the classifier could not read or bound the file.
///
/// # Panics
/// On a violated invariant, which is what the fuzzer looks for.
#[doc(hidden)]
pub fn revision_diff(data: &[u8]) {
    let Some((control, file)) = data.split_at_checked(2) else {
        return;
    };
    let cut = control.first().copied().map_or(0, u64::from) << 8 | control.get(1).copied().map_or(0, u64::from);
    let covers = u64::try_from(file.len()).unwrap_or(0) * cut / 65536;
    let mut info = SignatureInfo::new(SignatureKind::Approval);
    info.covers = Some(covers);
    let first = analyse(file, &|| laminapdf_cos::OpenOptions::default(), &[&info], None);
    let again = analyse(file, &|| laminapdf_cos::OpenOptions::default(), &[&info], None);
    assert_eq!(first.len(), 1);
    for (one, two) in first.iter().zip(&again) {
        assert_eq!(one.level, two.level);
        assert_eq!(one.changes, two.changes);
        assert!(!matches!(one.level, ModificationLevel::NotChecked));
        if let ModificationLevel::Other(findings) = &one.level {
            assert_ne!(findings.len(), 0);
        }
        // A level of `None` has no change to show.
        assert_eq!(matches!(one.level, ModificationLevel::None), one.changes.is_empty());
    }
}
