//! Parts of the module's wholes (since 0.7.0-alpha.31).
//!
//! The kernel deletes a whole with its parts without asking the parts' delete hooks: within a
//! module it expects the module to guard what becomes a part when the part is linked. So the hook
//! `guardDocument` also runs
//!
//! - before a `link` at the part's end of the module's own part references
//!   (`dms:Document.container`, `dms:Image.document`): a part that is new in the order (created or
//!   cloned in it) may be linked by anyone the kernel lets link; an existing object is made a part
//!   only by the module's carriers ([`guard_part_link`]);
//! - before an `attach` of `dms:Document` or `dms:Image` (or a subtype of either) to an existing
//!   object: only to an object of that type already (a subtype of a document attached to a
//!   document, say), else only by the module's carriers, or by another module's carrier for a type
//!   of its own namespace ([`guard_attach`]). The kernel runs the create hook of `dms:Document` for
//!   an attach of the type or a subtype; the attach hook of `dms:Image` runs for an attach to an
//!   image and for an attach of the type or a subtype, so the object is read to tell which. A type
//!   that only brings `dms:Document` along (`@brings`, not a subtype) runs neither hook at the
//!   attach; the link guard still keeps such an object from becoming a part.
//!
//! **New in the order.** An explicit `link` names its holder by a local name (`ref`) of a `create`
//! or `clone` of the same order, or by an id. A local name that is no id names an object of the
//! order; an id (also one of an object created earlier in the order) counts as an existing object.
//! The links the kernel makes itself for a new object (a `create` with `sameWholeAs`, an object of
//! a clone) fire link hooks on kernels after 0.13.0-beta.4.1 (none before), with the `create` as `op` (a clone's
//! objects as hooks of a clone see them): those links are made for an object of the order, so any
//! operation other than `link` passes. A later kernel is announced to name the side whose object
//! does not exist yet in a parameter `new` (`"id"` or `"other"`, only for those links): `"id"`
//! counts as a new part as well; the operation stays the main signal. Kernel 0.13.0-beta.4.1 gives
//! no such parameter. Unlinking a part is left to the
//! kernel: an object let go of a whole is not deleted with it.

use serde_json::{Value, json};

use crate::{DOCUMENT, END_CONTAINER, END_DOCUMENT, Host, IMAGE, LINK_CONTAINER, LINK_IMAGE, error};

/// Whether `guardDocument` guards a part link or an attach with these hook parameters.
pub fn guards(params: &Value) -> bool {
    is_part_link(params) || attached_type(params).is_some()
}

/// A `link` at the part's end of `dms:Document.container` or `dms:Image.document`.
fn is_part_link(params: &Value) -> bool {
    let s = |k: &str| params.get(k).and_then(Value::as_str).unwrap_or("");
    s("on") == "link"
        && matches!(
            (s("reference"), s("end")),
            (LINK_CONTAINER, END_CONTAINER) | (LINK_IMAGE, END_DOCUMENT)
        )
}

/// The type an `attach` gives an object, when the hook guards it: the `create` hook of the
/// attached type (`op` is the `attach`), or the `attach` hook of `dms:Image` (any type attached;
/// the guard reads the object to tell an attach to an image from one of an image type).
fn attached_type(params: &Value) -> Option<&str> {
    let op = &params["op"];
    match params.get("on").and_then(Value::as_str)? {
        "create" if op.get("op").and_then(Value::as_str) == Some("attach") => op
            .get("types")
            .and_then(Value::as_object)
            .and_then(|m| m.keys().next())
            .map(String::as_str),
        "attach" => params.get("typeName").and_then(Value::as_str),
        _ => None,
    }
}

/// Whether an object view carries `base` (`dms:Document` or `dms:Image`): attached, or as the part
/// of an object created as a subtype (the kernel lists the subtype in `types` and the supertype's
/// part in `parts`).
fn carries(view: &Value, base: &str) -> bool {
    if base == DOCUMENT {
        return crate::view::is_document(view);
    }
    crate::view::has_type(view, base)
        || view
            .get("parts")
            .and_then(Value::as_array)
            .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(base)))
}

/// Whether `s` has the form of an object id (a UUID, also in upper case, without hyphens, braced
/// or as a URN): the kernel resolves such a string to that object unless the order gave it as a
/// local name. Anything else is a local name of the order.
fn is_id(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    let l = l.strip_prefix("urn:uuid:").unwrap_or(&l);
    let l = l.strip_prefix('{').and_then(|x| x.strip_suffix('}')).unwrap_or(l);
    let hex: String = l.chars().filter(|c| *c != '-').collect();
    hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit())
}

/// Whether the part a link hook sees (`id`, at the holder's end) is new in the order.
fn part_is_new(params: &Value) -> bool {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    match params.get("new") {
        Some(Value::String(n)) if !id.is_empty() && n == "id" => return true,
        _ => {}
    }
    let op = &params["op"];
    match op.get("op").and_then(Value::as_str) {
        // the holder (`from`) is the part: a local name names an object of this order
        Some("link") => op.get("from").and_then(Value::as_str).is_some_and(|f| !f.is_empty() && !is_id(f)),
        // a link the kernel makes for a new object (`sameWholeAs`, an object of a clone, which
        // hooks see as a `create`)
        Some("create" | "clone") => true,
        _ => false,
    }
}

fn part_managed(what: &str, hint: &str) -> String {
    error(
        "dms.document_managed",
        "an existing object becomes a part of a document only through the module",
        json!({ "what": what, "hint": hint }),
    )
}

/// `guardDocument` before a `link` at `container` of a document or `document` of an image: the
/// part is new in the order, or the caller is one of the module's carriers (`carriers`, looked up
/// only then). Anyone else gets `dms.document_managed` (409). The kernel checked before the hook
/// that the caller reads the objects the operation names, so the refusal tells nothing new. Other
/// parameters pass.
pub fn guard_part_link(caller: &dyn Host, carriers: &dyn Fn() -> Result<Vec<String>, String>, params: &Value) -> Result<Value, String> {
    if !is_part_link(params) || part_is_new(params) {
        return Ok(json!({}));
    }
    if carriers()?.contains(&caller.me()?) {
        return Ok(json!({}));
    }
    let end = params.get("end").and_then(Value::as_str).unwrap_or("");
    Err(part_managed(
        end,
        "create the part in the same order as its link, or clone it; an existing object is not made a part of a document, because it would be deleted with the whole",
    ))
}

/// `guardDocument` before an `attach` of `dms:Document` (or a subtype of it) or `dms:Image` to an
/// object: passes for an object of the order (`op.id` a local name), an object that carries the
/// attached type's module type already (`dms:Document`, `dms:Image`; read with `read`, as the
/// carrier `facets`, which reads every type), the module's carriers, and another module's carrier
/// (`module_of`: the module of the caller's account, if it is a carrier) attaching a type of its
/// own namespace. Anyone else gets `dms.document_managed` (409): a channel, a record, a work mark
/// or a room made a document could be made a part and be deleted with a whole. An object `read`
/// does not find counts as no document. Other parameters pass.
pub fn guard_attach(
    caller: &dyn Host,
    read: &dyn Fn(&str) -> Result<Value, String>,
    carriers: &dyn Fn() -> Result<Vec<String>, String>,
    module_of: &dyn Fn(&str) -> Option<String>,
    params: &Value,
) -> Result<Value, String> {
    let Some(t) = attached_type(params) else { return Ok(json!({})) };
    let op = &params["op"];
    let named = op.get("id").and_then(Value::as_str).unwrap_or("");
    if !named.is_empty() && !is_id(named) {
        return Ok(json!({}));
    }
    let id = params.get("id").and_then(Value::as_str).filter(|i| !i.is_empty()).unwrap_or(named);
    // the module type the hook guards: its own type (an image, or a document, also for a subtype)
    let base = match params.get("type").and_then(Value::as_str) {
        Some(IMAGE) => IMAGE,
        _ if t == IMAGE => IMAGE,
        _ => DOCUMENT,
    };
    let carries = match read(id) {
        Ok(v) => carries(&v, base),
        Err(e) if crate::is_not_found(&e) => false,
        Err(e) => return Err(e),
    };
    if carries {
        return Ok(json!({}));
    }
    let me = caller.me()?;
    if carriers()?.contains(&me) {
        return Ok(json!({}));
    }
    if let Some(m) = module_of(&me)
        && m != "dms"
        && t.split_once(':').is_some_and(|(ns, _)| ns == m)
    {
        return Ok(json!({}));
    }
    Err(part_managed(
        t,
        "create a new document or image; an existing object of another type does not become one",
    ))
}

/// Both guards of this file, for the hook `guardDocument`.
pub fn guard(
    caller: &dyn Host,
    read: &dyn Fn(&str) -> Result<Value, String>,
    carriers: &dyn Fn() -> Result<Vec<String>, String>,
    module_of: &dyn Fn(&str) -> Option<String>,
    params: &Value,
) -> Result<Value, String> {
    if is_part_link(params) {
        return guard_part_link(caller, carriers, params);
    }
    guard_attach(caller, read, carriers, module_of, params)
}
