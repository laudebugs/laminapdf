"""Validates the files `crates/laminapdf/tests/signed_gating.rs` saves.

Run the test with `LAMINA_SIGNED_GATING_OUT=<dir>`, then this script on `<dir>`:

* `allowed/`: an op that broke nothing, saved incrementally on an approval-signed file. Each
  signature must still validate in pyHanko, intact (its `/ByteRange` covers the bytes it
  signed), with the later revision reported as a modification; `pdfsig` must call it valid.
* `overridden/`: an op saved through the override. pyHanko must find no signature, and
  `pdfsig` none that is broken.
* `created/`: a file with new signature fields (E9f), one visible with a `/Lock` and seed values
  and one invisible. pyHanko must read the lock and seed values the file holds, sign each field
  on its own (following the seed values) and validate the signature. Each is signed apart: after
  a lock's fields, pyHanko 0.38.0 reports a later signature as a change to the locked fields'
  appearance streams.

Exits non-zero, listing each file that fails. Needs this folder's requirements.txt and
`pdfsig` (poppler-utils).
"""

from __future__ import annotations

import importlib.util
import io
import subprocess
import sys
import logging
from pathlib import Path

from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign import fields, signers
from pyhanko.sign.diff_analysis import ModificationLevel
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko_certvalidator import ValidationContext
from pyhanko_certvalidator.registry import SimpleCertificateStore


def pdfsig(path: Path) -> str:
    return subprocess.run(["pdfsig", str(path)], capture_output=True, text=True).stdout


def allowed(path: Path) -> str | None:
    with path.open("rb") as f:
        sigs = PdfFileReader(f).embedded_signatures
        if not sigs:
            return "no signature left"
        for sig in sigs:
            # The fixtures' CA is thrown away after each run: trust and revocation can't be
            # checked, only the signature's integrity and what changed after it.
            status = validate_pdf_signature(sig, ValidationContext(allow_fetching=False))
            if not (status.intact and status.valid):
                return f"{sig.field_name}: not intact"
            if status.coverage.name != "ENTIRE_REVISION":
                return f"{sig.field_name}: covers {status.coverage.name}"
            if status.modification_level is None or status.modification_level == ModificationLevel.NONE:
                return f"{sig.field_name}: no later revision reported"
    out = pdfsig(path)
    if "Signature is Valid." not in out or "Signature is Invalid" in out:
        return "pdfsig: " + " ".join(l.strip() for l in out.splitlines() if "Validation" in l)
    return None


def overridden(path: Path) -> str | None:
    with path.open("rb") as f:
        if PdfFileReader(f).embedded_signatures:
            return "a signature is left"
    # pdfsig still lists the signature field, which the override keeps unsigned.
    out = pdfsig(path)
    if "Signature Validation" in out:
        return "pdfsig: a signature is left"
    return None


def make_helpers():
    """`make.py`'s throwaway keys and certificates (this script may run in isolated mode, which
    leaves its own folder off the import path)."""
    spec = importlib.util.spec_from_file_location("make", Path(__file__).resolve().parent / "make.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def throwaway_signer() -> signers.SimpleSigner:
    make = make_helpers()
    ca_key, signer_key = make.key(), make.key()
    ca = make.cert("lamina test CA", ca_key.public_key(), "lamina test CA", ca_key, ca=True)
    leaf = make.cert("lamina test signer", signer_key.public_key(), "lamina test CA", ca_key)
    return signers.SimpleSigner(
        signing_cert=make.asn1_cert(leaf),
        signing_key=make.asn1_key(signer_key),
        cert_registry=SimpleCertificateStore.from_certs([make.asn1_cert(ca)]),
    )


def created(path: Path) -> str | None:
    """The new signature fields of a file: `ApprovalSignature` locks `name` and `agree` and has
    seed values (the PAdES sub-filter and one reason, both required); `CountersignSignature` is
    invisible and has neither. Each is read, then signed alone and validated."""
    data = path.read_bytes()
    found = {}
    for name, value, ref in fields.enumerate_sig_fields(PdfFileReader(io.BytesIO(data))):
        if value is not None:
            return f"{name}: already signed"
        field = ref.get_object()
        found[name] = (field["/Lock"] if "/Lock" in field else None, field["/SV"] if "/SV" in field else None)
    if sorted(found) != ["ApprovalSignature", "CountersignSignature"]:
        return f"unexpected signature fields {sorted(found)}"
    lock, sv = found["ApprovalSignature"]
    if lock is None or sv is None:
        return "ApprovalSignature: no /Lock or /SV"
    mdp = fields.FieldMDPSpec.from_pdf_object(lock)
    seed = fields.SigSeedValueSpec.from_pdf_object(sv)
    if (mdp.action, sorted(mdp.fields)) != (fields.FieldMDPAction.INCLUDE, ["agree", "name"]):
        return f"ApprovalSignature: lock reads {mdp}"
    wanted = fields.SigSeedValFlags.SUBFILTER | fields.SigSeedValFlags.REASONS
    if (
        seed.flags != wanted
        or seed.subfilters != [fields.SigSeedSubFilter.PADES]
        or seed.reasons != ["I approve this form"]
    ):
        return f"ApprovalSignature: seed values read {seed}"
    invisible = found["CountersignSignature"]
    if invisible[0] is not None or invisible[1] is not None:
        return "CountersignSignature: a lock or seed values it should not have"
    signer = throwaway_signer()
    for name, reason in [("ApprovalSignature", "I approve this form"), ("CountersignSignature", None)]:
        out = io.BytesIO()
        meta = signers.PdfSignatureMetadata(
            field_name=name, subfilter=fields.SigSeedSubFilter.PADES, md_algorithm="sha256", reason=reason
        )
        signers.PdfSigner(meta, signer=signer).sign_pdf(IncrementalPdfFileWriter(io.BytesIO(data)), output=out)
        sigs = PdfFileReader(io.BytesIO(out.getvalue())).embedded_signatures
        if len(sigs) != 1 or sigs[0].field_name != name:
            return f"{name}: signing left {len(sigs)} signatures"
        status = validate_pdf_signature(sigs[0], ValidationContext(allow_fetching=False))
        if not (status.intact and status.valid):
            return f"{name}: the signature isn't intact"
    return None


def main() -> int:
    # pyHanko logs each page-tree change it can't explain as a traceback; the verdict is what
    # the check reads (the modification level).
    logging.disable(logging.ERROR)
    root = Path(sys.argv[1])
    failed = []
    counts = {}
    for kind, check in [("allowed", allowed), ("overridden", overridden), ("created", created)]:
        files = sorted((root / kind).glob("*.pdf"))
        counts[kind] = len(files)
        for path in files:
            if (why := check(path)) is not None:
                failed.append(f"{kind}/{path.name}: {why}")
    print(
        f"allowed: {counts['allowed']} files, overridden: {counts['overridden']} files, "
        f"created: {counts['created']} files, failed: {len(failed)}"
    )
    for line in failed:
        print(line)
    return 1 if failed or not all(counts.values()) else 0


if __name__ == "__main__":
    sys.exit(main())
