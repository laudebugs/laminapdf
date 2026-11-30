"""Checks that lamina's signature validation agrees with pyHanko's (todo E10g).

Run from the repository root, optionally with the folder `check_signed.py` reads (the files
`crates/laminapdf-sign/tests/sign.rs` signs):

    .venv/bin/python -I fixtures/signed/check_validation.py [signed-by-lamina-dir]

Every `*.pdf` here and in that folder is validated as it is and in each variant made from it:

* a byte changed inside the first and inside the second signed range (`digest mismatch`);
* the file truncated; a `/ByteRange` that is shifted, and one that covers a different range;
* an incremental update appended after the signature (covered, with a later revision);
* a digest algorithm and a signature algorithm nobody supports.

And, for the trust and time inputs, with no anchors, with the file's own root as the anchor at the
fixture time, long after and long before the certificates' validity, and with another file's root.

pyHanko's verdicts (intact, valid, trusted, coverage) are the oracle; lamina's come from
`crates/laminapdf-sign/tests/cases.rs`. They must agree on every case: a signature is "good" only
when intact and valid in both. Also checked: lamina reports the changed byte as `digest mismatch`
and an unknown algorithm as `signature-algorithm-unsupported`. Revocation has no oracle here
(no recorded responses): `crates/laminapdf-sign/tests/revocation.rs` builds its own.

Exits non-zero, listing each case that disagrees. Needs this folder's requirements.txt.
"""

from __future__ import annotations

import datetime
import io
import json
import logging
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

from asn1crypto import x509 as asn1_x509
from pyhanko.pdf_utils.incremental_writer import IncrementalPdfFileWriter
from pyhanko.pdf_utils.reader import PdfFileReader
from pyhanko.sign.validation import KeyUsageConstraints, validate_pdf_signature, validate_pdf_timestamp
from pyhanko_certvalidator import ValidationContext

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
UTC = datetime.timezone.utc
# Inside every fixture certificate's validity (a day before 2026-10-29, ten years).
NOW = datetime.datetime(2026, 12, 1, tzinfo=UTC)
LATE = datetime.datetime(2040, 1, 1, tzinfo=UTC)
EARLY = datetime.datetime(2020, 1, 1, tzinfo=UTC)
SHA256 = bytes.fromhex("608648016503040201")
SHA256_WITH_RSA = bytes.fromhex("2a864886f70d01010b")


def roots_of(data: bytes) -> list[bytes]:
    """The self-signed certificates a file's signatures carry, DER."""
    out: list[bytes] = []
    with io.BytesIO(data) as f:
        for sig in PdfFileReader(f).embedded_signatures:
            for c in [sig.signer_cert, *sig.other_embedded_certs]:
                if c.self_signed != "no" and c.dump() not in out:
                    out.append(c.dump())
    return out


def pyhanko(data: bytes, anchors: list[bytes], now: datetime.datetime) -> dict:
    """What pyHanko says of each signature: `{"unreadable": bool, "signatures": [...]}`."""
    try:
        with io.BytesIO(data) as f:
            reader = PdfFileReader(f)
            signatures = []
            for sig in reader.embedded_signatures:
                # The fixtures' certificates have no key usage extension. pyHanko's default policy
                # asks for nonRepudiation; lamina asks only that a key usage, when present, allows
                # signing, so the oracle gets the same question.
                usage = KeyUsageConstraints(key_usage=set())

                def check(roots: list[bytes]):
                    context = ValidationContext(
                        trust_roots=[asn1_x509.Certificate.load(a) for a in roots],
                        allow_fetching=False,
                        moment=now,
                    )
                    if str(sig.sig_object.get("/Type")) == "/DocTimeStamp":
                        return validate_pdf_timestamp(sig, context)
                    return validate_pdf_signature(sig, context, key_usage_settings=usage)

                # Two roots with one name but different keys (the fixtures' and the test keys') trip
                # an assert in pyhanko-certvalidator, so each signature gets the anchors among the
                # certificates it carries; an anchor it doesn't carry could not vouch for it anyway.
                carried = {c.dump() for c in [sig.signer_cert, *sig.other_embedded_certs]}
                try:
                    status = check([a for a in anchors if a in carried])
                except Exception as e:  # noqa: BLE001 - any failure is "not good"
                    signatures.append({"field": str(sig.field_name), "good": False, "trusted": False, "coverage": "none", "error": type(e).__name__})
                    continue
                coverage = {"ENTIRE_FILE": "whole", "ENTIRE_REVISION": "earlier"}.get(status.coverage.name, "none")
                signatures.append({
                    "field": str(sig.field_name),
                    "good": bool(status.intact and status.valid),
                    "trusted": bool(status.trusted),
                    "coverage": coverage,
                })
            return {"unreadable": False, "signatures": signatures}
    except Exception as e:  # noqa: BLE001
        return {"unreadable": True, "signatures": [], "error": type(e).__name__}


def pair(theirs: list[dict], ours: list[dict], key: str, failures: list[str]) -> list[dict]:
    """Lamina's signatures in pyHanko's order, matched by field name: never by position, so two tools
    that list signatures in another order cannot be mistaken for disagreeing, nor mis-paired."""
    names = [s["field"] for s in theirs]
    ours_names = [s["field"] for s in ours]
    if len(theirs) != len(ours) or sorted(names) != sorted(ours_names) or len(set(names)) != len(names):
        if len(theirs) == len(ours):
            failures.append(f"{key}: the signature fields differ: {names} (pyHanko) vs {ours_names} (lamina)")
        return ours
    by_name = {s["field"]: s for s in ours}
    return [by_name[n] for n in names]


def byte_range(data: bytes) -> tuple[re.Match[bytes], list[int]]:
    match = None
    for match in re.finditer(rb"/ByteRange\s*\[\s*(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*\]", data):
        pass
    assert match is not None, "no /ByteRange"
    return match, [int(g) for g in match.groups()]


def with_range(data: bytes, numbers: list[int]) -> bytes:
    """`data` with its last `/ByteRange` rewritten, in the same number of bytes."""
    match, _ = byte_range(data)
    text = b"/ByteRange [" + b" ".join(str(n).encode() for n in numbers) + b"]"
    text += b" " * (len(match.group(0)) - len(text))
    assert len(text) == len(match.group(0)), "the new /ByteRange is longer"
    return data[: match.start()] + text + data[match.end():]


def patch_contents(data: bytes, old: bytes, new: bytes) -> bytes:
    """`data` with every `old` in the last signature's CMS replaced by `new` (same length)."""
    _, (_, b, c, _) = byte_range(data)
    hexed = data[b + 1 : c - 1]
    raw = bytes.fromhex(hexed.decode())
    assert old in raw and len(old) == len(new)
    out = raw.replace(old, new).hex()
    out = out.upper() if hexed != hexed.lower() else out
    return data[: b + 1] + out.encode() + data[c - 1 :]


def appended_update(data: bytes) -> bytes | None:
    """`data` followed by an incremental update that sets `/Lang`, through pyHanko."""
    try:
        w = IncrementalPdfFileWriter(io.BytesIO(data), strict=False)
        w.root["/Lang"] = "en-US"
        w.update_root()
        out = io.BytesIO()
        w.write(out)
        return out.getvalue()
    except Exception:  # noqa: BLE001 - a file that can't be updated has no such variant
        return None


def variants(name: str, data: bytes) -> list[tuple[str, bytes]]:
    _, (_, b, c, d) = byte_range(data)
    out = [(f"{name}", data)]
    # The first range's byte 15 lies in the file's first object, which every signature covers.
    for label, at in (("first-range", 15), ("second-range", c + d - 3)):
        bad = bytearray(data)
        bad[at] ^= 0x01
        out.append((f"{name}@{label}", bytes(bad)))
    out.append((f"{name}@truncated", data[:-40]))
    # A byte after the CMS, in the zero padding of /Contents, signs nothing: pyHanko ignores what
    # follows the DER, lamina refuses it (the padding must be zeros), so a signature never
    # carries bytes nobody signed.
    padded = bytearray(data)
    padded[c - 2] = ord("1") if padded[c - 2] == ord("0") else padded[c - 2]
    if bytes(padded) != data:
        out.append((f"{name}@padding-garbage", bytes(padded)))
    out.append((f"{name}@shifted-range", with_range(data, [0, b, c - 1, d])))
    out.append((f"{name}@different-range", with_range(data, [0, b, c, d - 12])))
    appended = appended_update(data)
    if appended is not None:
        out.append((f"{name}@appended-update", appended))
    for label, old, new in (
        ("unknown-digest", SHA256, SHA256[:-1] + b"\x09"),
        ("unknown-signature-algorithm", SHA256_WITH_RSA, SHA256_WITH_RSA[:-1] + b"\x0f"),
    ):
        try:
            out.append((f"{name}@{label}", patch_contents(data, old, new)))
        except AssertionError:
            pass  # an ECDSA signature has neither OID
    return out


def main() -> int:
    logging.disable(logging.CRITICAL)
    sources = sorted(HERE.glob("*.pdf"))
    if len(sys.argv) > 1:
        sources += sorted(Path(sys.argv[1]).glob("*.pdf"))
    holder = tempfile.TemporaryDirectory(prefix="lamina-validation-")
    work = Path(holder.name)
    cases: list[dict] = []
    expected: dict[str, dict] = {}
    foreign: bytes | None = None
    pool: list[tuple[str, bytes]] = []
    for path in sources:
        data = path.read_bytes()
        try:
            roots = roots_of(data)
        except Exception:  # noqa: BLE001 - files with no readable signature (usage rights)
            continue
        if not roots:
            continue
        pool.append((path.name, data))
        foreign = foreign or roots[0]
    assert foreign is not None, "no signed fixtures"
    for name, data in pool:
        roots = roots_of(data)
        other = next((r for r in [foreign] if r not in roots), None)
        for label, variant in variants(name, data):
            file = work / (label.replace("@", "__") + ".pdf")
            file.write_bytes(variant)
            anchor_files = []
            for i, root in enumerate(roots):
                anchor = work / f"{file.stem}.root{i}.der"
                anchor.write_bytes(root)
                anchor_files.append(str(anchor))
            settings = [("no-anchors", [], [], NOW), ("anchored", roots, anchor_files, NOW)]
            if label == name:
                # A document timestamp's authority is judged when it stamped (RFC 3161, PAdES);
                # pyHanko judges it at the moment it is given, so these settings skip it.
                if "Timestamp" not in str(pyhanko(variant, [], NOW)) and not name.startswith("timestamp"):
                    settings += [("late", roots, anchor_files, LATE), ("early", roots, anchor_files, EARLY)]
                if other:
                    foreign_file = work / f"{file.stem}.foreign.der"
                    foreign_file.write_bytes(other)
                    settings.append(("foreign-anchor", [other], [str(foreign_file)], NOW))
            for setting, anchors, files, now in settings:
                key = f"{label}|{setting}"
                cases.append({"key": key, "path": str(file), "now": int(now.timestamp()), "anchors": files})
                expected[key] = pyhanko(variant, anchors, now)
    cases_file = work / "cases.json"
    cases_file.write_text(json.dumps(cases))
    out_file = work / "verdicts.json"
    env = {**os.environ, "LAMINA_VALIDATE_CASES": str(cases_file), "LAMINA_VALIDATE_OUT": str(out_file)}
    run = subprocess.run(
        ["cargo", "test", "-p", "laminapdf-sign", "--test", "cases"], cwd=ROOT, env=env, capture_output=True, text=True
    )
    if run.returncode != 0:
        print(run.stdout[-2000:], run.stderr[-2000:])
        return 1
    lamina = {c["key"]: v for c, v in zip(cases, json.loads(out_file.read_text()))}
    failures: list[str] = []
    stats = {"good": 0, "bad": 0, "trusted": 0, "untrusted": 0, "compared": 0}
    for key, theirs in expected.items():
        ours = lamina[key]
        osigs = pair(theirs["signatures"], ours["signatures"], key, failures)
        a = [s["good"] for s in theirs["signatures"]]
        b = [s["valid"] for s in osigs]
        # A file pyHanko can't read has no good signature. Lamina reads files it repairs, and an
        # earlier signature untouched by the damage stays valid (and says how many bytes follow
        # what it covers), but none may claim to cover the whole damaged file.
        if theirs["unreadable"] or not a:
            if b and b[-1] and osigs[-1]["coverage"] == "whole":
                failures.append(f"{key}: pyHanko reads no signature, lamina calls the newest valid and whole-file")
            continue
        if "@padding-garbage" in key:
            if not (a[-1] and not b[-1]):
                failures.append(f"{key}: expected pyHanko good and lamina refusing, got {a} and {b}")
            continue
        stats["compared"] += 1
        if a != b:
            failures.append(f"{key}: good {a} (pyHanko) vs valid {b} (lamina)")
            continue
        for s, ours_sig in zip(theirs["signatures"], osigs):
            stats["good" if s["good"] else "bad"] += 1
            if not s["good"]:
                if ours_sig["trust"] == "trusted":
                    failures.append(f"{key}: lamina trusts a signature that is not valid")
                continue
            stats["trusted" if s["trusted"] else "untrusted"] += 1
            setting = key.split("|")[-1]
            if s["trusted"]:
                want = "trusted"
            elif setting in ("late", "early"):
                want = "expired"
            else:
                want = "untrusted"
            if ours_sig["trust"] != want:
                failures.append(f"{key}: trust {ours_sig['trust']} (lamina), expected {want} (pyHanko trusted {s['trusted']})")
            if s["coverage"] != ours_sig["coverage"]:
                failures.append(f"{key}: coverage {s['coverage']} (pyHanko) vs {ours_sig['coverage']} (lamina)")
        if "@first-range" in key or "@second-range" in key:
            for ours_sig in osigs[-1:]:
                if ours_sig["valid"] or "digest mismatch" not in ours_sig["integrity"]:
                    # A byte that broke the file's syntax is a different failure, which is fine.
                    if not ours["unreadable"] and "Malformed" not in ours_sig["integrity"]:
                        failures.append(f"{key}: expected `digest mismatch`, got {ours_sig['integrity']}")
        if "@unknown-" in key:
            # The patched signature is the newest: lamina must call it unsupported, by code, and
            # never valid; pyHanko must not call it good.
            last = osigs[-1] if osigs else None
            if last is None or last["code"] != "signature-algorithm-unsupported" or last["valid"]:
                failures.append(f"{key}: expected the newest signature unsupported, got {last}")
            if any(x["good"] for x in theirs["signatures"][-1:]):
                failures.append(f"{key}: pyHanko calls the unknown algorithm good")
    # Agreement on nothing proves nothing: each class must have been exercised.
    for needed in ("good", "bad", "trusted", "untrusted"):
        if stats[needed] == 0:
            failures.append(f"no case exercised the `{needed}` class")
    classes = sorted({x.get("error") for v in expected.values() for x in [v, *v["signatures"]] if x.get("error")})
    print(f"pyHanko failed with: {classes}")
    # Only the failures expected of damaged or unsupported files: an unrelated exception is a
    # bug in this script or in pyHanko, not a verdict.
    for name in classes:
        if name not in ("PdfReadError", "SignatureValidationError"):
            failures.append(f"pyHanko raised {name}, which no variant expects")
    for key, v in expected.items():
        if "@unknown-" in key:
            errors = {x.get("error") for x in v["signatures"][-1:]}
            if errors - {None, "SignatureValidationError"}:
                failures.append(f"{key}: pyHanko failed with {errors}, expected a validation error")
    print(f"{len(expected)} cases from {len(pool)} files ({stats}), disagreements: {len(failures)}")
    for line in failures:
        print(line)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
