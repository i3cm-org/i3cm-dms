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
    pub query_items: Vec<Value>,
    pub created: Value,
    pub orders: RefCell<Vec<Value>>,
    pub queries: RefCell<Vec<Value>>,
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
            .flat_map(|o| o.as_array().cloned().unwrap_or_default())
            .collect()
    }
}

impl Host for Fake {
    fn get(&self, id: &str) -> Result<Value, String> {
        self.views.get(id).cloned().ok_or_else(|| format!("object.not_found {id}"))
    }
    fn ends(&self, _id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        assert_eq!(end, "images");
        Ok(json!(
            self.images.iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>()
        ))
    }
    fn query(&self, _type_: &str, filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(filter.clone());
        Ok(json!({ "items": self.query_items, "next": null }))
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        Ok(if self.created.is_null() { json!({}) } else { self.created.clone() })
    }
}
