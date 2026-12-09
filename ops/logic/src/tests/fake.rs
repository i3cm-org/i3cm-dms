use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{Host, error};

pub const ID: &str = "00000000-0000-0000-0000-000000000001";

/// The account of the carrier in tests: `me` of every fake unless `me` is set, and `created_by`
/// of the loose objects the module created.
pub const CARRIER_ACCOUNT: &str = "acct-carrier";

/// A host in one identity: serves object views it can read (each end cut at 100 ids and named in
/// `referencesTruncated`, as the kernel does), `ends` per object and end, one query result, and
/// records the orders; every order answers with `created`. Errors come in the kernel's JSON form.
#[derive(Default)]
pub struct Fake {
    pub views: HashMap<String, Value>,
    pub images: Vec<String>,
    /// Ids at other ends, by end name (any object).
    pub ends_by: HashMap<String, Vec<String>>,
    /// Ids at an end of one object, by `(id, end)`; before `images` and `ends_by`, and those before
    /// the full list in the stored view.
    pub ends_of: HashMap<(String, String), Vec<String>>,
    pub query_items: Vec<Value>,
    pub created: Value,
    pub orders: RefCell<Vec<Value>>,
    pub queries: RefCell<Vec<Value>>,
    /// `{name: id}` for `rooms`; null means the module has no rooms here.
    pub rooms: Value,
    /// Arts `may` answers true for on any object, e.g. `write@dms:Rendition`.
    pub may: Vec<String>,
    /// `(id, art)` pairs `may` answers true for on that object only.
    pub may_on: Vec<(String, String)>,
    /// Every order fails with this error (recorded first, as the kernel aborts the whole order).
    pub fail_orders: Option<String>,
    /// An order failed; the kernel fails the whole call even if the code went on.
    pub poisoned: Cell<bool>,
    /// Ids this identity knows as rooms. At a room the kernel answers only `create@ns:Type`: a
    /// type right such as `write@ns:Type` asked there is `false`, whatever `may` lists.
    pub room_ids: Vec<String>,
    /// When set, the types this identity has `place` and `remove` for: an order places, moves or
    /// removes an object only if every explicit type of its view and of its parts (`images`,
    /// `parts`) is listed (`rights.denied` otherwise). Stricter than the kernel, which checks only
    /// the object's own explicit types and lets the parts follow without a rights check; the
    /// carrier holds the rights on the part types anyway, and the check keeps that so.
    pub moves: Option<Vec<String>>,
    /// Texts by `(id, text type)` for `text`.
    pub texts: HashMap<(String, String), String>,
    /// A query of these types fails with this error (a kernel that refuses a filter).
    pub refuse_where: Option<(String, String)>,
    /// When set, `place`, `move` and `remove` in orders change the rooms `get` reports for the
    /// object, as the kernel does (`object.not_in_room` for a room it does not lie in,
    /// `object.last_room` for its last one).
    pub track_rooms: bool,
    /// Rooms changed by orders, when `track_rooms` is set.
    pub moved: RefCell<HashMap<String, Vec<String>>>,
    /// The account of this identity; [`CARRIER_ACCOUNT`] when empty.
    pub me: String,
    /// When set, a query of a type that is no record type answers the items carrying the type
    /// (attached types included) that match the filter expression, if one is given.
    pub typed_queries: bool,
    /// An order with an operation at this object (its `id`, `from` or `to`) fails with this error,
    /// as a write the module cannot foresee (a lock someone holds on the object).
    pub fail_at: Option<(String, String)>,
}

/// Ids the kernel lists per end in an object view.
pub const VIEW_ENDS: usize = 100;

impl Fake {
    /// A host that can read one object, the one with id `ID`.
    pub fn new(view: Value) -> Self {
        let mut f = Fake::default();
        f.views.insert(ID.into(), view);
        f
    }
    pub fn with(mut self, id: &str, view: Value) -> Self {
        self.views.insert(id.into(), view);
        self
    }
    pub fn creating(mut self, created: Value) -> Self {
        self.created = created;
        self
    }
    /// All operations of all orders, in order.
    pub fn ops(&self) -> Vec<Value> {
        self.orders
            .borrow()
            .iter()
            .flat_map(|o| o.get("ops").unwrap_or(o).as_array().cloned().unwrap_or_default())
            .collect()
    }
}

/// Runs an operation as the kernel does: everything all identities order belongs to one order of
/// the call, without savepoints. When the operation answers with an error, or an order of it failed
/// (even if the code caught the error), all of it is discarded and the call fails.
pub fn atomically<T>(hosts: &[&Fake], op: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let marks: Vec<usize> = hosts.iter().map(|h| h.orders.borrow().len()).collect();
    for h in hosts {
        h.poisoned.set(false);
    }
    let mut out = op();
    if out.is_ok() && hosts.iter().any(|h| h.poisoned.get()) {
        out = Err(error("order.failed", "an order of the call failed", json!({})));
    }
    if out.is_err() {
        for (h, m) in hosts.iter().zip(marks) {
            h.orders.borrow_mut().truncate(m);
        }
    }
    out
}

impl Host for Fake {
    fn me(&self) -> Result<String, String> {
        Ok(if self.me.is_empty() {
            CARRIER_ACCOUNT.into()
        } else {
            self.me.clone()
        })
    }
    fn get(&self, id: &str) -> Result<Value, String> {
        // an image listed in `images` or at the end `images` of a view, without a view of its own:
        // a plain image, not frozen
        let plain_image = || {
            let listed = self.images.iter().any(|i| i == id)
                || self
                    .views
                    .values()
                    .any(|v| crate::view::listed(v, "images").iter().any(|i| i == id));
            listed.then(|| json!({ "id": id, "types": [{ "type": "dms:Image" }] }))
        };
        let mut v = self.views.get(id).cloned().or_else(plain_image).ok_or_else(|| {
            error(
                "object.not_found",
                "no object under this id",
                json!({ "id": id, "hint": "check the id" }),
            )
        })?;
        if let Some(rooms) = self.moved.borrow().get(id) {
            v["rooms"] = json!(rooms);
        }
        let mut cut = vec![];
        if let Some(refs) = v.get_mut("references").and_then(Value::as_object_mut) {
            for (end, ids) in refs.iter_mut() {
                if let Some(a) = ids.as_array_mut().filter(|a| a.len() > VIEW_ENDS) {
                    a.truncate(VIEW_ENDS);
                    cut.push(json!(end));
                }
            }
        }
        if !cut.is_empty() {
            let listed = v.get("referencesTruncated").and_then(Value::as_array).cloned().unwrap_or_default();
            for e in listed {
                if !cut.contains(&e) {
                    cut.push(e);
                }
            }
            v["referencesTruncated"] = json!(cut);
        }
        Ok(v)
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        let stored = self.views.get(id).map(|v| crate::view::listed(v, end));
        let ids: Vec<String> = if let Some(ids) = self.ends_of.get(&(id.to_string(), end.to_string())) {
            ids.clone()
        } else if end == "images" && !self.images.is_empty() {
            self.images.clone()
        } else if let Some(ids) = self.ends_by.get(end) {
            ids.clone()
        } else {
            stored.unwrap_or_else(|| panic!("no ends {end} at {id}"))
        };
        Ok(json!(ids.iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>()))
    }
    /// Pages `query_items` by `after` (an id) and `limit`, like the kernel. For the record types the
    /// filter expression is evaluated ([`matches_where`]) on the items of that type; for other types
    /// every item that is not a record is an answer (the tests give the hits).
    fn query(&self, type_: &str, filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(filter.clone());
        let filtered: Vec<Value>;
        let items: &[Value] = if [crate::RENDER_RECORD, crate::UNPACK_RECORD].contains(&type_) {
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            if let Some((t, e)) = &self.refuse_where
                && w.contains(t.as_str())
            {
                return Err(e.clone());
            }
            filtered = self
                .query_items
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && matches_where(v, type_, w))
                .cloned()
                .collect();
            &filtered
        } else if filter.get("where").and_then(Value::as_str).is_some_and(|w| w.contains("looseOf")) {
            // loose objects: by their own type and the filter expression
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            if let Some((t, e)) = &self.refuse_where
                && w.contains(t.as_str())
            {
                return Err(e.clone());
            }
            filtered = self
                .query_items
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && matches_where(v, type_, w))
                .cloned()
                .collect();
            &filtered
        } else if self.typed_queries {
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            filtered = self
                .query_items
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && (w.is_empty() || matches_where(v, type_, w)))
                .cloned()
                .collect();
            &filtered
        } else {
            // the records are found by their own type only
            filtered = self
                .query_items
                .iter()
                .filter(|v| {
                    ![crate::RENDER_RECORD, crate::UNPACK_RECORD]
                        .iter()
                        .any(|t| crate::view::has_type(v, t))
                })
                .cloned()
                .collect();
            &filtered
        };
        let limit = filter.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize;
        let start = match filter.get("after").and_then(Value::as_str) {
            // ordered by id: after an id that has left the answers, the next greater one
            Some(a) => items.iter().position(|v| v["id"] == a).map_or_else(
                || items.iter().position(|v| v["id"].as_str() > Some(a)).unwrap_or(items.len()),
                |p| p + 1,
            ),
            None => 0,
        };
        let page: Vec<Value> = items.iter().skip(start).take(limit).cloned().collect();
        let next = if start + page.len() < items.len() {
            page.last().map(|v| v["id"].clone())
        } else {
            None
        };
        Ok(json!({ "items": page, "next": next }))
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        let is_room = self.room_ids.iter().any(|r| r == id) || self.views.get(id).is_some_and(|v| crate::view::has_type(v, crate::ROOM));
        if is_room && !art.starts_with("create@") {
            return Ok(false);
        }
        Ok(self.may.iter().any(|a| a == art) || self.may_on.iter().any(|(i, a)| i == id && a == art))
    }
    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        self.texts
            .get(&(id.to_string(), text_type.to_string()))
            .cloned()
            .ok_or_else(|| error("object.not_found", "no such text", json!({ "id": id, "textType": text_type })))
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(if self.rooms.is_null() { json!({}) } else { self.rooms.clone() })
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        if let Some(e) = &self.fail_orders {
            self.poisoned.set(true);
            return Err(e.clone());
        }
        if let Some((at, e)) = &self.fail_at {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            if list
                .iter()
                .any(|op| ["id", "from", "to"].iter().any(|k| op[*k].as_str() == Some(at.as_str())))
            {
                self.poisoned.set(true);
                return Err(e.clone());
            }
        }
        if self.track_rooms {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            for op in &list {
                let (Some(kind), Some(id), Some(room)) = (op["op"].as_str(), op["id"].as_str(), op["room"].as_str()) else {
                    continue;
                };
                if !matches!(kind, "place" | "move" | "remove") || !self.views.contains_key(id) {
                    continue;
                }
                let mut moved = self.moved.borrow_mut();
                let rooms = moved
                    .entry(id.to_string())
                    .or_insert_with(|| crate::view::rooms_of(&self.views[id]));
                let from = if kind == "move" {
                    op["from"].as_str()
                } else if kind == "remove" {
                    Some(room)
                } else {
                    None
                };
                if let Some(f) = from
                    && !rooms.iter().any(|r| r == f)
                {
                    self.poisoned.set(true);
                    return Err(error(
                        "object.not_in_room",
                        "the object does not lie in the room",
                        json!({ "id": id, "room": f }),
                    ));
                }
                if kind != "remove" && !rooms.iter().any(|r| r == room) {
                    rooms.push(room.to_string());
                }
                if let Some(f) = from {
                    if rooms.len() == 1 {
                        self.poisoned.set(true);
                        return Err(error("object.last_room", "the last placement stays", json!({ "id": id })));
                    }
                    rooms.retain(|r| r != f);
                }
            }
        }
        if let Some(allowed) = &self.moves {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            for op in list
                .iter()
                .filter(|o| matches!(o["op"].as_str(), Some("place" | "move" | "remove")))
            {
                let id = op["id"].as_str().unwrap_or("");
                // the object and its parts (images, parts of an archive): all checked here, stricter
                // than the kernel, which checks only the object itself
                let mut ids = vec![id.to_string()];
                if let Some(v) = self.views.get(id) {
                    ids.extend(crate::view::listed(v, "images"));
                    ids.extend(crate::view::listed(v, "parts"));
                }
                let types: Vec<String> = ids
                    .iter()
                    .filter_map(|i| self.views.get(i))
                    .filter_map(|v| v.get("types").and_then(Value::as_array))
                    .flat_map(|a| a.iter().filter_map(|t| t["type"].as_str().map(String::from)))
                    .collect();
                if let Some(t) = types.iter().find(|t| !allowed.contains(t)) {
                    self.poisoned.set(true);
                    return Err(error(
                        "rights.denied",
                        "no place or remove for an explicit type of the object",
                        json!({ "id": id, "type": t }),
                    ));
                }
            }
        }
        Ok(if self.created.is_null() { json!({}) } else { self.created.clone() })
    }
}

/// A small part of the filter language, enough for the module's queries on records: terms joined
/// by ` and `, each `name = 'text'`, `name = true|false`, `name in ('a', 'b')`, `name.empty()` or
/// `name.exists()`; a name is an attribute of `type_` or a reference end of the item. Any other
/// term fails the test. A null attribute counts as empty.
pub fn matches_where(item: &Value, type_: &str, filter: &str) -> bool {
    filter.split(" and ").map(str::trim).filter(|t| !t.is_empty()).all(|term| {
        let value = |name: &str| -> Option<Value> {
            crate::view::attribute(item, type_, name)
                .filter(|v| !v.is_null())
                .cloned()
                .or_else(|| {
                    let ends = crate::view::listed(item, name);
                    (!ends.is_empty()).then(|| json!(ends))
                })
        };
        if let Some(name) = term.strip_suffix(".empty()") {
            return value(name).is_none();
        }
        if let Some(name) = term.strip_suffix(".exists()") {
            return value(name).is_some();
        }
        if let Some((name, list)) = term.split_once(" in (") {
            let list = list.strip_suffix(')').unwrap_or_else(|| panic!("term {term}"));
            let v = value(name.trim());
            return list
                .split(", ")
                .any(|x| v.as_ref().and_then(Value::as_str) == Some(x.trim_matches('\'')));
        }
        if let Some((name, lit)) = term.split_once(" = ") {
            let v = value(name.trim());
            return match lit.trim() {
                "true" => v == Some(json!(true)),
                "false" => v == Some(json!(false)),
                l if l.starts_with('\'') => v.as_ref().and_then(Value::as_str) == Some(l.trim_matches('\'')),
                _ => panic!("term {term}"),
            };
        }
        panic!("the test host does not know the term {term}")
    })
}
