#!/usr/bin/env python3
"""Writes fixtures/sanitise/*.pdf (no dependencies): files that hide something in each category
the sanitiser removes (todo E11d, E11 plan §8), each beside an .expected.json that lists the
object numbers `laminapdf reveal` finds in each category.

Each file has one US Letter page whose content draws LAMINA-SENTINEL-7f3a, the text a
sanitised file keeps. What the sanitiser removes carries a marker of its own, so a scan of the
output can tell what leaked: SENTINEL-META-7f3a (Info, XMP, metadata streams, /PieceInfo),
SENTINEL-NOTE-7f3a (comments), SENTINEL-HIDDEN-7f3a (hidden content), SENTINEL-FILE-7f3a (embedded files), SENTINEL-SCRIPT-7f3a
(scripts and actions), SENTINEL-LINK-7f3a (a link out of the file), SENTINEL-XFA-7f3a (XFA
packets), SENTINEL-OLD-7f3a (earlier revisions) and SENTINEL-ORPHAN-7f3a (an object nothing
references).

    hidden-everything.pdf  every category: Info and XMP, a page /PieceInfo, a thumbnail and a page
                metadata stream; a comment with its popup and a reply, a highlight, a link out
                of the file, an internal link (kept), a file attachment annotation; an embedded
                file, also in the catalog's /AF, and a portfolio /Collection; a document script,
                an /OpenAction script, a catalog /AA script, a page /AA Launch, a text field with
                AFNumber format and keystroke scripts, a SubmitForm button, and a static XFA
                part (template with a <script>, datasets, config) with /NeedsRendering; an
                orphaned object; hidden content (see only-hidden.pdf); and three revisions, the
                first two holding SENTINEL-OLD-7f3a
    only-hidden.pdf  hidden content alone, on two pages: a layer the default configuration turns
                off with text and an image in it, text wholly off the page, white text on
                nothing, text under 1 point, text a black box covers, a Form XObject drawn on
                both pages with a run in the off layer, and invisible text (an OCR layer,
                LAMINA-OCR-7f3a, which a sanitise keeps)
    only-metadata.pdf, only-annotations.pdf, only-attachments.pdf, only-scripts.pdf
                one category each, as hidden-everything.pdf holds it, in one revision
    xfa-static.pdf   a text field and an XFA part whose template holds a <script>
    xfa-dynamic.pdf  an XFA-only form: no AcroForm fields, a template with a <script> and
                FormCalc, /NeedsRendering true
    sanitise-clean.pdf  nothing hidden: the "Nothing hidden to remove" state

    python3 tools/fixtures/sanitise.py
"""

import json
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "fixtures" / "sanitise"

KEEP = "LAMINA-SENTINEL-7f3a"
META = "SENTINEL-META-7f3a"
NOTE = "SENTINEL-NOTE-7f3a"
FILE = "SENTINEL-FILE-7f3a"
SCRIPT = "SENTINEL-SCRIPT-7f3a"
LINK = "SENTINEL-LINK-7f3a"
XFA = "SENTINEL-XFA-7f3a"
OLD = "SENTINEL-OLD-7f3a"
ORPHAN = "SENTINEL-ORPHAN-7f3a"
HIDDEN = "SENTINEL-HIDDEN-7f3a"
OCR = "LAMINA-OCR-7f3a"

HELVETICA = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"


def body(num, value):
    if isinstance(value, tuple):
        extra, data = value
        return f"{num} 0 obj\n<< {extra} /Length {len(data)} >>\nstream\n".encode() + data + b"\nendstream\nendobj\n"
    return f"{num} 0 obj\n{value}\nendobj\n".encode("latin-1")


def section(out, objects, size, trailer):
    """Appends `objects` ({num: body or (dict, bytes)}) and an xref section for them."""
    offsets = {}
    for num in sorted(objects):
        offsets[num] = len(out)
        out += body(num, objects[num])
    xref = len(out)
    out += b"xref\n"
    if not trailer.get("Prev"):
        out += f"0 {size}\n0000000000 65535 f\r\n".encode()
        for num in range(1, size):
            out += (f"{offsets[num]:010} 00000 n\r\n" if num in offsets else "0000000000 65535 f\r\n").encode()
    else:
        for num in sorted(offsets):
            out += f"{num} 1\n{offsets[num]:010} 00000 n\r\n".encode()
    entries = " ".join(f"/{k} {v}" for k, v in trailer.items() if v)
    out += f"trailer\n<< /Size {size} {entries} >>\nstartxref\n{xref}\n%%EOF\n".encode()
    return xref


def content(text):
    return ("", f"BT /F1 12 Tf 72 700 Td ({text}) Tj ET".encode())


def xmp(title):
    return (
        "/Type /Metadata /Subtype /XML",
        (
            '<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/">'
            '<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about=""'
            ' xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">'
            f"{title}</rdf:li></rdf:Alt></dc:title></rdf:Description></rdf:RDF></x:xmpmeta>"
            '<?xpacket end="w"?>'
        ).encode(),
    )


def js(code):
    return f"<< /S /JavaScript /JS ({code}) >>"


TEMPLATE = (
    '<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form">'
    '<field name="amount"><event activity="click"><script contentType="application/x-javascript">'
    f'app.alert("{XFA}");</script></event><event activity="exit"><script>$.rawValue = "{XFA}"</script>'
    "</event></field></subform></template>"
).encode()
DATASETS = f'<xfa:datasets xmlns:xfa="http://www.xfa.org/schema/xfa-data/1.0/"><amount>{XFA}</amount></xfa:datasets>'.encode()
CONFIG = b'<config xmlns="http://www.xfa.org/schema/xci/3.1/"><present><pdf><renderPolicy>client</renderPolicy></pdf></present></config>'


def build(name, parts, revisions=1, fields=True):
    """parts: the categories to hide: metadata, annotations, attachments, active-content,
    orphan."""
    o = {}
    expected = {"metadata": [], "attachments": [], "active-content": [], "annotations": [], "hidden-content": []}
    catalog = ["/Type /Catalog", "/Pages 2 0 R"]
    page = ["/Type /Page", "/Parent 2 0 R", "/MediaBox [0 0 612 792]", "/Contents 4 0 R",
            "/Resources << /Font << /F1 5 0 R >> >>"]
    annots = []
    acro_fields = []
    names = []
    o[4] = content(KEEP)
    o[5] = HELVETICA
    if "metadata" in parts:
        o[50] = xmp(META)
        o[51] = xmp(f"{META} page")
        o[6] = ("/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray", b"\x80")
        o[60] = f"<< /Title ({OLD if revisions > 1 else META}) /Author ({META}) /Custom ({META}) >>"
        catalog.append("/Metadata 50 0 R")
        page += ["/Metadata 51 0 R", "/Thumb 6 0 R", f"/PieceInfo << /Lamina << /Private ({META}) /LastModified (D:20260101) >> >>"]
        expected["metadata"] += [3, 50, 51]
    if "annotations" in parts:
        o[10] = f"<< /Type /Annot /Subtype /Text /Rect [72 600 92 620] /T (Reviewer) /Contents ({NOTE}) /Popup 11 0 R /P 3 0 R >>"
        o[11] = "<< /Type /Annot /Subtype /Popup /Rect [100 560 300 640] /Parent 10 0 R /P 3 0 R >>"
        o[12] = f"<< /Type /Annot /Subtype /Text /Rect [72 600 92 620] /T (Author) /Contents ({NOTE} reply) /IRT 10 0 R /P 3 0 R >>"
        o[13] = f"<< /Type /Annot /Subtype /Highlight /Rect [70 695 240 715] /QuadPoints [70 715 240 715 70 695 240 695] /Contents ({NOTE} mark) /P 3 0 R >>"
        o[16] = "<< /Type /Annot /Subtype /Link /Rect [72 500 172 520] /Border [0 0 0] /Dest [3 0 R /Fit] >>"
        annots += [10, 11, 12, 13, 16]
        expected["annotations"] += [10, 12, 13]
    if "attachments" in parts:
        o[21] = "<< /Type /Filespec /F (notes.txt) /UF (notes.txt) /EF << /F 23 0 R >> /AFRelationship /Data >>"
        o[22] = "<< /Type /Filespec /F (pinned.txt) /UF (pinned.txt) /EF << /F 24 0 R >> >>"
        o[23] = ("/Type /EmbeddedFile /Subtype /text#2Fplain", f"{FILE} one".encode())
        o[24] = ("/Type /EmbeddedFile /Subtype /text#2Fplain", f"{FILE} two".encode())
        o[15] = "<< /Type /Annot /Subtype /FileAttachment /Rect [500 700 520 720] /FS 22 0 R /Name /PushPin /P 3 0 R >>"
        names.append("/EmbeddedFiles << /Names [(notes.txt) 21 0 R] >>")
        catalog += ["/AF [21 0 R]", "/Collection << /Type /Collection /View /D >>"]
        annots.append(15)
        expected["attachments"] += [21, 22]
        expected["annotations"].append(15)
    if "active-content" in parts:
        o[30] = js(f'app.alert("{SCRIPT} open");')
        o[31] = js(f'app.alert("{SCRIPT} will close");')
        o[32] = "<< /S /Launch /F (calc.exe) >>"
        o[33] = "<< /S /JavaScript /JS 34 0 R >>"
        o[34] = ("", f'console.println("{SCRIPT} named");'.encode())
        o[35] = js("AFNumber_Keystroke(2, 0, 0, 0, \\(\\), true);")
        o[36] = js("AFNumber_Format(2, 0, 0, 0, \\(\\), true);")
        o[14] = f"<< /Type /Annot /Subtype /Link /Rect [72 450 272 470] /Border [0 0 0] /A << /S /URI /URI (https://example.com/{LINK}) >> >>"
        o[41] = ("<< /Type /Annot /Subtype /Widget /FT /Tx /T (amount) /V (12.50) /Rect [72 300 222 320] /P 3 0 R"
                 " /DA (/Helv 0 Tf 0 g) /AA << /K 35 0 R /F 36 0 R >> >>")
        o[42] = ("<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (send) /Rect [72 250 172 270] /P 3 0 R"
                 f" /A << /S /SubmitForm /F << /FS /URL /F (https://example.com/{SCRIPT}) >> /Flags 4 >> >>")
        o[43] = ("", TEMPLATE)
        o[44] = ("", DATASETS)
        o[45] = ("", CONFIG)
        names.append("/JavaScript << /Names [(init) 33 0 R] >>")
        catalog += ["/OpenAction 30 0 R", "/AA << /WC 31 0 R >>", "/NeedsRendering true"]
        page.append("/AA << /O 32 0 R >>")
        annots += [14, 41, 42]
        acro_fields += [41, 42]
        o[40] = (f"<< /Fields [{' '.join(f'{n} 0 R' for n in acro_fields)}] /DA (/Helv 0 Tf 0 g)"
                 " /DR << /Font << /Helv 5 0 R >> >> /XFA [(template) 43 0 R (datasets) 44 0 R (config) 45 0 R] >>")
        catalog.append("/AcroForm 40 0 R")
        expected["active-content"] += [30, 31, 32, 33, 35, 36]
    if "hidden" in parts:
        # A layer the default configuration turns off, with text and an image in it; text off
        # the page, white on nothing, under 1 point and under a black box; a form drawn on two
        # pages with a run in the layer; and invisible OCR text, which stays.
        o[70] = "<< /Type /OCG /Name (Draft) >>"
        o[71] = (f"/Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray"
                 f" /Note ({HIDDEN} image)", b"\x40")
        o[72] = ("/Type /XObject /Subtype /Form /BBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >>"
                 " /Properties << /oc1 70 0 R >> >>",
                 f"BT /F1 12 Tf 72 300 Td (shared form text) Tj ET"
                 f" /OC /oc1 BDC BT /F1 12 Tf 72 280 Td ({HIDDEN} form layer) Tj ET EMC".encode())
        catalog.append("/OCProperties << /OCGs [70 0 R] /D << /OFF [70 0 R] /Order [70 0 R] >> >>")
        page[4] = ("/Resources << /Font << /F1 5 0 R >> /Properties << /oc1 70 0 R >>"
                   " /XObject << /Im1 71 0 R /Fm1 72 0 R >> >>")
        o[4] = ("", (
            f"BT /F1 12 Tf 72 700 Td ({KEEP}) Tj ET"
            f" /OC /oc1 BDC BT /F1 12 Tf 72 650 Td ({HIDDEN} layer) Tj ET q 20 0 0 20 400 640 cm /Im1 Do Q EMC"
            f" BT /F1 12 Tf -400 620 Td ({HIDDEN} off page) Tj ET"
            f" q BT 1 1 1 rg /F1 12 Tf 72 600 Td ({HIDDEN} white) Tj ET Q"
            f" BT /F1 0.5 Tf 72 580 Td ({HIDDEN} tiny) Tj ET"
            f" BT /F1 12 Tf 72 560 Td ({HIDDEN} covered) Tj ET 70 556 200 18 re f"
            f" q BT 3 Tr /F1 12 Tf 72 540 Td ({OCR}) Tj ET Q"
            " /Fm1 Do"
        ).encode())
        o[80] = ("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 81 0 R"
                 " /Resources << /Font << /F1 5 0 R >> /XObject << /Fm1 72 0 R >> >> >>")
        o[81] = ("", f"BT /F1 12 Tf 72 700 Td ({KEEP} two) Tj ET /Fm1 Do".encode())
        expected["hidden-content"] = [70]
    if "orphan" in parts:
        o[61] = f"<< /Note ({ORPHAN}) >>"
    if names:
        o[20] = f"<< {' '.join(names)} >>"
        catalog.append("/Names 20 0 R")
    if annots:
        page.append(f"/Annots [{' '.join(f'{n} 0 R' for n in annots)}]")
    o[1] = f"<< {' '.join(catalog)} >>"
    kids = "3 0 R 80 0 R" if 80 in o else "3 0 R"
    o[2] = f"<< /Type /Pages /Kids [{kids}] /Count {2 if 80 in o else 1} >>"
    o[3] = f"<< {' '.join(page)} >>"
    size = max(o) + 1
    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    info = "60 0 R" if 60 in o else None
    if revisions > 1:
        latest = o[4]
        o[4] = content(f"{KEEP} {OLD}")
    prev = section(out, o, size, {"Root": "1 0 R", "Info": info})
    for rev in range(1, revisions):
        update = {4: latest} if rev == revisions - 1 else {60: f"<< /Title ({OLD} two) /Author ({META}) >>"}
        if rev == revisions - 1 and 60 in o:
            update[60] = f"<< /Title ({META}) /Author ({META}) /Custom ({META}) >>"
        prev = section(out, update, size, {"Root": "1 0 R", "Info": info, "Prev": prev})
    (OUT / name).write_bytes(bytes(out))
    (OUT / name.replace(".pdf", ".expected.json")).write_text(
        json.dumps({k: sorted(v) for k, v in expected.items()}, indent=2) + "\n"
    )


def xfa(name, dynamic):
    o = {4: content(KEEP), 5: HELVETICA}
    o[43] = ("", TEMPLATE + b'<script contentType="application/x-formcalc">xfa.host.messageBox("' + XFA.encode() + b'")</script>')
    o[44] = ("", DATASETS)
    o[45] = ("", CONFIG.replace(b"client", b"server") if dynamic else CONFIG)
    page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >>"
    if dynamic:
        o[40] = "<< /Fields [] /XFA [(template) 43 0 R (datasets) 44 0 R (config) 45 0 R] >>"
        o[1] = "<< /Type /Catalog /Pages 2 0 R /AcroForm 40 0 R /NeedsRendering true >>"
        o[3] = page + " >>"
    else:
        o[41] = "<< /Type /Annot /Subtype /Widget /FT /Tx /T (amount) /V (12.50) /Rect [72 300 222 320] /P 3 0 R /DA (/Helv 0 Tf 0 g) >>"
        o[40] = ("<< /Fields [41 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >>"
                 " /XFA [(template) 43 0 R (datasets) 44 0 R (config) 45 0 R] >>")
        o[1] = "<< /Type /Catalog /Pages 2 0 R /AcroForm 40 0 R >>"
        o[3] = page + " /Annots [41 0 R] >>"
    o[2] = "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"
    out = bytearray(b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n")
    section(out, o, max(o) + 1, {"Root": "1 0 R"})
    (OUT / name).write_bytes(bytes(out))
    (OUT / name.replace(".pdf", ".expected.json")).write_text(
        json.dumps({"metadata": [], "attachments": [], "active-content": [], "annotations": [], "hidden-content": []}, indent=2) + "\n"
    )


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    every = {"metadata", "annotations", "attachments", "active-content", "orphan", "hidden"}
    build("hidden-everything.pdf", every, revisions=3)
    build("only-metadata.pdf", {"metadata"})
    build("only-annotations.pdf", {"annotations"})
    build("only-attachments.pdf", {"attachments"})
    build("only-scripts.pdf", {"active-content"})
    build("only-hidden.pdf", {"hidden"})
    build("sanitise-clean.pdf", set())
    xfa("xfa-static.pdf", dynamic=False)
    xfa("xfa-dynamic.pdf", dynamic=True)


if __name__ == "__main__":
    main()
