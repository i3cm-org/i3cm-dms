use serde_json::{Value, json};

use super::fake::Fake;
use crate::parts::{PARTS_PER_CALL, delete_parts, plan_delete_parts};

const ARCHIVE: &str = "zip";

fn node(id: &str, container: Option<&str>, parts: &[String]) -> Value {
    let mut refs = json!({ "parts": parts });
    if let Some(c) = container {
        refs["container"] = json!([c]);
    }
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": refs })
}

/// An archive with `n` direct parts `p1…pn`.
fn flat(n: usize) -> Fake {
    let parts: Vec<String> = (1..=n).map(|i| format!("p{i}")).collect();
    let mut f = Fake::default().with(ARCHIVE, node(ARCHIVE, None, &parts));
    for p in &parts {
        f = f.with(p, node(p, Some(ARCHIVE), &[]));
    }
    f
}

/// What the kernel does with the deletions: the objects go, and with them their place at `parts`.
fn apply(f: &mut Fake) {
    let deleted: Vec<String> = f
        .ops()
        .iter()
        .filter(|o| o["op"] == "delete")
        .map(|o| o["id"].as_str().unwrap().to_string())
        .collect();
    f.orders.borrow_mut().clear();
    for d in &deleted {
        f.views.remove(d);
    }
    for v in f.views.values_mut() {
        if let Some(a) = v["references"]["parts"].as_array_mut() {
            a.retain(|x| !deleted.iter().any(|d| x == d));
        }
    }
}

#[test]
fn a_batch_deletes_at_most_fifty_parts_and_reports_more() {
    let mut f = flat(60);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (50, 0, true));
    assert_eq!(f.orders.borrow().len(), 1, "one order");
    assert!(f.ops().iter().all(|o| o["op"] == "delete" && o["id"] != ARCHIVE));
    apply(&mut f);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (10, 0, false));
    apply(&mut f);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.more), (0, false));
    assert!(f.orders.borrow().is_empty(), "nothing to delete, no order");
}

/// Only documents bound to the archive by `container` go; anything else stops the batch before a
/// single deletion.
#[test]
fn a_target_that_is_not_a_part_is_refused_and_nothing_is_deleted() {
    let parts: Vec<String> = vec!["p1".into(), "rec".into()];
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &parts))
        .with("p1", node("p1", Some(ARCHIVE), &[]))
        // a record (or a part of another archive) at the end
        .with(
            "rec",
            json!({ "id": "rec", "types": [{ "type": "dms:RenderRecord" }], "references": { "document": ["p1"] } }),
        );
    let e = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap_err();
    assert!(
        e.contains("dms.not_a_part") && e.contains("\"status\":409") && e.contains("rec"),
        "{e}"
    );
    assert!(f.orders.borrow().is_empty());

    let other = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["p1".into()]))
        .with("p1", node("p1", Some("other-zip"), &[]));
    assert!(
        plan_delete_parts(&other, ARCHIVE, PARTS_PER_CALL)
            .unwrap_err()
            .contains("dms.not_a_part")
    );
}

#[test]
fn frozen_parts_are_kept_and_counted() {
    let mut f = flat(3);
    f.views.get_mut("p2").unwrap()["frozen"] = json!(true);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (2, 1, false));
    assert!(!f.ops().iter().any(|o| o["id"] == "p2"));
}

/// The budget counts documents over the whole tree: an inner ZIP with 200 files is emptied leaves
/// first and goes itself only when empty; five calls delete all 201.
#[test]
fn the_budget_runs_over_the_tree_leaves_first() {
    let leaves: Vec<String> = (1..=200).map(|i| format!("leaf{i}")).collect();
    let mut f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &leaves));
    for l in &leaves {
        f = f.with(l, node(l, Some("inner"), &[]));
    }
    for call in 1..=5 {
        let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
        assert!(out.deleted <= PARTS_PER_CALL, "call {call}");
        let ops = f.ops();
        if call < 5 {
            assert_eq!(out.deleted, 50, "call {call}");
            assert!(out.more, "call {call}");
            assert!(ops.iter().all(|o| o["id"] != "inner"), "the inner ZIP stays while it has parts");
        } else {
            assert_eq!(ops, vec![json!({ "op": "delete", "id": "inner" })]);
            assert!(!out.more);
        }
        apply(&mut f);
    }
    assert_eq!(f.views.len(), 1, "only the archive is left");
}

/// A part above a frozen one stays, and the batch does not ask for more.
#[test]
fn an_inner_archive_with_a_frozen_part_stays() {
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &["a".into(), "b".into()]))
        .with("a", node("a", Some("inner"), &[]))
        .with("b", json!({ "id": "b", "frozen": true, "references": { "container": ["inner"] } }));
    let out = plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.ops, vec![json!({ "op": "delete", "id": "a" })]);
    assert_eq!((out.kept, out.more), (1, false));
}

#[test]
fn a_circle_of_parts_is_refused() {
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &[ARCHIVE.into()]));
    let mut f = f;
    f.views.get_mut(ARCHIVE).unwrap()["references"]["container"] = json!(["inner"]);
    assert!(
        plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL)
            .unwrap_err()
            .contains("dms.container_chain")
    );
}
