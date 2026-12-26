//! Hook `onCarrierGone` (phase `after`, on `delete` of `base:Carrier`, so also of its subtypes:
//! person and agent accounts, groups, when the order names them): the links of the module to the
//! deleted carrier end in the same order, so that they do not refuse the delete
//! (`object.referenced`). They are the readers of a channel (`dms:Channel.channelReaders`) and the
//! former list of a scan source (`dms:ScanSource.readers`); nothing else of another holder is
//! touched: a room or a `concerns` still refuses the delete, as the kernel decides.
//!
//! * **Only named deletes.** The kernel runs no hook for what a delete takes along: a group that
//!   lies in a deleted room is deleted without this hook, and its reader links refuse the delete
//!   of the room. Take the group off its channels, or delete the group first.
//! * **One question.** As the carrier `system` (which reads and writes channels and scan sources
//!   everywhere), the hook asks the kernel once what still points at the deleted carrier
//!   (`blockers([id])`, which needs no read right on an object the order deleted). A carrier that
//!   no object of the module names costs this one question and nothing more. Only entries whose
//!   `target` is the deleted carrier, whose `object` is another object, and whose type and field
//!   are one of the two ends count; frozen holders are never named (they do not protect, and
//!   cannot be written).
//! * **The unlinks.** One order: the scan sources' `readers` first, then the channels'
//!   `channelReaders`, each by end with the deleted carrier as `target`. The unlink of a reader runs
//!   the module's link hooks as for any reader removed (`keepReaders` finds no assignment of a
//!   deleted holder to end: the kernel ends those with it). A failing unlink order fails the delete
//!   with `dms.readers_not_released`, naming no ids.
//! * **More than one page.** The kernel names at most 100 references. When it counts more than it
//!   names and named some of the module's, the hook asks again after its unlinks, at most
//!   [`ROUNDS`] questions in all and within the budget of the call ([`crate::blocked`]). When the
//!   first answer counts more than [`ROUNDS`] pages (or says its count is capped), the hook writes
//!   nothing: the delete is refused at once, and the carrier is taken off its channels first. A page
//!   that names none of the module's links ends the questions: it is full of other references,
//!   which refuse the delete anyway (for example 100 documents that `concerns` the carrier).
//! * **Other answers.** A refused question (for an id deleted in the order only `object.not_found`
//!   or an internal error) writes nothing, and so does a detach of a type (the object stays, and its
//!   links with it): the kernel decides.
//!
//! The answer is empty (`{}`): a hook's answer may reach whoever deleted the carrier.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::{CHANNEL, END_CHANNEL_READERS, END_READERS, Host, SCAN_SOURCE};

/// Questions per deleted carrier, at most.
pub const ROUNDS: usize = 4;
/// References the kernel names per answer.
pub const PAGE: u64 = 100;

/// The error when the carrier could not end the links (no ids: the deleter may not read them).
pub fn not_released() -> String {
    crate::error(
        "dms.readers_not_released",
        "the links of channels to the deleted account or group could not be ended",
        json!({ "hint": "take the account or group off its channels first, then delete it" }),
    )
}

pub fn on_carrier_gone(system: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = params.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Ok(json!({}));
    };
    // a detach of a type leaves the object and its links: nothing to release
    if params.pointer("/op/op").and_then(Value::as_str) == Some("detach") {
        return Ok(json!({}));
    }
    let mut done: BTreeSet<(String, &str)> = BTreeSet::new();
    for round in 0..ROUNDS {
        if !crate::blocked::take_question() {
            break;
        }
        let Ok(answer) = system.blockers(&[id.to_string()]) else {
            break;
        };
        let all: Vec<Value> = answer.get("blockers").and_then(Value::as_array).cloned().unwrap_or_default();
        let total = answer.get("total").and_then(Value::as_u64).unwrap_or(all.len() as u64);
        let capped = answer.get("total_capped").and_then(Value::as_bool).unwrap_or(false);
        // more than the rounds could reach: refused at once, without writing
        if round == 0 && (capped || total > ROUNDS as u64 * PAGE) {
            break;
        }
        let truncated = capped || total > all.len() as u64;
        let (mut sources, mut channels) = (BTreeSet::new(), BTreeSet::new());
        for b in &all {
            let s = |k: &str| b.get(k).and_then(Value::as_str);
            let Some(holder) = s("object").filter(|h| !h.is_empty() && *h != id) else {
                continue;
            };
            if s("target") != Some(id) {
                continue;
            }
            let (set, end) = match (s("type"), s("field")) {
                (Some(SCAN_SOURCE), Some(END_READERS)) => (&mut sources, END_READERS),
                (Some(CHANNEL), Some(END_CHANNEL_READERS)) => (&mut channels, END_CHANNEL_READERS),
                _ => continue,
            };
            // a link ended in an earlier round is not ended again
            if done.insert((holder.to_string(), end)) {
                set.insert(holder.to_string());
            }
        }
        if sources.is_empty() && channels.is_empty() {
            break;
        }
        // the scan source's former list first: the unlink of a channel's reader then finds it gone
        let ops: Vec<Value> = sources
            .iter()
            .map(|h| json!({ "op": "unlink", "id": h, "end": END_READERS, "target": id }))
            .chain(
                channels
                    .iter()
                    .map(|h| json!({ "op": "unlink", "id": h, "end": END_CHANNEL_READERS, "target": id })),
            )
            .collect();
        system.order(&Value::Array(ops)).map_err(|_| not_released())?;
        if !truncated {
            break;
        }
    }
    Ok(json!({}))
}
