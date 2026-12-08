use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::fake::Fake;
use crate::mdplain::{Plain, cut};
use crate::upgrade::{
    Cursor, DOCUMENTS_PER_SECTION, NOTE_STAGE_UNKNOWN, Run, Step, carried_render_values, carried_unpack_state, carried_unpack_values,
    on_upgrade, section,
};

const PDF: &str = "application/pdf";
const JPEG: &str = "image/jpeg";
const PNG: &str = "image/png";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const ZIP: &str = "application/zip";
const MAIL: &str = "message/rfc822";
const MD: &str = "# Invoice\n\n![Logo](images/logo.png/logo.png)\n\nTotal: 10";
const TRIED: &str = "2026-01-02T03:04:05Z";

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
    let mut n = f.views.len();
    for order in orders {
        let mut locals: HashMap<String, String> = HashMap::new();
        for op in order.get("ops").unwrap_or(&order).as_array().unwrap() {
            match op["op"].as_str().unwrap() {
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
    let out = on_upgrade(
        &f,
        &json!({ "on": "upgrade", "module": "dms", "from": "0.5.0-alpha.5", "to": "0.5.0-alpha.6" }),
    )
    .unwrap();
    assert_eq!(
        out,
        json!({
            "on": "upgrade", "from": "0.5.0-alpha.5", "to": "0.5.0-alpha.6",
            "renderRecords": { "created": 6, "existing": 0, "withoutRecord": 0, "detached": 5, "frozen": 1, "doclingBacklog": 4 },
            "unpackRecords": { "created": 4, "existing": 0, "withoutRecord": 0, "detached": 1, "stateEnded": 3, "frozen": 1, "waiting": 1, "stale": 1 },
            "missingRecords": { "render": 2, "unpack": 0, "stageUnknown": 1 },
            "mdplain": { "checked": 7, "written": 7 },
            "binders": { "linked": 2, "present": 0, "unlinked": 1, "frozenDocuments": 1, "frozenBinders": 1, "frozenBinderLinks": 1 },
            "frozenSkipped": 4,
            "doclingBacklog": 5,
            "sections": 1,
        })
    );
    // the old record comes over: created, linked and detached in one order
    let first = f.orders.borrow()[0].clone();
    assert_eq!(
        first,
        json!([
            { "op": "create", "ref": "rr", "room": crate::WORK_ROOM, "types": { "dms:RenderRecord": {
                "mdStage": "ocr", "mdOutcome": "ok", "mdTries": 1, "mdTriedAt": TRIED, "mdTool": "tool",
                "documentId": "d01", "mediaType": PDF, "hasMd": true, "doclingBacklog": true } } },
            { "op": "link", "reference": "dms:RenderRecord.document", "from": "rr", "to": "d01" },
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
    let again = on_upgrade(&f, &json!({ "on": "upgrade" })).unwrap();
    assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
    assert_eq!(
        again,
        json!({
            "on": "upgrade",
            "renderRecords": { "created": 0, "existing": 1, "withoutRecord": 0, "detached": 0, "frozen": 1, "doclingBacklog": 0 },
            "unpackRecords": { "created": 0, "existing": 1, "withoutRecord": 0, "detached": 0, "stateEnded": 0, "frozen": 1, "waiting": 0, "stale": 0 },
            "missingRecords": { "render": 0, "unpack": 0, "stageUnknown": 0 },
            "mdplain": { "checked": 7, "written": 0 },
            "binders": { "linked": 0, "present": 1, "unlinked": 0, "frozenDocuments": 1, "frozenBinders": 1, "frozenBinderLinks": 1 },
            "frozenSkipped": 4,
            "doclingBacklog": 0,
            "sections": 1,
        })
    );
}

/// From each step on, twice (a section goes on into the steps after it): the second time nothing
/// is written.
#[test]
fn every_step_is_repeatable_on_its_own() {
    for step in Step::ALL {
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
            after: Some("d050".into())
        }
    );
    assert_eq!(f.orders.borrow().len(), DOCUMENTS_PER_SECTION);
    assert_eq!(Cursor::from_state(&next.to_state()), Some(next.clone()));
    assert_eq!(next.to_state(), json!({ "step": "renderRecords", "after": "d050" }));
    assert_eq!(Cursor::from_state(&json!({ "step": "unknown" })), None);
    // the whole hook: 120 records, then 120 documents in each of the two steps over documents
    let f = tenant(
        (1..=120)
            .map(|i| rendition(doc(&format!("d{i:03}"), Some(PDF)), "ocr", "failed", 3))
            .collect(),
        &[],
    );
    let out = on_upgrade(&f, &json!({})).unwrap();
    assert_eq!(out["renderRecords"]["created"], 120);
    assert_eq!(out["sections"], 8, "360 objects in sections of 50");
    assert_eq!(f.orders.borrow().len(), 120);
}

/// The step for `mdplain` ends a section after 8 MiB of `md` read.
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
            after: Some("d003".into())
        }
    );
    assert_eq!(run.report.mdplain_written, 3);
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
    assert_eq!(section(&f, &mut run, Cursor::start(Step::Binders)).unwrap(), None);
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

/// The hook is declared for activation and upgrade, runs only as a hook, as the first carrier; the
/// carrier may write binders, to put documents into `items`.
#[test]
fn the_hook_is_declared() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "onUpgrade", hookOnly: true }"#));
    assert!(flat.contains(r#"{ on: "activate", op: "onUpgrade" }"#));
    assert!(flat.contains(r#"{ on: "upgrade", op: "onUpgrade" }"#));
    assert!(
        flat.contains(r#"carriers: CarrierDef[] = [ { name: "system", profiles: ["keeper"] },"#),
        "system is the first carrier"
    );
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(keeper.contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:Binder"], room: "root" }"#));
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition", "dms:UnpackAttempt"], room: "root" }"#)
    );
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains(r#""onUpgrade" => dms_logic::on_upgrade(&caller, &params)"#));
}
