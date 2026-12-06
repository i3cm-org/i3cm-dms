use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::{Value, json};

use crate::Host;

pub const ID: &str = "00000000-0000-0000-0000-000000000001";

/// A host in one identity: serves object views it can read, `ends` for images, one query
/// result, and records the orders; every order answers with `created`.
#[derive(Default)]
pub struct Fake {
    pub views: HashMap<String, Value>,
    pub images: Vec<String>,
    /// Ids at other ends, by end name.
    pub ends_by: HashMap<String, Vec<String>>,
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
}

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
/// the call, without savepoints. When the operation answers with an error, all of it is discarded.
pub fn atomically<T>(hosts: &[&Fake], op: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let marks: Vec<usize> = hosts.iter().map(|h| h.orders.borrow().len()).collect();
    let out = op();
    if out.is_err() {
        for (h, m) in hosts.iter().zip(marks) {
            h.orders.borrow_mut().truncate(m);
        }
    }
    out
}

impl Host for Fake {
    fn get(&self, id: &str) -> Result<Value, String> {
        self.views.get(id).cloned().ok_or_else(|| format!("object.not_found {id}"))
    }
    fn ends(&self, _id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        let ids = if end == "images" {
            &self.images
        } else {
            self.ends_by.get(end).unwrap_or_else(|| panic!("no ends {end}"))
        };
        Ok(json!(ids.iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>()))
    }
    /// Pages `query_items` by `after` (an id) and `limit`, like the kernel.
    fn query(&self, _type_: &str, filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(filter.clone());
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
        Ok(self.may.iter().any(|a| a == art) || self.may_on.iter().any(|(i, a)| i == id && a == art))
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(if self.rooms.is_null() { json!({}) } else { self.rooms.clone() })
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        if let Some(e) = &self.fail_orders {
            return Err(e.clone());
        }
        Ok(if self.created.is_null() { json!({}) } else { self.created.clone() })
    }
}
