//! The optional attributes of the module's types that are attached to existing objects, and the
//! `attach` operation that names every one of them.
//!
//! Kernels before 0.13.0-alpha.2 kept the values of a detached type and revived them on a later
//! `attach` for every attribute the attach left out; the kernel's API documents only the type
//! change in the object's versions (`kinds`: `type`, attached or detached, `docs/developer/api.md`
//! of the kernel, `GET /v1/objects/{id}/versions`), not the values. Since 0.13.0-alpha.2 a
//! re-attached type starts empty. An attach that names an attribute as `null` clears it on both, so
//! dms sends every optional attribute explicitly, `null` for the ones not set: an attach never
//! brings back what an earlier attach wrote (such as the notes of an earlier `dms:UnpackLog`).
//! References are not attributes: a type cannot be detached while its ends hold links.
//!
//! The lists follow `i3cm/types/*.ts`; a test holds them together.

use serde_json::{Map, Value, json};

use crate::{
    CHANNEL, CHANNEL_FAULT, EINVOICE_LOG, EINVOICE_PENDING, REJECTED_CASES, RENDITION, SCAN_SOURCE, UNPACK, UNPACK_LOG, UNPACK_PENDING,
};

/// Per attachable type of the module, its optional attributes (references left out).
pub const OPTIONAL: &[(&str, &[&str])] = &[
    (UNPACK_PENDING, &[]),
    (UNPACK_LOG, &["toolVersion", "total", "notes", "unpackKept", "unpackKeptMore"]),
    (EINVOICE_PENDING, &[]),
    (EINVOICE_LOG, &["einvoiceToolVersion", "einvoiceNotes"]),
    (
        CHANNEL,
        &[
            "description",
            "location",
            "ingestTypes",
            "ingestRooms",
            "formerRooms",
            "einvoiceDetection",
            "failingSince",
            "lastErrorAt",
            "lastError",
            "lastErrorText",
            "lastErrorBy",
            "errorRun",
            "rejectedCases",
            "rejectedOpen",
            "lastRejectedAt",
        ],
    ),
    (CHANNEL_FAULT, &["text", "reportedBy"]),
    (REJECTED_CASES, &["cases", "reportedAt"]),
    (RENDITION, &["mdToolVersion", "mdPages", "mdChars", "mdTables", "mdNote"]),
    (
        UNPACK,
        &[
            "unpackTreeParts",
            "unpackTreeBytes",
            "unpackTool",
            "unpackToolVersion",
            "unpackTotal",
            "unpackNote",
        ],
    ),
    (SCAN_SOURCE, &["location", "description"]),
];

/// The optional attributes of type `type_`; none for a type not listed.
pub fn optional(type_: &str) -> &'static [&'static str] {
    OPTIONAL.iter().find(|(t, _)| *t == type_).map_or(&[], |(_, a)| a)
}

/// Attaches `type_` with `values` to object `id`, every optional attribute not given named `null`
/// (see the module documentation).
pub fn attach(id: &str, type_: &str, values: Value) -> Value {
    let mut values = match values {
        Value::Object(m) => m,
        _ => Map::new(),
    };
    for a in optional(type_) {
        values.entry(*a).or_insert(Value::Null);
    }
    json!({ "op": "attach", "id": id, "type": type_, "values": values })
}
