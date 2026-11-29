"""The fillable forms of the labelled set that Lamina PDF's own script draws (todo E9d), flattened by
flat_forms.py. No dependencies. Four one-page US Letter forms, each in a style flat forms come in:

    application.pdf   boxed fields with their labels to the left or over them, check boxes, a
                      question with three square radio buttons, a comments box, a signature
                      line; and what is not a field: a heading with its rule, a paragraph, a
                      shaded banner with text, a table of text, a footer rule.
    underlined.pdf    a questionnaire of ruled lines with labels to the left, two lines with
                      their captions under them, and what isn't a field: an underlined phrase, a
                      heading rule, a full-width divider.
    grid.pdf          the printed-form look: cells with a small caption in a corner and the field
                      under it, a row of touching cells for a number, open bands between two
                      rules, two check boxes with labels, and a table of text.
    typed.pdf         labels followed by runs of underscores, as a typewriter form has them, a
                      yes/no question with two squares, and a table of contents with dot leaders,
                      which is not a field.

A widget's rectangle is where its field sits on the page; the appearance of a field that the page
draws a box or a line for is empty, so the shape on the page is the page's own, as on a printed form.
Round radio buttons aren't here: the rules see straight lines only.
"""

import forms

W, H = 612, 792
# The width of an underscore at 10 points in Helvetica.
UNDERSCORE = 5.56
HELV = "/F1"
BOLD = "/F2"


class Page:
    """A US Letter page drawn in top-left coordinates, with its widgets."""

    def __init__(self):
        self.ops = []
        self.widgets = []  # (field object body without /Kids, rect, appearance bytes, kind)

    # Drawing.
    def text(self, x, y, size, string, font=HELV, grey=0):
        """`string` with its baseline at y (top-left coordinates)."""
        safe = string.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
        self.ops.append(f"BT {grey} g {font} {size} Tf {x} {H - y} Td ({safe}) Tj ET")

    def line(self, x0, y0, x1, y1, width=0.75):
        self.ops.append(f"{width} w {x0} {H - y0} m {x1} {H - y1} l S")

    def box(self, x, y, w, h, width=0.75):
        self.ops.append(f"{width} w {x} {H - y - h} {w} {h} re S")

    def fill(self, x, y, w, h, grey):
        self.ops.append(f"{grey} g {x} {H - y - h} {w} {h} re f 0 g")

    # Fields. `ap` is the widget's own drawing in widget coordinates (y up).
    def text_field(self, name, x, y, w, h, ap=b"", multiline=False, comb=0):
        flags = (4096 if multiline else 0) | (16777216 if comb else 0)
        extra = f"/MaxLen {comb} " if comb else ""
        self.widgets.append((f"/FT /Tx /T ({name}) /Ff {flags} {extra}", (x, y, w, h), ap, "text"))

    def check_box(self, name, x, y, size=10):
        ap = f"0.75 w 0.4 0.4 {size - 0.8} {size - 0.8} re S".encode()
        self.widgets.append((f"/FT /Btn /T ({name}) /V /Off ", (x, y, size, size), ap, "check"))

    def radio_group(self, name, squares):
        """`squares`: [(x, y)] of 10-point squares; the option names are 0, 1, ..."""
        ap = b"0.75 w 0.4 0.4 9.2 9.2 re S"
        self.widgets.append((name, [(x, y, 10, 10) for x, y in squares], ap, "radio"))


def widget_object(parent, rect, ap_ref, kind, state_name="Off"):
    x, y, w, h = rect
    box = f"/Rect [{x} {H - y - h} {x + w} {H - y}]"
    ap = f"/AP << /N << /{state_name} {ap_ref} 0 R /Off {ap_ref} 0 R >> >> /AS /Off" if kind != "text" else f"/AP << /N {ap_ref} 0 R >>"
    return f"/Type /Annot /Subtype /Widget {box} /P 3 0 R /F 4 {ap} {parent}"


def write(name, page, out):
    """The PDF for `page`: catalog 1, pages 2, page 3, content 4, Helvetica 5, Helvetica-Bold 6,
    then each field's objects from 10."""
    objects = {}
    streams = {4: ("", "\n".join(page.ops).encode("latin-1"))}
    annots, top_fields = [], []
    num = 10
    for body, rect, ap, kind in page.widgets:
        if kind == "radio":
            parent, kids = num, []
            num += 1
            for i, r in enumerate(rect):
                streams[num] = (f"/Type /XObject /Subtype /Form /BBox [0 0 {r[2]} {r[3]}]", ap)
                objects[num + 1] = f"<< {widget_object(f'/Parent {parent} 0 R', r, num, 'radio', str(i))} >>"
                kids.append(num + 1)
                annots.append(num + 1)
                num += 2
            refs = " ".join(f"{k} 0 R" for k in kids)
            objects[parent] = f"<< /FT /Btn /T ({body}) /Ff 49152 /Kids [{refs}] >>"
            top_fields.append(parent)
        else:
            x, y, w, h = rect
            streams[num] = (f"/Type /XObject /Subtype /Form /BBox [0 0 {w} {h}]", ap)
            objects[num + 1] = f"<< {body} {widget_object('', rect, num, kind, 'Yes')} /DA (/Helv 10 Tf 0 g) >>"
            annots.append(num + 1)
            top_fields.append(num + 1)
            num += 2
    objects[1] = "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [" + " ".join(f"{n} 0 R" for n in top_fields) + "] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >> >>"
    objects[2] = "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"
    objects[3] = (
        f"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {W} {H}] /Contents 4 0 R "
        f"/Resources << /Font << /F1 5 0 R /F2 6 0 R >> >> /Annots [{' '.join(f'{n} 0 R' for n in annots)}] >>"
    )
    objects[5] = forms.HELVETICA
    objects[6] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
    forms.OUT = out
    forms.write(name, objects, streams)


def boxed(p, name, label, x, y, w, h=18, label_x=None):
    """A bordered field with its label before it, on the box's line."""
    ap = f"0.75 w 0.4 0.4 {w - 0.8} {h - 0.8} re S".encode()
    p.text(label_x if label_x is not None else 72, y + h - 5, 10, label)
    p.text_field(name, x, y, w, h, ap)


def application(out):
    p = Page()
    p.text(72, 70, 20, "Membership Application", BOLD)
    p.line(72, 78, 540, 78, 1.5)
    for i, row in enumerate(
        ["Please complete every section in capital letters. Applications are reviewed on the first",
         "Monday of each month, and the committee will write to you within two weeks of that date."]
    ):
        p.text(72, 98 + 13 * i, 10, row)
    p.text(72, 140, 12, "Personal details", BOLD)
    boxed(p, "name", "Full name", 170, 152, 370)
    boxed(p, "street", "Street address", 170, 178, 370)
    p.text(72, 216, 10, "City")
    p.text(260, 216, 10, "State")
    p.text(380, 216, 10, "Postcode")
    p.text_field("city", 72, 222, 170, 18, b"0.75 w 0.4 0.4 169.2 17.2 re S")
    p.text_field("state", 260, 222, 100, 18, b"0.75 w 0.4 0.4 99.2 17.2 re S")
    p.text_field("postcode", 380, 222, 160, 18, b"0.75 w 0.4 0.4 159.2 17.2 re S")
    boxed(p, "phone", "Telephone", 170, 252, 180)
    boxed(p, "email", "Email address", 170, 278, 370)
    boxed(p, "dob", "Date of birth (MM/DD/YYYY)", 250, 304, 110)
    p.line(72, 340, 540, 340, 0.5)
    p.text(72, 360, 12, "Membership", BOLD)
    p.text(72, 380, 10, "Which membership do you want?")
    for i, (x, label) in enumerate([(72, "Individual"), (170, "Family"), (250, "Student")]):
        p.text(x + 16, 400, 10, label)
    p.radio_group("membership", [(72, 391), (170, 391), (250, 391)])
    p.text(72, 424, 10, "Mailings:")
    for i, (x, label) in enumerate([(130, "Newsletter"), (230, "Events"), (310, "Volunteering")]):
        p.text(x + 16, 424, 10, label)
        p.check_box(f"mail{i}", x, 415)
    p.text(72, 452, 10, "Comments")
    p.text_field("comments", 72, 458, 468, 80, b"0.75 w 0.4 0.4 467.2 79.2 re S", multiline=True)
    p.fill(72, 552, 468, 18, 0.85)
    p.text(80, 565, 10, "FOR OFFICE USE ONLY", BOLD)
    for r, cells in enumerate([["Item", "Fee", "Paid"], ["Joining", "40", "40"], ["Annual", "25", "0"]]):
        for c, cell in enumerate(cells):
            p.box(72 + 156 * c, 578 + 16 * r, 156, 16, 0.5)
            p.text(78 + 156 * c, 590 + 16 * r, 9, cell)
    p.text(72, 662, 10, "Signature")
    p.line(150, 664, 380, 664)
    p.text_field("signature", 150, 648, 230, 16, b"")
    p.text(400, 662, 10, "Date")
    p.line(430, 664, 540, 664)
    p.text_field("signed_on", 430, 648, 110, 16, b"")
    p.line(72, 735, 540, 735, 0.5)
    p.text(290, 750, 8, "Page 1 of 1")
    write("application.pdf", p, out)


def underlined(out):
    p = Page()
    p.text(72, 72, 18, "Visitor Questionnaire", BOLD)
    p.line(72, 80, 300, 80, 1)
    p.text(72, 104, 10, "Answer in ink. The underlined words below are the only ones we cannot change.")
    p.line(235, 106, 350, 106, 0.5)
    rows = [("name", "Name"), ("employer", "Employer"), ("job", "Job title"), ("badge", "Badge number"),
            ("host", "Person visiting"), ("reason", "Purpose of visit")]
    for i, (name, label) in enumerate(rows):
        y = 150 + 32 * i
        p.text(72, y, 10, label + ":")
        p.line(180, y + 2, 540, y + 2)
        p.text_field(name, 180, y - 14, 360, 16, b"")
    y = 150 + 32 * len(rows)
    p.text(72, y, 10, "City:")
    p.line(110, y + 2, 300, y + 2)
    p.text_field("city", 110, y - 14, 190, 16, b"")
    p.text(320, y, 10, "State:")
    p.line(360, y + 2, 540, y + 2)
    p.text_field("state", 360, y - 14, 180, 16, b"")
    p.line(72, 410, 540, 410, 0.5)
    p.line(72, 520, 330, 520)
    p.text(72, 532, 8, "Signature of visitor")
    p.text_field("signature", 72, 504, 258, 16, b"")
    p.line(370, 520, 540, 520)
    p.text(370, 532, 8, "Date")
    p.text_field("date", 370, 504, 170, 16, b"")
    p.line(72, 640, 330, 640)
    p.text(72, 652, 8, "Printed name of host")
    p.text_field("host_name", 72, 624, 258, 16, b"")
    p.text(72, 700, 10, "Visitors must wear their badge at all times and be escorted by their host.")
    write("underlined.pdf", p, out)


def grid(out):
    p = Page()
    p.text(72, 66, 16, "Registration of Vehicle", BOLD)
    cells = [("Owner name", 72, 90, 240), ("Telephone", 312, 90, 228),
             ("Street address", 72, 126, 468), ("City", 72, 162, 240), ("State", 312, 162, 100), ("ZIP code", 412, 162, 128)]
    for i, (caption, x, y, w) in enumerate(cells):
        p.box(x, y, w, 36, 0.75)
        p.text(x + 3, y + 8, 7, caption)
        p.text_field(f"cell{i}", x + 2, y + 11, w - 4, 23, b"")
    p.text(72, 226, 7, "Social security number")
    for i in range(9):
        p.box(72 + 14 * i, 232, 14, 18, 0.75)
    p.text_field("ssn", 72, 232, 126, 18, b"", comb=9)
    p.line(72, 270, 540, 270, 0.75)
    p.text(74, 280, 7, "Previous owner and address")
    p.line(72, 322, 540, 322, 0.75)
    p.text_field("previous", 72, 284, 468, 36, b"")
    p.line(72, 330, 306, 330, 0.75)
    p.line(72, 372, 306, 372, 0.75)
    p.text(74, 340, 7, "Make")
    p.text_field("make", 72, 344, 234, 26, b"")
    p.line(306, 330, 540, 330, 0.75)
    p.line(306, 372, 540, 372, 0.75)
    p.line(306, 330, 306, 372, 0.75)
    p.text(308, 340, 7, "Model")
    p.text_field("model", 306, 344, 234, 26, b"")
    p.text(72, 404, 10, "Is the vehicle insured?")
    for x, label in [(190, "Yes"), (240, "No")]:
        p.text(x + 15, 404, 10, label)
    p.check_box("insured_yes", 190, 395)
    p.check_box("insured_no", 240, 395)
    for r, row in enumerate([["Year", "Colour", "Doors"], ["2019", "Red", "4"], ["2021", "Blue", "2"]]):
        for c, cell in enumerate(row):
            p.box(72 + 156 * c, 440 + 18 * r, 156, 18, 0.5)
            p.text(78 + 156 * c, 453 + 18 * r, 9, cell)
    write("grid.pdf", p, out)


def typed(out):
    p = Page()
    p.text(72, 72, 14, "REQUEST FOR RECORDS", BOLD)
    p.text(72, 96, 10, "Send the completed request to the registrar. Typed or printed entries only.")
    lines = [("name", "Name:", 72, 150, 52), ("address", "Address:", 72, 180, 52), ("phone", "Phone:", 72, 210, 20)]
    for name, label, x, y, n in lines:
        p.text(x, y, 10, label)
        p.text(x + 60, y, 10, "_" * n)
        p.text_field(name, x + 60, y - 12, UNDERSCORE * n, 13, b"")
    p.text(72, 240, 10, "Signature:")
    p.text(132, 240, 10, "_" * 40)
    p.text_field("signature", 132, 228, UNDERSCORE * 40, 13, b"")
    p.text(72, 270, 10, "Date:")
    p.text(132, 270, 10, "_" * 24)
    p.text_field("date", 132, 258, UNDERSCORE * 24, 13, b"")
    p.text(72, 310, 10, "Do you need a certified copy?")
    for x, label in [(250, "Yes"), (300, "No")]:
        p.text(x + 15, 310, 10, label)
    p.check_box("certified_yes", 250, 301)
    p.check_box("certified_no", 300, 301)
    p.text(72, 360, 12, "Contents", BOLD)
    for i, (title, page) in enumerate([("Introduction", 1), ("Procedures", 4), ("Fees", 9), ("Appeals", 12)]):
        y = 382 + 16 * i
        p.text(72, y, 10, title + " " + "." * 60 + f" {page}")
    write("typed.pdf", p, out)


def write_own(out):
    application(out)
    underlined(out)
    grid(out)
    typed(out)
