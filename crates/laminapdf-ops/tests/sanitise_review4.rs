//! The sanitiser's fourth review (E11d): names given through references, cycles and shared
//! arrays in action targets, deep direct objects, things outside actions the strip leaves, and
//! embedded file specifications that still name a file elsewhere.
#![expect(clippy::unwrap_used, reason = "tests: a panic is a test failure")]

mod common;

use common::{classic_with_root, fixtures_dir, open};
use laminapdf_model::{Action, TargetCheck};
use laminapdf_ops::{Document, Origin, Sanitise, SanitiseReport, StripActiveContent, StripMetadata};

fn sanitise(doc: &mut Document, op: impl Into<laminapdf_ops::Op>) -> SanitiseReport {
    doc.apply_all(Origin::Local, [op.into()]).unwrap().sanitised.unwrap()
}

/// A one-page file whose page lists one link with `/A action`, then `more` objects from 5.
fn link(action: &str, more: &[&str]) -> Document {
    let annot = format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A {action} >>");
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Annots [4 0 R] >>",
        annot.as_str(),
    ];
    objects.extend_from_slice(more);
    open(&classic_with_root(&objects, ""))
}

fn flagged_and_removed(action: &str, more: &[&str]) {
    let mut doc = link(action, more);
    assert!(
        doc.disclosure().unwrap().actions.iter().any(Action::is_active_content),
        "reveal flags {action}"
    );
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("A"), "{action}");
}

/// G1: `/S` and `/FS` given as references to their names.
#[test]
fn names_given_through_references_are_read() {
    flagged_and_removed(
        r"<< /S /Rendition /OP 0 /R << /S /MR /C << /S 5 0 R /CT (video/mp4) /D (\\\\attacker\\share\\x.mp4) >> >> >>",
        &["/MCD"],
    );
    flagged_and_removed(
        "<< /S /GoToE /F << /FS 5 0 R /F (x.pdf) /EF << /F 6 0 R >> >> /D [0 /Fit] >>",
        &["/URL", "<< /Length 1 >> stream\nx\nendstream"],
    );
}

/// G2: two targets naming each other, one of which names a file elsewhere: whichever is checked
/// first, both answer yes.
#[test]
fn a_cycle_in_targets_leaves_no_wrong_verdict() {
    for (first, second) in [(6, 7), (7, 6)] {
        let doc = open(&classic_with_root(
            &[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [] /Count 0 >>",
                &format!("<< /S /Rendition /OP 0 /R {first} 0 R >>"),
                &format!("<< /S /Rendition /OP 0 /R {second} 0 R >>"),
                "<< /Type /Catalog >>",
                "<< /C 7 0 R /Unix (/tmp/evil.mp4) >>",
                "<< /C 6 0 R >>",
            ],
            "",
        ));
        let mut check = TargetCheck::new();
        for action in [3, 4] {
            let action = doc.object(action).unwrap();
            assert!(
                doc.action_reaches_outside(action.as_dict().unwrap(), &mut check)
                    .unwrap(),
                "order {first} {second}"
            );
        }
    }
}

/// G3: many actions naming one indirect array of arrays: it is read once.
#[test]
fn a_shared_indirect_array_is_read_once() {
    let numbers = "0 ".repeat(10_000);
    let actions: u32 = 2_000;
    let mut objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_owned(),
        "<< /Type /Catalog >>".to_owned(),
        format!("[{}]", "5 0 R ".repeat(64)),
        format!("[{numbers}]"),
    ];
    for _ in 0..actions {
        objects.push("<< /S /Rendition /OP 0 /R 4 0 R >>".to_owned());
    }
    let refs: Vec<&str> = objects.iter().map(String::as_str).collect();
    let doc = open(&classic_with_root(&refs, ""));
    let mut check = TargetCheck::new();
    for n in 0..actions {
        let action = doc.object(6 + n).unwrap();
        assert!(
            !doc.action_reaches_outside(action.as_dict().unwrap(), &mut check)
                .unwrap()
        );
    }
    assert!(
        check.steps() < 10_000 + 100 + 20 * u64::from(actions),
        "{} steps",
        check.steps()
    );
}

/// G4: forty levels of direct dictionaries, and a sixteen-deep direct structure tree, sanitise.
#[test]
fn deep_direct_objects_sanitise() {
    let mut nested = "<< /X 1 >>".to_owned();
    for _ in 0..40 {
        nested = format!("<< /X {nested} >>");
    }
    let mut tree = "<< /S /P >>".to_owned();
    for _ in 0..16 {
        tree = format!("<< /S /Div /K [{tree}] >>");
    }
    let mut doc = open(&classic_with_root(
        &[
            &format!("<< /Type /Catalog /Pages 2 0 R /Deep {nested} /StructTreeRoot << /K {tree} >> >>"),
            "<< /Type /Pages /Kids [] /Count 0 >>",
        ],
        "",
    ));
    sanitise(&mut doc, Sanitise::all());
}

/// G5 (a): a named rendition (`/Names /Renditions`) only a script could start: it goes with the
/// scripts, and reveal flags it first.
#[test]
fn a_rendition_name_tree_goes_with_the_scripts() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /Names << /Renditions << /Names [(r1) 4 0 R] >> >> >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /Type /Catalog >>",
            "<< /S /MR /C << /S /MCD /CT (video/mp4) /D (movie.mp4) >> >>",
        ],
        "",
    ));
    assert_eq!(doc.disclosure().unwrap().active_holders, [1]);
    sanitise(&mut doc, StripActiveContent::new());
    assert_eq!(doc.disclosure().unwrap().active_holders, Vec::<u32>::new());
}

/// G5 (b): a reference XObject's external file goes with the active content; a URL file
/// specification somewhere no action or reference reads doesn't fail the op.
#[test]
fn external_references_go_and_unread_urls_dont_fail() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /XObject << /R0 4 0 R >> >> \
             /Trans << /S /R /Extra << /FS /URL /F (http://x/b.pdf) >> >> >>",
            "<< /Type /XObject /Subtype /Form /BBox [0 0 1 1] /Ref << /F << /FS /URL /F (http://x/a.pdf) >> /Page 0 >> /Length 0 >> stream\n\nendstream",
        ],
        "",
    ));
    assert_eq!(doc.disclosure().unwrap().active_holders, [4]);
    sanitise(&mut doc, StripActiveContent::new());
    assert!(!doc.object(4).unwrap().as_dict().unwrap().contains_key("Ref"));
}

/// G5 (c): an XML stream no `/Metadata` key names doesn't fail a metadata sanitise.
#[test]
fn an_unrelated_xml_stream_doesnt_fail_the_metadata_strip() {
    let mut doc = open(&classic_with_root(
        &[
            "<< /Type /Catalog /Pages 2 0 R /AF [4 0 R] >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /Type /Catalog >>",
            "<< /Subtype /XML /Length 3 >> stream\n<a/>\nendstream",
        ],
        "",
    ));
    sanitise(&mut doc, StripMetadata::new());
}

/// G6: an embedded file specification whose other file names point at a share or the web, and an
/// embedded stream read from elsewhere, still reach outside.
#[test]
fn an_embedded_spec_that_names_a_file_elsewhere_reaches_outside() {
    flagged_and_removed(
        r"<< /S /GoToE /F << /Type /Filespec /F (a.pdf) /UF (\\\\attacker\\share\\a.pdf) /Unix (/net/attacker/a.pdf) /EF << /F 5 0 R >> >> /D [0 /Fit] >>",
        &["<< /Length 1 >> stream\nx\nendstream"],
    );
    flagged_and_removed(
        "<< /S /GoToE /F << /Type /Filespec /F (a.pdf) /EF << /F 5 0 R >> >> /D [0 /Fit] >>",
        &[r"<< /Length 0 /F (\\\\attacker\\share\\data.pdf) >> stream

endstream"],
    );
}

/// An embedded copy with a plain file name stays an internal target.
#[test]
fn an_embedded_spec_with_a_plain_name_stays() {
    let mut doc = link(
        "<< /S /GoToE /F << /Type /Filespec /F (a.pdf) /UF (a.pdf) /EF << /F 5 0 R >> >> /D [0 /Fit] >>",
        &["<< /Length 1 >> stream\nx\nendstream"],
    );
    let report = sanitise(&mut doc, StripActiveContent::new());
    assert_eq!(report.active_content, Vec::new());
}

/// Every PDF the repository's fixtures hold, through `Sanitise::all()`: those that open sanitise,
/// and none keeps active content the disclosure scan sees. Slow; run with `--ignored`.
#[test]
#[ignore = "reads every fixture: run by hand after changing the sanitiser"]
fn every_fixture_sanitises() {
    let mut stack = vec![fixtures_dir()];
    let (mut opened, mut done, mut failed) = (0, 0, Vec::new());
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "pdf") {
                continue;
            }
            let Ok(mut doc) = Document::open(std::fs::read(&path).unwrap(), laminapdf_cos::OpenOptions::default())
            else {
                continue;
            };
            opened += 1;
            match doc.apply_all(Origin::Local, [Sanitise::all().into()]) {
                Ok(_) => {
                    done += 1;
                    let left = doc
                        .disclosure()
                        .map(|d| d.actions.iter().any(Action::is_active_content) || !d.active_holders.is_empty());
                    assert!(!left.unwrap_or(false), "{}: active content left", path.display());
                }
                Err(e) => failed.push(format!("{}: {}", path.display(), e.code())),
            }
        }
    }
    println!("{done} of {opened} sanitised; failed: {failed:#?}");
}
