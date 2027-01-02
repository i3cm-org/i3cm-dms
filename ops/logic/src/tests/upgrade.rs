use std::collections::HashMap;

use serde_json::{Map, Value, json};

use super::fake::{Fake, atomically};
use crate::mdplain::{Plain, cut};
use crate::upgrade::{
    Cursor, DOCUMENTS_PER_SECTION, LEGACY_NOTE, NOTE_STAGE_UNKNOWN, Run, Step, carried_render_values, carried_unpack_state,
    carried_unpack_values, legacy_note_code, record_note_codes, section, upgrade_stock, upgrade_stock_at,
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
        reads_all_ids: true,
        ..strict_clerk()
    }
}

/// A clerk in the module room who reads only the objects of its own views.
fn strict_clerk() -> Fake {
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
    upgrade_all_as(&clerk(), f)
}

/// [`upgrade_all`] for the caller `c`.
fn upgrade_all_as(c: &Fake, f: &mut Fake) -> (Value, usize, usize) {
    let mut params = json!({});
    let (mut total, mut calls, mut orders) = (json!({}), 0, 0);
    loop {
        let out = upgrade_stock(c, f, &params).unwrap();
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

/// A document of a scan source stored before 0.6.0: `source` without `channel`.
fn sourced(mut v: Value, source: &str) -> Value {
    v["references"]["source"] = json!([source]);
    v
}

/// A scan source; a channel as well once the module's lifecycle hook ran (`channel`).
fn scan_source(id: &str, channel: bool) -> Value {
    let mut v = json!({ "id": id, "rooms": ["r-dms"], "types": [{ "type": "dms:ScanSource" }],
            "parts": [{ "type": "dms:ScanSource", "attributes": { "name": id } }], "references": {} });
    if channel {
        v = attached(v, "dms:Channel", json!({ "name": id, "kind": "scanner", "state": "active" }));
    }
    v
}

/// A channel (no scan source) with its room and readers.
fn channel_with(id: &str, room: &str, readers: &[&str]) -> Value {
    json!({ "id": id, "rooms": [room], "types": [{ "type": "dms:Channel" }],
            "parts": [{ "type": "dms:Channel", "attributes": { "name": id, "kind": "folder", "state": "active" } }],
            "references": { "channelRoom": [room], "channelReaders": readers } })
}

fn with_room(mut v: Value, room: &str) -> Value {
    v["references"]["channelRoom"] = json!([room]);
    v
}

fn of_channel(mut v: Value, channel: &str) -> Value {
    v["references"]["channel"] = json!([channel]);
    v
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
    f.rooms = json!({ "dms": "r-dms", "dms-work": "dms-work" });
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
/// Values as the kernel keeps them: an attribute named empty is not there.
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
                    // the filing rule: a document linked to a channel with a room lies there too
                    if end == "channel"
                        && let Some(room) = f
                            .views
                            .get(&to)
                            .and_then(|c| c["references"]["channelRoom"][0].as_str().map(String::from))
                    {
                        let rooms = f.views.get_mut(&from).unwrap()["rooms"].as_array_mut().unwrap();
                        rooms.push(json!(room));
                    }
                }
                "place" => {
                    let id = resolve(&locals, &op["id"]);
                    let v = f.views.get_mut(&id).unwrap();
                    v["rooms"].as_array_mut().unwrap().push(op["room"].clone());
                    if let Some(p) = v.get_mut("placements").and_then(Value::as_array_mut) {
                        p.push(json!({ "room": op["room"], "origin": "own" }));
                    }
                }
                // the own placement ends; the room stays listed while another placement holds it
                "remove" => {
                    let id = resolve(&locals, &op["id"]);
                    let v = f.views.get_mut(&id).unwrap();
                    let p = v["placements"].as_array_mut().unwrap();
                    let at = p.iter().position(|x| x["room"] == op["room"] && x["origin"] == "own").unwrap();
                    p.remove(at);
                    let still = p.iter().any(|x| x["room"] == op["room"]);
                    if !still {
                        v["rooms"].as_array_mut().unwrap().retain(|r| *r != op["room"]);
                    }
                }
                "unlink" => {
                    let id = resolve(&locals, &op["id"]);
                    let end = op["end"].as_str().unwrap();
                    // without a target: every link at that end
                    let Some(target) = op["target"].as_str() else {
                        if let Some(refs) = f.views.get_mut(&id).unwrap()["references"].as_object_mut() {
                            refs.remove(end);
                        }
                        continue;
                    };
                    f.views.get_mut(&id).unwrap()["references"][end]
                        .as_array_mut()
                        .unwrap()
                        .retain(|x| x.as_str() != Some(target));
                }
                "attach" => {
                    let id = resolve(&locals, &op["id"]);
                    let t = op["type"].clone();
                    // the values of an earlier detach come back unless named (see `Fake::detached`)
                    let values = f.attached_values(&id, t.as_str().unwrap_or(""), &op["values"]);
                    let v = f.views.get_mut(&id).unwrap();
                    v["types"].as_array_mut().unwrap().push(json!({ "type": t }));
                    if v.get("parts").is_none() {
                        v["parts"] = json!([]);
                    }
                    v["parts"].as_array_mut().unwrap().push(json!({ "type": t, "attributes": values }));
                }
                "detach" => {
                    let id = op["id"].as_str().unwrap().to_string();
                    let t = op["type"].clone();
                    f.keep_detached(&id, t.as_str().unwrap_or(""), &f.views[&id]);
                    let v = f.views.get_mut(&id).unwrap();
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
                    // a text that never reads back as written: the object's id begins with "unsettled"
                    let op = &if id.starts_with("unsettled") && op["content"].is_string() {
                        let mut o = op.clone();
                        o["content"] = json!(format!("{}~", op["content"].as_str().unwrap()));
                        o
                    } else {
                        op.clone()
                    };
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
                    let id = resolve(&locals, &op["id"]);
                    f.views.remove(&id);
                    // the kernel lists no deleted object at an end
                    for v in f.views.values_mut() {
                        if let Some(refs) = v["references"].as_object_mut() {
                            for ids in refs.values_mut().filter_map(Value::as_array_mut) {
                                ids.retain(|x| x.as_str() != Some(id.as_str()));
                            }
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
/// without records, archives with old states, documents of a scan source and of a channel.
fn stock() -> Fake {
    tenant(
        vec![
            rendition(doc("d01", Some(PDF)), "ocr", "ok", 1),
            rendition(doc("d02", Some(JPEG)), "ocr", "ok", 1),
            rendition(doc("d03", Some(JPEG)), "ocr", "poor", 1),
            rendition(doc("d04", Some(DOCX)), "docling", "ok", 1),
            rendition(doc("d05", Some(PDF)), "ocr", "failed", 3),
            frozen(rendition(doc("d06", Some(PDF)), "text", "ok", 1)),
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
            sourced(doc("d16", None), "s1"),
            frozen(sourced(doc("d17", None), "s1")),
            with_room(scan_source("s1", true), "r-s1"),
            json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
            // a channel with a room; a document of it outside its room, and a frozen one
            channel_with("c1", "r-c1", &[]),
            json!({ "id": "r-c1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
            of_channel(doc("d18", None), "c1"),
            frozen(of_channel(doc("d19", None), "c1")),
            // the deprecated duplicate key: of earlier versions, of another method, at a frozen one
            keyed(doc("d20", None), "sha256:abc"),
            keyed(doc("d21", None), "mailv2:x"),
            frozen(keyed(doc("d22", None), "sha256:def")),
        ],
        &["d01", "d02", "d03", "d04", "d06", "d11", "d12"],
    )
}

/// A document with the deprecated `contentHash`.
fn keyed(mut v: Value, hash: &str) -> Value {
    v["parts"][0]["attributes"]["contentHash"] = json!(hash);
    v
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

/// The calls of a run up to the step that reports, their orders kept (not applied, as within one
/// call): the counters summed, with the last `more` and `next`.
fn up_to_report(f: &Fake) -> Value {
    let mut params = json!({});
    let mut total = json!({});
    loop {
        let out = upgrade_stock(&clerk(), f, &params).unwrap();
        add(&mut total, &out);
        match out.get("next") {
            Some(n) if n["step"] != "report" => params = json!({ "next": n }),
            Some(n) => {
                total["more"] = json!(true);
                total["next"] = n.clone();
                return total;
            }
            None => return total,
        }
    }
}

/// Every step on the stock, the counters, and a second run that writes nothing.
#[test]
fn the_stock_comes_over_and_a_second_run_writes_nothing() {
    let mut f = stock();
    let out = up_to_report(&f);
    assert_eq!(
        out,
        json!({
            "renderRecords": { "created": 6, "existing": 0, "withoutRecord": 0, "detached": 5, "frozen": 1, "doclingBacklog": 4 },
            "unpackRecords": { "created": 4, "existing": 0, "withoutRecord": 0, "detached": 1, "stateEnded": 3, "frozen": 1, "waiting": 1, "stale": 1 },
            "missingRecords": { "render": 2, "unpack": 0, "stageUnknown": 1 },
            "unpackTypes": { "hashesSet": 0, "hashesUnknown": 0, "records": 0, "pending": 2, "logs": 1, "partsDeleted": 0, "deleted": 0, "frozen": 0 },
            "mdplain": { "checked": 7, "written": 7 },
            "channels": { "linked": 1, "sourceNotChannel": 0, "withoutRoom": 0, "tooManyParts": 0, "followersLeft": 0 },
            "rooms": { "placed": 1, "withoutRoom": 0, "tooManyParts": 0, "followersLeft": 0 },
            "movedChannels": { "documents": 0, "skipped": 0, "looseLeft": 0, "channels": 0 },
            "contentHash": { "cleared": 1, "otherMethod": 1 },
            "inputSha256": { "renderRecords": 0, "unpackRecords": 0, "filled": 0, "replaced": 0, "withoutContent": 0 },
            "contentPending": { "documents": 0, "removed": 0, "staled": 0, "cleared": 0 },
            "channelFaults": { "channels": 0, "faults": 0, "rejectedCases": 0, "activated": 0 },
            "tasks": { "channels": 0, "renderRecords": 0, "unpackRecords": 0, "marks": 0, "attached": 0, "updated": 0, "detached": 0, "foreign": 0, "blocked": 0, "denied": 0 },
            "frozenSkipped": 2,
            "doclingBacklog": 5,
            "failed": 0,
            "failures": { "marked": 0, "cleared": 0, "unmarked": 0 },
            "more": true,
            "next": { "step": "report", "after": null, "pass": 1 },
        })
    );
    // the old record comes over: created, linked and detached in one order
    let first = f.orders.borrow()[0].clone();
    assert_eq!(
        first,
        json!([
            { "op": "create", "ref": "dms-rr-d01", "room": crate::WORK_ROOM, "types": { "dms:RenderRecord": {
                "mdStage": "ocr", "mdOutcome": "ok", "mdTries": 1, "mdTriedAt": TRIED, "mdTool": "tool",
                "documentId": "d01", "inputSha256": "sha-d01", "mediaType": PDF, "hasMd": true, "doclingBacklog": true } } },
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
    // unpacking, since 0.7.0 as types at the archives that are not frozen, without a record:
    // started without an attempt (leftover parts) and waiting get the work, the attempt closed ok
    // its log
    for id in ["d07", "d08", "d09"] {
        assert!(created_for(&f, id).is_empty(), "{id}: no record");
    }
    let ops = f.ops();
    for id in ["d07", "d09"] {
        assert!(
            ops.contains(&json!({ "op": "attach", "id": id, "type": "dms:UnpackPending", "values": { "sha256": format!("sha-{id}") } })),
            "{id}"
        );
    }
    assert!(
        ops.contains(&json!({ "op": "attach", "id": "d08", "type": "dms:UnpackLog", "values": {
        "sha256": "sha-d08", "tool": "unknown", "at": TRIED, "partCount": 2, "byteCount": 20,
        "toolVersion": null, "total": null, "notes": null, "unpackKept": null, "unpackKeptMore": null } })),
        "{ops:?}"
    );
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
    // channels: `channel` from `source` at the document that is not frozen; the frozen one keeps
    // only `source`, which points to its channel already
    let channel_ops: Vec<Value> = f.ops().into_iter().filter(|o| o["reference"] == "dms:Document.channel").collect();
    assert_eq!(
        channel_ops,
        vec![json!({ "op": "link", "reference": "dms:Document.channel", "from": "d16", "to": "s1" })]
    );
    // the documents as the searches found them: `channel` is linked only where it holds none
    let mut seen = f.views.clone();
    for q in &f.query_items {
        if let Some(id) = q["id"].as_str() {
            seen.entry(id.to_string()).or_insert_with(|| q.clone());
        }
    }
    super::fake::guard_links(&f, &[super::fake::CARRIER_ACCOUNT.to_string()], &seen, &f.ops()).unwrap();

    // the second run: nothing to write; the searches no longer find frozen documents with their new
    // record
    apply(&mut f);
    let mut again = up_to_report(&f);
    assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
    // the record of the frozen archive stays, only read: unmigratable
    let next = again.as_object_mut().unwrap().remove("next").unwrap();
    assert_eq!(
        (next["step"].clone(), next["unmigratable"]["count"].clone()),
        (json!("report"), json!(1)),
        "{next}"
    );
    assert_eq!(
        again,
        json!({
            "renderRecords": { "created": 0, "existing": 0, "withoutRecord": 0, "detached": 0, "frozen": 0, "doclingBacklog": 0 },
            "unpackRecords": { "created": 0, "existing": 0, "withoutRecord": 0, "detached": 0, "stateEnded": 0, "frozen": 0, "waiting": 0, "stale": 0 },
            "missingRecords": { "render": 0, "unpack": 0, "stageUnknown": 0 },
            "unpackTypes": { "hashesSet": 0, "hashesUnknown": 0, "records": 1, "pending": 0, "logs": 0, "partsDeleted": 0, "deleted": 0, "frozen": 1 },
            "mdplain": { "checked": 7, "written": 0 },
            "channels": { "linked": 0, "sourceNotChannel": 0, "withoutRoom": 0, "tooManyParts": 0, "followersLeft": 0 },
            "rooms": { "placed": 0, "withoutRoom": 0, "tooManyParts": 0, "followersLeft": 0 },
            "movedChannels": { "documents": 0, "skipped": 0, "looseLeft": 0, "channels": 0 },
            "contentHash": { "cleared": 0, "otherMethod": 1 },
            "inputSha256": { "renderRecords": 0, "unpackRecords": 0, "filled": 0, "replaced": 0, "withoutContent": 0 },
            "contentPending": { "documents": 0, "removed": 0, "staled": 0, "cleared": 0 },
            "channelFaults": { "channels": 0, "faults": 0, "rejectedCases": 0, "activated": 0 },
            "tasks": { "channels": 0, "renderRecords": 0, "unpackRecords": 0, "marks": 0, "attached": 0, "updated": 0, "detached": 0, "foreign": 0, "blocked": 0, "denied": 0 },
            "frozenSkipped": 1,
            "doclingBacklog": 0,
            "failed": 0,
            "failures": { "marked": 0, "cleared": 0, "unmarked": 0 },
            "more": true,
        })
    );
}

/// From each step on to the end of the steps, twice (a section goes on into the steps after it):
/// the second time nothing is written.
#[test]
fn every_step_is_repeatable_on_its_own() {
    // the report only reads
    for step in Step::ALL.into_iter().filter(|s| *s != Step::Report) {
        let mut f = if step == Step::ContentPending {
            pending_stock()
        } else if step.name().starts_with("task") || step == Step::ChannelFaults {
            task_stock()
        } else if step.name().starts_with("input") {
            input_stock()
        } else if matches!(step, Step::ArchiveHashes | Step::OpenRuns | Step::UnpackPending | Step::UnpackLogs) {
            types_stock()
        } else if matches!(step, Step::MovedDocuments | Step::MovedChannels) {
            moved_stock()
        } else {
            stock()
        };
        let mut run = Run::default();
        let mut cursor = Some(Cursor::start(step));
        while let Some(c) = cursor.filter(|c| c.step != Step::Report) {
            cursor = section(&f, &mut run, c).unwrap();
        }
        assert!(!f.orders.borrow().is_empty(), "{step:?} writes the first time");
        apply(&mut f);
        let mut run = Run::default();
        let mut cursor = Some(Cursor::start(step));
        while let Some(c) = cursor.filter(|c| c.step != Step::Report) {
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
        json!({ "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0, "documentId": "d07", "inputSha256": "sha-d07", "unpackState": "stale" })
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
            after: Some("d050".into()),
            progress: true,
            ..Cursor::first()
        }
    );
    assert_eq!(f.orders.borrow().len(), DOCUMENTS_PER_SECTION);
    assert_eq!(Cursor::from_state(&next.to_state()), Some(next.clone()));
    assert_eq!(
        next.to_state(),
        json!({ "step": "renderRecords", "after": "d050", "pass": 1, "progress": true })
    );
    assert_eq!(Cursor::from_state(&json!({ "step": "unknown" })), None);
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
    // the step for missing records finds only the documents of the third call, whose records the
    // search cannot see yet; the step for mdplain none (no md); then the report
    assert_eq!(
        calls, 4,
        "120 records in calls of 50, the 20 of the third call again, and the report"
    );
    assert_eq!(orders, 120);
    // from the start again: nothing to write
    let (again, _, orders) = upgrade_all(&mut f);
    assert_eq!((again["renderRecords"]["created"].clone(), orders), (json!(0), 0));
}

/// The step for `mdplain` reads no further document once 2 MiB of `md` and `mdplain` are read.
#[test]
fn a_section_reads_at_most_2_mib_of_md() {
    let big = "word ".repeat(768 * 1024 / 5);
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
            after: Some("d003".into()),
            ..Cursor::start(Step::Mdplain)
        }
    );
    assert_eq!(run.report.mdplain_written, 3);
    // `mdplain` read counts too: with 768 KiB of it at each document, two documents fill the budget
    apply(&mut f);
    let mut run = Run::default();
    let next = section(&f, &mut run, Cursor::start(Step::Mdplain)).unwrap().unwrap();
    assert_eq!(next.after.as_deref(), Some("d002"));
    assert_eq!((run.report.mdplain_checked, run.report.mdplain_written), (2, 0));
}

/// The stock is brought over by an operation for a clerk in the module room, not by a lifecycle
/// hook: the only lifecycle hook makes the scan sources channels, a handful of objects.
#[test]
fn the_operation_is_declared() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"{ name: "upgradeStock", impersonates: ["system", "facets", "readers", "rooms"] }"#));
    assert_eq!(flat.matches(r#"on: "upgrade""#).count(), 1);
    assert_eq!(flat.matches(r#"on: "activate""#).count(), 1);
    assert!(
        flat.contains(r#"{ on: "upgrade", op: "upgradeChannels" }"#) && flat.contains(r#"{ on: "activate", op: "upgradeChannels" }"#),
        "no lifecycle hook for the stock"
    );
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read", "write", "delete"], types: ["dms:Rendition", "dms:UnpackAttempt"], room: "root" }"#)
    );
    let component = include_str!("../../../component/src/lib.rs");
    assert!(component.contains("dms_logic::upgrade_stock_carriers(&caller, &mover, Some(&readers), Some(&rooms), &params, Some(&now()))"));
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

/// The role responsible for the stock upgrade runs it as well: `create` on the marks in the work
/// room; `history` on the module room (which administrators of rooms may hold) does not count.
#[test]
fn the_stock_responsible_brings_the_stock_over() {
    let f = stock();
    let responsible = Fake {
        rooms: json!({ "dms": "r-dms", "dms-work": "r-work" }),
        room_ids: vec!["r-dms".into(), "r-work".into()],
        may_on: vec![("r-work".into(), "create@dms:UpgradeFailure".into())],
        ..Fake::default()
    };
    assert!(upgrade_stock(&responsible, &f, &json!({})).is_ok());
    let nobody = Fake {
        rooms: json!({ "dms": "r-dms", "dms-work": "r-work" }),
        room_ids: vec!["r-dms".into(), "r-work".into()],
        may_on: vec![("r-dms".into(), "history@base:Room".into())],
        ..Fake::default()
    };
    let g = stock();
    assert!(upgrade_stock(&nobody, &g, &json!({})).unwrap_err().contains("rights.denied"));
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
            // an archive in an archive not unpacked yet: its own work at once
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
    // since 0.7.0 the archives that are not frozen carry their work, an inner one at once; only the
    // frozen one gets a record
    let pending = |doc: &str| f.views[doc]["types"].to_string().contains("dms:UnpackPending");
    for id in ["e01", "e02", "e07"] {
        assert!(pending(id), "{id}: {}", f.views[id]);
        assert_eq!(state_of(id), None, "{id}: no record");
    }
    assert_eq!(state_of("e08"), Some(Some(json!("stale"))));
    assert!(!pending("e08"), "frozen: no work");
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

const LOCKED: &str = r#"{"error_id":"lock.held","description":"locked","params":{},"status":409}"#;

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
        refs.contains(&"dms-rr-d01".to_string()) && refs.contains(&"dms-ur-d15".to_string()),
        "{refs:?}"
    );
}

const REAL: &str = r#"{"error_id":"type.invalid","description":"refused","params":{},"status":422}"#;
const REFUSED: &str = r#"{"error_id":"order.too_large","description":"refused","params":{},"status":409}"#;

/// Three documents with an old rendering record each.
fn three() -> Fake {
    tenant(
        (1..=3)
            .map(|i| rendition(doc(&format!("d{i:02}"), Some(PDF)), "text", "ok", 1))
            .collect(),
        &[],
    )
}

/// The failure marks in the views, as `(objectId, step, tries)`, sorted.
fn marks(f: &Fake) -> Vec<(String, String, u64)> {
    let mut m: Vec<(String, String, u64)> = f
        .views
        .values()
        .filter(|v| v["types"][0]["type"] == "dms:UpgradeFailure")
        .map(|v| {
            let a = &v["parts"][0]["attributes"];
            (
                a["objectId"].as_str().unwrap().into(),
                a["step"].as_str().unwrap().into(),
                a["tries"].as_u64().unwrap_or(0),
            )
        })
        .collect();
    m.sort();
    m
}

/// The rendering records of the document `id` in the views.
fn records_of(f: &Fake, id: &str) -> usize {
    f.views
        .values()
        .filter(|v| v["types"][0]["type"] == "dms:RenderRecord" && v["parts"][0]["attributes"]["documentId"] == id)
        .count()
}

/// The error ids and object ids of failed calls.
fn named(errors: &[Value]) -> Vec<(String, String)> {
    errors
        .iter()
        .map(|e| (e["error_id"].as_str().unwrap().into(), e["params"]["id"].as_str().unwrap().into()))
        .collect()
}

/// The first failed call names the locked document and stops there: its `next` starts where the
/// call began and names the document as the object to stop at, without a failure to mark. The next
/// call brings the documents before it over, passes it over as open and ends.
#[test]
fn a_locked_document_stops_the_call_and_stays_open() {
    let mut f = three();
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    let c = clerk();
    let e = atomically(&[&f], || upgrade_stock(&c, &f, &json!({}))).unwrap_err();
    let err: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(
        (
            err["error_id"].clone(),
            err["status"].clone(),
            err["params"]["id"].clone(),
            err["params"]["step"].clone()
        ),
        (json!("dms.upgrade_object_failed"), json!(409), json!("d02"), json!("renderRecords"))
    );
    assert_eq!(err["params"]["cause"]["error_id"], "lock.held");
    assert_eq!(
        err["params"]["next"],
        json!({ "step": "renderRecords", "after": null, "pass": 1, "until": { "pass": 1, "step": "renderRecords", "id": "d02" } })
    );
    assert!(err["params"].get("tries").is_none());
    assert!(f.orders.borrow().is_empty());
    let out = atomically(&[&f], || upgrade_stock(&c, &f, &json!({ "next": err["params"]["next"] }))).unwrap();
    assert_eq!(out["renderRecords"]["created"], 1, "d01 again, which the failed call took back");
    assert_eq!(
        out["next"],
        json!({ "step": "renderRecords", "after": "d02", "pass": 1, "progress": true, "open": { "count": 1, "ids": ["d02"] },
                "openSteps": ["renderRecords"] })
    );
    assert!(created_for(&f, "d02").is_empty());
    assert!(
        !f.ops()
            .iter()
            .any(|o| o["op"] == "create" && o["types"].get("dms:UpgradeFailure").is_some())
    );
}

/// A lock held through two passes: the second pass moves nothing over, so the run ends, and the
/// document is reported as open, without a mark.
#[test]
fn a_lock_held_through_two_passes_ends_the_run_with_the_document_open() {
    let mut f = three();
    f.fail_at = Some(("d02".into(), LOCKED.into()));
    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(d.passes, 2);
    assert!(
        named(&d.errors)
            .iter()
            .all(|(e, id)| e == "dms.upgrade_object_failed" && id == "d02"),
        "{:?}",
        d.errors
    );
    assert!(d.errors.iter().all(|e| e["params"]["next"].get("failure").is_none()));
    assert_eq!((d.last["open"].clone(), d.last["openIds"].clone()), (json!(1), json!(["d02"])));
    assert_eq!(d.last["failed"], 0);
    assert!(marks(&f).is_empty());
    assert_eq!((records_of(&f, "d01"), records_of(&f, "d03")), (1, 1));
    assert!(f.views["d02"]["types"].to_string().contains("dms:Rendition"));
    // a later run, the lock released, brings it over
    f.fail_at = None;
    let d = drive(&mut f, json!({}), |_| {});
    assert!(d.errors.is_empty());
    assert_eq!((d.last["open"].clone(), d.last["failed"].clone()), (json!(0), json!(0)));
    assert!(!f.views["d02"]["types"].to_string().contains("dms:Rendition"));
}

/// A real failure (not a lock) is counted at the object's mark, by the call after the failed one,
/// which writes only the mark; the object is tried again in the next pass. The third failure makes
/// the mark final: the run ends and reports the object as failed, a later run passes it over
/// without a failed call, and a run with `retryFailed` brings it over once the cause is gone.
#[test]
fn a_real_failure_three_times_marks_the_document_for_good() {
    let mut f = three();
    f.fail_at = Some(("d02".into(), REAL.into()));
    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(
        named(&d.errors),
        vec![("dms.upgrade_object_failed".to_string(), "d02".to_string()); 3]
    );
    let tries: Vec<Value> = d.errors.iter().map(|e| e["params"]["tries"].clone()).collect();
    assert_eq!(tries, vec![json!(1), json!(2), json!(3)]);
    assert_eq!(
        d.errors[0]["params"]["next"]["failure"],
        json!({ "step": "renderRecords", "id": "d02", "cause": "type.invalid", "tries": 1 })
    );
    assert_eq!(d.errors[2]["params"]["next"]["until"]["final"], true);
    assert_eq!(marks(&f), vec![("d02".to_string(), "renderRecords".to_string(), 3)]);
    assert_eq!(d.total["failures"]["marked"], 3, "one mark, written and updated twice");
    assert_eq!(d.passes, 3);
    assert_eq!((d.last["failed"].clone(), d.last["failedIds"].clone()), (json!(1), json!(["d02"])));
    assert_eq!(d.last["open"], 0, "failed for good, not open");
    // a later run passes it over at once
    let again = drive(&mut f, json!({}), |_| {});
    assert!(again.errors.is_empty());
    assert_eq!(again.last["failedIds"], json!(["d02"]));
    // the cause gone, a run with retryFailed clears the mark and brings it over
    f.fail_at = None;
    let retried = drive(&mut f, json!({ "retryFailed": true }), |_| {});
    assert!(retried.errors.is_empty());
    assert_eq!(retried.total["failures"]["cleared"], 1);
    assert!(marks(&f).is_empty());
    assert!(!f.views["d02"]["types"].to_string().contains("dms:Rendition"));
    assert_eq!(retried.last["failed"], 0);
}

/// A real failure once: the next pass brings the document over, and its mark goes.
#[test]
fn a_mark_below_three_goes_when_the_document_comes_through() {
    let mut f = three();
    f.fail_at = Some(("d02".into(), REAL.into()));
    let d = drive(&mut f, json!({}), |f| f.fail_at = None);
    assert_eq!(d.errors.len(), 1);
    assert_eq!(d.total["failures"], json!({ "marked": 1, "cleared": 1, "unmarked": 0 }));
    assert!(marks(&f).is_empty());
    assert_eq!(records_of(&f, "d02"), 1);
    assert_eq!((d.last["failed"].clone(), d.last["open"].clone()), (json!(0), json!(0)));
}

/// Writing the mark of a real failure fails too: `dms.upgrade_mark_failed`, whose `next` goes on
/// without it; the document is passed over unmarked and stays open, and the run still ends.
#[test]
fn a_failing_mark_goes_on_without_it() {
    let mut f = three();
    f.fail_at = Some(("d02".into(), REAL.into()));
    f.fail_on = vec![("dms-uf-d02".into(), REFUSED.into())];
    let d = drive(&mut f, json!({}), |_| {});
    let ids: Vec<String> = named(&d.errors).into_iter().map(|(e, _)| e).collect();
    assert_eq!(
        ids[..2],
        ["dms.upgrade_object_failed".to_string(), "dms.upgrade_mark_failed".to_string()]
    );
    assert_eq!(
        d.errors[1]["params"]["next"]["until"],
        json!({ "pass": 1, "step": "renderRecords", "id": "d02", "unmarked": true })
    );
    assert!(d.errors[1]["params"]["next"].get("failure").is_none());
    assert!(d.total["failures"]["unmarked"].as_u64().unwrap() >= 1);
    assert_eq!(d.total["unmarkedIds"], json!(["d02"]));
    assert!(marks(&f).is_empty());
    assert_eq!((d.last["open"].clone(), d.last["openIds"].clone()), (json!(1), json!(["d02"])));
    assert_eq!((records_of(&f, "d01"), records_of(&f, "d03")), (1, 1));
}

/// 120 objects locked, 20 in each step, in one run over 180 objects: it ends after the second pass,
/// which moves nothing over; the 120 are reported open, nothing is marked, every other object came
/// over. Released, a run brings the 120 over.
#[test]
fn a_run_with_120_locks_in_every_step_ends_and_reports_them_open() {
    let attempt = json!({ "unpackOutcome": "ok", "unpackParts": 1, "unpackBytes": 1, "unpackTries": 1 });
    let mut objects = vec![];
    let mut with_md: Vec<String> = vec![];
    // per step 30 documents, the first 20 of them locked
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
        objects.push(sourced(doc(&id, None), "s1"));
    }
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let md: Vec<&str> = with_md.iter().map(String::as_str).collect();
    let mut f = tenant(objects, &md);
    let locked: Vec<String> = ["a", "b", "c", "d", "e", "f"]
        .iter()
        .flat_map(|p| ids(p).into_iter().take(20))
        .collect();
    // a lock on the document; in the step for missing records, the record's creation fails (a lock
    // does not stop linking the record to the document)
    f.fail_on = locked
        .iter()
        .map(|id| {
            let at = if id.starts_with('d') { format!("dms-rr-{id}") } else { id.clone() };
            (at, LOCKED.to_string())
        })
        .collect();

    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(d.passes, 2);
    assert_eq!(d.errors.len(), 240, "each locked object costs one failed call per pass");
    assert!(d.errors.iter().all(|e| e["params"]["next"].get("failure").is_none()));
    let mut failing: Vec<String> = named(&d.errors).into_iter().map(|(_, id)| id).collect();
    failing.sort();
    failing.dedup();
    assert_eq!(failing, locked, "each under its own id");
    assert_eq!(d.last["open"], 120);
    assert_eq!(d.last["openIds"].as_array().unwrap().len(), crate::upgrade::MAX_FAILED_IDS);
    assert_eq!(d.last["failed"], 0);
    assert!(marks(&f).is_empty());
    for p in ["a", "b", "c", "d", "e", "f"] {
        for id in ids(p).into_iter().skip(20) {
            assert!(in_step(&f, &id), "{id} came over");
        }
    }
    for id in &locked {
        assert!(!in_step(&f, id), "{id} stays as it was");
    }

    // released: a run brings the rest over
    f.fail_on.clear();
    let d = drive(&mut f, json!({}), |_| {});
    assert!(d.errors.is_empty());
    assert_eq!((d.last["open"].clone(), d.last["failed"].clone()), (json!(0), json!(0)));
    for p in ["a", "b", "c", "d", "e", "f"] {
        for id in ids(p) {
            assert!(in_step(&f, &id), "{id} came over");
        }
    }
}

/// Whether the object of the test with 120 locks came over in its step (its id begins with the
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
        "b" => !has("dms:UnpackAttempt") && has("dms:UnpackLog") && records("dms:UnpackRecord") == 0,
        "c" => f.views[id]["parts"][0]["attributes"].get("unpackState").is_none() && has("dms:UnpackPending"),
        "d" => records("dms:RenderRecord") == 1,
        "e" => f.texts.contains_key(&(id.to_string(), "dms:mdplain".to_string())),
        _ => crate::view::listed(&f.views[id], "channel") == vec!["s1".to_string()],
    }
}

/// The report reads the marks in calls of its own, at most 1000 per call, counts the final ones
/// (three real failures) in `next`, and lists them; a call that handled objects ends before it.
#[test]
fn the_report_reads_the_marks_in_calls_of_their_own() {
    let mark = |i: usize, tries: Option<u64>| {
        let mut a = json!({ "objectId": format!("o{i:04}"), "step": "mdplain" });
        if let Some(t) = tries {
            a["tries"] = json!(t);
        }
        let mut m = json!({ "id": format!("m{i:04}"), "types": [{ "type": "dms:UpgradeFailure" }],
                "parts": [{ "type": "dms:UpgradeFailure", "attributes": a }], "references": {} });
        // a final mark carries its task already (the step tasks writes nothing for it)
        if tries == Some(3) {
            let subject = crate::task::mark_subject(&format!("o{i:04}"), "mdplain", 3, None);
            m["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
            m["parts"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "type": "tasks:Task", "attributes": {
                "subject": subject, "status": "open", "role": "dms:stockResponsible" } }));
        }
        m
    };
    // 1200 final marks; marks below three and of 0.5.1 (no tries) do not count
    let mut objects: Vec<Value> = (1..=1200).map(|i| mark(i, Some(3))).collect();
    objects.extend((1201..=1210).map(|i| mark(i, Some(2))));
    objects.extend((1211..=1220).map(|i| mark(i, None)));
    objects.push(rendition(doc("d01", Some(PDF)), "text", "ok", 1));
    let mut f = tenant(objects, &[]);
    let c = clerk();
    let mut out = upgrade_stock(&c, &f, &json!({})).unwrap();
    assert_eq!(out["renderRecords"]["created"], 1);
    apply(&mut f);
    // the step tasks reads the final marks, 50 per call, and writes nothing for them
    while out["next"]["step"] != "report" {
        out = upgrade_stock(&c, &f, &json!({ "next": out["next"] })).unwrap();
        assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
    }
    assert_eq!(out["next"], json!({ "step": "report", "after": null, "pass": 1 }));
    let out = upgrade_stock(&c, &f, &json!({ "next": out["next"] })).unwrap();
    assert!(f.orders.borrow().is_empty());
    let next = out["next"].clone();
    assert_eq!(
        (next["after"].clone(), next["tally"]["count"].clone()),
        (json!("m1000"), json!(1000))
    );
    assert_eq!(next["tally"]["ids"].as_array().unwrap().len(), crate::upgrade::MAX_FAILED_IDS);
    assert_eq!(Cursor::from_state(&next).unwrap().to_state(), next);
    let out = upgrade_stock(&c, &f, &json!({ "next": next.clone() })).unwrap();
    assert!(out.get("next").is_none() && out.get("more").is_none());
    assert_eq!((out["failed"].clone(), out["open"].clone()), (json!(1200), json!(0)));
    let ids = out["failedIds"].as_array().unwrap();
    assert_eq!((ids.len(), ids[0].clone(), ids[49].clone()), (50, json!("o0001"), json!("o0050")));
    // a caller who reads none of the objects: the same count, no list
    let hidden = upgrade_stock(&strict_clerk(), &f, &json!({ "next": next })).unwrap();
    assert_eq!(hidden["failed"], json!(1200), "{hidden}");
    assert!(hidden.get("failedIds").is_none(), "{hidden}");
    let mut empty = tenant(vec![], &[]);
    let d = drive(&mut empty, json!({}), |_| {});
    assert_eq!((d.last["failed"].clone(), d.last["open"].clone()), (json!(0), json!(0)));
}

/// Every id list of an answer keeps only the ids the caller reads; the counts stay as they are.
/// An id in two lists is read once, and at most [`crate::upgrade::MAX_CALLER_READS`] ids are read
/// per call: one beyond them is not listed.
#[test]
fn id_lists_name_only_what_the_caller_reads() {
    let mut caller = strict_clerk();
    for id in ["f1", "u1", "o1", "x1", "both"] {
        caller.views.insert(id.into(), json!({ "id": id, "types": [] }));
    }
    let mut out = json!({
        "failed": 3, "failedIds": ["f1", "f2", "both"],
        "failures": { "marked": 0, "cleared": 0, "unmarked": 2 }, "unmarkedIds": ["u1", "u2"],
        "open": 2, "openIds": ["o2", "both", "o1"],
        "unmigratable": 2, "unmigratableIds": ["x2", "x1"],
    });
    crate::upgrade::list_readable(&caller, &mut out);
    assert_eq!(
        out,
        json!({
            "failed": 3, "failedIds": ["f1", "both"],
            "failures": { "marked": 0, "cleared": 0, "unmarked": 2 }, "unmarkedIds": ["u1"],
            "open": 2, "openIds": ["both", "o1"],
            "unmigratable": 2, "unmigratableIds": ["x1"],
        })
    );
    // a list of which the caller reads nothing goes; `both` was read once
    let gets = |c: &Fake, id: &str| c.trace.borrow().iter().filter(|t| *t == &format!("get {id}")).count();
    assert_eq!(gets(&caller, "both"), 1);
    let mut out = json!({ "open": 1, "openIds": ["o2"] });
    crate::upgrade::list_readable(&caller, &mut out);
    assert_eq!(out, json!({ "open": 1 }));
    // four full lists fit the budget of reads; beyond it nothing is listed
    let all = clerk();
    all.trace.borrow_mut().clear();
    let ids = |p: &str, n: usize| (0..n).map(|i| format!("{p}{i:03}")).collect::<Vec<_>>();
    let mut out =
        json!({ "failedIds": ids("f", 50), "unmarkedIds": ids("u", 50), "openIds": ids("o", 50), "unmigratableIds": ids("x", 50) });
    crate::upgrade::list_readable(&all, &mut out);
    for key in ["failedIds", "unmarkedIds", "openIds", "unmigratableIds"] {
        assert_eq!(out[key].as_array().unwrap().len(), 50, "{key}");
    }
    all.trace.borrow_mut().clear();
    let mut out = json!({ "failedIds": ids("f", 150), "openIds": ids("o", 100) });
    crate::upgrade::list_readable(&all, &mut out);
    assert_eq!(out["failedIds"].as_array().unwrap().len(), 150);
    assert_eq!(out["openIds"].as_array().unwrap().len(), 50);
    assert_eq!(
        all.trace.borrow().iter().filter(|t| t.starts_with("get ")).count(),
        crate::upgrade::MAX_CALLER_READS
    );
}

/// `next` is checked strictly: the position of 0.5.1 (`skip`, no `pass`) and anything malformed is
/// refused; the forms of this version come back unchanged.
#[test]
fn next_is_checked_strictly() {
    for bad in [
        json!({ "step": "mdplain", "after": null }),
        json!({ "step": "mdplain", "after": null, "skip": [{ "step": "mdplain", "id": "d1" }] }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "skip": [] }),
        json!({ "step": "mdplain", "after": null, "pass": 0 }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "progress": "yes" }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "open": { "count": 1 } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "until": { "step": "mdplain" } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "until": { "step": "mdplain", "id": "d1" } }),
        json!({ "step": "mdplain", "after": null, "pass": 2, "until": { "pass": 1, "step": "mdplain", "id": "d1" } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "until": { "pass": 1, "step": "mdplain", "id": "d1", "x": 1 } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "failure": { "step": "mdplain", "id": "d1", "tries": 1 } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "until": { "step": "mdplain", "id": "d1" },
                "failure": { "step": "mdplain", "id": "d1", "tries": 4 } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "tally": { "count": 1, "ids": [] } }),
        json!({ "step": "report", "after": null, "pass": 1, "tally": { "count": "1", "ids": [] } }),
        // a pass after the first names its steps, and only such a pass
        json!({ "step": "mdplain", "after": null, "pass": 2 }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "steps": ["mdplain"] }),
        json!({ "step": "mdplain", "after": null, "pass": 2, "steps": [] }),
        json!({ "step": "mdplain", "after": null, "pass": 2, "steps": ["channels"] }),
        json!({ "step": "mdplain", "after": null, "pass": 2, "steps": ["mdplain", "mdplain"] }),
        json!({ "step": "mdplain", "after": null, "pass": 2, "steps": ["mdplain", "report"] }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "openSteps": ["nothing"] }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "unmigratable": { "count": 1 } }),
    ] {
        assert_eq!(Cursor::from_state(&bad), None, "{bad}");
        let e = upgrade_stock(&clerk(), &tenant(vec![], &[]), &json!({ "next": bad })).unwrap_err();
        assert!(e.contains("dms.bad_params"), "{e}");
    }
    for good in [
        json!({ "step": "mdplain", "after": "d1", "pass": 2, "progress": true, "open": { "count": 3, "ids": ["d0"] },
                "steps": ["renderRecords", "mdplain"], "openSteps": ["mdplain"] }),
        json!({ "step": "unpackStates", "after": null, "pass": 1, "openSteps": ["renderRecords"],
                "unmigratable": { "count": 2, "ids": ["d3", "d4"] } }),
        json!({ "step": "report", "after": null, "pass": 3, "unmigratable": { "count": 1, "ids": ["d3"] } }),
        json!({ "step": "channels", "after": null, "pass": 1,
                "until": { "pass": 2, "step": "rooms", "id": "d7", "unmarked": true } }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "until": { "pass": 1, "step": "mdplain", "id": "d1", "final": true },
                "failure": { "step": "mdplain", "id": "d1", "cause": "type.invalid", "tries": 3 } }),
        json!({ "step": "report", "after": "m1", "pass": 1, "tally": { "count": 1, "ids": ["o1"] } }),
    ] {
        assert_eq!(Cursor::from_state(&good).map(|c| c.to_state()), Some(good.clone()));
    }
}

/// A `next` of an earlier version at a step that is gone since 0.8.0 (`binders`, `readers`,
/// `sourceAssignments`) is taken: it goes on at the start of the step that followed it, or of the
/// next step the pass runs (the report when none is left). An object to stop at or a failure to
/// mark in such a step is dropped, and so is such a step in `steps` and `openSteps`, the position
/// within a binder, and the count of the deprecated profiles in the report's position.
#[test]
fn a_next_at_a_step_that_is_gone_goes_on_with_the_next_step() {
    for (old, now) in [
        (
            json!({ "step": "binders", "after": "b1", "binder": "b2", "at": 7, "pass": 1 }),
            json!({ "step": "channels", "after": null, "pass": 1 }),
        ),
        (
            json!({ "step": "readers", "after": "c1", "pass": 1, "progress": true, "openSteps": ["binders", "mdplain"] }),
            json!({ "step": "rooms", "after": null, "pass": 1, "progress": true, "openSteps": ["mdplain"] }),
        ),
        (
            json!({ "step": "sourceAssignments", "after": "a1", "pass": 1, "unmigratable": { "count": 1, "ids": ["a1"] } }),
            json!({ "step": "rooms", "after": null, "pass": 1, "unmigratable": { "count": 1, "ids": ["a1"] } }),
        ),
        // a later pass: on with the next of its steps, or the report when none is left
        (
            json!({ "step": "binders", "after": null, "pass": 2, "steps": ["binders", "contentHash"], "openSteps": ["binders"] }),
            json!({ "step": "contentHash", "after": null, "pass": 2, "steps": ["contentHash"] }),
        ),
        (
            json!({ "step": "readers", "after": null, "pass": 2, "steps": ["readers"], "open": { "count": 1, "ids": ["c1"] } }),
            json!({ "step": "report", "after": null, "pass": 2, "open": { "count": 1, "ids": ["c1"] } }),
        ),
        // the object to stop at and the failure to mark of a step that is gone
        (
            json!({ "step": "mdplain", "after": null, "pass": 1, "until": { "pass": 1, "step": "binders", "id": "d7" },
                    "failure": { "step": "binders", "id": "d7", "cause": "type.invalid", "tries": 1 } }),
            json!({ "step": "mdplain", "after": null, "pass": 1 }),
        ),
        // the count of the deprecated profiles in the report's position
        (
            json!({ "step": "report", "after": "m1", "pass": 1, "tally": { "count": 1, "ids": ["o1"] },
                    "deprecated": { "after": null, "sourceReader": 1, "sourceAdmin": 0 } }),
            json!({ "step": "report", "after": "m1", "pass": 1, "tally": { "count": 1, "ids": ["o1"] } }),
        ),
    ] {
        assert_eq!(Cursor::from_state(&old).map(|c| c.to_state()), Some(now), "{old}");
    }
    // still refused: a position within a binder at another step or without its place, the count
    // elsewhere than in the report, a step of no version
    for bad in [
        json!({ "step": "rooms", "after": null, "pass": 1, "binder": "b1", "at": 0 }),
        json!({ "step": "binders", "after": null, "pass": 1, "binder": "b1" }),
        json!({ "step": "rooms", "after": null, "pass": 1, "deprecated": { "after": null, "sourceReader": 0, "sourceAdmin": 0 } }),
        json!({ "step": "folders", "after": null, "pass": 1 }),
    ] {
        assert_eq!(Cursor::from_state(&bad), None, "{bad}");
    }
    // a run paused within a binder goes on with the channels
    let mut f = tenant(
        vec![
            sourced(doc("d01", None), "s1"),
            with_room(scan_source("s1", true), "r-s1"),
            json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
        ],
        &[],
    );
    let paused = json!({ "step": "binders", "after": "b1", "binder": "b1", "at": 3, "pass": 1 });
    let d = drive(&mut f, json!({ "next": paused }), |_| {});
    assert!(d.errors.is_empty(), "{:?}", d.errors);
    assert_eq!(d.total["channels"]["linked"], 1);
    assert_eq!(f.views["d01"]["references"]["channel"], json!(["s1"]));
}

/// The named filters of the steps, as the catalog declares them; the test host evaluates the same
/// conditions.
#[test]
fn the_steps_find_their_work_through_named_filters() {
    let flat = super::module_flat();
    let missing = "_content.exists()".to_string();
    for (name, type_, filter) in [
        (
            "upgradeRendition",
            "dms:Document",
            "mdStage.exists() and not(_frozen = true and renderRecord.exists())".to_string(),
        ),
        (
            "upgradeUnpackAttempt",
            "dms:Document",
            "unpackOutcome.exists() and not(_frozen = true and unpackRecord.exists())".to_string(),
        ),
        (
            "upgradeUnpackState",
            "dms:Document",
            "unpackState.exists() and not(_frozen = true and unpackRecord.exists())".to_string(),
        ),
        ("upgradeMissingRecord", "dms:Document", missing),
        ("upgradeMdplain", "dms:Document", "_texts.md.exists()".to_string()),
        (
            "upgradeArchiveHashes",
            "dms:Document",
            "archiveId.exists() and archiveSha256.empty() and not(_frozen = true)".to_string(),
        ),
        (
            "upgradeOpenRuns",
            "dms:UnpackRecord",
            "unpackOutcome = 'partial' or unpackState in ('waiting', 'stale')".to_string(),
        ),
        (
            "upgradeUnpackPending",
            "dms:UnpackRecord",
            "unpackState.empty() and not(unpackOutcome in ('partial', 'ok', 'empty', 'skipped'))".to_string(),
        ),
        (
            "upgradeUnpackLogs",
            "dms:UnpackRecord",
            "unpackState.empty() and unpackOutcome in ('ok', 'empty', 'skipped')".to_string(),
        ),
        (
            "upgradeChannel",
            "dms:Document",
            "source.exists() and channel.empty() and not(_frozen = true)".to_string(),
        ),
        ("upgradeMovedDocuments", "dms:Document", "channel.formerRooms.exists()".to_string()),
        ("upgradeMovedChannels", "dms:Channel", "formerRooms.exists()".to_string()),
    ] {
        let def = format!(r#"{name}: {{ type: "{type_}", where: "{filter}" }}"#);
        assert!(flat.contains(&def), "{def}");
    }
    // the filters of the steps that are gone since 0.8.0 are gone with them
    for name in ["upgradeBinder", "upgradeReaders", "upgradeSourceAssignments"] {
        assert!(!flat.contains(&format!("{name}:")), "{name}");
    }
    for step in Step::ALL {
        let (type_, filter) = step.query();
        match step {
            Step::ClearFailures | Step::Report => assert_eq!((type_, filter), ("dms:UpgradeFailure", None)),
            // every scan source; the reader assignments by their profile, as the update hook
            Step::CatchUpChannels => assert_eq!((type_, filter), ("dms:ScanSource", None)),
            // every channel: the seats of its room
            Step::CatchUpSeats => assert_eq!((type_, filter), ("dms:Channel", None)),
            Step::CatchUpReaders => assert_eq!(
                (type_, filter),
                (
                    "base:Assignment",
                    Some("profile in ('dms:channelReader', 'dms:sourceReader', 'dms:einvoiceReader')")
                )
            ),
            _ => assert!(
                filter.is_some_and(|w| w.starts_with("@dms:upgrade") && !w.contains(' ')),
                "{step:?}"
            ),
        }
    }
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

/// A real failure at a document that is deleted before the redo: the redo never reaches it, so the
/// object to stop at is forgotten at the end of the pass instead of being carried into the next
/// one (where `next` would be refused). A lock held on another document keeps a second pass going.
#[test]
fn an_object_to_stop_at_that_is_gone_is_forgotten_at_the_end_of_the_pass() {
    let mut f = three();
    f.fail_at = Some(("d01".into(), LOCKED.into()));
    f.fail_on = vec![("d02".into(), REAL.into())];
    // deleted right after the call that failed on it (the second failed call)
    let mut failures = 0;
    let d = drive(&mut f, json!({}), |f| {
        failures += 1;
        if failures == 2 {
            f.views.remove("d02");
            sync(f);
        }
    });
    assert_eq!(
        named(&d.errors)[..2],
        [
            ("dms.upgrade_object_failed".to_string(), "d01".to_string()),
            ("dms.upgrade_object_failed".to_string(), "d02".to_string()),
        ]
    );
    assert_eq!(d.passes, 2, "the lock at d01 gets a second pass");
    assert_eq!((d.last["open"].clone(), d.last["openIds"].clone()), (json!(1), json!(["d01"])));
    assert_eq!(records_of(&f, "d03"), 1);
}

/// Writing `mdplain` is no progress of a pass: a text that never reads back as written, with a
/// lock held in the same step, still ends the run after one pass.
#[test]
fn an_mdplain_that_never_settles_does_not_keep_the_run_going() {
    let mut f = tenant(vec![doc("e01", Some(DOCX)), doc("unsettled1", Some(DOCX))], &["e01", "unsettled1"]);
    f.fail_at = Some(("e01".into(), LOCKED.into()));
    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(d.passes, 1);
    assert_eq!((d.last["open"].clone(), d.last["openIds"].clone()), (json!(1), json!(["e01"])));
    assert_eq!(d.last["passes"], 1);
    // a second run writes it again: it never settles, and still ends
    let again = drive(&mut f, json!({}), |_| {});
    assert_eq!(again.last["passes"], 1);
    assert!(again.total["mdplain"]["written"].as_u64().unwrap() >= 1);
}

/// At most ten passes: a pass that ends with objects open and progress at the tenth ends the run
/// with the report of what is open; at the ninth another pass starts.
#[test]
fn a_run_ends_after_ten_passes() {
    let mut f = tenant(vec![], &[]);
    let at = |pass: u32| {
        json!({ "step": "channels", "after": null, "pass": pass, "progress": true,
                "open": { "count": 1, "ids": ["x1"] }, "steps": ["channels"], "openSteps": ["channels"] })
    };
    assert_eq!(crate::upgrade::MAX_PASSES, 10);
    // at the ninth, a tenth pass runs (and finds nothing open)
    let d = drive(&mut f, json!({ "next": at(9) }), |_| {});
    assert_eq!((d.last["open"].clone(), d.last["passes"].clone()), (json!(0), json!(10)));
    // at the tenth, the run ends with the object open
    let d = drive(&mut f, json!({ "next": at(10) }), |_| {});
    assert_eq!(
        (d.last["open"].clone(), d.last["openIds"].clone(), d.last["passes"].clone()),
        (json!(1), json!(["x1"]), json!(10))
    );
}

/// A pass after the first runs only the steps that left objects open: a lock in the step for
/// rendering records does not read every `md` again. What a step finds but cannot bring over (a
/// frozen mail with an old record, which gets no new one) is neither open nor progress; the last
/// answer reports it as `unmigratable`. A document whose old record stays attached because of a
/// lock gets no fresh record from the step for missing records: its own comes in the next pass.
#[test]
fn later_passes_retry_only_the_open_steps_and_unmigratable_objects_are_reported() {
    let mut f = tenant(
        vec![
            rendition(doc("d01", Some(PDF)), "text", "ok", 1),
            rendition(doc("d02", Some(PDF)), "text", "ok", 1),
            frozen(rendition(doc("m01", Some(MAIL)), "text", "ok", 1)),
            doc("e01", Some(DOCX)),
        ],
        &["e01"],
    );
    f.fail_at = Some(("d01".into(), LOCKED.into()));
    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(d.passes, 2);
    assert_eq!(d.total["mdplain"]["checked"], 1, "the second pass does not read md again");
    assert_eq!(records_of(&f, "d01"), 0, "no fresh record while the old one is attached");
    assert_eq!(records_of(&f, "d02"), 1);
    assert_eq!((d.last["open"].clone(), d.last["openIds"].clone()), (json!(1), json!(["d01"])));
    assert_eq!(
        (d.last["unmigratable"].clone(), d.last["unmigratableIds"].clone()),
        (json!(1), json!(["m01"]))
    );
    // released, the next run brings d01 over with the fields of its old record
    f.fail_at = None;
    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(records_of(&f, "d01"), 1);
    let record = f
        .views
        .values()
        .find(|v| v["types"][0]["type"] == "dms:RenderRecord" && v["parts"][0]["attributes"]["documentId"] == "d01")
        .unwrap();
    assert_eq!(record["parts"][0]["attributes"]["mdStage"], "text", "the fields of its old record");
    assert_eq!((d.last["open"].clone(), d.last["unmigratable"].clone()), (json!(0), json!(1)));
    assert_eq!(d.last["passes"], 1);
}

/// The `mdplain` of a document as stored, if any.
fn mdplain_of(f: &Fake, id: &str) -> Option<String> {
    f.texts.get(&(id.to_string(), "dms:mdplain".to_string())).cloned()
}

/// A tenant with a document with an old rendering record (`r01`), documents with `md` (`e*`) and a
/// document of a scan source without `channel` (`c01`).
fn mixed(md_docs: usize) -> Fake {
    let mut objects = vec![
        rendition(doc("r01", Some(PDF)), "text", "ok", 1),
        sourced(doc("c01", None), "s1"),
        with_room(scan_source("s1", true), "r-s1"),
        json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
    ];
    let ids: Vec<String> = (0..md_docs).map(|i| format!("e{i:02}")).collect();
    for id in &ids {
        objects.push(doc(id, Some(DOCX)));
    }
    let md: Vec<&str> = ids.iter().map(String::as_str).collect();
    tenant(objects, &md)
}

/// `skipMdplain`: the run leaves the step for `mdplain` out, in every call, and ends; everything
/// else comes over.
#[test]
fn skip_mdplain_leaves_mdplain_untouched() {
    let mut f = mixed(3);
    let c = clerk();
    let mut params = json!({ "skipMdplain": true });
    let mut total = json!({});
    for _ in 0..50 {
        let out = upgrade_stock(&c, &f, &params).unwrap();
        apply(&mut f);
        add(&mut total, &out);
        match out.get("next") {
            Some(n) => {
                assert_eq!(n["skipMdplain"], true, "{n}");
                assert_ne!(n["step"], "mdplain");
                params = json!({ "next": n });
            }
            None => break,
        }
    }
    assert_eq!(total["mdplain"], json!({ "checked": 0, "written": 0 }));
    for i in 0..3 {
        assert_eq!(mdplain_of(&f, &format!("e{i:02}")), None);
    }
    assert_eq!(records_of(&f, "r01"), 1);
    assert_eq!(total["channels"]["linked"], 1);
}

/// `only: "mdplain"`: a run of that step alone; nothing else is touched, and it ends with the
/// usual report.
#[test]
fn only_mdplain_touches_nothing_else() {
    let mut f = mixed(3);
    let d = drive(&mut f, json!({ "only": "mdplain" }), |_| {});
    assert_eq!(d.total["mdplain"], json!({ "checked": 3, "written": 3 }));
    for i in 0..3 {
        assert_eq!(mdplain_of(&f, &format!("e{i:02}")), Some(plain(MD)));
    }
    assert_eq!(records_of(&f, "r01"), 0);
    assert!(f.views["r01"]["types"].to_string().contains("dms:Rendition"));
    assert!(crate::view::listed(&f.views["c01"], "channel").is_empty());
    assert_eq!(d.total["renderRecords"]["created"], 0);
    assert_eq!(d.total["channels"]["linked"], 0);
    assert_eq!((d.last["open"].clone(), d.last["failed"].clone()), (json!(0), json!(0)));
    // a lock in the step behaves as in the others: open, a second pass of the step alone
    let mut f = mixed(3);
    f.fail_at = Some(("e01".into(), LOCKED.into()));
    let d = drive(&mut f, json!({ "only": "mdplain" }), |_| {});
    assert_eq!((d.last["open"].clone(), d.last["openIds"].clone()), (json!(1), json!(["e01"])));
    assert_eq!(records_of(&f, "r01"), 0);
}

/// The step for `mdplain` handles at most 10 documents per call: 25 documents take 3 calls.
#[test]
fn twenty_five_documents_in_the_step_for_mdplain_take_three_calls() {
    assert_eq!(crate::upgrade::MDPLAIN_DOCUMENTS_PER_SECTION, 10);
    let mut f = mixed(25);
    let c = clerk();
    let mut params = json!({ "only": "mdplain" });
    let mut checked = vec![];
    for _ in 0..20 {
        let out = upgrade_stock(&c, &f, &params).unwrap();
        apply(&mut f);
        let n = out["mdplain"]["checked"].as_u64().unwrap();
        if n > 0 {
            checked.push(n);
        }
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => break,
        }
    }
    assert_eq!(checked, vec![10, 10, 5]);
}

/// With a clock, a call ends with `more` after 4 s once it has handled an object; the run still
/// brings everything over.
#[test]
fn a_call_ends_after_its_time_budget() {
    let objects: Vec<Value> = (0..30)
        .map(|i| rendition(doc(&format!("d{i:02}"), Some(PDF)), "text", "ok", 1))
        .collect();
    let mut f = tenant(objects.clone(), &[]);
    // each reading of the clock a second later
    f.clock.set(Some(0));
    f.tick_ms = 1000;
    let c = clerk();
    let out = upgrade_stock(&c, &f, &json!({})).unwrap();
    let created = out["renderRecords"]["created"].as_u64().unwrap();
    // read at the start, then before each document after the first: the fifth reading is at 4 s
    assert_eq!(created, 4);
    assert_eq!(out["more"], true);
    f.orders.borrow_mut().clear();
    let d = drive(&mut f, json!({}), |_| {});
    assert_eq!(d.last["open"], 0);
    for i in 0..30 {
        assert_eq!(records_of(&f, &format!("d{i:02}")), 1);
    }
    // without a clock, one call takes all 30
    let f = tenant(objects, &[]);
    let out = upgrade_stock(&c, &f, &json!({})).unwrap();
    assert_eq!(out["renderRecords"]["created"], 30);
}

/// The options come back in `next` and are checked strictly.
#[test]
fn the_options_are_carried_in_next_and_checked() {
    for good in [
        json!({ "step": "channels", "after": null, "pass": 1, "skipMdplain": true }),
        json!({ "step": "mdplain", "after": "d1", "pass": 1, "only": "mdplain" }),
        json!({ "step": "report", "after": null, "pass": 1, "only": "mdplain" }),
        json!({ "step": "clearFailures", "after": null, "pass": 1, "only": "mdplain" }),
        json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" }),
        json!({ "step": "rooms", "after": null, "pass": 1, "only": ["channels", "rooms"] }),
        json!({ "step": "channels", "after": null, "pass": 1, "skipMdplain": true, "skip": ["missingRecords"] }),
        json!({ "step": "renderRecords", "after": null, "pass": 1, "skip": ["missingRecords", "rooms"] }),
    ] {
        assert_eq!(Cursor::from_state(&good).map(|c| c.to_state()), Some(good.clone()));
    }
    for bad in [
        json!({ "step": "mdplain", "after": null, "pass": 1, "skipMdplain": true }),
        json!({ "step": "channels", "after": null, "pass": 1, "only": "mdplain" }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "only": "channels" }),
        json!({ "step": "missingRecords", "after": null, "pass": 1, "skip": ["missingRecords"] }),
        json!({ "step": "channels", "after": null, "pass": 1, "skip": [] }),
        json!({ "step": "channels", "after": null, "pass": 1, "only": "report" }),
        json!({ "step": "channels", "after": null, "pass": 1, "skipMdplain": "yes" }),
        json!({ "step": "mdplain", "after": null, "pass": 1, "only": "mdplain", "skipMdplain": true }),
    ] {
        assert_eq!(Cursor::from_state(&bad), None, "{bad}");
    }
    let f = tenant(vec![], &[]);
    for bad in [
        json!({ "skipMdplain": "yes" }),
        json!({ "skipMdplain": 1 }),
        json!({ "only": "report" }),
        json!({ "only": "clearFailures" }),
        json!({ "only": 1 }),
        json!({ "only": [] }),
        json!({ "skip": "nope" }),
        json!({ "skip": ["rooms", 1] }),
        json!({ "stepOver": true }),
        json!({ "stepOver": "yes" }),
        json!({ "only": "mdplain", "skipMdplain": true }),
        json!({ "only": "rooms", "skip": "rooms" }),
    ] {
        let e = upgrade_stock(&clerk(), &f, &bad).unwrap_err();
        assert!(e.contains("dms.bad_params"), "{bad}: {e}");
    }
}

/// The last `next` of a paused run of the earlier version is taken: alone, with `skipMdplain` (it
/// goes on at the channels) and with `only: "mdplain"` (it goes on in the step from there).
#[test]
fn a_paused_next_of_the_earlier_version_is_taken() {
    let paused = json!({"after":"2847dba3-f419-4f84-bfc5-eb13f2859390","pass":1,"progress":true,"step":"mdplain"});
    assert!(Cursor::from_state(&paused).is_some());
    let before = "1a000000-0000-4000-8000-000000000000";
    let after = "3a000000-0000-4000-8000-000000000000";
    let tenant_ = || {
        tenant(
            vec![
                doc(before, Some(DOCX)),
                doc(after, Some(DOCX)),
                sourced(doc("c01", None), "s1"),
                with_room(scan_source("s1", true), "r-s1"),
                json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
            ],
            &[before, after],
        )
    };
    // with skipMdplain: straight on to the channels, no mdplain read
    let mut f = tenant_();
    let d = drive(&mut f, json!({ "next": paused, "skipMdplain": true }), |_| {});
    assert_eq!(d.total["mdplain"]["checked"], 0);
    assert_eq!(d.total["channels"]["linked"], 1);
    assert_eq!((mdplain_of(&f, before), mdplain_of(&f, after)), (None, None));
    // with only: on from the paused position in the step, nothing else
    let mut f = tenant_();
    let d = drive(&mut f, json!({ "next": paused, "only": "mdplain" }), |_| {});
    assert_eq!(d.total["mdplain"]["checked"], 1);
    assert_eq!((mdplain_of(&f, before), mdplain_of(&f, after)), (None, Some(plain(MD))));
    assert_eq!(d.total["channels"]["linked"], 0);
    // alone: as before, the step and then the channels
    let mut f = tenant_();
    let d = drive(&mut f, json!({ "next": paused }), |_| {});
    assert_eq!(
        (d.total["mdplain"]["checked"].clone(), d.total["channels"]["linked"].clone()),
        (json!(1), json!(1))
    );
}

/// A stored `mdplain` that differs from the cut only in a byte order mark, line endings, white
/// space at line ends or blank lines is not written again; one that differs in its words is.
#[test]
fn an_mdplain_that_differs_only_in_white_space_is_not_written_again() {
    use crate::upgrade::same_plain;
    assert!(same_plain("a\nb", "\u{feff}a  \r\nb\r\n\r\n"));
    assert!(same_plain("a\n\nb", "a\r\r\n\n\nb\n"));
    assert!(same_plain("\na\n", "a"));
    assert!(!same_plain("a\nb", "a b"));
    assert!(!same_plain("a\nb", "a\nc"));
    assert!(!same_plain("  a", "a"), "leading white space counts (code, lists)");
    let mut f = tenant(vec![doc("e01", Some(DOCX)), doc("e02", Some(DOCX))], &["e01", "e02"]);
    let cut = plain(MD);
    for (id, stored) in [
        ("e01", format!("\u{feff}{}\r\n\r\n", cut.replace('\n', "  \r\n"))),
        ("e02", format!("{cut} more")),
    ] {
        f.views.get_mut(id).unwrap()["texts"] = json!(["dms:md", "dms:mdplain"]);
        f.texts.insert((id.into(), "dms:mdplain".into()), stored);
    }
    sync(&mut f);
    let d = drive(&mut f, json!({ "only": "mdplain" }), |_| {});
    assert_eq!(d.total["mdplain"], json!({ "checked": 2, "written": 1 }));
    assert_eq!(mdplain_of(&f, "e02"), Some(cut));
}

/// A switched `next` keeps no step the run leaves out: not in the steps that left objects open,
/// so no later pass runs it. With `skipMdplain`, objects left open in the step for `mdplain` give
/// no pass of it; with `only: "mdplain"`, objects left open elsewhere give no pass of their step.
/// A pass without steps goes to the report, with those objects open.
#[test]
fn a_switched_next_drops_the_steps_the_run_leaves_out() {
    let mut f = mixed(1);
    let next = json!({ "step": "channels", "after": null, "pass": 1, "progress": true,
                       "open": { "count": 1, "ids": ["e09"] }, "openSteps": ["mdplain"] });
    let d = drive(&mut f, json!({ "next": next, "skipMdplain": true }), |_| {});
    assert_eq!(d.total["mdplain"]["checked"], 0);
    assert_eq!(mdplain_of(&f, "e00"), None);
    assert_eq!(d.total["channels"]["linked"], 1);
    assert_eq!(
        (d.last["open"].clone(), d.last["openIds"].clone(), d.last["passes"].clone()),
        (json!(1), json!(["e09"]), json!(1))
    );

    let mut f = mixed(1);
    let next = json!({ "step": "mdplain", "after": null, "pass": 1, "progress": true,
                       "open": { "count": 1, "ids": ["r01"] }, "openSteps": ["renderRecords"] });
    let d = drive(&mut f, json!({ "next": next, "only": "mdplain" }), |_| {});
    assert_eq!(d.total["mdplain"]["written"], 1);
    assert_eq!(records_of(&f, "r01"), 0);
    assert_eq!(d.total["channels"]["linked"], 0);
    assert_eq!((d.last["open"].clone(), d.last["passes"].clone()), (json!(1), json!(1)));

    // a pass after the first left with none of its steps goes to the report
    let mut f = mixed(1);
    let next = json!({ "step": "mdplain", "after": null, "pass": 2, "steps": ["mdplain"],
                       "open": { "count": 1, "ids": ["e09"] }, "openSteps": ["mdplain"] });
    let d = drive(&mut f, json!({ "next": next, "skipMdplain": true }), |_| {});
    assert_eq!(d.total["mdplain"]["checked"], 0);
    assert_eq!(d.total["channels"]["linked"], 0);
    assert_eq!(d.last["passes"], 2);
}

/// A switched `next` that leaves the step of a real failure still writes the failure's mark.
#[test]
fn a_switched_next_keeps_the_mark_to_write() {
    let mut f = mixed(1);
    let next = json!({ "step": "mdplain", "after": null, "pass": 1,
                       "until": { "pass": 1, "step": "mdplain", "id": "e00" },
                       "failure": { "step": "mdplain", "id": "e00", "cause": "type.invalid", "tries": 1 } });
    let d = drive(&mut f, json!({ "next": next, "skipMdplain": true }), |_| {});
    assert_eq!(marks(&f), vec![("e00".to_string(), "mdplain".to_string(), 1)]);
    assert_eq!(d.total["mdplain"]["checked"], 0);
    assert_eq!(d.total["channels"]["linked"], 1);
}

/// A document whose source is no channel (a scan source frozen before 0.6.0, which took no new
/// type) is left as it is and counted as unmigratable, once; the run ends.
#[test]
fn a_source_that_is_no_channel_leaves_its_documents_unmigratable() {
    let mut f = tenant(
        vec![
            sourced(doc("d01", None), "s1"),
            sourced(doc("d02", None), "s9"),
            sourced(doc("d03", None), "s2"),
            with_room(scan_source("s1", true), "r-s1"),
            json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
            frozen(scan_source("s9", false)),
            scan_source("s2", true),
        ],
        &[],
    );
    let (out, _, _) = upgrade_all(&mut f);
    // a channel without a room: the filing rule would refuse the link (no room to place into)
    assert_eq!(
        out["channels"],
        json!({ "linked": 1, "sourceNotChannel": 1, "withoutRoom": 1, "tooManyParts": 0, "followersLeft": 0 })
    );
    assert_eq!(out["unmigratable"], 2);
    assert_eq!(out["unmigratableIds"], json!(["d02", "d03"]));
    assert!(f.views["d03"]["references"].get("channel").is_none());
    assert_eq!(f.views["d01"]["references"]["channel"], json!(["s1"]));
    assert!(f.views["d02"]["references"].get("channel").is_none());
}

/// A task part on a view.
fn with_task(mut v: Value, role: &str, subject: &str) -> Value {
    v["types"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task" }));
    v["parts"].as_array_mut().unwrap().push(json!({ "type": "tasks:Task",
        "attributes": { "subject": subject, "status": "open", "role": role } }));
    v
}

fn titled(mut v: Value, title: &str) -> Value {
    v["parts"][0]["attributes"]["title"] = json!(title);
    v
}

fn failing(mut v: Value) -> Value {
    let a = &mut v["parts"][0]["attributes"];
    a["state"] = json!("failing");
    a["errorRun"] = json!(4);
    a["lastError"] = json!("imap.auth");
    a["lastErrorAt"] = json!(TRIED);
    v
}

fn record(id: &str, type_: &str, attrs: Value) -> Value {
    json!({ "id": id, "rooms": ["dms-work"], "types": [{ "type": type_ }], "parts": [{ "type": type_, "attributes": attrs }], "references": {} })
}

/// Documents with the mark of new content: a ZIP that was a PDF, with the PDF's rendering record
/// given up (a kind the ZIP has not), and a PDF whose record is still on earlier content.
fn pending_stock() -> Fake {
    let marked = |id: &str, media: &str| {
        let mut v = doc(id, Some(media));
        v["parts"][0]["attributes"]["contentPending"] = json!(media);
        v
    };
    tenant(
        vec![
            marked("p1", ZIP),
            record(
                "rp1",
                "dms:RenderRecord",
                json!({ "documentId": "p1", "mediaType": PDF, "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3, "inputSha256": "old" }),
            ),
            // the ZIP's own record caught up already
            record(
                "up1",
                "dms:UnpackRecord",
                json!({ "documentId": "p1", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0, "inputSha256": "sha-p1", "caughtUp": true }),
            ),
            marked("p2", PDF),
            record(
                "rp2",
                "dms:RenderRecord",
                json!({ "documentId": "p2", "mediaType": PDF, "hasMd": false, "mdTries": 0, "inputSha256": "old" }),
            ),
        ],
        &[],
    )
}

/// The step `contentPending` removes the record of a kind the new media type has not and empties
/// that mark; a record waiting for a drone keeps its mark; the task of the record removed is not
/// wanted any more; a second run writes nothing.
#[test]
fn the_step_content_pending_settles_marked_documents() {
    let mut f = pending_stock();
    let out = up_to_report(&f);
    assert_eq!(
        out["contentPending"],
        json!({ "documents": 2, "removed": 1, "staled": 0, "cleared": 1 }),
        "{out}"
    );
    assert_eq!(out["tasks"]["attached"], 0, "{out}");
    let ops: Vec<Value> = f
        .orders
        .borrow()
        .iter()
        .flat_map(|o| o.get("ops").unwrap_or(o).as_array().unwrap().clone())
        .collect();
    assert_eq!(
        ops,
        vec![
            json!({ "op": "delete", "id": "rp1" }),
            json!({ "op": "update", "id": "up1", "types": { "dms:UnpackRecord": { "caughtUp": null } } }),
            json!({ "op": "update", "id": "p1", "types": { "dms:Document": { "contentPending": null } } }),
            // the record caught up comes over as the work type of 0.7.0
            json!({ "op": "attach", "id": "p1", "type": "dms:UnpackPending", "values": { "sha256": "sha-p1" } }),
            json!({ "op": "delete", "id": "up1" }),
        ]
    );
    apply(&mut f);
    let out = up_to_report(&f);
    assert_eq!(out["contentPending"]["documents"], 1, "{out}");
    assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
}

/// What the step `tasks` finds: failing channels (with a room dms made, adopted, with a task of
/// another module, with an outdated task of dms), rendering and unpacking records given up and
/// not, final failure marks and one below.
fn task_stock() -> Fake {
    let room = |id: &str, parent: &str| json!({ "id": id, "types": [{ "type": "base:Room" }], "references": { "parent": [parent] } });
    tenant(
        vec![
            room("r-cf", "r-dms"),
            room("r-cs", "r-dms"),
            room("r-cx", "r-dms"),
            room("r-ad", "r-mail"),
            failing(channel_with("cf", "r-cf", &[])),
            with_task(failing(channel_with("cs", "r-cs", &[])), "dms:intakeResponsible", "old subject"),
            with_task(failing(channel_with("cx", "r-cx", &[])), "mail:owner", "theirs"),
            failing(channel_with("ca", "r-ad", &[])),
            titled(doc("d1", None), "Invoice"),
            record(
                "rr1",
                "dms:RenderRecord",
                json!({ "documentId": "d1", "mediaType": PDF, "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3 }),
            ),
            record(
                "rr2",
                "dms:RenderRecord",
                json!({ "documentId": "d2", "mediaType": PDF, "hasMd": false, "mdStage": "text", "mdOutcome": "failed", "mdTries": 3 }),
            ),
            record(
                "ur1",
                "dms:UnpackRecord",
                json!({ "documentId": "gone", "unpackOutcome": "failed", "unpackTries": 3, "unpackParts": 0, "unpackBytes": 0 }),
            ),
            record(
                "uf1",
                "dms:UpgradeFailure",
                json!({ "objectId": "d1", "step": "channels", "tries": 3, "cause": "rights.denied" }),
            ),
            record(
                "uf2",
                "dms:UpgradeFailure",
                json!({ "objectId": "d2", "step": "channels", "tries": 2 }),
            ),
        ],
        &[],
    )
}

/// Unpacking records of 0.6 and their parts: an open run with a part of it and one of an earlier run,
/// a record closed ok, one failed, one with leftover parts, and one of a frozen archive.
fn types_stock() -> Fake {
    let archive = |id: &str, parts: &[&str]| {
        let mut v = doc(id, Some(ZIP));
        if !parts.is_empty() {
            v["references"]["parts"] = json!(parts);
        }
        v
    };
    let part = |id: &str, of: &str, run: Option<i64>| {
        let mut v = doc(id, Some(PDF));
        v["parts"][0]["attributes"]["archiveId"] = json!(of);
        if let Some(r) = run {
            v["parts"][0]["attributes"]["archiveRun"] = json!(r);
        }
        v["references"]["container"] = json!([of]);
        v
    };
    let ur = |id: &str, of: &str, attrs: Value| {
        let mut a = attrs;
        a["documentId"] = json!(of);
        a["inputSha256"] = json!(format!("sha-{of}"));
        record(id, "dms:UnpackRecord", a)
    };
    tenant(
        vec![
            archive("z1", &["zp1", "zp2"]),
            part("zp1", "z1", Some(2)),
            part("zp2", "z1", Some(1)),
            ur(
                "u1",
                "z1",
                json!({ "unpackOutcome": "partial", "unpackRun": 2, "unpackParts": 1, "unpackBytes": 1, "unpackTries": 0 }),
            ),
            archive("z2", &[]),
            ur(
                "u2",
                "z2",
                json!({ "unpackOutcome": "ok", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1, "unpackTool": "unzip" }),
            ),
            archive("z3", &[]),
            ur(
                "u3",
                "z3",
                json!({ "unpackOutcome": "failed", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 2 }),
            ),
            archive("z4", &["zp4"]),
            part("zp4", "z4", None),
            ur(
                "u4",
                "z4",
                json!({ "unpackState": "stale", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
            ),
            frozen(archive("z5", &[])),
            ur(
                "u5",
                "z5",
                json!({ "unpackOutcome": "ok", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1 }),
            ),
        ],
        &[],
    )
}

/// The steps of 0.7.0 bring the unpacking records over: hashes at the parts of the run, the work
/// type for open and failed records, a log for closed ones, leftover parts deleted; the record of a
/// frozen archive stays; a second run writes nothing.
#[test]
fn records_become_part_types_and_go() {
    let mut f = types_stock();
    let (out, _, _) = upgrade_all(&mut f);
    let t = &out["unpackTypes"];
    assert_eq!(
        [&t["hashesSet"], &t["pending"], &t["logs"], &t["partsDeleted"], &t["deleted"]],
        [&json!(1), &json!(3), &json!(1), &json!(1), &json!(4)],
        "{out}"
    );
    assert!(t["hashesUnknown"].as_u64() >= Some(2) && t["frozen"].as_u64() >= Some(1), "{out}");
    let attrs = |id: &str| f.views[id]["parts"][0]["attributes"].clone();
    assert_eq!(attrs("zp1")["archiveSha256"], "sha-z1");
    assert!(attrs("zp1").get("archiveRun").is_none());
    assert!(attrs("zp2").get("archiveSha256").is_none(), "a part of an earlier run is left");
    let has = |id: &str, t: &str| f.views[id]["types"].to_string().contains(t);
    for id in ["z1", "z3", "z4"] {
        assert!(has(id, "dms:UnpackPending"), "{id}");
    }
    assert!(has("z2", "dms:UnpackLog") && !has("z2", "dms:UnpackPending"));
    assert!(!f.views.contains_key("zp4"), "leftover parts go");
    for r in ["u1", "u2", "u3", "u4"] {
        assert!(!f.views.contains_key(r), "{r}");
    }
    assert!(f.views.contains_key("u5") && !has("z5", "dms:UnpackPending"), "frozen: stays");
    let (again, _, orders) = upgrade_all(&mut f);
    assert_eq!(orders, 0, "{again}");
}

/// Records without `inputSha256`: of documents with content, of one without, of one gone.
fn input_stock() -> Fake {
    tenant(
        vec![
            doc("d1", Some(PDF)),
            doc("d2", None),
            doc("z1", Some(ZIP)),
            record(
                "rr1",
                "dms:RenderRecord",
                json!({ "documentId": "d1", "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
            ),
            record(
                "rr2",
                "dms:RenderRecord",
                json!({ "documentId": "d2", "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
            ),
            record(
                "rr3",
                "dms:RenderRecord",
                json!({ "documentId": "gone", "mediaType": PDF, "hasMd": false, "mdTries": 0, "inputSha256": "known" }),
            ),
            record(
                "ur1",
                "dms:UnpackRecord",
                json!({ "documentId": "z1", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
            ),
            record(
                "ur2",
                "dms:UnpackRecord",
                json!({ "documentId": "gone", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
            ),
        ],
        &[],
    )
}

/// The step `inputSha256` gives each record the hash of its document's current content (records
/// of earlier versions are taken to be on it); records whose document has no content or is gone
/// are left and counted; a second run writes nothing.
#[test]
fn the_step_input_sha256_fills_records_once() {
    let mut f = input_stock();
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(
        out["inputSha256"],
        json!({ "renderRecords": 2, "unpackRecords": 2, "filled": 2, "replaced": 0, "withoutContent": 2 })
    );
    assert_eq!(f.views["rr1"]["parts"][0]["attributes"]["inputSha256"], "sha-d1");
    // the unpacking record comes over as the work type of its archive, and goes
    assert!(!f.views.contains_key("ur1"));
    assert!(f.views["z1"]["types"].to_string().contains("dms:UnpackPending"));
    assert!(f.views["rr2"]["parts"][0]["attributes"].get("inputSha256").is_none());
    assert_eq!(f.views["rr3"]["parts"][0]["attributes"]["inputSha256"], "known");
    let (again, _, _) = upgrade_all(&mut f);
    assert_eq!(again["inputSha256"]["filled"], 0);
}

/// The step `tasks` gives each open object of a dms process its task, brings an outdated subject
/// up to date, leaves adopted channels and task parts of other modules alone, and writes nothing
/// on a second run.
#[test]
fn the_step_tasks_gives_open_objects_their_task_once() {
    let mut f = task_stock();
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(
        out["tasks"],
        json!({ "channels": 4, "renderRecords": 1, "unpackRecords": 0, "marks": 1,
                "attached": 3, "updated": 1, "detached": 0, "foreign": 1, "blocked": 0, "denied": 0 })
    );
    let task = |id: &str| {
        f.views[id]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["type"] == "tasks:Task")
            .map(|p| p["attributes"].clone())
    };
    assert_eq!(
        task("cf"),
        Some(
            json!({ "subject": "Channel \"cf\" failing since 2026-01-02T03:04:05Z; 4 errors in a row, last imap.auth at 2026-01-02T03:04:05Z",
                     "status": "open", "role": "dms:intakeResponsible" })
        )
    );
    assert_eq!(
        task("cs").unwrap()["subject"],
        task("cf").unwrap()["subject"].as_str().unwrap().replace("\"cf\"", "\"cs\"")
    );
    assert_eq!(
        task("cx"),
        Some(json!({ "subject": "theirs", "status": "open", "role": "mail:owner" }))
    );
    assert_eq!(task("ca"), None, "an adopted channel's process is its module's");
    assert_eq!(
        task("rr1"),
        Some(
            json!({ "subject": "Rendering of document d1 given up: stage docling failed 3 times", "status": "open", "role": "dms:preparationResponsible" })
        )
    );
    assert_eq!(task("rr2"), None, "a PDF's text layer hands on to docling");
    // the unpacking record given up went (its document is gone) in the steps of 0.7.0, before the
    // step that would give it a task
    assert!(!f.views.contains_key("ur1"));
    assert_eq!(
        task("uf1"),
        Some(
            json!({ "subject": "Stock upgrade passes over d1 in step channels after 3 failures: rights.denied",
                     "status": "open", "role": "dms:stockResponsible" })
        )
    );
    assert_eq!(task("uf2"), None);
    // repeatable: nothing written the second time
    let (again, _, orders) = upgrade_all(&mut f);
    assert_eq!(orders, 0, "{again}");
    // the unpacking record went in the first run
    assert_eq!(
        again["tasks"],
        json!({ "channels": 4, "renderRecords": 1, "unpackRecords": 0, "marks": 1,
                "attached": 0, "updated": 0, "detached": 0, "foreign": 1, "blocked": 0, "denied": 0 })
    );
}

/// The step `channelFaults`: a `failing` channel of an earlier version gets its fault (at least
/// three errors, so its task stays) and becomes `active`; a channel with errors in a row but not
/// failing gets its fault with its count; refused items go to `dms:RejectedCases`; a channel with
/// only an empty run of errors loses the field; every fault field is emptied; a second run writes
/// nothing.
#[test]
fn failing_channels_of_the_stock_get_their_fault() {
    let with = |mut v: Value, attrs: Value| {
        for (k, x) in attrs.as_object().unwrap() {
            v["parts"][0]["attributes"][k] = x.clone();
        }
        v
    };
    let room = |id: &str| json!({ "id": id, "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } });
    let mut f = tenant(
        vec![
            room("r-c1"),
            room("r-c2"),
            room("r-c3"),
            room("r-c4"),
            with_task(
                with(
                    channel_with("c1", "r-c1", &[]),
                    json!({ "state": "failing", "errorRun": 2, "failingSince": "2026-01-01T00:00:00Z", "lastError": "imap.auth",
                            "lastErrorText": "login refused", "lastErrorAt": TRIED, "lastErrorBy": "addon",
                            "rejectedCases": [{ "code": "x", "ref": "a" }], "rejectedOpen": 1, "lastRejectedAt": TRIED }),
                ),
                "dms:intakeResponsible",
                "old",
            ),
            with(
                channel_with("c2", "r-c2", &[]),
                json!({ "errorRun": 1, "lastError": "scanner.offline", "lastErrorAt": TRIED }),
            ),
            with(channel_with("c3", "r-c3", &[]), json!({ "errorRun": 0, "location": "/srv/in" })),
            channel_with("c4", "r-c4", &[]),
        ],
        &[],
    );
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(
        out["channelFaults"],
        json!({ "channels": 3, "faults": 2, "rejectedCases": 1, "activated": 1 })
    );
    let part = |id: &str, t: &str| {
        f.views[id]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["type"] == t)
            .map(|p| p["attributes"].clone())
    };
    assert_eq!(
        part("c1", "dms:ChannelFault"),
        Some(
            json!({ "code": "imap.auth", "text": "login refused", "since": "2026-01-01T00:00:00Z", "lastAt": TRIED,
                     "reportedBy": "addon", "run": 3 })
        )
    );
    assert_eq!(
        part("c1", "dms:RejectedCases"),
        Some(json!({ "cases": [{ "code": "x", "ref": "a" }], "open": 1, "reportedAt": TRIED }))
    );
    assert_eq!(
        part("c1", "dms:Channel"),
        Some(json!({ "name": "c1", "kind": "folder", "state": "active" }))
    );
    // its task stays, with the subject of its fault
    assert_eq!(
        part("c1", "tasks:Task").unwrap()["subject"],
        format!("Channel \"c1\" failing since 2026-01-01T00:00:00Z; 3 errors in a row, last imap.auth at {TRIED}; 1 item refused")
    );
    assert_eq!(
        part("c2", "dms:ChannelFault"),
        Some(json!({ "code": "scanner.offline", "since": TRIED, "lastAt": TRIED, "run": 1 }))
    );
    assert_eq!(part("c2", "tasks:Task"), None, "one error is no task");
    assert_eq!(part("c3", "dms:ChannelFault"), None);
    assert_eq!(
        part("c3", "dms:Channel"),
        Some(json!({ "name": "c3", "kind": "folder", "state": "active", "location": "/srv/in" }))
    );
    assert_eq!(part("c4", "dms:ChannelFault"), None);
    let (again, _, orders) = upgrade_all(&mut f);
    assert_eq!(orders, 0, "{again}");
    assert_eq!(again["channelFaults"]["channels"], 0);
}

/// The test host answers `upgradeChannelFaults` with the terms the catalog states.
#[test]
fn the_channel_fault_filter_agrees_with_the_catalog() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let terms: Vec<String> = super::fake::CHANNEL_FAULT_FILTER_FIELDS
        .iter()
        .map(|f| format!("{f}.exists()"))
        .collect();
    let want = format!(
        r#"upgradeChannelFaults: {{ type: "dms:Channel", where: "state = 'failing' or {}" }}"#,
        terms.join(" or ")
    );
    assert!(src.contains(&want), "{want}");
    // every field of an earlier version but the list is a term
    for f in crate::fault::LEGACY_FIELDS {
        assert_eq!(super::fake::CHANNEL_FAULT_FILTER_FIELDS.contains(&f), f != "rejectedCases", "{f}");
    }
}

/// The step `channelFaults` after a lazy migration: a channel that a report or an import brought
/// over already is not found again and gets nothing attached; a channel still to bring over is
/// written bound to the version read.
#[test]
fn the_step_after_a_lazy_migration_attaches_nothing() {
    let legacy = |id: &str, room: &str, version: i64| {
        let mut v = channel_with(id, room, &[]);
        for (k, x) in [
            ("state", json!("failing")),
            ("errorRun", json!(3)),
            ("lastError", json!("imap.auth")),
            ("lastErrorAt", json!(TRIED)),
        ] {
            v["parts"][0]["attributes"][k] = x;
        }
        v["_version"] = json!(version);
        v
    };
    let room = |id: &str| json!({ "id": id, "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } });
    let mut f = tenant(
        vec![room("r-c1"), room("r-c2"), legacy("c1", "r-c1", 4), legacy("c2", "r-c2", 5)],
        &[],
    );
    // c1 brought over by a report before the step runs
    let view = f.views["c1"].clone();
    crate::fault::migrate(&f, "c1", &view, TRIED, true).unwrap();
    apply(&mut f);
    sync(&mut f);
    let fault_of = |f: &Fake| {
        f.views["c1"]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["type"] == "dms:ChannelFault")
            .cloned()
    };
    let fault_before = fault_of(&f);
    assert!(fault_before.is_some());
    let c = clerk();
    let mut params = json!({});
    let mut written = vec![];
    loop {
        let out = upgrade_stock(&c, &f, &params).unwrap();
        written.extend(f.orders.borrow().iter().cloned());
        apply(&mut f);
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => break,
        }
    }
    let faults: Vec<&Value> = written
        .iter()
        .filter(|o| {
            o["ops"]
                .as_array()
                .or(o.as_array())
                .into_iter()
                .flatten()
                .any(|op| op["type"] == "dms:ChannelFault")
        })
        .collect();
    assert_eq!(faults.len(), 1, "{faults:?}");
    assert_eq!(faults[0]["expectVersions"], json!({ "c2": 5 }));
    assert!(faults[0]["ops"].as_array().unwrap().iter().all(|op| op["id"] == "c2"));
    assert_eq!(fault_of(&f), fault_before, "c1 left as the report left it");
}

/// A real failure that makes a mark final attaches the task in the same order as the mark; a run
/// with `retryFailed` deletes the mark, and its task part with it: detached first, in the same
/// order, so that the mark `tasks:Open` of `tasks` 0.8 goes with it (the kernel refuses the delete
/// of an object that still carries it).
#[test]
fn a_final_mark_carries_its_task_and_goes_with_it() {
    let mut f = tenant(
        vec![
            titled(doc("d1", None), "Invoice"),
            record(
                "uf1",
                "dms:UpgradeFailure",
                json!({ "objectId": "d1", "step": "channels", "tries": 2, "cause": "x" }),
            ),
        ],
        &[],
    );
    f.live = true;
    let failure = crate::upgrade::Failure {
        step: Step::Channels,
        id: "d1".into(),
        cause: "rights.denied".into(),
        tries: 3,
    };
    let mut cursor = Cursor::start(Step::Channels);
    cursor.failure = Some(failure);
    let mut run = Run::default();
    section(&f, &mut run, cursor).unwrap();
    let ops = f.ops();
    // the mark's update, then its task in an order of its own, from a fresh read
    assert_eq!(f.orders.borrow().len(), 2);
    assert_eq!(ops[0]["op"], "update");
    assert_eq!(
        ops[1..].to_vec(),
        crate::task::attach_ops(
            "uf1",
            "Stock upgrade passes over d1 in step channels after 3 failures: rights.denied",
            "dms:stockResponsible"
        )
    );
    assert_eq!(run.report.tasks_attached, 1);
    apply(&mut f);
    // `tasks` 0.8 marks the open task
    let open = json!({ "type": "tasks:Open" });
    f.views.get_mut("uf1").unwrap()["types"].as_array_mut().unwrap().push(open.clone());
    if let Some(v) = f.state.borrow_mut().get_mut("uf1") {
        v["types"].as_array_mut().unwrap().push(open);
    }
    sync(&mut f);
    let out = upgrade_stock(&clerk(), &f, &json!({ "retryFailed": true })).unwrap();
    assert_eq!(out["failures"]["cleared"], 1);
    let mut want = vec![json!({ "op": "detach", "id": "uf1", "type": "tasks:Task" })];
    want.push(json!({ "op": "delete", "id": "uf1" }));
    let order = f
        .orders
        .borrow()
        .iter()
        .find(|o| o.as_array().is_some_and(|a| a.contains(&json!({ "op": "delete", "id": "uf1" }))))
        .cloned()
        .unwrap();
    assert_eq!(order, Value::Array(want));
    // without the detach the mark stays: the fake kernel refuses its delete
    let e = crate::Host::order(
        &tenant(vec![f.views["uf1"].clone()], &[]),
        &json!([{ "op": "delete", "id": "uf1" }]),
    )
    .unwrap_err();
    assert!(e.contains("tasks:Open"), "{e}");
}

/// A final mark whose task the carrier may not write (no right, no module `tasks`) is written all
/// the same; the task is skipped and counted as `denied`.
#[test]
fn a_final_mark_is_written_when_its_task_cannot_be() {
    let mut f = tenant(
        vec![
            doc("d1", None),
            record(
                "uf1",
                "dms:UpgradeFailure",
                json!({ "objectId": "d1", "step": "channels", "tries": 2 }),
            ),
        ],
        &[],
    );
    f.live = true;
    f.tasks_denied = true;
    let mut cursor = Cursor::start(Step::Channels);
    cursor.failure = Some(crate::upgrade::Failure {
        step: Step::Channels,
        id: "d1".into(),
        cause: "rights.denied".into(),
        tries: 3,
    });
    let mut run = Run::default();
    section(&f, &mut run, cursor).unwrap();
    assert_eq!(f.ops().len(), 1, "{:?}", f.ops());
    assert_eq!(f.ops()[0]["types"]["dms:UpgradeFailure"]["tries"], 3);
    assert_eq!((run.report.failures_marked, run.report.tasks_denied), (1, 1));
}

/// Content replaced before the upgrade, while the record had no `inputSha256` yet: the step
/// `inputSha256` reads the document's deprecated `contentHash` (the content the earlier version
/// worked on), finds other bytes, does the content hook's work for new content (the document
/// marked, `md` ended) and fills the record with that earlier hash, so that it is stale; equal
/// bytes fill with the current one, bound to the record's version.
#[test]
fn the_step_input_sha256_catches_content_replaced_before_the_upgrade() {
    let mut dx = doc("dx", Some(PDF));
    dx["parts"][0]["attributes"]["contentHash"] = json!("sha256:old");
    let mut dy = doc("dy", Some(PDF));
    dy["parts"][0]["attributes"]["contentHash"] = json!("sha256:sha-dy");
    let mut ry = record(
        "rry",
        "dms:RenderRecord",
        json!({ "documentId": "dy", "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
    );
    ry["_version"] = json!(7);
    let mut f = tenant(
        vec![
            dx,
            dy,
            record(
                "rrx",
                "dms:RenderRecord",
                json!({ "documentId": "dx", "mediaType": PDF, "hasMd": true, "mdStage": "docling", "mdOutcome": "ok", "mdTries": 1 }),
            ),
            ry,
        ],
        &["dx"],
    );
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(out["inputSha256"]["replaced"], 1, "{out}");
    assert_eq!(out["inputSha256"]["filled"], 1, "{out}");
    let rx = &f.views["rrx"]["parts"][0]["attributes"];
    assert_eq!(rx["inputSha256"], "old");
    assert_eq!(f.views["dx"]["parts"][0]["attributes"]["contentPending"], PDF);
    assert!(crate::records::is_stale(&f.views["rrx"], "dms:RenderRecord", &f.views["dx"]));
    assert!(!f.views["dx"]["texts"].as_array().unwrap().contains(&json!("dms:md")));
    assert_eq!(f.views["rry"]["parts"][0]["attributes"]["inputSha256"], "sha-dy");
    // the contentHash step runs after and clears both
    assert!(f.views["dx"]["parts"][0]["attributes"]["contentHash"].is_null());
    let (again, _, _) = upgrade_all(&mut f);
    assert_eq!(
        (again["inputSha256"]["replaced"].clone(), again["inputSha256"]["filled"].clone()),
        (json!(0), json!(0))
    );
}

/// The fill of `inputSha256` is bound to the version of the record read.
#[test]
fn the_fill_of_input_sha256_is_bound_to_the_records_version() {
    let mut r = record(
        "rr1",
        "dms:RenderRecord",
        json!({ "documentId": "d1", "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
    );
    r["_version"] = json!(7);
    let f = tenant(vec![doc("d1", Some(PDF)), r], &[]);
    let mut run = Run::default();
    section(&f, &mut run, Cursor::start(Step::InputRenderRecords)).unwrap();
    let orders = f.orders.borrow();
    assert_eq!(orders[0]["expectVersions"], json!({ "rr1": 7 }), "{orders:?}");
}

/// A mail's record with a `contentHash` that differs from the content: the mail's content is the
/// mail module's, so the record is filled, not counted as replaced on every run.
#[test]
fn the_step_input_sha256_fills_a_mails_record() {
    let mut m = doc("m1", Some("message/rfc822"));
    m["parts"][0]["attributes"]["contentHash"] = json!("sha256:old");
    let mut f = tenant(
        vec![
            m,
            record(
                "rrm",
                "dms:RenderRecord",
                json!({ "documentId": "m1", "mediaType": "message/rfc822", "hasMd": false, "mdTries": 0 }),
            ),
        ],
        &[],
    );
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(
        (out["inputSha256"]["filled"].clone(), out["inputSha256"]["replaced"].clone()),
        (json!(1), json!(0)),
        "{out}"
    );
    let (again, _, _) = upgrade_all(&mut f);
    assert_eq!(
        (again["inputSha256"]["filled"].clone(), again["inputSha256"]["replaced"].clone()),
        (json!(0), json!(0))
    );
}

/// A record written meanwhile (its version changed) is no failure of the step `inputSha256`: no
/// mark is counted, the record stays open for the next pass.
#[test]
fn a_version_conflict_in_the_step_input_sha256_is_no_failure() {
    let mut r = record(
        "rr1",
        "dms:RenderRecord",
        json!({ "documentId": "d1", "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
    );
    r["_version"] = json!(7);
    let mut f = tenant(vec![doc("d1", Some(PDF)), r], &[]);
    f.fail_on = vec![(
        "rr1".into(),
        r#"{"error_id":"version.changed","description":"changed","params":{},"status":409}"#.into(),
    )];
    let mut run = Run::default();
    let e = section(&f, &mut run, Cursor::start(Step::InputRenderRecords)).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(v["params"]["step"], "inputRenderRecords", "{v}");
    assert!(v["params"]["next"].get("failure").is_none(), "{v}");
}

/// An archive with content and the unpacking record `rec` on it, with `attrs` beyond `documentId`.
fn archive_with_record(id: &str, rec: &str, attrs: Value) -> Vec<Value> {
    let mut a = attrs;
    a["documentId"] = json!(id);
    if a.get("inputSha256").is_none() {
        a["inputSha256"] = json!(format!("sha-{id}"));
    }
    vec![doc(id, Some(ZIP)), record(rec, "dms:UnpackRecord", a)]
}

/// A record closed with `skipped` becomes the log of the current content with the notes `skipped`
/// and the note's code; a record closed `ok` on content other than the current one becomes the
/// work type for the current content.
#[test]
fn skipped_comes_over_as_a_log_and_other_content_as_work() {
    let mut objects = archive_with_record(
        "z6",
        "u6",
        json!({ "unpackOutcome": "skipped", "unpackNote": "archive.limit: 3 GiB", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1,
                "unpackTool": "bsdtar", "unpackTriedAt": "2026-01-02T03:04:05Z" }),
    );
    objects.extend(archive_with_record(
        "z7",
        "u7",
        json!({ "unpackOutcome": "ok", "inputSha256": "sha-earlier", "unpackParts": 2, "unpackBytes": 20, "unpackTries": 1 }),
    ));
    let mut f = tenant(objects, &[]);
    upgrade_all(&mut f);
    let part = |id: &str, t: &str| {
        f.views[id]["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["type"] == t)
            .map(|p| p["attributes"].clone())
    };
    assert_eq!(
        part("z6", "dms:UnpackLog"),
        Some(
            json!({ "sha256": "sha-z6", "tool": "bsdtar", "at": "2026-01-02T03:04:05Z", "partCount": 0, "byteCount": 0,
                     "notes": [ { "code": "archive.limit" }, { "code": "skipped" } ] })
        )
    );
    assert_eq!(part("z6", "dms:UnpackPending"), None);
    assert_eq!(part("z7", "dms:UnpackPending"), Some(json!({ "sha256": "sha-z7" })));
    assert_eq!(part("z7", "dms:UnpackLog"), None, "no log of other content");
    assert!(!f.views.contains_key("u6") && !f.views.contains_key("u7"));
}

/// The free text of an earlier unpacking note never becomes a code: only a known earlier reason at
/// its start is kept, any other note becomes `legacy.note`, an empty one none.
#[test]
fn a_legacy_note_becomes_a_known_reason_or_legacy_note() {
    assert_eq!(legacy_note_code("archive.limit: 3 GiB"), Some("archive.limit"));
    assert_eq!(legacy_note_code("archive.encrypted"), Some("archive.encrypted"));
    assert_eq!(legacy_note_code(" archive.encrypted; entry a.txt"), Some("archive.encrypted"));
    assert_eq!(legacy_note_code("docs/report.pdf: crc mismatch"), Some(LEGACY_NOTE));
    assert_eq!(legacy_note_code("archive.damaged: x"), Some(LEGACY_NOTE), "not an earlier reason");
    assert_eq!(legacy_note_code("Archive.Limit"), Some(LEGACY_NOTE));
    assert_eq!(legacy_note_code("archive.limitless"), Some(LEGACY_NOTE));
    assert_eq!(legacy_note_code("frozen"), Some(LEGACY_NOTE));
    assert_eq!(legacy_note_code("bad.code"), Some(LEGACY_NOTE));
    assert_eq!(legacy_note_code("   "), None);
}

/// A record of a damaged archive whose note starts with an entry name of the archive comes over
/// with the code `legacy.note`; the entry name appears nowhere in the log.
#[test]
fn a_free_text_note_comes_over_as_legacy_note() {
    let objects = archive_with_record(
        "z9",
        "u9",
        json!({ "unpackOutcome": "ok", "unpackNote": "invoices/2024/march.pdf: unexpected end of data", "unpackParts": 1,
                "unpackBytes": 10, "unpackTries": 1, "unpackTool": "bsdtar", "unpackTriedAt": "2026-01-02T03:04:05Z" }),
    );
    let mut f = tenant(objects, &[]);
    upgrade_all(&mut f);
    let log = f.views["z9"]["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["type"] == "dms:UnpackLog")
        .map(|p| p["attributes"].clone())
        .expect("a log");
    assert_eq!(log["notes"], json!([{ "code": "legacy.note" }]), "{log}");
    assert!(!log.to_string().contains("march.pdf"), "{log}");
    assert!(!f.views.contains_key("u9"));
}

/// The steps bind their writes to the versions of the record and the archive as read; a version
/// changed meanwhile (`version.changed`) leaves the record for a later pass or run, unmarked, and a
/// run after it brings it over.
#[test]
fn the_steps_bind_their_writes_to_the_versions_read() {
    let mut objects = archive_with_record(
        "z8",
        "u8",
        json!({ "unpackOutcome": "ok", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1 }),
    );
    objects[0]["_version"] = json!(5);
    objects[1]["_version"] = json!(3);
    let mut f = tenant(objects, &[]);
    let c = clerk();
    let mut params = json!({});
    let mut bound = None;
    for _ in 0..50 {
        let out = upgrade_stock(&c, &f, &params).unwrap();
        bound = bound.or_else(|| {
            f.orders
                .borrow()
                .iter()
                .find(|o| {
                    o["ops"]
                        .as_array()
                        .is_some_and(|ops| ops.contains(&json!({ "op": "delete", "id": "u8" })))
                })
                .cloned()
        });
        apply(&mut f);
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => break,
        }
    }
    let bound = bound.expect("the record comes over");
    assert_eq!(bound["expectVersions"], json!({ "u8": 3, "z8": 5 }), "{bound}");

    let mut objects = archive_with_record(
        "z9",
        "u9",
        json!({ "unpackOutcome": "ok", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1 }),
    );
    objects[1]["_version"] = json!(3);
    let mut f = tenant(objects, &[]);
    f.fail_on = vec![(
        "u9".into(),
        r#"{"error_id":"version.changed","description":"changed","params":{},"status":409}"#.into(),
    )];
    let d = drive(&mut f, json!({}), |_| {});
    assert!(f.views.contains_key("u9"), "left as it was");
    assert!(marks(&f).is_empty(), "a changed version is no failure of the object");
    assert_eq!(d.last["failed"], 0);
    f.fail_on.clear();
    upgrade_all(&mut f);
    assert!(!f.views.contains_key("u9"));
    assert!(f.views["z9"]["types"].to_string().contains("dms:UnpackLog"));
}

/// A record of leftover parts (`stale`) with more than 50 parts of earlier content: the step deletes
/// them in calls of 50, then attaches the work and deletes the record; parts of the current content
/// stay.
#[test]
fn a_stale_record_with_many_parts_takes_several_calls() {
    let mut objects = archive_with_record(
        "za",
        "ua",
        json!({ "unpackState": "stale", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
    );
    let ids: Vec<String> = (0..60).map(|i| format!("zp{i:02}")).collect();
    for (i, id) in ids.iter().enumerate() {
        let mut p = doc(id, Some(PDF));
        p["parts"][0]["attributes"]["archiveId"] = json!("za");
        if i == 0 {
            // a part of the current content, confirmed already
            p["parts"][0]["attributes"]["archiveSha256"] = json!("sha-za");
        }
        p["references"]["container"] = json!(["za"]);
        objects.push(p);
    }
    objects[0]["references"]["parts"] = json!(ids);
    let mut f = tenant(objects, &[]);
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(out["unpackTypes"]["partsDeleted"], 59, "{out}");
    assert!(f.views.contains_key("zp00"), "the part of the current content stays");
    assert!((1..60).all(|i| !f.views.contains_key(&format!("zp{i:02}"))));
    assert!(f.views["za"]["types"].to_string().contains("dms:UnpackPending"));
    assert!(!f.views.contains_key("ua"));
}

/// The steps of 0.7.0 run out of the order of their numbers, after the tasks of records; since
/// 0.8.0-alpha.2 `only` takes each of them (those that delete unpacking records together with
/// `archiveHashes`, which reads them), and a run of `only: "mdplain"` leaves the unpacking records
/// as they are.
#[test]
fn only_runs_no_step_of_the_unpacking() {
    for step in ["openRuns", "unpackPending", "unpackLogs"] {
        let f = types_stock();
        upgrade_stock(&clerk(), &f, &json!({ "only": ["inputSha256", "archiveHashes", step] })).unwrap();
        let e = upgrade_stock(&clerk(), &f, &json!({ "only": step })).unwrap_err();
        assert!(e.contains("dms.bad_params") && e.contains("archiveHashes"), "{step}: {e}");
    }
    upgrade_stock(&clerk(), &types_stock(), &json!({ "only": ["inputSha256", "archiveHashes"] })).unwrap();
    let mut f = types_stock();
    drive(&mut f, json!({ "only": "mdplain" }), |_| {});
    for r in ["u1", "u2", "u3", "u4", "u5"] {
        assert!(f.views.contains_key(r), "{r}");
    }
    let steps: Vec<&str> = crate::upgrade::Step::ALL.iter().map(|s| s.name()).collect();
    let at = |n: &str| steps.iter().position(|s| *s == n).unwrap();
    assert!(
        at("taskRenderRecords") < at("archiveHashes")
            && at("unpackLogs") < at("taskUnpackRecords")
            && at("taskUnpackRecords") < at("taskMarks"),
        "{steps:?}"
    );
}

/// A note written by `dismiss` gives `dismissed` and the known reason of its earlier note, nothing
/// of its texts and no `legacy.note`.
#[test]
fn a_dismissed_note_keeps_the_known_earlier_reason() {
    assert_eq!(
        record_note_codes("dismissed: too big; earlier: archive.limit: 3 GiB"),
        vec!["archive.limit", "dismissed"]
    );
    assert_eq!(record_note_codes("dismissed; earlier: docs/a.pdf: crc error"), vec!["dismissed"]);
    assert_eq!(record_note_codes("dismissed"), vec!["dismissed"]);
    assert_eq!(
        record_note_codes("dismissed: y; earlier: dismissed: x; earlier: archive.limit"),
        vec!["archive.limit", "dismissed"]
    );
    assert_eq!(
        record_note_codes("dismissed: see; earlier: ticket; earlier: archive.encrypted"),
        vec!["archive.encrypted", "dismissed"]
    );
    assert_eq!(record_note_codes("dismissed entries: a.txt"), vec![LEGACY_NOTE]);
    assert_eq!(record_note_codes("docs/a.pdf: crc error"), vec![LEGACY_NOTE]);
    assert_eq!(record_note_codes(""), Vec::<&str>::new());
    let objects = archive_with_record(
        "z8",
        "u8",
        json!({ "unpackOutcome": "skipped", "dismissed": true,
                "unpackNote": "dismissed: secret/plan.pdf broken; earlier: archive.encrypted",
                "unpackTries": 1, "unpackTool": "bsdtar", "unpackTriedAt": "2026-01-02T03:04:05Z" }),
    );
    let mut f = tenant(objects, &[]);
    upgrade_all(&mut f);
    let log = f.views["z8"]["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["type"] == "dms:UnpackLog")
        .map(|p| p["attributes"].clone())
        .expect("a log");
    let codes: Vec<&str> = log["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["code"].as_str().unwrap())
        .collect();
    assert_eq!(codes, vec!["archive.encrypted", "skipped", "dismissed"]);
    assert!(!log.to_string().contains("secret/plan.pdf"));
}

/// An adopted channel `c1` moved from `r-old` to `r-new` before its documents were through
/// (`formerRooms`): `d1` and the frozen `d2` lie in `r-old` by a placement of their own and in
/// `r-new` by the filing rule, `d3` is a part (left), `d4` has an own placement in `r-new` too,
/// `d5` of another channel lies in `r-old` and is not touched.
fn moved_stock() -> Fake {
    let placed = |id: &str, placements: Value| {
        let mut v = of_channel(doc(id, Some(PDF)), "c1");
        v["placements"] = placements.clone();
        let mut rooms: Vec<Value> = vec![];
        for p in placements.as_array().unwrap() {
            if !rooms.contains(&p["room"]) {
                rooms.push(p["room"].clone());
            }
        }
        v["rooms"] = json!(rooms);
        v
    };
    let both = json!([{ "room": "r-old", "origin": "own" }, { "room": "r-new", "origin": "rule" }]);
    let mut c1 = with_room(channel_with("c1", "r-new", &[]), "r-new");
    c1["parts"][0]["attributes"]["kind"] = json!("mailbox");
    c1["parts"][0]["attributes"]["formerRooms"] = json!(["r-old"]);
    let mut d3 = placed("d3", both.clone());
    d3["references"]["container"] = json!(["d1"]);
    let mut d5 = doc("d5", Some(PDF));
    d5["rooms"] = json!(["r-old"]);
    d5["placements"] = json!([{ "room": "r-old", "origin": "own" }]);
    let objects = vec![
        json!({ "id": "r-dms", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-root"] } }),
        json!({ "id": "r-old", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-mail"] } }),
        json!({ "id": "r-new", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-mail"], "channel": ["c1"] } }),
        c1,
        placed("d1", both.clone()),
        frozen(placed("d2", both.clone())),
        d3,
        placed(
            "d4",
            json!([{ "room": "r-old", "origin": "own" }, { "room": "r-new", "origin": "own" }, { "room": "r-new", "origin": "rule" }]),
        ),
        d5,
    ];
    let mut f = tenant(objects, &[]);
    // a later pass in the same section reads what the earlier one ordered, as in the kernel
    f.live_placements = true;
    f
}

/// Steps 6a and 6b of one run, section by section, each order applied as the kernel would before
/// the next section: the run and every operation in order.
fn moved_run(f: &mut Fake) -> (Run, Vec<Value>) {
    let mut run = Run::default();
    let mut ops = vec![];
    let mut cursor = Some(Cursor::start(Step::MovedDocuments));
    while let Some(c) = cursor.filter(|c| !matches!(c.step, Step::InputRenderRecords | Step::Report)) {
        cursor = section(f, &mut run, c).unwrap();
        ops.extend(f.ops());
        apply(f);
    }
    (run, ops)
}

fn former_rooms_of(f: &Fake, id: &str) -> Value {
    f.views[id]["parts"][0]["attributes"]
        .get("formerRooms")
        .cloned()
        .unwrap_or(Value::Null)
}

/// Steps 6a and 6b: the own placements in the rooms of an earlier move end (placed in the channel's
/// room first where the document has no own placement there; frozen documents too), other
/// documents are not touched. A part is left (since 0.7.0-alpha.19 it stays open): the channel
/// keeps `formerRooms`, counted once over the passes. A second run writes nothing.
#[test]
fn documents_of_a_moved_channel_leave_its_old_room() {
    let mut f = moved_stock();
    let (run, ops) = moved_run(&mut f);
    for d in ["d1", "d2"] {
        let mine: Vec<&Value> = ops.iter().filter(|o| o["id"] == d).collect();
        assert_eq!(
            mine,
            vec![
                &json!({ "op": "place", "id": d, "room": "r-new" }),
                &json!({ "op": "remove", "id": d, "room": "r-old" })
            ],
            "{d}"
        );
    }
    let d4: Vec<&Value> = ops.iter().filter(|o| o["id"] == "d4").collect();
    assert_eq!(d4, vec![&json!({ "op": "remove", "id": "d4", "room": "r-old" })]);
    assert!(!ops.iter().any(|o| o["id"] == "d3" || o["id"] == "d5"), "{ops:?}");
    // the part left keeps the old room recorded
    assert!(!ops.iter().any(|o| o["id"] == "c1"), "{ops:?}");
    assert_eq!(former_rooms_of(&f, "c1"), json!(["r-old"]));
    let r = run.report.to_json();
    assert_eq!(
        r["movedChannels"],
        json!({ "documents": 3, "skipped": 1, "looseLeft": 0, "channels": 0 })
    );
    for d in ["d1", "d2", "d4"] {
        assert!(!crate::view::rooms_of(&f.views[d]).contains(&"r-old".to_string()), "{d}");
        assert!(crate::view::rooms_of(&f.views[d]).contains(&"r-new".to_string()), "{d}");
    }
    assert!(crate::view::rooms_of(&f.views["d5"]).contains(&"r-old".to_string()));
    // a second run writes nothing
    let (_, ops) = moved_run(&mut f);
    assert!(ops.is_empty(), "{ops:?}");
    // once the part is gone, a run empties `formerRooms`
    f.views.remove("d3");
    sync(&mut f);
    let (run, ops) = moved_run(&mut f);
    assert_eq!(
        ops,
        vec![json!({ "op": "update", "id": "c1", "types": { "dms:Channel": { "formerRooms": null } } })]
    );
    assert_eq!(run.report.moved_channels, 1);
    assert_eq!(former_rooms_of(&f, "c1"), Value::Null);
}

/// Step 6a takes the followers of a document along (since 0.7.0-alpha.19): a part with a placement
/// of its own in the old room loses it in the same order as the document, also at a document that
/// left the old room before (a move of an earlier version, or an earlier call); a part that lies
/// there only through its whole is not touched.
#[test]
fn documents_of_a_moved_channel_take_their_parts_along() {
    let mut f = moved_stock();
    let part = |id: &str, whole: &str, placements: Value| {
        let mut v = doc(id, Some(PDF));
        v["references"]["container"] = json!([whole]);
        v["placements"] = placements;
        v["rooms"] = json!(["r-old", "r-new"]);
        v
    };
    f.views.get_mut("d1").unwrap()["references"]["parts"] = json!(["p1", "p2"]);
    f.views.insert(
        "p1".into(),
        part(
            "p1",
            "d1",
            json!([{ "room": "r-old", "origin": "own" }, { "room": "r-old", "origin": "whole" }]),
        ),
    );
    f.views
        .insert("p2".into(), part("p2", "d1", json!([{ "room": "r-old", "origin": "whole" }])));
    let mut d6 = of_channel(doc("d6", Some(PDF)), "c1");
    d6["rooms"] = json!(["r-new"]);
    d6["placements"] = json!([{ "room": "r-new", "origin": "rule" }]);
    d6["references"]["parts"] = json!(["p6"]);
    f.views.insert("d6".into(), d6);
    f.views.insert(
        "p6".into(),
        part(
            "p6",
            "d6",
            json!([{ "room": "r-old", "origin": "own" }, { "room": "r-new", "origin": "whole" }]),
        ),
    );
    sync(&mut f);
    let (run, ops) = moved_run(&mut f);
    let d1 = ops
        .iter()
        .position(|o| *o == json!({ "op": "remove", "id": "d1", "room": "r-old" }))
        .unwrap();
    let p1 = ops
        .iter()
        .position(|o| *o == json!({ "op": "remove", "id": "p1", "room": "r-old" }))
        .unwrap();
    assert!(d1 < p1, "{ops:?}");
    assert!(ops.contains(&json!({ "op": "remove", "id": "p6", "room": "r-old" })), "{ops:?}");
    assert!(!ops.iter().any(|o| o["id"] == "p2" || o["id"] == "d6"), "{ops:?}");
    assert_eq!(
        run.report.to_json()["movedChannels"],
        json!({ "documents": 4, "skipped": 1, "looseLeft": 0, "channels": 0 })
    );
}

/// Step 6a looks at the section's time within a document's followers too: once it is up, what is
/// planned goes, and the document stays open for the next pass: the channel keeps `formerRooms`
/// in this pass, and a later pass takes the rest along and empties it.
#[test]
fn moved_documents_stop_within_the_followers_when_time_is_up() {
    let mut f = moved_stock();
    // no part left at the channel: only the followers keep the old room
    f.views.remove("d3");
    let parts: Vec<String> = (0..20).map(|i| format!("p{i:02}")).collect();
    f.views.get_mut("d1").unwrap()["references"]["parts"] = json!(parts);
    for p in &parts {
        let mut v = doc(p, Some(PDF));
        v["references"]["container"] = json!(["d1"]);
        v["placements"] = json!([{ "room": "r-old", "origin": "own" }, { "room": "r-old", "origin": "whole" }]);
        v["rooms"] = json!(["r-old"]);
        f.views.insert(p.clone(), v);
    }
    sync(&mut f);
    f.clock.set(Some(0));
    f.tick_ms = 1000;
    let mut run = Run::default();
    let next = section(&f, &mut run, Cursor::start(Step::MovedDocuments)).unwrap();
    assert!(next.is_some());
    let ops = f.ops();
    assert!(ops.contains(&json!({ "op": "remove", "id": "d1", "room": "r-old" })), "{ops:?}");
    let parts_moved = ops
        .iter()
        .filter(|o| o["op"] == "remove" && o["id"].as_str().unwrap().starts_with('p'))
        .count();
    assert!((1..20).contains(&parts_moved), "{parts_moved}: {ops:?}");
    assert!(!ops.iter().any(|o| o["id"] == "c1"), "{ops:?}");
    let first = ops;
    let next = next.unwrap();
    assert!(next.open.ids.contains(&"d1".to_string()), "{next:?}");
    assert!(next.open_steps.contains(&Step::MovedDocuments), "{next:?}");
    // the rest of the run: step 6b of this pass passes the channel over and keeps its rooms; the
    // second pass takes the rest along, and only then is `formerRooms` emptied
    apply(&mut f);
    f.clock.set(None);
    let mut cursor = Some(next);
    let mut ops = vec![];
    while let Some(c) = cursor.filter(|c| !matches!(c.step, Step::InputRenderRecords | Step::Report)) {
        cursor = section(&f, &mut run, c).unwrap();
        ops.extend(f.ops());
        apply(&mut f);
    }
    let empty = json!({ "op": "update", "id": "c1", "types": { "dms:Channel": { "formerRooms": null } } });
    assert_eq!(ops.iter().filter(|o| **o == empty).count(), 1, "{ops:?}");
    let emptied = ops.iter().position(|o| *o == empty).unwrap();
    let last_part = ops
        .iter()
        .rposition(|o| o["op"] == "remove" && o["id"].as_str().unwrap().starts_with('p'))
        .unwrap();
    assert!(last_part < emptied, "{ops:?}");
    assert_eq!(run.report.moved_channels, 1);
    // the second pass takes the parts left along, each once over the run, and empties the rooms
    for p in &parts {
        let removes = first
            .iter()
            .chain(ops.iter())
            .filter(|o| **o == json!({ "op": "remove", "id": p, "room": "r-old" }))
            .count();
        assert_eq!(removes, 1, "{p}");
        let own_old = f.views[p]["placements"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["origin"] == "own" && x["room"] == "r-old");
        assert!(!own_old, "{p}");
    }
    assert!(ops.contains(&json!({ "op": "update", "id": "c1", "types": { "dms:Channel": { "formerRooms": null } } })));
    assert_eq!(former_rooms_of(&f, "c1"), Value::Null);
    assert_eq!(run.report.moved_documents, 3);
}

/// `formerRooms` stays while documents of step 6a are open in the pass: the channel is open too.
#[test]
fn a_moved_channel_keeps_its_rooms_while_documents_are_open() {
    let f = moved_stock();
    let mut run = Run::default();
    let mut c = Cursor::start(Step::MovedChannels);
    c.open_steps = vec![Step::MovedDocuments];
    let next = section(&f, &mut run, c).unwrap().unwrap();
    assert!(f.orders.borrow().is_empty(), "{:?}", f.orders.borrow());
    // counted open (here without progress, so the run goes on to its report with it)
    assert!(next.open.ids.contains(&"c1".to_string()), "{next:?}");
}

/// The types a profile of module.ts reads (its first right).
fn profile_reads(name: &str) -> Vec<String> {
    let flat: String = include_str!("../../../../i3cm/module.ts")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let at = flat.find(&format!(r#"{{ name: "{name}""#)).unwrap();
    let rest = &flat[at..];
    let types = &rest[rest.find("types: [").unwrap() + 8..];
    types[..types.find(']').unwrap()]
        .split(", ")
        .map(|t| t.trim_matches('"').to_string())
        .collect()
}

/// A frozen document of a scan source keeps only `source`, which no step changes; it points to the
/// object that is its channel, so a reader of the channel (`dms:channelReader`, no right on the
/// deprecated `dms:ScanSource`) still follows it to the channel. A scan source frozen before 0.6.0
/// never became a channel: clerks read it through `dms:reader`, which keeps `dms:ScanSource`.
#[test]
fn frozen_documents_still_show_their_channel_through_source() {
    use crate::Host;
    let reads = profile_reads("channelReader");
    assert!(
        reads.contains(&"dms:Channel".to_string()) && !reads.contains(&"dms:ScanSource".to_string()),
        "{reads:?}"
    );
    let mut f = tenant(
        vec![
            with_room(scan_source("s1", true), "r-s1"),
            json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"], "channel": ["s1"] } }),
            frozen(sourced(doc("d1", None), "s1")),
            // frozen before 0.6.0: only the scan source
            frozen(scan_source("s0", false)),
            frozen(sourced(doc("d0", None), "s0")),
        ],
        &[],
    );
    upgrade_all(&mut f);
    assert_eq!(crate::view::listed(&f.views["d1"], "source"), vec!["s1".to_string()]);
    assert!(crate::view::listed(&f.views["d1"], "channel").is_empty());

    let mut reader = Fake {
        reads: Some(reads),
        ..Fake::default()
    };
    reader.views = f.views.clone();
    let d1 = reader.get("d1").unwrap();
    let source = crate::view::listed(&d1, "source");
    assert_eq!(source, vec!["s1".to_string()]);
    let channel = reader.get(&source[0]).unwrap();
    assert!(crate::view::has_type(&channel, crate::CHANNEL) && !crate::view::has_type(&channel, crate::SCAN_SOURCE));
    assert_eq!(crate::view::attribute(&channel, crate::CHANNEL, "name"), Some(&json!("s1")));
    assert!(reader.get("s0").is_err(), "no channel, nothing for a channel reader");

    let mut clerk = Fake {
        reads: Some(profile_reads("reader")),
        ..Fake::default()
    };
    clerk.views = f.views.clone();
    assert_eq!(crate::view::listed(&clerk.get("d0").unwrap(), "source"), vec!["s0".to_string()]);
    assert!(crate::view::has_type(&clerk.get("s0").unwrap(), crate::SCAN_SOURCE));
}

/// A log the content hook writes within `upgradeStock` bears the time of the call: a part whose
/// content was replaced before 0.6.0-alpha.3 by that of the archive above it gets, from the step
/// `inputSha256`, the log `archive.recursive` at the time passed to `upgrade_stock_at`.
#[test]
fn a_log_written_by_upgrade_stock_bears_the_time_of_the_call() {
    const AT: &str = "2026-12-25T12:00:00Z";
    let outer = doc("outer", Some(ZIP));
    let mut part = doc("zp", Some(ZIP));
    part["content"]["sha256"] = json!("sha-outer");
    part["created_at"] = json!("2026-01-01T00:00:00Z");
    part["parts"][0]["attributes"]["contentHash"] = json!("sha256:old");
    part["references"] = json!({ "container": ["outer"] });
    let mut f = tenant(
        vec![
            outer,
            part,
            record(
                "urz",
                "dms:UnpackRecord",
                json!({ "documentId": "zp", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
            ),
        ],
        &[],
    );
    let c = clerk();
    let mut params = json!({});
    let mut logs = vec![];
    for _ in 0..1000 {
        let out = upgrade_stock_at(&c, &f, &params, Some(AT)).unwrap();
        logs.extend(f.ops().into_iter().filter(|o| o["id"] == "zp" && o["type"] == crate::UNPACK_LOG));
        apply(&mut f);
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => break,
        }
    }
    assert!(!logs.is_empty(), "no log written");
    for log in &logs {
        assert_eq!(log["values"]["at"], json!(AT), "{log}");
        assert_eq!(log["values"]["notes"], json!([ { "code": "archive.recursive" } ]), "{log}");
    }
}

/// Runs `upgradeStock` to its end as [`upgrade_all`] and gives the answers that name objects left
/// in place for live references.
fn upgrade_referenced(f: &mut Fake, first: Value) -> Vec<Value> {
    let c = clerk();
    let mut params = first;
    let mut seen = vec![];
    for _ in 0..1000 {
        let out = upgrade_stock(&c, f, &params).unwrap();
        apply(f);
        if let Some(r) = out.get("referenced") {
            seen.push(r.clone());
        }
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => return seen,
        }
    }
    panic!("no end")
}

/// A leftover part of a record of leftover parts (`stale`) that a live reference points at stays
/// (named in the answer of that call); the other leftovers go and the record comes over.
#[test]
fn a_referenced_leftover_part_stays_while_the_record_comes_over() {
    let mut objects = archive_with_record(
        "za",
        "ua",
        json!({ "unpackState": "stale", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
    );
    for id in ["zp1", "zp2"] {
        let mut p = doc(id, Some(PDF));
        p["parts"][0]["attributes"]["archiveId"] = json!("za");
        p["references"]["container"] = json!(["za"]);
        objects.push(p);
    }
    objects[0]["references"]["parts"] = json!(["zp1", "zp2"]);
    let mut f = tenant(objects, &[]);
    f.referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "zp1".into()));
    let seen = upgrade_referenced(&mut f, json!({}));
    assert!(
        seen.iter().any(|r| r["count"] == 1 && r["items"] == json!([{ "id": "zp1" }])),
        "{seen:?}"
    );
    assert!(f.views.contains_key("zp1") && !f.views.contains_key("zp2"));
    assert!(!f.views.contains_key("ua"), "the record came over");
    assert!(f.views["za"]["types"].to_string().contains("dms:UnpackPending"));
}

/// A failure mark that a live reference points at stays when a run with `retryFailed` clears the
/// marks: not counted as cleared, named in the answer.
#[test]
fn a_referenced_mark_stays_when_the_marks_are_cleared() {
    let mut f = tenant(
        vec![
            doc("d1", None),
            record(
                "uf1",
                "dms:UpgradeFailure",
                json!({ "objectId": "d1", "step": "channels", "tries": 3, "cause": "x" }),
            ),
        ],
        &[],
    );
    f.referrers
        .borrow_mut()
        .push(("task-x".into(), "tasks:Task".into(), "concerns".into(), "uf1".into()));
    let seen = upgrade_referenced(&mut f, json!({ "retryFailed": true }));
    assert!(seen.iter().any(|r| r["items"] == json!([{ "id": "uf1" }])), "{seen:?}");
    assert!(f.views.contains_key("uf1"), "the mark stays");
}

/// Step 6 links `channel` from `source` only at a document that was not released from a channel
/// (it left the channel on purpose) and that lists one source; the others keep only `source`.
#[test]
fn a_released_document_and_two_sources_are_not_linked() {
    let mut released = sourced(doc("r01", None), "s1");
    released["references"]["releasedFrom"] = json!(["s1"]);
    let mut two = sourced(doc("r02", None), "s1");
    two["references"]["source"] = json!(["s1", "s2"]);
    let mut f = tenant(
        vec![
            released,
            two,
            sourced(doc("r03", None), "s1"),
            with_room(scan_source("s1", true), "r-s1"),
            with_room(scan_source("s2", true), "r-s2"),
            json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
            json!({ "id": "r-s2", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }),
        ],
        &[],
    );
    upgrade_all(&mut f);
    let channel = |id: &str| f.views[id]["references"]["channel"].clone();
    assert_eq!(channel("r03"), json!(["s1"]));
    assert!(channel("r01").as_array().is_none_or(|a| a.is_empty()), "{}", channel("r01"));
    assert!(channel("r02").as_array().is_none_or(|a| a.is_empty()), "{}", channel("r02"));
}

/// `skip` leaves the named steps out of the run, in every call; `only` runs the named steps alone.
/// Both take each step name and the groups `inputSha256`, `tasks` and `unpackRecords`.
#[test]
fn skip_and_only_take_every_step() {
    let objects = vec![
        doc("d1", Some(PDF)),
        with_room(channel_with("c1", "r-c1", &[]), "r-c1"),
        of_channel(doc("d2", None), "c1"),
    ];
    // skip missingRecords: d1 keeps no record, d2 is still placed in its channel's room
    let mut f = tenant(objects.clone(), &[]);
    let d = drive(&mut f, json!({ "skip": "missingRecords" }), |_| {});
    assert_eq!(records_of(&f, "d1"), 0);
    assert!(f.views["d2"]["rooms"].as_array().unwrap().iter().any(|r| r == "r-c1"));
    assert_eq!(d.last["open"], 0);
    // only rooms: the same placement, still no record
    let mut f = tenant(objects.clone(), &[]);
    drive(&mut f, json!({ "only": ["rooms"] }), |_| {});
    assert_eq!(records_of(&f, "d1"), 0);
    assert!(f.views["d2"]["rooms"].as_array().unwrap().iter().any(|r| r == "r-c1"));
    // only missingRecords: the record, no placement
    let mut f = tenant(objects, &[]);
    drive(&mut f, json!({ "only": "missingRecords" }), |_| {});
    assert_eq!(records_of(&f, "d1"), 1);
    assert!(!f.views["d2"]["rooms"].as_array().unwrap().iter().any(|r| r == "r-c1"));
    // the groups stand for their steps, the skip is carried in next
    assert_eq!(crate::upgrade::option_steps(&json!("tasks")).unwrap().len(), 4);
    let f = tenant((0..60).map(|i| doc(&format!("e{i:02}"), Some(PDF))).collect(), &[]);
    let out = upgrade_stock(&clerk(), &f, &json!({ "skip": ["rooms", "tasks"], "skipMdplain": true })).unwrap();
    assert_eq!(
        out["next"]["skip"],
        json!(["rooms", "taskChannels", "taskRenderRecords", "taskUnpackRecords", "taskMarks"])
    );
    assert_eq!(out["next"]["skipMdplain"], true);
}

/// The step `missingRecords` goes through every document with content and decides per document,
/// from the views its page brings (without references, no read per document): one that needs
/// nothing (a text document with `md`, an archive with its log) is in no query; the records of the
/// others are asked for by `documentId` for the whole page at once, and a document still without
/// one at its end only (a record of an earlier version may lack `documentId`).
#[test]
fn missing_records_asks_for_the_records_of_a_page_at_once() {
    let zip = attached(doc("z1", Some(ZIP)), "dms:UnpackLog", json!({ "sha256": "sha-z1", "partCount": 3 }));
    let mut linked = doc("p0", Some(PDF));
    linked["references"]["renderRecord"] = json!(["rr-p0"]);
    let with_record = record(
        "rr-p2",
        "dms:RenderRecord",
        json!({ "documentId": "p2", "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
    );
    let mut f = tenant(
        vec![
            doc("t1", Some("text/plain")),
            zip,
            linked,
            doc("p1", Some(PDF)),
            doc("p2", Some(PDF)),
            with_record,
        ],
        &["t1"],
    );
    let out = upgrade_stock(&clerk(), &f, &json!({ "only": "missingRecords" })).unwrap();
    assert_eq!(out["missingRecords"]["render"], 1, "{out}");
    let asked: Vec<String> = f
        .queries
        .borrow()
        .iter()
        .filter_map(|q| q.get("where").and_then(Value::as_str).map(String::from))
        .filter(|w| w.starts_with("documentId"))
        .collect();
    assert_eq!(asked, vec!["documentId in ('p0', 'p1', 'p2')".to_string()], "{asked:?}");
    let trace = f.trace.borrow().clone();
    // the page brings the views; the host reads only a document whose end lists a record
    let gets: Vec<&String> = trace.iter().filter(|r| r.starts_with("get ")).collect();
    assert_eq!(gets, vec!["get p0"], "{trace:?}");
    let ends: Vec<&String> = trace.iter().filter(|r| r.starts_with("ends ")).collect();
    assert_eq!(ends, vec!["ends p0 renderRecord", "ends p1 renderRecord"], "{trace:?}");
    let page = f
        .queries
        .borrow()
        .iter()
        .find(|q| q["where"] == "@dms:upgradeMissingRecord")
        .cloned()
        .unwrap();
    assert!(page.get("references").is_none(), "no references for the page: {page}");
    apply(&mut f);
    assert_eq!(records_of(&f, "p1"), 1);
}

/// A call whose page took its time still gets through the documents of the page that need
/// nothing (a stock of mails): it does not end after the first one.
#[test]
fn missing_records_gets_through_a_slow_page() {
    let mut objects: Vec<Value> = (0..300).map(|i| doc(&format!("m{i:03}"), Some(MAIL))).collect();
    objects.push(doc("p1", Some(PDF)));
    let mut f = tenant(objects, &[]);
    f.clock.set(Some(0));
    // every reading of the clock is past the call's time
    f.tick_ms = 5000;
    let next = json!({ "step": "missingRecords", "after": null, "pass": 1, "only": "missingRecords" });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap();
    // the mails of the page are through; the PDF, which writes, waits for the next call
    assert_eq!(out["next"]["after"], "m299", "{out}");
    assert_eq!(out["missingRecords"]["render"], 0, "{out}");
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": out["next"] })).unwrap();
    assert_eq!(out["missingRecords"]["render"], 1, "{out}");
}

/// The unpacking records that `openRuns`, `unpackPending` and `unpackLogs` delete get no task
/// first: the step `taskUnpackRecords` runs after them.
#[test]
fn records_the_run_deletes_get_no_task_first() {
    let mut f = types_stock();
    f.views.get_mut("u3").unwrap()["parts"][0]["attributes"]["unpackTries"] = json!(3);
    sync(&mut f);
    let (out, _, _) = upgrade_all(&mut f);
    assert_eq!(out["tasks"]["unpackRecords"], 0, "{out}");
    assert_eq!(out["tasks"]["attached"], 0, "{out}");
    assert!(!f.views.contains_key("u3"));
}

/// A call that has read a page ends once its time is up, also when the pages found nothing to
/// do; the run still ends with the report.
#[test]
fn a_call_ends_with_its_time_also_between_empty_pages() {
    let mut f = tenant(vec![doc("d1", None)], &[]);
    f.clock.set(Some(0));
    f.tick_ms = 5000;
    let out = upgrade_stock(&clerk(), &f, &json!({ "skipMdplain": true })).unwrap();
    assert_eq!(out["more"], true, "{out}");
    let d = drive(&mut f, json!({ "skipMdplain": true }), |_| {});
    assert_eq!(d.last["open"], 0);
}

/// `stepOver` with `next`: the first object of the step after the position is passed over (for a
/// call that the kernel ended with `module.timeout` on it), named in `steppedOver` and reported as
/// unmigratable at the end. The call does nothing else, so a call that steps over cannot end on
/// the next object in turn and step over the same one again.
#[test]
fn step_over_passes_one_object_over() {
    let mut f = tenant(vec![doc("d1", Some(PDF)), doc("d2", Some(PDF))], &[]);
    let next = json!({ "step": "missingRecords", "after": null, "pass": 1, "skipMdplain": true });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next, "stepOver": true })).unwrap();
    assert_eq!(out["steppedOver"], "d1", "{out}");
    assert_eq!(out["next"]["after"], "d1", "{out}");
    assert_eq!(out["more"], true, "{out}");
    assert!(f.orders.borrow().is_empty(), "the call steps over and writes nothing");
    apply(&mut f);
    let d = drive(&mut f, json!({ "next": out["next"] }), |_| {});
    assert_eq!(records_of(&f, "d1"), 0);
    assert_eq!(records_of(&f, "d2"), 1);
    assert_eq!(d.last["unmigratableIds"], json!(["d1"]), "{}", d.last);
}

/// `stepOver` is refused where it cannot pass an object over: at a step without a search, with a
/// mark still to write, before the object a failed call stops at, and after the last object of
/// the step (the step that timed out is then skipped). In the step `movedDocuments` the object
/// passed over counts as open, so that `movedChannels` keeps the old rooms of its channel.
#[test]
fn step_over_is_refused_where_it_passes_nothing_over() {
    let f = tenant(vec![doc("d1", Some(PDF)), doc("d2", Some(PDF))], &[]);
    for (next, why) in [
        (
            json!({ "step": "clearFailures", "after": null, "pass": 1 }),
            "no object to pass over",
        ),
        (json!({ "step": "report", "after": null, "pass": 1 }), "no object to pass over"),
        (
            json!({ "step": "missingRecords", "after": null, "pass": 1,
                    "until": { "pass": 1, "step": "missingRecords", "id": "d1" },
                    "failure": { "step": "missingRecords", "id": "d1", "tries": 1 } }),
            "failure mark",
        ),
        (
            json!({ "step": "missingRecords", "after": null, "pass": 1, "until": { "pass": 1, "step": "missingRecords", "id": "d1" } }),
            "failed call",
        ),
        (
            json!({ "step": "missingRecords", "after": "d2", "pass": 1, "skipMdplain": true }),
            "no object after",
        ),
    ] {
        let e = upgrade_stock(&clerk(), &f, &json!({ "next": next, "stepOver": true })).unwrap_err();
        assert!(e.contains("dms.bad_params") && e.contains(why), "{next}: {e}");
    }
    // movedDocuments: open, not unmigratable
    let mut moved = with_room(channel_with("c1", "r-c1", &[]), "r-c1");
    moved["parts"][0]["attributes"]["formerRooms"] = json!(["r-old"]);
    let f = tenant(vec![moved, of_channel(doc("m1", None), "c1")], &[]);
    let next = json!({ "step": "movedDocuments", "after": null, "pass": 1 });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next, "stepOver": true })).unwrap();
    assert_eq!(out["steppedOver"], "m1", "{out}");
    assert_eq!(out["next"]["open"]["ids"], json!(["m1"]), "{out}");
    assert_eq!(out["next"]["openSteps"], json!(["movedDocuments"]), "{out}");
    assert!(out["next"].get("unmigratable").is_none(), "{out}");
}

/// A run takes a step only with the steps it needs (`skip` and `only`, given or carried in
/// `next`): `movedChannels` with `movedDocuments`, `contentHash` with `inputSha256` and
/// `archiveHashes`, the steps that turn unpacking records into types with `archiveHashes`.
#[test]
fn a_run_takes_a_step_only_with_the_steps_it_needs() {
    let f = tenant(vec![doc("d1", Some(PDF))], &[]);
    for (bad, step, needs) in [
        (json!({ "skip": "movedDocuments" }), "movedChannels", "movedDocuments"),
        (json!({ "only": "movedChannels" }), "movedChannels", "movedDocuments"),
        (json!({ "skip": "inputSha256" }), "contentHash", "inputRenderRecords"),
        (json!({ "only": "contentHash" }), "contentHash", "inputRenderRecords"),
        (json!({ "skip": "archiveHashes" }), "openRuns", "archiveHashes"),
        (json!({ "only": "unpackLogs" }), "unpackLogs", "archiveHashes"),
        (json!({ "only": "archiveHashes" }), "archiveHashes", "inputRenderRecords"),
        (
            json!({ "skip": ["contentHash", "inputSha256"] }),
            "archiveHashes",
            "inputRenderRecords",
        ),
        (
            json!({ "next": { "step": "renderRecords", "after": null, "pass": 1, "skip": ["movedDocuments"] } }),
            "movedChannels",
            "movedDocuments",
        ),
    ] {
        let e = upgrade_stock(&clerk(), &f, &bad).unwrap_err();
        let err: Value = serde_json::from_str(&e).unwrap();
        assert_eq!(err["error_id"], "dms.bad_params", "{bad}: {e}");
        assert_eq!(
            (err["params"]["step"].as_str(), err["params"]["needs"].as_str()),
            (Some(step), Some(needs)),
            "{bad}: {e}"
        );
    }
    for good in [
        json!({ "only": ["movedDocuments", "movedChannels"] }),
        json!({ "only": ["contentHash", "inputSha256"] }),
        json!({ "only": ["inputSha256", "archiveHashes", "openRuns", "unpackPending", "unpackLogs"] }),
        json!({ "skip": ["movedDocuments", "movedChannels"] }),
        json!({ "skip": ["contentHash", "archiveHashes", "openRuns", "unpackPending", "unpackLogs"] }),
        json!({ "only": "movedDocuments" }),
    ] {
        assert!(upgrade_stock(&clerk(), &f, &good).is_ok(), "{good}");
    }
    // `only` that names steps before the position of next: refused, naming them
    let next = json!({ "step": "channels", "after": null, "pass": 1 });
    for only in [json!("mdplain"), json!(["mdplain", "channels"])] {
        let e = upgrade_stock(&clerk(), &f, &json!({ "next": next, "only": only })).unwrap_err();
        let err: Value = serde_json::from_str(&e).unwrap();
        assert_eq!(err["error_id"], "dms.bad_params", "{e}");
        assert_eq!(err["params"]["behind"], json!(["mdplain"]), "{e}");
    }
    assert!(upgrade_stock(&clerk(), &f, &json!({ "next": next, "only": ["channels", "rooms"] })).is_ok());
}

/// `limit` caps the objects of one call (1 to 50), in every step; it is not carried in `next`.
#[test]
fn limit_caps_the_objects_of_a_call() {
    let f = tenant((0..5).map(|i| doc(&format!("d{i}"), Some(PDF))).collect(), &[]);
    for bad in [json!(0), json!(51), json!("1"), json!(1.5), json!(-1)] {
        let e = upgrade_stock(&clerk(), &f, &json!({ "limit": bad })).unwrap_err();
        assert!(e.contains("dms.bad_params") && e.contains("limit"), "{bad}: {e}");
    }
    let next = json!({ "step": "missingRecords", "after": null, "pass": 1, "skipMdplain": true });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next, "limit": 1 })).unwrap();
    assert_eq!(out["missingRecords"]["render"], 1, "{out}");
    assert_eq!(out["next"]["after"], "d0", "{out}");
    assert!(out["next"].get("limit").is_none(), "{out}");
    let mut objects: Vec<Value> = (0..5).map(|i| sourced(doc(&format!("d{i}"), None), "s1")).collect();
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let f = tenant(objects, &[]);
    let next = json!({ "step": "channels", "after": null, "pass": 1 });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next, "limit": 2 })).unwrap();
    assert_eq!(out["channels"]["linked"], 2, "{out}");
}

/// A document with many parts and images: the kernel moves them along when the step `rooms`
/// places it, or when the step `channels` links it (the filing rule places it). Its view lists
/// at most 100 per end and names a cut end in `referencesTruncated`; the archive's
/// `dms:UnpackLog` (or the unpacking record of an earlier version) counts them. One with more
/// than 100 goes in a call of its own, one with more than 2,000 is left
/// (`tooManyParts`, unmigratable).
fn many_parts(mut v: Value, n: usize, log: Option<u64>) -> Value {
    let id = v["id"].as_str().unwrap().to_string();
    v["references"]["parts"] = json!((0..n).map(|i| format!("{id}-p{i:04}")).collect::<Vec<_>>());
    match log {
        Some(c) => attached(v, "dms:UnpackLog", json!({ "sha256": format!("sha-{id}"), "partCount": c })),
        None => v,
    }
}

#[test]
fn rooms_takes_documents_with_many_parts_alone() {
    let objects = vec![
        with_room(channel_with("c1", "r-c1", &[]), "r-c1"),
        of_channel(doc("d1", None), "c1"),
        many_parts(of_channel(doc("d2", None), "c1"), 150, None),
        many_parts(of_channel(doc("d3", None), "c1"), 150, Some(crate::upgrade::MAX_PARTS_PLACED + 1)),
        many_parts(of_channel(doc("d4", None), "c1"), 30, None),
    ];
    let mut f = tenant(objects, &[]);
    let next = json!({ "step": "rooms", "after": null, "pass": 1, "only": "rooms" });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap();
    assert_eq!(out["rooms"]["placed"], 1, "{out}");
    assert_eq!(out["next"]["after"], "d1", "{out}");
    apply(&mut f);
    // d2 in a call of its own
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": out["next"] })).unwrap();
    assert_eq!(out["rooms"]["placed"], 1, "{out}");
    assert_eq!(out["next"]["after"], "d2", "{out}");
    assert_eq!(f.orders.borrow().len(), 1);
    apply(&mut f);
    let d = drive(&mut f, json!({ "next": out["next"] }), |_| {});
    let placed = |id: &str| f.views[id]["rooms"].as_array().unwrap().iter().any(|r| r == "r-c1");
    assert!(placed("d1") && placed("d2") && placed("d4"));
    assert!(!placed("d3"));
    assert_eq!(d.total["rooms"]["tooManyParts"], 1, "{}", d.total);
    assert_eq!(d.last["unmigratableIds"], json!(["d3"]), "{}", d.last);
}

/// The step `channels` keeps to the same bounds: the link makes the filing rule move the document
/// with its parts. A stock of an earlier version counts them at the unpacking record.
#[test]
fn channels_takes_documents_with_many_parts_alone() {
    let mut objects = vec![
        sourced(doc("d1", None), "s1"),
        many_parts(sourced(doc("d2", None), "s1"), 120, None),
        many_parts(sourced(doc("d3", None), "s1"), 120, None),
        record(
            "rec-d3",
            "dms:UnpackRecord",
            json!({ "documentId": "d3", "unpackParts": 5000, "unpackTries": 1 }),
        ),
        sourced(doc("d4", None), "s1"),
    ];
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    let next = json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" });
    let d = drive(&mut f, json!({ "next": next }), |_| {});
    let channel = |id: &str| f.views[id]["references"]["channel"].clone();
    assert_eq!(channel("d1"), json!(["s1"]));
    assert_eq!(channel("d2"), json!(["s1"]));
    assert_eq!(channel("d4"), json!(["s1"]));
    assert!(channel("d3").as_array().is_none_or(|a| a.is_empty()));
    assert_eq!(d.total["channels"]["tooManyParts"], 1, "{}", d.total);
    assert_eq!(d.last["unmigratableIds"], json!(["d3"]), "{}", d.last);
}

/// The steps `channels` and `rooms` write a page in orders of 25 documents each (fewer once
/// their parts reach 100), and read the channel once per call.
#[test]
fn channels_and_rooms_write_in_orders_of_25() {
    let mut objects: Vec<Value> = (0..30).map(|i| sourced(doc(&format!("d{i:02}"), None), "s1")).collect();
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let f = tenant(objects.clone(), &[]);
    let next = json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next.clone() })).unwrap();
    assert_eq!(out["channels"]["linked"], 30, "{out}");
    let orders = f.orders.borrow().clone();
    assert_eq!(
        orders.iter().map(|o| o.as_array().unwrap().len()).collect::<Vec<_>>(),
        vec![25, 5],
        "{orders:?}"
    );
    let reads = f.trace.borrow().iter().filter(|r| r.as_str() == "get s1").count();
    assert_eq!(reads, 1, "the channel is read once");
    // documents with parts: an order ends once they reach 100
    for v in objects.iter_mut().take(30) {
        *v = many_parts(v.clone(), 40, None);
    }
    let f = tenant(objects, &[]);
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap();
    let sizes: Vec<usize> = f.orders.borrow().iter().map(|o| o.as_array().unwrap().len()).collect();
    // and a call starts at most 500 movements: 12 documents of 41 (the 13th would pass it)
    assert_eq!(sizes, vec![3; 4], "{sizes:?}");
    assert_eq!(out["channels"]["linked"], 12, "{out}");
    assert_eq!(out["next"]["after"], "d11", "{out}");
}

/// The calls of the steps `channels` and `rooms` end with their time between their orders, and
/// the step `channels` reads its search in one page of 500 (since 0.8.0-alpha.3; pages of 50
/// before) and goes on while its time allows.
#[test]
fn channels_pages_on_while_the_time_allows() {
    let mut objects: Vec<Value> = (0..120).map(|i| sourced(doc(&format!("d{i:03}"), None), "s1")).collect();
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    f.clock.set(Some(0));
    f.tick_ms = 1;
    let next = json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap();
    assert_eq!(out["channels"]["linked"], 120, "{out}");
    let pages: Vec<Value> = f
        .queries
        .borrow()
        .iter()
        .filter(|q| q["where"] == "@dms:upgradeChannel")
        .cloned()
        .collect();
    assert_eq!(pages.len(), 1, "{pages:?}");
    assert_eq!(pages[0]["limit"], 500, "{pages:?}");
}

/// The calls of the steps `channels` and `rooms` end with their time between their orders.
#[test]
fn channels_end_with_the_time_between_orders() {
    let mut objects: Vec<Value> = (0..30).map(|i| sourced(doc(&format!("d{i:02}"), None), "s1")).collect();
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    f.clock.set(Some(0));
    // each reading of the clock advances it by 300 ms: past 4 s after about a dozen objects
    f.tick_ms = 300;
    let next = json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" });
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap();
    let linked = out["channels"]["linked"].as_u64().unwrap();
    assert!((1..30).contains(&linked), "{out}");
    assert_eq!(out["more"], true);
    let written: usize = f.orders.borrow().iter().map(|o| o.as_array().unwrap().len()).sum();
    assert_eq!(written as u64, linked, "what the call counted it wrote");
}

/// `stepOver` at the end of a step walks on to the first object of the steps the pass runs after
/// it (the call that timed out was at a step's boundary).
#[test]
fn step_over_at_a_steps_end_walks_on_to_the_next_object() {
    let mut objects = vec![doc("d1", Some(PDF)), sourced(doc("d2", None), "s1")];
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    let next = json!({ "step": "missingRecords", "after": "d2", "pass": 1, "skipMdplain": true });
    // the walk over the steps uses the call's time: the position reached, nothing stepped over
    f.clock.set(Some(0));
    f.tick_ms = 5000;
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next, "stepOver": true })).unwrap();
    assert!(out.get("steppedOver").is_none(), "{out}");
    assert_eq!(out["more"], true, "{out}");
    assert_eq!(out["next"]["step"], "channels", "{out}");
    f.clock.set(None);
    let out = upgrade_stock(&clerk(), &f, &json!({ "next": next, "stepOver": true })).unwrap();
    assert_eq!(out["steppedOver"], "d2", "{out}");
    assert_eq!(out["next"]["step"], "channels", "{out}");
    assert_eq!(out["next"]["after"], "d2", "{out}");
}

/// A part in the kernel's shape: in the room of its whole through it, and with the placement of
/// its own it was created with in the module room.
fn part_of(id: &str, whole: &str) -> Value {
    let mut v = doc(id, Some(PDF));
    v["references"]["container"] = json!([whole]);
    v["placements"] = json!([{ "room": "r-dms", "origin": "own" }]);
    v
}

/// When `channels` links an archive (the filing rule moves it into the channel's room) or `rooms`
/// places it, its parts leave the module room in the same order: each gets a placement of its own
/// in the channel's room, and its own one in the module room ends.
#[test]
fn channels_and_rooms_take_the_parts_own_placements_out_of_the_module_room() {
    let archive = |id: &str| {
        let mut v = doc(id, Some(ZIP));
        v["references"]["parts"] = json!([format!("{id}-p1"), format!("{id}-p2"), format!("{id}-p3")]);
        v["placements"] = json!([{ "room": "r-dms", "origin": "own" }]);
        v
    };
    let mut objects = vec![
        sourced(archive("za"), "s1"),
        part_of("za-p1", "za"),
        part_of("za-p2", "za"),
        attached(part_of("za-p3", "za"), "acme:Scan", json!({})),
        of_channel(archive("zb"), "c1"),
        part_of("zb-p1", "zb"),
        part_of("zb-p2", "zb"),
        part_of("zb-p3", "zb"),
        with_room(channel_with("c1", "r-c1", &[]), "r-c1"),
    ];
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    let d = drive(&mut f, json!({ "only": ["channels", "rooms"] }), |_| {});
    // a part with a type of another module stays, counted and named
    assert_eq!(d.total["channels"]["followersLeft"], 1, "{}", d.total);
    assert_eq!(d.total["followersLeftIds"], json!(["za-p3"]), "{}", d.total);
    assert_eq!(f.views["za-p3"]["placements"], json!([{ "room": "r-dms", "origin": "own" }]));
    for (p, room) in [
        ("za-p1", "r-s1"),
        ("za-p2", "r-s1"),
        ("zb-p1", "r-c1"),
        ("zb-p2", "r-c1"),
        ("zb-p3", "r-c1"),
    ] {
        let placements = f.views[p]["placements"].clone();
        assert_eq!(placements, json!([{ "room": room, "origin": "own" }]), "{p}: {placements}");
    }
}

/// A stock of mails with attachments: `channels` reads each document with the ends it looks at
/// only (not the many other references of a mail) and each part with the ends of the walk only;
/// one read per document and per part, and the parts' own placements leave the module room.
#[test]
fn channels_reads_mails_and_their_parts_with_the_ends_needed_only() {
    let mut objects = vec![with_room(channel_with("c1", "r-c1", &[]), "r-c1")];
    for i in 0..20 {
        let id = format!("m{i:02}");
        let mut v = sourced(doc(&id, Some(MAIL)), "c1");
        v["references"]["parts"] = json!([format!("{id}-a1"), format!("{id}-a2"), format!("{id}-a3")]);
        v["references"]["recipients"] = json!((0..80).map(|r| format!("x{r}")).collect::<Vec<_>>());
        v["placements"] = json!([{ "room": "r-dms", "origin": "own" }]);
        objects.push(v);
        for a in 1..=3 {
            let mut p = part_of(&format!("{id}-a{a}"), &id);
            p["references"]["mentions"] = json!(["x1", "x2"]);
            objects.push(p);
        }
    }
    let mut f = tenant(objects, &[]);
    f.trace.borrow_mut().clear();
    let d = drive(&mut f, json!({ "only": ["channels"] }), |_| {});
    assert_eq!(d.total["channels"]["linked"], 20, "{}", d.total);
    for i in 0..20 {
        for a in 1..=3 {
            let p = format!("m{i:02}-a{a}");
            assert_eq!(f.views[&p]["placements"], json!([{ "room": "r-c1", "origin": "own" }]), "{p}");
        }
    }
    let withs = f.withs.borrow().clone();
    let read = |id: &str| withs.iter().filter(|(o, _)| o == id).map(|(_, e)| e.clone()).collect::<Vec<_>>();
    let docs = read("m03");
    assert_eq!(docs.len(), 1, "{docs:?}");
    assert!(
        !docs[0].contains(&"recipients".to_string()) && docs[0].contains(&"parts".to_string()),
        "{docs:?}"
    );
    let parts = read("m03-a2");
    assert_eq!(parts.len(), 1, "{parts:?}");
    assert!(
        !parts[0].contains(&"mentions".to_string()) && parts[0].contains(&"container".to_string()),
        "{parts:?}"
    );
    // no plain read of a mail or a part: each is read once, with get-with
    let gets = f.trace.borrow().iter().filter(|t| t.starts_with("get m")).count();
    assert_eq!(gets, 20 * 4, "{gets}");
}

/// The questions about references are budgeted per call: an unpacking record the budget does not
/// reach waits for the next call, and is not counted as referenced or unmigratable.
#[test]
fn unpacking_records_wait_for_the_next_call_when_the_questions_are_spent() {
    let mut objects = vec![];
    for i in 0..20 {
        objects.push(doc(&format!("z{i:02}"), Some(ZIP)));
        objects.push(record(
            &format!("u{i:02}"),
            "dms:UnpackRecord",
            json!({ "documentId": format!("z{i:02}"), "inputSha256": format!("sha-z{i:02}"), "unpackOutcome": "ok",
                    "unpackParts": 0, "unpackBytes": 0, "unpackTries": 1, "unpackTool": "unzip" }),
        ));
    }
    let mut f = tenant(objects, &[]);
    let mut params = json!({ "only": ["inputSha256", "archiveHashes", "unpackLogs"] });
    let mut calls = 0;
    let mut logs = 0;
    let last = loop {
        let out = crate::blocked::per_call(|| upgrade_stock(&clerk(), &f, &params)).unwrap();
        calls += 1;
        logs += out["unpackTypes"]["logs"].as_u64().unwrap();
        if calls == 1 {
            assert!(out.get("referenced").is_none(), "{out}");
            assert_eq!(out["unpackTypes"]["records"], out["unpackTypes"]["logs"], "{out}");
        }
        apply(&mut f);
        match out.get("next") {
            Some(n) => params = json!({ "next": n }),
            None => break out,
        }
        assert!(calls < 20, "no end");
    };
    assert_eq!(last["unmigratable"], 0, "{last}");
    assert_eq!(logs, 20);
    assert!(calls >= 3, "the budget of questions ended a call: {calls}");
    assert!((0..20).all(|i| !f.views.contains_key(&format!("u{i:02}"))));
}

/// A channel read that fails is no answer: the call fails on the document in hand (the channel
/// is not taken as no channel).
#[test]
fn a_failed_channel_read_fails_the_document_and_is_not_kept() {
    let mut objects: Vec<Value> = (0..3).map(|i| sourced(doc(&format!("d{i}"), None), "s1")).collect();
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    f.fail_get = vec!["s1".into()];
    let next = json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" });
    let e = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap_err();
    let err: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(err["error_id"], "dms.upgrade_object_failed", "{e}");
    assert_eq!(err["params"]["id"], "d0", "{e}");
}
/// A refused write in a page's order is the failure of the object whose operation the kernel
/// names: the redo stops before it, and the others come over.
#[test]
fn a_refusal_in_a_pages_order_names_its_object() {
    let mut objects: Vec<Value> = (0..5).map(|i| sourced(doc(&format!("d{i}"), None), "s1")).collect();
    objects.push(with_room(scan_source("s1", true), "r-s1"));
    objects.push(json!({ "id": "r-s1", "types": [{ "type": "base:Room" }], "references": { "parent": ["r-dms"] } }));
    let mut f = tenant(objects, &[]);
    f.fail_at = Some(("d3".into(), r#"{"error_id":"type.invalid","status":409,"params":{}}"#.into()));
    let next = json!({ "step": "channels", "after": null, "pass": 1, "only": "channels" });
    let e = upgrade_stock(&clerk(), &f, &json!({ "next": next })).unwrap_err();
    let err: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(err["params"]["id"], "d3", "{err}");
    assert_eq!(err["params"]["step"], "channels", "{err}");
}

/// A position of 0.8.0-alpha.2 or earlier at `taskUnpackRecords` lay before `archiveHashes`,
/// `openRuns`, `unpackPending` and `unpackLogs`, which follow it since 0.8.0-alpha.3: it goes on
/// at the start of `archiveHashes` (or the next step the pass runs). A position of this version
/// there says so and stays where it is.
#[test]
fn a_position_of_alpha_2_at_task_unpack_records_goes_on_at_archive_hashes() {
    let c = Cursor::from_state(&json!({ "step": "taskUnpackRecords", "after": "u1", "pass": 1 })).unwrap();
    let s = c.to_state();
    assert_eq!((&s["step"], &s["after"]), (&json!("archiveHashes"), &Value::Null), "{s}");
    let now = json!({ "step": "taskUnpackRecords", "after": "u1", "pass": 1, "unpackTasksLast": true });
    assert_eq!(Cursor::from_state(&now).unwrap().to_state(), now);
    // a later pass that runs none of the four steps goes on at the next one it runs
    let c = Cursor::from_state(&json!({ "step": "taskUnpackRecords", "after": "u1", "pass": 2,
                                        "steps": ["taskUnpackRecords", "taskMarks"] }))
    .unwrap();
    let s = c.to_state();
    assert_eq!((&s["step"], &s["after"]), (&json!("taskUnpackRecords"), &Value::Null), "{s}");
    // the mark belongs to taskUnpackRecords alone
    for bad in [
        json!({ "step": "mdplain", "after": null, "pass": 1, "unpackTasksLast": true }),
        json!({ "step": "taskUnpackRecords", "after": null, "pass": 1, "unpackTasksLast": false }),
    ] {
        assert_eq!(Cursor::from_state(&bad), None, "{bad}");
    }
}

/// The records of more than 200 documents of a page are asked for in queries of 200 documents.
#[test]
fn missing_records_asks_for_200_documents_per_query() {
    let objects: Vec<Value> = (0..250).map(|i| doc(&format!("p{i:03}"), Some(PDF))).collect();
    let f = tenant(objects, &[]);
    upgrade_stock(&clerk(), &f, &json!({ "only": "missingRecords" })).unwrap();
    let sizes: Vec<usize> = f
        .queries
        .borrow()
        .iter()
        .filter_map(|q| q.get("where").and_then(Value::as_str).map(String::from))
        .filter(|w| w.starts_with("documentId in ("))
        .map(|w| w.matches(", ").count() + 1)
        .collect();
    assert_eq!(sizes, vec![200, 50]);
}

/// A search that takes 3 s (a large stock) does not use up a call of `channels`: the write time
/// counts from when the page arrived, so the call links many documents of its page of 500, stops
/// within its total time, and the next call goes on right after the last document it handled.
#[test]
fn a_slow_search_still_leaves_a_call_its_writes() {
    let mut objects = vec![with_room(channel_with("c1", "r-c1", &[]), "r-c1")];
    for i in 0..400 {
        objects.push(sourced(doc(&format!("d{i:03}"), Some(PDF)), "c1"));
    }
    let mut f = tenant(objects, &[]);
    f.clock.set(Some(0));
    f.tick_ms = 20;
    f.query_ms = 3000;
    let out = upgrade_stock(&clerk(), &f, &json!({ "only": "channels" })).unwrap();
    let linked = out["channels"]["linked"].as_u64().unwrap();
    // a slow search: at most 75 links, for the filing rule after the module returns
    assert_eq!(linked, 75, "{out}");
    assert_eq!(out["next"]["after"], format!("d{:03}", linked - 1), "{out}");
    // one page of the search, of 500
    let pages: Vec<Value> = f
        .queries
        .borrow()
        .iter()
        .filter(|q| q["where"] == "@dms:upgradeChannel")
        .cloned()
        .collect();
    assert_eq!(pages.len(), 1, "{pages:?}");
    assert_eq!(pages[0]["limit"], 500);
    // the call stays within its total time
    assert!(f.clock.get().unwrap() < 9000, "{:?}", f.clock.get());
    apply(&mut f);
    let again = upgrade_stock(&clerk(), &f, &json!({ "next": out["next"] })).unwrap();
    assert_eq!(again["channels"]["linked"], 75, "{again}");
}

/// A call that is past 3 s when a step ends does not start the search of the next paging step:
/// that search may take seconds whatever the last step's pages took.
#[test]
fn a_call_past_its_time_starts_no_search_of_another_step() {
    let mut objects = vec![];
    for i in 0..10 {
        objects.push(doc(&format!("d{i}"), Some(PDF)));
        objects.push(record(
            &format!("rr{i}"),
            "dms:RenderRecord",
            json!({ "documentId": format!("d{i}"), "mediaType": PDF, "hasMd": false, "mdTries": 0 }),
        ));
    }
    objects.push(doc("z1", Some(ZIP)));
    objects.push(record(
        "ur1",
        "dms:UnpackRecord",
        json!({ "documentId": "z1", "unpackParts": 0, "unpackBytes": 0, "unpackTries": 0 }),
    ));
    let mut f = tenant(objects, &[]);
    f.clock.set(Some(0));
    f.tick_ms = 150;
    f.query_ms_for = vec![("@dms:upgradeInputRender".into(), 2000), ("@dms:upgradeInputUnpack".into(), 3000)];
    let out = upgrade_stock(&clerk(), &f, &json!({ "only": "inputSha256" })).unwrap();
    assert_eq!(out["inputSha256"]["renderRecords"], 10, "{out}");
    assert_eq!(out["next"]["step"], "inputUnpackRecords", "{out}");
    let unpack = f
        .queries
        .borrow()
        .iter()
        .filter(|q| q["where"] == "@dms:upgradeInputUnpack")
        .count();
    assert_eq!(unpack, 0, "no search of the next step past 3 s");
    assert!(f.clock.get().unwrap() < 6500, "{:?}", f.clock.get());
}

/// `retryFailed` with more marks on a page than questions about references per call
/// ([`crate::blocked::QUESTIONS`]): a call ends before the first mark it cannot ask about, with the
/// position in front of it, and the same run clears every mark over several calls. Up to
/// 0.8.0-alpha.3 the position moved past the whole page and the rest stayed until a new run.
#[test]
fn retry_failed_clears_every_mark_of_a_page_over_several_calls() {
    let n = 40;
    let mut objects = vec![];
    for i in 0..n {
        objects.push(record(
            &format!("uf{i:02}"),
            "dms:UpgradeFailure",
            json!({ "objectId": format!("x{i:02}"), "step": "channels", "tries": 3, "cause": "room.protected" }),
        ));
    }
    let mut f = tenant(objects, &[]);
    // the reads of a call see what it deleted, as the kernel's do
    f.live = true;
    let mut params = json!({ "retryFailed": true });
    let mut calls = 0;
    let mut cleared = 0;
    loop {
        let out = crate::blocked::per_call(|| upgrade_stock(&clerk(), &f, &params)).unwrap();
        calls += 1;
        let now = out["failures"]["cleared"].as_u64().unwrap_or(0);
        assert!(now <= crate::blocked::QUESTIONS as u64, "{out}");
        assert!(out.get("referenced").is_none(), "nothing is referenced: {out}");
        cleared += now;
        apply(&mut f);
        sync(&mut f);
        match out.get("next") {
            Some(next) => params = json!({ "next": next }),
            None => break,
        }
        assert!(calls < 40, "no end");
    }
    assert_eq!(cleared, n as u64);
    assert!(calls >= 3, "the budget of questions ended a call: {calls}");
    assert!((0..n).all(|i| !f.views.contains_key(&format!("uf{i:02}"))), "every mark is gone");
}

/// The mark of a reader assignment the update passed over in a protected room is no failure:
/// `retryFailed` leaves it (the catch-up at the start of a run deletes it once the assignment is
/// converted), and clears the other marks.
#[test]
fn retry_failed_leaves_the_marks_of_the_update() {
    let mut f = tenant(
        vec![
            record(
                "uf1",
                "dms:UpgradeFailure",
                json!({ "objectId": "x1", "step": "channels", "tries": 3 }),
            ),
            {
                let mut m = record(
                    "uf2",
                    "dms:UpgradeFailure",
                    json!({ "objectId": "asg-1", "step": "upgradeChannels", "cause": "room.protected" }),
                );
                // only a mark the carrier made is one of the update
                m["created_by"] = json!(super::fake::CARRIER_ACCOUNT);
                m
            },
        ],
        &[],
    );
    f.live = true;
    let mut params = json!({ "retryFailed": true });
    loop {
        let out = crate::blocked::per_call(|| upgrade_stock(&clerk(), &f, &params)).unwrap();
        apply(&mut f);
        sync(&mut f);
        match out.get("next") {
            Some(next) => params = json!({ "next": next }),
            None => break,
        }
    }
    assert!(!f.views.contains_key("uf1"), "the failure is cleared");
    assert!(f.views.contains_key("uf2"), "the mark of the update stays");
}
