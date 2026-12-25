//! `assign`, `unassign` and `assigned`: documents assigned to an object of any type through
//! `dms:Documents`.

use serde_json::{Value, json};

use super::fake::{Fake, atomically};
use crate::{assign, assigned, on_document_deleted, unassign};

/// An object of another module.
const T: &str = "case-1";
const DOC: &str = "doc-1";
const DOC2: &str = "doc-2";
const DOC3: &str = "doc-3";
const CASE: &str = "other:Case";
const SECRET: &str = "other:Secret";
/// The version the caller reads; the carrier reads [`CARRIER_VERSION`]. Different so that the
/// tests show which one an order is bound to.
const CALLER_VERSION: i64 = 5;
const CARRIER_VERSION: i64 = 9;

fn changed_error(id: &str) -> String {
    json!({ "error_id": id, "description": "x", "params": { "id": T, "objects": [{ "id": T, "object": { "secret": 1 } }] }, "status": 409 })
        .to_string()
}

/// The object as the caller reads it: `types` besides `other:Case`.
fn target(frozen: bool, more: &[&str]) -> Value {
    let mut types = vec![json!({ "type": CASE, "implied": false })];
    types.extend(more.iter().map(|t| json!({ "type": t, "implied": false })));
    json!({ "id": T, "types": types, "references": {}, "_version": CALLER_VERSION, "frozen": frozen })
}

fn document(id: &str, frozen: bool) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": {}, "frozen": frozen })
}

/// The object carrying `dms:Documents` with `assigned`, as the carrier reads it.
fn carrying(assigned: &[&str]) -> Value {
    json!({ "id": T, "types": [{ "type": CASE, "implied": false }, { "type": "dms:Documents", "implied": false }],
            "parts": [{ "type": "dms:Documents", "attributes": {} }],
            "references": { "assignedDocuments": assigned }, "_version": CARRIER_VERSION, "frozen": false })
}

/// A caller who reads the object as `view`, the documents, and may write `writes` on it. It reads
/// no `dms:Documents` (no profile of people names it).
fn caller(view: Value, writes: &[&str]) -> Fake {
    let mut f = Fake::default()
        .with(T, view)
        .with(DOC, document(DOC, false))
        .with(DOC2, document(DOC2, true))
        .with(DOC3, document(DOC3, false));
    f.may_on = writes.iter().map(|t| (T.to_string(), format!("write@{t}"))).collect();
    f
}

/// A caller whose `get` hides `other:Secret`, which the object carries: `may(id, "write")` still
/// asks for it, as the kernel does.
fn caller_without_secret(view: Value, writes: &[&str]) -> Fake {
    let mut f = caller(view, writes);
    f.reads = Some(vec![CASE.into(), "dms:Document".into(), "dms:Documents".into()]);
    f
}

/// The object as the carrier reads it: every type the caller's `view` shows and those of `more`,
/// with the carrier's version.
fn seen(view: &Value, more: &[&str]) -> Value {
    let mut v = view.clone();
    v["_version"] = json!(CARRIER_VERSION);
    for t in more {
        v["types"].as_array_mut().unwrap().push(json!({ "type": t, "implied": false }));
    }
    v
}

/// The carrier `facets`: reads every type (the kernel's read-first rule holds for it), so it sees
/// the object whatever it carries.
fn carrier(object: Value, frozen_doc: bool) -> Fake {
    let mut f = Fake::default()
        .with(DOC, document(DOC, frozen_doc))
        .with(DOC2, document(DOC2, true))
        .with(DOC3, document(DOC3, false));
    f.views.insert(T.into(), object);
    f.reads = Some(vec!["*".into()]);
    f.read_first = true;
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
    json!({ "object": T, "documents": [document] })
}

fn error_id(e: &str) -> String {
    serde_json::from_str::<Value>(e).unwrap()["error_id"].as_str().unwrap().to_string()
}

#[test]
fn assign_attaches_documents_and_links() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out, json!({ "object": T, "changed": [DOC], "unchanged": [] }));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [
            { "op": "attach", "id": T, "type": "dms:Documents", "values": {} },
            { "op": "link", "reference": "dms:Documents.assignedDocuments", "from": T, "to": DOC },
        ], "expectVersions": { T: CARRIER_VERSION } })]
    );
    assert!(c.orders.borrow().is_empty(), "the caller writes nothing");
}

#[test]
fn assign_to_an_object_carrying_documents_only_links() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(carrying(&[DOC2]), false);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out["changed"], json!([DOC]));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![
            json!({ "ops": [{ "op": "link", "reference": "dms:Documents.assignedDocuments", "from": T, "to": DOC }],
                     "expectVersions": { T: CARRIER_VERSION } })
        ]
    );
}

#[test]
fn assign_twice_changes_nothing() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(carrying(&[DOC]), false);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out, json!({ "object": T, "changed": [], "unchanged": [DOC] }));
    assert!(s.orders.borrow().is_empty());
}

#[test]
fn assign_to_a_frozen_target_is_refused() {
    let c = caller(target(true, &[]), &[CASE]);
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.target_frozen");
    assert!(e.contains("\"status\":409"), "{e}");
    assert!(s.orders.borrow().is_empty());
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.target_frozen");
}

/// A frozen document is linked at the object like any other: the link is a datum of the object,
/// and the document is not written.
#[test]
fn a_frozen_document_is_linked_at_the_object_without_writing_it() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(seen(&target(false, &[]), &[]), true);
    atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    let ops = s.ops();
    assert_eq!(
        ops[1],
        json!({ "op": "link", "reference": "dms:Documents.assignedDocuments", "from": T, "to": DOC })
    );
    assert!(ops.iter().all(|o| o["id"] != DOC), "{ops:?}");
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC2))).unwrap();
    assert_eq!(out["changed"], json!([DOC2]));
}

#[test]
fn unassign_detaches_the_empty_facet() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(carrying(&[DOC]), false);
    let out = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out, json!({ "object": T, "changed": [DOC], "unchanged": [] }));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [
            { "op": "unlink", "id": T, "end": "assignedDocuments", "target": DOC },
            { "op": "detach", "id": T, "type": "dms:Documents" },
        ], "expectVersions": { T: CARRIER_VERSION } })]
    );
}

#[test]
fn unassign_keeps_the_facet_with_documents_left() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(carrying(&[DOC, DOC2]), false);
    atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(
        s.orders.borrow().clone(),
        vec![
            json!({ "ops": [{ "op": "unlink", "id": T, "end": "assignedDocuments", "target": DOC }], "expectVersions": { T: CARRIER_VERSION } })
        ]
    );
}

/// The object view lists fewer documents than the end holds (it lists at most 100, and only those
/// the reader reads): the module counts at the end and keeps the type.
#[test]
fn unassign_counts_at_the_end_not_in_the_view() {
    let c = caller(target(false, &[]), &[CASE]);
    let mut s = carrier(carrying(&[DOC]), false);
    s.ends_of
        .insert((T.into(), "assignedDocuments".into()), vec![DOC.into(), DOC3.into()]);
    atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(
        s.ops(),
        vec![json!({ "op": "unlink", "id": T, "end": "assignedDocuments", "target": DOC })]
    );
    // and a document found only at the end counts as assigned
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC3))).unwrap();
    assert_eq!(out["changed"], json!([]));
}

#[test]
fn unassign_of_a_document_not_assigned_changes_nothing() {
    for carried in [seen(&target(false, &[]), &[]), carrying(&[DOC2])] {
        let c = caller(target(false, &[]), &[CASE]);
        let s = carrier(carried, false);
        let out = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap();
        assert_eq!(out, json!({ "object": T, "changed": [], "unchanged": [DOC] }));
        assert!(s.orders.borrow().is_empty());
    }
}

#[test]
fn assign_needs_write_on_the_target() {
    // a reader of the object
    let c = caller(target(false, &[]), &[]);
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    // write on every explicit type
    let c = caller(target(false, &["other:Extra"]), &[CASE]);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let c = caller(target(false, &["other:Extra"]), &[CASE, "other:Extra"]);
    atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    // implied types do not count once the object carries the type
    let mut v = target(false, &[]);
    v["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "other:Implied", "implied": true }));
    let c = caller(v, &[CASE]);
    let s = carrier(carrying(&[DOC2]), false);
    atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    // an object the caller cannot read is unknown
    let mut c = caller(target(false, &[]), &[CASE]);
    c.views.remove(T);
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_target");
    assert!(e.contains("\"status\":404"), "{e}");
    assert!(s.orders.borrow().is_empty());
}

/// A type of the object the caller cannot read: before the attach `may(id, "write")` asks for it,
/// so a caller who cannot write it is refused. Once the object carries `dms:Documents`, the module
/// asks `write` on every other explicit type as the carrier reads them, so the hidden type is asked
/// as well.
#[test]
fn a_type_the_caller_cannot_read() {
    let view = target(false, &[SECRET]);
    let c = caller_without_secret(view.clone(), &[CASE]);
    let s = carrier(seen(&view, &[]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let c = caller_without_secret(view.clone(), &[CASE, SECRET]);
    atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    // attached: the hidden type is asked too
    let mut with_secret = carrying(&[DOC2]);
    with_secret["types"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": SECRET, "implied": false }));
    let c = caller_without_secret(view.clone(), &[CASE]);
    let s = carrier(with_secret.clone(), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    assert!(s.orders.borrow().is_empty());
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC2))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let c = caller_without_secret(view, &[CASE, SECRET]);
    let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
    assert_eq!(out["changed"], json!([DOC]));
}

/// A caller who sees no type of the object but `dms:Documents` is refused: no type is left to ask.
#[test]
fn only_documents_visible_is_no_right_to_write() {
    let v = json!({ "id": T, "types": [{ "type": "dms:Documents", "implied": false }], "_version": CALLER_VERSION });
    let c = caller(v, &[]);
    let s = carrier(carrying(&[DOC2]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
}

/// Objects of the kernel's own structure take no documents; persons and companies of the base are
/// business objects and do.
#[test]
fn structural_objects_are_no_targets() {
    for t in [
        "base:Room",
        "base:Group",
        "base:PersonAccount",
        "base:Assignment",
        "base:Delegation",
        "base:TenantSettings",
    ] {
        let v = json!({ "id": T, "types": [{ "type": t }], "_version": CALLER_VERSION });
        let c = caller(v, &[t]);
        let s = carrier(seen(&target(false, &[]), &[]), false);
        let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
        assert_eq!(error_id(&e), "dms.bad_target", "{t}");
    }
    // a module's settings: a subtype whose base part shows in `parts`
    let v = json!({ "id": T, "types": [{ "type": "other:Settings" }], "parts": [{ "type": "base:PersonSettings", "attributes": {} }],
                    "_version": CALLER_VERSION });
    let c = caller(v, &["other:Settings"]);
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_target");
    // a structural part the caller cannot read, but the carrier does
    let c = caller(target(false, &[]), &[CASE]);
    let mut v = seen(&target(false, &[]), &[]);
    v["parts"] = json!([{ "type": "base:PersonSettings", "attributes": {} }]);
    let s = carrier(v, false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_target");
    assert!(s.orders.borrow().is_empty());
    // the kernel's own refusals of the attach, should the type not show
    for kernel in [
        "assignment.fixed",
        "object.fixed_room",
        "personal.type_not_allowed",
        "park.type_not_allowed",
        "base.managed",
    ] {
        let c = caller(target(false, &[]), &[CASE]);
        let mut s = carrier(seen(&target(false, &[]), &[]), false);
        s.fail_orders = Some(changed_error(kernel));
        let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
        assert_eq!(error_id(&e), "dms.bad_target", "{kernel}");
    }
}

#[test]
fn a_person_or_company_of_the_base_takes_documents() {
    for t in ["base:Person", "base:Company"] {
        let v = json!({ "id": T, "types": [{ "type": t, "implied": false }], "_version": CALLER_VERSION });
        let c = caller(v, &[t]);
        let s = carrier(seen(&target(false, &[]), &[]), false);
        let out = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap();
        assert_eq!(out["changed"], json!([DOC]), "{t}");
        assert_eq!(s.ops()[0]["op"], "attach");
    }
}

#[test]
fn assign_needs_read_on_a_document() {
    let mut c = caller(target(false, &[]), &[CASE]);
    c.views.remove(DOC);
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_document");
    assert!(e.contains("\"status\":404"), "{e}");
    let c = caller(target(false, &[]), &[CASE]).with("x", json!({ "id": "x", "types": [{ "type": CASE }] }));
    let e = atomically(&[&c, &s], || assign(&c, &s, &params("x"))).unwrap_err();
    assert_eq!(error_id(&e), "dms.not_a_document");
    let e = atomically(&[&c, &s], || assign(&c, &s, &json!({ "object": T, "documents": [T] }))).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_params");
    let e = atomically(&[&c, &s], || assign(&c, &s, &json!({ "object": T }))).unwrap_err();
    assert!(e.contains("\"param\":\"documents\""), "{e}");
    assert!(s.orders.borrow().is_empty());
}

/// Two calls at once on an object that carries the type: the order is bound to the version the
/// carrier read, the later call fails as a whole with `version.changed`, without the object states
/// the carrier read.
#[test]
fn assign_bound_to_the_version_read_fails_cleanly() {
    let c = caller(target(false, &[]), &[CASE]);
    let mut s = carrier(carrying(&[DOC2]), false);
    s.fail_orders = Some(changed_error("version.changed"));
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "version.changed");
    assert!(!e.contains("objects") && !e.contains("secret"), "{e}");
    assert!(s.orders.borrow().is_empty(), "the call is taken back");
    let e = atomically(&[&c, &s], || unassign(&c, &s, &params(DOC2))).unwrap_err();
    assert_eq!(error_id(&e), "version.changed");
}

/// The carrier reads the object before the attach as well: a lock or a change meanwhile is the
/// kernel's own error, without the object states the carrier read.
#[test]
fn a_refused_carrier_order_before_the_attach_passes_the_kernels_error() {
    for kernel in ["lock.held", "version.changed"] {
        let c = caller(target(false, &[]), &[CASE]);
        let mut s = carrier(seen(&target(false, &[]), &[]), false);
        s.fail_orders = Some(changed_error(kernel));
        let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
        assert_eq!(error_id(&e), kernel);
        assert!(!e.contains("objects") && !e.contains("secret"), "{e}");
    }
    // once the object carries the type, the kernel's error passes
    let c = caller(target(false, &[]), &[CASE]);
    let mut s = carrier(carrying(&[DOC2]), false);
    s.fail_orders = Some(changed_error("lock.held"));
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "lock.held");
}

/// An object read without a version is not written unbound.
#[test]
fn no_version_no_write() {
    let mut v = seen(&target(false, &[]), &[]);
    v.as_object_mut().unwrap().remove("_version");
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(v, false);
    let e = atomically(&[&c, &s], || assign(&c, &s, &params(DOC))).unwrap_err();
    assert_eq!(error_id(&e), "dms.no_version");
    assert!(s.orders.borrow().is_empty());
}

/// `assigned` lists the documents the caller reads by id and counts the others.
#[test]
fn assigned_lists_what_the_caller_reads() {
    let mut c = caller(target(false, &[]), &[]);
    c.views.remove(DOC3);
    let s = carrier(carrying(&[DOC, DOC2, DOC3]), false);
    let out = assigned(&c, &s, &json!({ "object": T })).unwrap();
    assert_eq!(
        out,
        json!({ "object": T, "documents": [DOC, DOC2], "moreHidden": true, "next": 100 })
    );
    let out = assigned(&c, &s, &json!({ "object": T, "offset": 100 })).unwrap();
    assert_eq!(out, json!({ "object": T, "documents": [], "moreHidden": false }));
    // an object without the type
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let out = assigned(&c, &s, &json!({ "object": T })).unwrap();
    assert_eq!(out, json!({ "object": T, "documents": [], "moreHidden": false }));
    // an object the caller cannot read
    c.views.remove(T);
    let e = assigned(&c, &s, &json!({ "object": T })).unwrap_err();
    assert_eq!(error_id(&e), "dms.bad_target");
    let e = assigned(&c, &s, &json!({ "object": T, "offset": -1 })).unwrap_err();
    assert!(e.contains("\"param\":\"offset\""), "{e}");
    assert!(s.orders.borrow().is_empty());
}

/// Only the carrier `facets` holds rights on `dms:Documents` (it reads every type); no profile of
/// people names it.
#[test]
fn profiles_carry_the_rights_on_documents() {
    let flat = super::module_flat();
    let facet_keeper = &flat[flat.find(r#"name: "facetKeeper""#).unwrap()..flat.find("export const carriers").unwrap()];
    assert!(facet_keeper.contains(r#"{ sign: "+", art: ["create", "write", "delete"], types: ["dms:Documents"], room: "root" }"#));
    assert!(facet_keeper.contains(r#"{ sign: "+", art: ["read"], types: ["*"], room: "root" }"#));
    assert_eq!(
        flat.matches(r#""dms:Documents"]"#).count(),
        1,
        "only facetKeeper names dms:Documents"
    );
    assert!(flat.contains(r#"{ name: "onDocumentDeleted", impersonates: ["facets"], hookOnly: true }"#));
    assert!(flat.contains(r#"{ type: "dms:Document", on: "delete", phase: "after", op: "onDocumentDeleted" }"#));
    assert!(flat.contains(r#"{ name: "onGone", impersonates: ["system", "facets"], hookOnly: true }"#));
    for op in ["assign", "unassign", "assigned", "onDocumentDeleted"] {
        assert!(
            op == "onDocumentDeleted" || flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["facets"] }}"#)),
            "{op}"
        );
        assert!(
            include_str!("../../../component/src/lib.rs").contains(&format!("\"{op}\" =>")),
            "{op}"
        );
    }
    let types = super::flat_of(include_str!("../../../../i3cm/types/documents.ts"));
    assert!(types.contains(r#"@ns("dms") export class Documents { assignedDocuments!: Ref<Document, "assignedTo">[]; }"#));
}

/// Several documents in one call, one order: those assigned already are named as unchanged.
#[test]
fn several_documents_in_one_order() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(carrying(&[DOC2]), false);
    let out = atomically(&[&c, &s], || {
        assign(&c, &s, &json!({ "object": T, "documents": [DOC, DOC2, DOC3] }))
    })
    .unwrap();
    assert_eq!(out, json!({ "object": T, "changed": [DOC, DOC3], "unchanged": [DOC2] }));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [
            { "op": "link", "reference": "dms:Documents.assignedDocuments", "from": T, "to": DOC },
            { "op": "link", "reference": "dms:Documents.assignedDocuments", "from": T, "to": DOC3 },
        ], "expectVersions": { T: CARRIER_VERSION } })]
    );
    // ending all of them detaches the type
    let s = carrier(carrying(&[DOC, DOC2]), false);
    let out = atomically(&[&c, &s], || {
        unassign(&c, &s, &json!({ "object": T, "documents": [DOC, DOC2, DOC3] }))
    })
    .unwrap();
    assert_eq!(out, json!({ "object": T, "changed": [DOC, DOC2], "unchanged": [DOC3] }));
    assert_eq!(
        s.ops().last().unwrap(),
        &json!({ "op": "detach", "id": T, "type": "dms:Documents" })
    );
    // an empty list, a list that is not one, too many
    for bad in [json!([]), json!(DOC), json!((0..101).map(|i| format!("d{i}")).collect::<Vec<_>>())] {
        let e = atomically(&[&c, &s], || assign(&c, &s, &json!({ "object": T, "documents": bad }))).unwrap_err();
        assert!(e.contains("\"param\":\"documents\""), "{e}");
    }
}

/// A deleted document: the hook asks as `facets` what still points at it, ends each assignment in
/// the same order and asks again until none is named; `dms:Documents` stays attached, empty.
#[test]
fn a_deleted_document_lets_go_of_its_assignments() {
    let mut s = carrier(carrying(&[DOC]), false);
    s.views.insert(
        "case-2".into(),
        json!({ "id": "case-2", "types": [{ "type": CASE }, { "type": "dms:Documents" }],
                "references": { "assignedDocuments": [DOC, DOC2] }, "_version": 1 }),
    );
    s.deleted_by_orders.borrow_mut().insert(DOC.into());
    s.referrers.borrow_mut().extend([
        (
            T.to_string(),
            "dms:Documents".to_string(),
            "assignedDocuments".to_string(),
            DOC.to_string(),
        ),
        (
            "case-2".to_string(),
            "dms:Documents".to_string(),
            "assignedDocuments".to_string(),
            DOC.to_string(),
        ),
        (
            "task-1".to_string(),
            "tasks:Task".to_string(),
            "concerns".to_string(),
            DOC.to_string(),
        ),
    ]);
    let out = on_document_deleted(&s, &json!({ "id": DOC, "on": "delete", "phase": "after" })).unwrap();
    assert_eq!(out, json!({ "unassigned": 2 }));
    assert_eq!(
        s.ops(),
        vec![
            json!({ "op": "unlink", "id": T, "end": "assignedDocuments", "target": DOC }),
            json!({ "op": "unlink", "id": "case-2", "end": "assignedDocuments", "target": DOC }),
        ]
    );
    assert_eq!(s.blockers_asked.borrow().len(), 2, "once more after the unlinks");
    // nothing assigned: one question, nothing written
    let s = carrier(carrying(&[]), false);
    let out = on_document_deleted(&s, &json!({ "id": DOC })).unwrap();
    assert_eq!(out, json!({ "unassigned": 0 }));
    assert!(s.orders.borrow().is_empty());
    // a refused question ends nothing: the kernel decides
    let mut s = carrier(carrying(&[DOC]), false);
    s.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    assert_eq!(on_document_deleted(&s, &json!({ "id": DOC })).unwrap(), json!({ "unassigned": 0 }));
    assert!(s.orders.borrow().is_empty());
}

/// The module's own batches keep an assigned document and report it, rather than taking it away
/// from the object someone assigned it to.
#[test]
fn the_modules_batches_keep_an_assigned_document() {
    let s = carrier(carrying(&[DOC]), false);
    s.referrers.borrow_mut().push((
        T.to_string(),
        "dms:Documents".to_string(),
        "assignedDocuments".to_string(),
        DOC.to_string(),
    ));
    let (ops, left) = crate::blocked::guard(&s, vec![json!({ "op": "delete", "id": DOC })]);
    assert_eq!(left.items, vec![DOC.to_string()]);
    assert!(ops.is_empty(), "{ops:?}");
}

/// A blocker without the deleted document as its target is not taken for one of its assignments;
/// each round is a question of the call's budget.
#[test]
fn only_assignments_of_the_deleted_document_end() {
    let s = carrier(carrying(&[DOC]), false);
    s.deleted_by_orders.borrow_mut().insert(DOC.into());
    s.referrers.borrow_mut().push((
        T.to_string(),
        "dms:Documents".to_string(),
        "assignedDocuments".to_string(),
        DOC2.to_string(),
    ));
    assert_eq!(on_document_deleted(&s, &json!({ "id": DOC })).unwrap(), json!({ "unassigned": 0 }));
    assert!(s.orders.borrow().is_empty());
    let s = carrier(carrying(&[DOC]), false);
    s.deleted_by_orders.borrow_mut().insert(DOC.into());
    s.referrers.borrow_mut().push((
        T.to_string(),
        "dms:Documents".to_string(),
        "assignedDocuments".to_string(),
        DOC.to_string(),
    ));
    let left = crate::blocked::per_call(|| {
        on_document_deleted(&s, &json!({ "id": DOC })).unwrap();
        crate::blocked::left()
    });
    assert_eq!(left, Some(crate::blocked::QUESTIONS - 2));
}

/// `unassign` with `all`: every assignment at the object ends, without naming or reading the
/// documents.
#[test]
fn unassign_all_ends_every_assignment() {
    let c = caller(target(false, &[]), &[CASE]);
    let s = carrier(carrying(&[DOC, DOC2]), false);
    let out = atomically(&[&c, &s], || unassign(&c, &s, &json!({ "object": T, "all": true }))).unwrap();
    assert_eq!(out, json!({ "object": T, "ended": true }));
    assert_eq!(
        s.orders.borrow().clone(),
        vec![json!({ "ops": [
            { "op": "unlink", "id": T, "end": "assignedDocuments" },
            { "op": "detach", "id": T, "type": "dms:Documents" },
        ], "expectVersions": { T: CARRIER_VERSION } })]
    );
    // nothing attached: nothing to do
    let s = carrier(seen(&target(false, &[]), &[]), false);
    let out = atomically(&[&c, &s], || unassign(&c, &s, &json!({ "object": T, "all": true }))).unwrap();
    assert_eq!(out, json!({ "object": T, "ended": false }));
    assert!(s.orders.borrow().is_empty());
    // a writer is needed, and documents and all do not go together
    let r = caller(target(false, &[]), &[]);
    let s = carrier(carrying(&[DOC]), false);
    let e = atomically(&[&r, &s], || unassign(&r, &s, &json!({ "object": T, "all": true }))).unwrap_err();
    assert_eq!(error_id(&e), "rights.denied");
    let e = atomically(&[&c, &s], || {
        unassign(&c, &s, &json!({ "object": T, "all": true, "documents": [DOC] }))
    })
    .unwrap_err();
    assert!(e.contains("\"param\":\"documents\""), "{e}");
    let e = atomically(&[&c, &s], || unassign(&c, &s, &json!({ "object": T, "all": "yes" }))).unwrap_err();
    assert!(e.contains("\"param\":\"all\""), "{e}");
    assert!(s.orders.borrow().is_empty());
}

/// `onGone` (a part with content deleted with its whole) ends the assignments too.
#[test]
fn on_gone_ends_the_assignments_of_a_part() {
    let s = carrier(carrying(&[DOC]), false);
    s.deleted_by_orders.borrow_mut().insert(DOC.into());
    s.referrers.borrow_mut().push((
        T.to_string(),
        "dms:Documents".to_string(),
        "assignedDocuments".to_string(),
        DOC.to_string(),
    ));
    let system = Fake::default();
    let out = crate::gone::on_gone_with(&system, &s, &json!({ "id": DOC, "filter": "stored", "deleted": true })).unwrap();
    assert_eq!(out["unassigned"], 1, "{out}");
    assert_eq!(
        s.ops()[0],
        json!({ "op": "unlink", "id": T, "end": "assignedDocuments", "target": DOC })
    );
    // the view before the delete shows no assignment (the hook of a direct delete ended them): no
    // question
    let s = carrier(carrying(&[DOC]), false);
    let p = json!({ "id": DOC, "filter": "stored", "deleted": true, "old": { "id": DOC, "references": {} } });
    crate::gone::on_gone_with(&system, &s, &p).unwrap();
    assert!(s.blockers_asked.borrow().is_empty());
    // shown, or the end cut short: asked
    let p = json!({ "id": DOC, "filter": "stored", "deleted": true,
                    "old": { "id": DOC, "references": { "assignedTo": [T] } } });
    crate::gone::on_gone_with(&system, &s, &p).unwrap();
    assert_eq!(s.blockers_asked.borrow().len(), 1);
    let p = json!({ "id": DOC, "filter": "stored", "deleted": true,
                    "old": { "id": DOC, "references": {}, "referencesTruncated": ["assignedTo"] } });
    crate::gone::on_gone_with(&system, &s, &p).unwrap();
    assert_eq!(s.blockers_asked.borrow().len(), 2);
}
