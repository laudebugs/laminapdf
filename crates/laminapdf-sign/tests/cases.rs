//! Lamina's verdicts on the files `fixtures/signed/check_validation.py` hands it, for that script
//! to compare with pyHanko's. With `LAMINA_VALIDATE_CASES=<cases.json>` (a list of
//! `{"path", "now", "anchors": [DER file, ...]}`) and `LAMINA_VALIDATE_OUT=<verdicts.json>`, it
//! writes one entry per file; without them it does nothing, so the ordinary test run is not
//! slowed by it.
#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "tests: a panic is a test failure"
)]

use laminapdf_ops::Document;
use laminapdf_sign::{
    CryptoVerdict, SignatureCoverage, SignatureIntegrity, SignatureTrust, SoftwareVerifier, TrustAnchor,
    ValidateOptions, validate_signatures,
};
use serde_json::{Value, json};

fn verdicts(case: &Value) -> Value {
    let path = case["path"].as_str().unwrap();
    let anchors: Vec<TrustAnchor> = case["anchors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| TrustAnchor::new("the case's root", std::fs::read(a.as_str().unwrap()).unwrap()))
        .collect();
    let options = ValidateOptions::new(case["now"].as_i64().unwrap()).with_anchors(anchors);
    let Ok(doc) = Document::open(std::fs::read(path).unwrap(), Default::default()) else {
        return json!({"path": path, "unreadable": true, "signatures": []});
    };
    let reports = validate_signatures(&doc, &options, &SoftwareVerifier).unwrap_or_default();
    let signatures: Vec<Value> = reports
        .iter()
        .map(|r| {
            json!({
                "field": r.field_name,
                "intact": r.integrity == SignatureIntegrity::Intact,
                "valid": r.is_valid(),
                "integrity": format!("{:?}", r.integrity),
                "cryptography": match r.cryptography {
                    CryptoVerdict::Valid { .. } => "valid",
                    CryptoVerdict::Invalid(_) => "invalid",
                    CryptoVerdict::Unsupported(_) => "unsupported",
                    CryptoVerdict::NotChecked => "notchecked",
                    _ => "other",
                },
                "code": r.code(),
                "trust": match r.trust {
                    SignatureTrust::Trusted { .. } => "trusted",
                    SignatureTrust::Untrusted(_) => "untrusted",
                    SignatureTrust::Expired => "expired",
                    SignatureTrust::Revoked => "revoked",
                    SignatureTrust::Unknown(_) => "unknown",
                    _ => "notchecked",
                },
                "coverage": match r.coverage {
                    SignatureCoverage::WholeFile => "whole",
                    SignatureCoverage::EarlierRevision { .. } => "earlier",
                    _ => "none",
                },
            })
        })
        .collect();
    json!({"path": path, "unreadable": false, "signatures": signatures})
}

#[test]
fn write_the_verdicts_for_the_cases_file() {
    let (Some(cases), Some(out)) = (
        std::env::var_os("LAMINA_VALIDATE_CASES"),
        std::env::var_os("LAMINA_VALIDATE_OUT"),
    ) else {
        return;
    };
    let cases: Value = serde_json::from_slice(&std::fs::read(cases).unwrap()).unwrap();
    let out_values: Vec<Value> = cases.as_array().unwrap().iter().map(verdicts).collect();
    std::fs::write(out, serde_json::to_vec_pretty(&out_values).unwrap()).unwrap();
}
