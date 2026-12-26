//! Objects with open tasks are not deleted on a caller's behalf (since 0.7.0-alpha.21): `retry`
//! refuses with `dms.open_tasks`; the parts of earlier content stay and are named.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::{retry, status_of};

const CLERK: &str = "create@dms:Binder";

fn doc(media: &str, refs: Value) -> Value {
    json!({ "id": ID, "rooms": ["r-a"], "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": "x" } }], "texts": ["dms:md"],
            "content": { "sha256": "abc", "mediaType": media }, "references": refs })
}

fn carrier(view: Value) -> Fake {
    let mut f = Fake::new(view);
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

fn clerk() -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may_on = vec![("r-a".into(), CLERK.into())];
    f.room_ids = ["r-a", "r-dms"].map(String::from).to_vec();
    f.rooms = json!({ "dms": "r-dms", "dms-nobody": "r-nobody", "dms-work": "r-work" });
    f
}

/// A part of the archive, of earlier content (`archiveSha256` `old`).
fn part(id: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "archiveId": ID, "archiveSha256": "old" } }],
            "references": { "container": [ID], "parts": [] } })
}

fn image(id: &str) -> Value {
    json!({ "id": id, "types": [{ "type": "dms:Image" }], "parts": [], "references": { "document": [ID] } })
}

/// `v` with a task part of `status` and `role` (`tasks:Open` beside it when `mark`).
fn tasked(mut v: Value, status: &str, role: &str, mark: bool) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    if mark {
        v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    }
    let mut attrs = json!({ "subject": "check", "status": status });
    if !role.is_empty() {
        attrs["role"] = json!(role);
    }
    v["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": "tasks:Task", "attributes": attrs }));
    v
}

fn err(e: &str) -> Value {
    serde_json::from_str(e).unwrap()
}

/// What counts as an open task: the mark `tasks:Open`, or a task part not `done` or `cancelled`;
/// the module's own role does not count.
#[test]
fn open_tasks_are_marked_or_not_closed() {
    use crate::task::open_task;
    assert!(!open_task(&part("p")));
    assert!(open_task(&tasked(part("p"), "open", "", true)));
    assert!(open_task(&tasked(part("p"), "waiting", "", false)));
    assert!(open_task(&tasked(part("p"), "in_progress", "audit:reviewer", false)));
    assert!(!open_task(&tasked(part("p"), "done", "", false)));
    assert!(!open_task(&tasked(part("p"), "cancelled", "", false)));
    assert!(!open_task(&tasked(part("p"), "open", "dms:preparationResponsible", true)));
    // the mark alone (a task part the reader does not see in full)
    let mut v = part("p");
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Open" }));
    assert!(open_task(&v));
}

/// `retry {what: unpack}` does not delete a part with an open task, or a part whose image carries
/// one: `dms.open_tasks` (409) names those the caller may read, counts them, says `moreHidden` for
/// others, and gives the hint; nothing is written. A closed task goes with its part as before.
#[test]
fn retry_unpack_refuses_parts_with_open_tasks() {
    let system = carrier(doc("application/zip", json!({ "parts": ["p1", "p2"] })))
        .with("p1", part("p1"))
        .with("p2", tasked(part("p2"), "open", "", true));
    let caller = clerk().with("p2", json!({ "id": "p2" }));
    let e = retry(&caller, &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    let v = err(&e);
    assert_eq!(v["error_id"], "dms.open_tasks", "{e}");
    assert_eq!(status_of("dms.open_tasks"), 409);
    assert_eq!(
        (
            v["params"]["id"].clone(),
            v["params"]["objects"].clone(),
            v["params"]["count"].clone()
        ),
        (json!(ID), json!(["p2"]), json!(1)),
        "{e}"
    );
    assert_eq!(v["params"].get("moreHidden"), None, "{e}");
    assert!(v["hint"].as_str().unwrap().contains("detach"), "{e}");
    assert!(system.orders.borrow().is_empty(), "nothing deleted");

    // a caller who cannot read the part: counted nowhere, `moreHidden`
    let e = retry(&clerk(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    let v = err(&e);
    assert_eq!(
        (
            v["params"]["objects"].clone(),
            v["params"]["count"].clone(),
            v["params"]["moreHidden"].clone()
        ),
        (json!([]), json!(0), json!(true)),
        "{e}"
    );
    assert!(system.orders.borrow().is_empty());

    // an image of a part with an open task (no mark, status waiting): the part would take it along
    let mut p1 = part("p1");
    p1["references"]["images"] = json!(["i1"]);
    let system = carrier(doc("application/zip", json!({ "parts": ["p1"] })))
        .with("p1", p1)
        .with("i1", tasked(image("i1"), "waiting", "", false));
    let caller = clerk().with("i1", json!({ "id": "i1" }));
    let e = retry(&caller, &system, &json!({ "id": ID, "what": "unpack" })).unwrap_err();
    assert_eq!(err(&e)["params"]["objects"], json!(["i1"]), "{e}");
    assert!(system.orders.borrow().is_empty());

    // a closed task, and the module's own role, go as before
    let system = carrier(doc("application/zip", json!({ "parts": ["p1", "p2"] })))
        .with("p1", tasked(part("p1"), "done", "", false))
        .with("p2", tasked(part("p2"), "open", "dms:preparationResponsible", true));
    retry(&clerk(), &system, &json!({ "id": ID, "what": "unpack" })).unwrap();
    let ops = system.ops();
    assert_eq!(crate::blocked::deleted_ids(&ops), vec!["p1", "p2"], "{ops:?}");
    assert!(ops.contains(&json!({ "op": "detach", "id": "p2", "type": "tasks:Task" })));
}

/// `retry {what: render}` does not delete an image with an open task: `dms.open_tasks`, nothing
/// written (the record is not reset either).
#[test]
fn retry_render_refuses_images_with_open_tasks() {
    let rec = json!({ "id": "rrec-1", "_version": 3, "types": [{ "type": "dms:RenderRecord" }],
                      "parts": [{ "type": "dms:RenderRecord", "attributes": { "documentId": ID, "mediaType": "application/pdf" } }],
                      "references": { "document": [ID] } });
    let mut system = carrier(doc("application/pdf", json!({ "images": ["i1", "i2"] })))
        .with("i1", image("i1"))
        .with("i2", tasked(image("i2"), "open", "", true))
        .with("rrec-1", rec.clone());
    system.query_items.push(rec);
    let caller = clerk().with("i2", json!({ "id": "i2" }));
    let e = retry(&caller, &system, &json!({ "id": ID, "what": "render" })).unwrap_err();
    let v = err(&e);
    assert_eq!(v["error_id"], "dms.open_tasks", "{e}");
    assert_eq!(v["params"]["objects"], json!(["i2"]), "{e}");
    assert!(system.orders.borrow().is_empty(), "nothing written");
    // with the task closed the images go
    system.views.insert("i2".into(), tasked(image("i2"), "done", "", false));
    retry(&caller, &system, &json!({ "id": ID, "what": "render" })).unwrap();
    assert_eq!(crate::blocked::deleted_ids(&system.ops()), vec!["i1", "i2"]);
}

/// The parts of earlier content (`addParts`, `finishUnpack`, `upgradeStock`): one with an open
/// task stays, as a frozen one, and is named with the referenced parts; the others go.
#[test]
fn parts_of_earlier_content_with_open_tasks_stay() {
    let p2 = tasked(part("p2"), "open", "", true);
    let mut system = carrier(doc("application/zip", json!({ "parts": ["p1", "p2"] })))
        .with("p1", part("p1"))
        .with("p2", p2.clone());
    system.query_items = vec![part("p1"), p2];
    let p = crate::unpack::leftovers(&system, ID, Some("abc"), &HashSet::new()).unwrap();
    assert_eq!(crate::blocked::deleted_ids(&p.ops), vec!["p1"]);
    assert_eq!(p.referenced.items, vec!["p2".to_string()]);
    assert!(p.open_tasks.is_empty());
}
