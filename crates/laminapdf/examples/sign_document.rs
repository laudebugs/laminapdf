//! Sign a document with a PAdES B-B signature, the key held in a file.
//!
//! The signature goes into a new invisible signature field on the first page and is appended
//! after the original bytes, so earlier signatures stay valid. The key is a PKCS#8 ECDSA key and
//! the certificates follow it, the signer's own first; both are DER files. For a key that lives
//! in a smart card, WebCrypto or a service, call `prepare_signature` and `finish_signature` and
//! sign the bytes in between yourself: the key never needs to reach the library.
//!
//! ```sh
//! cargo run -p laminapdf --example sign_document -- in.pdf key.der cert.der [chain.der …] [out.pdf]
//! ```

use std::error::Error;
use std::path::PathBuf;

use laminapdf::{Document, Op, OpenOptions, PdfDate, Sign, SignParams, SoftwareSigner, UserSpaceRect};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if args.len() < 3 {
        return Err("usage: sign_document in.pdf key.der cert.der [chain.der …] [out.pdf]".into());
    }
    let out = if args.last().is_some_and(|p| p.extension().is_some_and(|e| e == "pdf")) && args.len() > 3 {
        args.pop()
    } else {
        None
    }
    .unwrap_or_else(|| PathBuf::from("target/examples-out/sign_document.pdf"));
    let certificates = args.iter().skip(2).map(std::fs::read).collect::<Result<Vec<_>, _>>()?;
    // The edge's clock fills the time: the library takes none of its own.
    let now = "D:20261130120000Z".parse()?;
    let (report, signed) = sign(std::fs::read(&args[0])?, &std::fs::read(&args[1])?, certificates, now)?;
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
