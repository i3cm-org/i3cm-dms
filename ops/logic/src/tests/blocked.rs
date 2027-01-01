//! Deleting around live references ([`crate::blocked`]): failed reads on the way.

use serde_json::json;

use super::fake::Fake;
use crate::blocked::{among, guard, referrers};

fn doc(id: &str, parts: &[&str]) -> serde_json::Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": { "parts": parts } })
}

fn part(id: &str, whole: &str) -> serde_json::Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": { "container": [whole] } })
}

fn refer(f: &Fake, holder: &str, type_: &str, field: &str, target: &str) {
    f.referrers
        .borrow_mut()
        .push((holder.into(), type_.into(), field.into(), target.into()));
}

/// A record's link to a document whose read fails with another error than `object.not_found` is no
/// answer: the error ends the call (the kernel would end the order with `order.aborted` after a
/// failure in the database) instead of counting the document as referenced.
#[test]
fn a_failed_read_of_a_records_document_is_passed_on() {
    let mut f = Fake::default().with("d1", doc("d1", &[]));
    refer(&f, "r1", "dms:RenderRecord", "document", "d1");
    f.fail_get = vec!["d1".into()];
    let e = among(&f, &["d1".to_string()]).unwrap_err();
    assert_eq!(crate::error_id(&e).as_deref(), Some("kernel.unavailable"), "{e}");
    let e = guard(&f, vec![json!({ "op": "delete", "id": "d1" })]).unwrap_err();
    assert_eq!(crate::error_id(&e).as_deref(), Some("kernel.unavailable"), "{e}");
    let e = referrers(&f, &f, &["d1".to_string()]).unwrap_err();
    assert_eq!(crate::error_id(&e).as_deref(), Some("kernel.unavailable"), "{e}");
}

/// A document the carrier no longer finds is what it was: the record's link goes with it, and
/// nothing is left out.
#[test]
fn a_records_document_not_found_still_counts_as_gone() {
    let f = Fake::default().with("x", doc("x", &[]));
    refer(&f, "r1", "dms:RenderRecord", "document", "x");
    f.referrers
        .borrow_mut()
        .push(("r2".into(), "dms:RenderRecord".into(), "document".into(), "gone".into()));
    let out = among(&f, &["gone".to_string()]).unwrap();
    assert!(out.is_empty(), "{out:?}");
}

/// A whole above a referenced part that cannot be read for another reason than not found ends the
/// call with that error; one that is not found leaves the candidate unclear, as before.
#[test]
fn a_failed_read_on_the_way_up_is_passed_on() {
    let mut f = Fake::default().with("a1", doc("a1", &["p1"])).with("p1", part("p1", "a1"));
    refer(&f, "t1", "tasks:Task", "concerns", "p1");
    f.fail_get = vec!["p1".into()];
    let e = among(&f, &["a1".to_string()]).unwrap_err();
    assert_eq!(crate::error_id(&e).as_deref(), Some("kernel.unavailable"), "{e}");

    f.fail_get.clear();
    let out = among(&f, &["a1".to_string()]).unwrap();
    assert_eq!(out.items, vec!["a1".to_string()]);
}

/// A question the kernel refuses so that the order cannot go on (`order.retry`, `module.timeout`,
/// `internal`, …) ends the call with that error; any other refusal leaves the batch as it was.
#[test]
fn a_refused_question_that_aborts_the_order_is_passed_on() {
    let mut f = Fake::default().with("d1", doc("d1", &[]));
    for id in ["order.retry", "order.aborted", "module.timeout", "internal", "value.not_unique"] {
        f.refuse_blockers = Some(crate::error(id, "no", json!({ "sqlstate": "40P01" })));
        let e = among(&f, &["d1".to_string()]).unwrap_err();
        assert_eq!(crate::error_id(&e).as_deref(), Some(id), "{e}");
    }
    f.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    assert!(among(&f, &["d1".to_string()]).unwrap().is_empty());
    assert!(referrers(&f, &f, &["d1".to_string()]).unwrap().is_none());
}
