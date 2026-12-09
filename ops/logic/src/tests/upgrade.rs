use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::fake::{Fake, atomically};
use crate::mdplain::{Plain, cut};
use crate::upgrade::{
    Cursor, DOCUMENTS_PER_SECTION, NOTE_STAGE_UNKNOWN, Run, Skip, Step, carried_render_values, carried_unpack_state, carried_unpack_values,
    section, upgrade_stock,
};

const PDF: &str = "application/pdf";
const JPEG: &str = "image/jpeg";
const PNG: &str = "image/png";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const ZIP: &str = "application/zip";
const MAIL: &str = "message/rfc822";
const MD: &str = "# Invoice\n\n![Logo](images/logo.png/logo.png)\n\nTotal: 10";
const TRIED: &str = "2026-01-02T03:04:05Z";

/// A clerk in the module room `r-dms`.
fn clerk() -> Fake {
    Fake {
        rooms: json!({ "dms": "r-dms" }),
        room_ids: vec!["r-dms".into()],
        may_on: vec![("r-dms".into(), "create@dms:Binder".into())],
        ..Fake::default()
    }
}

/// Adds the numbers of `part` to those of `total`, key by key.
fn add(total: &mut Value, part: &Value) {
    match (total, part) {
        (Value::Object(t), Value::Object(p)) => {
            for (k, v) in p {
                if k == "more" || k == "next" {
                    continue;
                }
                add(t.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (t, Value::Number(n)) => *t = json!(t.as_u64().unwrap_or(0) + n.as_u64().unwrap()),
        (t, v) => *t = v.clone(),
    }
}

/// Calls `upgradeStock` until the answer has no `more`, each call an order of its own (applied
/// before the next). Returns the summed counters, the number of calls and of orders.
fn upgrade_all(f: &mut Fake) -> (Value, usize, usize) {
    let c = clerk();
    let mut params = json!({});
    let (mut total, mut calls, mut orders) = (json!({}), 0, 0);
    loop {
        let out = upgrade_stock(&c, f, &params).unwrap();
        calls += 1;
        orders += f.orders.borrow().len();
        apply(f);
        add(&mut total, &out);
        match out.get("next") {
            Some(n) => {
                assert_eq!(out["more"], true);
                params = json!({ "next": n });
            }
            None => return (total, calls, orders),
        }
        assert!(calls < 1000, "no end");
    }
}

/// Calls `upgradeStock` from `params` until the answer has no `more`, as [`upgrade_all`]. Returns
/// the last answer and the summed counters.
fn run_to_end(f: &mut Fake, params: Value) -> (Value, Value) {
    let c = clerk();
    let mut params = params;
    let mut total = json!({});
    for _ in 0..1000 {
        let out = upgrade_stock(&c, f, &params).unwrap();
        apply(f);
        add(&mut total, &out);
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => return (out, total),
        }
    }
    panic!("no end")
}

/// The rendering records of the document `id` in the views.
fn records_of(f: &Fake, id: &str) -> usize {
    f.views
        .values()
        .filter(|v| v["types"][0]["type"] == "dms:RenderRecord" && v["parts"][0]["attributes"]["documentId"] == id)
        .count()
}

/// The failure marks in the views, as `(objectId, step)`, sorted.
fn marks(f: &Fake) -> Vec<(String, String)> {
    let mut m: Vec<(String, String)> = f
        .views
        .values()
        .filter(|v| v["types"][0]["type"] == "dms:UpgradeFailure")
        .map(|v| {
            let a = &v["parts"][0]["attributes"];
            (a["objectId"].as_str().unwrap().into(), a["step"].as_str().unwrap().into())
        })
        .collect();
    m.sort();
    m
}

/// A document with content of `media` (none for `None`).
fn doc(id: &str, media: Option<&str>) -> Value {
    let mut v = json!({ "id": id, "rooms": ["r-dms"], "types": [{ "type": "dms:Document" }],
            "parts": [{ "type": "dms:Document", "attributes": { "title": id } }], "texts": [], "references": {} });
    if let Some(m) = media {
        v["content"] = json!({ "sha256": format!("sha-{id}"), "mediaType": m });
    }
    v
}

fn frozen(mut v: Value) -> Value {
    v["frozen"] = json!(true);
    v
}

/// An attached type of an earlier version with its attributes.
fn attached(mut v: Value, type_: &str, attrs: Value) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": type_ }));
    v["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "type": type_, "attributes": attrs }));
    v
}

fn rendition(v: Value, stage: &str, outcome: &str, tries: i64) -> Value {
    attached(
        v,
        "dms:Rendition",
        json!({ "mdStage": stage, "mdOutcome": outcome, "mdTries": tries, "mdTriedAt": TRIED, "mdTool": "tool" }),
    )
}

fn unpack_state(mut v: Value, state: &str) -> Value {
    v["parts"][0]["attributes"]["unpackState"] = json!(state);
    v
}

fn concerns(mut v: Value, binder: &str) -> Value {
    v["references"]["concerns"] = json!([binder]);
    v
}

fn binder(id: &str, documents: &[&str], items: &[&str]) -> Value {
    json!({ "id": id, "rooms": ["r-dms"], "types": [{ "type": "dms:Binder" }],
            "parts": [{ "type": "dms:Binder", "attributes": { "name": id } }],
            "references": { "documents": documents, "items": items } })
}

/// The carrier in a tenant with these objects and `md` at the documents named in `with_md`.
fn tenant(objects: Vec<Value>, with_md: &[&str]) -> Fake {
    let mut f = Fake {
        typed_queries: true,
        ..Fake::default()
    };
    for mut v in objects {
        let id = v["id"].as_str().unwrap().to_string();
        if with_md.contains(&id.as_str()) {
            v["texts"] = json!(["dms:md"]);
            f.texts.insert((id.clone(), "dms:md".into()), MD.into());
        }
        f.views.insert(id, v);
    }
    sync(&mut f);
    f
}

/// The query items as the views stand, ordered by id (the kernel orders by id).
fn sync(f: &mut Fake) {
    let mut items: Vec<Value> = f.views.values().cloned().collect();
    items.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    f.query_items = items;
}

/// Applies the orders to the views as the kernel would, then forgets them.
fn apply(f: &mut Fake) {
    let orders: Vec<Value> = f.orders.borrow_mut().drain(..).collect();
    // new ids never repeat, also after objects were deleted
    let mut n = f
        .views
        .keys()
        .filter_map(|k| k.strip_prefix("new-")?.parse::<usize>().ok())
        .max()
        .unwrap_or(0)
        .max(f.views.len());
    for order in orders {
        let mut locals: HashMap<String, String> = HashMap::new();
        for op in order.get("ops").unwrap_or(&order).as_array().unwrap() {
            let kind = op["op"].as_str().unwrap();
            // the kernel refuses these at a frozen object (object.frozen), and the whole order with them
            let target = match kind {
                "detach" | "update" | "unlink" => Some(resolve(&locals, &op["id"])),
                "link" => Some(resolve(&locals, &op["from"])),
                _ => None,
            };
            if let Some(t) = target {
                assert!(
                    f.views.get(&t).is_none_or(|v| v["frozen"] != true),
                    "{kind} at the frozen {t}: {op}"
                );
            }
            match kind {
                "create" => {
                    n += 1;
                    let id = format!("new-{n:03}");
                    let (t, attrs) = op["types"].as_object().unwrap().iter().next().unwrap();
                    let v = json!({ "id": id, "types": [{ "type": t }], "parts": [{ "type": t, "attributes": attrs }], "references": {} });
                    f.views.insert(id.clone(), v);
                    locals.insert(op["ref"].as_str().unwrap().into(), id);
                }
                "link" => {
                    let (from, to) = (resolve(&locals, &op["from"]), resolve(&locals, &op["to"]));
                    let end = op["reference"].as_str().unwrap().rsplit('.').next().unwrap().to_string();
                    let refs = &mut f.views.get_mut(&from).unwrap()["references"];
                    if refs.get(&end).is_none() {
                        refs[&end] = json!([]);
                    }
                    refs[&end].as_array_mut().unwrap().push(json!(to));
                }
                "unlink" => {
                    let (id, end, target) = (
                        resolve(&locals, &op["id"]),
                        op["end"].as_str().unwrap(),
                        op["target"].as_str().unwrap(),
                    );
                    f.views.get_mut(&id).unwrap()["references"][end]
                        .as_array_mut()
                        .unwrap()
                        .retain(|x| x.as_str() != Some(target));
                    if end == "concerns" {
                        f.views.get_mut(target).unwrap()["references"]["documents"]
                            .as_array_mut()
                            .unwrap()
                            .retain(|x| x.as_str() != Some(id.as_str()));
                    }
                }
                "detach" => {
                    let v = f.views.get_mut(op["id"].as_str().unwrap()).unwrap();
                    let t = op["type"].clone();
                    v["types"].as_array_mut().unwrap().retain(|x| x["type"] != t);
                    v["parts"].as_array_mut().unwrap().retain(|x| x["type"] != t);
                }
                "update" => {
                    let v = f.views.get_mut(op["id"].as_str().unwrap()).unwrap();
                    for (t, attrs) in op["types"].as_object().unwrap() {
                        let part = v["parts"].as_array_mut().unwrap().iter_mut().find(|p| p["type"] == *t).unwrap();
                        let a = part["attributes"].as_object_mut().unwrap();
                        for (k, x) in attrs.as_object().unwrap() {
                            if x.is_null() {
                                a.remove(k);
                            } else {
                                a.insert(k.clone(), x.clone());
                            }
                        }
                    }
                }
                "text" => {
                    let id = op["id"].as_str().unwrap().to_string();
                    let t = op["textType"].as_str().unwrap().to_string();
                    let v = f.views.get_mut(&id).unwrap();
                    let texts = v["texts"].as_array_mut().unwrap();
                    texts.retain(|x| x.as_str() != Some(t.as_str()));
                    match op["content"].as_str() {
                        Some(c) => {
                            texts.push(json!(t));
                            f.texts.insert((id, t), c.to_string());
                        }
                        None => {
                            f.texts.remove(&(id, t));
                        }
                    }
                }
                "delete" => {
                    f.views.remove(&resolve(&locals, &op["id"]));
                }
                other => panic!("the test does not apply {other}"),
            }
        }
    }
    sync(f);
}

/// The id a local name of an order stands for.
fn resolve(locals: &HashMap<String, String>, x: &Value) -> String {
    let s = x.as_str().unwrap();
    locals.get(s).cloned().unwrap_or_else(|| s.to_string())
}

fn plain(md: &str) -> String {
    let Plain::Text(t) = cut(md) else { panic!("text expected") };
    t
}

/// The stock of an earlier version: old records at documents, frozen ones among them, documents
/// without records, archives with old states, binders over `concerns`.
fn stock() -> Fake {
    tenant(
        vec![
            concerns(rendition(doc("d01", Some(PDF)), "ocr", "ok", 1), "b1"),
            rendition(doc("d02", Some(JPEG)), "ocr", "ok", 1),
            rendition(doc("d03", Some(JPEG)), "ocr", "poor", 1),
            concerns(rendition(doc("d04", Some(DOCX)), "docling", "ok", 1), "b2"),
            rendition(doc("d05", Some(PDF)), "ocr", "failed", 3),
            concerns(frozen(rendition(doc("d06", Some(PDF)), "text", "ok", 1)), "b1"),
            unpack_state(doc("d07", Some(ZIP)), "started"),
            unpack_state(
                attached(
                    doc("d08", Some(ZIP)),
                    "dms:UnpackAttempt",
                    json!({ "unpackOutcome": "ok", "unpackParts": 2, "unpackBytes": 20, "unpackTries": 1, "unpackTriedAt": TRIED }),
                ),
                "started",
            ),
            unpack_state(doc("d09", Some(ZIP)), "waiting"),
            frozen(doc("d10", Some(PDF))),
            doc("d11", Some(PDF)),
            doc("d12", Some(DOCX)),
            doc("d13", Some(MAIL)),
            doc("d14", Some(PNG)),
            frozen(attached(
                doc("d15", Some(ZIP)),
                "dms:UnpackAttempt",
                json!({ "unpackOutcome": "failed", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1 }),
            )),
            binder("b1", &["d01", "d06"], &[]),
            frozen(binder("b2", &["d04"], &[])),
        ],
        &["d01", "d02", "d03", "d04", "d06", "d11", "d12"],
    )
}

/// The record a create in the orders makes for `id`, as `(type, attributes)`.
fn created_for(f: &Fake, id: &str) -> Vec<(String, Map<String, Value>)> {
    f.ops()
        .iter()
        .filter(|o| o["op"] == "create")
        .filter_map(|o| {
            let (t, a) = o["types"].as_object()?.iter().next()?;
            (a["documentId"] == id).then(|| (t.clone(), a.as_object().unwrap().clone()))
        })
        .collect()
}

/// Every step on the stock, the counters, and a second run that writes nothing.
#[test]
fn the_stock_comes_over_and_a_second_run_writes_nothing() {
    let mut f = stock();
    let out = upgrade_stock(&clerk(), &f, &json!({})).unwrap();
    assert_eq!(
        out,
        json!({
            "renderRecords": { "created": 6, "existing": 0, "withoutRecord": 0, "detached": 5, "frozen": 1, "doclingBacklog": 4 },
            "unpackRecords": { "created": 4, "existing": 0, "withoutRecord": 0, "detached": 1, "stateEnded": 3, "frozen": 1, "waiting": 1, "stale": 1 },
            "missingRecords": { "render": 2, "unpack": 0, "stageUnknown": 1 },
            "mdplain": { "checked": 7, "written": 7 },
            "binders": { "linked": 2, "present": 0, "unlinked": 1, "frozenDocuments": 1, "frozenBinders": 1, "frozenBinderLinks": 1 },
            "frozenSkipped": 4,
            "doclingBacklog": 5,
            "failed": 0,
            "failures": { "marked": 0, "cleared": 0, "unmarked": 0 },
            "more": true,
            "next": { "step": "report", "after": null },
        })
    );
    // the old record comes over: created, linked and detached in one order
    let first = f.orders.borrow()[0].clone();
    assert_eq!(
        first,
        json!([
            { "op": "create", "ref": "dms-rr-d01", "room": crate::WORK_ROOM, "types": { "dms:RenderRecord": {
                "mdStage": "ocr", "mdOutcome": "ok", "mdTries": 1, "mdTriedAt": TRIED, "mdTool": "tool",
                "documentId": "d01", "mediaType": PDF, "hasMd": true, "doclingBacklog": true } } },
            { "op": "link", "reference": "dms:RenderRecord.document", "from": "dms-rr-d01", "to": "d01" },
            { "op": "detach", "id": "d01", "type": "dms:Rendition" },
        ])
    );
    // the backlog of docling: PDF and JPEG after OCR ok, JPEG after OCR poor, a frozen PDF after its
    // text layer; not a DOCX, not a record with failed
    for (id, backlog) in [
        ("d01", true),
        ("d02", true),
        ("d03", true),
        ("d04", false),
        ("d05", false),
        ("d06", true),
    ] {
        let c = created_for(&f, id);
        assert_eq!(c.len(), 1, "{id}");
        assert_eq!(c[0].1.get("doclingBacklog") == Some(&json!(true)), backlog, "{id}");
    }
    // three times failed comes over unchanged
    let d05 = &created_for(&f, "d05")[0].1;
    assert_eq!(
        (d05["mdOutcome"].clone(), d05["mdTries"].clone(), d05["hasMd"].clone()),
        (json!("failed"), json!(3), json!(false))
    );
    // no record of the stock is closed for docling
    assert!(f.ops().iter().all(|o| !o.to_string().contains("doclingOutcome")));
    // a frozen document gets its record, and keeps the old one
    assert!(
        f.ops()
            .iter()
            .all(|o| !(o["op"] == "detach" && (o["id"] == "d06" || o["id"] == "d15")))
    );
    assert_eq!(created_for(&f, "d15")[0].0, "dms:UnpackRecord");
    // unpacking: started without an attempt is stale, with one no state, waiting stays
    let state = |id: &str| created_for(&f, id)[0].1.get("unpackState").cloned();
    assert_eq!(state("d07"), Some(json!("stale")));
    assert_eq!(state("d08"), None);
    assert_eq!(state("d09"), Some(json!("waiting")));
    assert_eq!(created_for(&f, "d08")[0].1["unpackOutcome"], "ok");
    // missing records: a frozen PDF without md, a PNG; a PDF with md as stage unknown; no DOCX with
    // md, no mail
    assert_eq!(created_for(&f, "d10")[0].1["hasMd"], false);
    assert_eq!(created_for(&f, "d14")[0].1["mediaType"], PNG);
    let d11 = &created_for(&f, "d11")[0].1;
    assert_eq!(
        (
            d11["hasMd"].clone(),
            d11["mdNote"].clone(),
            d11["doclingBacklog"].clone(),
            d11.get("mdStage")
        ),
        (json!(true), json!(NOTE_STAGE_UNKNOWN), json!(true), None)
    );
    assert!(created_for(&f, "d12").is_empty() && created_for(&f, "d13").is_empty());
    // mdplain cut from md, also at the frozen document
    assert!(
        f.ops()
            .contains(&json!({ "op": "text", "id": "d06", "textType": "dms:mdplain", "content": plain(MD) }))
    );
    // binders: both documents into items; the link concerns ends only at the document not frozen
    let binder_ops: Vec<Value> = f
        .ops()
        .into_iter()
        .filter(|o| o["reference"] == "dms:Binder.items" || o["end"] == "concerns")
        .collect();
    assert_eq!(
        binder_ops,
        vec![
            json!({ "op": "link", "reference": "dms:Binder.items", "from": "b1", "to": "d01" }),
            json!({ "op": "unlink", "id": "d01", "end": "concerns", "target": "b1" }),
            json!({ "op": "link", "reference": "dms:Binder.items", "from": "b1", "to": "d06" }),
        ]
    );

    // the second run: nothing to write; what stays at frozen objects is counted again
    apply(&mut f);
    let again = upgrade_stock(&clerk(), &f, &json!({})).unwrap();
    assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
    assert_eq!(
        again,
        json!({
            "renderRecords": { "created": 0, "existing": 1, "withoutRecord": 0, "detached": 0, "frozen": 1, "doclingBacklog": 0 },
            "unpackRecords": { "created": 0, "existing": 1, "withoutRecord": 0, "detached": 0, "stateEnded": 0, "frozen": 1, "waiting": 0, "stale": 0 },
            "missingRecords": { "render": 0, "unpack": 0, "stageUnknown": 0 },
            "mdplain": { "checked": 7, "written": 0 },
            "binders": { "linked": 0, "present": 1, "unlinked": 0, "frozenDocuments": 1, "frozenBinders": 1, "frozenBinderLinks": 1 },
            "frozenSkipped": 4,
            "doclingBacklog": 0,
            "failed": 0,
            "failures": { "marked": 0, "cleared": 0, "unmarked": 0 },
            "more": true,
            "next": { "step": "report", "after": null },
        })
    );
}

/// From each step on, twice (a section goes on into the steps after it): the second time nothing
/// is written.
#[test]
fn every_step_is_repeatable_on_its_own() {
    // the report only reads
    for step in Step::ALL.into_iter().filter(|s| *s != Step::Report) {
        let mut f = stock();
        let mut run = Run::default();
        let mut cursor = Some(Cursor::start(step));
        while let Some(c) = cursor.filter(|c| c.step == step) {
            cursor = section(&f, &mut run, c).unwrap();
        }
        assert!(!f.orders.borrow().is_empty(), "{step:?} writes the first time");
        apply(&mut f);
        let mut run = Run::default();
        let mut cursor = Some(Cursor::start(step));
        while let Some(c) = cursor.filter(|c| c.step == step) {
            cursor = section(&f, &mut run, c).unwrap();
        }
        assert!(f.orders.borrow().is_empty(), "{step:?} writes again: {:?}", f.orders.borrow());
    }
}

/// The backlog of docling: exactly the records docling after an earlier stage would take as
/// current work.
#[test]
fn the_backlog_takes_what_docling_after_would_take() {
    let cases = [
        (PDF, "ocr", "ok", true, true),
        (PDF, "text", "ok", true, true),
        (PDF, "text", "poor", true, true),
        (JPEG, "ocr", "ok", true, true),
        (JPEG, "ocr", "poor", true, true),
        (PDF, "ocr", "poor", false, false),
        (JPEG, "ocr", "poor", false, false),
        (PDF, "ocr", "failed", false, false),
        (PDF, "docling", "ok", true, false),
        (DOCX, "docling", "ok", true, false),
        (DOCX, "text", "ok", true, false),
    ];
    for (media, stage, outcome, md, backlog) in cases {
        let mut v = rendition(doc("d01", Some(media)), stage, outcome, 1);
        if md {
            v["texts"] = json!(["dms:md"]);
        }
        let values = carried_render_values(&v, "d01", media);
        assert_eq!(values["hasMd"], json!(md));
        assert_eq!(
            values.get("doclingBacklog") == Some(&json!(true)),
            backlog,
            "{media} {stage} {outcome} md {md}"
        );
        assert!(values.get("doclingOutcome").is_none());
    }
}

/// The state of an unpacking record from the old state and attempt; the fields of the attempt come
/// over, the counts default to 0.
#[test]
fn unpack_states_come_over() {
    assert_eq!(carried_unpack_state(Some("waiting"), true), Some("waiting"));
    assert_eq!(carried_unpack_state(Some("waiting"), false), Some("waiting"));
    assert_eq!(carried_unpack_state(Some("started"), true), None);
    assert_eq!(carried_unpack_state(Some("started"), false), Some("stale"));
    assert_eq!(carried_unpack_state(None, true), None);
    let v = carried_unpack_values(&doc("d07", Some(ZIP)), "d07", Some("stale"));
    assert_eq!(
        Value::Object(v),
        json!({ "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0, "documentId": "d07", "unpackState": "stale" })
    );
}

/// At most 50 objects per section; the cursor goes on after the last one, as JSON too.
#[test]
fn sections_take_at_most_50_objects_and_go_on() {
    let docs: Vec<Value> = (1..=120)
        .map(|i| rendition(doc(&format!("d{i:03}"), Some(PDF)), "ocr", "failed", 3))
        .collect();
    let f = tenant(docs, &[]);
    let mut run = Run::default();
    let next = section(&f, &mut run, Cursor::first()).unwrap().unwrap();
    assert_eq!(
        next,
        Cursor {
            step: Step::RenderRecords,
            after: Some("d050".into()),
            within: None,
            skip: vec![],
            tally: None,
        }
    );
    assert_eq!(f.orders.borrow().len(), DOCUMENTS_PER_SECTION);
    assert_eq!(Cursor::from_state(&next.to_state()), Some(next.clone()));
    assert_eq!(next.to_state(), json!({ "step": "renderRecords", "after": "d050" }));
    assert_eq!(Cursor::from_state(&json!({ "step": "unknown" })), None);
    let within = Cursor {
        step: Step::Binders,
        after: Some("b1".into()),
        within: Some(("b2".into(), 7)),
        skip: vec![],
        tally: None,
    };
    assert_eq!(
        within.to_state(),
        json!({ "step": "binders", "after": "b1", "binder": "b2", "at": 7 })
    );
    assert_eq!(Cursor::from_state(&within.to_state()), Some(within));
    assert_eq!(Cursor::from_state(&json!({ "step": "mdplain", "binder": "b2", "at": 7 })), None);
    // call after call to the end: 120 records, then 120 documents in each of the two steps over
    // documents
    let mut f = tenant(
        (1..=120)
            .map(|i| rendition(doc(&format!("d{i:03}"), Some(PDF)), "ocr", "failed", 3))
            .collect(),
        &[],
    );
    let (out, calls, orders) = upgrade_all(&mut f);
    assert_eq!(out["renderRecords"]["created"], 120);
    assert_eq!(out["renderRecords"]["detached"], 120);
    assert_eq!(calls, 9, "360 objects in calls of 50, and the report");
    assert_eq!(orders, 120);
    // from the start again: nothing to write
    let (again, _, orders) = upgrade_all(&mut f);
    assert_eq!((again["renderRecords"]["created"].clone(), orders), (json!(0), 0));
}

/// The step for `mdplain` reads no further document once 8 MiB of `md` and `mdplain` are read.
#[test]
fn a_section_reads_at_most_8_mib_of_md() {
    let big = "word ".repeat(3 * 1024 * 1024 / 5);
    let mut f = tenant((1..=4).map(|i| doc(&format!("d{i:03}"), Some(DOCX))).collect(), &[]);
    for i in 1..=4 {
        let id = format!("d{i:03}");
        f.views.get_mut(&id).unwrap()["texts"] = json!(["dms:md"]);
        f.texts.insert((id, "dms:md".into()), big.clone());
    }
    sync(&mut f);
    let mut run = Run::default();
    let next = section(&f, &mut run, Cursor::start(Step::Mdplain)).unwrap().unwrap();
    assert_eq!(
        next,
        Cursor {
            step: Step::Mdplain,
            after: Some("d003".into()),
            within: None,
            skip: vec![],
            tally: None,
        }
    );
    assert_eq!(run.report.mdplain_written, 3);
    // `mdplain` read counts too: with 3 MiB of it at each document, two documents fill the budget
    apply(&mut f);
    let mut run = Run::default();
    let next = section(&f, &mut run, Cursor::start(Step::Mdplain)).unwrap().unwrap();
    assert_eq!(next.after.as_deref(), Some("d002"));
    assert_eq!((run.report.mdplain_checked, run.report.mdplain_written), (2, 0));
}

/// A binder frozen under an earlier version keeps its documents in `concerns`: nothing is linked or
/// ended, and they are counted. A frozen document is put into `items` and keeps its `concerns`.
#[test]
fn frozen_binders_and_frozen_documents_are_counted() {
    let f = tenant(
        vec![
            concerns(frozen(doc("d01", Some(PDF))), "b1"),
            concerns(doc("d02", Some(PDF)), "b1"),
            concerns(doc("d03", Some(PDF)), "b2"),
            concerns(doc("d04", Some(PDF)), "b2"),
            binder("b1", &["d01", "d02"], &["d02"]),
            frozen(binder("b2", &["d03", "d04"], &[])),
        ],
        &[],
    );
    let mut run = Run::default();
    // the report follows in a call of its own
    assert_eq!(
        section(&f, &mut run, Cursor::start(Step::Binders)).unwrap(),
        Some(Cursor::start(Step::Report))
    );
    let r = &run.report;
    assert_eq!(
        (r.binders_linked, r.binders_present, r.binders_unlinked, r.binders_frozen_documents),
        (1, 1, 1, 1)
    );
    assert_eq!((r.binders_frozen, r.binders_frozen_links, r.frozen_skipped()), (1, 2, 3));
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "link", "reference": "dms:Binder.items", "from": "b1", "to": "d01" }),
            json!({ "op": "unlink", "id": "d02", "end": "concerns", "target": "b1" }),
        ]
    );
}

/// The stock is brought over by an operation for a clerk in the module room, not by a lifecycle
/// hook; the carrier may write binders, to put documents into `items`.
#[test]
fn the_operation_is_declared() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "upgradeStock", impersonates: ["system"] }"#));
    assert!(
        !flat.contains(r#"on: "upgrade""#) && !flat.contains(r#"on: "activate""#),
        "no lifecycle hook"
    );
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(keeper.contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:Binder"], room: "root" }"#));
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition", "dms:UnpackAttempt"], room: "root" }"#)
    );
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains("dms_logic::upgrade_stock(&caller, &Kernel(&system), &params)"));
}

/// Only a clerk in the module room calls it; `next` must be one of its positions.
#[test]
fn only_a_clerk_in_the_module_room_brings_the_stock_over() {
    let f = stock();
    let mut elsewhere = clerk();
    elsewhere.may_on = vec![("r-x".into(), "create@dms:Binder".into())];
    let e = upgrade_stock(&elsewhere, &f, &json!({})).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(f.orders.borrow().is_empty());
    for next in [
        json!("renderRecords"),
        json!({ "step": "U" }),
        json!({ "step": "binders", "binder": "b1" }),
    ] {
        let e = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap_err();
        assert!(e.contains("dms.bad_params"), "{next}: {e}");
    }
    assert!(f.orders.borrow().is_empty());
}

/// The cases at the edges of the steps.
#[test]
fn edge_cases_of_the_steps() {
    let ur = |id: &str, doc: &str, attrs: Value| {
        let mut a = attrs;
        a["documentId"] = json!(doc);
        json!({ "id": id, "types": [{ "type": "dms:UnpackRecord" }], "parts": [{ "type": "dms:UnpackRecord", "attributes": a }], "references": {} })
    };
    let rr = |id: &str, doc: &str| {
        json!({ "id": id, "types": [{ "type": "dms:RenderRecord" }],
               "parts": [{ "type": "dms:RenderRecord", "attributes": { "documentId": doc, "mediaType": PDF, "hasMd": false, "mdTries": 0 } }],
               "references": {} })
    };
    let mut inner = doc("e02", Some(ZIP));
    inner["references"]["container"] = json!(["e01"]);
    let mut f = tenant(
        vec![
            // an archive in an archive not unpacked yet: waits
            doc("e01", Some(ZIP)),
            ur("rec-e01", "e01", json!({ "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 })),
            inner,
            // a mail and an unknown type with an old record: only detached
            rendition(doc("e03", Some(MAIL)), "text", "ok", 1),
            rendition(doc("e04", Some("application/x-unknown")), "text", "ok", 1),
            // a JPEG with md and no record
            doc("e05", Some(JPEG)),
            // an old record at a document that has a record already: only detached
            rendition(doc("e06", Some(PDF)), "ocr", "ok", 1),
            rr("rec-e06", "e06"),
            // waiting with an attached attempt
            unpack_state(
                attached(
                    doc("e07", Some(ZIP)),
                    "dms:UnpackAttempt",
                    json!({ "unpackOutcome": "partial", "unpackParts": 1, "unpackBytes": 1, "unpackTries": 1 }),
                ),
                "waiting",
            ),
            // a frozen document with only unpackState
            frozen(unpack_state(doc("e08", Some(ZIP)), "started")),
        ],
        &["e05"],
    );
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(
        out["renderRecords"],
        json!({ "created": 0, "existing": 1, "withoutRecord": 2, "detached": 3, "frozen": 0, "doclingBacklog": 0 })
    );
    assert_eq!(
        out["unpackRecords"],
        json!({ "created": 2, "existing": 0, "withoutRecord": 0, "detached": 1, "stateEnded": 1, "frozen": 1, "waiting": 1, "stale": 1 })
    );
    assert_eq!(out["missingRecords"], json!({ "render": 0, "unpack": 1, "stageUnknown": 1 }));
    let state_of = |doc: &str| {
        f.views
            .values()
            .find(|v| v["parts"][0]["type"] == "dms:UnpackRecord" && v["parts"][0]["attributes"]["documentId"] == doc)
            .map(|v| v["parts"][0]["attributes"].get("unpackState").cloned())
    };
    assert_eq!(state_of("e02"), Some(Some(json!("waiting"))), "the inner archive waits");
    assert_eq!(state_of("e07"), Some(Some(json!("waiting"))));
    assert_eq!(state_of("e08"), Some(Some(json!("stale"))));
    assert_eq!(f.views["e08"]["parts"][0]["attributes"]["unpackState"], "started", "frozen: stays");
    let e05: Vec<&Value> = f
        .views
        .values()
        .filter(|v| v["parts"][0]["type"] == "dms:RenderRecord" && v["parts"][0]["attributes"]["documentId"] == "e05")
        .collect();
    assert_eq!(e05.len(), 1);
    assert_eq!(e05[0]["parts"][0]["attributes"]["mdNote"], NOTE_STAGE_UNKNOWN);
    assert_eq!(e05[0]["parts"][0]["attributes"]["doclingBacklog"], true);
    for id in ["e03", "e04", "e06"] {
        assert!(!f.views[id]["types"].to_string().contains("dms:Rendition"), "{id}");
    }
}

/// A binder with more documents than a call handles, and more than the object view lists
/// (`referencesTruncated`): the calls go on within the binder; a frozen document stays at the
/// end and is passed over by the next call.
#[test]
fn a_large_binder_is_handled_over_several_calls() {
    let ids: Vec<String> = (1..=150).map(|i| format!("d{i:03}")).collect();
    let mut objects: Vec<Value> = ids
        .iter()
        .map(|i| {
            let d = concerns(doc(i, None), "b1");
            if i == "d005" { frozen(d) } else { d }
        })
        .collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let mut b1 = binder("b1", &refs, &refs[..120]);
    // the view lists only the first of each end; the fake pages the stored lists
    b1["referencesTruncated"] = json!(["documents", "items"]);
    objects.push(b1);
    let mut f = tenant(objects, &[]);
    let (out, calls, _) = upgrade_all(&mut f);
    assert_eq!(
        out["binders"],
        json!({ "linked": 30, "present": 120, "unlinked": 149, "frozenDocuments": 1, "frozenBinders": 0, "frozenBinderLinks": 0 })
    );
    assert!(calls > 3, "{calls}");
    assert_eq!(f.views["b1"]["references"]["documents"], json!(["d005"]));
    assert_eq!(f.views["b1"]["references"]["items"].as_array().unwrap().len(), 150);
    // again: the frozen document is present, nothing written
    let (again, _, orders) = upgrade_all(&mut f);
    assert_eq!((again["binders"]["present"].clone(), orders), (json!(1), 0));
}

const LOCKED: &str = r#"{"error_id":"lock.held","description":"locked","params":{},"status":409}"#;

/// A write that fails at one document takes back the whole call (the kernel has no savepoints):
/// the answer names the document and gives a `next` from the same position with the document in
/// `skip`. The call with that `next` writes the others, passes the document over and marks it in
/// the work room; the mark passes it over in the later steps and in later runs, until a run with
/// `retryFailed` clears it and tries again.
#[test]
fn a_failing_document_is_passed_over_and_marked() {
    let mut f = tenant(
        (1..=3)
            .map(|i| rendition(doc(&format!("d{i:02}"), Some(PDF)), "text", "ok", 1))
            .collect(),
        &[],
    );
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    let c = clerk();
    let e = atomically(&[&f], || upgrade_stock(&c, &f, &json!({}))).unwrap_err();
    let err: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(err["error_id"], "dms.upgrade_object_failed");
    assert_eq!(err["status"], 409);
    assert_eq!(err["params"]["id"], "d02");
    assert_eq!(err["params"]["step"], "renderRecords");
    assert_eq!(err["params"]["cause"]["error_id"], "lock.held");
    assert_eq!(
        err["params"]["next"],
        json!({ "step": "renderRecords", "after": null, "skip": [{ "step": "renderRecords", "id": "d02", "cause": "lock.held" }] })
    );
    assert!(err["params"]["hint"].is_string());
    assert!(f.orders.borrow().is_empty(), "nothing of the failed call is written");

    // the lock holds: the next call passes the document over in the first step, marks it, and the
    // mark passes it over in the step for missing records
    // the call ends with the document passed over: its mark and the work before it are written
    let next = err["params"]["next"].clone();
    let out = atomically(&[&f], || upgrade_stock(&c, &f, &json!({ "next": next }))).unwrap();
    assert_eq!((out["failed"].clone(), out["failedIds"].clone()), (json!(1), json!(["d02"])));
    assert_eq!(out["failures"], json!({ "marked": 1, "cleared": 0, "unmarked": 0 }));
    assert_eq!(out["renderRecords"]["created"], 1);
    assert_eq!(out["next"], json!({ "step": "renderRecords", "after": "d02" }));
    let mark = json!({ "op": "create", "ref": "dms-uf-d02", "room": crate::WORK_ROOM,
        "types": { "dms:UpgradeFailure": { "objectId": "d02", "step": "renderRecords", "cause": "lock.held" } } });
    assert!(f.ops().contains(&mark));
    apply(&mut f);
    // the rest of the run: the mark passes the document over in the later steps (counted in each,
    // listed once); the report follows in a call of its own, which only reads
    let out = atomically(&[&f], || upgrade_stock(&c, &f, &json!({ "next": out["next"] }))).unwrap();
    assert_eq!((out["failed"].clone(), out["failedIds"].clone()), (json!(2), json!(["d02"])));
    assert_eq!(out["renderRecords"]["created"], 1);
    assert_eq!(out["next"], json!({ "step": "report", "after": null }));
    assert!(created_for(&f, "d02").is_empty());
    assert_eq!(created_for(&f, "d03").len(), 1);
    apply(&mut f);
    let out = atomically(&[&f], || upgrade_stock(&c, &f, &json!({ "next": out["next"] }))).unwrap();
    assert!(f.orders.borrow().is_empty(), "the report only reads");
    assert_eq!((out["failed"].clone(), out["failedIds"].clone()), (json!(1), json!(["d02"])));
    assert!(out.get("next").is_none(), "{out}");
    f.fail_at = None;
    // a run from the start passes the marked document over and reports it again
    let (again, total) = run_to_end(&mut f, json!({}));
    assert_eq!(
        (
            total["renderRecords"]["created"].clone(),
            again["failed"].clone(),
            again["failedIds"].clone()
        ),
        (json!(0), json!(1), json!(["d02"]))
    );
    assert_eq!(records_of(&f, "d02"), 0);
    // with retryFailed the marks go first and the document comes over
    let (retried, total) = run_to_end(&mut f, json!({ "retryFailed": true }));
    assert_eq!(
        (
            total["renderRecords"]["created"].clone(),
            retried["failed"].clone(),
            total["failures"].clone()
        ),
        (json!(1), json!(0), json!({ "marked": 0, "cleared": 1, "unmarked": 0 }))
    );
    assert!(retried.get("failedIds").is_none());
    assert_eq!(records_of(&f, "d02"), 1);
    assert!(marks(&f).is_empty());
    let e = upgrade_stock(&c, &f, &json!({ "retryFailed": "yes" })).unwrap_err();
    assert!(e.contains("\"param\":\"retryFailed\""), "{e}");
}

/// A failing link of one document of a binder, in a call that began in an earlier step: the call is
/// taken back and names the document with its step; `next` starts where the call began, and the
/// entry of `skip` survives the step before the binders. The next call links the binder's other
/// documents and passes the failing one over, so the binder ends.
#[test]
fn a_failing_document_of_a_binder_is_passed_over() {
    let mut f = tenant(
        vec![
            concerns(doc("d01", Some(PDF)), "b1"),
            concerns(doc("d02", Some(PDF)), "b1"),
            concerns(doc("d03", Some(PDF)), "b1"),
            binder("b1", &["d01", "d02", "d03"], &[]),
        ],
        &[],
    );
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    let c = clerk();
    let start = json!({ "next": { "step": "mdplain", "after": null } });
    let e = atomically(&[&f], || upgrade_stock(&c, &f, &start)).unwrap_err();
    let err: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (err["params"]["id"].clone(), err["params"]["step"].clone()),
        (json!("d02"), json!("binders"))
    );
    assert_eq!(
        err["params"]["next"],
        json!({ "step": "mdplain", "after": null, "skip": [{ "step": "binders", "id": "d02", "cause": "lock.held" }] })
    );
    assert!(f.orders.borrow().is_empty());
    let next = err["params"]["next"].clone();
    let out = atomically(&[&f], || upgrade_stock(&c, &f, &json!({ "next": next }))).unwrap();
    assert_eq!((out["failed"].clone(), out["failedIds"].clone()), (json!(1), json!(["d02"])));
    assert_eq!(out["binders"]["linked"], 1);
    // d01 left the end `documents`, d02 stays: the next call goes on at position 1
    assert_eq!(out["next"], json!({ "step": "binders", "after": null, "binder": "b1", "at": 1 }));
    assert!(!f.ops().iter().any(|o| o["to"] == "d02" || o["id"] == "d02"));
    apply(&mut f);
    let out = atomically(&[&f], || upgrade_stock(&c, &f, &json!({ "next": out["next"] }))).unwrap();
    assert_eq!(out["binders"]["linked"], 1);
    assert_eq!(
        out["next"],
        json!({ "step": "report", "after": null }),
        "the binder and the step are done"
    );
    apply(&mut f);
    let out = upgrade_stock(&c, &f, &json!({ "next": out["next"] })).unwrap();
    assert!(out.get("next").is_none());
    assert_eq!((out["failed"].clone(), out["failedIds"].clone()), (json!(1), json!(["d02"])));
    assert_eq!(marks(&f), vec![("d02".to_string(), "binders".to_string())]);
    assert_eq!(f.views["b1"]["references"]["documents"], json!(["d02"]));
}

/// `skip` comes back in `next` while its objects are not reached, and is checked as part of `next`.
#[test]
fn skip_travels_in_next() {
    let c = Cursor {
        step: Step::Mdplain,
        after: Some("d01".into()),
        within: None,
        tally: None,
        skip: vec![
            Skip {
                step: Step::Binders,
                id: "d07".into(),
                cause: String::new(),
                unmarked: false,
            },
            Skip {
                step: Step::Mdplain,
                id: "d08".into(),
                cause: "lock.held".into(),
                unmarked: false,
            },
        ],
    };
    assert_eq!(
        c.to_state(),
        json!({ "step": "mdplain", "after": "d01", "skip": [{ "step": "binders", "id": "d07" }, { "step": "mdplain", "id": "d08", "cause": "lock.held" }] })
    );
    assert_eq!(Cursor::from_state(&c.to_state()), Some(c));
    for bad in [
        json!([1]),
        json!("d07"),
        json!(["d07"]),
        json!([{ "step": "nowhere", "id": "d07" }]),
        json!([{ "step": "binders" }]),
        json!([{ "step": "binders", "id": "d07", "cause": 5 }]),
    ] {
        assert_eq!(Cursor::from_state(&json!({ "step": "mdplain", "skip": bad })), None, "{bad}");
    }
    let many: Vec<Value> = (0..=DOCUMENTS_PER_SECTION)
        .map(|i| json!({ "step": "mdplain", "id": format!("d{i}") }))
        .collect();
    assert_eq!(Cursor::from_state(&json!({ "step": "mdplain", "skip": many })), None);
    // budget reached before the skipped object: it stays in next
    let f = tenant(
        (1..=60)
            .map(|i| rendition(doc(&format!("d{i:03}"), Some(PDF)), "text", "ok", 1))
            .collect(),
        &[],
    );
    let mut run = Run::default();
    let mut start = Cursor::first();
    let skip = Skip {
        step: Step::RenderRecords,
        id: "d055".into(),
        cause: "lock.held".into(),
        unmarked: false,
    };
    start.skip = vec![skip.clone()];
    let next = section(&f, &mut run, start).unwrap().unwrap();
    assert_eq!(next.skip, vec![skip]);
    let mut run = Run::default();
    let last = section(&f, &mut run, next).unwrap().unwrap();
    assert_eq!(run.report.failed_ids, vec!["d055".to_string()]);
    assert!(last.skip.is_empty(), "skip ends with its step");
}

/// One call creates many records: all orders of a call share one namespace of local names, so
/// each new record is named by its document.
#[test]
fn one_call_creates_several_records_under_their_own_names() {
    let f = stock();
    let c = clerk();
    atomically(&[&f], || upgrade_stock(&c, &f, &json!({}))).unwrap();
    let refs: Vec<String> = f
        .ops()
        .iter()
        .filter(|o| o["op"] == "create")
        .map(|o| o["ref"].as_str().unwrap().to_string())
        .collect();
    assert!(refs.len() > 1, "{refs:?}");
    let mut unique = refs.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), refs.len(), "{refs:?}");
    assert!(
        refs.contains(&"dms-rr-d01".to_string()) && refs.contains(&"dms-ur-d07".to_string()),
        "{refs:?}"
    );
}

/// Calls `upgradeStock` from `first` to the end as an operator would: each call is a kernel order
/// of its own; a call that fails (`dms.upgrade_object_failed`, `dms.upgrade_mark_failed`) writes
/// nothing, and the next call goes on from its `next`. Returns the last answer, the summed counters
/// of the successful calls and the errors of the failed calls.
fn upgrade_through_failures(f: &mut Fake, first: Value) -> (Value, Value, Vec<Value>) {
    let c = clerk();
    let mut params = first;
    let (mut total, mut errors, mut calls) = (json!({}), vec![], 0);
    loop {
        calls += 1;
        assert!(calls < 2000, "no end");
        let out = atomically(&[&*f], || upgrade_stock(&c, &*f, &params));
        match out {
            Err(e) => {
                let err: Value = serde_json::from_str(&e).unwrap();
                assert!(
                    ["dms.upgrade_object_failed", "dms.upgrade_mark_failed"].contains(&err["error_id"].as_str().unwrap()),
                    "{e}"
                );
                assert_eq!(err["status"], 409);
                assert!(f.orders.borrow().is_empty(), "the failed call writes nothing");
                let next = &err["params"]["next"];
                assert!(next["skip"].as_array().is_some_and(|s| s.len() <= 2), "{next}");
                params = json!({ "next": next });
                errors.push(err);
            }
            Ok(out) => {
                apply(f);
                add(&mut total, &out);
                match out.get("next") {
                    Some(n) => params = json!({ "next": n }),
                    None => return (out, total, errors),
                }
            }
        }
    }
}

/// The error ids and object ids of failed calls.
fn named(errors: &[Value]) -> Vec<(String, String)> {
    errors
        .iter()
        .map(|e| (e["error_id"].as_str().unwrap().into(), e["params"]["id"].as_str().unwrap().into()))
        .collect()
}

/// 120 objects fail, 20 in each step, in one run over 180 objects: the run ends, every failure is
/// marked once and reported, every other object comes over. A second run with `retryFailed`, once
/// the cause is gone, clears the marks and brings the 120 over too.
#[test]
fn a_run_with_120_failures_in_every_step_ends_and_a_retry_brings_them_over() {
    let attempt = json!({ "unpackOutcome": "ok", "unpackParts": 1, "unpackBytes": 1, "unpackTries": 1 });
    let mut objects = vec![];
    let mut with_md: Vec<String> = vec![];
    let mut binder_docs: Vec<String> = vec![];
    // per step 30 documents, the first 20 of them fail
    let ids = |p: &str| (0..30).map(move |i| format!("{p}{i:02}")).collect::<Vec<_>>();
    for id in ids("a") {
        objects.push(rendition(doc(&id, Some(PDF)), "text", "ok", 1));
    }
    for id in ids("b") {
        objects.push(attached(doc(&id, Some(ZIP)), "dms:UnpackAttempt", attempt.clone()));
    }
    for id in ids("c") {
        objects.push(unpack_state(doc(&id, Some(ZIP)), "waiting"));
    }
    for id in ids("d") {
        objects.push(doc(&id, Some(PDF)));
    }
    for id in ids("e") {
        objects.push(doc(&id, Some(DOCX)));
        with_md.push(id);
    }
    for id in ids("f") {
        objects.push(concerns(doc(&id, None), "x1"));
        binder_docs.push(id);
    }
    let refs: Vec<&str> = binder_docs.iter().map(String::as_str).collect();
    objects.push(binder("x1", &refs, &[]));
    let md: Vec<&str> = with_md.iter().map(String::as_str).collect();
    let mut f = tenant(objects, &md);
    let failing: Vec<String> = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .flat_map(|p| ids(p).into_iter().take(20))
        .collect();
    // a lock on the document; in the step for missing records, the record's creation fails (a lock
    // does not stop linking the record to the document)
    f.fail_on = failing
        .iter()
        .map(|id| {
            let at = if id.starts_with('d') { format!("dms-rr-{id}") } else { id.clone() };
            (at, LOCKED.to_string())
        })
        .collect();

    let (last, total, errors) = upgrade_through_failures(&mut f, json!({}));
    assert_eq!(errors.len(), 120, "each failure costs one call");
    let mut failed_ids: Vec<String> = named(&errors)
        .into_iter()
        .map(|(e, id)| {
            assert_eq!(e, "dms.upgrade_object_failed");
            id
        })
        .collect();
    failed_ids.sort();
    assert_eq!(failed_ids, failing, "each failing object once, under its own id");
    assert_eq!(last["failed"], 120);
    assert_eq!(last["failedIds"].as_array().unwrap().len(), crate::upgrade::MAX_FAILED_IDS);
    assert_eq!(total["failures"]["marked"], 120);
    assert_eq!(marks(&f).len(), 120);
    // every other object came over
    let ok = |p: &str| ids(p).into_iter().skip(20).collect::<Vec<_>>();
    for p in ["a", "b", "c", "d", "e", "f"] {
        for id in ok(p) {
            assert!(in_step(&f, &id), "{id} came over");
        }
    }
    for id in &failing {
        assert!(!in_step(&f, id), "{id} stays as it was");
    }

    // the cause is gone: a run with retryFailed clears the marks and brings the rest over
    f.fail_on.clear();
    let (last, total, errors) = upgrade_through_failures(&mut f, json!({ "retryFailed": true }));
    assert!(errors.is_empty());
    assert_eq!(
        (last["failed"].clone(), total["failures"].clone()),
        (json!(0), json!({ "marked": 0, "cleared": 120, "unmarked": 0 }))
    );
    assert!(last.get("failedIds").is_none());
    assert!(!f.views.values().any(|v| v["types"][0]["type"] == "dms:UpgradeFailure"));
    for p in ["a", "b", "c", "d", "e", "f"] {
        for id in ids(p) {
            assert!(in_step(&f, &id), "{id} came over on the retry");
        }
    }
}

/// Whether the object of the test with 120 failures came over in its step (its id begins with the
/// letter of the step).
fn in_step(f: &Fake, id: &str) -> bool {
    let has = |t: &str| f.views[id]["types"].as_array().unwrap().iter().any(|x| x["type"] == t);
    let records = |t: &str| {
        f.views
            .values()
            .filter(|v| v["types"][0]["type"] == t && v["parts"][0]["attributes"]["documentId"] == id)
            .count()
    };
    match &id[..1] {
        "a" => !has("dms:Rendition") && records("dms:RenderRecord") == 1,
        "b" => !has("dms:UnpackAttempt") && records("dms:UnpackRecord") == 1,
        "c" => f.views[id]["parts"][0]["attributes"].get("unpackState").is_none() && records("dms:UnpackRecord") == 1,
        "d" => records("dms:RenderRecord") == 1,
        "e" => f.texts.contains_key(&(id.to_string(), "dms:mdplain".to_string())),
        _ => f.views["x1"]["references"]["items"]
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x == id)),
    }
}

const REFUSED: &str = r#"{"error_id":"order.too_large","description":"refused","params":{},"status":409}"#;

/// Writing the failure mark fails too: the call answers `dms.upgrade_mark_failed` with a `next`
/// whose entry is `unmarked`; the call after it passes the object over without a mark, lists it in
/// `unmarkedIds` and goes on, so the run ends.
#[test]
fn a_failing_mark_passes_the_object_over_without_one() {
    let mut f = tenant(
        (1..=3)
            .map(|i| rendition(doc(&format!("d{i:02}"), Some(PDF)), "text", "ok", 1))
            .collect(),
        &[],
    );
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    f.fail_on = vec![("dms-uf-d02".into(), REFUSED.into())];
    let (last, total, errors) = upgrade_through_failures(&mut f, json!({}));
    assert_eq!(
        named(&errors),
        vec![
            ("dms.upgrade_object_failed".to_string(), "d02".to_string()),
            ("dms.upgrade_mark_failed".to_string(), "d02".to_string()),
        ]
    );
    let e = &errors[1]["params"];
    assert_eq!(
        (e["step"].clone(), e["cause"]["error_id"].clone()),
        (json!("renderRecords"), json!("order.too_large"))
    );
    assert_eq!(
        e["next"],
        json!({ "step": "renderRecords", "after": null,
                "skip": [{ "step": "renderRecords", "id": "d02", "cause": "lock.held", "unmarked": true }] })
    );
    assert!(e["hint"].is_string());
    assert_eq!(total["failures"], json!({ "marked": 0, "cleared": 0, "unmarked": 1 }));
    assert_eq!(total["unmarkedIds"], json!(["d02"]));
    assert_eq!(last["failed"], 0, "no mark names it");
    assert!(marks(&f).is_empty());
    assert_eq!((records_of(&f, "d01"), records_of(&f, "d03")), (1, 1));
    assert!(
        f.views["d02"]["types"].to_string().contains("dms:Rendition"),
        "d02 keeps its old record"
    );
    // the entry travels as part of next
    let c = Cursor::from_state(&e["next"]).unwrap();
    assert!(c.skip[0].unmarked);
    assert_eq!(c.to_state(), e["next"]);
    assert_eq!(
        Cursor::from_state(&json!({ "step": "mdplain", "skip": [{ "step": "mdplain", "id": "d1", "unmarked": "yes" }] })),
        None
    );
}

/// The same inside a binder: the document is passed over without a mark, the binder's other
/// documents come over, and the run ends.
#[test]
fn a_failing_mark_inside_a_binder_passes_the_document_over_without_one() {
    let mut f = tenant(
        vec![
            concerns(doc("d01", Some(PDF)), "b1"),
            concerns(doc("d02", Some(PDF)), "b1"),
            concerns(doc("d03", Some(PDF)), "b1"),
            binder("b1", &["d01", "d02", "d03"], &[]),
        ],
        &[],
    );
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    f.fail_on = vec![("dms-uf-d02".into(), REFUSED.into())];
    let (last, total, errors) = upgrade_through_failures(&mut f, json!({ "next": { "step": "binders", "after": null } }));
    assert_eq!(
        named(&errors),
        vec![
            ("dms.upgrade_object_failed".to_string(), "d02".to_string()),
            ("dms.upgrade_mark_failed".to_string(), "d02".to_string()),
        ]
    );
    assert_eq!(
        errors[1]["params"]["next"]["skip"],
        json!([{ "step": "binders", "id": "d02", "cause": "lock.held", "unmarked": true }])
    );
    assert_eq!(total["failures"]["unmarked"], 1);
    assert_eq!(total["unmarkedIds"], json!(["d02"]));
    assert_eq!(last["failed"], 0);
    assert!(marks(&f).is_empty());
    assert_eq!(f.views["b1"]["references"]["documents"], json!(["d02"]));
    assert_eq!(f.views["b1"]["references"]["items"], json!(["d01", "d03"]));
}

/// A lock on a binder: the failed link at its `items` names the binder, not the document. The
/// binder is marked and passed over as a whole; its documents stay at `concerns` unmarked.
#[test]
fn a_lock_on_a_binder_marks_the_binder() {
    let mut f = tenant(
        vec![
            concerns(doc("d01", Some(PDF)), "b1"),
            concerns(doc("d02", Some(PDF)), "b1"),
            concerns(doc("d03", Some(PDF)), "b2"),
            binder("b1", &["d01", "d02"], &[]),
            binder("b2", &["d03"], &[]),
        ],
        &[],
    );
    f.fail_at = Some(("b1".into(), LOCKED.into()));
    let (last, total, errors) = upgrade_through_failures(&mut f, json!({}));
    assert_eq!(named(&errors), vec![("dms.upgrade_object_failed".to_string(), "b1".to_string())]);
    assert_eq!(errors[0]["params"]["step"], "binders");
    assert_eq!(marks(&f), vec![("b1".to_string(), "binders".to_string())]);
    assert_eq!((last["failed"].clone(), last["failedIds"].clone()), (json!(1), json!(["b1"])));
    assert_eq!(total["failures"]["marked"], 1);
    assert_eq!(f.views["b1"]["references"]["documents"], json!(["d01", "d02"]));
    assert_eq!(f.views["b1"]["references"]["items"], json!([]));
    // the other binder comes over
    assert_eq!(f.views["b2"]["references"]["items"], json!(["d03"]));
    // a later run passes the marked binder over without a failed call
    let (again, _, errors) = upgrade_through_failures(&mut f, json!({}));
    assert!(errors.is_empty());
    assert_eq!(again["failedIds"], json!(["b1"]));
}

/// The report reads the marks in calls of its own, at most 1000 per call, and adds them up in
/// `next`; a call that handled objects ends before it.
#[test]
fn the_report_reads_the_marks_in_calls_of_their_own() {
    let mut objects: Vec<Value> = (1..=1200)
        .map(|i| {
            json!({ "id": format!("m{i:04}"), "types": [{ "type": "dms:UpgradeFailure" }],
                    "parts": [{ "type": "dms:UpgradeFailure", "attributes": { "objectId": format!("o{i:04}"), "step": "mdplain" } }],
                    "references": {} })
        })
        .collect();
    objects.push(rendition(doc("d01", Some(PDF)), "text", "ok", 1));
    let mut f = tenant(objects, &[]);
    let c = clerk();
    // the call that handles the document ends before the report
    let out = upgrade_stock(&c, &f, &json!({})).unwrap();
    assert_eq!(out["renderRecords"]["created"], 1);
    assert_eq!(out["next"], json!({ "step": "report", "after": null }));
    apply(&mut f);
    // the first report call: 1000 marks, counted in next
    let out = upgrade_stock(&c, &f, &json!({ "next": out["next"] })).unwrap();
    assert!(f.orders.borrow().is_empty());
    assert_eq!(out["more"], true);
    let next = out["next"].clone();
    assert_eq!(
        (next["step"].clone(), next["after"].clone(), next["failed"].clone()),
        (json!("report"), json!("m1000"), json!(1000))
    );
    assert_eq!(next["failedIds"].as_array().unwrap().len(), crate::upgrade::MAX_FAILED_IDS);
    assert_eq!(Cursor::from_state(&next).unwrap().to_state(), next);
    // the last: all of them
    let out = upgrade_stock(&c, &f, &json!({ "next": next })).unwrap();
    assert!(out.get("next").is_none() && out.get("more").is_none());
    assert_eq!(out["failed"], 1200);
    let ids = out["failedIds"].as_array().unwrap();
    assert_eq!((ids.len(), ids[0].clone(), ids[49].clone()), (50, json!("o0001"), json!("o0050")));
    // a tally only in the report, and of the right form
    for bad in [
        json!({ "step": "mdplain", "after": null, "failed": 1, "failedIds": [] }),
        json!({ "step": "report", "after": null, "failed": 1 }),
        json!({ "step": "report", "after": null, "failed": "1", "failedIds": [] }),
        json!({ "step": "report", "after": null, "failed": 1, "failedIds": [1] }),
    ] {
        assert_eq!(Cursor::from_state(&bad), None, "{bad}");
    }
    // a run over a stock with nothing to do reports in its only call
    let mut empty = tenant(vec![], &[]);
    let (last, total) = run_to_end(&mut empty, json!({}));
    assert_eq!((last["failed"].clone(), total["failed"].clone()), (json!(0), json!(0)));
}

/// A run of `upgradeStock` from `first` to its end, as an operator calls it: each call an order of
/// its own; a failed call writes nothing, and the next call goes on from its `next`.
struct Drive {
    /// The last answer.
    last: Value,
    /// The counters of the successful calls, summed.
    total: Value,
    /// The errors of the failed calls.
    errors: Vec<Value>,
    /// The highest pass a `next` named.
    passes: u64,
}

/// Runs `upgradeStock` from `first` to the end; `after_error` may change the tenant after each
/// failed call (a lock released, for example).
fn drive(f: &mut Fake, first: Value, mut after_error: impl FnMut(&mut Fake)) -> Drive {
    let c = clerk();
    let mut params = first;
    let mut d = Drive {
        last: Value::Null,
        total: json!({}),
        errors: vec![],
        passes: 0,
    };
    for _ in 0..3000 {
        match atomically(&[&*f], || upgrade_stock(&c, &*f, &params)) {
            Err(e) => {
                let err: Value = serde_json::from_str(&e).unwrap();
                assert!(
                    ["dms.upgrade_object_failed", "dms.upgrade_mark_failed"].contains(&err["error_id"].as_str().unwrap()),
                    "{e}"
                );
                assert_eq!(err["status"], 409);
                assert!(f.orders.borrow().is_empty(), "the failed call writes nothing");
                params = json!({ "next": err["params"]["next"] });
                d.errors.push(err);
                after_error(f);
            }
            Ok(out) => {
                apply(f);
                add(&mut d.total, &out);
                match out.get("next") {
                    Some(n) => {
                        d.passes = d.passes.max(n["pass"].as_u64().unwrap_or(0));
                        params = json!({ "next": n });
                    }
                    None => {
                        d.last = out;
                        return d;
                    }
                }
            }
        }
    }
    panic!("no end")
}

/// A lock is no failure of the object: one failed call, the run goes on after the locked
/// document, and a later pass brings it over once the lock is released. Nothing is marked.
#[test]
fn a_lock_is_passed_over_and_brought_over_in_the_next_pass() {
    let mut f = tenant(
        (1..=3)
            .map(|i| rendition(doc(&format!("d{i:02}"), Some(PDF)), "text", "ok", 1))
            .collect(),
        &[],
    );
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    let d = drive(&mut f, json!({}), |f| f.fail_at = None);
    assert_eq!(d.errors.len(), 1, "{:?}", d.errors);
    let marks = f.views.values().filter(|v| v["types"][0]["type"] == "dms:UpgradeFailure").count();
    assert_eq!(marks, 0, "a lock is not marked");
    let records = |id: &str| {
        f.views
            .values()
            .filter(|v| v["types"][0]["type"] == "dms:RenderRecord" && v["parts"][0]["attributes"]["documentId"] == id)
            .count()
    };
    assert_eq!((records("d01"), records("d02"), records("d03")), (1, 1, 1));
    assert!(
        !f.views["d02"]["types"].to_string().contains("dms:Rendition"),
        "the old record of d02 is detached"
    );
    assert_eq!(d.last["failed"], 0);
}
