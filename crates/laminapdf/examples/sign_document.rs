//! Sign a document with a PAdES B-B signature, the key held in a file.
//!
//! The signature goes into a new invisible signature field on the first page and is appended
//! after the original bytes, so earlier signatures stay valid. The key is a PKCS#8 ECDSA key and
//! the certificates follow it, the signer's own first; both are DER files. The time is the
//! signer's clock, a PDF date: the library reads no clock of its own. For a key that lives
//! in a smart card, WebCrypto or a service, call `prepare_signature` and `finish_signature` and
//! sign the bytes in between yourself: the key never needs to reach the library.
//!
//! ```sh
//! cargo run -p laminapdf --example sign_document -- in.pdf D:20261130120000Z key.der cert.der [chain.der …] [out.pdf]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{Document, Op, OpenOptions, PdfDate, Sign, SignParams, SoftwareSigner, UserSpaceRect};

fn main() -> Result<(), Box<dyn Error>> {
    let usage = "usage: sign_document in.pdf DATE key.der cert.der [chain.der …] [out.pdf]";
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(date), Some(key), Some(first)) = (args.next(), args.next(), args.next(), args.next()) else {
        return Err(usage.into());
    };
    // Every file after the key is a certificate, but for a last `.pdf`, where the result goes.
    let mut rest: Vec<PathBuf> = std::iter::once(first).chain(args).map(PathBuf::from).collect();
    let is_pdf = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let out = match rest.pop() {
        Some(last) if is_pdf(&last) && !rest.is_empty() => last,
        Some(last) => {
            rest.push(last);
            PathBuf::from("target/examples-out/sign_document.pdf")
        }
        None => return Err(usage.into()),
    };
    let certificates = rest.iter().map(std::fs::read).collect::<Result<Vec<_>, _>>()?;
    let (report, signed) = sign(std::fs::read(input)?, &std::fs::read(key)?, certificates, date.parse()?)?;
    print!("{report}");
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, signed)?;
    Ok(())
}

/// `bytes` signed in a new invisible field `Signature1` with the PKCS#8 key `pkcs8` and its
/// `certificates`, claiming the time `when`; one line about it, and the signed file.
pub(crate) fn sign(
    bytes: Vec<u8>,
    pkcs8: &[u8],
    certificates: Vec<Vec<u8>>,
    when: PdfDate,
) -> Result<(String, Vec<u8>), Box<dyn Error>> {
    let mut doc = Document::open_bytes(bytes, OpenOptions::new())?;
    let page = doc.page_info(0)?.id;
    let nowhere = UserSpaceRect::from_corners(0.0, 0.0, 0.0, 0.0);
    let params = SignParams::new(when).with_reason("I approve this document");
    doc.apply(vec![Op::from(Sign::new_field(page, nowhere, "Signature1", params))])?;

    let signed = doc.sign(&SoftwareSigner::from_pkcs8_der(pkcs8, certificates)?)?;
    let signature = (doc.form()?.fields.into_iter())
        .find(|f| f.name == "Signature1" && f.signed)
        .ok_or("the signature is not in the signed file")?;
    Ok((format!("{} holds a signature\n", signature.name), signed))
}
