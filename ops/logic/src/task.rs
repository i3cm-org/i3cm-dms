//! Tasks of the module's processes: `tasks:Task` attached to the object that is still unfinished,
//! with a role of this module as the responsible role. One state: the object's own attributes say
//! what is open, the task part says who should act and carries the message (`subject`).
//!
//! | object | open when | role |
//! |---|---|---|
//! | `dms:Channel` whose room the module made | `state = failing` | `dms:intakeResponsible` |
//! | `dms:RenderRecord` | given up: no `md`, the last stage of its media type failed three times | `dms:preparationResponsible` |
//! | `dms:UnpackRecord` | given up: `failed` three times, no `unpackState` | `dms:preparationResponsible` |
//! | `dms:UpgradeFailure` | final: `tries` of three or more | `dms:stockResponsible` |
//!
//! The module attaches the task with `status: "open"` and the role, keeps `subject` current while
//! the object stays open (and sets `status` back to `open` if someone closed it, `done` or
//! `cancelled`, while the object is still open; `in_progress` and `waiting` are left to the people
//! working on it), and detaches it once the object is no longer open, closed or not. It sets no `assignees` and no `due`: holders of
//! the role find the tasks through the named filters `dms:intakeTasks`, `dms:preparationTasks` and
//! `dms:stockTasks`. A task part whose role is not one of this module's (`dms:…`), or that has no
//! role, belongs to someone else: the module neither changes nor detaches it, and attaches none
//! beside it (an object has one task part). Deleting an object deletes its task part with it; the
//! module does not detach before a delete. All writes go as the carrier `system`.

use serde_json::{Map, Value, json};

use crate::view::{attribute, has_type};
use crate::{DOCUMENT, RENDER_RECORD, UNPACK_RECORD};

/// The type of a task part, of the module `tasks`.
pub const TASK: &str = "tasks:Task";
/// The responsible role of a failing inbound channel.
pub const ROLE_INTAKE: &str = "dms:intakeResponsible";
/// The responsible role of rendering and unpacking given up.
pub const ROLE_PREPARATION: &str = "dms:preparationResponsible";
/// The responsible role of objects the stock upgrade passes over for good.
pub const ROLE_STOCK: &str = "dms:stockResponsible";
/// The status the module writes.
pub const STATUS_OPEN: &str = "open";
/// The statuses that close a task (`cancelled` since tasks 0.7.0-alpha.3): a task of the module
/// closed while its object is still open is opened again.
pub const STATUS_CLOSED: [&str; 2] = ["done", "cancelled"];
/// The most characters of a subject the module writes.
pub const MAX_SUBJECT: usize = 200;
/// Tries after which a record's work is given up (as the named filters of the work lists).
pub const GIVE_UP_TRIES: i64 = 3;
/// Tries after which a failure mark of the stock upgrade is final.
pub const FINAL_MARK_TRIES: i64 = 3;

/// The task part of an object as the module sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// No task part.
    None,
    /// A task part with a role of this module.
    Ours { subject: String, status: String },
    /// A task part of someone else (a role outside `dms:`, or none): never touched.
    Foreign,
}

/// Whether `role` is one of this module's roles (`dms:<name>`).
pub fn is_our_role(role: &str) -> bool {
    role.trim()
        .strip_prefix("dms:")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
}

/// The task part of an object view.
pub fn held(view: &Value) -> Held {
    let part = view
        .get("parts")
        .and_then(Value::as_array)
        .and_then(|p| p.iter().find(|x| x.get("type").and_then(Value::as_str) == Some(TASK)));
    if part.is_none() && !has_type(view, TASK) {
        return Held::None;
    }
    let s = |n: &str| attribute(view, TASK, n).and_then(Value::as_str).unwrap_or("").to_string();
    if !is_our_role(&s("role")) {
        return Held::Foreign;
    }
    Held::Ours {
        subject: s("subject"),
        status: s("status"),
    }
}

/// The operations that bring the task part of object `id` (read as `view`) to what is wanted:
/// `Some(subject)` an open task of `role` with that subject, `None` no task of this module. Empty
/// when it is so already, and always for a task part of someone else.
pub fn task_ops(id: &str, view: &Value, role: &str, want: Option<&str>) -> Vec<Value> {
    match (held(view), want) {
        (Held::Foreign, _) | (Held::None, None) => vec![],
        (Held::None, Some(subject)) => vec![json!({
            "op": "attach", "id": id, "type": TASK,
            "values": { "subject": subject, "status": STATUS_OPEN, "role": role },
        })],
        (Held::Ours { subject, status }, Some(want)) => {
            let mut values = Map::new();
            if subject != want {
                values.insert("subject".into(), json!(want));
            }
            if STATUS_CLOSED.contains(&status.as_str()) {
                values.insert("status".into(), json!(STATUS_OPEN));
            }
            if values.is_empty() {
                vec![]
            } else {
                vec![json!({ "op": "update", "id": id, "types": { TASK: values } })]
            }
        }
        (Held::Ours { .. }, None) => vec![json!({ "op": "detach", "id": id, "type": TASK })],
    }
}

/// The operations of a new object created under the local name `local` that is open from the
/// start: the attach (the object has no task part yet).
pub fn attach_new(local: &str, role: &str, subject: &str) -> Value {
    json!({ "op": "attach", "id": local, "type": TASK, "values": { "subject": subject, "status": STATUS_OPEN, "role": role } })
}

/// What [`task_ops`] did, for counts: `attached`, `updated` or `detached`.
pub fn kind(ops: &[Value]) -> Option<&'static str> {
    let on_task = |o: &&Value| o["type"] == TASK || o["types"].get(TASK).is_some();
    ops.iter().filter(on_task).find_map(|o| match o["op"].as_str() {
        Some("attach") => Some("attached"),
        Some("update") => Some("updated"),
        Some("detach") => Some("detached"),
        _ => None,
    })
}

/// One line of at most [`MAX_SUBJECT`] characters: control characters and runs of white space
/// become one space; a longer text is cut and ends with `…`.
pub fn one_line(s: &str) -> String {
    let mut out = String::new();
    for w in s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.chars().count() > MAX_SUBJECT {
        let mut cut: String = out.chars().take(MAX_SUBJECT - 1).collect();
        cut.push('…');
        return cut;
    }
    out
}

/// A name in a subject: quoted, on one line, at most 80 characters.
fn quoted(name: &str) -> String {
    let n = one_line(name);
    let n = if n.chars().count() > 80 {
        let mut c: String = n.chars().take(79).collect();
        c.push('…');
        c
    } else {
        n
    };
    format!("\"{n}\"")
}

/// What dms knows of a failing channel, for its subject.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Failing<'a> {
    pub name: &'a str,
    /// When it turned `failing` (`failingSince`); unknown for a channel that turned failing before
    /// the module kept it.
    pub since: Option<&'a str>,
    pub error_run: i64,
    pub last_error: Option<&'a str>,
    pub last_error_at: Option<&'a str>,
    pub rejected_open: i64,
}

/// The subject of a failing channel: `Channel "Scanner 2" failing since 2026-12-18T10:00:00Z; 4
/// errors in a row, last imap.auth at 2026-12-19T08:00:00Z; 2 items refused`.
pub fn channel_subject(f: &Failing) -> String {
    let mut s = format!(
        "Channel {} failing",
        quoted(if f.name.trim().is_empty() { "(no name)" } else { f.name })
    );
    if let Some(since) = f.since.filter(|x| !x.is_empty()) {
        s.push_str(&format!(" since {since}"));
    }
    s.push_str(&format!(
        "; {} error{} in a row",
        f.error_run,
        if f.error_run == 1 { "" } else { "s" }
    ));
    if let Some(e) = f.last_error.filter(|x| !x.is_empty()) {
        s.push_str(&format!(", last {e}"));
        if let Some(at) = f.last_error_at.filter(|x| !x.is_empty()) {
            s.push_str(&format!(" at {at}"));
        }
    }
    if f.rejected_open > 0 {
        s.push_str(&format!(
            "; {} item{} refused",
            f.rejected_open,
            if f.rejected_open == 1 { "" } else { "s" }
        ));
    }
    one_line(&s)
}

/// The subject of a channel as read (`view`), with `values` written over it in the same order.
pub fn channel_subject_of(view: &Value, values: &Map<String, Value>) -> String {
    let get = |n: &str| -> Option<Value> {
        match values.get(n) {
            Some(v) => (!v.is_null()).then(|| v.clone()),
            None => attribute(view, crate::CHANNEL, n).cloned(),
        }
    };
    let name = get("name").and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    let since = get("failingSince").and_then(|v| v.as_str().map(String::from));
    let last = get("lastError").and_then(|v| v.as_str().map(String::from));
    let at = get("lastErrorAt").and_then(|v| v.as_str().map(String::from));
    channel_subject(&Failing {
        name: &name,
        since: since.as_deref(),
        error_run: get("errorRun").and_then(|v| v.as_i64()).unwrap_or(0),
        last_error: last.as_deref(),
        last_error_at: at.as_deref(),
        rejected_open: get("rejectedOpen").and_then(|v| v.as_i64()).unwrap_or(0),
    })
}

/// The title of a document for a subject: `title`, else the file name of its content, else its id.
pub fn document_name(document: Option<&Value>, id: &str) -> String {
    let Some(d) = document else {
        return id.to_string();
    };
    attribute(d, DOCUMENT, "title")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .or_else(|| d.get("content").and_then(|c| c.get("filename")).and_then(Value::as_str))
        .filter(|t| !t.trim().is_empty())
        .map_or_else(|| id.to_string(), String::from)
}

/// An attribute of a record as it will be after `values` are written over `view`.
fn after<'a>(view: &'a Value, values: &'a Map<String, Value>, type_: &str, name: &str) -> Option<&'a Value> {
    match values.get(name) {
        Some(v) => (!v.is_null()).then_some(v),
        None => attribute(view, type_, name),
    }
}

/// Whether the work of a record is given up, read through `attr`. A rendering record: no `md`,
/// `failed` three times at the last stage of its media type (a PDF's text layer hands on to
/// docling, and records of the former family `ocr` go to docling: neither is given up). Docling
/// after an earlier stage that failed three times is not given up: the document keeps the text of
/// the earlier stage. An unpacking record: `failed` three times and no `unpackState`.
pub fn given_up<'a>(type_: &str, attr: impl Fn(&str) -> Option<&'a Value>) -> bool {
    let s = |n: &str| attr(n).and_then(Value::as_str);
    let i = |n: &str| attr(n).and_then(Value::as_i64).unwrap_or(0);
    match type_ {
        RENDER_RECORD => {
            let stage = s("mdStage");
            attr("hasMd").and_then(Value::as_bool) != Some(true)
                && s("mdOutcome") == Some("failed")
                && i("mdTries") >= GIVE_UP_TRIES
                && matches!(stage, Some("docling" | "convert" | "text"))
                && crate::render::is_last_stage(s("mediaType"), stage.unwrap_or(""))
        }
        UNPACK_RECORD => s("unpackState").is_none() && s("unpackOutcome") == Some("failed") && i("unpackTries") >= GIVE_UP_TRIES,
        _ => false,
    }
}

/// The subject of a record given up: `Rendering of "Invoice 4711" given up: stage docling failed 3
/// times` or `Unpacking of "backup.zip" given up: failed 3 times`.
pub fn record_subject<'a>(type_: &str, title: &str, attr: impl Fn(&str) -> Option<&'a Value>) -> String {
    let n = |k: &str| attr(k).and_then(Value::as_i64).unwrap_or(0);
    let s = if type_ == RENDER_RECORD {
        let stage = attr("mdStage").and_then(Value::as_str).unwrap_or("?");
        format!(
            "Rendering of {} given up: stage {stage} failed {} times",
            quoted(title),
            n("mdTries")
        )
    } else {
        format!("Unpacking of {} given up: failed {} times", quoted(title), n("unpackTries"))
    };
    one_line(&s)
}

/// The task operations at record `record` (read as `view`, of `type_`) once `values` are written
/// over it in the same order; `document` is the record's document as read, for its title.
pub fn record_task_ops(type_: &str, record: &str, view: &Value, values: &Map<String, Value>, document: Option<&Value>) -> Vec<Value> {
    let attr = |n: &str| after(view, values, type_, n);
    let want = given_up(type_, attr).then(|| {
        let doc_id = attr("documentId").and_then(Value::as_str).unwrap_or("");
        record_subject(type_, &document_name(document, doc_id), attr)
    });
    task_ops(record, view, ROLE_PREPARATION, want.as_deref())
}

/// The subject of a final failure mark: `Stock upgrade passes over "Invoice 4711" (<id>) in step
/// binders after 3 failures: rights.denied`.
pub fn mark_subject(object: &str, name: Option<&str>, step: &str, tries: i64, cause: Option<&str>) -> String {
    let what = match name.filter(|n| !n.trim().is_empty() && *n != object) {
        Some(n) => format!("{} ({object})", quoted(n)),
        None => object.to_string(),
    };
    let mut s = format!("Stock upgrade passes over {what} in step {step} after {tries} failures");
    if let Some(c) = cause.filter(|c| !c.is_empty()) {
        s.push_str(&format!(": {c}"));
    }
    one_line(&s)
}

/// The name of an object for a subject: a document's title, a binder's or a channel's name.
pub fn object_name(view: &Value) -> Option<String> {
    [(DOCUMENT, "title"), (crate::BINDER, "name"), (crate::CHANNEL, "name")]
        .iter()
        .find_map(|(t, a)| attribute(view, t, a).and_then(Value::as_str).filter(|s| !s.trim().is_empty()))
        .map(String::from)
}
