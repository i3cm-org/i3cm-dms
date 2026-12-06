use serde_json::{Value, json};

use crate::mdplain::{Current, MAX_MD_BYTES, NOTE_TOO_LARGE, Plain, cut, mdplain_ops, note_change};

fn end() -> Value {
    json!({ "op": "text", "id": "d1", "textType": "dms:mdplain", "content": null })
}

fn note(v: Value) -> Value {
    json!({ "op": "update", "id": "r1", "types": { "dms:RenderRecord": { "mdNote": v } } })
}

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
    let only_image = "![only](images/a.png/a.png)\n\n<!-- nothing -->\n";
    assert_eq!(cut(only_image), Plain::Empty);
    assert_eq!(
        mdplain_ops("d1", Some(only_image), Current::Present, Some(("r1", None))),
        vec![end()]
    );
    // nothing to end: nothing written
    assert!(mdplain_ops("d1", Some(only_image), Current::Absent, Some(("r1", None))).is_empty());
    // md ended: mdplain ended
    assert_eq!(mdplain_ops("d1", None, Current::Text("old"), None), vec![end()]);
    assert!(mdplain_ops("d1", None, Current::Absent, None).is_empty());
}

#[test]
fn a_cut_is_written_as_mdplain_unless_it_is_there_already() {
    let md = "Hello [world](https://example.org)";
    let ops = mdplain_ops("d1", Some(md), Current::Absent, None);
    assert_eq!(ops.len(), 1);
    assert_eq!((&ops[0]["op"], &ops[0]["textType"]), (&json!("text"), &json!("dms:mdplain")));
    let text = ops[0]["content"].as_str().unwrap().to_string();
    assert_eq!(text.trim(), "Hello world");
    assert!(
        mdplain_ops("d1", Some(md), Current::Text(&text), Some(("r1", None))).is_empty(),
        "equal: nothing written"
    );
    assert_eq!(
        mdplain_ops("d1", Some(md), Current::Present, None).len(),
        1,
        "text unknown: written"
    );
}

/// `md` over 4 MiB is not cut: `mdplain` is ended and the record carries the note; a renderer's
/// note stays; the note goes when `md` is small again.
#[test]
fn md_over_four_mebibytes_ends_mdplain_with_a_note() {
    let big = "a".repeat(MAX_MD_BYTES + 1);
    assert_eq!(cut(&big), Plain::TooLarge);
    assert!(matches!(cut(&"a".repeat(MAX_MD_BYTES)), Plain::Text(_)));
    assert_eq!(NOTE_TOO_LARGE, "mdplain omitted: md too large");
    assert_eq!(
        mdplain_ops("d1", Some(&big), Current::Present, Some(("r1", None))),
        vec![end(), note(json!(NOTE_TOO_LARGE))]
    );
    // noted already, mdplain gone already: nothing
    assert!(mdplain_ops("d1", Some(&big), Current::Absent, Some(("r1", Some(NOTE_TOO_LARGE)))).is_empty());
    // a renderer's note stays
    assert_eq!(
        mdplain_ops("d1", Some(&big), Current::Present, Some(("r1", Some("3 pages unreadable")))),
        vec![end()]
    );
    // small again: the note goes, a renderer's note stays
    let ops = mdplain_ops("d1", Some("small"), Current::Absent, Some(("r1", Some(NOTE_TOO_LARGE))));
    assert_eq!(ops.len(), 2);
    assert_eq!(ops[1], note(Value::Null));
    assert_eq!(note_change(Some("small"), Some("3 pages unreadable")), None);
    assert_eq!(note_change(None, Some(NOTE_TOO_LARGE)), Some(Value::Null));
}
