"""Validates the files `crates/laminapdf-sign/tests/sign.rs` and `certify.rs` sign (todos E10d
and E10f).

Run the tests with `LAMINA_SIGNED_OUT=<dir>`, then this script on `<dir>`:

    cargo test -p laminapdf-sign --test sign --test certify   # with LAMINA_SIGNED_OUT=<dir>
    .venv/bin/python -I fixtures/signed/check_signed.py <dir>

Every signature in every file must validate in pyHanko 0.38.0 as intact and valid, with the
PAdES (`ETSI.CAdES.detached`) sub-filter carrying the signing-certificate-v2 attribute and no
signing-time attribute (PAdES B-B: the claimed time is `/M`), or the Adobe sub-filter
(`adbe.pkcs7.detached`) carrying a signing time. The newest signature must cover the whole
file with no modification after it. `pdfsig` (poppler-utils) must call each file's signatures
valid: its trust verdict is not read, since the test keys are throwaway and no anchor is
supplied. `qpdf --check` must be clean too. A missing tool fails the run: nothing is skipped.

The certified and locked files (`SEMANTICS`) are also held to what they promise (ISO 32000-2
§12.8.2.2 and §12.8.2.4): pyHanko must read the `DocMDP` level or the `FieldMDP` lock the file
was signed with, and a change appended after the signature must be accepted or refused as the
level and the lock say. The probes fill in a form field, the locked one and a free one, and
rotate the page: filling needs level 2 or 3 and a field no lock covers; rotating is never
allowed. pyHanko 0.38.0 does not accept a new annotation at level 3, so none is probed.

Exits non-zero, listing each file that fails. Needs this folder's requirements.txt and `pdfsig`.
"""

from __future__ import annotations

import io
import logging
import shutil
import subprocess
import sys
from pathlib import Path

from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.pdf_utils import generic
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.sign.diff_analysis import ModificationLevel
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko_certvalidator import ValidationContext


# What each certified or locked file was signed with: the certification level (`/P`, or None)
# and the lock as (action, fields, or None), for a file with one signature the probes can
# append to. A file that holds an approval after its certification is read for its first
# signature only (`AFTER`).
DECOY = "/ByteRange [0 9999999999 9999999999 9999999999] /Contents <00>"
SEMANTICS: dict[str, tuple[int | None, tuple[str, tuple[str, ...]] | None]] = {
    "invoice-certified-p1.pdf": (1, None),
    "invoice-certified-p2.pdf": (2, None),
    "invoice-certified-p3.pdf": (3, None),
    "invoice-certified-p2-locked.pdf": (2, ("/Include", ("number",))),
    "invoice-locked-include.pdf": (None, ("/Include", ("number", "date"))),
    "invoice-locked-exclude.pdf": (None, ("/Exclude", ("item1",))),
    "invoice-locked-all.pdf": (None, ("/All", ())),
    "invoice-field-lock-held.pdf": (None, ("/Include", ("number",))),
    # A lock's `/P` limits an approval signature (PDF 2.0), and the stricter of a request's level,
    # a lock's `/P` and the seed values' `/MDP` is the certification.
    "invoice-approval-lock-p2.pdf": (2, ("/Include", ("number",))),
    "invoice-certified-stricter.pdf": (2, ("/Include", ("number",))),
    "invoice-seed-mdp.pdf": (2, None),
    # A lock's field names are text in the signature dictionary, whatever they say.
    "invoice-locked-decoy.pdf": (None, ("/Include", (DECOY,))),
}
AFTER = {"invoice-certified-p2-then-approval.pdf": 2}
# Files whose second signature is the one to read: the level pyHanko must find in its field's
# `/Lock /P`, a field a later fill is allowed in, and the one its lock holds.
SECOND = {"invoice-lock-p-second.pdf": (2, "item1", "number")}


def append(data: bytes, change: str) -> bytes:
    """`data` with an incremental revision that fills in `change`'s field or rotates the page."""
    writer = IncrementalPdfFileWriter(io.BytesIO(data))
    if change == "rotate":
        page = writer.root["/Pages"]["/Kids"][0].get_object()
        page["/Rotate"] = generic.NumberObject(90)
        writer.update_container(page)
    else:
        for ref in writer.root["/AcroForm"]["/Fields"]:
            field = ref.get_object()
            if field.get("/T") == change:
                field["/V"] = generic.TextStringObject("7")
                writer.mark_update(ref)
                break
        else:
            # A probe that changes nothing would be "accepted" by every level.
            raise LookupError(f"no form field {change!r} to fill in")
    out = io.BytesIO()
    writer.write(out)
    return out.getvalue()


def accepted(data: bytes) -> bool:
    """Whether pyHanko finds every signature in `data` intact and its changes allowed."""
    signatures = PdfFileReader(io.BytesIO(data)).embedded_signatures
    for sig in signatures:
        status = validate_pdf_signature(sig, ValidationContext(allow_fetching=False))
        if not (status.intact and status.valid and status.docmdp_ok is not False and status.docmdp_ok is not None):
            return False
    return True


def semantics(path: Path) -> str | None:
    """Reads the certification and lock back through pyHanko and probes what they allow."""
    data = path.read_bytes()
    if path.name in AFTER:
        sig = PdfFileReader(io.BytesIO(data)).embedded_signatures[0]
        status = validate_pdf_signature(sig, ValidationContext(allow_fetching=False))
        ok = sig.docmdp_level is not None and sig.docmdp_level.value == AFTER[path.name]
        if not (ok and status.docmdp_ok and status.modification_level == ModificationLevel.FORM_FILLING):
            return f"the certification at {AFTER[path.name]} didn't allow the signature after it"
        return None
    if path.name in SECOND:
        level, free, locked = SECOND[path.name]
        sig = PdfFileReader(io.BytesIO(data)).embedded_signatures[1]
        status = validate_pdf_signature(sig, ValidationContext(allow_fetching=False))
        if not (status.intact and status.valid and sig.docmdp_level and sig.docmdp_level.value == level):
            return f"pyHanko reads the second signature's level as {sig.docmdp_level}"
        # A later change must be accepted or refused for the second signature as its lock says.
        for change, expected in ((free, True), (locked, False), ("rotate", False)):
            later = PdfFileReader(io.BytesIO(append(data, change))).embedded_signatures[1]
            ok = validate_pdf_signature(later, ValidationContext(allow_fetching=False)).docmdp_ok
            if bool(ok) != expected:
                return f"{change} appended after the second signature: docmdp_ok {ok}, expected {expected}"
        return None
    if path.name not in SEMANTICS:
        return None
    level, lock = SEMANTICS[path.name]
    sig = PdfFileReader(io.BytesIO(data)).embedded_signatures[0]
    if (sig.docmdp_level.value if sig.docmdp_level else None) != level:
        return f"pyHanko reads the certification as {sig.docmdp_level}, not {level}"
    read = sig.fieldmdp
    if (None if read is None else (str(read.action.value), tuple(read.fields or ()))) != lock:
        return f"pyHanko reads the lock as {read}, not {lock}"
    if path.name == "invoice-locked-decoy.pdf":
        return None  # no field has that name: nothing more to probe
    locked = {
        None: lambda name: False,
        "/All": lambda name: True,
        "/Include": lambda name: name in (lock[1] if lock else ()),
        "/Exclude": lambda name: name not in (lock[1] if lock else ()),
    }[lock[0] if lock else None]
    for change in ("number", "item1", "rotate"):
        expected = change != "rotate" and (level is None or level >= 2) and not locked(change)
        if accepted(append(data, change)) != expected:
            return f"{change} appended after the signature: pyHanko {'refuses' if expected else 'accepts'} it"
    return None


def check(path: Path) -> str | None:
    with path.open("rb") as f:
        signatures = PdfFileReader(f).embedded_signatures
        if not signatures:
            return "no signature"
        for index, sig in enumerate(signatures):
            # The test CA is thrown away after each run: trust can't be checked, only the
            # signature's integrity and what changed after it.
            status = validate_pdf_signature(sig, ValidationContext(allow_fetching=False))
            who = f"{sig.field_name}"
            if not (status.intact and status.valid):
                return f"{who}: not intact and valid"
            if "/M" not in sig.sig_object:
                return f"{who}: no /M"
            subfilter = str(sig.sig_object["/SubFilter"])
            attributes = {a["type"].native for a in sig.signer_info["signed_attrs"]}
            if subfilter == "/ETSI.CAdES.detached":
                if "signing_certificate_v2" not in attributes or "signing_time" in attributes:
                    return f"{who}: not PAdES B-B attributes {sorted(attributes)}"
            elif subfilter == "/adbe.pkcs7.detached":
                if "signing_time" not in attributes:
                    return f"{who}: no signing time"
            else:
                return f"{who}: sub-filter {subfilter}"
            if {"content_type", "message_digest"} - attributes:
                return f"{who}: missing content type or message digest"
            last = index == len(signatures) - 1
            if last and (status.coverage.name != "ENTIRE_FILE" or status.modification_level != ModificationLevel.NONE):
                return f"{who}: the newest signature covers {status.coverage.name}, {status.modification_level}"
            if not last and status.coverage.name != "ENTIRE_REVISION":
                return f"{who}: covers {status.coverage.name}"
    if (why := semantics(path)) is not None:
        return why
    out = subprocess.run(["pdfsig", str(path)], capture_output=True, text=True).stdout
    if "Signature is Valid." not in out or "Signature is Invalid" in out:
        return "pdfsig: " + " ".join(line.strip() for line in out.splitlines() if "Validation" in line)
    qpdf = subprocess.run(["qpdf", "--check", str(path)], capture_output=True, text=True)
    if qpdf.returncode != 0:
        return "qpdf: " + (qpdf.stdout.strip().splitlines() or [qpdf.stderr])[-1]
    return None


def main() -> int:
    missing = [tool for tool in ("pdfsig", "qpdf") if shutil.which(tool) is None]
    if missing:
        print(f"missing tools: {', '.join(missing)}")
        return 1
    # pyHanko logs each change it can't explain as a traceback; the verdict is what is read.
    logging.disable(logging.ERROR)
    files = sorted(Path(sys.argv[1]).glob("*.pdf"))
    # A renamed file would silently stop being probed: every one the checks name must be there.
    named = {*SEMANTICS, *AFTER, *SECOND}
    absent = sorted(named - {p.name for p in files})
    if absent:
        print(f"expected files missing from {sys.argv[1]}: {', '.join(absent)}")
        return 1
    failed = [f"{p.name}: {why}" for p in files if (why := check(p)) is not None]
    print(f"{len(files)} files, failed: {len(failed)}")
    for line in failed:
        print(line)
    return 1 if failed or not files else 0


if __name__ == "__main__":
    sys.exit(main())
