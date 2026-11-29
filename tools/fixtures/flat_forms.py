#!/usr/bin/env python3
"""Writes fixtures/forms/flat/: the labelled set for field detection (todo E9d).

Each `NAME.pdf` is a fillable form flattened by laminapdf's `FlattenForm` (E8g), so what is left is
what a person sees on paper, and each `NAME.labels.json` lists the original form's fields (their
kind and their rectangle in top-left page space, ADR 0027), so the labels come from the real
fields and not from the detector's own idea of a field. Signature fields are not flattened and
stay as widgets, so they are not labelled either.

The forms are of two kinds: the script's own, drawn in `flat_forms_own.py` (MIT OR Apache-2.0), and
US federal forms with no copyright (17 U.S.C. §105), downloaded from the URL in FEDERAL and pinned
by their SHA-256; the SBA form already in fixtures/forms/ is the first. Run it from the repository
root; the downloaded forms are kept in the folder named by --cache (default target/flat-forms), and
laminapdf runs once to flatten, through `cargo run -p laminapdf-cli --example flatten-forms`.

    python3 tools/fixtures/flat_forms.py [--cache DIR]

needs `pypdf` (tools/fixtures/requirements.txt) and cargo; the federal forms are fetched with urllib.

A federal form is pinned by its SHA-256. The IRS serves its current revision at the same URL, so
after a revision the download no longer matches: fetch the revision you want, check it by eye,
put its date and hash in FEDERAL and in fixtures/README.md, and regenerate (the labels and the
flat file both change). `irs-fss4` is the held-out form: the detector was never tuned on it, and
the test reports its score on its own.
"""

import argparse
import hashlib
import json
import subprocess
import urllib.request
from pathlib import Path

import pypdf
from flat_forms_own import write_own

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "fixtures" / "forms" / "flat"

# name: (URL, retrieved, SHA-256 of the downloaded file). The SBA form is in fixtures/forms/.
FEDERAL = {
    "irs-fw9": ("https://www.irs.gov/pub/irs-pdf/fw9.pdf", "2026-11-29", "2d420cbb4123dcf1fb82595b2359cfbb5d81f00b9df9d359fcc7af361d093f53"),
    "irs-fw4": ("https://www.irs.gov/pub/irs-pdf/fw4.pdf", "2026-11-29", "92444d8856ce55d9e25dca8b6d1420634fc68b11e1ab1f760916ea29ddd312b2"),
    "irs-f8821": ("https://www.irs.gov/pub/irs-pdf/f8821.pdf", "2026-11-29", "8c9561c2059c30866d8e80e8db85e3847d68e6fa74cebf4062d6dadca372799c"),
    "irs-f9465": ("https://www.irs.gov/pub/irs-pdf/f9465.pdf", "2026-11-29", "2c1253f4902d2ae20a3041d04b64e206f618cbd9d4500ae0aa3d859fc063191a"),
    "irs-fss4": ("https://www.irs.gov/pub/irs-pdf/fss4.pdf", "2026-11-29", "23d295529950b05979596cf58d559db6c433a4ec852407b1820265c117cb3ca2"),
    "irs-f8822": ("https://www.irs.gov/pub/irs-pdf/f8822.pdf", "2026-11-29", "200ec0db82a1f8ea0c37f5ffdad562926dfe26c1d537ff701755989ce4197be6"),
}

# Forms kept apart in fixtures/forms/flat/held-out/: the detector was never tuned on them, so their
# score says how it does on a form it has not seen.
HELD_OUT = ("irs-fss4",)

# The field kinds of the labels. A combo or list box is drawn as a box, so a suggestion of a text
# field counts for it (the test says so); a push button asks for nothing.
KINDS = ("text", "checkbox", "radio", "choice")


def kind_of(field):
    """The kind of a field dictionary, read up its /Parent chain: a name for the labels, or
    None for a push button, a signature field and anything else detection doesn't suggest."""
    flags, ft, node = 0, None, field
    for _ in range(32):
        if node is None:
            break
        if ft is None and "/FT" in node:
            ft = str(node["/FT"])
        if "/Ff" in node and flags == 0:
            flags = int(node["/Ff"])
        node = node.get("/Parent")
        node = node.get_object() if node is not None else None
    if ft == "/Tx":
        return "text"
    if ft == "/Ch":
        return "choice"
    if ft == "/Btn":
        if flags & (1 << 16):
            return None
        return "radio" if flags & (1 << 15) else "checkbox"
    return None


def full_name(field):
    parts, node = [], field
    for _ in range(32):
        if node is None:
            break
        if "/T" in node:
            parts.append(str(node["/T"]))
        node = node.get("/Parent")
        node = node.get_object() if node is not None else None
    return ".".join(reversed(parts))


def labels_of(path):
    """{"pages": [{"fields": [{"name", "kind", "rect": [x0, y0, x1, y1]}]}]} for the fillable PDF."""
    reader = pypdf.PdfReader(str(path))
    pages = []
    for page in reader.pages:
        box = page.cropbox
        if int(page.get("/Rotate", 0)) % 360 != 0:
            raise ValueError(f"{path.name}: a turned page; its labels would need rotating")
        fields = []
        for ref in page.get("/Annots") or []:
            annot = ref.get_object()
            if annot.get("/Subtype") != "/Widget":
                continue
            kind = kind_of(annot)
            flags = int(annot.get("/F", 0))
            if kind is None or flags & (2 | 32):  # hidden, no view
                continue
            x0, y0, x1, y1 = (float(v) for v in annot["/Rect"])
            x0, x1 = sorted((x0, x1))
            y0, y1 = sorted((y0, y1))
            if x1 - x0 < 1 or y1 - y0 < 1:
                continue
            left, top = float(box.left), float(box.top)
            rect = [x0 - left, top - y1, x1 - left, top - y0]
            fields.append({"name": full_name(annot), "kind": kind, "rect": [round(v, 2) for v in rect]})
        fields.sort(key=lambda f: (f["rect"][1], f["rect"][0]))
        pages.append({"fields": fields})
    return {"pages": pages}


def download(name, url, sha, cache):
    path = cache / f"{name}.pdf"
    if not path.exists():
        request = urllib.request.Request(url, headers={"User-Agent": "laminapdf-fixtures"})
        path.write_bytes(urllib.request.urlopen(request, timeout=60).read())
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != sha:
        raise ValueError(f"{name}: the form at {url} changed (SHA-256 {digest}); see this script's docstring")
    return path


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cache", default=str(ROOT / "target" / "flat-forms"))
    args = parser.parse_args()
    cache = Path(args.cache)
    sources = cache / "fillable"
    sources.mkdir(parents=True, exist_ok=True)
    (sources / "sba-413.pdf").write_bytes((ROOT / "fixtures" / "forms" / "sba-413.pdf").read_bytes())
    for name, (url, _retrieved, sha) in FEDERAL.items():
        (sources / f"{name}.pdf").write_bytes(download(name, url, sha, cache).read_bytes())
    write_own(sources)
    flat = cache / "flat"
    subprocess.run(
        ["cargo", "run", "-q", "-p", "laminapdf-cli", "--example", "flatten-forms", "--", str(sources), str(flat)],
        cwd=ROOT,
        check=True,
    )
    for source in sorted(sources.glob("*.pdf")):
        out = OUT / "held-out" if source.stem in HELD_OUT else OUT
        out.mkdir(parents=True, exist_ok=True)
        (out / source.name).write_bytes((flat / source.name).read_bytes())
        labels = labels_of(source)
        (out / f"{source.stem}.labels.json").write_text(json.dumps(labels, indent=1) + "\n")


if __name__ == "__main__":
    main()
