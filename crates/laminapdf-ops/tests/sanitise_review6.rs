//! The sanitiser's sixth review (E11d): metadata packets the strip can't read, target graphs
//! whose cycles share members, and the names beside an embedded copy that stay internal.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::{classic, classic_with_root, open, stream_body};
use laminapdf_model::{Action, TargetCheck};
use laminapdf_ops::{Document, Origin, SanitiseReport, StripActiveContent, StripMetadata};

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

const XMP: &str = "<?xpacket begin=''?><x:xmpmeta xmlns:x='adobe:ns:meta/'><rdf:RDF \
                   xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'><rdf:Description \
                   xmlns:dc='http://purl.org/dc/elements/1.1/'><dc:creator>SECRET AUTHOR</dc:creator>\
                   </rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end='w'?>";

/// A file whose catalog names stream 3 under `/Metadata` and `/Extra`, the stream's dictionary
/// `dict` (without `/Length`) and data `data`.
fn named_twice(dict: &str, data: &[u8]) -> Document {
    let stream = stream_body(dict, data);
    open(&classic(
        &[
            b"<< /Type /Catalog /Pages 2 0 R /Metadata 3 0 R /Extra 3 0 R >>",
            b"<< /Type /Pages /Kids [] /Count 0 >>",
            &stream,
        ],
        "<< /Size 4 /Root 1 0 R >>",
    ))
}

fn strip_fails(mut doc: Document, case: &str) {
    let err = doc.apply_all(Origin::Local, [StripMetadata::new().into()]).unwrap_err();
    assert_eq!(err.code(), "sanitise-incomplete", "{case}");
}

/// F1: an untyped stream a removed `/Metadata` key named, still named elsewhere, fails the strip
/// whatever its data: a packet behind 65 MiB of compressed zeros, a UTF-16LE or UTF-32 packet,
/// a bare RDF block.
#[test]
fn a_packet_the_sniff_cant_read_still_fails_the_strip() {
    let mut big = XMP.as_bytes().to_vec();
    big.resize(big.len() + 65 * 1024 * 1024, 0);
    let flated = laminapdf_syntax::filters::flate_encode(&big);
    drop(big);
    strip_fails(named_twice("/Filter /FlateDecode", &flated), "flate");
    let utf16: Vec<u8> = XMP.encode_utf16().flat_map(u16::to_le_bytes).collect();
    strip_fails(named_twice("", &utf16), "utf-16le");
    let utf32: Vec<u8> = XMP.chars().flat_map(|c| u32::from(c).to_le_bytes()).collect();
    strip_fails(named_twice("", &utf32), "utf-32le");
    let rdf = "<rdf:RDF xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#'><rdf:Description \
               xmlns:dc='http://purl.org/dc/elements/1.1/'><dc:creator>SECRET AUTHOR</dc:creator>\
               </rdf:Description></rdf:RDF>";
    strip_fails(named_twice("", rdf.as_bytes()), "rdf");
    // Past what the sniff reads: only the type decides.
    let mut late = vec![b' '; 70 * 1024];
    late.extend_from_slice(XMP.as_bytes());
    strip_fails(named_twice("", &late), "late");
}

/// F1: a stream typed as something else (an image, a font file) that a `/Metadata` key names by
/// mistake and something else uses doesn't fail the strip.
#[test]
fn a_stream_typed_as_something_else_stays() {
    for dict in [
        "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8",
        "/Length1 1",
        "/Subtype /OpenType",
    ] {
        let mut doc = named_twice(dict, b"x");
        sanitise(&mut doc, StripMetadata::new());
    }
}

/// F1: an image whose data holds a packet (or a UTF-16 one), or whose data can't be decoded,
/// still fails: the sniff runs on typed streams too, and fails closed.
#[test]
fn an_image_holding_a_packet_fails_the_strip() {
    let image = "/Type /XObject /Subtype /Image /Width 1 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8";
    strip_fails(named_twice(image, XMP.as_bytes()), "image");
    let utf16: Vec<u8> = XMP.encode_utf16().flat_map(u16::to_be_bytes).collect();
    strip_fails(named_twice(image, &utf16), "image, utf-16be");
    strip_fails(
        named_twice(&format!("{image} /Filter /NoSuchFilter"), b"x"),
        "image, undecodable",
    );
}

/// A document of `objects` (catalog and page tree first) whose actions are objects `actions`.
fn verdicts(objects: &[String], actions: &[u32], check: &mut TargetCheck) -> (Document, Vec<bool>) {
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let doc = open(&classic_with_root(&refs, ""));
    let out = actions
        .iter()
        .map(|n| {
            let action = doc.object(*n).unwrap();
            doc.action_reaches_outside(action.as_dict().unwrap(), check).unwrap()
        })
        .collect();
    (doc, out)
}

/// F2: a cycle whose members are met many times from inside it: each is walked once, and the
/// purely internal graph answers no.
#[test]
fn members_of_a_cycle_are_walked_once() {
    let items = 20_000;
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
        "<< /C 4 0 R >>".to_owned(),
        format!("[{}]", "5 0 R ".repeat(64)),
        format!("[3 0 R {}]", "<< >> ".repeat(items)),
        "<< /S /Rendition /OP 0 /R 3 0 R >>".to_owned(),
    ];
    let mut check = TargetCheck::new();
    let (_, out) = verdicts(&objects, &[6], &mut check);
    assert_eq!(out, [false]);
    assert!(check.steps() < 2 * items as u64 + 500, "{} steps", check.steps());
}

/// F2: two internal links into a cycle with a long array: reveal answers no for both, and the
/// strip keeps them.
#[test]
fn two_links_into_a_long_cycle_stay_internal() {
    let items = 150_000;
    let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 1 1] /Annots [\
                << /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /Rendition /OP 0 /R 5 0 R >> >> \
                << /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /Rendition /OP 0 /R 6 0 R >> >>] >>";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        page.to_owned(),
        "<< /Type /Catalog >>".to_owned(),
        "<< /C 6 0 R >>".to_owned(),
        format!("[{}]", "7 0 R ".repeat(62)),
        format!("[5 0 R {}]", "0 ".repeat(items)),
    ];
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let mut doc = open(&classic_with_root(&refs, ""));
    let reaches: Vec<bool> = doc
        .disclosure()
        .unwrap()
        .actions
        .iter()
        .map(|a| a.reaches_outside)
        .collect();
    assert_eq!(reaches, [false, false]);
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert_eq!(report.active_content, Vec::new());
    // A third check through the same objects costs no more than the first.
    let mut check = TargetCheck::new();
    let mut objects = objects.to_vec();
    objects.push("<< /S /Rendition /OP 0 /R 5 0 R >>".to_owned());
    objects.push("<< /S /Rendition /OP 0 /R 6 0 R >>".to_owned());
    let (_, out) = verdicts(&objects, &[8, 9], &mut check);
    assert_eq!(out, [false, false]);
    assert!(check.steps() < items as u64 + 1_000, "{} steps", check.steps());
}

/// A number in `0..n` from the shared deterministic generator, so the oracle test is the same on
/// every run.
fn below(rng: &mut laminapdf_test_fixtures::Rng, n: u32) -> u32 {
    u32::try_from(rng.below(usize::try_from(n).unwrap())).unwrap()
}

/// F2: random graphs of target dictionaries and arrays, some naming a file, checked by many
/// actions sharing one check in a random order, against plain reachability: the walk answers
/// exactly what the graph reaches (the graphs stay below the walk's caps).
#[test]
fn target_verdicts_match_reachability() {
    oracle(3_000, 0x9E37_79B9_7F4A_7C15);
}

/// [`target_verdicts_match_reachability`] over many more graphs.
#[test]
#[ignore = "slow: run by hand after changing the target walk"]
fn target_verdicts_match_reachability_long() {
    oracle(200_000, 0xD1B5_4A32_D192_ED03);
}

/// `graphs` random graphs from `seed`, each checked against reachability.
fn oracle(graphs: usize, seed: u64) {
    const NODES: u32 = 9;
    let mut rng = laminapdf_test_fixtures::Rng::new(seed);
    for graph in 0..graphs {
        // Objects 3.. are the nodes, then one action per node.
        let mut edges: Vec<Vec<u32>> = Vec::new();
        let mut leaks = Vec::new();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
        ];
        for _ in 0..NODES {
            let out: Vec<u32> = (0..below(&mut rng, 4)).map(|_| below(&mut rng, NODES)).collect();
            let leak = below(&mut rng, 7) == 0;
            let refs: Vec<String> = out.iter().map(|t| format!("{} 0 R", t + 3)).collect();
            let node = if below(&mut rng, 3) == 0 && !leak {
                format!("[{}]", refs.join(" "))
            } else {
                let mut d: Vec<String> = refs
                    .iter()
                    .zip(["/R", "/C", "/BE"])
                    .map(|(r, k)| format!("{k} {r}"))
                    .collect();
                if leak {
                    d.push("/Unix (x.mp4)".to_owned());
                }
                format!("<< {} >>", d.join(" "))
            };
            edges.push(out);
            leaks.push(leak);
            objects.push(node);
        }
        for n in 0..NODES {
            objects.push(format!("<< /S /Rendition /OP 0 /R {} 0 R >>", n + 3));
        }
        let reaches = |start: u32| {
            let mut visited = std::collections::BTreeSet::new();
            let mut stack = vec![start];
            while let Some(node) = stack.pop() {
                if !visited.insert(node) {
                    continue;
                }
                let at = usize::try_from(node).unwrap();
                if leaks.get(at) == Some(&true) {
                    return true;
                }
                stack.extend(edges.get(at).into_iter().flatten());
            }
            false
        };
        let mut order: Vec<u32> = (0..NODES).collect();
        for i in (1..NODES).rev() {
            order.swap(i as usize, below(&mut rng, i + 1) as usize);
        }
        let actions: Vec<u32> = order.iter().map(|n| n + 3 + NODES).collect();
        let mut check = TargetCheck::new();
        let (_, got) = verdicts(&objects, &actions, &mut check);
        let want: Vec<bool> = order.iter().map(|n| reaches(*n)).collect();
        assert_eq!(got, want, "graph {graph}: {objects:?} in order {order:?}");
    }
}

/// UTF-16BE text string bytes of `name`, as a hex string.
fn utf16(name: &str) -> String {
    use std::fmt::Write as _;
    name.encode_utf16().fold("<FEFF".to_owned(), |mut out, u| {
        write!(out, "{u:04X}").unwrap();
        out
    }) + ">"
}

fn embedded_go_to(name: &str) -> Document {
    open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>",
            &format!(
                "<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /GoToE /F << /Type /Filespec \
                 /F (a.pdf) /UF {} /EF << /F 5 0 R >> >> /D [0 /Fit] >> >>",
                utf16(name)
            ),
            "<< /Length 1 >> stream\nx\nendstream",
        ],
        "",
    ))
}

/// F3: ordinary names beside an embedded copy stay internal.
#[test]
fn ordinary_names_beside_an_embedded_copy_stay() {
    for name in [
        "John\u{2019}s report.pdf",
        "R\u{e9}sum\u{e9} \u{2013} final.pdf",
        "Re\u{301}sume\u{301}.pdf",
        "\u{62a5}\u{544a}\u{ff08}\u{6700}\u{7ec8}\u{ff09}.pdf",
        "\u{3010}\u{8cc7}\u{6599}\u{3011}\u{30fb}a.pdf",
        "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}.pdf",
        "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}.pdf",
        "50% off.pdf",
        "a;b.pdf",
        "docs/a.pdf",
    ] {
        let mut doc = embedded_go_to(name);
        assert!(
            !doc.disclosure().unwrap().actions.iter().any(Action::is_active_content),
            "{name:?}"
        );
        let report = sanitise(&mut doc, StripActiveContent::new());
        assert_eq!(report.active_content, Vec::new(), "{name:?}");
    }
}

/// F3, F4: names that may point elsewhere reach outside: lookalike separators and colons,
/// percent escapes, invisible and control characters, segments with spaces around them.
#[test]
fn lookalike_and_padded_names_reach_outside() {
    for name in [
        "\u{ff0f}etc\u{ff0f}x.pdf",
        "\u{ff3c}\u{ff3c}host\u{ff3c}x.pdf",
        "C\u{ff1a}x.pdf",
        "\u{a5}\u{a5}host\u{a5}x.pdf",
        "\u{2215}etc\u{2215}x",
        "\u{2044}etc",
        "\u{29f5}\u{29f5}host",
        "a%2e%2e",
        "a%5Cb",
        "\u{200b}x.pdf",
        "\u{202e}fdp.exe",
        "\u{200c}x.pdf",
        "x.pdf\u{200d}",
        "a\u{7}b.pdf",
        " /etc/passwd",
        " \\\\x\\\\y",
        "a/.. /b",
        "a/ b",
        "a /b",
        "~/x.pdf",
    ] {
        let mut doc = embedded_go_to(name);
        assert!(
            doc.disclosure().unwrap().actions.iter().any(Action::is_active_content),
            "{name:?}"
        );
        sanitise(&mut doc, StripActiveContent::new());
        assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("A"), "{name:?}");
    }
}
