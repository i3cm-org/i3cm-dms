//! Documents assigned to an object from outside: `assign {id, document}`,
//! `unassign {id, document}` and the reading operation `assigned {id, offset?}`.
//!
//! A document names the objects it concerns in its own datum `concerns`; a frozen document keeps
//! that list as it was frozen. To assign a document to an object later, frozen or not, the link is
//! held by the object instead: the type `dms:Documents`, attached to any object, holds the
//! documents assigned to it at `assigned` (their opposite end `assignedTo`). Only the module's
//! carrier `facets` writes the type, and no profile for people names it: the kernel lets an
//! identity read a whole object once it reads one part of it, and a right on `dms:Documents` at
//! the root room would let people read every object of the tenant that carries it. People read the
//! assignment through `assigned`.
//!
//! The carrier `facets` reads every type: the kernel lets only a reader of an object change its
//! types, and the object may be of any type. Its view of the object is therefore complete (every
//! explicit type, every document at `assigned` that is not hidden from it).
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
//! 3. the object is not frozen (otherwise `dms.target_frozen`);
//! 4. the caller reads the document (otherwise `dms.bad_document`), and it is a document
//!    (otherwise `dms.not_a_document`).
//!
//! Then the carrier attaches `dms:Documents` when the object does not carry it yet and links the
//! document; `unassign` ends the link and detaches `dms:Documents` when the end holds no other
//! document (read page by page at the kernel's end, not from the object view, which lists at most
//! 100). Each write is one order bound to the object's version as the carrier read it
//! (`expectVersions`); the kernel's `version.changed` and `lock.held` pass through, without the
//! object states (`params.objects`) the carrier read.
//!
//! An assignment does not keep the document from being deleted: deleting a document ends its links
//! at both ends, and the object gets a new version. When the last assigned document is deleted,
//! `dms:Documents` stays attached and empty; the next `assign` links again, `unassign` finds
//! nothing to do. At a frozen object the link stays: the kernel (since 0.13.0-alpha.2) lets a
//! document be deleted that a frozen object points to, and shows it through the frozen object in
//! the state it had when the object was frozen.

use serde_json::{Value, json};

use crate::view::{has_type, is_document, is_frozen};
use crate::{DOCUMENTS, END_ASSIGNED, Host, LINK_DOCUMENTS_ASSIGNED, bad_param, error, error_id, is_not_found, required};

/// Ids read per call of `ends`.
const PAGE: u32 = 500;
/// Assigned documents `assigned` checks per call.
pub const ASSIGNED_PER_CALL: u32 = 100;

/// What a call of `assign` or `unassign` is about, checked.
struct Request {
    id: String,
    document: String,
    /// The object as the carrier reads it: the version the write is bound to.
    view: Value,
    /// The object carries `dms:Documents`.
    attached: bool,
    /// The documents assigned so far.
    assigned: Vec<String>,
}

/// `assign {id, document} -> {id, document, changed}`: the carrier links the document at
/// `assigned` of the object, attaching `dms:Documents` first when the object does not carry it.
/// `changed` is `false` when the document was assigned already (nothing is written).
pub fn assign(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let r = check(caller, facets, params)?;
    if r.assigned.contains(&r.document) {
        return Ok(answer(&r, false));
    }
    let mut ops = vec![];
    if !r.attached {
        ops.push(json!({ "op": "attach", "id": r.id, "type": DOCUMENTS, "values": {} }));
    }
    ops.push(json!({ "op": "link", "reference": LINK_DOCUMENTS_ASSIGNED, "from": r.id, "to": r.document }));
    write(facets, &r, ops)?;
    Ok(answer(&r, true))
}

/// `unassign {id, document} -> {id, document, changed}`: the carrier ends the link at `assigned`
/// and detaches `dms:Documents` when no other document is left at the end. `changed` is `false`
/// when the document was not assigned (nothing is written).
pub fn unassign(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let r = check(caller, facets, params)?;
    if !r.assigned.contains(&r.document) {
        return Ok(answer(&r, false));
    }
    let mut ops = vec![json!({ "op": "unlink", "id": r.id, "end": END_ASSIGNED, "target": r.document })];
    if r.assigned.iter().all(|d| *d == r.document) {
        ops.push(json!({ "op": "detach", "id": r.id, "type": DOCUMENTS }));
    }
    write(facets, &r, ops)?;
    Ok(answer(&r, true))
}

/// `assigned {id, offset?} -> {id, documents, hidden, next?}`: the documents assigned to an object
/// the caller reads (otherwise `dms.bad_target`), read by the carrier and checked one by one in the
/// caller's identity: `documents` the ids the caller reads, `hidden` the number of the others,
/// without ids. At most [`ASSIGNED_PER_CALL`] links per call from `offset` (default 0); `next` is
/// the offset of the next call, absent once a page came back empty.
pub fn assigned(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Value, String> {
    let id = required(params, "id", "give the id of the object")?.to_string();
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
        Ok(v) if has_type(&v, DOCUMENTS) => crate::view::strings(Some(&facets.ends(&id, END_ASSIGNED, offset, ASSIGNED_PER_CALL)?)),
        Ok(_) => vec![],
        Err(e) if is_not_found(&e) => return Err(bad_target(&id)),
        Err(e) => return Err(e),
    };
    let mut documents = vec![];
    let mut hidden = 0;
    for d in &page {
        match caller.get(d) {
            Ok(_) => documents.push(d.clone()),
            Err(e) if is_not_found(&e) => hidden += 1,
            Err(e) => return Err(e),
        }
    }
    let mut out = json!({ "id": id, "documents": documents, "hidden": hidden });
    if !page.is_empty() {
        out["next"] = json!(offset + ASSIGNED_PER_CALL);
    }
    Ok(out)
}

fn answer(r: &Request, changed: bool) -> Value {
    json!({ "id": r.id, "document": r.document, "changed": changed })
}

/// The carrier's order, bound to the version read, and what its refusal tells the caller.
fn write(facets: &dyn Host, r: &Request, ops: Vec<Value>) -> Result<(), String> {
    let order = bound(r, ops)?;
    let Err(e) = facets.order(&order) else { return Ok(()) };
    match error_id(&e).as_deref() {
        // the kernel's refusals of an object that cannot carry the type: an assignment, a room, an
        // object in a person's own room or a module's park room, a type only the kernel writes
        Some("assignment.fixed" | "object.fixed_room" | "personal.type_not_allowed" | "park.type_not_allowed" | "base.managed") => {
            Err(bad_target(&r.id))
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
        Some(v) => Ok(json!({ "ops": ops, "expectVersions": { r.id.as_str(): v } })),
        None => Err(error(
            "dms.no_version",
            "the object was read without its version; nothing is written",
            json!({ "id": r.id, "hint": "repeat the call; report it if it persists" }),
        )),
    }
}

/// Every id at the end `assigned`, page by page at the kernel's end. A page may come back short
/// where an object is hidden from the carrier, so only an empty page ends.
fn all_assigned(facets: &dyn Host, id: &str) -> Result<Vec<String>, String> {
    let mut all = vec![];
    let mut offset = 0;
    loop {
        let page = crate::view::strings(Some(&facets.ends(id, END_ASSIGNED, offset, PAGE)?));
        if page.is_empty() {
            return Ok(all);
        }
        all.extend(page);
        offset += PAGE;
    }
}

/// The checks shared by `assign` and `unassign`, in the order of the module docs.
fn check(caller: &dyn Host, facets: &dyn Host, params: &Value) -> Result<Request, String> {
    let id = required(params, "id", "give the id of the object to assign the document to")?.to_string();
    let document = required(params, "document", "give the id of the document")?.to_string();
    if id == document {
        return Err(bad_param(
            "document",
            "a document is not assigned to itself",
            "give the id of another object as id",
        ));
    }
    // 1: the object, in the caller's identity
    let target = match caller.get(&id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(bad_target(&id)),
        Err(e) => return Err(e),
    };
    // the whole object, as the carrier reads it: every explicit type
    let view = match facets.get(&id) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(bad_target(&id)),
        Err(e) => return Err(e),
    };
    if structural(&target) || structural(&view) {
        return Err(bad_target(&id));
    }
    let attached = has_type(&view, DOCUMENTS);
    // 2: the right to write it
    if !may_write(caller, &id, &view, attached)? {
        return Err(error(
            "rights.denied",
            "assigning documents to an object needs the right to write it",
            json!({ "id": id, "hint": "use an account that may write the object" }),
        ));
    }
    // 3
    if is_frozen(&target) || is_frozen(&view) {
        return Err(error(
            "dms.target_frozen",
            "the object is frozen; its documents stay as they are",
            json!({ "id": id, "hint": "assign documents to an object that is not frozen" }),
        ));
    }
    // 4: the document, read by the caller, a document as the carrier reads it
    match caller.get(&document) {
        Ok(_) => {}
        Err(e) if is_not_found(&e) => return Err(bad_document(&document)),
        Err(e) => return Err(e),
    }
    let doc = match facets.get(&document) {
        Ok(v) => v,
        Err(e) if is_not_found(&e) => return Err(not_a_document(&document)),
        Err(e) => return Err(e),
    };
    if !is_document(&doc) {
        return Err(not_a_document(&document));
    }
    let assigned = if attached { all_assigned(facets, &id)? } else { vec![] };
    Ok(Request {
        id,
        document,
        view,
        attached,
        assigned,
    })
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
        json!({ "id": id, "hint": "give the id of an object you can read; rooms, groups, accounts, assignments and other objects of the kernel's own structure take no documents" }),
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
