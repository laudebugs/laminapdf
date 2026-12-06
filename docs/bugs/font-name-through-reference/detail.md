# A font whose name is written as a reference read as a font with no name

[Resolution](resolution.md).

## What we saw

The edit corpus ([E7j](../../todos/ongoing/E7j-edit-corpus.md)) shortened the word "Potato" on page 1 of qpdf's `gen1.pdf` and found pixels changed well outside the edited object's box, in PDFium and in hayro. The object's box was `[72, 52.8, 72, 76.8]`: no width. Asking the extraction layer for the page's glyphs gave every one of the six an advance of `(0, 0)`, so the whole line was measured, and for reading order placed, at one point.

## Cause

The font is Helvetica without `/Widths`, which a reader draws with the standard 14 metrics. `gen1.pdf` writes its dictionary as

```text
8 1 obj << /BaseFont 9 0 R /Encoding /WinAnsiEncoding /Subtype /Type1 … >> endobj
9 0 obj /Times-Roman endobj
```

so `/BaseFont` is a reference to a name object, which ISO 32000-2 §7.3.10 allows for any value. The font loader read it with `name_of(dict.get("BaseFont"))`, which looks only at a name written in place, so a reference read as no name. Without a name no standard 14 font was found, no AFM widths were used, and every glyph took the missing width, 0.

The same read was made in several places, for `/BaseFont` and `/Subtype`: the simple, composite and Type 3 font loaders, the font extents, and the form XObject boxes, and, in the text editing encoder, `FontEncoder`'s test for a subset or a Type 0 font and for a Type 3 font. An indirect `/Subtype /Type3` there let a Type 3 font past its refusal, and an indirect subset name made a subset count as a whole font.

## How to reproduce

`laminapdf-text`'s `a_standard_14_font_named_through_a_reference_should_get_its_afm_widths` builds the page with `/BaseFont` direct and as a reference and compares their glyph advances: the reference gave six zeros. `a_subset_named_through_a_reference_should_offer_only_the_codes_the_page_uses` does the same for the encoder.
