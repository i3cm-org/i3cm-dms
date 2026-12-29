//! Reading the kernel's object view.

use serde_json::Value;

use crate::Host;

/// Ids read per call of `ends` when an object has more references at an end than `get` lists.
const PAGE: u32 = 500;

/// Value of an attribute in the part of `type_` of an object view; `None` when absent or null.
pub fn attribute<'a>(view: &'a Value, type_: &str, name: &str) -> Option<&'a Value> {
    view.get("parts")?
        .as_array()?
        .iter()
        .find(|p| p.get("type").and_then(Value::as_str) == Some(type_))?
        .get("attributes")?
        .get(name)
        .filter(|v| !v.is_null())
}

pub fn has_text(view: &Value, text_type: &str) -> bool {
    view.get("texts")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(text_type)))
}

pub fn has_type(view: &Value, type_: &str) -> bool {
    view.get("types")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(type_)))
}

/// The hex SHA-256 of the object's content as the kernel reports it (`_content.sha256`); `None`
/// without content or hash.
pub fn content_sha(view: &Value) -> Option<&str> {
    view.get("content")
        .and_then(|c| c.get("sha256"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// Whether the object is a document: it carries `dms:Document`, or a subtype of it (a mail, a mail
/// attachment). The kernel lists in `types` the types attached to the object; an object created
/// as a subtype lists the subtype there, not `dms:Document`, but its part of `dms:Document` (the
/// supertype's attributes) is in `parts`.
pub fn is_document(view: &Value) -> bool {
    has_type(view, crate::DOCUMENT)
        || view
            .get("parts")
            .and_then(Value::as_array)
            .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(crate::DOCUMENT)))
}

pub fn media_type(view: &Value) -> Option<&str> {
    view.get("content")?.get("mediaType")?.as_str()
}

pub fn is_mail(view: &Value) -> bool {
    media_type(view).is_some_and(|m| {
        m.split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case(crate::MAIL_MEDIA_TYPE)
    })
}

/// Ids listed at a reference end of an object view (at most what the view lists).
pub fn listed(view: &Value, end: &str) -> Vec<String> {
    strings(view.get("references").and_then(|r| r.get(end)))
}

/// The one id at an end that takes at most one target; `None` when the view lists none, and also
/// when it lists more than one: inside an order a second link can stand until the order ends (the
/// kernel counts the targets of an end only then), and a decision on the first of two would be
/// taken for the wrong target.
pub fn sole(view: &Value, end: &str) -> Option<String> {
    let mut ids = listed(view, end);
    if ids.len() == 1 { ids.pop() } else { None }
}

/// All ids at a reference end: from the view, or page by page when the view lists only the first.
pub fn all_ends(host: &dyn Host, id: &str, view: &Value, end: &str) -> Result<Vec<String>, String> {
    let truncated = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(end)));
    if !truncated {
        return Ok(listed(view, end));
    }
    let mut all = vec![];
    loop {
        let page = strings(Some(&host.ends(id, end, all.len() as u32, PAGE)?));
        let n = page.len();
        all.extend(page);
        if n < PAGE as usize {
            return Ok(all);
        }
    }
}

pub fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}

/// The rooms of an object view (`rooms`, the rooms the reading identity may read), as ids; entries
/// may be ids or objects with `id`. No code reads a single `room`: an object lies in several rooms.
pub fn rooms_of(view: &Value) -> Vec<String> {
    view.get("rooms")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|r| r.as_str().or_else(|| r.get("id").and_then(Value::as_str)))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// The parent of a room, from its object view: the end `parent`. A room that is a folder as well
/// carries two ends named `parent` (`base:Room.parent` and `base:Folder.parent`); a kernel build
/// may leave such an end out of the view as ambiguous and name it in `referencesAmbiguous`. Then
/// the room it lies in is its parent (a room lies in its parent only). Empty for the root room.
pub fn room_parent(view: &Value) -> Vec<String> {
    let listed = listed(view, "parent");
    let ambiguous = view
        .get("referencesAmbiguous")
        .and_then(Value::as_array)
        .is_some_and(|a| a.iter().any(|e| e.as_str() == Some("parent")));
    if listed.is_empty() && ambiguous { rooms_of(view) } else { listed }
}

/// Whether the object is frozen (`frozen` in the object view); absent counts as not frozen.
pub fn is_frozen(view: &Value) -> bool {
    view.get("frozen").and_then(Value::as_bool).unwrap_or(false)
}

/// The archive a document lies in: its whole at `container` (a part), else at `containerOf` (a
/// loose part of a frozen archive).
pub fn container_of(view: &Value) -> Option<String> {
    listed(view, crate::END_CONTAINER)
        .into_iter()
        .next()
        .or_else(|| listed(view, crate::END_CONTAINER_OF).into_iter().next())
}

/// The types a view lists (`types`), as names.
pub fn type_names(view: &Value) -> Vec<String> {
    view.get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|t| t.get("type").and_then(Value::as_str).map(String::from))
        .collect()
}
