use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::on_content;

pub fn view(hash: Option<&str>, media: &str, texts: &[&str], images: &[&str], rendition: bool) -> Value {
    let mut types = vec![json!({ "type": "dms:Document", "implied": false })];
    if rendition {
        types.push(json!({ "type": "dms:Rendition", "implied": false }));
    }
    let mut refs = json!({});
    if !images.is_empty() {
        refs["images"] = json!(images);
    }
    json!({
        "id": ID,
        "types": types,
        "parts": [ { "type": "dms:Document", "attributes": { "title": "Invoice", "contentHash": hash } } ],
        "content": { "sha256": "bbbb", "mediaType": media, "size": 10, "filename": "a.pdf" },
        "texts": texts,
        "references": refs,
    })
}

fn run(f: &Fake) -> Value {
    on_content(
        f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
    )
    .unwrap()
}

#[test]
fn first_content_sets_the_hash_only() {
    let f = Fake::new(view(None, "application/pdf", &[], &[], false));
    let out = run(&f);
    assert_eq!(out["changed"], true);
    assert_eq!(out["replaced"], false);
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentHash": "sha256:bbbb" } } })]
    );
}

#[test]
fn same_content_writes_nothing() {
    let f = Fake::new(view(
        Some("sha256:bbbb"),
        "application/pdf",
        &["dms:md", "dms:mdplain"],
        &["i1"],
        true,
    ));
    let out = run(&f);
    assert_eq!(out["changed"], false);
    assert!(f.orders.borrow().is_empty(), "the hook chain must end");
}

#[test]
fn replaced_content_discards_texts_images_and_rendition() {
    let f = Fake::new(view(
        Some("sha256:aaaa"),
        "application/pdf",
        &["dms:md", "dms:mdplain"],
        &["i1", "i2"],
        true,
    ));
    let out = run(&f);
    assert_eq!(out["replaced"], true);
    assert_eq!(out["imagesDeleted"], 2);
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentHash": "sha256:bbbb" } } }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null }),
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "delete", "id": "i2" }),
            json!({ "op": "detach", "id": ID, "type": "dms:Rendition" }),
        ]
    );
    assert_eq!(f.orders.borrow().len(), 1, "one order call");
}

#[test]
fn replaced_content_ends_only_present_texts_and_keeps_mail_texts() {
    let f = Fake::new(view(Some("sha256:aaaa"), "text/plain", &["dms:txt", "dms:mdplain"], &[], false));
    run(&f);
    let ops = f.ops();
    assert_eq!(ops.len(), 2);
    assert_eq!(
        ops[1],
        json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null })
    );
}

#[test]
fn mails_are_left_alone() {
    let f = Fake::new(view(None, "message/rfc822", &["dms:md"], &[], false));
    assert_eq!(run(&f)["changed"], false);
    let f = Fake::new(view(Some("sha256:aaaa"), "Message/RFC822", &["dms:md"], &[], false));
    assert_eq!(run(&f)["changed"], false);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn hash_of_another_method_is_kept() {
    let f = Fake::new(view(Some("mailv2:cccc"), "application/pdf", &["dms:md"], &["i1"], true));
    assert_eq!(run(&f)["reason"], "hash of another method");
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn without_content_nothing_happens() {
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["content"] = Value::Null;
    let f = Fake::new(v);
    assert_eq!(run(&f)["changed"], false);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn many_images_are_read_page_by_page() {
    let mut v = view(Some("sha256:aaaa"), "application/pdf", &[], &["i0"], false);
    v["referencesTruncated"] = json!(["images"]);
    let mut f = Fake::new(v);
    f.images = (0..1203).map(|i| format!("i{i}")).collect();
    let out = run(&f);
    assert_eq!(out["imagesDeleted"], 1203);
    let deletes = f.ops().iter().filter(|o| o["op"] == "delete").count();
    assert_eq!(deletes, 1203);
}

#[test]
fn missing_id_is_an_error() {
    let f = Fake::new(view(None, "application/pdf", &[], &[], false));
    let e = on_content(&f, &json!({})).unwrap_err();
    assert!(e.contains("dms.bad_params"));
}

#[test]
fn replaced_content_ends_the_link_to_the_original() {
    let mut v = view(Some("sha256:aaaa"), "application/pdf", &[], &[], false);
    v["references"]["duplicateOf"] = json!(["orig"]);
    let f = Fake::new(v);
    run(&f);
    assert_eq!(f.ops().last().unwrap(), &json!({ "op": "unlink", "id": ID, "end": "duplicateOf" }));
}

/// New content of an archive: its parts (with theirs, by the kernel) and its unpacking record go,
/// so that the new archive is unpacked again.
#[test]
fn replaced_archive_discards_its_parts_and_unpacking_record() {
    let mut v = view(Some("sha256:aaaa"), "application/zip", &["dms:md", "dms:mdplain"], &[], false);
    v["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "dms:UnpackAttempt", "implied": false }));
    v["references"]["parts"] = json!(["p1", "p2"]);
    v["parts"][0]["attributes"]["unpackState"] = json!("started");
    v["referencesTruncated"] = json!(["parts"]);
    let mut f = Fake::new(v);
    f.ends_by.insert("parts".into(), (1..=3).map(|i| format!("p{i}")).collect());
    for i in 1..=3 {
        f = f.with(&format!("p{i}"), part_view(&format!("p{i}"), ID));
    }
    let out = run(&f);
    assert_eq!(out["partsDeleted"], 3);
    assert_eq!(out["partsMore"], false);
    let ops = f.ops();
    for p in ["p1", "p2", "p3"] {
        assert!(ops.contains(&json!({ "op": "delete", "id": p })), "{p}");
    }
    assert!(ops.contains(&json!({ "op": "detach", "id": ID, "type": "dms:UnpackAttempt" })));
    assert_eq!(f.orders.borrow().len(), 1, "one order");
    assert_eq!(ops[0]["types"]["dms:Document"]["unpackState"], Value::Null, "unpacked again");
    assert!(ops[0]["types"]["dms:Document"].get("unpackState").is_some());
}

/// A waiting archive inside another keeps waiting when its content is replaced.
#[test]
fn replaced_content_of_a_waiting_archive_keeps_it_waiting() {
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["parts"][0]["attributes"]["unpackState"] = json!("waiting");
    let f = Fake::new(v);
    run(&f);
    assert!(f.ops()[0]["types"]["dms:Document"].get("unpackState").is_none());
}

/// Parts the carrier may not delete (another module's type, a lock, an online office) refuse the
/// new content as a whole: nothing is left half done.
#[test]
fn a_part_that_cannot_be_deleted_refuses_the_new_content() {
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["p1"]);
    let mut f = Fake::new(v).with("p1", part_view("p1", ID));
    f.ends_by.insert("parts".into(), vec!["p1".into()]);
    f.fail_orders = Some(r#"{"error_id":"rights.denied","description":"not allowed or not found"}"#.into());
    let e = on_content(&f, &json!({ "id": ID })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert_eq!(f.orders.borrow().len(), 1, "one order, which the kernel discards whole");
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "p1" })));
}

/// A part of `container` without parts of its own.
fn part_view(id: &str, container: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": { "container": [container], "parts": [] } })
}

/// New content of an archive with 60 parts: the hook deletes 50 through `delete_parts` (leaves
/// first, only parts bound to the archive), reports the rest and ends without an error.
#[test]
fn replaced_archive_deletes_its_parts_within_the_budget() {
    let ids: Vec<String> = (1..=60).map(|i| format!("p{i}")).collect();
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(ids);
    let mut f = Fake::new(v);
    f.ends_by.insert("parts".into(), ids.clone());
    for p in &ids {
        f = f.with(p, part_view(p, ID));
    }
    let out = run(&f);
    assert_eq!((out["partsDeleted"].clone(), out["partsMore"].clone()), (json!(50), json!(true)));
    let deletes = f.ops().iter().filter(|o| o["op"] == "delete").count();
    assert_eq!(deletes, 50, "at most 50 deletions in one order");
    assert_eq!(f.orders.borrow().len(), 1, "one order");

    // an inner archive with 200 files: leaves first, the inner archive stays until it is empty
    let inner: Vec<String> = (1..=200).map(|i| format!("q{i}")).collect();
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["inner"]);
    let mut f = Fake::new(v).with(
        "inner",
        json!({ "id": "inner", "types": [{ "type": "dms:Document" }], "references": { "container": [ID], "parts": inner } }),
    );
    for q in &inner {
        f = f.with(q, part_view(q, "inner"));
    }
    let out = run(&f);
    assert_eq!((out["partsDeleted"].clone(), out["partsMore"].clone()), (json!(50), json!(true)));
    assert!(
        !f.ops().contains(&json!({ "op": "delete", "id": "inner" })),
        "the inner archive waits"
    );

    // a target not bound to the archive is never deleted
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["x"]);
    let f = Fake::new(v).with("x", part_view("x", "other"));
    let e = on_content(&f, &json!({ "id": ID })).unwrap_err();
    assert!(e.contains("dms.not_a_part"), "{e}");
    assert!(f.ops().is_empty());
}

/// Parts left over keep a replaced archive off the unpackers' list: `unpackState` stays (or
/// becomes) `started` while `partsMore` is set or frozen parts are kept; without leftovers
/// `started` is ended.
#[test]
fn leftover_parts_keep_the_archive_started() {
    // more parts than one order deletes, archive was started
    let ids: Vec<String> = (1..=60).map(|i| format!("p{i}")).collect();
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(ids);
    v["parts"][0]["attributes"]["unpackState"] = json!("started");
    let mut f = Fake::new(v);
    for p in &ids {
        f = f.with(p, part_view(p, ID));
    }
    let out = run(&f);
    assert_eq!(out["partsMore"], true);
    assert!(
        f.ops()[0]["types"]["dms:Document"].get("unpackState").is_none(),
        "started stays: {}",
        f.ops()[0]
    );
    // a frozen part is kept; the archive had no state: it becomes started
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["p1", "p2"]);
    let mut frozen = part_view("p2", ID);
    frozen["frozen"] = json!(true);
    let f = Fake::new(v).with("p1", part_view("p1", ID)).with("p2", frozen);
    let out = run(&f);
    assert_eq!((out["partsKept"].clone(), out["partsMore"].clone()), (json!(1), json!(false)));
    assert_eq!(f.ops()[0]["types"]["dms:Document"]["unpackState"], "started");
    assert!(f.ops().contains(&json!({ "op": "delete", "id": "p1" })));
    // a waiting archive keeps waiting, leftovers or not
    let mut v = view(Some("sha256:aaaa"), "application/zip", &[], &[], false);
    v["references"]["parts"] = json!(["p2"]);
    v["parts"][0]["attributes"]["unpackState"] = json!("waiting");
    let mut frozen = part_view("p2", ID);
    frozen["frozen"] = json!(true);
    let f = Fake::new(v).with("p2", frozen);
    run(&f);
    assert!(f.ops()[0]["types"]["dms:Document"].get("unpackState").is_none());
}
