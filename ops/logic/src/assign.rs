//! Documents assigned to an object from outside: `assign {id, document}` and
//! `unassign {id, document}`.
//!
//! A document names the objects it concerns in its own datum `concerns`; a frozen document keeps
//! that list as it was frozen. To assign a document to an object later, frozen or not, the link is
//! held by the object instead: the type `dms:Documents`, attached to any object, holds the
//! documents assigned to it at `assigned` (their opposite end `assignedTo`). Linking there needs
//! the right to write the object and to read the document, so it also works for a frozen document.
//!
//! `dms` knows only `dms:Documents`. A field for documents that another module declares on its own
//! type is that module's business: `dms` neither reads nor writes it.
//!
//! The caller's rights are checked first, in the caller's identity: the caller reads the object
//! (otherwise `dms.bad_target`) and may write each explicit type of it the caller sees, apart from
//! `dms:Documents` itself (otherwise `rights.denied`); the object is not frozen (otherwise
//! `dms.target_frozen`); the caller reads the document (otherwise `dms.bad_document`), and it is a
//! document (otherwise `dms.not_a_document`). Then the carrier `system` attaches `dms:Documents`
//! when the object does not carry it yet and links the document; `unassign` ends the link and
//! detaches `dms:Documents` when no document is left. Each write is one order bound to the
//! object's version as read (`expectVersions`): two calls on one object at once do not both pass,
//! the second fails with `version.changed` (or `rights.denied` while the carrier cannot read the
//! object yet, as before the first attach) and is repeated as it stands.
//!
//! An assignment does not keep the document from being deleted: deleting a document ends its links
//! at both ends, and the object gets a new version. Only a frozen object keeps its documents, as
//! the kernel refuses to delete an object a frozen object points to through a datum end.

use serde_json::{Value, json};

use crate::view::{all_ends, has_type, is_document, is_frozen};
use crate::{DOCUMENTS, END_ASSIGNED, Host, LINK_DOCUMENTS_ASSIGNED, bad_param, error, required};

/// What a call of `assign` or `unassign` is about, checked.
struct Request {
    id: String,
    document: String,
    /// The object as the carrier reads it when it carries `dms:Documents`, else as the caller reads
    /// it: the version the write is bound to.
    view: Value,
    /// The object carries `dms:Documents`.
    attached: bool,
    /// The documents assigned so far.
    assigned: Vec<String>,
}

/// `assign {id, document} -> {id, document, changed}`: the carrier links the document at
/// `assigned` of the object, attaching `dms:Documents` first when the object does not carry it.
/// `changed` is `false` when the document was assigned already (nothing is written).
pub fn assign(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let r = check(caller, system, params)?;
    if r.assigned.contains(&r.document) {
        return Ok(answer(&r, false));
    }
    let mut ops = vec![];
    if !r.attached {
        ops.push(json!({ "op": "attach", "id": r.id, "type": DOCUMENTS, "values": {} }));
    }
    ops.push(json!({ "op": "link", "reference": LINK_DOCUMENTS_ASSIGNED, "from": r.id, "to": r.document }));
    system.order(&bound(&r, ops))?;
    Ok(answer(&r, true))
}

/// `unassign {id, document} -> {id, document, changed}`: the carrier ends the link at `assigned`
/// and detaches `dms:Documents` when no document is left. `changed` is `false` when the document
/// was not assigned (nothing is written).
pub fn unassign(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let r = check(caller, system, params)?;
    if !r.assigned.contains(&r.document) {
        return Ok(answer(&r, false));
    }
    let mut ops = vec![json!({ "op": "unlink", "id": r.id, "end": END_ASSIGNED, "target": r.document })];
    if r.assigned.iter().all(|d| *d == r.document) {
        ops.push(json!({ "op": "detach", "id": r.id, "type": DOCUMENTS }));
    }
    system.order(&bound(&r, ops))?;
    Ok(answer(&r, true))
}

fn answer(r: &Request, changed: bool) -> Value {
    json!({ "id": r.id, "document": r.document, "changed": changed })
}

/// The ops bound to the version of the object read.
fn bound(r: &Request, ops: Vec<Value>) -> Value {
    match r.view.get("_version").filter(|v| v.is_number()) {
        Some(v) => json!({ "ops": ops, "expectVersions": { r.id.as_str(): v } }),
        None => Value::Array(ops),
    }
}

/// The checks shared by both operations, in the order of the module docs.
fn check(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Request, String> {
    let id = required(params, "id", "give the id of the object to assign the document to")?.to_string();
    let document = required(params, "document", "give the id of the document")?.to_string();
    if id == document {
        return Err(bad_param(
            "document",
            "a document is not assigned to itself",
            "give the id of another object as id",
        ));
    }
    // the object, in the caller's identity
    let target = match caller.get(&id) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Err(bad_target(&id)),
        Err(e) => return Err(e),
    };
    if !may_write(caller, &id, &target)? {
        return Err(error(
            "rights.denied",
            "assigning documents to an object needs the right to write it",
            json!({ "id": id, "hint": "use an account that may write the object" }),
        ));
    }
    if is_frozen(&target) {
        return Err(error(
            "dms.target_frozen",
            "the object is frozen; its documents stay as they are",
            json!({ "id": id, "hint": "assign documents to an object that is not frozen" }),
        ));
    }
    // the document: read by the caller, a document as the carrier reads it
    match caller.get(&document) {
        Ok(_) => {}
        Err(e) if crate::is_not_found(&e) => return Err(bad_document(&document)),
        Err(e) => return Err(e),
    }
    let doc = match system.get(&document) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Err(not_a_document(&document)),
        Err(e) => return Err(e),
    };
    if !is_document(&doc) {
        return Err(not_a_document(&document));
    }
    // the carrier reads the object once it carries `dms:Documents`, and only then
    let carried = match system.get(&id) {
        Ok(v) if has_type(&v, DOCUMENTS) => Some(v),
        Ok(_) => None,
        Err(e) if crate::is_not_found(&e) => None,
        Err(e) => return Err(e),
    };
    Ok(match carried {
        Some(v) => Request {
            assigned: all_ends(system, &id, &v, END_ASSIGNED)?,
            id,
            document,
            view: v,
            attached: true,
        },
        None => Request {
            id,
            document,
            view: target,
            attached: false,
            assigned: vec![],
        },
    })
}

/// Whether the caller may write the object: `write` on each explicit type of it the caller sees,
/// apart from `dms:Documents`, which the module writes; at least one such type.
fn may_write(caller: &dyn Host, id: &str, view: &Value) -> Result<bool, String> {
    let types: Vec<&str> = view
        .get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| !t.get("implied").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|t| t.get("type").and_then(Value::as_str))
        .filter(|t| *t != DOCUMENTS)
        .collect();
    if types.is_empty() {
        return Ok(false);
    }
    for t in types {
        if !caller.may(id, &format!("write@{t}"))? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn bad_target(id: &str) -> String {
    error(
        "dms.bad_target",
        "no object under this id",
        json!({ "id": id, "hint": "give the id of an object you can read" }),
    )
}

fn bad_document(id: &str) -> String {
    error(
        "dms.bad_document",
        "no document under this id",
        json!({ "document": id, "hint": "give the id of a document you can read" }),
    )
}

fn not_a_document(id: &str) -> String {
    error(
        "dms.not_a_document",
        "only documents are assigned",
        json!({ "document": id, "hint": "give the id of a document" }),
    )
}
