//! The tasks the module attaches (`tasks:Task`): what it writes passes the rules of the module
//! `tasks` (its commit hook `checkRule`), and the rights and named filters of `module.ts` fit.

use serde_json::{Map, Value, json};

use super::fake::{Fake, ID};
use crate::Host;
use crate::task::{
    Failing, Held, Kind, MAX_SUBJECT, Outcome, ROLE_INTAKE, ROLE_PREPARATION, ROLE_STOCK, TASK, channel_subject, held, mark_subject,
    one_line, plan, record_subject, sync,
};

/// A profile name as `tasks` takes it as a role: `<ns>:<name>`, the namespace in lower case letters,
/// digits and `-`, the name in letters, digits, `_` and `-`.
fn valid_role(role: &str) -> bool {
    let Some((ns, name)) = role.split_once(':') else { return false };
    !ns.is_empty()
        && ns.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// What `checkRule` of `tasks` asks of an attach by a module: a role (`tasks.no_responsible`
/// otherwise; the module names no assignee), a profile name whose namespace is one of the object's
/// types (`tasks.role_invalid`), no recurrence, parent or subtasks (`tasks.role_not_allowed`); and
/// what the module promises: one line, at most [`MAX_SUBJECT`] characters, status `open`, no
/// assignees and no due date.
fn passes_check_rule(op: &Value, object_types: &[&str]) {
    assert_eq!(op["op"], "attach", "{op}");
    assert_eq!(op["type"], TASK);
    let v = op["values"].as_object().unwrap();
    let keys: Vec<&str> = v.keys().map(String::as_str).collect();
    // subject, status and role; every other attribute named empty (a part attached again brings
    // back the values of the earlier one up to kernel 0.12.8); never both dates set
    for k in &keys {
        if !["subject", "status", "role"].contains(k) {
            assert!(v[*k].is_null(), "the module writes {k}");
        }
    }
    assert!(!(v.get("due").is_some_and(|d| !d.is_null()) && v.get("dueDate").is_some_and(|d| !d.is_null())));
    let role = v["role"].as_str().unwrap();
    assert!(valid_role(role) && !role.trim().is_empty(), "{role}");
    let ns = role.split_once(':').unwrap().0;
    assert!(
        object_types.iter().any(|t| t.split_once(':').unwrap().0 == ns),
        "{role} at {object_types:?}"
    );
    assert_eq!(v["status"], "open");
    let subject = v["subject"].as_str().unwrap();
    assert!(
        !subject.trim().is_empty() && !subject.contains('\n') && subject.chars().count() <= MAX_SUBJECT,
        "{subject:?}"
    );
}

/// A mark of an object, final (three failures), with a task part `task` if given.
fn mark(task: Option<Value>) -> Value {
    let mut types = vec![json!({ "type": crate::UPGRADE_FAILURE })];
    let mut parts = vec![json!({ "type": crate::UPGRADE_FAILURE,
        "attributes": { "objectId": "d1", "step": "binders", "tries": 3, "cause": "rights.denied" } })];
    if let Some(t) = task {
        types.push(json!({ "type": TASK }));
        parts.push(json!({ "type": TASK, "attributes": t }));
    }
    json!({ "id": "m1", "types": types, "parts": parts })
}

#[test]
fn what_the_module_attaches_passes_check_rule() {
    let long = "n".repeat(500);
    let rec: Map<String, Value> = [
        ("mdStage".to_string(), json!("docling")),
        ("mdTries".to_string(), json!(3)),
        ("documentId".to_string(), json!("d1")),
    ]
    .into_iter()
    .collect();
    let subjects = [
        channel_subject(&Failing {
            name: &format!("Scanner\n2 {long}"),
            since: Some("2026-12-18T10:00:00Z"),
            error_run: 3,
            last_error: Some("imap.auth"),
            last_error_at: Some("2026-12-19T08:00:00Z"),
            rejected_open: 2,
        }),
        channel_subject(&Failing::default()),
        record_subject(crate::RENDER_RECORD, |n| rec.get(n)),
        record_subject(crate::UNPACK_RECORD, |_| None),
        mark_subject("d1", "binders", 3, Some("rights.denied")),
        mark_subject("d1", "binders", 3, None),
    ];
    for (types, subject) in [
        (vec!["dms:Channel"], &subjects[0]),
        (vec!["dms:Channel", "dms:ScanSource"], &subjects[1]),
        (vec!["dms:RenderRecord"], &subjects[2]),
        (vec!["dms:UnpackRecord"], &subjects[3]),
        (vec!["dms:UpgradeFailure"], &subjects[4]),
        (vec!["dms:UpgradeFailure"], &subjects[5]),
    ] {
        let role = if types[0] == "dms:Channel" {
            ROLE_INTAKE
        } else if types[0] == "dms:UpgradeFailure" {
            ROLE_STOCK
        } else {
            ROLE_PREPARATION
        };
        let op = crate::task::attach_ops("x", subject, role)[0].clone();
        passes_check_rule(&op, &types);
    }
    // subjects name ids, never titles or file names
    assert_eq!(subjects[2], "Rendering of document d1 given up: stage docling failed 3 times");
    assert_eq!(
        subjects[4],
        "Stock upgrade passes over d1 in step binders after 3 failures: rights.denied"
    );
    // what `plan` attaches at a final mark passes too
    let host = Fake::default();
    let (ops, outcome) = plan(&host, Kind::Mark, "m1", &mark(None));
    assert_eq!(outcome, Outcome::Attached);
    passes_check_rule(&ops[0], &["dms:UpgradeFailure"]);
    // the roles are profiles of the module
    let src = super::module_src();
    for role in [ROLE_INTAKE, ROLE_PREPARATION, ROLE_STOCK] {
        let name = role.strip_prefix("dms:").unwrap();
        assert!(src.contains(&format!("{{ name: \"{name}\"")), "{role}");
    }
    assert_eq!(one_line("a\n\tb  c"), "a b c");
    assert_eq!(one_line(&long).chars().count(), MAX_SUBJECT);
    assert!(one_line(&long).ends_with('…'));
}

/// Only a part with the role of the object's kind is the module's. A part without a role, with
/// another module's role, or with another role of `dms` (also one rewritten by someone, which the
/// kernel's commit hooks do not stop yet) is someone else's: never changed or detached, none is
/// attached beside it, counted as `foreign` while the object is open.
#[test]
fn task_parts_of_others_are_never_touched() {
    let host = Fake::default();
    for attrs in [
        json!({ "subject": "s", "status": "open" }),
        json!({ "subject": "s", "status": "open", "role": " " }),
        json!({ "subject": "s", "status": "open", "role": "mail:owner" }),
        json!({ "subject": "s", "status": "done", "role": "dmsx:owner" }),
        json!({ "subject": "s", "status": "open", "role": ROLE_INTAKE }),
        json!({ "subject": "s", "status": "open", "role": ROLE_PREPARATION }),
    ] {
        let v = mark(Some(attrs.clone()));
        assert_eq!(held(&v, ROLE_STOCK), Held::Foreign, "{attrs}");
        assert_eq!(plan(&host, Kind::Mark, "m1", &v), (vec![], Outcome::Foreign), "{attrs}");
        // the mark no longer final: still left
        let mut settled = v.clone();
        settled["parts"][0]["attributes"]["tries"] = json!(1);
        assert_eq!(plan(&host, Kind::Mark, "m1", &settled), (vec![], Outcome::None), "{attrs}");
    }
}

/// The module's own task: subject kept current, detached when the object is settled; closed under
/// an earlier version of `tasks` while the object is still open: opened again (a task with a role
/// ends only by its detach), and detached once the object is settled; a part with a parent,
/// subtasks or a recurrence: left (`blocked`).
#[test]
fn the_modules_task_follows_the_object() {
    let host = Fake::default();
    let want = "Stock upgrade passes over d1 in step binders after 3 failures: rights.denied";
    let ours = |status: &str, subject: &str| json!({ "subject": subject, "status": status, "role": ROLE_STOCK });
    let settle = |mut v: Value| {
        v["parts"][0]["attributes"]["tries"] = json!(1);
        v
    };
    for working in ["open", "in_progress", "waiting"] {
        let v = mark(Some(ours(working, "old")));
        assert_eq!(
            plan(&host, Kind::Mark, "m1", &v),
            (
                vec![json!({ "op": "update", "id": "m1", "types": { TASK: { "subject": want } } })],
                Outcome::Updated
            ),
            "{working}"
        );
        assert_eq!(
            plan(&host, Kind::Mark, "m1", &mark(Some(ours(working, want)))),
            (vec![], Outcome::None)
        );
        assert_eq!(
            plan(&host, Kind::Mark, "m1", &settle(v)),
            (crate::task::detach_ops("m1"), Outcome::Detached)
        );
    }
    for closed in ["done", "cancelled"] {
        let v = mark(Some(ours(closed, "old")));
        let reopen = (
            vec![json!({ "op": "update", "id": "m1", "types": { TASK: { "subject": want, "status": "open" } } })],
            Outcome::Updated,
        );
        assert_eq!(plan(&host, Kind::Mark, "m1", &v), reopen, "{closed}");
        // its subject already current: opened again all the same
        assert_eq!(plan(&host, Kind::Mark, "m1", &mark(Some(ours(closed, want)))), reopen, "{closed}");
        assert_eq!(
            plan(&host, Kind::Mark, "m1", &settle(v)),
            (crate::task::detach_ops("m1"), Outcome::Detached)
        );
    }
    // a parent, subtasks or a recurrence: `tasks` refuses a role there; left as it is
    for (key, val) in [
        ("recurrence", json!("FREQ=DAILY")),
        ("parent", json!(null)),
        ("subtasks", json!(null)),
    ] {
        let mut v = mark(Some(ours("open", "old")));
        if key == "recurrence" {
            v["parts"][1]["attributes"][key] = val;
        } else {
            v["references"] = json!({ key: ["t9"] });
        }
        assert_eq!(held(&v, ROLE_STOCK), Held::Blocked, "{key}");
        assert_eq!(plan(&host, Kind::Mark, "m1", &v), (vec![], Outcome::Blocked));
        assert_eq!(plan(&host, Kind::Mark, "m1", &settle(v)), (vec![], Outcome::Blocked));
    }
}

/// A task write the carrier may not make (no right, no module `tasks`) is skipped and counted: the
/// state of the object is written all the same.
#[test]
fn a_task_write_the_carrier_may_not_make_is_skipped() {
    let host = Fake {
        tasks_denied: true,
        ..Fake::default()
    };
    assert_eq!(plan(&host, Kind::Mark, "m1", &mark(None)), (vec![], Outcome::Denied));
    let v = mark(Some(json!({ "subject": "old", "status": "open", "role": ROLE_STOCK })));
    assert_eq!(plan(&host, Kind::Mark, "m1", &v), (vec![], Outcome::Denied));
}

/// `module.ts`: `tasks` is required; the carrier `system` (profile `keeper`) reads, creates, writes
/// and deletes `tasks:Task` in the module room (the rooms of the channels it made lie below it) and
/// in the work room, and nowhere else; each role profile reads and writes it where its objects lie;
/// no other profile names `tasks:Task`; the named filters list the open tasks per role.
#[test]
fn module_declares_the_tasks_rights_and_filters() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"requires: ["base", "tasks"]"#));
    let profile = |name: &str| -> String {
        let from = flat.find(&format!("{{ name: \"{name}\"")).unwrap_or_else(|| panic!("{name}"));
        let rest = &flat[from + 1..];
        let end = rest.find("{ name: \"").unwrap_or(rest.len());
        rest[..end].to_string()
    };
    let right = |art: &str, room: &str| format!(r#"{{ sign: "+", art: [{art}], types: ["tasks:Task"], room: "{room}" }}"#);
    let all = r#""read", "create", "write", "delete""#;
    let rw = r#""read", "write""#;
    let keeper = profile("keeper");
    assert!(keeper.contains(&right(all, "dms")) && keeper.contains(&right(all, "dms-work")));
    assert_eq!(keeper.matches("tasks:Task").count(), 2);
    for (name, room) in [
        ("intakeResponsible", "dms"),
        ("preparationResponsible", "dms-work"),
        ("stockResponsible", "dms-work"),
    ] {
        let p = profile(name);
        assert!(p.contains(&right(rw, room)), "{name}");
        assert_eq!(p.matches("tasks:Task").count(), 1, "{name}");
    }
    let rights: String = flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()].to_string();
    assert_eq!(
        rights.matches(r#"types: ["tasks:Task"]"#).count(),
        5,
        "no other profile names tasks:Task"
    );
    for (filter, role) in [
        ("intakeTasks", ROLE_INTAKE),
        ("preparationTasks", ROLE_PREPARATION),
        ("stockTasks", ROLE_STOCK),
    ] {
        assert!(
            flat.contains(&format!(
                r#"{filter}: {{ type: "tasks:Task", where: "role = '{role}' and @tasks:open" }}"#
            )),
            "{filter}"
        );
    }
}

/// A task detached and attached again: the attach names every other attribute of `tasks:Task`
/// empty and ends the links of assignees and escalation in the same order, so that nothing of the
/// earlier part comes back (kernels up to 0.12.8 bring it back).
#[test]
fn a_task_attached_again_carries_nothing_of_the_earlier_one() {
    let closed = json!({ "subject": "s", "status": "done", "role": ROLE_STOCK, "doneAt": "2026-12-01T00:00:00Z" });
    let f = Fake {
        live: true,
        ..Fake::new(mark(Some(closed)))
    };
    // the mark is settled: the closed task goes
    let mut settled = f.views[ID].clone();
    settled["parts"][0]["attributes"]["tries"] = json!(1);
    f.state.borrow_mut().insert(ID.into(), settled);
    assert_eq!(sync(&f, Kind::Mark, ID).unwrap(), Outcome::Detached);
    // final again: a fresh task
    let mut again = f.state.borrow()[ID].clone();
    again["parts"][0]["attributes"]["tries"] = json!(3);
    f.state.borrow_mut().insert(ID.into(), again);
    assert_eq!(sync(&f, Kind::Mark, ID).unwrap(), Outcome::Attached);
    let order = f.orders.borrow().last().unwrap().clone();
    let ops = order.as_array().unwrap();
    let values = ops[0]["values"].as_object().unwrap();
    for a in crate::task::TASK_ATTRIBUTES_EMPTIED {
        assert!(values.get(a).is_some_and(Value::is_null), "{a} named empty");
    }
    assert_eq!(values["status"], "open");
    assert_eq!(ops.len(), 1, "the attach alone: a detached type has no links left");
}

/// People link assignees and escalation on the module's task: the detach of the sync ends every
/// link of the task part first, and a bare detach (before a delete) passes as well, as the kernel
/// since 0.12.9 ends the links of a type it detaches (which the fake models); an end of another
/// type of the object with the same name stays.
#[test]
fn a_task_with_links_is_detached_without_error() {
    let mut v = mark(Some(json!({ "subject": "s", "status": "open", "role": ROLE_STOCK })));
    v["parts"][0]["attributes"]["tries"] = json!(1);
    v["references"] = json!({ "assignees": ["acc-1"], "escalateTo": ["grp-1"], "concerns": ["d1"] });
    let f = Fake {
        live: true,
        ..Fake::new(v.clone())
    };
    assert_eq!(sync(&f, Kind::Mark, ID).unwrap(), Outcome::Detached);
    let after = f.state.borrow()[ID].clone();
    assert!(!crate::view::has_type(&after, TASK), "{after}");
    // a bare detach ends the task's links itself
    let f = Fake {
        live: true,
        ..Fake::new(v)
    };
    f.order(&json!([{ "op": "detach", "id": ID, "type": TASK }])).unwrap();
    let after = f.state.borrow()[ID].clone();
    assert!(!crate::view::has_type(&after, TASK), "{after}");
    assert!(after["references"].as_object().is_none_or(|r| r.is_empty()), "{after}");
    // a document's own `concerns` stays; an unlink by that name is ambiguous there
    let mut d = json!({ "id": "d1", "types": [{ "type": crate::DOCUMENT }, { "type": TASK }],
        "parts": [{ "type": TASK, "attributes": { "subject": "s", "status": "open" } }],
        "references": { "concerns": ["b1"], "assignees": ["acc-1"] } });
    let f = Fake {
        live: true,
        ..Fake::default().with("d1", d.clone())
    };
    f.order(&json!([{ "op": "detach", "id": "d1", "type": TASK }])).unwrap();
    assert_eq!(f.state.borrow()["d1"]["references"], json!({ "concerns": ["b1"] }));
    d["id"] = json!("d2");
    let f = Fake::default().with("d2", d);
    let e = f.order(&json!([{ "op": "unlink", "id": "d2", "end": "concerns" }])).unwrap_err();
    assert!(e.contains("\"path.ambiguous\""), "{e}");
}

/// A caller with the role responsible for the stock: `create` on the marks in the work room.
/// The stock responsible, who reads the mark `ID`.
fn stock_responsible() -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.me = "acc-stock".into();
    f.rooms = json!({ "dms": "r-dms", "dms-work": "r-work" });
    f.room_ids = vec!["r-dms".into(), "r-work".into()];
    f.may_on = vec![("r-work".into(), "create@dms:UpgradeFailure".into())];
    f
}

/// `acceptFailure` accepts a final mark without trying again: `acceptedAt` is written once, the
/// mark's task comes off in an order of its own, and the mark stays. Accepting again writes
/// nothing. Another module's task part stays where it is.
#[test]
fn accepting_a_final_mark_takes_its_task_off() {
    let task = json!({ "subject": "s", "status": "open", "role": ROLE_STOCK });
    let f = Fake {
        live: true,
        ..Fake::new(mark(Some(task)))
    };
    let out = crate::accept_failure(&stock_responsible(), &f, &json!({ "id": ID }), "2026-12-20T10:00:00Z").unwrap();
    assert_eq!(out, json!({ "id": ID, "accepted": true, "task": "detached" }));
    let orders = f.orders.borrow().clone();
    assert_eq!(
        orders[0],
        json!([{ "op": "update", "id": ID, "types": { crate::UPGRADE_FAILURE: { "acceptedAt": "2026-12-20T10:00:00Z" } } }])
    );
    assert_eq!(orders[1], Value::Array(crate::task::detach_ops(ID)));
    assert!(
        !orders
            .iter()
            .flat_map(|o| o.as_array().unwrap().clone())
            .any(|o| o["op"] == "delete")
    );
    // the mark is no longer in the step `tasks`, and a final mark accepted wants no task
    let v = f.state.borrow()[ID].clone();
    assert!(crate::task::wanted(&f, Kind::Mark, &v).is_none());
    // again: nothing to write
    let n = f.orders.borrow().len();
    let out = crate::accept_failure(&stock_responsible(), &f, &json!({ "id": ID }), "2026-12-21T10:00:00Z").unwrap();
    assert_eq!(out, json!({ "id": ID, "accepted": true }));
    assert_eq!(f.orders.borrow().len(), n);

    // another module's part: the mark is accepted, the part stays
    let f = Fake {
        live: true,
        ..Fake::new(mark(Some(json!({ "subject": "s", "status": "open", "role": "audit:reviewer" }))))
    };
    crate::accept_failure(&stock_responsible(), &f, &json!({ "id": ID }), "2026-12-20T10:00:00Z").unwrap();
    assert_eq!(f.orders.borrow().len(), 1);
}

/// `acceptFailure` refuses a mark that is not final, an object that is no mark, and a caller who
/// is neither a clerk in the module room nor responsible for the stock.
#[test]
fn accept_failure_refusals() {
    let mut early = mark(None);
    early["parts"][0]["attributes"]["tries"] = json!(2);
    let f = Fake::new(early);
    let e = crate::accept_failure(&stock_responsible(), &f, &json!({ "id": ID }), "t").unwrap_err();
    assert!(e.contains("\"dms.not_final\""), "{e}");
    assert_eq!(crate::status_of("dms.not_final"), 409);
    assert!(f.orders.borrow().is_empty());

    let f = Fake::new(json!({ "id": ID, "types": [{ "type": "dms:Document" }], "parts": [] }));
    let e = crate::accept_failure(&stock_responsible(), &f, &json!({ "id": ID }), "t").unwrap_err();
    assert!(e.contains("\"dms.bad_params\""), "{e}");
    // a mark the caller cannot read: the same answer as an id that is no mark
    let f = Fake::new(mark(None));
    let mut blind = stock_responsible();
    blind.views.clear();
    assert_eq!(crate::accept_failure(&blind, &f, &json!({ "id": ID }), "t").unwrap_err(), e);
    assert!(f.orders.borrow().is_empty());

    let f = Fake::new(mark(None));
    let nobody = Fake {
        rooms: json!({ "dms": "r-dms", "dms-work": "r-work" }),
        room_ids: vec!["r-dms".into(), "r-work".into()],
        ..Fake::default()
    };
    let e = crate::accept_failure(&nobody, &f, &json!({ "id": ID }), "t").unwrap_err();
    assert!(e.contains("\"rights.denied\""), "{e}");
    assert!(f.orders.borrow().is_empty());
}

/// Accepted marks are listed for the role responsible for the stock (named filter `acceptedFailures`).
#[test]
fn accepted_marks_have_a_named_filter() {
    let flat = super::module_flat();
    assert!(flat.contains(r#"acceptedFailures: { type: "dms:UpgradeFailure", where: "acceptedAt.exists()" }"#));
    let types = include_str!("../../../../i3cm/types/documents.ts");
    assert!(!types.contains("acceptedBy") && !types.contains("dismissedBy") && !types.contains("dismissedAt"));
    assert_eq!(types.matches("dismissed?: boolean;").count(), 2);
    // who accepted or dismissed is read from the version list: `history` where the roles read them
    for (profile, right) in [
        ("clerk", r#"art: ["read", "history"], types: ["dms:UpgradeFailure"]"#),
        (
            "stockResponsible",
            r#"art: ["read", "create", "history"], types: ["dms:UpgradeFailure"]"#,
        ),
        (
            "preparationResponsible",
            r#"art: ["read", "history"], types: ["dms:RenderRecord", "dms:UnpackRecord"]"#,
        ),
    ] {
        let at = flat.find(&format!(r#"{{ name: "{profile}""#)).unwrap();
        let rest = &flat[at..];
        let end = rest[1..].find("{ name: ").map_or(rest.len(), |e| e + 1);
        assert!(rest[..end].contains(right), "{profile}");
    }
}

/// A record given up whose document's new content is of a media type without its kind (a PDF's
/// rendering record, and the document is a ZIP now) waits for no one: its task comes off, also
/// before the sweep removes the record. The same record of a PDF keeps it.
#[test]
fn a_given_up_record_of_a_kind_the_new_content_has_not_loses_its_task() {
    const RR: &str = "dms:RenderRecord";
    let rec = json!({ "id": "rr1", "types": [{ "type": RR }, { "type": TASK }], "parts": [
        { "type": RR, "attributes": { "documentId": "d9", "mediaType": "application/pdf", "hasMd": false, "mdStage": "docling", "mdOutcome": "failed", "mdTries": 3, "inputSha256": "old" } },
        { "type": TASK, "attributes": { "subject": "s", "status": "open", "role": ROLE_PREPARATION } } ], "references": {} });
    let document = |media: &str| {
        json!({ "id": "d9", "types": [{ "type": "dms:Document" }],
        "parts": [{ "type": "dms:Document", "attributes": { "contentPending": media } }],
        "content": { "sha256": "new", "mediaType": media }, "references": {} })
    };
    let mut host = Fake::default();
    host.views.insert("d9".into(), document("application/zip"));
    assert_eq!(
        plan(&host, Kind::Render, "rr1", &rec),
        (crate::task::detach_ops("rr1"), Outcome::Detached)
    );
    host.views.insert("d9".into(), document("application/pdf"));
    assert_eq!(plan(&host, Kind::Render, "rr1", &rec).1, Outcome::Updated);
}

/// What goes in front of a delete: the detach of a task part (its links first) when the carrier
/// can take it off; nothing without a part, for the role of another module, or for a part with a
/// parent, subtasks or a recurrence. The delete itself follows.
#[test]
fn a_task_part_is_detached_before_a_delete_where_the_carrier_may() {
    use crate::task::{before_delete, delete_ops, deletions};
    let delete = json!({ "op": "delete", "id": "m1" });
    assert!(before_delete("m1", &mark(None)).is_empty());
    assert_eq!(delete_ops("m1", &mark(None)), vec![delete.clone()]);
    for role in [Some(ROLE_STOCK), Some("dms:otherRole"), Some(" "), None] {
        let mut t = json!({ "subject": "s", "status": "open" });
        if let Some(r) = role {
            t["role"] = json!(r);
        }
        let mut want = vec![json!({ "op": "detach", "id": "m1", "type": TASK })];
        assert_eq!(before_delete("m1", &mark(Some(t.clone()))), want, "{role:?}");
        want.push(delete.clone());
        let ops = delete_ops("m1", &mark(Some(t)));
        assert_eq!(ops, want, "{role:?}");
        assert_eq!(deletions(&ops), 1);
    }
    // the role of another module: only its carrier takes the task off
    assert!(before_delete("m1", &mark(Some(json!({ "subject": "s", "status": "open", "role": "mail:owner" })))).is_empty());
    // a parent, subtasks, a recurrence: `tasks` refuses the detach
    let mut linked = mark(Some(json!({ "subject": "s", "status": "open", "role": ROLE_STOCK })));
    linked["references"] = json!({ "subtasks": ["t2"] });
    assert!(before_delete("m1", &linked).is_empty());
    let recurring = mark(Some(
        json!({ "subject": "s", "status": "open", "role": ROLE_STOCK, "recurrence": { "every": "week" } }),
    ));
    assert!(before_delete("m1", &recurring).is_empty());
}

/// An object known by id is read before its delete: with its task part detached first; one the
/// read does not find gives the delete alone (the kernel answers it); any other read error is
/// returned, and nothing is planned.
#[test]
fn read_delete_ops_reads_first_and_returns_read_errors() {
    let task = json!({ "subject": "s", "status": "open", "role": ROLE_STOCK });
    let f = Fake::default().with("m1", mark(Some(task)));
    let mut want = vec![json!({ "op": "detach", "id": "m1", "type": "tasks:Task" })];
    want.push(json!({ "op": "delete", "id": "m1" }));
    assert_eq!(crate::task::read_delete_ops(&f, "m1").unwrap(), want);
    assert_eq!(
        crate::task::read_delete_ops(&f, "gone").unwrap(),
        vec![json!({ "op": "delete", "id": "gone" })]
    );
    let mut f = f;
    f.fail_get = vec!["m1".into()];
    let e = crate::task::read_delete_ops(&f, "m1").unwrap_err();
    assert!(e.contains("\"kernel.unavailable\""), "{e}");
    // in a delete path: `onGone` stops with the error and orders nothing
    let mut f = Fake::new(json!({ "id": ID }));
    f.query_items
        .push(json!({ "id": "m1", "types": [{ "type": crate::UPGRADE_FAILURE }],
        "parts": [{ "type": crate::UPGRADE_FAILURE, "attributes": { "objectId": ID } }] }));
    f.fail_get = vec!["m1".into()];
    let e = crate::on_gone(&f, &json!({ "id": ID, "deleted": true })).unwrap_err();
    assert!(e.contains("\"kernel.unavailable\""), "{e}");
    assert!(f.orders.borrow().is_empty());
}
