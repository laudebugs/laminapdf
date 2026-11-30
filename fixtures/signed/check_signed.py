"""Validates the files `crates/laminapdf-sign/tests/sign.rs` signs (todo E10d).

Run the tests with `LAMINA_SIGNED_OUT=<dir>`, then this script on `<dir>`:

    cargo test -p laminapdf-sign --test sign   # with LAMINA_SIGNED_OUT=<dir>
    .venv/bin/python -I fixtures/signed/check_signed.py <dir>

Every signature in every file must validate in pyHanko 0.38.0 as intact and valid, with the
PAdES (`ETSI.CAdES.detached`) sub-filter carrying the signing-certificate-v2 attribute and no
signing-time attribute (PAdES B-B: the claimed time is `/M`), or the Adobe sub-filter
(`adbe.pkcs7.detached`) carrying a signing time. The newest signature must cover the whole
file with no modification after it. `pdfsig` (poppler-utils) must call each file's signatures
valid: its trust verdict is not read, since the test keys are throwaway and no anchor is
supplied. `qpdf --check` must be clean too. A missing tool fails the run: nothing is skipped.

Exits non-zero, listing each file that fails. Needs this folder's requirements.txt and `pdfsig`.
"""

from __future__ import annotations

import logging
import shutil
import subprocess
import sys
from pathlib import Path

from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.diff_analysis import ModificationLevel
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko_certvalidator import ValidationContext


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
    failed = [f"{p.name}: {why}" for p in files if (why := check(p)) is not None]
    print(f"{len(files)} files, failed: {len(failed)}")
    for line in failed:
        print(line)
    return 1 if failed or not files else 0


if __name__ == "__main__":
    sys.exit(main())
