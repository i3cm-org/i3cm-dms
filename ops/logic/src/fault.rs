//! Faults and refused items of inbound channels, each in an attachable type of its own on the
//! channel:
//!
//! * `dms:ChannelFault`: the run of errors an ingester reports (`reportChannel` with `error`). The
//!   first error attaches it (`run` 1, `since` and `lastAt` the time of the report); every further
//!   error writes the last `code`, `text`, `lastAt`, `reportedBy` and counts `run` up. A report that
//!   the stream works (`ok`), an import into the channel that comes through (`import`) and
//!   [`resolve_channel`] take it off. From [`TASK_AFTER`] errors in a row on, a channel whose room the
//!   module made and whose state is `active` carries the task of `dms:intakeResponsible`
//!   ([`crate::task`]); the task comes off with the fault.
//! * `dms:RejectedCases`: the items ingesters reported as finally refused (`reportChannel` with
//!   `rejected`), merged by `code` and `ref`, and the number open. It stays when the stream works
//!   again: a person clears it (detaches it, or empties `cases` and `open`).
//!
//! **The fields of earlier versions.** Up to 0.6.0-alpha.5 the channel itself carried the state
//! `failing` and the fields in [`LEGACY_FIELDS`]. They are still declared, only read and emptied:
//! [`legacy_ops`] moves them into the two types (the step `channelFaults` of `upgradeStock`, and
//! any operation that writes a channel's fault before the step reached it), turns `failing` into
//! `active` and empties the fields. A task the channel carries stays.
//!
//! **Attaching again.** Up to kernel 0.12.8 attaching a type again brings back the values of its
//! earlier part; every attach here names each attribute, empty where there is no value.

use serde_json::{Map, Value, json};

use crate::view::{attribute, has_type};
use crate::{CHANNEL, CHANNEL_FAULT, Host, REJECTED_CASES, error, required};

/// Error reports in a row from which a channel whose room the module made carries a task.
pub const TASK_AFTER: i64 = 3;

/// The fields of `dms:Channel` in which versions up to 0.6.0-alpha.5 kept faults and refused
/// items; only read and emptied now.
pub const LEGACY_FIELDS: [&str; 9] = [
    "failingSince",
    "lastErrorAt",
    "lastError",
    "lastErrorText",
    "lastErrorBy",
    "errorRun",
    "rejectedCases",
    "rejectedOpen",
    "lastRejectedAt",
];

/// The attributes of `dms:ChannelFault`.
pub const FAULT_ATTRIBUTES: [&str; 6] = ["code", "text", "since", "lastAt", "reportedBy", "run"];
/// The attributes of `dms:RejectedCases`.
pub const REJECTED_ATTRIBUTES: [&str; 3] = ["cases", "open", "reportedAt"];

/// The code of a fault taken over from an earlier version that kept no code.
pub const UNKNOWN_CODE: &str = "unknown";

/// A channel's fault as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub code: String,
    pub text: Option<String>,
    pub since: String,
    pub last_at: String,
    pub reported_by: Option<String>,
    pub run: i64,
}

impl Fault {
    /// The fault of a channel view: its `dms:ChannelFault` part, if it carries one.
    pub fn of(view: &Value) -> Option<Fault> {
        if !has_type(view, CHANNEL_FAULT) {
            return None;
        }
        let s = |n: &str| attribute(view, CHANNEL_FAULT, n).and_then(Value::as_str).map(String::from);
        Some(Fault {
            code: s("code").unwrap_or_else(|| UNKNOWN_CODE.into()),
            text: s("text"),
            since: s("since").unwrap_or_default(),
            last_at: s("lastAt").unwrap_or_default(),
            reported_by: s("reportedBy"),
            run: attribute(view, CHANNEL_FAULT, "run").and_then(Value::as_i64).unwrap_or(0),
        })
    }

    /// Every attribute of the type, empty where there is no value (for an attach).
    pub fn values(&self) -> Map<String, Value> {
        let opt = |o: &Option<String>| o.as_ref().map_or(Value::Null, |x| json!(x));
        let mut m = Map::new();
        m.insert("code".into(), json!(self.code));
        m.insert("text".into(), opt(&self.text));
        m.insert("since".into(), json!(self.since));
        m.insert("lastAt".into(), json!(self.last_at));
        m.insert("reportedBy".into(), opt(&self.reported_by));
        m.insert("run".into(), json!(self.run));
        m
    }
}

/// The refused items of a channel view: `cases` and `open` of its `dms:RejectedCases` part (`open`
/// defaults to the number of cases); `None` without the part.
pub fn rejected_of(view: &Value) -> Option<(Vec<Value>, i64)> {
    if !has_type(view, REJECTED_CASES) {
        return None;
    }
    let cases = attribute(view, REJECTED_CASES, "cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let open = attribute(view, REJECTED_CASES, "open")
        .and_then(Value::as_i64)
        .unwrap_or(cases.len() as i64);
    Some((cases, open))
}

/// The attach of `dms:RejectedCases` with every attribute named.
pub fn attach_rejected(id: &str, cases: &[Value], open: i64, at: Option<&str>) -> Value {
    json!({ "op": "attach", "id": id, "type": REJECTED_CASES,
            "values": { "cases": cases, "open": open, "reportedAt": at.map_or(Value::Null, |a| json!(a)) } })
}

/// The detach of a channel's fault.
pub fn detach_fault(id: &str) -> Value {
    json!({ "op": "detach", "id": id, "type": CHANNEL_FAULT })
}

/// Whether a channel view still carries the state `failing` or a field of [`LEGACY_FIELDS`] with a
/// value.
pub fn has_legacy(view: &Value) -> bool {
    attribute(view, CHANNEL, "state").and_then(Value::as_str) == Some(crate::channel::STATE_FAILING)
        || LEGACY_FIELDS.iter().any(|f| legacy_value(view, f))
}

/// A legacy field with a value (an empty list counts as none).
fn legacy_value(view: &Value, field: &str) -> bool {
    attribute(view, CHANNEL, field).is_some_and(|v| v.as_array().is_none_or(|a| !a.is_empty()))
}

/// What [`legacy_ops`] brings over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Legacy {
    /// A `dms:ChannelFault` is attached.
    pub fault: bool,
    /// A `dms:RejectedCases` is attached.
    pub rejected: bool,
    /// `failing` turned into `active`.
    pub activated: bool,
}

/// The fault an earlier version kept in the channel's fields: when the channel is `failing` or
/// counts errors in a row. `since` is when it turned failing, else the last error, else `fallback`;
/// a channel that was `failing` keeps at least [`TASK_AFTER`] errors, so that its task stays.
pub fn legacy_fault(view: &Value, fallback: &str) -> Option<Fault> {
    let s = |n: &str| attribute(view, CHANNEL, n).and_then(Value::as_str).map(String::from);
    let failing = s("state").as_deref() == Some(crate::channel::STATE_FAILING);
    let run = attribute(view, CHANNEL, "errorRun").and_then(Value::as_i64).unwrap_or(0);
    if !failing && run <= 0 {
        return None;
    }
    let last_at = s("lastErrorAt")
        .or_else(|| s("failingSince"))
        .unwrap_or_else(|| fallback.to_string());
    Some(Fault {
        code: s("lastError")
            .filter(|c| crate::channel::valid_code(c))
            .unwrap_or_else(|| UNKNOWN_CODE.into()),
        text: s("lastErrorText"),
        since: s("failingSince").unwrap_or_else(|| last_at.clone()),
        last_at,
        reported_by: s("lastErrorBy"),
        run: if failing { run.max(TASK_AFTER) } else { run },
    })
}

/// The operations that bring the fields of an earlier version over (see the module docs): the
/// fields emptied and `failing` made `active` in one update of the channel, then the fault (when
/// `keep_fault`: an operation that takes the fault off anyway does not attach it first) and the
/// refused items attached, each only where the channel does not carry the type yet. `fallback` is
/// the time of a fault whose fields name none. Empty for a channel without such fields.
pub fn legacy_ops(id: &str, view: &Value, fallback: &str, keep_fault: bool) -> (Vec<Value>, Legacy) {
    let mut done = Legacy::default();
    if !has_legacy(view) {
        return (vec![], done);
    }
    let mut values = Map::new();
    for f in LEGACY_FIELDS {
        if attribute(view, CHANNEL, f).is_some() {
            values.insert(f.into(), Value::Null);
        }
    }
    if attribute(view, CHANNEL, "state").and_then(Value::as_str) == Some(crate::channel::STATE_FAILING) {
        values.insert("state".into(), json!(crate::channel::STATE_ACTIVE));
        done.activated = true;
    }
    let mut ops = vec![json!({ "op": "update", "id": id, "types": { CHANNEL: values } })];
    if keep_fault
        && !has_type(view, CHANNEL_FAULT)
        && let Some(f) = legacy_fault(view, fallback)
    {
        ops.push(json!({ "op": "attach", "id": id, "type": CHANNEL_FAULT, "values": f.values() }));
        done.fault = true;
    }
    let cases = attribute(view, CHANNEL, "rejectedCases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    // without `rejectedOpen` the count was cleared: the cases are kept, none is open again
    let open = attribute(view, CHANNEL, "rejectedOpen").and_then(Value::as_i64).unwrap_or(0);
    if !has_type(view, REJECTED_CASES) && (!cases.is_empty() || open > 0) {
        let at = attribute(view, CHANNEL, "lastRejectedAt").and_then(Value::as_str);
        ops.push(attach_rejected(id, &cases, open.max(0), at));
        done.rejected = true;
    }
    (ops, done)
}

/// Brings the fields of an earlier version over before an operation writes the channel's fault
/// ([`legacy_ops`], bound to the version read), and returns the channel read afresh; `None` when
/// there was nothing to bring over.
pub fn migrate(system: &dyn Host, id: &str, view: &Value, now: &str, keep_fault: bool) -> Result<Option<Value>, String> {
    let (ops, _) = legacy_ops(id, view, now, keep_fault);
    if ops.is_empty() {
        return Ok(None);
    }
    system.order(&crate::channel::at_version(view, Value::Array(ops)))?;
    Ok(Some(system.get(id)?))
}

/// Ends a channel's fault after an import that stored its document: the channel read afresh, the
/// fields of an earlier version emptied (their fault ends here, so it is not attached first) and
/// `dms:ChannelFault` taken off, in one order of the carrier bound to the version read. Returns
/// whether the task is to be brought in step (a fault taken off, `failing` made `active`).
///
/// The read comes after the import's update of `lastImportAt`, which holds the channel until the
/// call ends: a report or another import waits, so the version read stays the version written.
/// Should it change all the same, the bound order fails with `version.changed` and the call with
/// it (the kernel aborts the whole call on any failed order, so the error cannot be caught and
/// retried); the client repeats the import as for every `version.changed`.
pub fn end_by_import(system: &dyn Host, id: &str, now: &str) -> Result<bool, String> {
    let view = match system.get(id) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(false),
        Err(e) => return Err(e),
    };
    let (mut ops, legacy) = legacy_ops(id, &view, now, false);
    let faulted = has_type(&view, CHANNEL_FAULT);
    if faulted {
        ops.push(detach_fault(id));
    }
    if ops.is_empty() {
        return Ok(false);
    }
    system.order(&crate::channel::at_version(&view, Value::Array(ops)))?;
    Ok(faulted || legacy.activated)
}

/// `resolveChannel {channel} -> {channel, resolved}`: a person who may write the channel declares
/// its fault resolved. The carrier takes `dms:ChannelFault` off (bound to the version read) and
/// the task with it; `resolved` says whether there was a fault. Refused items stay. Unknown
/// channels and channels the caller cannot read are `dms.bad_channel`; a reader without the right
/// to write gets `rights.denied`.
pub fn resolve_channel(caller: &dyn Host, system: &dyn Host, params: &Value, now: &str) -> Result<Value, String> {
    let id = required(params, "channel", "give the id of the channel")?.to_string();
    let (view, _) = crate::channel::read_channel(system, &id).ok_or_else(|| crate::channel::bad_channel(&id))?;
    if caller.get(&id).is_err() {
        return Err(crate::channel::bad_channel(&id));
    }
    if !caller.may(&id, &format!("write@{CHANNEL}"))? {
        return Err(error(
            "rights.denied",
            "resolving the fault of a channel needs the right to write it",
            json!({ "channel": id, "hint": "use an account with the profile dms:intakeResponsible or dms:channelAdmin" }),
        ));
    }
    // the fields of an earlier version: their fault is resolved here, so it is not attached first
    let legacy = has_legacy(&view) && legacy_fault(&view, now).is_some() && !has_type(&view, CHANNEL_FAULT);
    let view = migrate(system, &id, &view, now, false)?.unwrap_or(view);
    let resolved = has_type(&view, CHANNEL_FAULT);
    if resolved {
        system.order(&crate::channel::at_version(&view, json!([detach_fault(&id)])))?;
    }
    let task = crate::task::sync(system, crate::task::Kind::Channel, &id)?;
    let mut out = json!({ "channel": id, "resolved": resolved || legacy });
    crate::task::answer(&mut out, task);
    Ok(out)
}
