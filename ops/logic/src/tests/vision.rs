use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::{fail_vision, status_of, store_vision, vision_job};

const NOW: &str = "2026-11-29T22:00:00Z";

/// A document as the carrier reads it; `record` is the vision record `(outcome, tries)`.
fn doc(media: &str, texts: &[&str], record: Option<(&str, i64)>) -> Value {
    let mut types = vec![json!({ "type": "dms:Document", "implied": false })];
    let mut parts = vec![json!({ "type": "dms:Document", "attributes": { "title": "Scan" } })];
    if let Some((outcome, tries)) = record {
        types.push(json!({ "type": "dms:VisionAttempt", "implied": false }));
        parts.push(json!({ "type": "dms:VisionAttempt", "attributes": { "visionOutcome": outcome, "visionTries": tries } }));
    }
    json!({
        "id": ID, "_version": 7, "room": "r1", "types": types, "parts": parts, "texts": texts,
        "content": { "sha256": "abcd", "mediaType": media, "size": 10, "filename": "a.pdf" },
    })
}

fn caller() -> Fake {
    Fake::new(json!({ "id": ID }))
}

fn done(vision: &str) -> Value {
    json!({ "id": ID, "status": "done", "texts": { "vision": vision }, "metrics": { "pages": 2, "tokens": 900 }, "toolVersion": "vision@0.1.0" })
}

fn fault(status: &str) -> Value {
    json!({ "id": ID, "status": status, "errorId": "worker.budget", "description": "too slow", "hint": "smaller pages" })
}

#[test]
fn the_job_names_the_worker_and_the_content() {
    let system = Fake::new(doc("application/pdf; version=1.7", &["dms:md", "dms:mdplain"], None));
    let job = vision_job(&caller(), &system, &json!({ "id": ID })).unwrap();
    assert_eq!(
        job,
        json!({
            "worker": "vision",
            "task": { "mediaType": "application/pdf" },
            "inputs": [ { "name": "content", "object": ID, "sha256": "abcd" } ],
        })
    );
    assert_eq!(vision_job(&caller(), &system, &json!({ "id": ID })).unwrap(), job, "stable");
    assert!(system.ops().is_empty());
}

#[test]
fn a_result_records_the_job_as_the_caller_and_stores_the_text_as_the_carrier() {
    let c = caller();
    let system = Fake::new(doc("image/png", &["dms:md"], None));
    assert_eq!(
        store_vision(&c, &system, &done("A form."), NOW).unwrap(),
        json!({ "id": ID, "tries": 1 })
    );
    assert_eq!(
        *c.orders.borrow(),
        vec![json!({
            "ops": [ { "op": "attach", "id": ID, "type": "dms:VisionAttempt", "values": {
                "visionOutcome": "done", "visionTries": 1, "visionTriedAt": NOW,
                "visionToolVersion": "vision@0.1.0", "visionPages": 2 } } ],
            "expectVersions": { ID: 7 },
        })]
    );
    assert_eq!(
        system.ops(),
        vec![json!({ "op": "text", "id": ID, "textType": "dms:vision", "content": "A form." })]
    );
}

#[test]
fn a_result_after_a_retry_updates_the_record_and_clears_the_fault() {
    let c = caller();
    let system = Fake::new(doc("image/jpeg", &["dms:md"], Some(("retry", 1))));
    assert_eq!(store_vision(&c, &system, &done("x"), NOW).unwrap()["tries"], 2);
    let op = &c.ops()[0];
    assert_eq!(op["op"], "update");
    let values = &op["types"]["dms:VisionAttempt"];
    assert_eq!(values["visionOutcome"], "done");
    assert_eq!(values["visionTries"], 2);
    assert!(values["visionErrorId"].is_null() && values.get("visionErrorId").is_some());
    assert!(values["visionChars"].is_null() && values.get("visionChars").is_some());
}

#[test]
fn faults_count_up_to_the_third_job() {
    for (record, status, tries, outcome) in [
        (None, "retry", 1, "retry"),
        (Some(("retry", 1)), "retry", 2, "retry"),
        (Some(("retry", 2)), "retry", 3, "failed"),
        (None, "failed", 1, "failed"),
        // a record of a vision ended by a clerk: counted on
        (Some(("done", 1)), "retry", 2, "retry"),
    ] {
        let c = caller();
        let system = Fake::new(doc("application/pdf", &["dms:md"], record));
        let out = fail_vision(&c, &system, &fault(status), NOW).unwrap();
        assert_eq!(out, json!({ "id": ID, "tries": tries, "outcome": outcome }), "{record:?} {status}");
        let op = &c.ops()[0];
        let values = if record.is_some() {
            &op["types"]["dms:VisionAttempt"]
        } else {
            &op["values"]
        };
        assert_eq!(values["visionOutcome"], outcome);
        assert_eq!(values["visionErrorId"], "worker.budget");
        assert_eq!(values["visionNote"], "too slow (hint: smaller pages)");
        assert!(system.ops().is_empty(), "a fault writes no text");
    }
}

#[test]
fn closed_jobs_are_conflicts_and_write_nothing() {
    for (view, expected) in [
        (
            doc("application/pdf", &["dms:md", "dms:vision"], Some(("done", 1))),
            "dms.vision_present",
        ),
        (doc("application/pdf", &["dms:md"], Some(("failed", 3))), "dms.vision_failed"),
    ] {
        assert_eq!(status_of(expected), 409);
        let c = caller();
        let system = Fake::new(view);
        for e in [
            vision_job(&c, &system, &json!({ "id": ID })).unwrap_err(),
            store_vision(&c, &system, &done("x"), NOW).unwrap_err(),
            fail_vision(&c, &system, &fault("retry"), NOW).unwrap_err(),
        ] {
            assert!(e.contains(expected) && e.contains("\"status\":409"), "{expected}: {e}");
        }
        assert!(c.ops().is_empty() && system.ops().is_empty());
    }
}

#[test]
fn documents_outside_the_work_list_are_refused() {
    let mut no_content = doc("application/pdf", &["dms:md"], None);
    no_content["content"] = Value::Null;
    for view in [
        doc("application/pdf", &[], None),
        doc("message/rfc822", &["dms:md"], None),
        doc("text/plain", &["dms:md"], None),
        doc("image/gif", &["dms:md"], None),
        no_content,
    ] {
        let c = caller();
        let system = Fake::new(view);
        let e = fail_vision(&c, &system, &fault("retry"), NOW).unwrap_err();
        assert!(e.contains("dms.not_for_vision") && e.contains("\"status\":422"), "{e}");
        assert!(c.ops().is_empty());
    }
    // a caller that cannot read the document learns nothing
    let system = Fake::new(doc("application/pdf", &["dms:md"], None));
    let e = vision_job(&Fake::default(), &system, &json!({ "id": ID })).unwrap_err();
    assert!(e.contains("object.not_found"), "{e}");
}

#[test]
fn bad_reports_are_refused_before_reading() {
    for (p, expected) in [
        (
            json!({ "id": ID, "status": "failed", "texts": { "vision": "x" } }),
            "\"param\":\"status\"",
        ),
        (json!({ "id": ID, "status": "done" }), "\"param\":\"texts\""),
        (json!({ "id": ID, "status": "done", "texts": { "vision": " " } }), "texts.vision"),
        (
            json!({ "id": ID, "status": "done", "texts": { "vision": 3 } }),
            "\"param\":\"vision\"",
        ),
        (
            json!({ "id": ID, "status": "done", "texts": { "vision": "x", "md": "y" } }),
            "\"text\":\"md\"",
        ),
        (
            json!({ "id": ID, "status": "done", "texts": { "vision": "![](data:image/png;base64,AA)" } }),
            "dms.md_inline_image",
        ),
        (
            json!({ "id": ID, "status": "done", "texts": { "vision": "x" }, "metrics": { "pages": -1 } }),
            "metrics.pages",
        ),
        (
            json!({ "id": ID, "status": "done", "texts": { "vision": "x" }, "metrics": 2 }),
            "\"param\":\"metrics\"",
        ),
    ] {
        let e = store_vision(&Fake::default(), &Fake::default(), &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
    }
    for (p, expected) in [
        (
            json!({ "id": ID, "status": "done", "errorId": "a", "description": "b" }),
            "\"param\":\"status\"",
        ),
        (json!({ "id": ID, "status": "retry", "description": "b" }), "\"param\":\"errorId\""),
        (json!({ "id": ID, "status": "retry", "errorId": "a" }), "\"param\":\"description\""),
    ] {
        let e = fail_vision(&Fake::default(), &Fake::default(), &p, NOW).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
    }
}

#[test]
fn a_failing_record_stores_no_text() {
    let mut c = caller();
    c.fail_orders = Some("version.changed".into());
    let system = Fake::new(doc("application/pdf", &["dms:md"], None));
    assert!(store_vision(&c, &system, &done("x"), NOW).unwrap_err().contains("version.changed"));
    assert!(system.ops().is_empty());
}
