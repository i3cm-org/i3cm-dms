//! `assign` and `unassign`: documents assigned to an object of any type through `dms:Documents`.

use serde_json::{Value, json};

use super::fake::{Fake, atomically};
use crate::{assign, unassign};

/// An object of another module.
const T: &str = "case-1";
const DOC: &str = "doc-1";
const DOC2: &str = "doc-2";
const CASE: &str = "other:Case";

fn target(frozen: bool) -> Value {
    json!({ "id": T, "types": [{ "type": CASE, "implied": false }], "references": {}, "_version": 5, "frozen": frozen })
}

fn document(id: &str, frozen: bool) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": {}, "frozen": frozen })
}

/// The object carrying `dms:Documents` with `assigned`.
fn carrying(assigned: &[&str]) -> Value {
    json!({ "id": T, "types": [{ "type": CASE, "implied": false }, { "type": "dms:Documents", "implied": false }],
            "parts": [{ "type": "dms:Documents", "attributes": {} }],
            "references": { "assigned": assigned }, "_version": 9, "frozen": false })
}

/// A caller who reads the object as `view` and both documents, and may write `writes` on it.
fn caller(view: Value, writes: &[&str]) -> Fake {
    let mut f = Fake::default()
        .with(T, view)
        .with(DOC, document(DOC, false))
        .with(DOC2, document(DOC2, true));
    f.may_on = writes.iter().map(|t| (T.to_string(), format!("write@{t}"))).collect();
    f
}

/// The carrier: reads documents and `dms:Documents` only, so it sees the object once it carries the
/// type, as in the kernel.
fn carrier(object: Option<Value>, frozen_doc: bool) -> Fake {
    let mut f = Fake::default()
        .with(DOC, document(DOC, frozen_doc))
        .with(DOC2, document(DOC2, true));
    if let Some(v) = object {
        f.views.insert(T.into(), v);
    }
    f.reads = Some(vec!["dms:Document".into(), "dms:Documents".into()]);
    f.rights = Some(
        [
            "read@dms:Document",
            "read@dms:Documents",
            "create@dms:Documents",
            "write@dms:Documents",
            "delete@dms:Documents",
        ]
        .map(String::from)
        .to_vec(),
    );
    f
}

fn params(document: &str) -> Value {
    json!({ "id": T, "document": document })
}

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"].as_str().unwrap().to_string()
}

#[test]
fn assign_attaches_documents_and_links() {
    let c = caller(target(false), &[CASE]);
    let s = carrier(Some(target(false)), false);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out, json!({ "id": T, "document": DOC, "changed": true }));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [
            { "op": "attach", "id": T, "type": "dms:Documents", "values": {} },
            { "op": "link", "reference": "dms:Documents.assigned", "from": T, "to": DOC },
        ], "expectVersions": { T: 5 } })]
    );
    assert!(c.orders.borrow().is_empty(), "the caller writes nothing");
}

#[test]
fn assign_to_an_object_carrying_documents_only_links() {
    let c = caller(carrying(&[DOC2]), &[CASE]);
    let s = carrier(Some(carrying(&[DOC2])), false);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out["changed"], json!(true));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![
            json!({ "ops": [{ "op": "link", "reference": "dms:Documents.assigned", "from": T, "to": DOC }],
                     "expectVersions": { T: 9 } })
        ]
    );
}

#[test]
fn assign_twice_changes_nothing() {
    let c = caller(carrying(&[DOC]), &[CASE]);
    let s = carrier(Some(carrying(&[DOC])), false);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out, json!({ "id": T, "document": DOC, "changed": false }));
    assert!(s.orders.borrow().is_empty());
}

#[test]
fn assign_to_a_frozen_target_is_refused() {
    let c = caller(target(true), &[CASE]);
    let s = carrier(None, false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.target_frozen");
    assert!(e.contains("\"status\":409"), "{e}");
    assert!(s.orders.borrow().is_empty());
    // the same for ending an assignment
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.target_frozen");
}

#[test]
fn a_frozen_document_can_be_assigned() {
    let c = caller(target(false), &[CASE]);
    let s = carrier(Some(target(false)), true);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out["changed"], json!(true));
    let ops = s.ops();
    assert_eq!(
        ops[1],
        json!({ "op": "link", "reference": "dms:Documents.assigned", "from": T, "to": DOC })
    );
    // and DOC2, frozen for both identities
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC2))).unwrap();
    assert_eq!(out["changed"], json!(true));
}

#[test]
fn unassign_detaches_the_empty_facet() {
    let c = caller(carrying(&[DOC]), &[CASE]);
    let s = carrier(Some(carrying(&[DOC])), false);
    let out = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out, json!({ "id": T, "document": DOC, "changed": true }));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [
            { "op": "unlink", "id": T, "end": "assigned", "target": DOC },
            { "op": "detach", "id": T, "type": "dms:Documents" },
        ], "expectVersions": { T: 9 } })]
    );
}

#[test]
fn unassign_keeps_the_facet_with_documents_left() {
    let c = caller(carrying(&[DOC, DOC2]), &[CASE]);
    let s = carrier(Some(carrying(&[DOC, DOC2])), false);
    atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [{ "op": "unlink", "id": T, "end": "assigned", "target": DOC }], "expectVersions": { T: 9 } })]
    );
}

#[test]
fn unassign_of_a_document_not_assigned_changes_nothing() {
    for view in [target(false), carrying(&[DOC2])] {
        let c = caller(view.clone(), &[CASE]);
        let carried = crate::view::has_type(&view, "dms:Documents").then_some(view);
        let s = carrier(carried, false);
        let out = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
        assert_eq!(out, json!({ "id": T, "document": DOC, "changed": false }));
        assert!(s.orders.borrow().is_empty());
    }
}

#[test]
fn assign_needs_write_on_the_target() {
    // a reader of the object
    let c = caller(target(false), &[]);
    let s = carrier(None, false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    // write on every explicit type the caller sees
    let two = json!({ "id": T, "types": [{ "type": CASE }, { "type": "other:Extra" }], "_version": 5 });
    let c = caller(two.clone(), &[CASE]);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let c = caller(two, &[CASE, "other:Extra"]);
    let s = carrier(None, false);
    atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    // `dms:Documents` itself and implied types do not count
    let mut v = carrying(&[DOC2]);
    v["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "other:Implied", "implied": true }));
    let c = caller(v, &[CASE]);
    let s = carrier(Some(carrying(&[DOC2])), false);
    atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    // an object the caller cannot read is unknown
    let mut c = caller(target(false), &[CASE]);
    c.views.remove(T);
    let s = carrier(None, false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_target");
    assert!(e.contains("\"status\":404"), "{e}");
    assert!(s.orders.borrow().is_empty());
}

#[test]
fn assign_needs_read_on_a_document() {
    let mut c = caller(target(false), &[CASE]);
    c.views.remove(DOC);
    let s = carrier(None, false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_document");
    assert!(e.contains("\"status\":404"), "{e}");
    // an object the caller reads that is no document
    let c = caller(target(false), &[CASE]).with("x", json!({ "id": "x", "types": [{ "type": CASE }] }));
    let e = atomically(&[&c, &s], || assign(&c, &s, &params("x"))).unwrap_err();
    assert_eq!(error_id(&e), "dms.not_a_document");
    // the object itself
    let e = atomically(&[&c, &s], || assign(&c, &s, &json!({ "id": T, "document": T }))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_params");
    let e = atomically(&[&c, &s], || assign(&c, &s, &json!({ "id": T }))).unwrap_err();
    assert!(e.contains("\"param\":\"document\""), "{e}");
    assert!(s.orders.borrow().is_empty());
}

/// Two calls at once: the order is bound to the version read, so the later one fails as a whole
/// and is repeated; nothing of it is written.
#[test]
fn assign_bound_to_the_version_read_fails_cleanly() {
    let c = caller(carrying(&[DOC2]), &[CASE]);
    let mut s = carrier(Some(carrying(&[DOC2])), false);
    s.fail_orders = Some(r#"{"error_id":"version.changed","description":"changed","params":{},"status":409}"#.into());
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "version.changed");
    assert!(s.orders.borrow().is_empty(), "the call is taken back");
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC2))).unwrap_err();
    assert_eq!(error_id(&e), "version.changed");
}

/// The carrier holds every right the two operations use on `dms:Documents`, and readers read it.
#[test]
fn profiles_carry_the_rights_on_documents() {
    let flat = super::module_flat();
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(keeper.contains(r#"{ sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:Documents"], room: "root" }"#));
    let reader = &flat[flat.find(r#"name: "reader""#).unwrap()..flat.find(r#"name: "clerk""#).unwrap()];
    assert!(reader.contains(r#"{ sign: "+", art: ["read"], types: ["dms:Documents"], room: "root" }"#));
    for op in ["assign", "unassign"] {
        assert!(flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["system"] }}"#)), "{op}");
        assert!(
            include_str!("../../../component/src/lib.rs").contains(&format!("\"{op}\" =>")),
            "{op}"
        );
    }
    let types = super::flat_of(include_str!("../../../../i3cm/types/documents.ts"));
    assert!(types.contains(r#"@ns("dms") export class Documents { assigned!: Ref<Document, "assignedTo">[]; }"#));
}
