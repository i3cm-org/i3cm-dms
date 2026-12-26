//! Tasks of the module's processes: `tasks:Task` attached to the object that is still unfinished,
//! with the responsible role of its kind. One state: the object's own attributes say what is open,
//! the task part says who should act and carries the message (`subject`).
//!
//! | kind | object | open when | role |
//! |---|---|---|---|
//! | [`Kind::Channel`] | `dms:Channel` whose room the module made | `state = active` and a `dms:ChannelFault` with `run` of three or more (or `state = failing` of an earlier version) | `dms:intakeResponsible` |
//! | [`Kind::Render`] | `dms:RenderRecord` | given up: no `md`, the last stage of its media type failed three times | `dms:preparationResponsible` |
//! | [`Kind::Unpack`] | `dms:UnpackRecord` | given up: `failed` three times, no `unpackState` | `dms:preparationResponsible` |
//! | [`Kind::Mark`] | `dms:UpgradeFailure` | final: `tries` of three or more, not accepted | `dms:stockResponsible` |
//!
//! **One write, from a fresh read.** Every change of a task part is planned from the object as it
//! is read immediately before its own order ([`sync`]), after the order that changed the object
//! and after the hooks that order ran: whoever comes last finds the part as the hooks left it, so
//! no attach or detach is ever ordered twice (a second `detach` would abort the whole call).
//!
//! **What the module writes.** It attaches the task (`status: "open"`, the role, a subject without
//! titles or file names: the channel's name, the document's id and the stage, the step and the
//! object's id), keeps `subject` current while the object stays open, and detaches the task once
//! the object is no longer open. A task with a role ends only by its detach: `tasks` refuses `done`
//! and `cancelled` on it. A part of the module that was closed under an earlier version of `tasks`
//! is the module's as any other: opened again (`status: "open"`) while the object is open, detached
//! once it is settled. The module sets no `assignees` and no due date.
//!
//! **What the module leaves.** Only a part with the role of the object's kind is the module's. Any
//! other part (another role, also another role of `dms`, or none) is someone else's: never changed
//! or detached while the object stays, and none is attached beside it (an object has one task
//! part); counted as `foreign`. A part of the module that has a `parent`, subtasks or a `recurrence` would be refused
//! by the rules of `tasks`: left as it is, counted as `blocked`. A write the carrier may not make
//! (no right, or no module `tasks`) is skipped and counted as `denied`: the task never stops the
//! state of the object from being written. All writes go as the carrier `system`.
//!
//! **Before a delete.** Wherever the module deletes an object that can carry a task part (its
//! records, failure marks and channels, and documents, parts and images, to which anyone may have
//! attached a task), the same order detaches `tasks:Task` first ([`before_delete`], the detach
//! alone: the kernel ends the task's links with it), from the view
//! read immediately before the delete: from `tasks` 0.8 an open task carries marks the kernel would
//! ask `delete` on, and the detach takes them with it. The part goes with its object as before;
//! only the order of the steps is new. A part with the role of another module (only its carrier
//! may detach it) is left to the delete alone, and so is one with a `parent`, subtasks or a
//! `recurrence`: `dms` leaves such a task alone. The carrier holds `delete` on `tasks:Task` only in
//! the rooms `dms` and `dms-work`; elsewhere the delete stays refused as before. Because the
//! view is read after every task write of the call, no detach is ordered twice. `deleteChannel`
//! still refuses a channel with a part that is not the module's (`dms.foreign_task`).
//!
//! **Open tasks of others** (since 0.7.0-alpha.21). `tasks` lets whoever sees an open task delete
//! its object, and the carrier sees tasks in the module's rooms. Where a caller did not ask to
//! delete an image or part, the module does not delete one with an open task ([`open_task`]):
//! `retry` refuses with `dms.open_tasks` ([`open_tasks_error`]); `render`, new content, `addParts`,
//! `finishUnpack` and `upgradeStock` keep it and name it with the referenced objects. What goes
//! with a document its deleter deletes (its parts and images, and the loose objects `onGone` and
//! `sweepRecords` delete) is left to the deleter and the rule of `tasks`.

use serde_json::{Map, Value, json};

use crate::view::{attribute, has_type, listed};
use crate::{CHANNEL, Host, RENDER_RECORD, UNPACK_RECORD, UPGRADE_FAILURE};

/// The type of a task part, of the module `tasks`.
pub const TASK: &str = "tasks:Task";
/// The marks `tasks` (from 0.8) attaches beside an open or escalated task part and detaches with
/// it (`@requires(Task)`): parts of the task, which name no owner of the object either.
pub const TASK_MARKS: [&str; 2] = ["tasks:Open", "tasks:Escalation"];

/// Whether `t` is the task part or one of its marks ([`TASK_MARKS`]).
pub fn is_task_type(t: &str) -> bool {
    t == TASK || TASK_MARKS.contains(&t)
}
/// The responsible role of an inbound channel with a fault.
pub const ROLE_INTAKE: &str = "dms:intakeResponsible";
/// The responsible role of rendering and unpacking given up.
pub const ROLE_PREPARATION: &str = "dms:preparationResponsible";
/// The responsible role of objects the stock upgrade passes over for good.
pub const ROLE_STOCK: &str = "dms:stockResponsible";
/// The status the module writes.
pub const STATUS_OPEN: &str = "open";
/// The statuses that close a task. `tasks` refuses them on a task with a role; a part of the module
/// closed under an earlier version of `tasks` is opened again while its object is open.
pub const STATUS_CLOSED: [&str; 2] = ["done", "cancelled"];
/// The most characters of a subject the module writes.
pub const MAX_SUBJECT: usize = 200;
/// Tries after which a record's work is given up (as the named filters of the work lists).
pub const GIVE_UP_TRIES: i64 = 3;
/// Tries after which a failure mark of the stock upgrade is final.
pub const FINAL_MARK_TRIES: i64 = 3;

/// The kinds of objects that carry a task of the module, each with its one role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Channel,
    Render,
    Unpack,
    Mark,
}

impl Kind {
    /// The role of the kind's tasks: the only role whose task part the module writes there.
    pub fn role(self) -> &'static str {
        match self {
            Kind::Channel => ROLE_INTAKE,
            Kind::Render | Kind::Unpack => ROLE_PREPARATION,
            Kind::Mark => ROLE_STOCK,
        }
    }
    /// The type of the objects of the kind.
    pub fn type_(self) -> &'static str {
        match self {
            Kind::Channel => CHANNEL,
            Kind::Render => RENDER_RECORD,
            Kind::Unpack => UNPACK_RECORD,
            Kind::Mark => UPGRADE_FAILURE,
        }
    }
}

/// The task part of an object as the module sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// No task part.
    None,
    /// The module's part: the role of the object's kind.
    Ours { subject: String, status: String },
    /// A part of someone else (another role, also another role of `dms`, or none): never touched.
    Foreign,
    /// The module's part, but with a `parent`, subtasks or a `recurrence`, which the rules of `tasks`
    /// refuse for a task with a role: left as it is.
    Blocked,
}

/// The task part of an object view, for the role of its kind.
pub fn held(view: &Value, role: &str) -> Held {
    let part = view
        .get("parts")
        .and_then(Value::as_array)
        .and_then(|p| p.iter().find(|x| x.get("type").and_then(Value::as_str) == Some(TASK)));
    if part.is_none() && !has_type(view, TASK) {
        return Held::None;
    }
    let s = |n: &str| attribute(view, TASK, n).and_then(Value::as_str).unwrap_or("").to_string();
    if s("role").trim() != role {
        return Held::Foreign;
    }
    let recurrence = attribute(view, TASK, "recurrence").is_some_and(|v| !v.is_null());
    if recurrence || ["parent", "subtasks"].iter().any(|e| !listed(view, e).is_empty()) {
        return Held::Blocked;
    }
    Held::Ours {
        subject: s("subject"),
        status: s("status"),
    }
}

/// What a task write did, for counts and answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to do: in step, or nothing open and no task.
    None,
    Attached,
    Updated,
    Detached,
    /// Someone else's task part at an open object: left, none attached beside it.
    Foreign,
    /// The module's part with a `parent`, subtasks or a `recurrence`: left.
    Blocked,
    /// A write the carrier may not make (no right, no module `tasks`): skipped.
    Denied,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::None => "none",
            Outcome::Attached => "attached",
            Outcome::Updated => "updated",
            Outcome::Detached => "detached",
            Outcome::Foreign => "foreign",
            Outcome::Blocked => "blocked",
            Outcome::Denied => "denied",
        }
    }
}

/// The subject the object's task should have: `Some` while the object is open, `None` when it is
/// not. A channel is open only when its room is one the module made: an adopted channel's process
/// belongs to its module. A record given up is not open once its document's new content is of a
/// media type without its kind ([`unwanted`](crate::records::unwanted)).
pub fn wanted(system: &dyn Host, kind: Kind, view: &Value) -> Option<String> {
    let t = kind.type_();
    let attr = |n: &str| attribute(view, t, n);
    match kind {
        Kind::Channel => {
            let state = attr("state").and_then(Value::as_str).unwrap_or(crate::channel::STATE_ACTIVE);
            // a fault from the third error in a row on, while the channel takes documents; the
            // state `failing` of an earlier version until its fields are brought over
            let faulty = crate::fault::Fault::of(view).is_some_and(|f| f.run >= crate::fault::TASK_AFTER);
            let open = (faulty && state == crate::channel::STATE_ACTIVE) || state == crate::channel::STATE_FAILING;
            let room = listed(view, crate::END_CHANNEL_ROOM).into_iter().next();
            (open && room.is_some_and(|r| crate::channel::is_dms_room(system, &r))).then(|| channel_subject_of(view))
        }
        // a record of a kind the document's new media type no longer has waits for no one: it goes
        // with the next sweep, and its task comes off now
        Kind::Render | Kind::Unpack => (given_up(t, attr) && !crate::records::unwanted(system, t, view)).then(|| record_subject(t, attr)),
        Kind::Mark => {
            let tries = attr("tries").and_then(Value::as_i64).unwrap_or(0);
            // a mark someone accepted (`acceptFailure`) needs no one any more
            let accepted = attr("acceptedAt").is_some_and(|v| !v.is_null());
            (tries >= FINAL_MARK_TRIES && !accepted).then(|| {
                let s = |n: &str| attr(n).and_then(Value::as_str);
                mark_subject(s("objectId").unwrap_or(""), s("step").unwrap_or("?"), tries, s("cause"))
            })
        }
    }
}

/// Whether the carrier may make this task write; a refusal or a type unknown to the kernel (no
/// module `tasks`) is "no".
fn may(system: &dyn Host, id: &str, art: &str) -> bool {
    system.may(id, &format!("{art}@{TASK}")).unwrap_or(false)
}

/// The operations that bring the task of object `id` (read as `view` immediately before) in step,
/// and what they do. Empty when it is in step, and for parts the module leaves.
pub fn plan(system: &dyn Host, kind: Kind, id: &str, view: &Value) -> (Vec<Value>, Outcome) {
    let want = wanted(system, kind, view);
    match (held(view, kind.role()), want) {
        (Held::None, None) => (vec![], Outcome::None),
        (Held::Foreign, w) => (vec![], if w.is_some() { Outcome::Foreign } else { Outcome::None }),
        (Held::Blocked, _) => (vec![], Outcome::Blocked),
        (Held::None, Some(subject)) => {
            // the module's own type before the role: `tasks` lets only the module whose type the
            // object carries set a role of its namespace (always so for the objects here)
            if !has_type(view, kind.type_()) {
                return (vec![], Outcome::Blocked);
            }
            if !may(system, id, "create") {
                return (vec![], Outcome::Denied);
            }
            (attach_ops(id, &subject, kind.role()), Outcome::Attached)
        }
        (Held::Ours { subject, status }, Some(want)) => {
            let closed = STATUS_CLOSED.contains(&status.as_str());
            if subject == want && !closed {
                return (vec![], Outcome::None);
            }
            if !may(system, id, "write") {
                return (vec![], Outcome::Denied);
            }
            let mut values = Map::new();
            values.insert("subject".into(), json!(want));
            if closed {
                // closed under an earlier version of `tasks`: a task with a role ends only by its
                // detach, so it is opened again while its object is open
                values.insert("status".into(), json!(STATUS_OPEN));
            }
            (
                vec![json!({ "op": "update", "id": id, "types": { TASK: values } })],
                Outcome::Updated,
            )
        }
        (Held::Ours { .. }, None) => {
            if !may(system, id, "delete") {
                return (vec![], Outcome::Denied);
            }
            (detach_ops(id), Outcome::Detached)
        }
    }
}

/// The attributes of `tasks:Task` besides `subject`, `status` and `role` (0.7.0-alpha.11; CI
/// compares this list with the pinned catalog). Up to kernel 0.12.8 attaching a type again brings back the
/// values of its earlier part (a task closed and detached would come back with its `doneAt`): the
/// attach names each of them empty. `tasks` clears them itself after an attach (`description` and
/// `waitingFor` too since 0.7.0-alpha.9); naming them empty as well does no harm. `due` and
/// `dueDate` are both empty, which `tasks` allows. The module writes no `status` but `open`: `done`
/// and `cancelled` on a task with a role are refused (`tasks.status_reserved`).
pub const TASK_ATTRIBUTES_EMPTIED: [&str; 12] = [
    "description",
    "due",
    "dueDate",
    "deferredTo",
    "followUpAt",
    "plannedAt",
    "doneAt",
    "waitingFor",
    "origin",
    "recurrence",
    "advancedAt",
    "escalatedAt",
];

/// The reference ends of `tasks:Task` (0.7.0-alpha.11), seen from the task. The kernel refuses to
/// detach a type that still has links (`reference.type_lost`), and people link some of them on the
/// module's task (assignees, escalation, related objects): the detach ends them all first, in the
/// same order. A target-less unlink of an empty end is no error. From kernel 0.12.9 a detach ends
/// its type's links itself, and these unlinks can go.
pub const TASK_ENDS: [&str; 10] = [
    "assignees",
    "escalateTo",
    "concerns",
    "editor",
    "parent",
    "subtasks",
    "series",
    "occurrences",
    "current",
    "currentOf",
];

/// The detach of the module's task: every link of the task part ended, then the type.
pub fn detach_ops(id: &str) -> Vec<Value> {
    let mut ops: Vec<Value> = TASK_ENDS.iter().map(|e| json!({ "op": "unlink", "id": id, "end": e })).collect();
    ops.push(json!({ "op": "detach", "id": id, "type": TASK }));
    ops
}

/// The operation to put in front of the delete of object `id`, read as `view` immediately before
/// (after every order of the call that changed its task part): the detach of its task part when it
/// carries one the module's carrier can take off. From `tasks` 0.8 an open task, or one with a
/// role, carries the marks `tasks:Open` (and `tasks:Escalation` once escalated), and the kernel
/// asks `delete` on every type of an object it deletes, the marks included, which the carrier does
/// not hold; a detach of `tasks:Task` takes the marks with it, in the same order. With `tasks` 0.7
/// the detach is just as valid.
///
/// The detach alone, without the unlinks of [`detach_ops`]: the kernel (since 0.12.9; the module
/// needs 0.13.0) ends the links of a type it detaches, and an unlink by end name is refused
/// (`path.ambiguous`) where another type of the object has an end of the same name, such as
/// `concerns` of `dms:Document` or `parent` of `base:Room`.
///
/// Empty without a task part, for a part with the role of another module (only that module's
/// carrier takes it off), and for one with a `parent`, subtasks or a `recurrence`: `dms` leaves such
/// a task alone. Then the delete goes alone, as before, and the kernel decides. A part the carrier
/// cannot see is not in its view and is not detached either.
///
/// The view lists the links of all types of the object by end name, one list per name, so a task's
/// `parent` cannot be told from an end `parent` of another type. The check is conservative: any
/// link at `parent` or `subtasks` counts as the task's, and the delete goes alone, except on a
/// room, whose own end `parent` (`base:Room`) every room but the root has: there only `subtasks`
/// and the recurrence count (a task under a parent is refused on objects of modules anyway).
pub fn before_delete(id: &str, view: &Value) -> Vec<Value> {
    let part = view
        .get("parts")
        .and_then(Value::as_array)
        .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(TASK)));
    if !part && !has_type(view, TASK) {
        return vec![];
    }
    let role = attribute(view, TASK, "role").and_then(Value::as_str).unwrap_or("").trim();
    if !role.is_empty() && !role.starts_with("dms:") {
        return vec![];
    }
    let ends: &[&str] = if has_type(view, crate::ROOM) {
        &["subtasks"]
    } else {
        &["parent", "subtasks"]
    };
    let recurrence = attribute(view, TASK, "recurrence").is_some_and(|v| !v.is_null());
    if recurrence || ends.iter().any(|e| !listed(view, e).is_empty()) {
        return vec![];
    }
    vec![json!({ "op": "detach", "id": id, "type": TASK })]
}

/// The mark `tasks` attaches beside a task that is still to do ([`TASK_MARKS`]).
pub const OPEN_MARK: &str = "tasks:Open";

/// Whether the view (as the carrier `system` reads it) shows an open task of someone else on the
/// object: the mark `tasks:Open`, or a part `tasks:Task` whose `status` is not `done` or
/// `cancelled` (also one without a readable status). A part with a role of this module is the
/// module's own and does not count: the module detaches it itself (on documents, parts and images
/// it attaches none). A task the carrier cannot read is not in its view; the delete then goes to the
/// kernel, and the rule of `tasks` that only someone who sees an open task deletes its object
/// decides (since 0.7.0-alpha.21).
pub fn open_task(view: &Value) -> bool {
    let carries = |t: &str| {
        has_type(view, t)
            || view
                .get("parts")
                .and_then(Value::as_array)
                .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(t)))
    };
    let task = carries(TASK);
    if !task && !carries(OPEN_MARK) {
        return false;
    }
    let role = attribute(view, TASK, "role").and_then(Value::as_str).unwrap_or("").trim();
    if task && role.starts_with("dms:") {
        return false;
    }
    if carries(OPEN_MARK) {
        return true;
    }
    !attribute(view, TASK, "status")
        .and_then(Value::as_str)
        .is_some_and(|s| STATUS_CLOSED.contains(&s))
}

/// Objects named in `dms.open_tasks` (`params.objects`).
pub const MAX_OPEN_NAMED: usize = 10;

/// The hint of `dms.open_tasks`.
pub const HINT_OPEN_TASKS: &str =
    "these objects carry open tasks; whoever works on a task closes it, or takes it off the object (detach tasks:Task), then call again";

/// `dms.open_tasks` (409, since 0.7.0-alpha.21): the call would delete objects that carry open
/// tasks ([`open_task`]), on behalf of `caller`, who did not ask to delete them; nothing is
/// deleted. `params`: `id` (the document of the call), `objects` (the first [`MAX_OPEN_NAMED`] of
/// those objects the caller may read), `count` (how many the caller may read), `moreHidden: true`
/// when the carrier found others, and the hint.
pub fn open_tasks_error(caller: &dyn Host, id: &str, objects: &[String]) -> String {
    let mut seen: Vec<&String> = vec![];
    for o in objects {
        if !seen.contains(&o) {
            seen.push(o);
        }
    }
    let readable: Vec<&String> = seen.iter().copied().filter(|o| caller.get(o).is_ok()).collect();
    let named: Vec<&String> = readable.iter().copied().take(MAX_OPEN_NAMED).collect();
    let mut params = json!({ "id": id, "objects": named, "count": readable.len(), "hint": HINT_OPEN_TASKS });
    if readable.len() < seen.len() {
        params["moreHidden"] = json!(true);
    }
    crate::error(
        "dms.open_tasks",
        "the call would delete objects that carry open tasks; nothing was deleted",
        params,
    )
}

/// The delete of object `id`, read as `view` immediately before, with [`before_delete`] in front
/// of it.
pub fn delete_ops(id: &str, view: &Value) -> Vec<Value> {
    let mut ops = before_delete(id, view);
    ops.push(json!({ "op": "delete", "id": id }));
    ops
}

/// As [`delete_ops`] for an object known only by its id (found by a query): read as `system`
/// first. An object the read does not find (`object.not_found`) gives the delete alone, as before,
/// and the kernel answers it; any other error of the read is returned.
pub fn read_delete_ops(system: &dyn Host, id: &str) -> Result<Vec<Value>, String> {
    match system.get(id) {
        Ok(view) => Ok(delete_ops(id, &view)),
        Err(e) if crate::is_not_found(&e) => Ok(vec![json!({ "op": "delete", "id": id })]),
        Err(e) => Err(e),
    }
}

/// The deletions among `ops`: what a caller counts as deleted (a detach in front is none).
pub fn deletions(ops: &[Value]) -> usize {
    ops.iter().filter(|o| o["op"] == "delete").count()
}

/// The attach of the module's task: the type with its role in one operation (`tasks` checks right
/// after each operation), every other attribute named empty. A detached type has no links (the
/// kernel refuses to detach one that has), so none come back.
pub fn attach_ops(id: &str, subject: &str, role: &str) -> Vec<Value> {
    let mut values = Map::new();
    values.insert("subject".into(), json!(subject));
    values.insert("status".into(), json!(STATUS_OPEN));
    values.insert("role".into(), json!(role));
    for a in TASK_ATTRIBUTES_EMPTIED {
        values.insert(a.into(), Value::Null);
    }
    vec![json!({ "op": "attach", "id": id, "type": TASK, "values": values })]
}

/// Reads object `id` afresh as the carrier and brings its task in step in an order of its own
/// ([`plan`]). An object that is gone has nothing to do. Call it after the order that changed the
/// object: the read sees that order and what its hooks wrote.
pub fn sync(system: &dyn Host, kind: Kind, id: &str) -> Result<Outcome, String> {
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(Outcome::None),
        Err(e) => return Err(e),
    };
    let (ops, outcome) = plan(system, kind, id, &view);
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(outcome)
}

/// Puts the outcome of a task write into an operation's answer as `task`, unless nothing was to do.
pub fn answer(out: &mut Value, outcome: Outcome) {
    if outcome != Outcome::None {
        out["task"] = json!(outcome.as_str());
    }
}

/// One line of at most [`MAX_SUBJECT`] characters: control characters and runs of white space
/// become one space; a longer text is cut and ends with `…`.
pub fn one_line(s: &str) -> String {
    one_line_max(s, MAX_SUBJECT)
}

/// One line of at most `max` characters (at least 1), as [`one_line`].
pub fn one_line_max(s: &str, max: usize) -> String {
    let max = max.max(1);
    let mut out = String::new();
    for w in s.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    if out.chars().count() > max {
        let mut cut: String = out.chars().take(max - 1).collect();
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

/// What dms knows of a channel with a fault, for its subject.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Failing<'a> {
    pub name: &'a str,
    /// When the run of errors began (`since` of the fault); unknown for a channel that turned
    /// failing under an earlier version that did not keep it.
    pub since: Option<&'a str>,
    pub error_run: i64,
    pub last_error: Option<&'a str>,
    pub last_error_at: Option<&'a str>,
    pub rejected_open: i64,
}

/// The subject of a channel with a fault: `Channel "Scanner 2" failing since
/// 2026-12-18T10:00:00Z; 4 errors in a row, last imap.auth at 2026-12-19T08:00:00Z; 2 items
/// refused`.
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

/// The subject of a channel as read: its name, its fault (`dms:ChannelFault`, or the fields of an
/// earlier version not yet brought over) and the refused items open (`dms:RejectedCases`, or the
/// count of an earlier version).
pub fn channel_subject_of(view: &Value) -> String {
    let s = |t: &str, n: &str| attribute(view, t, n).and_then(Value::as_str).map(String::from);
    let i = |t: &str, n: &str| attribute(view, t, n).and_then(Value::as_i64);
    let name = s(crate::CHANNEL, "name").unwrap_or_default();
    // the fields of an earlier version read as the fault they become, so that the subject mostly
    // stays the same once they are brought over; it changes once where the fields name no time
    // (the fault then takes its time from the channel's creation)
    let fault = crate::fault::Fault::of(view).or_else(|| crate::fault::legacy_fault(view, ""));
    let (since, run, last, at) = match &fault {
        Some(f) => (Some(f.since.clone()), f.run, Some(f.code.clone()), Some(f.last_at.clone())),
        None => (None, 0, None, None),
    };
    let rejected_open = crate::fault::rejected_of(view)
        .map(|(_, open)| open)
        .or_else(|| i(crate::CHANNEL, "rejectedOpen"))
        .unwrap_or(0);
    channel_subject(&Failing {
        name: &name,
        since: since.as_deref(),
        error_run: run,
        last_error: last.as_deref(),
        last_error_at: at.as_deref(),
        rejected_open,
    })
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
            // as the step's named filter (`hasMd = false`): a record without `hasMd` is not given up
            attr("hasMd").and_then(Value::as_bool) == Some(false)
                && s("mdOutcome") == Some("failed")
                && i("mdTries") >= GIVE_UP_TRIES
                && matches!(stage, Some("docling" | "convert" | "text"))
                && crate::render::is_last_stage(s("mediaType"), stage.unwrap_or(""))
        }
        UNPACK_RECORD => s("unpackState").is_none() && s("unpackOutcome") == Some("failed") && i("unpackTries") >= GIVE_UP_TRIES,
        _ => false,
    }
}

/// The subject of a record given up, with the document's id, never its title: `Rendering of
/// document <id> given up: stage docling failed 3 times` or `Unpacking of document <id> given up:
/// failed 3 times`.
pub fn record_subject<'a>(type_: &str, attr: impl Fn(&str) -> Option<&'a Value>) -> String {
    let n = |k: &str| attr(k).and_then(Value::as_i64).unwrap_or(0);
    let doc = attr("documentId").and_then(Value::as_str).unwrap_or("?");
    let s = if type_ == RENDER_RECORD {
        let stage = attr("mdStage").and_then(Value::as_str).unwrap_or("?");
        format!("Rendering of document {doc} given up: stage {stage} failed {} times", n("mdTries"))
    } else {
        format!("Unpacking of document {doc} given up: failed {} times", n("unpackTries"))
    };
    one_line(&s)
}

/// The subject of a final failure mark, with the object's id, never its name: `Stock upgrade passes
/// over <id> in step binders after 3 failures: rights.denied`.
pub fn mark_subject(object: &str, step: &str, tries: i64, cause: Option<&str>) -> String {
    let mut s = format!("Stock upgrade passes over {object} in step {step} after {tries} failures");
    if let Some(c) = cause.filter(|c| !c.is_empty()) {
        s.push_str(&format!(": {c}"));
    }
    one_line(&s)
}
