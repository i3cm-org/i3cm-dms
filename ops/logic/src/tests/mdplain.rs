use serde_json::json;

use crate::mdplain::{MAX_MD_BYTES, NOTE_TOO_LARGE, Plain, cut, mdplain_ops};

/// The kernel's cut: images, HTML comments, raw HTML and control characters go; links keep their
/// text. `mdplain` is never `md` itself.
#[test]
fn the_cut_drops_images_comments_html_and_control_characters() {
    let md =
        "# Invoice\n\n![Logo](images/logo.png/logo.png)\n\nSee <b>the</b> [terms](https://example.org/terms) <!-- internal -->here.\u{7}\n";
    let Plain::Text(plain) = cut(md) else { panic!("text expected") };
    assert_ne!(plain, md);
    assert!(plain.contains("# Invoice"), "{plain}");
    assert!(plain.contains("terms") && !plain.contains("https://example.org"), "{plain}");
    assert!(!plain.contains("logo.png") && !plain.contains("Logo"), "{plain}");
    assert!(
        !plain.contains("<b>") && !plain.contains("internal") && !plain.contains('\u{7}'),
        "{plain}"
    );
    assert!(plain.contains("here."), "{plain}");
}

#[test]
fn an_empty_cut_ends_mdplain_instead_of_writing_it_empty() {
    assert_eq!(cut("![only](images/a.png/a.png)\n\n<!-- nothing -->\n"), Plain::Empty);
    let ops = mdplain_ops("d1", Some("![only](images/a.png/a.png)"), true, Some("r1"));
    assert_eq!(
        ops,
        vec![json!({ "op": "text", "id": "d1", "textType": "dms:mdplain", "content": null })]
    );
    // nothing to end: nothing written
    assert!(mdplain_ops("d1", Some("![only](images/a.png/a.png)"), false, Some("r1")).is_empty());
    // md ended: mdplain ended
    assert_eq!(mdplain_ops("d1", None, true, None).len(), 1);
    assert!(mdplain_ops("d1", None, false, None).is_empty());
}

#[test]
fn a_cut_is_written_as_mdplain() {
    let ops = mdplain_ops("d1", Some("Hello [world](https://example.org)"), false, None);
    assert_eq!(ops.len(), 1);
    assert_eq!((&ops[0]["op"], &ops[0]["textType"]), (&json!("text"), &json!("dms:mdplain")));
    assert_eq!(ops[0]["content"].as_str().unwrap().trim(), "Hello world");
}

/// `md` over 4 MiB is not cut: `mdplain` is ended and the record carries the note.
#[test]
fn md_over_four_mebibytes_ends_mdplain_with_a_note() {
    let big = "a".repeat(MAX_MD_BYTES + 1);
    assert_eq!(cut(&big), Plain::TooLarge);
    assert!(matches!(cut(&"a".repeat(MAX_MD_BYTES)), Plain::Text(_)));
    let ops = mdplain_ops("d1", Some(&big), true, Some("r1"));
    assert_eq!(
        ops,
        vec![
            json!({ "op": "text", "id": "d1", "textType": "dms:mdplain", "content": null }),
            json!({ "op": "update", "id": "r1", "types": { "dms:RenderRecord": { "mdNote": NOTE_TOO_LARGE } } }),
        ]
    );
    assert_eq!(NOTE_TOO_LARGE, "mdplain omitted: md too large");
}
