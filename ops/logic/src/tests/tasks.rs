//! The tasks the module attaches (`tasks:Task`): what it writes passes the rules of the module
//! `tasks` (its commit hook `checkRule`), and the rights and named filters of `module.ts` fit.

use serde_json::{Map, Value, json};

use crate::task::{
    Failing, MAX_SUBJECT, ROLE_INTAKE, ROLE_PREPARATION, ROLE_STOCK, TASK, attach_new, channel_subject, mark_subject, one_line,
    record_subject, task_ops,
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
    for k in &keys {
        assert!(["subject", "status", "role"].contains(k), "the module writes {k}");
    }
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

#[test]
fn what_the_module_attaches_passes_check_rule() {
    let view = json!({ "id": "x", "types": [{ "type": "dms:Channel" }], "parts": [] });
    let long = "n".repeat(500);
    let rec: Map<String, Value> = [("mdStage".to_string(), json!("docling")), ("mdTries".to_string(), json!(3))]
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
        record_subject(crate::RENDER_RECORD, "Invoice\r\n4711", |n| rec.get(n)),
        record_subject(crate::UNPACK_RECORD, &long, |_| None),
        mark_subject("d1", Some("Invoice"), "binders", 3, Some("rights.denied")),
        mark_subject("d1", None, "binders", 3, None),
    ];
    for (role, types, subject) in [
        (ROLE_INTAKE, vec!["dms:Channel"], &subjects[0]),
        (ROLE_INTAKE, vec!["dms:Channel", "dms:ScanSource"], &subjects[1]),
        (ROLE_PREPARATION, vec!["dms:RenderRecord"], &subjects[2]),
        (ROLE_PREPARATION, vec!["dms:UnpackRecord"], &subjects[3]),
        (ROLE_STOCK, vec!["dms:UpgradeFailure"], &subjects[4]),
        (ROLE_STOCK, vec!["dms:UpgradeFailure"], &subjects[5]),
    ] {
        let ops = task_ops("x", &view, role, Some(subject));
        assert_eq!(ops.len(), 1);
        passes_check_rule(&ops[0], &types);
        passes_check_rule(&attach_new("dms-uf-x", role, subject), &types);
    }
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

/// The module writes the task part only as long as its role is one of `dms:`; a part without a role
/// (someone attached a task by hand) or with another module's role is never changed or detached,
/// and none is attached beside it.
#[test]
fn task_parts_of_others_are_never_touched() {
    let with = |attrs: Value| {
        json!({ "id": "x", "types": [{ "type": "dms:Channel" }, { "type": TASK }],
                "parts": [{ "type": "dms:Channel", "attributes": {} }, { "type": TASK, "attributes": attrs }] })
    };
    for attrs in [
        json!({ "subject": "s", "status": "open" }),
        json!({ "subject": "s", "status": "open", "role": " " }),
        json!({ "subject": "s", "status": "open", "role": "mail:owner" }),
        json!({ "subject": "s", "status": "done", "role": "dmsx:owner" }),
    ] {
        let v = with(attrs.clone());
        assert!(task_ops("x", &v, ROLE_INTAKE, Some("new")).is_empty(), "{attrs}");
        assert!(task_ops("x", &v, ROLE_INTAKE, None).is_empty(), "{attrs}");
    }
    // its own: updated (status back to open with the message), detached
    let v = with(json!({ "subject": "old", "status": "done", "role": "dms:intakeResponsible" }));
    assert_eq!(
        task_ops("x", &v, ROLE_INTAKE, Some("new")),
        vec![json!({ "op": "update", "id": "x", "types": { TASK: { "subject": "new", "status": "open" } } })]
    );
    assert_eq!(
        task_ops("x", &v, ROLE_INTAKE, None),
        vec![json!({ "op": "detach", "id": "x", "type": TASK })]
    );
    let v = with(json!({ "subject": "new", "status": "open", "role": "dms:intakeResponsible" }));
    assert!(task_ops("x", &v, ROLE_INTAKE, Some("new")).is_empty(), "in step: nothing written");
    // closed by someone (`done`, or `cancelled` since tasks 0.7.0-alpha.3) while the object is still
    // open: opened again with the current subject; closed and the object no longer open: detached.
    // `in_progress` and `waiting` belong to the people working on it: left, only the subject follows
    for closed in ["done", "cancelled"] {
        let v = with(json!({ "subject": "new", "status": closed, "role": "dms:intakeResponsible" }));
        assert_eq!(
            task_ops("x", &v, ROLE_INTAKE, Some("new")),
            vec![json!({ "op": "update", "id": "x", "types": { TASK: { "status": "open" } } })],
            "{closed}"
        );
        assert_eq!(
            task_ops("x", &v, ROLE_INTAKE, None),
            vec![json!({ "op": "detach", "id": "x", "type": TASK })]
        );
    }
    for working in ["in_progress", "waiting"] {
        let v = with(json!({ "subject": "old", "status": working, "role": "dms:intakeResponsible" }));
        assert_eq!(
            task_ops("x", &v, ROLE_INTAKE, Some("new")),
            vec![json!({ "op": "update", "id": "x", "types": { TASK: { "subject": "new" } } })],
            "{working}"
        );
    }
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
