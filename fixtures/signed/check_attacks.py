"""Checks lamina's revision classifier against pyHanko's difference analysis (todo E10h).

Run from the repository root with the folder `crates/laminapdf-sign/tests/attacks.rs` writes
when `LAMINA_ATTACKS_OUT=<dir>` is set:

    .venv/bin/python -I fixtures/signed/check_attacks.py <attacks-dir>

Every `<name>.pdf` there is a signed file that something was appended to (a published attack, or
a legitimate update), with a `<name>.expected.json` that records what lamina reports (the test
asserts it, from the same table), what pyHanko's `StandardDiffPolicy` reports for the first
signature (`Sig1`), and, when the two differ, why.

The checks:

* pyHanko's verdict on each file is the one recorded: a new pyHanko that judges a file another
  way fails here, so a change in the oracle is seen, not absorbed;
* lamina is never milder than pyHanko, unless the file's `milder_because` says why (the standard
  allows what pyHanko refuses: annotations under a level-3 certification);
* a structural attack (`kind: structure`: a missing, null, empty or non-hex `/Contents`, a missing,
  empty or shifted `/ByteRange`, a widened gap, a moved `/Contents`) is never intact and valid in
  pyHanko either;
* with `--make-lta`, a real pyHanko archival update (a document timestamp and the validation data
  it writes, and a second round over the `/DSS` the first wrote) is appended to the file certified at level 1 first, and one to the
  level-1 file that has document information, XMP and a `/Version`, made with a throwaway timestamp
  authority, and lamina's verdict on it (`pyhanko-lta-at-p1.lamina.json`, which the Rust test
  writes next) is held to pyHanko's: `permittedLtv` with no finding, the document information
  pyHanko writes with the validation data included (todo E10l, #894);
* every attack file is reported modified or invalid by lamina: `none` is only for the files of
  the families `baseline` and `legitimate`.

Exits non-zero, listing each file that fails. Needs this folder's requirements.txt.
"""

from __future__ import annotations

import datetime
import io
import json
import logging
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign import signers, timestamps
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko_certvalidator import ValidationContext
from pyhanko_certvalidator.registry import SimpleCertificateStore

# How much each answer says changed: pyHanko's `ModificationLevel` names and lamina's.
PYHANKO = {"NONE": 0, "LTA_UPDATES": 1, "FORM_FILLING": 2, "ANNOTATIONS": 3, "OTHER": 4, "ERROR": 4}
LAMINA = {"none": 0, "permittedLtv": 1, "formFill": 2, "annotations": 3, "other": 4, "notChecked": 4}


def pyhanko_verdict(path: Path) -> str:
    """The modification level pyHanko reports for the signature in field `Sig1`; `ERROR` when it cannot read the file."""
    try:
        reader = PdfFileReader(io.BytesIO(path.read_bytes()))
        sig = next(s for s in reader.embedded_signatures if s.field_name == "Sig1")
        status = validate_pdf_signature(sig, ValidationContext(allow_fetching=False))
    except Exception:  # noqa: BLE001 - a file pyHanko refuses to read is a verdict
        return "ERROR"
    # Whether the certification allows that level is pyHanko's `docmdp_ok`, a separate answer:
    # what is compared is what changed.
    return "ERROR" if status.modification_level is None else status.modification_level.name


def pyhanko_intact_and_valid(path: Path) -> bool:
    """Whether pyHanko finds a signature in the file intact and valid (an unreadable file has none)."""
    try:
        reader = PdfFileReader(io.BytesIO(path.read_bytes()))
        return any(
            (st := validate_pdf_signature(sig, ValidationContext(allow_fetching=False))).intact and st.valid
            for sig in reader.embedded_signatures
        )
    except Exception:  # noqa: BLE001
        return False


def check(path: Path) -> list[str]:
    expected = json.loads(path.with_suffix(".expected.json").read_text())
    problems: list[str] = []
    if expected.get("kind") == "structure":
        if pyhanko_intact_and_valid(path):
            problems.append("pyHanko finds the signature intact and valid")
        return problems
    theirs = pyhanko_verdict(path)
    if theirs != expected["pyhanko"]:
        problems.append(f"pyHanko says {theirs}, recorded {expected['pyhanko']}")
    ours = expected["lamina"]
    if ours not in LAMINA:
        problems.append(f"lamina's verdict {ours!r} is unknown")
    elif LAMINA[ours] < PYHANKO.get(theirs, 4) and not expected["milder_because"]:
        problems.append(f"lamina says {ours}, milder than pyHanko's {theirs}, and no `milder_because` says why")
    if expected["milder_because"] and LAMINA.get(ours, 4) >= PYHANKO.get(theirs, 4):
        problems.append("`milder_because` is set but lamina is not milder")
    if ours == "none" and expected["family"] not in ("baseline", "legitimate"):
        problems.append("lamina reports an attack file as unmodified")
    return problems


# The real pyHanko archival updates: what each is made from, and how many rounds it gets.
LTA = {
    "pyhanko-lta-at-p1": ("unmodified-p1", 1),
    # A second round updates a `/DSS` that exists, which a tool may write again as new objects.
    "pyhanko-lta2-at-p1": ("unmodified-p1", 2),
    # The level-1 file with document information, XMP and a `/Version` (todo E10l).
    "pyhanko-lta-with-metadata-at-p1": ("unmodified-with-metadata-p1", 1),
}


def make_lta(directory: Path) -> None:
    """Appends real pyHanko archival updates (timestamp and validation data) to the level-1 files."""
    # Every file of the corpus is signed with the same key: one authority serves them all.
    stamper, context = authority((directory / "unmodified-p1.pdf").read_bytes())
    for name, (source, rounds) in LTA.items():
        data = (directory / f"{source}.pdf").read_bytes()
        for _ in range(rounds):
            out = io.BytesIO()
            stamper.timestamp_pdf(
                IncrementalPdfFileWriter(io.BytesIO(data)), md_algorithm="sha256", validation_context=context, output=out
            )
            data = out.getvalue()
        (directory / f"{name}.pdf").write_bytes(data)


def authority(data: bytes) -> tuple[signers.PdfTimeStamper, ValidationContext]:
    """A throwaway timestamp authority, and a validation context that trusts it and `data`'s signer."""
    import make  # fixtures/signed/make.py: its key, certificate and authority helpers

    sig = PdfFileReader(io.BytesIO(data)).embedded_signatures[0]
    certs = [sig.signer_cert, *sig.other_embedded_certs]
    ca_key, tsa_key = make.key(), make.key()
    ca = make.cert("lamina test CA", ca_key.public_key(), "lamina test CA", ca_key, ca=True)
    tsa_cert = make.cert("lamina test TSA", tsa_key.public_key(), "lamina test CA", ca_key, tsa=True)
    tsa = timestamps.DummyTimeStamper(
        tsa_cert=make.asn1_cert(tsa_cert),
        tsa_key=make.asn1_key(tsa_key),
        certs_to_embed=SimpleCertificateStore.from_certs([make.asn1_cert(ca)]),
        fixed_dt=make.FIXED,
    )
    context = ValidationContext(
        trust_roots=[c for c in certs if c.self_signed != "no"],
        extra_trust_roots=[make.asn1_cert(ca)],
        other_certs=certs,
        allow_fetching=False,
        revocation_mode="soft-fail",
        moment=datetime.datetime(2026, 12, 1, tzinfo=datetime.timezone.utc),
    )
    return signers.PdfTimeStamper(tsa), context


def check_lta(directory: Path) -> list[str]:
    problems = []
    for stem in LTA:
        path = directory / f"{stem}.pdf"
        ours = directory / f"{stem}.lamina.json"
        if not path.exists():
            continue
        if not ours.exists():
            problems.append(f"{stem}.pdf: lamina has not classified it (run the attacks test again)")
            continue
        theirs = pyhanko_verdict(path)
        if theirs != "LTA_UPDATES":
            problems.append(f"{stem}.pdf: pyHanko says {theirs}, recorded LTA_UPDATES")
        found = json.loads(ours.read_text())
        # pyHanko writes the document information with its archival update, which is permitted
        # (ADR 0020, E10l amendment), and the `/DSS` it writes again in new objects on the second
        # round is kept, not overwritten: validation data and metadata only.
        if found["lamina"] != "permittedLtv" or found["findings"]:
            problems.append(f"{stem}.pdf: lamina says {found['lamina']} for {found['findings']}, not permittedLtv")
    return problems


def main() -> int:
    if len(sys.argv) == 3 and sys.argv[1] == "--make-lta":
        logging.disable(logging.CRITICAL)
        make_lta(Path(sys.argv[2]))
        return 0
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    # pyHanko logs each change it can't explain as a traceback; the verdict is what is read.
    logging.disable(logging.CRITICAL)
    files = sorted(p for p in Path(sys.argv[1]).glob("*.pdf") if p.with_suffix(".expected.json").exists())
    failed = []
    for path in files:
        for problem in check(path):
            failed.append(f"{path.name}: {problem}")
    failed.extend(check_lta(Path(sys.argv[1])))
    print(f"{len(files)} files, failed: {len(failed)}")
    for line in failed:
        print(line)
    return 1 if failed or not files else 0


if __name__ == "__main__":
    sys.exit(main())
