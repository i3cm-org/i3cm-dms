//! `dms-catalog-check <catalog.json>`: loads the catalog into the kernel's model
//! (`Model::from_json`, the call behind `i3cm-server catalog check`) and prints the result as JSON;
//! exit 1 when the kernel's model checks refuse it. Catches what typecat leaves to the kernel, such
//! as hook ends that name several references. Then asks the kernel's model what a clone does with
//! the module's types (`Model::not_clonable`, `Model::drops_on_clone`, the marks of attributes and
//! references) and exits 1 when it differs from what the module documents.

use i3cm_core::Model;

/// Objects carrying these types cannot be cloned.
const NOT_CLONABLE: [&str; 5] = [
    "dms:Channel",
    "dms:Image",
    "dms:RenderRecord",
    "dms:UnpackRecord",
    "dms:UpgradeFailure",
];
/// Clonable main types.
const CLONABLE: [&str; 2] = ["dms:Document", "dms:Binder"];
/// Facets a clone leaves out: the work types and their failures (by the default for `@noFreeze`),
/// the facets of earlier versions and the logs (`@noClone`).
const LEFT_OUT: [&str; 8] = [
    "dms:UnpackPending",
    "dms:UnpackPendingFailure",
    "dms:EInvoicePending",
    "dms:EInvoicePendingFailure",
    "dms:Rendition",
    "dms:UnpackAttempt",
    "dms:EInvoiceLog",
    "dms:UnpackLog",
];
/// Facets of the module a clone could take over: only those of a type that cannot be cloned. So a
/// clone of a document or a binder carries no type of the module but its main type, and needs the
/// right `create` on that type only (`dms:Document`, `dms:Binder`, which a clerk holds).
const FACETS_OF_NOT_CLONABLE: [&str; 3] =
    ["dms:ScanSource", "dms:ChannelFault", "dms:RejectedCases"];
/// Attributes of `dms:Document` a clone leaves empty.
const DOCUMENT_ATTRIBUTES: [&str; 4] = ["archiveRun", "looseOf", "unpackState", "contentPending"];
/// References a clone of the holder does not take over.
const REFERENCES: [&str; 3] = [
    "dms:Document.source",
    "dms:Document.channel",
    "dms:Document.containerOf",
];

/// What the kernel's model says otherwise than the module documents.
fn clone_rules(m: &Model) -> Vec<String> {
    let mut wrong = vec![];
    for t in NOT_CLONABLE {
        if !m.not_clonable(t) {
            wrong.push(format!("{t} can be cloned"));
        }
    }
    for t in CLONABLE {
        if m.not_clonable(t) {
            wrong.push(format!("{t} cannot be cloned"));
        }
    }
    for t in LEFT_OUT {
        if m.type_def(t).is_none() {
            wrong.push(format!("{t} is unknown"));
        } else if !m.drops_on_clone(t) {
            wrong.push(format!("{t} is taken over by a clone"));
        }
    }
    for t in m
        .catalog
        .types
        .iter()
        .map(|t| t.name.as_str())
        .filter(|t| t.starts_with("dms:"))
    {
        if m.is_facet(t) && !m.drops_on_clone(t) && !FACETS_OF_NOT_CLONABLE.contains(&t) {
            wrong.push(format!(
                "{t} is taken over by a clone: its create right is asked of the caller"
            ));
        }
    }
    match m.type_def("dms:Document") {
        Some(d) => {
            for a in &d.attributes {
                if a.no_clone != DOCUMENT_ATTRIBUTES.contains(&a.name.as_str()) {
                    wrong.push(format!("dms:Document.{}: noClone {}", a.name, a.no_clone));
                }
            }
        }
        None => wrong.push("dms:Document is unknown".into()),
    }
    for r in m
        .catalog
        .references
        .iter()
        .filter(|r| r.name.starts_with("dms:"))
    {
        if r.no_clone != REFERENCES.contains(&r.name.as_str()) {
            wrong.push(format!("{}: noClone {}", r.name, r.no_clone));
        }
    }
    wrong
}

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
    match Model::from_json(&json) {
        Ok(m) => {
            let wrong = clone_rules(&m);
            println!(
                "{}",
                serde_json::json!({ "ok": wrong.is_empty(), "modules": m.catalog.modules.len(), "types": m.catalog.types.len(), "clone": wrong })
            );
            if !wrong.is_empty() {
                std::process::exit(1);
            }
        }
        Err(e) => {
            println!(
                "{}",
                serde_json::json!({ "ok": false, "error_id": e.error_id, "description": e.description, "params": e.params })
            );
            std::process::exit(1);
        }
    }
}
