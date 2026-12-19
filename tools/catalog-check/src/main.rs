//! `dms-catalog-check <catalog.json>`: loads the catalog into the kernel's model
//! (`Model::from_json`, the call behind `i3cm-server catalog check`) and prints the result as JSON;
//! exit 1 when the kernel's model checks refuse it. Catches what typecat leaves to the kernel, such
//! as hook ends that name several references.

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: dms-catalog-check <catalog.json>");
        std::process::exit(2);
    };
    let json = match std::fs::read_to_string(&path) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("cannot read {path}: {e}");
            std::process::exit(2);
        }
    };
    match i3cm_core::Model::from_json(&json) {
        Ok(m) => println!(
            "{}",
            serde_json::json!({ "ok": true, "modules": m.catalog.modules.len(), "types": m.catalog.types.len() })
        ),
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({ "ok": false, "error_id": e.error_id, "description": e.description, "params": e.params })
            );
            std::process::exit(1);
        }
    }
}
