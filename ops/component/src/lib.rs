//! The dms module's code as a WebAssembly component (world `i3cm:module`): dispatches operations and
//! hooks by name to `dms-logic`, with the kernel's connection as host.

wit_bindgen::generate!({ path: "../wit", world: "module" });

use serde_json::{Value, json};

struct Dms;

struct Kernel<'a>(&'a Connection);

fn parse(text: String) -> Result<Value, String> {
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

impl dms_logic::Host for Kernel<'_> {
    fn get(&self, id: &str) -> Result<Value, String> {
        parse(self.0.get(id)?)
    }

    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        parse(self.0.ends(id, end, offset, limit)?)
    }

    fn order(&self, ops: &Value) -> Result<Value, String> {
        parse(self.0.order(&ops.to_string())?)
    }
}

impl Guest for Dms {
    fn run(conn: &Connection, op: String, params: String) -> Result<String, String> {
        let params: Value = serde_json::from_str(&params).unwrap_or(Value::Null);
        match op.as_str() {
            "onContent" => {
                // the hook runs in the writer's identity; the carrier sees and discards everything
                let system = conn.impersonate(dms_logic::CARRIER_SYSTEM)?;
                dms_logic::on_content(&Kernel(&system), &params).map(|v| v.to_string())
            }
            other => Err(dms_logic::error(
                "dms.unknown_operation",
                "no such operation",
                json!({ "op": other }),
            )),
        }
    }
}

export!(Dms);
