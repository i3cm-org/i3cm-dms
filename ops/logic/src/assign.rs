//! Documents assigned to an object from outside: `assign {object, documents}`,
//! `unassign {object, documents}`, the reading operation `assigned {object, offset?}` and the hook
//! `onDocumentDeleted`.
//!
//! A document names the objects it concerns in its own datum `concerns`; a frozen document keeps
//! that list as it was frozen. To assign a document to an object later, frozen or not, the link is
//! held by the object instead: the type `dms:Documents`, attached to any object, holds the
//! documents assigned to it at `assignedDocuments` (their opposite end `assignedTo`). Only the
//! module's carrier `facets` writes the type, and no profile for people names it: the kernel lets
//! an identity read a whole object once it reads one part of it, and a right on `dms:Documents` at
//! the root room would let people read every object of the tenant that carries it. People read the
//! assignment through `assigned`.
//!
//! The carrier `facets` reads every type: the kernel lets only a reader of an object change its
//! types, and the object may be of any type. Its view of the object is therefore complete (every
//! explicit type, every document at `assignedDocuments` that is not hidden from it).
//!
//! `dms:Documents` is attached after the object was created, so it never counts for deleting or
//! freezing the object (the kernel asks `delete` or `freeze` on `*` or on a type the object carried
//! from its creation): an assignment keeps no one from deleting or freezing the object.
//!
//! `dms` knows only `dms:Documents`. A field for documents that another module declares on its own
//! type is that module's business: `dms` neither reads nor writes it.
//!
//! The caller's rights are checked first, in the caller's identity, in this order:
//!
//! 1. the caller reads the object, and it carries none of the kernel's structural types
//!    ([`STRUCTURAL`]: rooms, groups and memberships, accounts, delegations, assignments, module
//!    records, settings, credentials, hosts), as the caller or the carrier reads it; otherwise
//!    `dms.bad_target`. Persons and companies of the base are business objects and take documents;
//! 2. the caller may write the object (otherwise `rights.denied`): while it does not carry
//!    `dms:Documents`, `may(id, "write")`, which asks for every explicit type. Once it carries the
//!    type, that question would also ask for `dms:Documents`, which no person may write; the
//!    module then asks `write` on each other explicit type of the object, as the carrier reads
//!    them (also those the caller cannot read; at least one);
//! 3. the object is not frozen (otherwise `dms.target_frozen`, 409): a frozen object keeps its
//!    documents as they were;
//! 4. the caller reads each document (otherwise `dms.bad_document`), and it is a document
//!    (otherwise `dms.not_a_document`).
//!
//! Then the carrier attaches `dms:Documents` when the object does not carry it yet and links the
//! documents not assigned yet; `unassign` ends the links and detaches `dms:Documents` when the end
//! holds no other document (read page by page at the kernel's end, not from the object view, which
//! lists at most 100). Each write is one order bound to the object's version as the carrier read
//! it (`expectVersions`); the kernel's `version.changed` and `lock.held` pass through, without the
//! object states (`params.objects`) the carrier read.
//!
//! **Deleting an assigned document.** A live link protects its target: the kernel refuses an order
//! that deletes a document a live `dms:Documents` still points at (`object.referenced`). A delete
//! someone asks for ends the assignments in the same order ([`on_document_deleted`]): the hook
//! after the delete of a document (also of a subtype) asks the kernel as the carrier `facets` what
//! still points at the document (`blockers`), ends each assignment it names, and asks again, at
//! most [`UNASSIGN_ROUNDS`] rounds of up to 100; `onGone` does the same for a part with content
//! deleted with its whole, where its view of the document before the delete shows assignments.
//! `dms:Documents` stays attached, empty, at an object left without documents. Not covered:
//! assignments at objects hidden from the carrier, more than the rounds reach, and a part without
//! content deleted with its whole (no hook runs for it); a lock someone holds on an assigned object,
//! or a hook of its module that refuses the unlink, makes the delete fail. The kernel then refuses
//! as before, and an `unassign` first makes way.
//!
//! The module's own batches (parts of earlier content, images, records) are different: they keep
//! an assigned document and report it in `referenced` ([`crate::blocked`]), rather than taking a
//! document away from the object someone assigned it to.
//!
//! An object created with `dms:Documents` would carry it from its creation, and the type would
//! then count for deleting and freezing the object; only the carrier may create the type, and it
//! only attaches it to objects that exist. A frozen object keeps its link: its references do not
//! protect their target, and it shows the document as it was when it was frozen.
//!
//! **Known limit.** `dms:Documents` is an explicit type: the kernel asks the right on it to place or
//! remove the object and on a whole-object write check (`may(id, "write")`), and only the carrier
//! holds it. The feature waits for a kernel facet type that never counts there.

use serde_json::{Value, json};

use crate::view::{has_type, is_document, is_frozen};
use crate::{
    DOCUMENTS, END_ASSIGNED_DOCUMENTS, Host, LINK_ASSIGNED_DOCUMENTS, bad_param, error, error_id, id_list, is_not_found, required,
};

/// Ids read per call of `ends`.
const PAGE: u32 = 500;
/// Assigned documents `assigned` checks per call.
pub const ASSIGNED_PER_CALL: u32 = 100;
/// Documents per call of `assign` and `unassign`.
pub const DOCUMENTS_PER_CALL: usize = 100;

/// What a call of `assign` or `unassign` is about, checked.
struct Request {
    object: String,
    documents: Vec<String>,
    /// The object as the carrier reads it: the version the write is bound to.
    view: Value,
    /// The object carries `dms:Documents`.
    attached: bool,
    /// The documents assigned so far.
    assigned: Vec<String>,
}

/// `assign {object, documents} -> {object, changed, unchanged}`: the carrier links the documents
/// at `assignedDocuments` of the object, attaching `dms:Documents` first when the object does not
/// carry it. `changed` lists the documents linked now, `unchanged` those assigned already; nothing
/// is written when every document was assigned already.
pub fn assign(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let r = check(caller, facets, params)?;
    let (unchanged, changed): (Vec<String>, Vec<String>) = r.documents.iter().cloned().partition(|d| r.assigned.contains(d));
    if changed.is_empty() {
        return Ok(answer(&r, &changed, &unchanged));
    }
    let mut ops = vec![];
    if !r.attached {
        ops.push(json!({ "op": "attach", "id": r.object, "type": DOCUMENTS, "values": {} }));
    }
    for d in &changed {
        ops.push(json!({ "op": "link", "reference": LINK_ASSIGNED_DOCUMENTS, "from": r.object, "to": d }));
    }
    write(facets, &r, ops)?;
    Ok(answer(&r, &changed, &unchanged))
}

/// `unassign {object, documents} -> {object, changed, unchanged}`: the carrier ends the links at
/// `assignedDocuments` and detaches `dms:Documents` when no other document is left at the end.
/// `changed` lists the documents unassigned now, `unchanged` those that were not assigned; nothing
/// is written when none was.
///
/// `unassign {object, all: true} -> {object, ended}` ends every assignment at the object and
/// detaches `dms:Documents`, for a caller who may write the object; no read on the documents is
/// needed, and none is named. `ended` is `false` when the object carried no `dms:Documents`.
pub fn unassign(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    match params.get("all") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => {}
        Some(Value::Bool(true)) => return unassign_all(caller, facets, params),
        Some(_) => {
            return Err(bad_param(
                "all",
                "expected true or false",
                "pass all: true to end every assignment at the object",
            ));
        }
    }
    let r = check(caller, facets, params)?;
    let (changed, unchanged): (Vec<String>, Vec<String>) = r.documents.iter().cloned().partition(|d| r.assigned.contains(d));
    if changed.is_empty() {
        return Ok(answer(&r, &changed, &unchanged));
    }
    let mut ops: Vec<Value> = changed
        .iter()
        .map(|d| json!({ "op": "unlink", "id": r.object, "end": END_ASSIGNED_DOCUMENTS, "target": d }))
        .collect();
    if r.assigned.iter().all(|d| changed.contains(d)) {
        ops.push(json!({ "op": "detach", "id": r.object, "type": DOCUMENTS }));
    }
    write(facets, &r, ops)?;
    Ok(answer(&r, &changed, &unchanged))
}

/// `unassign` with `all: true`: the object's checks ([`check_object`]), then one order that ends the
/// end `assignedDocuments` and detaches the type.
fn unassign_all(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    if params.get("documents").is_some_and(|d| !d.is_null()) {
        return Err(bad_param(
            "documents",
            "give either documents or all",
            "leave documents out with all: true",
        ));
    }
    let object = required(params, "object", "give the id of the object")?.to_string();
    let view = check_object(caller, facets, &object)?;
    if !has_type(&view, DOCUMENTS) {
        return Ok(json!({ "object": object, "ended": false }));
    }
    let r = Request {
        object,
        documents: vec![],
        view,
        attached: true,
        assigned: vec![],
    };
    let ops = vec![
        json!({ "op": "unlink", "id": r.object, "end": END_ASSIGNED_DOCUMENTS }),
        json!({ "op": "detach", "id": r.object, "type": DOCUMENTS }),
    ];
    write(facets, &r, ops)?;
    Ok(json!({ "object": r.object, "ended": true }))
}

/// `assigned {object, offset?} -> {object, documents, moreHidden, next?}`: the documents assigned to
/// an object the caller reads (otherwise `dms.bad_target`), read by the carrier and checked one by
/// one in the caller's identity: `documents` the ids the caller reads, `moreHidden` whether the page
/// held others, neither named nor counted. At most [`ASSIGNED_PER_CALL`] links per call from `offset` (default 0);
/// `next` is the offset of the next call, absent once a page came back empty.
pub fn assigned(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = required(params, "object", "give the id of the object")?.to_string();
    let offset = match params.get("offset") {
        None | Some(Value::Null) => 0,
        Some(v) => v
            .as_u64()
            .and_then(|o| u32::try_from(o).ok())
            .ok_or_else(|| bad_param("offset", "expected a whole number from 0", "give the next of the last answer"))?,
    };
    match caller.get(&id) {
        Ok(_) => {}
        Err(e) if is_not_found(&e) => return Err(bad_target(&id)),
        Err(e) => return Err(e),
    }
    let page: Vec<String> = match facets.get(&id) {
        Ok(v) if has_type(&v, DOCUMENTS) => {
            crate::view::strings(Some(&facets.ends(&id, END_ASSIGNED_DOCUMENTS, offset, ASSIGNED_PER_CALL)?))
        }
        Ok(_) => vec![],
        Err(e) if is_not_found(&e) => return Err(bad_target(&id)),
        Err(e) => return Err(e),
    };
    let mut documents = vec![];
    let mut hidden = false;
    for d in &page {
        match caller.get(d) {
            Ok(_) => documents.push(d.clone()),
            Err(e) if is_not_found(&e) => hidden = true,
            Err(e) => return Err(e),
        }
    }
    let mut out = json!({ "object": id, "documents": documents, "moreHidden": hidden });
    if !page.is_empty() {
        out["next"] = json!(offset + ASSIGNED_PER_CALL);
    }
    Ok(out)
}

/// Hook after the delete of a document, and part of `onGone`: ends the assignments of the deleted
/// document `id` in the same order, as the carrier `facets` (see the module text), and detaches
/// `dms:Documents` from an object left without documents. `blockers` of an id the order deleted
/// already lists what still points at it. Answers `{"unassigned": n}`; a question the kernel
/// refuses ends nothing (the kernel decides at the end of the order).
pub fn on_document_deleted(facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = params.get("id").and_then(Value::as_str).ok_or_else(|| {
        error(
            "dms.bad_params",
            "the hook needs the id of the document",
            json!({ "hint": "called by the kernel with {\"id\": …}" }),
        )
    })?;
    Ok(json!({ "unassigned": end_assignments(facets, id)? }))
}

/// Rounds of [`end_assignments`]: each ends the assignments one question names (at most 100).
pub const UNASSIGN_ROUNDS: usize = 10;

/// Ends the assignments of the deleted document `id` (see [`on_document_deleted`]); the number
/// ended. Each round asks `blockers` (a question of the call's budget), ends the assignments it
/// names in the open order, and asks again, at most [`UNASSIGN_ROUNDS`] rounds; past them, or once
/// the budget is spent or the kernel refuses the question, the rest stays and the kernel refuses
/// the delete. `dms:Documents` stays attached at an object left without documents (the next
/// `assign` links again, `unassign` with `all` detaches it): a detach here would have to be bound to
/// the version of every holder.
pub fn end_assignments(facets: &dyn Host, id: &str) -> Result<usize, String> {
    let mut ended = 0;
    for _ in 0..UNASSIGN_ROUNDS {
        if !crate::blocked::take_question() {
            break;
        }
        let Ok(answer) = facets.blockers(&[id.to_string()]) else {
            break;
        };
        let mut holders: Vec<String> = vec![];
        for b in answer.get("blockers").and_then(Value::as_array).into_iter().flatten() {
            let ours = b.get("type").and_then(Value::as_str) == Some(DOCUMENTS)
                && b.get("field").and_then(Value::as_str) == Some(END_ASSIGNED_DOCUMENTS)
                && b.get("target").and_then(Value::as_str) == Some(id);
            if let Some(h) = b.get("object").and_then(Value::as_str).filter(|_| ours)
                && !holders.iter().any(|x| x == h)
            {
                holders.push(h.to_string());
            }
        }
        if holders.is_empty() {
            break;
        }
        let ops: Vec<Value> = holders
            .iter()
            .map(|h| json!({ "op": "unlink", "id": h, "end": END_ASSIGNED_DOCUMENTS, "target": id }))
            .collect();
        facets.order(&Value::Array(ops))?;
        ended += holders.len();
    }
    Ok(ended)
}

fn answer(r: &Request, changed: &[String], unchanged: &[String]) -> Value {
    json!({ "object": r.object, "changed": changed, "unchanged": unchanged })
}

/// The carrier's order, bound to the version read, and what its refusal tells the caller.
fn write(facets: &dyn Host, r: &Request, ops: Vec<Value>) -> Result<(), String> {
    let order = bound(r, ops)?;
    let Err(e) = facets.order(&order) else { return Ok(()) };
    match error_id(&e).as_deref() {
        // the kernel's refusals of an object that cannot carry the type: an assignment, a room, an
        // object in a person's own room or a module's park room, a type only the kernel writes
        Some("assignment.fixed" | "object.fixed_room" | "personal.type_not_allowed" | "park.type_not_allowed" | "base.managed") => {
            Err(bad_target(&r.object))
        }
        _ => Err(without_objects(e)),
    }
}

/// A kernel error without the object states it may carry (`params.objects` of `version.changed`,
/// as the carrier read them).
fn without_objects(e: String) -> String {
    let Ok(mut v) = serde_json::from_str::<Value>(&e) else { return e };
    let removed = v
        .get_mut("params")
        .and_then(Value::as_object_mut)
        .and_then(|p| p.remove("objects"))
        .is_some();
    if removed { v.to_string() } else { e }
}

/// The ops bound to the version of the object read; an object read without a version is not
/// written.
fn bound(r: &Request, ops: Vec<Value>) -> Result<Value, String> {
    match r.view.get("_version").filter(|v| v.is_number()) {
        Some(v) => Ok(json!({ "ops": ops, "expectVersions": { r.object.as_str(): v } })),
        None => Err(error(
            "dms.no_version",
            "the object was read without its version; nothing is written",
            json!({ "object": r.object, "hint": "repeat the call; report it if it persists" }),
        )),
    }
}

/// Every id at the end `assignedDocuments`, page by page at the kernel's end. A page may come back
/// short where an object is hidden from the carrier, so only an empty page ends.
fn all_assigned(facets: &dyn Host, id: &str) -> Result<Vec<String>, String> {
    let mut all = vec![];
    let mut offset = 0;
    loop {
        let page = crate::view::strings(Some(&facets.ends(id, END_ASSIGNED_DOCUMENTS, offset, PAGE)?));
        if page.is_empty() {
            return Ok(all);
        }
        all.extend(page);
        offset += PAGE;
    }
}

/// The checks shared by `assign` and `unassign`, in the order of the module docs.
fn check(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Request, String> {
    let object = required(params, "object", "give the id of the object to assign the documents to")?.to_string();
    let documents = id_list(params, "documents", DOCUMENTS_PER_CALL, "give at most 100 documents per call")?;
    if documents.is_empty() {
        return Err(bad_param(
            "documents",
            "give at least one document",
            "give the ids of the documents as a list",
        ));
    }
    if documents.contains(&object) {
        return Err(bad_param(
            "documents",
            "a document is not assigned to itself",
            "leave the object out of documents",
        ));
    }
    let view = check_object(caller, facets, &object)?;
    let attached = has_type(&view, DOCUMENTS);
    // 4: each document, read by the caller, a document as the carrier reads it
    for document in &documents {
        match caller.get(document) {
            Ok(_) => {}
            Err(e) if is_not_found(&e) => return Err(bad_document(document)),
            Err(e) => return Err(e),
        }
        let doc = match facets.get(document) {
            Ok(v) => v,
            Err(e) if is_not_found(&e) => return Err(not_a_document(document)),
            Err(e) => return Err(e),
        };
        if !is_document(&doc) {
            return Err(not_a_document(document));
        }
    }
    let assigned = if attached { all_assigned(facets, &object)? } else { vec![] };
    Ok(Request {
        object,
        documents,
        view,
        attached,
        assigned,
    })
}

/// Steps 1 to 3 of the module text: the object read, the right to write it, not frozen; its view
/// as the carrier reads it.
fn check_object(caller: &dyn Host, facets: &dyn Host, object: &str) -> Result<Value, String> {
    // 1: the object, in the caller's identity
    let target = match caller.get(object) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(bad_target(object)),
        Err(e) => return Err(e),
    };
    // the whole object, as the carrier reads it: every explicit type
    let view = match facets.get(object) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(bad_target(object)),
        Err(e) => return Err(e),
    };
    if structural(&target) || structural(&view) {
        return Err(bad_target(object));
    }
    let attached = has_type(&view, DOCUMENTS);
    // 2: the right to write it
    if !may_write(caller, object, &view, attached)? {
        return Err(error(
            "rights.denied",
            "assigning documents to an object needs the right to write it",
            json!({ "object": object, "hint": "use an account that may write the object" }),
        ));
    }
    // 3
    if is_frozen(&target) || is_frozen(&view) {
        return Err(error(
            "dms.target_frozen",
            "the object is frozen; its documents stay as they are",
            json!({ "object": object, "hint": "assign documents to an object that is not frozen" }),
        ));
    }
    Ok(view)
}

/// The kernel's structural types: objects carrying one of them (or a subtype, seen in `parts`) take
/// no documents. `base:Person` and `base:Company` are business objects and not listed.
pub const STRUCTURAL: [&str; 27] = [
    "base:Room",
    "base:Carrier",
    "base:Group",
    "base:GroupMembership",
    "base:Account",
    "base:PersonAccount",
    "base:AgentAccount",
    "base:DroneAccount",
    "base:DroneConfig",
    "base:Delegation",
    "base:Assignment",
    "base:Module",
    "base:Profile",
    "base:Registered",
    "base:PersonSettings",
    "base:ModuleConfig",
    "base:TenantSettings",
    "base:Token",
    "base:Invitation",
    "base:BackupScope",
    "base:Generator",
    "base:GeneratorTemplate",
    "base:TemplateContent",
    "base:Host",
    "base:Deployment",
    "base:RegistryEntry",
    "base:Install",
];

/// Whether the object view shows a structural type ([`STRUCTURAL`]) among its types or parts (a
/// subtype of another module, e.g. a module's settings, shows its base part there).
fn structural(view: &Value) -> bool {
    ["types", "parts"].iter().any(|k| {
        view.get(*k)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|t| t.get("type").and_then(Value::as_str))
            .any(|t| STRUCTURAL.contains(&t))
    })
}

/// The explicit types of an object view (not the implied ones).
fn explicit_types(view: &Value) -> Vec<&str> {
    view.get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| !t.get("implied").and_then(Value::as_bool).unwrap_or(false))
        .filter_map(|t| t.get("type").and_then(Value::as_str))
        .collect()
}

/// Whether the caller may write the object (see the module docs, step 2); `view` as the carrier
/// reads it, with every explicit type.
fn may_write(caller: &dyn Host, id: &str, view: &Value, attached: bool) -> Result<bool, String> {
    if caller.may(id, "write")? {
        return Ok(true);
    }
    if !attached {
        return Ok(false);
    }
    // every explicit type but `dms:Documents`, also those the caller cannot read. The kernel's
    // `may-with` with `exceptOwn` (WIT 0.13.0) would leave out every type of dms instead, also a
    // channel the object is, which the caller must be able to write as well
    let types: Vec<&str> = explicit_types(view).into_iter().filter(|t| *t != DOCUMENTS).collect();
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
        "no object under this id that documents can be assigned to",
        json!({ "object": id, "hint": "give the id of an object you can read; rooms, groups, accounts, assignments and other objects of the kernel's own structure take no documents" }),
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
