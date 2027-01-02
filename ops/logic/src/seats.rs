//! The readers of a channel as holders of a seat.
//!
//! The rooms the module makes for its channels have the kind `dms:channel` (`roomKinds` in
//! `module.ts`) with two seats (named `readers` and `einvoice` up to 0.8.0-alpha.4):
//!
//! * `recipients` (`fill: "operation"`, profile `dms:readsChannel`): accounts and groups that read the
//!   channel's documents. Only the module seats them (the kernel's `fill` governs seating; an
//!   administrator with `grant` on `base:GroupMembership` there and a holder itself can unseat),
//!   through
//!   `setChannelReaders {room, seat, holder, change}` with `change` `seat` or `unseat`, the form in
//!   which the kernel's user interface calls the operation of a seat (`add` and `remove` are
//!   accepted as the same). The kernel derives `dms:Channel.channelReaders` from
//!   the holders (read only).
//! * `einvoiceProcessor` (`fill: "grant"`, profile `dms:readsEInvoices`): accounts of drones that
//!   read e-invoices, seated by whoever may grant there (a tenant administrator); no code of the
//!   module.
//!
//! The former seats `readers` and `einvoice` stay declared, deprecated, in 0.8.0-alpha.5: the kernel
//! refuses `unseat` at a seat the kind no longer declares, and only the kernel ends a seat group, so
//! dropping them would leave their holders reading for good. The update moves their holders
//! ([`move_seats`]); `setChannelReaders` takes `readers` as an alias of `recipients` and takes a
//! holder it seats or unseats off the former seat in the same order.
//!
//! `setChannelReaders` seats or unseats one holder at the seat `recipients`, as the carrier `system`
//! (it holds `grant` on `base:GroupMembership` at the module room and the rights of the seat's
//! profile), after the checks the hook on `channelReaders` made up to 0.7:
//!
//! 1. the caller is a channel admin (`create@dms:Channel` at the module room), else
//!    `dms.channel_managed`;
//! 2. the caller reads the room, the room is the room of a channel the caller reads (else
//!    `object.not_found` naming the room, the same answer for an unknown id, a room that is no
//!    channel's and a channel the caller cannot read), and the module made it (its room has the
//!    kind `dms:channel` or lies directly under the module room); an adopted channel's readers are its module's business (`dms.channel_managed`);
//!    the channel is not frozen (`object.frozen`), and the caller may write it
//!    (`write@dms:Channel`, else `dms.channel_managed`), as up to 0.7;
//! 3. the caller may read the holder (`may-caller(holder, read)`, asked of the kernel for the
//!    caller), else `object.not_found` naming the holder, as for an unknown id. The kernel checks
//!    reading first on purpose, so that nothing leaks; the account of an agent a person invited
//!    lies in a park room nobody reads, so such an agent is never seated.
//!
//! An agent a person invited, as the caller, is refused by the module itself: `may-caller` is
//! always false for such a caller, so the third check answers `object.not_found` naming the holder
//! (or the first `dms.channel_managed`, when the agent lacks `create@dms:Channel` at the module
//! room); no order is sent. Seating a holder already seated, or unseating one not seated, writes
//! nothing. The answer is `{channel, seat, recipients, recipientCount}`: the channel, the seat
//! (`recipients`), the holders of both seats after the change that the caller may read
//! (`may-caller(holder, read)`), and the number of all their holders; `readers` and `readerCount`
//! repeat the last two under their names up to 0.8.0-alpha.4 (deprecated).

use serde_json::{Value, json};

use crate::channel::{channels_at, is_dms_room};
use crate::view::{attribute, listed};
use crate::{
    CHANNEL, Host, SEAT_EINVOICE_PROCESSOR, SEAT_READERS, SEAT_RECIPIENTS, bad_param, error, holders_of, module_room, not_found, required,
};

pub fn set_channel_readers(caller: &dyn Host, system: &dyn Host, params: &Value) -> Result<Value, String> {
    let room = required(params, "room", "give the id of the channel's room")?;
    let seat = required(params, "seat", "give the seat: recipients")?;
    let holder = required(params, "holder", "give the id of the account or group")?;
    let change = required(params, "change", "give seat or unseat")?;
    // `readers`, the former name of the seat (up to 0.8.0-alpha.4), is accepted as an alias
    if seat != SEAT_RECIPIENTS && seat != SEAT_READERS {
        return Err(bad_param(
            "seat",
            "setChannelReaders seats only the recipients",
            "give seat recipients (its former name readers is accepted in this version); the seat einvoiceProcessor is granted directly by an administrator",
        ));
    }
    let add = match change {
        "seat" | "add" => true,
        "unseat" | "remove" => false,
        _ => return Err(bad_param("change", "expected seat or unseat", "give seat or unseat")),
    };
    let module = module_room(system)?;
    if !caller.may(&module, &format!("create@{CHANNEL}"))? {
        // a protected room answers `create@…` with no as well: the kernel's `room.protected` when
        // the channel's room is protected, for a caller who reads that room
        // ([`crate::protection`])
        let denied = managed("naming the readers of a channel needs dms:channelAdmin");
        return Err(match caller.get(room) {
            Ok(_) => crate::protection::or_protected(&[caller, system], &[room.to_string()], "grant", denied),
            Err(e) if crate::protection::unseen(&e) => denied,
            Err(e) => e,
        });
    }
    // one answer for an unknown id, a room that is no channel's and a channel the caller cannot
    // read: the room is not found; the caller reads the room first
    let gone = || not_found(room);
    match caller.get(room) {
        Ok(_) => {}
        Err(e) if crate::is_not_found(&e) => return Err(gone()),
        Err(e) => return Err(e),
    }
    let room_view = match system.get(room) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Err(gone()),
        Err(e) => return Err(e),
    };
    // the room of exactly one channel: a room is the room of one channel only, and one that lists
    // two (a second link standing inside an order) decides for neither
    let channels = channels_at(system, room, &room_view);
    if channels.len() > 1 {
        return Err(crate::channel::second_target(crate::END_CHANNEL));
    }
    let Some(channel) = channels.into_iter().next() else {
        return Err(gone());
    };
    let channel_view = match caller.get(&channel) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Err(gone()),
        Err(e) => return Err(e),
    };
    if !is_dms_room(system, room) {
        return Err(managed(
            "readers are named only at a channel with a room made by dms; who reads an adopted channel is answered by the module that owns it",
        ));
    }
    // a frozen channel keeps its readers, as up to 0.7
    if crate::view::is_frozen(&channel_view) || system.get(&channel).is_ok_and(|v| crate::view::is_frozen(&v)) {
        return Err(error("object.frozen", "the channel is frozen", json!({ "id": channel })));
    }
    // naming readers changes the channel: the caller writes it, as up to 0.7
    if !caller.may(&channel, &format!("write@{CHANNEL}"))? {
        // the channel write-protected (`protectedBy`) or every room of it protected:
        // `room.protected`; otherwise the kernel writes the channel through an unprotected room
        let denied = managed("naming the readers of a channel needs the right to write the channel");
        let view = match system.get(&channel) {
            Ok(v) => v,
            Err(e) if crate::protection::unseen(&e) => return Err(denied),
            Err(e) => return Err(e),
        };
        return Err(crate::protection::or_object_protected(&[caller, system], &view, "write", denied));
    }
    // false for every holder when the caller is an agent a person invited
    if !caller.may_caller(holder, "read")? {
        return Err(not_found(holder));
    }
    // the seat `recipients` and its former name `readers`, whose holders the update moves over
    // (one it has not moved yet, in a room protected during the update, still reads through it)
    let mut recipients = holders_of(system, room, SEAT_RECIPIENTS)?;
    let mut former = holders_of(system, room, SEAT_READERS)?;
    let seated = recipients.iter().any(|h| h == holder);
    let formerly = former.iter().any(|h| h == holder);
    // a holder still on the former seat whom the kernel would not seat at the new one, as far as
    // `system` sees it (a seat group, a holder it cannot read, an invited agent's account):
    // seating it would be refused (`seat.holder_invalid`), where up to 0.8.0-alpha.4 seating a
    // holder already seated wrote nothing. It reads on through the former seat: nothing is
    // written, the answer is as for a holder seated already. `system` does not read the part
    // `base:Account`, so a deactivated account is not seen here: it gets the kernel's refusal and
    // stays on the former seat (least privilege: the operation acts as `system` only)
    if add && !seated && formerly && fit(system, system, holder)?.is_err() {
        return answer(caller, &channel, recipients, former);
    }
    let mut ops = vec![];
    if add && !seated {
        ops.push(json!({ "op": "seat", "room": room, "seat": SEAT_RECIPIENTS, "holder": holder }));
        recipients.push(holder.to_string());
    }
    if !add && seated {
        ops.push(json!({ "op": "unseat", "room": room, "seat": SEAT_RECIPIENTS, "holder": holder }));
        recipients.retain(|h| h != holder);
    }
    // seated at the new seat, or taken off: the former seat goes in the same order
    if formerly {
        ops.push(json!({ "op": "unseat", "room": room, "seat": SEAT_READERS, "holder": holder }));
        former.retain(|h| h != holder);
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    answer(caller, &channel, recipients, former)
}

/// The answer of `setChannelReaders`: the holders of both seats the caller may read, and how many
/// hold them in all.
fn answer(caller: &dyn Host, channel: &str, mut recipients: Vec<String>, former: Vec<String>) -> Result<Value, String> {
    for h in former {
        if !recipients.contains(&h) {
            recipients.push(h);
        }
    }
    // the holders the caller may read, and how many hold the seat in all
    let total = recipients.len();
    let mut shown = vec![];
    for h in recipients {
        if caller.may_caller(&h, "read")? {
            shown.push(h);
        }
    }
    // `readers` and `readerCount`: the former names of `recipients` and `recipientCount`
    // (deprecated)
    Ok(
        json!({ "channel": channel, "seat": SEAT_RECIPIENTS, "recipients": shown, "recipientCount": total, "readers": shown, "readerCount": total }),
    )
}

fn managed(why: &str) -> String {
    error(
        "dms.channel_managed",
        "the readers of a channel are set by a channel admin through the module",
        json!({ "what": "channelReaders", "hint": why }),
    )
}

// ---------------------------------------------------------------------------------------------
// The readers of earlier versions become holders of the seat (upgrade hook `upgradeChannels`)

/// The kernel's assignment type.
pub const ASSIGNMENT: &str = "base:Assignment";
/// The kernel's part of every account: `login`, `email`, `deactivated`.
pub const ACCOUNT: &str = "base:Account";
/// The `origin` the kernel gives assignments made by the module's code.
pub const ORIGIN: &str = "module:dms";
/// The profile of a channel's readers up to 0.7 (deprecated since 0.8.0): one assignment per
/// reader at the channel's room, made by the module from `channelReaders`.
pub const CHANNEL_READER: &str = "dms:channelReader";
/// The profile of a scan source's readers before 0.7.0-alpha.3 (deprecated, without rights since
/// 0.7.0-alpha.12); up to 0.7 `upgradeStock` replaced its assignments by [`CHANNEL_READER`].
pub const SOURCE_READER: &str = "dms:sourceReader";
/// The profile that reads documents, images, scan sources and binders at the room of its
/// assignment: what an assignment of [`SOURCE_READER`] outside a channel's room becomes on an
/// update from before 0.7.0-alpha.12 ([`former_assignments`]).
pub const READER: &str = "dms:reader";
/// The query over the assignments of both former reader profiles (`profile` is an indexed
/// attribute of `base:Assignment`).
pub const WHERE_READER_ASSIGNMENTS: &str = "profile in ('dms:channelReader', 'dms:sourceReader', 'dms:einvoiceReader')";
/// The profile of the drones that read e-invoices up to 0.8.0 (deprecated since 0.8.0, converted
/// since 0.8.0-alpha.5): at a channel's room with the kind its holder takes the seat
/// `einvoiceProcessor`, elsewhere it gets [`READS_EINVOICES`] at the same room.
pub const EINVOICE_READER: &str = "dms:einvoiceReader";
/// The profile of the seat `einvoiceProcessor`, also assigned directly.
pub const READS_EINVOICES: &str = "dms:readsEInvoices";
/// How many ids of kept holders and assignments the answer names at most.
pub const MAX_KEPT_IDS: usize = 50;

/// Why a former reader does not take the seat: the kernel would refuse the seat (and with it the
/// whole section of the upgrade); the module leaves it, with its former assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// The carrier `system` does not read it (gone, or hidden from the module).
    Unreadable,
    /// Neither an account nor a group.
    NoCarrier,
    /// A deactivated account (`base:Account.deactivated`): the kernel refuses it at a seat
    /// (`seat.holder_invalid`, reason `deactivated`, kernel 0.13.0-beta.6 on; earlier kernels
    /// seated it). The module checks it itself, so the refusal never fails a section.
    Inactive,
    /// The account of an agent a person invited (a delegated account): the kernel refuses it at a
    /// seat (`seat.holder_invalid`, reason `delegated`).
    Invited,
    /// A seat group of the kernel's (`base:Group.seat`): a seat group holds no other seat.
    SeatGroup,
    /// The seat order went through, but the seat's holders, read again after it, do not name the
    /// holder: its assignment is not ended.
    NotSeated,
    /// The account of another module's agent or drone (`origin` set): the kernel refuses a grant to
    /// it (`grant.agent_reserved`), so a source reader it holds is not converted.
    ModuleAgent,
    /// A group at a seat for accounts only (`einvoiceProcessor`): the kernel refuses it
    /// (`seat.holder_invalid`, reason `assign`).
    Group,
    /// A holder whose kind the carrier cannot establish: a group whose part `base:Group` (which
    /// tells a seat group, `seat`) it does not read, or an agent account whose part
    /// `base:AgentAccount` (`sponsor`, `origin`: an invited agent's) it does not read. Never
    /// seated or given an assignment: the kernel might refuse it, and a refusal takes back the
    /// whole order (in the upgrade hook: the whole hook).
    UnknownKind,
}

/// What the upgrade hook did with the readers of earlier versions.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Former {
    /// Holders seated at the seat `recipients` (each once per room).
    pub seated: u64,
    /// Former readers that held the seat already.
    pub present: u64,
    /// Assignments of the former profiles ended, each after its holder was seated.
    pub ended: u64,
    /// Assignments of the former profiles left for another reason than their holder (see
    /// [`former_assignments`]).
    pub left: u64,
    /// Former readers (a link, an entry of a former list, or an assignment's holder) that do not
    /// take the seat, by reason: `unreadable`, `noCarrier`, `inactive`, `invited`, `seatGroup`,
    /// `notSeated`.
    /// Their assignments stay.
    pub kept: std::collections::BTreeMap<String, u64>,
    /// The first [`MAX_KEPT_IDS`] holders kept, each once.
    pub kept_holders: Vec<String>,
    /// The first [`MAX_KEPT_IDS`] assignments kept because of their holder.
    pub kept_assignments: Vec<String>,
    /// Readers named by a link at `channelReaders` or in the former list of a scan source that
    /// hold no reader assignment of their own at the channel's room ([`reads_in_0_7`]; they may
    /// read through a group): the link alone does not seat them.
    pub named: u64,
    /// The first [`MAX_KEPT_IDS`] of them, each once.
    pub named_holders: Vec<String>,
    /// Assignments of `dms:sourceReader` outside a channel's room (the root, the module room, any
    /// other room) ended after an assignment of `dms:reader` of the same holder at the same room was
    /// made (or was there): on an update from before 0.7.0-alpha.12 only.
    pub converted: u64,
    /// The first [`MAX_KEPT_IDS`] of them (the ended assignments).
    pub converted_assignments: Vec<String>,
    /// Assignments the update would convert that lie in a protected room (the kernel keeps
    /// assignments and seats there as they are): passed over, and caught up by `upgradeStock`
    /// once the protection is lifted (see [`Deferred`]).
    pub protected: u64,
    /// Of those, assignments of `dms:sourceReader` that could not be recorded for the catch-up
    /// (the work room is protected as well, or missing): they stay as they are, for an
    /// administrator.
    pub protected_unrecorded: u64,
    /// Assignments the update would convert at the room of a channel the module made that has no
    /// kind yet (the update passed it over for a protection): left until the room gets its kind
    /// at the next activation or update, or from `upgradeStock` with `roomKindLater` (since
    /// 0.8.0-alpha.4; `roomKindLater` since 0.8.0-alpha.7).
    pub waiting: u64,
    /// Marks of the update ([`Deferred`]) that were due to go but stay, because live references
    /// point at them or they could not be proven free ([`crate::blocked::guard`]).
    pub marks_referenced: u64,
}

/// The assignments of the readers phase that a protection stands in the way of (see
/// [`crate::channel::upgrade_channels`]).
///
/// What the phase converts follows from the state alone, with one exception: an assignment of
/// `dms:sourceReader` is converted only on an update from a version before 0.7.0-alpha.12
/// (`sources`), which no later run can tell. Such an assignment in a protected room is recorded as
/// a mark of its own ([`DEFERRED_STEP`]); a run of `upgradeStock` converts it once the protection
/// is lifted and deletes the mark. Every other assignment passed over needs no record: the next
/// run finds it as before.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Deferred {
    /// Assignments with such a mark: converted as on an update from before 0.7.0-alpha.12.
    pub marked: std::collections::HashSet<String>,
    /// Their marks: assignment → mark ([`deferred_marks_among`]).
    pub marks: std::collections::HashMap<String, String>,
    /// The rooms of scan sources not yet channels ([`pending_source_rooms`]), read once they are
    /// needed and kept for the caller's next page.
    pub source_rooms: Option<std::collections::HashSet<String>>,
    /// Whether to record the assignments of `dms:sourceReader` passed over (the hook) or not (the
    /// catch-up in `upgradeStock`, which keeps their marks).
    pub record: bool,
    /// The assignments passed over in this section that are to be marked.
    pub new: Vec<String>,
    /// Marked assignments converted, or found gone, in this section: their marks go.
    pub settled: Vec<String>,
}

/// The `step` of the mark (`dms:UpgradeFailure`, in the work room) of an assignment of
/// `dms:sourceReader` the update passed over in a protected room ([`Deferred`]).
pub const DEFERRED_STEP: &str = "upgradeChannels";

impl Unfit {
    fn key(self) -> &'static str {
        match self {
            Unfit::Unreadable => "unreadable",
            Unfit::NoCarrier => "noCarrier",
            Unfit::Inactive => "inactive",
            Unfit::Invited => "invited",
            Unfit::SeatGroup => "seatGroup",
            Unfit::NotSeated => "notSeated",
            Unfit::ModuleAgent => "moduleAgent",
            Unfit::Group => "group",
            Unfit::UnknownKind => "unknownKind",
        }
    }
}

impl Former {
    pub fn to_json(&self) -> Value {
        let mut out = json!({ "seated": self.seated, "present": self.present, "ended": self.ended, "left": self.left,
                "kept": self.kept, "keptHolders": self.kept_holders, "keptAssignments": self.kept_assignments,
                "named": self.named, "namedHolders": self.named_holders,
                "converted": self.converted, "convertedAssignments": self.converted_assignments });
        // named only when a protection stood in the way (since 0.8.0-alpha.4)
        if self.protected > 0 {
            out["protected"] = json!(self.protected);
        }
        if self.protected_unrecorded > 0 {
            out["protectedUnrecorded"] = json!(self.protected_unrecorded);
        }
        if self.waiting > 0 {
            out["waitingForKind"] = json!(self.waiting);
        }
        if self.marks_referenced > 0 {
            out["marksReferenced"] = json!(self.marks_referenced);
        }
        out
    }
    /// The counts of [`Former::to_json`] without the ids of accounts and assignments.
    pub fn counts_json(&self) -> Value {
        let mut out = self.to_json();
        if let Some(o) = out.as_object_mut() {
            o.retain(|k, _| !k.ends_with("Holders") && !k.ends_with("Assignments"));
        }
        out
    }
    pub fn from_json(v: &Value) -> Former {
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        let ids = |k: &str| -> Vec<String> {
            v.get(k)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        };
        Former {
            seated: n("seated"),
            present: n("present"),
            ended: n("ended"),
            left: n("left"),
            kept: v
                .get("kept")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(k, x)| x.as_u64().map(|x| (k.clone(), x)))
                .collect(),
            kept_holders: ids("keptHolders"),
            kept_assignments: ids("keptAssignments"),
            named: n("named"),
            named_holders: ids("namedHolders"),
            converted: n("converted"),
            converted_assignments: ids("convertedAssignments"),
            protected: n("protected"),
            protected_unrecorded: n("protectedUnrecorded"),
            waiting: n("waitingForKind"),
            marks_referenced: n("marksReferenced"),
        }
    }

    /// Notes a reader named by a link or a former list that holds no reader assignment of its own at the room.
    fn name(&mut self, holder: &str) {
        self.named += 1;
        if self.named_holders.len() < MAX_KEPT_IDS && !self.named_holders.iter().any(|h| h == holder) {
            self.named_holders.push(holder.to_string());
        }
    }

    /// Notes a former reader `holder` that does not take the seat, and its assignment if any.
    fn keep(&mut self, holder: &str, why: Unfit, assignment: Option<&str>) {
        *self.kept.entry(why.key().to_string()).or_default() += 1;
        if self.kept_holders.len() < MAX_KEPT_IDS && !self.kept_holders.iter().any(|h| h == holder) {
            self.kept_holders.push(holder.to_string());
        }
        if let Some(a) = assignment
            && self.kept_assignments.len() < MAX_KEPT_IDS
        {
            self.kept_assignments.push(a.to_string());
        }
    }
}

/// An attribute of any part of `view`.
fn any_attribute<'a>(view: &'a Value, name: &str) -> Option<&'a Value> {
    view.get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find_map(|p| p.get("attributes").and_then(|a| a.get(name)).filter(|x| !x.is_null()))
}

/// Whether `holder`, read as `system`, can hold the seat `recipients`, as the kernel checks a holder
/// at a seat (`check_holder`), before the order: a carrier the module reads, an account or a group;
/// a group no seat group; an account no delegated account (the account of an
/// agent a person invited: an agent account that names its invitation at `delegation`, or one with
/// a `sponsor` and no `origin`, which is how the kernel marks an invited agent; an account a module
/// made has `origin` `module:…`). The seat `recipients` is not `single` and its profile is no profile
/// for accounts, so groups pass. Beyond the kernel's check, an account not deactivated. A read
/// that fails otherwise than with `object.not_found` is an error.
///
/// `deactivated` lies in the part `base:Account`, which a right on another account type does not
/// cover, and `system` reads no such part; it is read as `accounts` (the carrier `readers`, which
/// reads `base:Account`). The kernel refuses a deactivated account at a seat (`seat.holder_invalid`,
/// reason `deactivated`, kernel 0.13.0-beta.6 on; earlier kernels seated it); the module leaves it
/// itself, keeps the holder's assignment and notes it (`inactive`) for an administrator.
pub fn fit(system: &dyn Host, accounts: &dyn Host, holder: &str) -> Result<Result<(), Unfit>, String> {
    let v = match system.get(holder) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(Err(Unfit::Unreadable)),
        Err(e) => return Err(e),
    };
    let types = crate::view::type_names(&v);
    let group = group_view(&v);
    let account = types.iter().any(|t| t.starts_with("base:") && t.ends_with("Account"));
    if !group && !account {
        return Ok(Err(Unfit::NoCarrier));
    }
    if group {
        return Ok(group_kind(&v));
    }
    if !agent_part_read(&v, &types) {
        return Ok(Err(Unfit::UnknownKind));
    }
    if deactivated(accounts, holder)? {
        return Ok(Err(Unfit::Inactive));
    }
    let agent = types.iter().any(|t| t == "base:AgentAccount" || t == "base:DroneAccount");
    let invited = !listed(&v, "delegation").is_empty()
        || (agent && !listed(&v, "sponsor").is_empty() && any_attribute(&v, "origin").and_then(Value::as_str).is_none_or(str::is_empty));
    Ok(if invited { Err(Unfit::Invited) } else { Ok(()) })
}

/// Whether the carrier `readers` may give `holder` an assignment of [`READER`] in the upgrade hook
/// (a refused order aborts the whole hook, on every attempt, so the kernel's refusals are
/// foreseen): a holder the carrier `system` reads that is a group that is no seat group or an
/// account that is neither an invited agent's (`grant.reserved`, reason `delegated`; its old
/// assignment cannot be ended either) nor the agent or drone account of a module
/// (`grant.agent_reserved`). A deactivated account may hold it (an assignment is no seat): it held
/// the old one.
pub fn assignable(system: &dyn Host, holder: &str) -> Result<Result<(), Unfit>, String> {
    let v = match system.get(holder) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(Err(Unfit::Unreadable)),
        Err(e) => return Err(e),
    };
    let types = crate::view::type_names(&v);
    let group = group_view(&v);
    let account = types.iter().any(|t| t.starts_with("base:") && t.ends_with("Account"));
    if !group && !account {
        return Ok(Err(Unfit::NoCarrier));
    }
    if group {
        return Ok(group_kind(&v));
    }
    if !agent_part_read(&v, &types) {
        return Ok(Err(Unfit::UnknownKind));
    }
    let agent = types.iter().any(|t| t == "base:AgentAccount" || t == "base:DroneAccount");
    let origin = any_attribute(&v, "origin").and_then(Value::as_str).unwrap_or("");
    if !listed(&v, "delegation").is_empty() || (agent && !listed(&v, "sponsor").is_empty() && origin.is_empty()) {
        return Ok(Err(Unfit::Invited));
    }
    if !origin.is_empty() {
        return Ok(Err(Unfit::ModuleAgent));
    }
    Ok(Ok(()))
}

/// Whether account `holder` is deactivated, as `accounts` reads its part `base:Account` (an
/// account it cannot read, or whose part it does not see, counts as active).
fn deactivated(accounts: &dyn Host, holder: &str) -> Result<bool, String> {
    let v = match accounts.get(holder) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(false),
        Err(e) => return Err(e),
    };
    Ok(attribute(&v, ACCOUNT, "deactivated").and_then(Value::as_bool) == Some(true))
}

/// The seat operations that seat `holders` at `seat` of `room`, as the carrier `system` (seated:
/// the holders the seat had before, extended with those planned): holders that do not fit
/// ([`fit`]) are kept and noted, holders seated already are counted.
pub fn seat_ops(
    system: &dyn Host,
    accounts: &dyn Host,
    room: &str,
    seat: &str,
    holders: &[String],
    seated: &mut Vec<String>,
    former: &mut Former,
) -> Result<Vec<Value>, String> {
    let mut ops = vec![];
    for h in holders {
        if seated.contains(h) {
            former.present += 1;
            continue;
        }
        if let Err(why) = fit(system, accounts, h)? {
            former.keep(h, why, None);
            continue;
        }
        ops.push(json!({ "op": "seat", "room": room, "seat": seat, "holder": h }));
        seated.push(h.clone());
        former.seated += 1;
    }
    Ok(ops)
}

/// The former list `readers` of a scan source of an earlier version that is not frozen (`view`, the
/// channel `id`), each reader once; empty for any other channel.
pub fn former_list(system: &dyn Host, id: &str, view: &Value) -> Result<Vec<String>, String> {
    if !crate::view::has_type(view, crate::SCAN_SOURCE) || crate::view::is_frozen(view) {
        return Ok(vec![]);
    }
    let mut list = crate::view::all_ends(system, id, view, crate::END_READERS)?;
    let mut seen = std::collections::HashSet::new();
    list.retain(|r| seen.insert(r.clone()));
    Ok(list)
}

/// The readers the channel `id` named (its `view`, read before its room got the kind): the accounts
/// and groups `channelReaders` linked up to 0.7 and the former list ([`former_list`]); each once.
/// The view must be read before the room gets its kind: the kernel then writes `channelReaders`
/// from the seat's holders (none yet) and ends the links of earlier versions.
pub fn named_readers(system: &dyn Host, id: &str, view: &Value, list: &[String]) -> Result<Vec<String>, String> {
    let mut named = crate::view::all_ends(system, id, view, crate::END_CHANNEL_READERS)?;
    named.extend(list.iter().cloned());
    let mut seen = std::collections::HashSet::new();
    named.retain(|r| seen.insert(r.clone()));
    Ok(named)
}

/// Whether an assignment (its view `v`) made its holder read at its room under 0.7 and is one the
/// update converts: made by the module (`origin` `module:dms`) or by a person (no `origin`; one of
/// another origin, the copy of an invited agent or a rule, only its person, a tenant
/// administrator or the kernel may end), of `dms:channelReader`, or, when `sources` (an update
/// from a version before 0.7.0-alpha.12), of `dms:sourceReader`: up to 0.7.0-alpha.11 that profile
/// granted reading to every holder, since then it has no rights, so its holders do not read
/// through it and are not converted.
pub fn converts_profile(v: &Value, sources: bool) -> bool {
    let profile = attribute(v, ASSIGNMENT, "profile").and_then(Value::as_str).unwrap_or("");
    let origin = attribute(v, ASSIGNMENT, "origin").and_then(Value::as_str).unwrap_or("");
    (origin.is_empty() || origin == ORIGIN) && (profile == CHANNEL_READER || (sources && profile == SOURCE_READER))
}

/// Whether `holder` holds a reader assignment of its own at the channel's `room`: one of the kind
/// [`converts_profile`] accepts, read as the carrier `readers` at the holder's end `assignments`.
/// A link at `channelReaders` or an entry of a former list alone granted nothing.
pub fn reads_in_0_7(readers: &dyn Host, holder: &str, room: &str, sources: bool) -> Result<bool, String> {
    let v = match readers.get(holder) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(false),
        Err(e) => return Err(e),
    };
    for a in crate::view::all_ends(readers, holder, &v, END_ASSIGNMENTS)? {
        let Ok(av) = readers.get(&a) else { continue };
        if converts_profile(&av, sources) && crate::view::rooms_of(&av).iter().any(|r| r == room) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// [`note_named`] for `upgradeStock`, which does not know the version the update came from: a
/// holder of an assignment of `dms:sourceReader` at the room that the update marked for conversion
/// ([`deferred_marks_among`], read as `system`) is not named, as the hook, which converts such
/// assignments on an update from before 0.7.0-alpha.12, does not name it either.
pub fn note_named_deferred(system: &dyn Host, readers: &dyn Host, room: &str, named: &[String], former: &mut Former) -> Result<(), String> {
    for h in named {
        if reads_in_0_7(readers, h, room, false)? {
            continue;
        }
        let sources = source_assignments_at(readers, h, room)?;
        if !sources.is_empty() && !deferred_marks_among(system, &sources)?.is_empty() {
            continue;
        }
        former.name(h);
    }
    Ok(())
}

/// The assignments of `dms:sourceReader` of `holder` at `room` that an update from before
/// 0.7.0-alpha.12 converts ([`converts_profile`]), read as the carrier `readers`.
fn source_assignments_at(readers: &dyn Host, holder: &str, room: &str) -> Result<Vec<String>, String> {
    let v = match readers.get(holder) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(vec![]),
        Err(e) => return Err(e),
    };
    let mut out = vec![];
    for a in crate::view::all_ends(readers, holder, &v, END_ASSIGNMENTS)? {
        let Ok(av) = readers.get(&a) else { continue };
        if converts_profile(&av, true) && !converts_profile(&av, false) && crate::view::rooms_of(&av).iter().any(|r| r == room) {
            out.push(a);
        }
    }
    Ok(out)
}

/// The reverse end of `base:Assignment.holder` at a carrier.
pub const END_ASSIGNMENTS: &str = "assignments";

/// Notes the readers `named` at the channel's `room` that hold no reader assignment of their own at
/// the room ([`reads_in_0_7`]; a group they belong to may hold one): the link or list entry alone
/// does not seat them; the answer names them for an administrator.
pub fn note_named(readers: &dyn Host, room: &str, named: &[String], sources: bool, former: &mut Former) -> Result<(), String> {
    for h in named {
        if !reads_in_0_7(readers, h, room, sources)? {
            former.name(h);
        }
    }
    Ok(())
}

/// A section of the readers phase of `upgradeChannels`: the assignments of `dms:channelReader` and
/// `dms:sourceReader` ([`WHERE_READER_ASSIGNMENTS`], read as the carrier `readers`,
/// which reads and ends assignments) after `after`, one page. An assignment is converted when
///
/// - it is a `dms:channelReader` the module made (`origin` `module:dms`) or a person did (no
///   `origin`), or, when `sources`, a `dms:sourceReader` made so ([`converts_profile`]): one of
///   another origin (the copy of an invited agent, a rule) only its person, a tenant
///   administrator or the kernel may end; a `dms:sourceReader` has granted no reading since
///   0.7.0-alpha.12;
/// - it is not frozen, has no `profileRooms` and exactly one room;
/// - that room has the kind `dms:channel` (only the module's carrier sets it, so it is the room of
///   a channel the module made) and is not frozen;
/// - its holder fits the seat ([`fit`]); one that does not is kept with its assignment and noted
///   by reason (`kept`, `keptHolders`, `keptAssignments`).
///
/// Then its holder is seated at the seat `recipients` of that room (unless it holds it already), in
/// one order of the carrier `system` for the whole page; the seats' holders are read again after
/// it, and only the assignments of holders the seat now names end, in one order of the carrier
/// `readers`: a reader holds the seat before its former assignment ends, so it never loses access
/// in between. A holder the seat does not name after the order is kept (`notSeated`). Any other assignment is left and
/// counted (`left`) for an administrator. An order the kernel refuses aborts the whole section,
/// so the checks come before it. Converted assignments are gone, so a later run passes
/// over them: the phase is safe to run again. Returns the cursor of the next page; when `late`
/// says the section's time is up after an assignment, the page stops there and the cursor is
/// that assignment.
///
/// An assignment it would convert whose room is protected (asked as `system`, then as `readers`)
/// is passed over and counted (`protected`); see [`Deferred`] for what is recorded of it. An
/// assignment in `deferred.marked` is converted as when `sources` is set.
#[allow(clippy::too_many_arguments)]
pub fn former_assignments(
    system: &dyn Host,
    readers: &dyn Host,
    after: Option<&str>,
    limit: u32,
    late: &dyn Fn() -> bool,
    sources: bool,
    former: &mut Former,
    deferred: &mut Deferred,
) -> Result<Option<String>, String> {
    let mut q = json!({ "where": WHERE_READER_ASSIGNMENTS, "limit": limit });
    if let Some(a) = after {
        q["after"] = json!(a);
    }
    let page = readers.query(ASSIGNMENT, &q)?;
    let ids: Vec<String> = page
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.get("id").and_then(Value::as_str).map(String::from))
        .collect();
    if ids.is_empty() {
        return Ok(page.get("next").and_then(Value::as_str).map(String::from));
    }
    let found = deferred_marks_among(system, &ids)?;
    deferred.marked.extend(found.keys().cloned());
    deferred.marks.extend(found);
    let stopped = former_page(system, readers, &ids, late, sources, former, deferred)?;
    Ok(stopped.or_else(|| page.get("next").and_then(Value::as_str).map(String::from)))
}

/// The assignments `ids` of one page of [`former_assignments`] (the step `catchUpReaders` of
/// `upgradeStock` hands them one by one); `Some(id)` when `late` stopped the page after `id`.
pub fn former_page(
    system: &dyn Host,
    readers: &dyn Host,
    ids: &[String],
    late: &dyn Fn() -> bool,
    sources: bool,
    former: &mut Former,
    deferred: &mut Deferred,
) -> Result<Option<String>, String> {
    // the module room, read once an assignment asks for it
    let mut module: Option<String> = None;
    // per room: whether it is protected, asked once
    let mut protection: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    // per room: whether it takes seats (a channel's room with the kind)
    let mut rooms: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
    // per room and seat: its holders as planned so far
    let mut holders: std::collections::HashMap<(String, &'static str), Vec<String>> = std::collections::HashMap::new();
    // the rooms that are no channel's, readable and not frozen: where a source reader becomes a
    // reader, and a former e-invoice reader holds `dms:readsEInvoices` directly
    let mut plain: std::collections::HashSet<String> = std::collections::HashSet::new();
    // the rooms of channels the module made that have no kind yet: neither of the above
    let mut waiting: std::collections::HashSet<String> = std::collections::HashSet::new();
    // the assignments to convert into a direct one: assignment, room, holder, new profile
    let mut convert: Vec<(String, String, String, &'static str)> = vec![];
    let (mut seats, mut ends) = (vec![], vec![]);
    // the holders this page seats, by room and seat
    let mut newly: Vec<(String, &'static str, String)> = vec![];
    let mut stopped: Option<String> = None;
    for (i, id) in ids.iter().enumerate() {
        if i > 0 && late() {
            stopped = Some(ids[i - 1].clone());
            break;
        }
        let Ok(v) = readers.get(id) else { continue };
        let profile = attribute(&v, ASSIGNMENT, "profile").and_then(Value::as_str).unwrap_or("");
        if profile != CHANNEL_READER && profile != SOURCE_READER && profile != EINVOICE_READER {
            continue;
        }
        let einvoice = profile == EINVOICE_READER;
        let profile_rooms = attribute(&v, ASSIGNMENT, "profileRooms").and_then(Value::as_bool).unwrap_or(false);
        // exactly one room: an assignment at several rooms is left for an administrator
        let all_rooms = crate::view::rooms_of(&v);
        let room = (all_rooms.len() == 1).then(|| all_rooms[0].clone());
        let holder = listed(&v, "holder").into_iter().next();
        let (Some(room), Some(holder)) = (room, holder) else {
            former.left += 1;
            continue;
        };
        let marked = deferred.marked.contains(id);
        let converts = if einvoice {
            converts_einvoice(&v)
        } else {
            converts_profile(&v, sources || marked)
        };
        if !converts || profile_rooms || crate::view::is_frozen(&v) {
            former.left += 1;
            continue;
        }
        // the kernel keeps assignments and seats in a protected room as they are: passed over,
        // the hook never fails on it (see [`Deferred`])
        if !protection.contains_key(&room) {
            let p = crate::protection::protected_by(&[system, readers], &room)?.is_some();
            protection.insert(room.clone(), p);
        }
        if protection.get(&room) == Some(&true) {
            former.protected += 1;
            if deferred.record && !marked && profile == SOURCE_READER {
                deferred.new.push(id.clone());
            }
            continue;
        }
        if !rooms.contains_key(&room) {
            if module.is_none() {
                module = Some(module_room(system)?);
            }
            let module = module.as_deref().unwrap_or_default();
            // a channel the module made ([`crate::channel::is_dms_room`]) whose room has the kind:
            // only such a room has the seats
            let (takes, other, kindless) = match system.get(&room) {
                Ok(rv) => {
                    let kind = attribute(&rv, crate::ROOM, "kind")
                        .and_then(Value::as_str)
                        .filter(|k| !k.is_empty());
                    let channel = room != module && kind == Some(crate::KIND_CHANNEL);
                    let open = !crate::view::is_frozen(&rv);
                    // the room of a channel the module made that has no kind yet: the update
                    // passed it over (a protection stood in the way) and gives it its kind at the
                    // next activation or update; until then it has no seat, and it is no plain
                    // room either: a source reader there waits for the seat instead of becoming
                    // a reader of the whole room
                    let kindless = open
                        && kind.is_none()
                        && room != module
                        && !channels_at(system, &room, &rv).is_empty()
                        && is_dms_room(system, &room);
                    (open && channel, open && !channel && !kindless, kindless)
                }
                Err(e) if crate::is_not_found(&e) => (false, false, false),
                Err(e) => return Err(e),
            };
            // the room of a scan source that is no channel yet (the update passed it over for a
            // protection, or making it a channel failed): it becomes a channel's room, so a
            // source reader there waits too, as at a channel's room without its kind
            let pending = other && {
                if deferred.source_rooms.is_none() {
                    deferred.source_rooms = Some(pending_source_rooms(system)?);
                }
                deferred.source_rooms.as_ref().is_some_and(|r| r.contains(&room))
            };
            let (other, kindless) = (other && !pending, kindless || pending);
            if other {
                plain.insert(room.clone());
            }
            if kindless {
                waiting.insert(room.clone());
            }
            rooms.insert(room.clone(), takes);
        }
        if rooms.get(&room) != Some(&true) {
            // at a channel's room without its kind: left as it is, with its mark (a source reader
            // the update would convert gets one: only the update knows the version it came from)
            if waiting.contains(&room) {
                former.waiting += 1;
                if deferred.record && !marked && profile == SOURCE_READER {
                    deferred.new.push(id.clone());
                }
                continue;
            }
            // a source reader outside a channel's room read there up to 0.7.0-alpha.11 (at the
            // root: every document of the tenant); it becomes a reader at the same room when the
            // kernel would grant its holder the assignment ([`assignable`]; a deactivated account
            // too, as no seat is involved), else it is kept with the reason. A former e-invoice
            // reader outside a channel's room (the root, the module room, an adopted channel's
            // room) gets `dms:readsEInvoices` at the same room, the same rights
            if (profile == SOURCE_READER || einvoice) && plain.contains(&room) {
                // handled now: a mark it has goes (one left for another reason, such as a
                // channel's room still without its kind, above, keeps it)
                if marked {
                    deferred.settled.push(id.clone());
                }
                let target = if einvoice { READS_EINVOICES } else { READER };
                match assignable(system, &holder)? {
                    Ok(()) => convert.push((id.clone(), room, holder, target)),
                    // the kernel would refuse the assignment (and with it the hook): kept, with
                    // its reason, for an administrator
                    Err(why) => former.keep(&holder, why, Some(id)),
                }
            } else {
                former.left += 1;
            }
            continue;
        }
        if marked {
            deferred.settled.push(id.clone());
        }
        // the seat of the profile: e-invoice readers at `einvoiceProcessor` (accounts only), the
        // others at `recipients`
        let seat = if einvoice { SEAT_EINVOICE_PROCESSOR } else { SEAT_RECIPIENTS };
        let key = (room.clone(), seat);
        if !holders.contains_key(&key) {
            holders.insert(key.clone(), holders_of(system, &room, seat)?);
        }
        let seated = holders.get_mut(&key).expect("read above");
        if !seated.contains(&holder) {
            let why = match fit(system, readers, &holder)? {
                Ok(()) if einvoice && is_group(system, &holder)? => Err(Unfit::Group),
                other => other,
            };
            if let Err(why) = why {
                former.keep(&holder, why, Some(id));
                continue;
            }
        }
        let planned = seat_ops(system, readers, &room, seat, std::slice::from_ref(&holder), seated, former)?;
        if !planned.is_empty() {
            newly.push((room.clone(), seat, holder.clone()));
        }
        seats.extend(planned);
        ends.push((id.clone(), room, seat, holder));
    }
    if !seats.is_empty() {
        system.order(&Value::Array(seats))?;
    }
    // the seats' holders after the order: only an assignment whose holder the seat names ends
    let mut now: std::collections::HashMap<(String, &'static str), Vec<String>> = std::collections::HashMap::new();
    for (room, seat, _) in &newly {
        let key = (room.clone(), *seat);
        if !now.contains_key(&key) {
            now.insert(key.clone(), holders_of(system, room, seat)?);
        }
    }
    let holds =
        |room: &str, seat: &'static str, holder: &str| now.get(&(room.to_string(), seat)).is_none_or(|h| h.iter().any(|x| x == holder));
    for (room, seat, holder) in &newly {
        if !holds(room, seat, holder) {
            former.seated = former.seated.saturating_sub(1);
        }
    }
    let mut end_ops = vec![];
    // each new assignment in an order of its own (the kernel's rule for assignments), before the
    // old one ends, so that its holder never loses access in between; one the holder holds
    // already at the room is not made twice
    let mut made: Vec<(String, String, &'static str)> = vec![];
    for (id, room, holder, target) in &convert {
        if !made.iter().any(|(r, h, t)| r == room && h == holder && t == target) && !holds_profile(readers, holder, room, target)? {
            let local = crate::local_ref(readers, "dms-reader", &[id]);
            readers.order(&json!([
                { "op": "create", "ref": local, "room": room, "types": { "base:Assignment": { "profile": target } } },
                { "op": "link", "reference": "base:Assignment.holder", "from": local, "to": holder },
            ]))?;
        }
        made.push((room.clone(), holder.clone(), target));
        end_ops.push(json!({ "op": "delete", "id": id }));
        former.converted += 1;
        if former.converted_assignments.len() < MAX_KEPT_IDS {
            former.converted_assignments.push(id.clone());
        }
    }
    for (id, room, seat, holder) in &ends {
        if holds(room, seat, holder) {
            end_ops.push(json!({ "op": "delete", "id": id }));
            former.ended += 1;
        } else {
            former.keep(holder, Unfit::NotSeated, Some(id));
        }
    }
    if !end_ops.is_empty() {
        readers.order(&Value::Array(end_ops))?;
    }
    Ok(stopped)
}

/// Whether an assignment of `dms:einvoiceReader` (its view `v`) is one the update converts: made
/// by a person or by the module (no `origin`, or `module:dms`; the copy of an invited agent or a
/// rule only its person, a tenant administrator or the kernel may end) and without a `mask` (a
/// seat or a new assignment would give more than a masked one).
fn converts_einvoice(v: &Value) -> bool {
    let origin = attribute(v, ASSIGNMENT, "origin").and_then(Value::as_str).unwrap_or("");
    let mask = attribute(v, ASSIGNMENT, "mask").and_then(Value::as_str).unwrap_or("");
    (origin.is_empty() || origin == ORIGIN) && mask.is_empty()
}

/// Whether a group (its view `v`) may hold a seat or an assignment: not a seat group (its part
/// `base:Group` names a seat, `seat`). The kernel marks a seat group only there, so a group whose
/// part `base:Group` the carrier does not read is of unknown kind: a right on `base:Carrier`, the
/// supertype, shows the object as a group but not that part (`types` names `base:Group`, `parts`
/// lacks it).
fn group_kind(v: &Value) -> Result<(), Unfit> {
    let Some(part) = v
        .get("parts")
        .and_then(Value::as_array)
        .and_then(|p| p.iter().find(|x| x.get("type").and_then(Value::as_str) == Some("base:Group")))
    else {
        return Err(Unfit::UnknownKind);
    };
    let seat = part
        .get("attributes")
        .and_then(|a| a.get("seat"))
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty());
    if seat { Err(Unfit::SeatGroup) } else { Ok(()) }
}

/// Whether the part `base:AgentAccount` of an agent or drone account (`types` of its view `v`) is
/// read, where `sponsor` and `origin` tell an invited agent's account; an account of another kind
/// needs no such part.
fn agent_part_read(v: &Value, types: &[String]) -> bool {
    let agent = types.iter().any(|t| t == "base:AgentAccount" || t == "base:DroneAccount");
    !agent
        || v.get("parts")
            .and_then(Value::as_array)
            .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some("base:AgentAccount")))
}

/// Whether the view `v` is of a group: it carries `base:Group` or a subtype of it (the kernel then
/// lists the supertype's part `base:Group` in `parts`), as the kernel tells a group holder from an
/// account.
fn group_view(v: &Value) -> bool {
    crate::view::has_type(v, "base:Group")
        || v.get("parts")
            .and_then(Value::as_array)
            .is_some_and(|p| p.iter().any(|x| x.get("type").and_then(Value::as_str) == Some("base:Group")))
}

/// Whether `holder`, read as `system`, is a group (the seat `einvoiceProcessor` takes accounts
/// only: the kernel refuses a group there, `seat.holder_invalid` with reason `assign`).
fn is_group(system: &dyn Host, holder: &str) -> Result<bool, String> {
    match system.get(holder) {
        Ok(v) => Ok(group_view(&v)),
        Err(e) if crate::is_not_found(&e) => Ok(false),
        Err(e) => Err(e),
    }
}

/// Whether `holder` holds an assignment of `profile` at `room` made by the module or by a person
/// (not frozen, that room alone, no `profileRooms`, no mask), read as the carrier `readers` at the
/// holder's end `assignments`; a holder the carrier does not read holds none it knows of.
fn holds_profile(readers: &dyn Host, holder: &str, room: &str, profile: &str) -> Result<bool, String> {
    let v = match readers.get(holder) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(false),
        Err(e) => return Err(e),
    };
    for a in crate::view::all_ends(readers, holder, &v, END_ASSIGNMENTS)? {
        let Ok(av) = readers.get(&a) else { continue };
        let origin = attribute(&av, ASSIGNMENT, "origin").and_then(Value::as_str).unwrap_or("");
        // made by the module or by a person: one of a rule or an invited agent's copy may end
        // without the module
        if attribute(&av, ASSIGNMENT, "profile").and_then(Value::as_str) == Some(profile)
            && (origin.is_empty() || origin == ORIGIN)
            && !attribute(&av, ASSIGNMENT, "profileRooms").and_then(Value::as_bool).unwrap_or(false)
            && attribute(&av, ASSIGNMENT, "mask").and_then(Value::as_str).is_none_or(str::is_empty)
            && !crate::view::is_frozen(&av)
            && crate::view::rooms_of(&av) == [room.to_string()]
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What moving the holders of the renamed seats did ([`move_seats`], since 0.8.0-alpha.5).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SeatMoves {
    /// Holders moved from a former seat to its new one (seated there first, in the same order).
    pub moved: u64,
    /// Holders left at the former seat, by reason ([`Unfit`]): they keep reading through it.
    pub kept: std::collections::BTreeMap<String, u64>,
    /// Channel rooms passed over because they are protected: moved by `upgradeStock` once the
    /// protection is lifted (step `catchUpSeats`).
    pub protected: u64,
}

impl SeatMoves {
    pub fn to_json(&self) -> Value {
        json!({ "moved": self.moved, "kept": self.kept, "protected": self.protected })
    }
    pub fn from_json(v: &Value) -> SeatMoves {
        SeatMoves {
            moved: v.get("moved").and_then(Value::as_u64).unwrap_or(0),
            kept: v
                .get("kept")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(k, x)| x.as_u64().map(|x| (k.clone(), x)))
                .collect(),
            protected: v.get("protected").and_then(Value::as_u64).unwrap_or(0),
        }
    }
    /// Whether anything was moved or is still to move.
    pub fn is_empty(&self) -> bool {
        *self == SeatMoves::default()
    }
}

/// Moves the holders of the seats renamed in 0.8.0-alpha.5 ([`crate::RENAMED_SEATS`]: `readers`
/// to `recipients`, `einvoice` to `einvoiceProcessor`) at the channel room `room` (kind
/// `dms:channel`), as the carrier `system`, in one order: each holder is seated at the new seat
/// and unseated from the former one in the same order, so it never loses reading; one seated at
/// both already only leaves the former. A holder the kernel would not seat ([`fit`]; a group at
/// `einvoiceProcessor`, which takes accounts only) stays at the former seat, which the module keeps
/// declared, and reads on through it (counted in `kept`). A protected room is passed over
/// (`protected`): the kernel refuses every change of seating there, and a refusal would take back
/// the whole order. `accounts` reads whether an account is deactivated.
///
/// The kernel moves no seat itself and lets nobody but itself end a seat group: the module keeps
/// the former seats declared (deprecated) so that they can still be unseated, and seats nobody
/// there. No assignment moves: seating is a membership of the kernel's seat group, which holds
/// the seat's profile, so `assignment-move` has nothing to do here.
pub fn move_seats(system: &dyn Host, accounts: &dyn Host, room: &str, moves: &mut SeatMoves) -> Result<(), String> {
    let mut plan: Vec<(&str, &str, Vec<String>)> = vec![];
    for (old, new) in crate::RENAMED_SEATS {
        let former = holders_of(system, room, old)?;
        if !former.is_empty() {
            plan.push((old, new, former));
        }
    }
    if plan.is_empty() {
        return Ok(());
    }
    if crate::protection::protected_by(&[system, accounts], room)?.is_some() {
        moves.protected += 1;
        return Ok(());
    }
    let mut ops = vec![];
    let mut moved = 0;
    for (old, new, former) in plan {
        let current = holders_of(system, room, new)?;
        for h in former {
            if !current.contains(&h) {
                let why = match fit(system, accounts, &h)? {
                    Ok(()) if new == SEAT_EINVOICE_PROCESSOR && is_group(system, &h)? => Err(Unfit::Group),
                    other => other,
                };
                if let Err(why) = why {
                    *moves.kept.entry(why.key().to_string()).or_default() += 1;
                    continue;
                }
                ops.push(json!({ "op": "seat", "room": room, "seat": new, "holder": h }));
            }
            ops.push(json!({ "op": "unseat", "room": room, "seat": old, "holder": h }));
            moved += 1;
        }
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    moves.moved += moved;
    Ok(())
}

/// At most this many assignments at a room [`module_assignments_at`] reads (one page of the kernel).
pub const ROOM_ASSIGNMENTS: u32 = 500;

/// The module's own assignments of `dms:channelReader` and `dms:sourceReader` (origin
/// `module:dms`) at `room` that are not frozen, read as the carrier `readers`: what the upgrade
/// kept for a holder that did not fit the seat. `deleteChannel` ends them before the room. Read
/// with the query key `room` (kernel feature `query-room`), which reads the room's placements
/// only, in one page of at most [`ROOM_ASSIGNMENTS`]: any beyond it end with the room, as every
/// assignment at a deleted room does.
pub fn module_assignments_at(readers: &dyn Host, room: &str) -> Result<Vec<String>, String> {
    let page = readers.query(ASSIGNMENT, &json!({ "room": room, "references": true, "limit": ROOM_ASSIGNMENTS }))?;
    let mut out = vec![];
    for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = v.get("id").and_then(Value::as_str) else { continue };
        let Ok(v) = readers.get(id) else { continue };
        let profile = attribute(&v, ASSIGNMENT, "profile").and_then(Value::as_str).unwrap_or("");
        let origin = attribute(&v, ASSIGNMENT, "origin").and_then(Value::as_str).unwrap_or("");
        if (profile == CHANNEL_READER || profile == SOURCE_READER)
            && origin == ORIGIN
            && !crate::view::is_frozen(&v)
            && crate::view::rooms_of(&v).iter().any(|r| r == room)
        {
            out.push(id.to_string());
        }
    }
    Ok(out)
}

/// The rooms of the scan sources that are no channels yet and not frozen (the update, or the step
/// `catchUpChannels` of `upgradeStock`, makes them channels): the rooms they lie in and the room
/// they link (`room`), read as the carrier. A frozen scan source never becomes a channel; its
/// room counts as any other.
pub fn pending_source_rooms(system: &dyn Host) -> Result<std::collections::HashSet<String>, String> {
    let mut out = std::collections::HashSet::new();
    let mut after: Option<String> = None;
    loop {
        let mut q = json!({ "limit": DEFERRED_PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(crate::SCAN_SOURCE, &q)?;
        for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = v.get("id").and_then(Value::as_str) else { continue };
            // a channel already, as the page shows it: no read needed
            if crate::view::has_type(v, crate::CHANNEL) {
                continue;
            }
            let view = match system.get(id) {
                Ok(v) => v,
                Err(e) if crate::is_not_found(&e) => continue,
                Err(e) => return Err(e),
            };
            if crate::view::has_type(&view, crate::CHANNEL) || crate::view::is_frozen(&view) {
                continue;
            }
            out.extend(crate::view::rooms_of(&view));
            out.extend(listed(&view, crate::END_ROOM));
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => return Ok(out),
        }
    }
}

/// The marks of the assignments `ids` that the update passed over in a protected room
/// ([`Deferred`]): assignment id → mark id, read as the carrier `system`. One search per page of
/// assignments, for their ids only: what is read is bounded by the page.
///
/// Only a mark the carrier itself created (`created_by`, the kernel's) with the cause
/// `room.protected` counts ([`carriers_deferred`]). A mark converts a source reader into a reader
/// of its room (at the root: of the whole tenant), and the role responsible for the stock may
/// create marks in the work room too: a mark it made must not convert an assignment the update left
/// on purpose. Nobody but the carrier writes marks (the role may only create them), so the creator
/// is the one to ask; the marks stay in the one place the operators already know, the work room.
pub fn deferred_marks_among(system: &dyn Host, ids: &[String]) -> Result<std::collections::HashMap<String, String>, String> {
    let mut out = std::collections::HashMap::new();
    let me = system.me()?;
    // object ids are UUIDs; anything with a quote is never marked and stays out of the filter
    let quoted: Vec<String> = ids.iter().filter(|i| !i.contains('\'')).map(|i| format!("'{i}'")).collect();
    if me.is_empty() || quoted.is_empty() {
        return Ok(out);
    }
    let filter = format!("step = {} and objectId in ({})", crate::quote(DEFERRED_STEP), quoted.join(", "));
    let mut after: Option<String> = None;
    loop {
        let mut q = json!({ "where": filter, "limit": DEFERRED_PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(crate::UPGRADE_FAILURE, &q)?;
        for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(m) = v.get("id").and_then(Value::as_str) else { continue };
            if let Some(a) = carriers_deferred(system, &me, m)?
                && ids.contains(&a)
            {
                out.insert(a, m.to_string());
            }
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => return Ok(out),
        }
    }
}

/// The page size of the searches for marks of the update ([`deferred_marks_among`],
/// [`settle_gone_deferred`]).
pub const DEFERRED_PAGE: u32 = 100;

/// At most this many pages of marks of the update are looked through for assignments gone
/// ([`settle_gone_deferred`]) in one call.
pub const DEFERRED_SWEEP_PAGES: usize = 10;

/// The assignment of the mark `mark` when it is a mark of the update ([`Deferred`]) the carrier
/// `me` created itself (step, cause and creator read from the mark: a page of a search need not
/// name the creator); `None` for any other mark and for a mark gone.
pub fn carriers_deferred(system: &dyn Host, me: &str, mark: &str) -> Result<Option<String>, String> {
    let v = match system.get(mark) {
        Ok(v) => v,
        Err(e) if crate::is_not_found(&e) => return Ok(None),
        Err(e) => return Err(e),
    };
    let ok = crate::loose::is_carriers(&v, me)
        && attribute(&v, crate::UPGRADE_FAILURE, "step").and_then(Value::as_str) == Some(DEFERRED_STEP)
        && attribute(&v, crate::UPGRADE_FAILURE, "cause").and_then(Value::as_str) == Some(crate::protection::PROTECTED);
    Ok(ok
        .then(|| {
            attribute(&v, crate::UPGRADE_FAILURE, "objectId")
                .and_then(Value::as_str)
                .map(String::from)
        })
        .flatten())
}

/// Deletes the marks of the update ([`Deferred`]) whose assignments are gone, as the carrier
/// `system`; `readers` tells whether an assignment is still there. Bounded: at most
/// [`DEFERRED_SWEEP_PAGES`] pages of [`DEFERRED_PAGE`] marks per call (a mark beyond them goes in
/// a later run, once those before it went; an assignment still there keeps its mark). Returns the
/// marks deleted and left ([`settle_deferred`]). When `late` says the call's time is used, no
/// further page is read: the marks found so far go, the rest in a later call or run.
pub fn settle_gone_deferred(system: &dyn Host, readers: &dyn Host, late: &dyn Fn() -> bool) -> Result<Settled, String> {
    let me = system.me()?;
    if me.is_empty() {
        return Ok(Settled::default());
    }
    let mut marks = std::collections::HashMap::new();
    let mut gone = vec![];
    let mut after: Option<String> = None;
    for i in 0..DEFERRED_SWEEP_PAGES {
        if i > 0 && late() {
            break;
        }
        let mut q = json!({ "where": format!("step = {}", crate::quote(DEFERRED_STEP)), "limit": DEFERRED_PAGE });
        if let Some(a) = &after {
            q["after"] = json!(a);
        }
        let page = system.query(crate::UPGRADE_FAILURE, &q)?;
        for v in page.get("items").and_then(Value::as_array).into_iter().flatten() {
            let Some(m) = v.get("id").and_then(Value::as_str) else { continue };
            let Some(a) = carriers_deferred(system, &me, m)? else { continue };
            match readers.get(&a) {
                Ok(_) => {}
                Err(e) if crate::is_not_found(&e) => {
                    gone.push(a.clone());
                    marks.insert(a, m.to_string());
                }
                Err(e) => return Err(e),
            }
        }
        match page.get("next").and_then(Value::as_str) {
            Some(n) => after = Some(n.to_string()),
            None => break,
        }
    }
    settle_deferred(system, &marks, &gone)
}

/// Records the assignments `ids` passed over in a protected room ([`Deferred`]) as marks in the
/// work room, as the carrier `system`, one each (an assignment marked already is passed over).
/// When the work room itself is protected, or the tenant has none, nothing can be recorded: the
/// number of assignments left unrecorded is returned, and the hook goes on (it never fails for a
/// protection).
pub fn mark_deferred(system: &dyn Host, ids: &[String]) -> Result<u64, String> {
    if ids.is_empty() {
        return Ok(0);
    }
    let work = system.rooms()?.get(crate::WORK_ROOM).and_then(Value::as_str).map(String::from);
    let Some(work) = work else {
        return Ok(ids.len() as u64);
    };
    if crate::protection::protected_by(&[system], &work)?.is_some() {
        return Ok(ids.len() as u64);
    }
    let known = deferred_marks_among(system, ids)?;
    let mut ops = vec![];
    for id in ids.iter().filter(|i| !known.contains_key(*i)) {
        let local = crate::local_ref(system, "dms-deferred", &[id]);
        ops.push(
            json!({ "op": "create", "ref": local, "room": work, "types": { crate::UPGRADE_FAILURE: {
            "objectId": id, "step": DEFERRED_STEP, "cause": crate::protection::PROTECTED } } }),
        );
    }
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(0)
}

/// Deletes the marks of the assignments in `settled` (converted, kept for their holder, or gone),
/// as the carrier `system`; `marks` maps an assignment to its mark ([`deferred_marks_among`]).
/// When the work room is protected the marks stay (a refused delete would take back the whole
/// call): a mark of an assignment converted or gone converts nothing later, and a later run
/// deletes it. A mark that live references point at, or that cannot be proven free, stays too
/// ([`crate::blocked::guard`]; counted as `left`): the kernel would refuse its delete and with it
/// the whole order, and the hook or the run would stop at the same place every time.
pub fn settle_deferred(
    system: &dyn Host,
    marks: &std::collections::HashMap<String, String>,
    settled: &[String],
) -> Result<Settled, String> {
    let ops: Vec<Value> = settled
        .iter()
        .filter_map(|a| marks.get(a))
        .map(|m| json!({ "op": "delete", "id": m }))
        .collect();
    if ops.is_empty() {
        return Ok(Settled::default());
    }
    let work = system.rooms()?.get(crate::WORK_ROOM).and_then(Value::as_str).map(String::from);
    if let Some(w) = work
        && crate::protection::protected_by(&[system], &w)?.is_some()
    {
        return Ok(Settled::default());
    }
    let asked = ops.len() as u64;
    let (ops, _) = crate::blocked::guard(system, ops)?;
    let deleted = ops.iter().filter(|o| o["op"] == "delete").count() as u64;
    if !ops.is_empty() {
        system.order(&Value::Array(ops))?;
    }
    Ok(Settled {
        deleted,
        left: asked - deleted,
    })
}

/// What [`settle_deferred`] did: marks deleted, and marks left because references stand in the way.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Settled {
    pub deleted: u64,
    pub left: u64,
}

/// One section of the readers phase with its protection handled ([`former_assignments`],
/// [`Deferred`]): the marked assignments are converted as on an update from before
/// 0.7.0-alpha.12, the marks of those settled go, and (when `record`) the assignments of
/// `dms:sourceReader` passed over in a protected room are marked. Returns the cursor of the next
/// page.
#[allow(clippy::too_many_arguments)]
pub fn former_section(
    system: &dyn Host,
    readers: &dyn Host,
    after: Option<&str>,
    limit: u32,
    late: &dyn Fn() -> bool,
    sources: bool,
    record: bool,
    former: &mut Former,
) -> Result<Option<String>, String> {
    let mut deferred = Deferred {
        record,
        ..Deferred::default()
    };
    let next = former_assignments(system, readers, after, limit, late, sources, former, &mut deferred)?;
    former.marks_referenced += settle_deferred(system, &deferred.marks, &deferred.settled)?.left;
    former.protected_unrecorded += mark_deferred(system, &deferred.new)?;
    Ok(next)
}
