//! `dms-catalog-check <catalog.json>`: loads the catalog into the kernel's model
//! (`Model::from_json`, the call behind `i3cm-server catalog check`) and prints the result as JSON;
//! exit 1 when the kernel's model checks refuse it. Catches what typecat leaves to the kernel, such
//! as hook ends that name several references. Then asks the kernel's model what a clone does with
//! the module's types (`Model::not_clonable`, `Model::drops_on_clone`, the marks of attributes and
//! references) and which of the module's references are weak (`@weak`: they protect no target, the
//! kernel ends them when the target is deleted), and exits 1 when either differs from what the
//! module documents. Last it asks whether the module's event lists are bindable (the kernel carries
//! events for them: no `%me`, time, paths over references or `first`) and the renderers' work lists
//! are not, and exits 1 otherwise.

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

/// The module's weak references: the readers (an account or group deleted ends them), `concerns`
/// (a filing link to any object), and the links of the module's own records and loose objects to
/// their document (`onGone` and `sweepRecords` find those by `documentId` and `looseOf`). Every
/// other reference of the module protects its target (a live channel keeps its room).
const WEAK: [&str; 7] = [
    "dms:Channel.channelReaders",
    "dms:ScanSource.readers",
    "dms:Document.concerns",
    "dms:RenderRecord.document",
    "dms:UnpackRecord.document",
    "dms:Image.of",
    "dms:Document.containerOf",
];

/// The event lists of the renderers, which the kernel must carry events for.
const EVENTS: [&str; 8] = [
    "dms:needsMdTextEvents",
    "dms:needsMdTextLayerEvents",
    "dms:needsMdDoclingEvents",
    "dms:needsMdConvertEvents",
    "dms:needsMdDoclingAfterEvents",
    "dms:needsMdDoclingBacklogEvents",
    "dms:needsMdEvents",
    "dms:contentPendingEvents",
];
/// The work lists the event lists stand for: they read the document's mark over a reference, so
/// they carry no events (the reason the event lists exist).
const LOCK_LISTS: [&str; 7] = [
    "dms:needsMdText",
    "dms:needsMdTextLayer",
    "dms:needsMdDocling",
    "dms:needsMdConvert",
    "dms:needsMdDoclingAfter",
    "dms:needsMdDoclingBacklog",
    "dms:needsMd",
];

/// Why a named filter of the module cannot carry events, as the kernel decides it for
/// `GET /v1/filters/{name}/events` (`None`: it can).
fn not_bindable(m: &Model, name: &str) -> Result<Option<String>, String> {
    let def = m
        .named_filter(name, "dms")
        .ok_or_else(|| format!("{name} is unknown"))?;
    if def.first.is_some() {
        return Ok(Some("first".into()));
    }
    let f = i3cm_core::paths::filter_in(
        m,
        &def.type_name,
        &def.filter,
        i3cm_core::paths::Origin::Catalog,
        "dms",
        &std::collections::BTreeSet::new(),
    )
    .map_err(|e| format!("{name}: {}", e.error_id))?;
    Ok(f.not_bindable().map(String::from))
}

/// Event lists the kernel would not carry events for, and work lists it unexpectedly would.
fn event_rules(m: &Model) -> Vec<String> {
    let mut wrong = vec![];
    for name in EVENTS {
        match not_bindable(m, name) {
            Ok(None) => {}
            Ok(Some(why)) => wrong.push(format!("{name} is not bindable: {why}")),
            Err(e) => wrong.push(e),
        }
    }
    for name in LOCK_LISTS {
        match not_bindable(m, name) {
            Ok(Some(_)) => {}
            Ok(None) => wrong.push(format!("{name} is bindable: its event list is not needed")),
            Err(e) => wrong.push(e),
        }
    }
    wrong
}

/// Which references of the module the kernel's model takes as weak otherwise than documented.
fn weak_rules(m: &Model) -> Vec<String> {
    let mut wrong = vec![];
    for name in WEAK {
        if !m.catalog.references.iter().any(|r| r.name == name) {
            wrong.push(format!("{name} is unknown"));
        }
    }
    for r in m
        .catalog
        .references
        .iter()
        .filter(|r| r.name.starts_with("dms:"))
    {
        if r.weak != WEAK.contains(&r.name.as_str()) {
            wrong.push(format!("{}: weak {}", r.name, r.weak));
        }
    }
    wrong
}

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
            let weak = weak_rules(&m);
            let events = event_rules(&m);
            let ok = wrong.is_empty() && weak.is_empty() && events.is_empty();
            println!(
                "{}",
                serde_json::json!({ "ok": ok, "modules": m.catalog.modules.len(), "types": m.catalog.types.len(), "clone": wrong, "weak": weak, "events": events })
            );
            if !ok {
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
