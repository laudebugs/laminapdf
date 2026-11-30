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
* lamina is never milder than pyHanko, unless the file's `note` says why (pyHanko is blind to
  it, or the standard allows what pyHanko refuses: annotations under a level-3 certification);
* every attack file is reported modified or invalid by lamina: `none` is only for the files
  named `unmodified-*`.

Exits non-zero, listing each file that fails. Needs this folder's requirements.txt.
"""

from __future__ import annotations

import io
import json
import logging
import sys
from pathlib import Path

from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.validation import validate_pdf_signature
from pyhanko_certvalidator import ValidationContext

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


def check(path: Path) -> list[str]:
    expected = json.loads(path.with_suffix(".expected.json").read_text())
    problems: list[str] = []
    theirs = pyhanko_verdict(path)
    if theirs != expected["pyhanko"]:
        problems.append(f"pyHanko says {theirs}, recorded {expected['pyhanko']}")
    ours = expected["lamina"]
    if ours not in LAMINA:
        problems.append(f"lamina's verdict {ours!r} is unknown")
    elif LAMINA[ours] < PYHANKO.get(theirs, 4) and not expected["note"]:
        problems.append(f"lamina says {ours}, milder than pyHanko's {theirs}, and no note says why")
    if ours == "none" and not path.name.startswith("unmodified-"):
        problems.append("lamina reports an attack file as unmodified")
    return problems


def main() -> int:
    if len(sys.argv) != 2:
        print(__doc__)
        return 2
    # pyHanko logs each change it can't explain as a traceback; the verdict is what is read.
    logging.disable(logging.CRITICAL)
    files = sorted(Path(sys.argv[1]).glob("*.pdf"))
    failed = []
    for path in files:
        for problem in check(path):
            failed.append(f"{path.name}: {problem}")
    print(f"{len(files)} files, failed: {len(failed)}")
    for line in failed:
        print(line)
    return 1 if failed or not files else 0


if __name__ == "__main__":
    sys.exit(main())
