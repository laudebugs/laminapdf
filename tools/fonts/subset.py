#!/usr/bin/env python3
"""Writes @laminapdf/fonts (todo U6b): subset WOFF2 files, fonts.css and the lock's outputs, and
the TrueType face PDFs embed (todo E3l).

The sources are four npm tarballs and files of the Google Fonts repository at a pinned
commit, listed with the SHA-256 of each file this script reads in packages/fonts/fonts.lock.json
("sources"). The script never touches the network: fetch the tarballs and the files (each source's
"urls" says where) first, then point it at their folder.

    python3 -m venv .venv && .venv/bin/pip install -r tools/fonts/requirements.txt
    (cd <dir> && npm pack source-sans@3.52.0 @fontsource-variable/newsreader@5.3.0 @fontsource/caveat@5.3.0 \
        @fontsource/noto-sans-arabic@5.3.0)
    # then the files of the lock's "urls", saved under the names it lists, in the same folder
    .venv/bin/python tools/fonts/subset.py <dir>            # rewrite files/, fonts.css, the lock's outputs
    .venv/bin/python tools/fonts/subset.py <dir> --check    # fail unless they are already up to date

Each output limits the source's variable axes to the weights the design language uses, keeps
Latin or Latin Extended (the same ranges as Google Fonts' "latin" and "latin-ext" subsets, so the
browser fetches Latin Extended only for text that needs it), keeps the OpenType features text
needs (FEATURES), drops hinting, and is compressed as WOFF2. Newsreader's optical-size axis is
pinned at its default, 18: with the axis its Latin file is 90 KB, without it 37 KB. Output is
deterministic: no timestamp is recalculated and Brotli is pinned.

Two faces are also written for PDFs (PDF_FACES), as static TrueType files: Lamina Sans Regular,
covering Latin and Latin Extended together, which the web reader embeds in the pages it builds,
such as a contents page; and Noto Sans Arabic Regular, the fallback font of the text boxes it
draws, for Arabic. PDF readers can't read WOFF2 and a PDF subsets the font again to the
glyphs it uses, so it is uncompressed and outside fonts.css; the lock lists it under "pdf".

Three more are written whole, with every character the font maps, for the font picker (the
owner's decision in issue #532): Newsreader Regular, JetBrains Mono Regular and Noto Sans
Symbols 2, all from Google Fonts' own builds (the npm packages only hold subsets by script, and
Fontsource's Noto Sans Symbols 2 comes in six). The variable fonts are limited to the Regular
instance, and hinting is dropped. None of the three reserves a font name, so they keep theirs.

Two small subsets, of Noto Sans Math and Noto Sans Regular, hold the few symbols the picker offers
that none of those fonts has (issue #839). Neither reserves a name.

Source Sans 3's copyright notice reserves the font name "Source" (SIL OFL 1.1 §3), and a subset
is a Modified Version, so its subsets are renamed "Lamina Sans"; the copyright notice and the
licence stay as they are. Newsreader and Caveat reserve no name.
"""

import argparse
import hashlib
import io
import json
import sys
import tarfile
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "packages" / "fonts"
AFM = ROOT / "tools" / "std14-gen" / "data" / "afm"
LOCK = PACKAGE / "fonts.lock.json"
CSS = PACKAGE / "fonts.css"

# Google Fonts' latin and latin-ext ranges, plus the UI's shortcut and arrow symbols in latin
# (the shortcut chips of design language §7); a symbol a font lacks is simply not kept.
LATIN = (
    "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,"
    "U+2000-206F,U+20AC,U+2122,U+2190-2193,U+21E7,U+2212,U+2215,U+2318,U+2325,U+232B,U+2713,"
    "U+FEFF,U+FFFD"
)
LATIN_EXT = (
    "U+0100-02BA,U+02BD-02C5,U+02C7-02CC,U+02CE-02D7,U+02DD-02FF,U+0304,U+0308,U+0329,"
    "U+1D00-1DBF,U+1E00-1E9F,U+1EF2-1EFF,U+2020,U+20A0-20AB,U+20AD-20C0,U+2113,U+2C60-2C7F,"
    "U+A720-A7FF"
)
# Google Fonts' arabic range: the Arabic blocks and presentation forms, with the joiners and
# marks Arabic text needs.
ARABIC = (
    "U+0600-06FF,U+0750-077F,U+0870-088E,U+0890-0891,U+0897-08E1,U+08E3-08FF,U+200C-200E,"
    "U+2010-2011,U+204F,U+2E41,U+FB50-FDFF,U+FE70-FE74,U+FE76-FEFC"
)
# The symbol picker's characters that no other PDF font has (issue #839), with the space every font
# in a fallback chain is expected to have. Noto Sans lacks the arrows and ∆; Noto Sans Math lacks
# the shekel and the thirds.
MATH_SYMBOLS = "U+0020,U+21A9-21AA,U+21D0,U+21D2,U+21D4,U+2206"
LATIN_SYMBOLS = "U+0020,U+20AA,U+2153-2154"
RANGES = {"latin": LATIN, "latin-ext": LATIN_EXT, "arabic": ARABIC,
          "math-symbols": MATH_SYMBOLS, "latin-symbols": LATIN_SYMBOLS}
# Not a range: every character the source font maps.
EVERYTHING = "all"

# Kerning, marks, ligatures, contextual alternates, case forms and figure styles. Fractions and
# the like are left out: they cost Lamina Sans' preloaded file 1.2 KB, over its 30 KB budget.
FEATURES = ["rvrn", "ccmp", "locl", "mark", "mkmk", "kern", "liga", "calt", "rlig", "case",
            "tnum", "lnum", "pnum"]
# Arabic's joining forms and cursive attachment, which no Arabic text can be shaped without.
ARABIC_FEATURES = FEATURES + ["isol", "init", "medi", "fina", "curs"]

RENAMED = "Lamina Sans"
RENAME_NOTE = (
    "Lamina Sans is Source Sans 3 by Adobe, subset for Lamina PDF and renamed because the font's "
    "licence reserves the name 'Source'."
)

# (family, style, weight range for CSS, source id, member, axis limits, ranges, rename)
FACES = [
    ("Lamina Sans", "normal", "400 700", "source-sans-3", "package/VF/SourceSans3VF-Upright.ttf",
     {"wght": (400, 400, 700)}, ("latin", "latin-ext"), True),
    ("Lamina Sans", "italic", "400 700", "source-sans-3", "package/VF/SourceSans3VF-Italic.ttf",
     {"wght": (400, 400, 700)}, ("latin", "latin-ext"), True),
    ("Newsreader", "normal", "400 600", "newsreader",
     "package/files/newsreader-{range}-opsz-normal.woff2", {"wght": (400, 400, 600), "opsz": 18},
     ("latin", "latin-ext"), False),
    ("Newsreader", "italic", "400", "newsreader",
     "package/files/newsreader-{range}-opsz-italic.woff2", {"wght": 400, "opsz": 18},
     ("latin", "latin-ext"), False),
    ("Caveat", "normal", "500", "caveat", "package/files/caveat-latin-500-normal.woff2",
     {}, ("latin",), False),
]

# The faces written for PDFs to embed: (family, style, weight, source id, member, axis limits,
# ranges, rename, file, features, name). Regular only: a contents page sets its heading larger, not
# bolder. Noto Sans Arabic is the fallback font of text boxes, for the Arabic that Helvetica,
# Times and Courier lack. The three after Lamina Sans are the picker's fonts: whole, and `name` (family,
# PostScript name) replaces the names a variable instance inherits.
PDF_FACES = [
    ("Lamina Sans", "normal", "400", "source-sans-3", "package/VF/SourceSans3VF-Upright.ttf",
     {"wght": 400}, ("latin", "latin-ext"), True, "pdf/lamina-sans-regular.ttf", FEATURES, None),
    ("Newsreader", "normal", "400", "newsreader-ttf", "newsreader-vf.ttf",
     {"wght": 400, "opsz": 18}, (EVERYTHING,), False, "pdf/newsreader-regular.ttf", FEATURES,
     ("Newsreader", "Newsreader-Regular")),
    # JetBrains Mono keeps its STAT table: it is valid without the variation axes, and dropping it
    # would change the shipped file for no gain.
    ("JetBrains Mono", "normal", "400", "jetbrains-mono", "jetbrains-mono-vf.ttf",
     {"wght": 400}, (EVERYTHING,), False, "pdf/jetbrains-mono-regular.ttf", FEATURES, None),
    ("Noto Sans Symbols 2", "normal", "400", "noto-sans-symbols-2", "noto-sans-symbols-2.ttf",
     {}, (EVERYTHING,), False, "pdf/noto-sans-symbols-2-regular.ttf", FEATURES, None),
    ("Noto Sans Arabic", "normal", "400", "noto-sans-arabic",
     "package/files/noto-sans-arabic-arabic-400-normal.woff2", {}, ("arabic",), False,
     "pdf/noto-sans-arabic-regular.ttf", ARABIC_FEATURES, None),
    # Two tiny subsets for the characters nothing above has. Neither source reserves a name.
    ("Noto Sans Math", "normal", "400", "noto-sans-math", "noto-sans-math.ttf", {},
     ("math-symbols",), False, "pdf/noto-sans-math-symbols-regular.ttf", FEATURES, None),
    ("Noto Sans", "normal", "400", "noto-sans", "noto-sans-vf.ttf", {"wght": 400, "wdth": 100},
     ("latin-symbols",), False, "pdf/noto-sans-symbols-regular.ttf", FEATURES,
     ("Noto Sans", "NotoSans-Regular")),
]

# The fallback faces are Arial in its four styles, whose advance widths match Helvetica's
# (Adobe's AFM files in tools/std14-gen/data/afm/): size-adjust scales each to Lamina Sans' average
# width in English text at the same weight and style, and the overrides give it Lamina Sans' own
# vertical metrics, so swapping fonts moves no line. Weights 500 and 600 use the nearer face.
FALLBACKS = [  # (style, weight, Lamina Sans source, AFM, local() names)
    ("normal", 400, "package/VF/SourceSans3VF-Upright.ttf", "Helvetica",
     ["Arial", "ArialMT", "Liberation Sans", "Arimo"]),
    ("normal", 700, "package/VF/SourceSans3VF-Upright.ttf", "Helvetica-Bold",
     ["Arial Bold", "Arial-BoldMT", "Liberation Sans Bold", "Arimo Bold"]),
    ("italic", 400, "package/VF/SourceSans3VF-Italic.ttf", "Helvetica-Oblique",
     ["Arial Italic", "Arial-ItalicMT", "Liberation Sans Italic", "Arimo Italic"]),
    ("italic", 700, "package/VF/SourceSans3VF-Italic.ttf", "Helvetica-BoldOblique",
     ["Arial Bold Italic", "Arial-BoldItalicMT", "Liberation Sans Bold Italic", "Arimo Bold Italic"]),
]
# Relative frequencies of the characters of English text (space included), per 1000.
FREQUENCY = {
    " ": 182, "a": 65, "b": 12, "c": 22, "d": 34, "e": 102, "f": 18, "g": 16, "h": 49, "i": 57,
    "j": 1, "k": 6, "l": 33, "m": 20, "n": 57, "o": 62, "p": 15, "q": 1, "r": 50, "s": 53,
    "t": 75, "u": 23, "v": 8, "w": 17, "x": 1, "y": 16, "z": 1,
}


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read_sources(download: Path, lock: dict) -> dict:
    """Every source file the lock lists, read from its tarball and checked against its hash."""
    files = {}
    for source in lock["sources"]:
        if "tarball" not in source:
            for member, expected in source["files"].items():
                path = download / member
                if not path.is_file():
                    sys.exit(f"missing {path}: fetch {source['urls'][member]}")
                data = path.read_bytes()
                if sha256(data) != expected:
                    sys.exit(f"{path}: SHA-256 differs from fonts.lock.json")
                files[(source["id"], member)] = data
            continue
        tarball = download / source["tarball"]
        if not tarball.is_file():
            sys.exit(f"missing {tarball}: npm pack {source['package']}@{source['version']}")
        with tarfile.open(tarball) as tar:
            for member, expected in source["files"].items():
                try:
                    entry = tar.extractfile(member)
                except KeyError:
                    entry = None
                if entry is None:
                    sys.exit(f"{source['tarball']}: no file {member}, which fonts.lock.json lists")
                data = entry.read()
                if sha256(data) != expected:
                    sys.exit(f"{source['tarball']}:{member}: SHA-256 differs from fonts.lock.json")
                files[(source["id"], member)] = data
    return files


def rename(font: TTFont, style: str) -> None:
    """Gives a Source Sans 3 subset the name Lamina Sans (OFL §3), keeping the copyright notice.

    Every name but the copyright (0) and the licence (13, 14) is rewritten, the instance and axis
    names the variable tables point at included, so no name the font presents says "Source".
    """
    suffix = "Italic" if style == "italic" else "Regular"
    table = font["name"]
    fixed = {
        1: RENAMED, 2: suffix, 3: f"LaminaSans-{suffix};{table.getDebugName(5)}",
        4: f"{RENAMED} {suffix}" if style == "italic" else RENAMED, 6: f"LaminaSans-{suffix}",
        10: RENAME_NOTE, 16: RENAMED, 17: suffix, 25: "LaminaSans",
    }
    for record in table.names:
        if record.nameID in (0, 13, 14) or record.nameID in fixed:
            continue
        text = record.toUnicode()
        for old, new in (("Source Sans 3", RENAMED), ("SourceSans3VF", "LaminaSans"),
                         ("SourceSans3", "LaminaSans")):
            text = text.replace(old, new)
        record.string = text
    for name_id in fixed:
        table.removeNames(nameID=name_id)
    for name_id, value in fixed.items():
        table.setName(value, name_id, 3, 1, 0x409)
    leftover = [r.nameID for r in table.names if r.nameID not in (0, 10, 13, 14)
                and "Source" in r.toUnicode()]
    if leftover:
        sys.exit(f"name IDs {leftover} still say 'Source' after renaming")


def set_family(font: TTFont, family: str, postscript: str) -> None:
    """Names an instance of a variable font after its family, as Regular (the instancer leaves the
    default master's names, such as "Newsreader 16pt")."""
    # An instance has no axes left, so its STAT table (style names for a variable font's axes,
    # which point at name IDs from 256 on) describes nothing.
    if "STAT" in font:
        del font["STAT"]
    table = font["name"]
    fixed = {1: family, 2: "Regular", 4: f"{family} Regular", 6: postscript,
             3: f"{postscript};{table.getDebugName(5)}"}
    for name_id in (*fixed, 16, 17, 25):
        table.removeNames(nameID=name_id)
    for name_id, value in fixed.items():
        table.setName(value, name_id, 3, 1, 0x409)


def subset_face(data: bytes, limits: dict, unicodes: str, renamed: bool, style: str,
                flavor: str | None = "woff2", features: list = FEATURES,
                name: tuple | None = None) -> TTFont:
    font = TTFont(io.BytesIO(data), recalcTimestamp=False)
    if limits:
        # Saved and reloaded: the subsetter needs the instanced tables compiled, not lazy.
        buffer = io.BytesIO()
        instancer.instantiateVariableFont(font, limits).save(buffer)
        font = TTFont(io.BytesIO(buffer.getvalue()), recalcTimestamp=False)
    options = subset.Options()
    options.flavor = flavor
    options.layout_features = features
    options.hinting = False
    options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 10, 13, 14, 16, 17, 25]
    options.notdef_outline = True
    options.recalc_timestamp = False
    subsetter = subset.Subsetter(options)
    wanted = sorted(font.getBestCmap()) if unicodes == EVERYTHING else subset.parse_unicodes(unicodes)
    subsetter.populate(unicodes=wanted)
    subsetter.subset(font)
    if renamed:
        rename(font, style)
    if name:
        set_family(font, *name)
    font.flavor = flavor
    return font


def coverage(font: TTFont) -> str:
    """The font's mapped code points as U+ ranges."""
    points = sorted(font.getBestCmap())
    ranges, start = [], None
    for i, point in enumerate(points):
        if start is None:
            start = point
        if i + 1 == len(points) or points[i + 1] != point + 1:
            ranges.append(f"U+{start:04X}" if start == point else f"U+{start:04X}-{point:04X}")
            start = None
    return ",".join(ranges)


def afm_widths(name: str) -> dict:
    """The advance widths, per 1000 em, of the characters FREQUENCY weighs, from an AFM file."""
    widths = {}
    for line in (AFM / f"{name}.afm").read_text(encoding="latin-1").splitlines():
        if not line.startswith("C "):
            continue
        fields = dict(part.strip().split(" ", 1) for part in line.split(";") if " " in part.strip())
        code = int(fields["C"])  # -1 for glyphs outside the standard encoding
        if code >= 0 and chr(code) in FREQUENCY:
            widths[chr(code)] = int(fields["WX"])
    if set(widths) != set(FREQUENCY):
        sys.exit(f"{name}.afm lacks widths for {sorted(set(FREQUENCY) - set(widths))}")
    return widths


def fallback_metrics(source: bytes, weight: int, afm: str) -> dict:
    """size-adjust and overrides that make an Arial face take Lamina Sans' space at `weight`."""
    font = instancer.instantiateVariableFont(TTFont(io.BytesIO(source)), {"wght": weight})
    cmap, hmtx, upm = font.getBestCmap(), font["hmtx"], font["head"].unitsPerEm
    ours = sum(FREQUENCY[c] * hmtx[cmap[ord(c)]][0] / upm for c in FREQUENCY)
    arial = sum(FREQUENCY[c] * w / 1000 for c, w in afm_widths(afm).items())
    size = ours / arial
    hhea = font["hhea"]
    return {
        "sizeAdjust": round(size * 100, 2),
        "ascentOverride": round(hhea.ascent / upm / size * 100, 2),
        "descentOverride": round(-hhea.descent / upm / size * 100, 2),
        "lineGapOverride": round(hhea.lineGap / upm / size * 100, 2),
    }


def css(outputs: list, fallbacks: list) -> str:
    lines = [
        "/* @generated by tools/fonts/subset.py from fonts.lock.json: do not edit. */",
        f"/* {RENAME_NOTE} */",
        "",
    ]
    for out in outputs:
        lines += [
            "@font-face {",
            f'  font-family: "{out["family"]}";',
            f"  font-style: {out['style']};",
            f"  font-weight: {out['weight']};",
            "  font-display: swap;",
            f'  src: url("./{out["file"]}") format("woff2");',
            "  unicode-range:",  # on its own line, as Biome formats a long value
            f"    {out['range'].replace(',', ', ')};",
            "}",
            "",
        ]
    lines.append("/* Arial (or a metric twin), sized to take Lamina Sans' space while the font loads. */")
    for fallback in fallbacks:
        names = ", ".join(f'local("{name}")' for name in fallback["local"])
        lines += [
            "@font-face {",
            '  font-family: "Lamina Sans Fallback";',
            f"  font-style: {fallback['style']};",
            f"  font-weight: {fallback['weight']};",
            f"  src: {names};",
            f"  size-adjust: {fallback['sizeAdjust']:g}%;",
            f"  ascent-override: {fallback['ascentOverride']:g}%;",
            f"  descent-override: {fallback['descentOverride']:g}%;",
            f"  line-gap-override: {fallback['lineGapOverride']:g}%;",
            "}",
            "",
        ]
    return "\n".join(lines[:-1]) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("download", type=Path, help="folder holding the npm tarballs")
    parser.add_argument("--check", action="store_true", help="fail unless the outputs are current")
    args = parser.parse_args()

    lock = json.loads(LOCK.read_text())
    sources = read_sources(args.download, lock)
    written, outputs = {}, []
    for family, style, weight, source, member, limits, ranges, renamed in FACES:
        slug = "lamina-sans" if renamed else family.lower()
        for name in ranges:
            data = sources[(source, member.format(range=name))]
            font = subset_face(data, limits, RANGES[name], renamed, style)
            buffer = io.BytesIO()
            font.save(buffer)
            axis = "wght-" if limits and isinstance(limits.get("wght"), tuple) else ""
            weight_tag = "" if axis else f"{weight}-"
            file = f"files/{slug}-{name}-{axis}{weight_tag}{style}.woff2"
            written[file] = buffer.getvalue()
            outputs.append({
                "file": file, "family": family, "style": style, "weight": weight,
                "range": RANGES[name], "coverage": coverage(font),
            })

    pdf = {}
    for family, style, weight, source, member, limits, ranges, renamed, file, features, name in PDF_FACES:
        unicodes = EVERYTHING if ranges == (EVERYTHING,) else ",".join(RANGES[r] for r in ranges)
        font = subset_face(sources[(source, member)], limits, unicodes, renamed, style, flavor=None,
                           features=features, name=name)
        buffer = io.BytesIO()
        font.save(buffer)
        written[file] = buffer.getvalue()
        pdf[file] = {
            "sha256": sha256(written[file]), "bytes": len(written[file]),
            "family": family, "style": style, "weight": weight, "coverage": coverage(font),
        }

    lock["outputs"] = {
        out["file"]: {
            "sha256": sha256(written[out["file"]]),
            "bytes": len(written[out["file"]]),
            "family": out["family"], "style": out["style"], "weight": out["weight"],
            "coverage": out["coverage"],
        }
        for out in outputs
    }
    fallbacks = [
        {"style": style, "weight": weight, "local": names,
         **fallback_metrics(sources[("source-sans-3", member)], weight, afm)}
        for style, weight, member, afm, names in FALLBACKS
    ]
    lock["pdf"] = pdf
    lock.pop("fallback", None)
    lock["fallbacks"] = fallbacks
    new_lock = json.dumps(lock, indent=2, ensure_ascii=False) + "\n"
    new_css = css(outputs, fallbacks)

    def current(path: Path, data: bytes) -> bool:
        return path.is_file() and path.read_bytes() == data

    stale = [p for p, data in written.items() if not current(PACKAGE / p, data)]
    stale += [f"files/{p.name} (not an output)" for p in (PACKAGE / "files").glob("*.woff2")
              if f"files/{p.name}" not in written]
    stale += [f"pdf/{p.name} (not an output)" for p in (PACKAGE / "pdf").glob("*.ttf")
              if f"pdf/{p.name}" not in written]
    if LOCK.read_text() != new_lock:
        stale.append("fonts.lock.json")
    if not CSS.is_file() or CSS.read_text() != new_css:
        stale.append("fonts.css")
    if args.check:
        if stale:
            sys.exit("stale: " + ", ".join(str(s) for s in stale))
        print("packages/fonts is up to date")
        return
    (PACKAGE / "files").mkdir(exist_ok=True)
    (PACKAGE / "pdf").mkdir(exist_ok=True)
    for old in [*(PACKAGE / "files").glob("*.woff2"), *(PACKAGE / "pdf").glob("*.ttf")]:
        if f"{old.parent.name}/{old.name}" not in written:
            old.unlink()
    for path, data in written.items():
        (PACKAGE / path).write_bytes(data)
    LOCK.write_text(new_lock)
    CSS.write_text(new_css)
    for path, data in written.items():
        print(f"{path}: {len(data)} bytes")


if __name__ == "__main__":
    main()
