//! Hook `onCarrierGone` (phase `after`, on `delete` of `base:Carrier`, so also of its subtypes:
//! person and agent accounts, groups): the links of the module to the deleted carrier end in the
//! same order, so that they do not refuse the delete (`object.referenced`). They are the readers of
//! a channel (`dms:Channel.channelReaders`) and the former list of a scan source
//! (`dms:ScanSource.readers`); nothing else of another holder is touched: a room or a `concerns`
//! still refuses the delete, as the kernel decides.
//!
//! * **One question.** As the carrier `system` (which reads and writes channels and scan sources
//!   everywhere), the hook asks the kernel once what still points at the deleted carrier
//!   (`blockers([id])`, which needs no read right on an object the order deleted). A carrier that
//!   no object of the module names costs this one question and nothing more. Only entries whose
//!   `target` is the deleted carrier and whose type and field are one of the two ends count; frozen
//!   holders are never named (they do not protect, and cannot be written).
//! * **The unlinks.** One order: the scan sources' `readers` first, then the channels'
//!   `channelReaders`, each by end with the deleted carrier as `target`. The unlink of a reader runs
//!   the module's link hooks as for any reader removed (`keepReaders` ends its assignments at the
//!   channel's room; those of a deleted account end with it anyway).
//! * **More than one page.** When the answer lists fewer references than it counts (the kernel
//!   names at most 100) and named some of the module's, the hook asks again after its unlinks, at
//!   most [`ROUNDS`] questions in all and within the budget of the call ([`crate::blocked`]).
//! * **Other answers.** A refused question (`blockers.unavailable`, …) or a detach (the object
//!   stays, its links with it) leaves everything as it is: the kernel decides.
//!
//! The answer names no ids (a hook's answer may reach whoever deleted the carrier): `{"released":
//! n}`, the number of links ended.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::{CHANNEL, END_CHANNEL_READERS, END_READERS, Host, SCAN_SOURCE};

/// Questions per deleted carrier, at most.
pub const ROUNDS: usize = 4;

pub fn on_carrier_gone(system: &dyn Host, params: &Value) -> Result<Value, String> {
    let Some(id) = params.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
        return Ok(json!({ "released": 0 }));
    };
    // a detach of a type leaves the object and its links: nothing to release
    if params.pointer("/op/op").and_then(Value::as_str) == Some("detach") {
        return Ok(json!({ "released": 0 }));
    }
    let mut done: BTreeSet<(String, &str)> = BTreeSet::new();
    for _ in 0..ROUNDS {
        if !crate::blocked::take_question() {
            break;
        }
        let Ok(answer) = system.blockers(&[id.to_string()]) else {
            break;
        };
        let all: Vec<Value> = answer.get("blockers").and_then(Value::as_array).cloned().unwrap_or_default();
        let total = answer.get("total").and_then(Value::as_u64).unwrap_or(all.len() as u64);
        let truncated = total > all.len() as u64 || answer.get("total_capped").and_then(Value::as_bool).unwrap_or(false);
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
        system.order(&Value::Array(ops))?;
        if !truncated {
            break;
        }
    }
    Ok(json!({ "released": done.len() }))
}
