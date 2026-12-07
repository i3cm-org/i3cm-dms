use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{Host, error};

pub const ID: &str = "00000000-0000-0000-0000-000000000001";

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
    fn get(&self, id: &str) -> Result<Value, String> {
        let mut v = self.views.get(id).cloned().ok_or_else(|| {
            error(
                "object.not_found",
                "no object under this id",
                json!({ "id": id, "hint": "check the id" }),
            )
        })?;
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
    /// Pages `query_items` by `after` (an id) and `limit`, like the kernel; with `equals`, the items
    /// of that type whose attributes match, as an array without paging.
    fn query(&self, type_: &str, filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(filter.clone());
        if let Some(eq) = filter.get("equals").and_then(Value::as_object) {
            let hits: Vec<Value> = self
                .query_items
                .iter()
                .filter(|v| eq.iter().all(|(k, want)| crate::view::attribute(v, type_, k) == Some(want)))
                .cloned()
                .collect();
            return Ok(json!(hits));
        }
        let limit = filter.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize;
        let start = match filter.get("after").and_then(Value::as_str) {
            Some(a) => self
                .query_items
                .iter()
                .position(|v| v["id"] == a)
                .map_or(self.query_items.len(), |p| p + 1),
            None => 0,
        };
        let page: Vec<Value> = self.query_items.iter().skip(start).take(limit).cloned().collect();
        let next = if start + page.len() < self.query_items.len() {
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
    fn rooms(&self) -> Result<Value, String> {
        Ok(if self.rooms.is_null() { json!({}) } else { self.rooms.clone() })
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        if let Some(e) = &self.fail_orders {
            self.poisoned.set(true);
            return Err(e.clone());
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
