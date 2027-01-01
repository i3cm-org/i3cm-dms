//! Operations and hooks of the dms module, written against a small `Host` trait so that they can be
//! tested without the kernel. The component (`dms-ops`) implements `Host` on the kernel's
//! connection and hands in one host per identity: the caller, and the module's carriers `system`
//! and `rooms`. Files come as pickup tickets (`ticket`); the bytes never pass through this code.
//!
//! * `import` stores a file as a document, in an inbound channel or a room, with its duplicate key;
//!   a file already in the same channel is refused.
//! * `render` stores the result of a renderer: its rendering record (`dms:RenderRecord`) and,
//!   when the rendering succeeded, images (created by the carrier `system`) and `md`.
//! * `createChannel` creates an inbound channel with its own room of kind `dms:channel` (also a
//!   scanner, of kind `scanner`). `setChannelState`, `reportChannel`, `resolveChannel`,
//!   `myChannels`, `mayIngest`, `adoptChannel` and `deleteChannel` work on channels, and the
//!   lifecycle hook `upgradeChannels` makes every scan source of a version before 0.6.0 a channel
//!   and gives the rooms of the module's channels their kind (see [`channel`]); faults and refused
//!   items lie in types of their own on the channel (see [`fault`]). `setChannelReaders` seats and
//!   unseats the readers of a channel (see [`seats`]).
//! * `intoBinder` stores a file uploaded into a binder (a folder type of the kernel) as a document
//!   in the rooms of the binder and files it there (see [`binder`]); the kernel does not run it yet
//!   (no uploads into folders).
//! * `guardPlacement` holds the rules of `file` for moves that do not go through it (see
//!   [`placement`]); written for a `before` hook on `place` and `remove` of documents, which the
//!   kernel does not run yet, so it is not declared.
//! * `addParts` and `finishUnpack` store what an unpacker takes out of an archive that carries
//!   `dms:UnpackPending`: its files as parts of it, the log of the unpacking (`dms:UnpackLog`) and
//!   the table of contents (see [`archives`]); the transaction hook `checkArchives` holds the rules
//!   of archives together.
//! * `file` places a document in a room, or moves it between rooms, for a clerk of both rooms;
//!   the carrier `system` moves it.
//! * `releaseFromChannel` and `returnToChannel` take a document out of its channel into a room, and
//!   back, for the carrier of the module that adopted the channel (see [`release`]);
//!   `releaseChannel` gives such a channel up again.
//! * `finishEInvoice` closes the reading of an e-invoice at a document that carries
//!   `dms:EInvoicePending` with its log `dms:EInvoiceLog` (see [`einvoice`]).
//! * `retry` starts rendering, unpacking or the reading of an e-invoice of a document again; `sweepRecords` deletes records
//!   whose document is gone, and loose images and parts whose whole is gone.
//! * `alignRooms` puts the loose images and parts of documents into the rooms of their whole.
//! * Hooks: `onContent` (new content: records, `dms:UnpackPending` of an archive, derived results discarded), `onText`
//!   (new or ended `md`: `mdplain` cut from it, record in step), `onGone` (a deleted document: its
//!   records go).
//! * `upgradeStock` brings the stock of earlier versions to the records as objects of their own,
//!   one budgeted call at a time (see [`upgrade`]).
//!
//! The records of rendering are objects of their own in the work room, one per document, found by
//! `documentId` (`records`). They are the renderers' work items, also for frozen documents, whose
//! derived texts `md` and `mdplain` the module writes with the right `derive`. The records of
//! unpacking of versions before 0.7.0 are only read and brought over by `upgradeStock`.
//!
//! Images and parts of a frozen document cannot become parts of it: they are created in the
//! **loose form** ([`loose`]), as objects of their own with a plain reference to the whole and the
//! mark `looseOf`, placed by the module in the rooms of the whole.

pub mod archives;
pub mod binder;
pub mod blocked;
pub mod channel;
pub mod clone;
pub mod content;
pub mod declared;
pub mod docling;
pub mod einvoice;
pub mod fault;
pub mod file;
pub mod follow;
pub mod gone;
pub mod import;
pub mod loose;
pub mod mdplain;
pub mod parts;
pub mod placement;
pub mod protection;
pub mod records;
pub mod release;
pub mod render;
pub mod retry;
pub mod seats;
pub mod source;
pub mod task;
pub mod text;
pub mod time;
pub mod unpack;
pub mod upgrade;
pub mod view;
pub mod wholes;

use serde_json::{Value, json};

pub use archives::{check_archives, on_unpack_detached};
pub use binder::into_binder;
pub use channel::{adopt_channel, guard_channel, may_ingest, my_channels, report_channel, set_channel_state, upgrade_channels};
pub use clone::{on_cloned, on_cloned_at};
pub use content::{guard_document, on_content, on_content_at};
pub use einvoice::finish_einvoice;
pub use fault::resolve_channel;
pub use gone::on_gone;
pub use import::import;
pub use loose::align_rooms;
pub use placement::guard_placement;
pub use release::{release_channel, release_from_channel, return_to_channel};
pub use render::render;
pub use retry::{dismiss, retry, sweep_records};
pub use seats::{set_channel_readers, set_channel_readers_with};
pub use source::{create_channel, delete_channel};
pub use text::on_text;
pub use unpack::{add_parts, finish_unpack};
pub use upgrade::{accept_failure, upgrade_stock, upgrade_stock_at, upgrade_stock_with};

/// The module's carriers as the catalog names them (qualified with the module).
pub const CARRIER_SYSTEM: &str = "dms:system";
pub const CARRIER_ROOMS: &str = "dms:rooms";
/// The carrier that made and ended the assignments of channel readers up to 0.7: still declared
/// (with its profile) until it is retired; no code of the module acts as it any more, since the
/// readers of a channel are the holders of the seat `recipients` of its room (see [`seats`]).
pub const CARRIER_READERS: &str = "dms:readers";
/// The carrier that attaches the module's types to objects of other modules (`adoptChannel`): it
/// reads every object, since the kernel lets only a reader of an object change its types, and the
/// carrier `system` reads no type of another module.
pub const CARRIER_FACETS: &str = "dms:facets";
/// The carriers the guard hooks (`guardChannel`, `guardDocument`) let through: every carrier of the
/// module that writes a guarded type (`dms:Channel`, `dms:Document`), and `rooms`.
pub const GUARD_CARRIERS: [&str; 3] = [CARRIER_SYSTEM, CARRIER_ROOMS, CARRIER_FACETS];

pub const DOCUMENT: &str = "dms:Document";
/// The attached rendering record of versions before 0.5: only read and detached.
pub const RENDITION: &str = "dms:Rendition";
pub const IMAGE: &str = "dms:Image";
/// The attached unpacking record of versions before 0.5: only read and detached.
pub const UNPACK: &str = "dms:UnpackAttempt";
/// The deprecated facet of a channel of kind `scanner` (until 0.6.0 a type of its own): only read
/// since 0.7.0-alpha.3, no longer created.
pub const SCAN_SOURCE: &str = "dms:ScanSource";
/// An inbound channel.
pub const CHANNEL: &str = "dms:Channel";
/// The fault of an inbound channel, attached to it (see [`fault`]).
pub const CHANNEL_FAULT: &str = "dms:ChannelFault";
/// The items ingesters reported as finally refused, attached to the channel (see [`fault`]).
pub const REJECTED_CASES: &str = "dms:RejectedCases";
pub const ROOM: &str = "base:Room";
pub const BINDER: &str = "dms:Binder";
pub const RENDER_RECORD: &str = "dms:RenderRecord";
/// The unpacking record of versions before 0.7.0: only read, brought over by `upgradeStock`.
pub const UNPACK_RECORD: &str = "dms:UnpackRecord";
/// Work to do at an archive: unpack its content (see [`archives`]).
pub const UNPACK_PENDING: &str = "dms:UnpackPending";
/// The failure type the kernel generates for `dms:UnpackPending` and attaches after the last attempt.
pub const UNPACK_FAILURE: &str = "dms:UnpackPendingFailure";
/// The last unpacking of an archive that came through.
pub const UNPACK_LOG: &str = "dms:UnpackLog";
/// Work to do at a document: read the e-invoice in its content (see [`einvoice`]).
pub const EINVOICE_PENDING: &str = "dms:EInvoicePending";
/// The failure type the kernel generates for `dms:EInvoicePending` and attaches after the last attempt.
pub const EINVOICE_FAILURE: &str = "dms:EInvoicePendingFailure";
/// The last reading of an e-invoice that came through.
pub const EINVOICE_LOG: &str = "dms:EInvoiceLog";
/// The mark of an object that `upgradeStock` passed over because writing it failed.
pub const UPGRADE_FAILURE: &str = "dms:UpgradeFailure";

pub const LINK_CONCERNS: &str = "dms:Document.concerns";
pub const LINK_SOURCE: &str = "dms:Document.source";
pub const LINK_DUPLICATE: &str = "dms:Document.duplicateOf";
pub const LINK_IMAGE: &str = "dms:Image.document";
pub const LINK_CONTAINER: &str = "dms:Document.container";
/// A document at the channel it arrived through.
pub const LINK_CHANNEL: &str = "dms:Document.channel";
/// A channel at the documents released from it (see [`release`]); held by the channel.
pub const LINK_CHANNEL_RELEASED: &str = "dms:Channel.channelReleased";
pub const LINK_CHANNEL_ROOM: &str = "dms:Channel.channelRoom";
pub const LINK_PARENT: &str = "base:Room.parent";
pub const LINK_RENDER_RECORD: &str = "dms:RenderRecord.document";
pub const LINK_UNPACK_RECORD: &str = "dms:UnpackRecord.document";
/// A loose image at its frozen document.
pub const LINK_IMAGE_OF: &str = "dms:Image.of";
/// A loose part at its frozen archive.
pub const LINK_CONTAINER_OF: &str = "dms:Document.containerOf";
/// A document in a binder: the items of the kernel's folder part (`base:Folder.items`), a datum
/// of the binder that protects nothing.
pub const LINK_FOLDER_ITEMS: &str = "base:Folder.items";
/// The kernel's folder type, the supertype of `dms:Binder`.
pub const FOLDER: &str = "base:Folder";
/// The kind of the rooms the module makes for its channels (`roomKinds` in `module.ts`).
pub const KIND_CHANNEL: &str = "dms:channel";
/// The seat of a channel room whose holders read the channel (`fill: "operation"`, since
/// 0.8.0-alpha.5; before, [`SEAT_READERS`]).
pub const SEAT_RECIPIENTS: &str = "recipients";
/// The seat of a channel room for the drones that read e-invoices (`fill: "grant"`, since
/// 0.8.0-alpha.5; before, [`SEAT_EINVOICE`]).
pub const SEAT_EINVOICE_PROCESSOR: &str = "einvoiceProcessor";
/// The former name of [`SEAT_RECIPIENTS`] (0.8.0-alpha.1 to 0.8.0-alpha.4): still declared,
/// deprecated, so that the update can move its holders (the kernel lets nobody but itself end a
/// seat group, and a seat no longer declared could not be unseated); an alias of
/// [`SEAT_RECIPIENTS`] in `setChannelReaders`.
pub const SEAT_READERS: &str = "readers";
/// The former name of [`SEAT_EINVOICE_PROCESSOR`], kept declared the same way.
pub const SEAT_EINVOICE: &str = "einvoice";
/// The seats renamed in 0.8.0-alpha.5: former name, new name. The update and `upgradeStock` move
/// the holders of the former seat to the new one ([`seats::move_seats`]).
pub const RENAMED_SEATS: [(&str, &str); 2] = [(SEAT_READERS, SEAT_RECIPIENTS), (SEAT_EINVOICE, SEAT_EINVOICE_PROCESSOR)];

pub const END_IMAGES: &str = "images";
pub const END_PARTS: &str = "parts";
pub const END_CONTAINER: &str = "container";
pub const END_SOURCE: &str = "source";
pub const END_DUPLICATE: &str = "duplicateOf";
pub const END_ROOM: &str = "room";
/// End at a room that a scan source uses as its own room.
pub const END_SCAN_SOURCE: &str = "scanSource";
/// End of a document at its channel, and end at a room that a channel uses as its own room.
pub const END_CHANNEL: &str = "channel";
/// End of a released document at the channel it was released from.
pub const END_RELEASED_FROM: &str = "releasedFrom";
/// End of a channel at the documents released from it.
pub const END_CHANNEL_RELEASED: &str = "channelReleased";
/// End of a scan source of an earlier version at its readers (only read).
pub const END_READERS: &str = "readers";
/// The ends of `dms:Channel` (named apart from the ends of its facet types).
pub const END_CHANNEL_ROOM: &str = "channelRoom";
/// The readers of a channel: derived by the kernel from the seat `recipients` of its room, read only.
pub const END_CHANNEL_READERS: &str = "channelReaders";
/// End of a loose part at its frozen whole.
pub const END_CONTAINER_OF: &str = "containerOf";
/// End of a loose image at its frozen document.
pub const END_OF: &str = "of";
/// End of a frozen document at its loose images.
pub const END_LOOSE_IMAGES: &str = "looseImages";
/// End of a frozen archive at its loose parts.
pub const END_LOOSE_PARTS: &str = "looseParts";
/// End of a record at its document.
pub const END_DOCUMENT: &str = "document";
/// End of a document at the objects it concerns (versions before 0.5 put documents into binders so).
pub const END_CONCERNS: &str = "concerns";
/// End of any object at the documents that concern it.
pub const END_DOCUMENTS: &str = "documents";

pub const TEXT_MD: &str = "dms:md";
pub const TEXT_MDPLAIN: &str = "dms:mdplain";

/// Prefix of `contentHash` for file content; other prefixes belong to other modules (mails).
pub const HASH_PREFIX: &str = "sha256:";

/// Media type of mails; their content is the original message and its `md` comes from `mail`.
pub const MAIL_MEDIA_TYPE: &str = "message/rfc822";

/// What the operations need from the kernel, acting in one identity (the caller's, or a carrier's
/// when the component hands in an impersonated handle).
pub trait Host {
    /// One object as the kernel's object view (`rooms`, `frozen`, `types`, `parts` with attributes per type,
    /// `content`, `texts`, `references`, `referencesTruncated`). An error if it cannot be read.
    ///
    /// An object deleted earlier in the same order (one that existed before the order) is answered
    /// as `object.not_found`, as by kernels before 0.13.0-beta.2: the operations and hooks treat a
    /// deleted object as gone. Code that needs the object as it was before the order reads
    /// [`Host::get_view`].
    fn get(&self, id: &str) -> Result<Value, String> {
        let v = self.get_view(id)?;
        if is_deleted_view(&v) {
            return Err(error(
                "object.not_found",
                "the object was deleted in this order",
                json!({ "id": id }),
            ));
        }
        Ok(v)
    }
    /// The kernel's answer to `get` as it is: since kernel 0.13.0-beta.2 an object deleted earlier
    /// in the same order is answered as it was before the order, with `"deleted": true` at the top
    /// level ([`is_deleted_view`]) and its references as its links are now. Read it only where the
    /// state before the delete is wanted; everything else reads [`Host::get`].
    fn get_view(&self, id: &str) -> Result<Value, String>;
    /// [`Host::get`] with the references of the named `ends` only (the kernel's `get-with`): an
    /// object with many references at other ends is read for a fraction of the cost, as each end
    /// costs its targets' read checks. Ends the view does not report read as empty.
    fn get_with(&self, id: &str, ends: &[&str]) -> Result<Value, String> {
        let v = self.get_with_view(id, ends)?;
        if is_deleted_view(&v) {
            return Err(error(
                "object.not_found",
                "the object was deleted in this order",
                json!({ "id": id }),
            ));
        }
        Ok(v)
    }
    /// The kernel's answer to `get-with` as it is ([`Host::get_view`] with the references of
    /// `ends` only); a host without it answers the whole view.
    fn get_with_view(&self, id: &str, _ends: &[&str]) -> Result<Value, String> {
        self.get_view(id)
    }
    /// The account this identity acts as; objects it creates carry it as `created_by`. Empty
    /// when unknown: then no object counts as created by it.
    fn me(&self) -> Result<String, String> {
        Ok(String::new())
    }
    /// Ids at a reference end of an object, from `offset`, at most `limit`.
    ///
    /// For an object deleted earlier in the same order kernel 0.13.0-beta.2 lists its links as they
    /// are now; this answers `object.not_found` instead, as [`Host::get`] does. The question costs a
    /// read ([`Host::get_view`]) only when the end lists something: an empty page is the same
    /// answer for a deleted object as for one without links, and the callers take both as nothing
    /// there. Code that wants the links of a deleted object reads [`Host::ends_view`].
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        let page = self.ends_view(id, end, offset, limit)?;
        if page.as_array().is_some_and(|a| !a.is_empty()) && self.get_view(id).is_ok_and(|v| is_deleted_view(&v)) {
            return Err(error(
                "object.not_found",
                "the object was deleted in this order",
                json!({ "id": id }),
            ));
        }
        Ok(page)
    }
    /// The kernel's answer to `ends` as it is, also for an object deleted earlier in the same order.
    fn ends_view(&self, _id: &str, _end: &str, _offset: u32, _limit: u32) -> Result<Value, String> {
        Ok(json!([]))
    }
    /// Objects of a type; `filter` as in the kernel's `query`.
    fn query(&self, _type_: &str, _filter: &Value) -> Result<Value, String> {
        Ok(json!({ "items": [], "next": null }))
    }
    /// Apply operations in the open order; returns `{local name: id}`.
    fn order(&self, ops: &Value) -> Result<Value, String>;
    /// The rooms of this module as `{name: id}`.
    fn rooms(&self) -> Result<Value, String> {
        Ok(json!({}))
    }
    /// A text of an object (`text_type` qualified, e.g. `dms:md`); an error if it cannot be read.
    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        Err(error(
            "object.not_found",
            "no such text",
            json!({ "id": id, "textType": text_type }),
        ))
    }
    /// Whether this identity may do `art` (`read`, `write`, `write@ns:Type`, `create@ns:Type`,
    /// `remove`, `delete`) on the object now; `false` for objects it cannot see. At a room the
    /// kernel answers only `create@ns:Type` (may an object of the type be created in it, also when
    /// the identity cannot read the room); a type right such as `write@ns:Type` asked at a room is
    /// always `false`, as a room does not carry it. The module asks `create@…` only at rooms, so it
    /// never passes the kernel's fallback room for that question on other objects.
    fn may(&self, _id: &str, _art: &str) -> Result<bool, String> {
        Ok(false)
    }
    /// What would stand in the way of deleting `ids` if the open order deleted them now: the
    /// kernel's answer `{"blockers": [{"object", "type", "field", "target", "transaction"?}],
    /// "total", "more_hidden", "hidden_settings"?, "total_capped"?}` as this identity may see it
    /// (see [`blocked`]). Read-only: the order goes on unchanged, also when the question is refused
    /// (`object.frozen`, `room.not_empty`, `object.not_found`, `blockers.unavailable`, …). Without a
    /// kernel that has the question, nothing stands in the way.
    fn blockers(&self, _ids: &[String]) -> Result<Value, String> {
        Ok(json!({ "blockers": [], "total": 0, "more_hidden": false }))
    }
    /// A monotonic clock in milliseconds (any origin), for time budgets; `None` without one.
    fn millis(&self) -> Option<u64> {
        None
    }
    /// Every explicit type of the object, as an identity that reads every type sees them (the
    /// carrier `facets`): a view shows only the types its reader may read, so the carrier
    /// `system` never sees another module's facet. Asked before the module moves a document
    /// ([`file::check_movable`]). Without such a reader the answer is an error, and the module
    /// moves nothing.
    fn all_types(&self, id: &str) -> Result<Vec<String>, String> {
        Err(error(
            "dms.types_unknown",
            "the module cannot read every type of the object",
            json!({ "id": id, "hint": "the operation runs without the carrier that reads every type" }),
        ))
    }

    // ---- kernel feature `seats`: the seats of rooms with kinds ----------------------------------
    // Host functions of WIT `i3cm:module@0.13.0` that kernels with the feature `seats` link
    // (docs/developer/pending-kernel-api.md). The defaults answer as a kernel without them would
    // leave the module: no holders, no right.

    /// The holders of the seats of `room` (`seat_holders(room, seat?)`), for a room this identity
    /// reads (`object.not_found` otherwise), named whether or not it reads them, as JSON `{"seats": [{"name": "<seat>", "holders": [{"id", "type"}]}]}` with
    /// `type` `account` or `group`; with `seat` only that seat. A room without a kind has no seats.
    fn seat_holders(&self, _room: &str, _seat: Option<&str>) -> Result<Value, String> {
        Ok(json!({ "seats": [] }))
    }
    /// Whether the person whose request started this operation may do `art` on `id`
    /// (`may_caller(id, art)`). Answered only for objects this identity reads; `false` for others
    /// and in a frame no person's request started (a hook, a schedule, a call from another module).
    fn may_caller(&self, _id: &str, _art: &str) -> Result<bool, String> {
        Ok(false)
    }

    // ---- kernel feature `host-room-protection` (WIT `i3cm:module@0.13.0`, kernel 0.13.0-beta.6) --

    /// Whether `room` is protected against writing (`room-protection(room)`), as `GET
    /// /v1/rooms/{id}` answers it for this identity: `{"id", "protected", "protectedAt",
    /// "protectedBy", "_may": {"protect"}}`, `protectedBy` the nearest protected room on its path
    /// (the room itself first), `null` when it is not protected. Read in the open order. A room
    /// this identity neither reads nor may protect is `room.unknown` (a carrier of the module holds
    /// `protect` on the module's own rooms). The default answers as a kernel without protection
    /// would leave the module: nothing is protected (see [`protection`]).
    fn room_protection(&self, room: &str) -> Result<Value, String> {
        Ok(json!({ "id": room, "protected": false, "protectedBy": null }))
    }
}

/// The ids of the holders (accounts and groups) of `seat` at `room` as `host` reads them
/// ([`Host::seat_holders`]).
pub(crate) fn holders_of(host: &dyn Host, room: &str, seat: &str) -> Result<Vec<String>, String> {
    let answer = host.seat_holders(room, Some(seat))?;
    Ok(answer
        .get("seats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s.get("name").and_then(Value::as_str) == Some(seat))
        .filter_map(|s| s.get("holders").and_then(Value::as_array))
        .flatten()
        .filter_map(|h| h.get("id").and_then(Value::as_str).map(str::to_string))
        .collect())
}

/// The carrier `system` for the operations that move documents, with the carrier `facets` beside
/// it, which reads every type ([`Host::all_types`]); every other call goes to `system`.
pub struct Mover<'a> {
    pub system: &'a dyn Host,
    pub facets: &'a dyn Host,
}

impl Host for Mover<'_> {
    fn get_view(&self, id: &str) -> Result<Value, String> {
        self.system.get_view(id)
    }
    fn get_with_view(&self, id: &str, ends: &[&str]) -> Result<Value, String> {
        self.system.get_with_view(id, ends)
    }
    fn me(&self) -> Result<String, String> {
        self.system.me()
    }
    fn ends_view(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        self.system.ends_view(id, end, offset, limit)
    }
    fn query(&self, type_: &str, filter: &Value) -> Result<Value, String> {
        self.system.query(type_, filter)
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.system.order(ops)
    }
    fn rooms(&self) -> Result<Value, String> {
        self.system.rooms()
    }
    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        self.system.text(id, text_type)
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        self.system.may(id, art)
    }
    fn blockers(&self, ids: &[String]) -> Result<Value, String> {
        self.system.blockers(ids)
    }
    fn millis(&self) -> Option<u64> {
        self.system.millis()
    }
    fn all_types(&self, id: &str) -> Result<Vec<String>, String> {
        let v = self.facets.get(id)?;
        Ok(crate::view::type_names(&v))
    }
    fn seat_holders(&self, room: &str, seat: Option<&str>) -> Result<Value, String> {
        self.system.seat_holders(room, seat)
    }
    fn may_caller(&self, id: &str, art: &str) -> Result<bool, String> {
        self.system.may_caller(id, art)
    }
    fn room_protection(&self, room: &str) -> Result<Value, String> {
        self.system.room_protection(room)
    }
}

/// Name of the module room.
pub const MODULE_ROOM: &str = "dms";
/// Name of the work room: only the records of rendering and unpacking lie there. A second room of
/// the module under the root room, as the kernel knows no room paths in the manifest yet; checks
/// that name it skip it while a tenant has no such room.
pub const WORK_ROOM: &str = "dms-work";
/// Name of the placeholder room: always empty. Profiles that are assigned at the room of a scan
/// source have it as their fixed room, so that an assignment without a room reads nothing.
pub const PLACEHOLDER_ROOM: &str = "dms-nobody";

/// The ids of the module's reserved rooms that exist in this tenant: the placeholder room and the
/// work room. No document is placed or imported there.
pub(crate) fn reserved_rooms(host: &dyn Host) -> Result<Vec<String>, String> {
    let rooms = host.rooms()?;
    Ok([PLACEHOLDER_ROOM, WORK_ROOM]
        .iter()
        .filter_map(|n| rooms.get(*n).and_then(Value::as_str).map(String::from))
        .collect())
}

/// An error of the kernel with the module's `hint` (the next step) put in, for errors the module
/// can explain (`lock.held` while a drone works on a record); other text stays as it is.
pub(crate) fn with_hint(e: String, id: &str, hint: &str) -> String {
    if error_id(&e).as_deref() != Some(id) {
        return e;
    }
    let mut v: Value = serde_json::from_str(&e).unwrap_or(Value::Null);
    v["hint"] = json!(hint);
    if let Some(p) = v.get_mut("params").filter(|p| p.is_object()) {
        p["hint"] = json!(hint);
    }
    v.to_string()
}

/// Whether `room` is the room of a channel (see [`channel::channels_at`]): documents come into it
/// only through `channel` in `import`. A scan source's `room` is shown for one more version and
/// counts only for a frozen scan source the upgrade could not make a channel: its room stays
/// reserved (a frozen object takes no new link, so nobody can plant one); every other scan source
/// links the same room at `channelRoom`.
pub(crate) fn is_channel_room(system: &dyn Host, room: &str, room_view: &Value) -> bool {
    !channel::channels_at(system, room, room_view).is_empty()
        || view::listed(room_view, END_SCAN_SOURCE)
            .iter()
            .any(|s| system.get(s).is_ok_and(|v| view::is_frozen(&v) && !view::has_type(&v, CHANNEL)))
}

/// The error for the room of a channel named as `param` (`dms.reserved_room`).
pub(crate) fn channel_room(param: &str, room: &str) -> String {
    error(
        "dms.reserved_room",
        "the room belongs to an inbound channel",
        json!({ "param": param, "room": room, "hint": "a channel's documents come through channel in import; choose another room" }),
    )
}

/// The error for a reserved room named as `param`.
pub(crate) fn reserved_room(param: &str, room: &str) -> String {
    error(
        "dms.reserved_room",
        "the room is reserved",
        json!({ "param": param, "room": room, "hint": "the placeholder room stays empty and the work room holds records only; a document comes into the room of a channel through channel" }),
    )
}

/// A pickup ticket parameter. The former name `upload` is refused with a hint, so that callers move
/// to `ticket` instead of having their value ignored.
pub(crate) fn ticket<'a>(params: &'a Value, name: &str, hint: &str) -> Result<&'a str, String> {
    if params.get("upload").is_some_and(|v| !v.is_null()) {
        return Err(bad_param(
            "upload",
            "upload is now ticket",
            "pass the pickup ticket (tk_…) as ticket",
        ));
    }
    required(params, name, hint)
}

/// The id of the module room `dms`.
pub(crate) fn module_room(host: &dyn Host) -> Result<String, String> {
    host.rooms()?
        .get(MODULE_ROOM)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| {
            error(
                "dms.no_module_room",
                "the module room dms is missing in this tenant",
                json!({ "hint": "activate the module again, or give the room explicitly" }),
            )
        })
}

/// A module error as the kernel expects it: JSON with `error_id`, `description`, `params`, `hint`
/// (the next step, also kept in `params.hint` for older clients) and `status`.
pub fn error(id: &str, description: &str, params: Value) -> String {
    let hint = params.get("hint").cloned().unwrap_or(Value::Null);
    let mut e = json!({ "error_id": id, "description": description, "params": params, "status": status_of(id) });
    if !hint.is_null() {
        e["hint"] = hint;
    }
    e.to_string()
}

/// HTTP status of a module error: 409 for conflicts with the current state, 404 for objects that
/// are not there (or not visible), 422 for requests the module will not do for this object, 400
/// otherwise.
pub fn status_of(error_id: &str) -> u16 {
    match error_id {
        "dms.duplicate_part"
        | "dms.foreign_task"
        | "dms.not_given_up"
        | "dms.not_final"
        | "dms.unpack_closed"
        | "dms.einvoice_closed"
        | "dms.einvoice_frozen"
        | "dms.failure_open"
        | "dms.archive_frozen"
        | "dms.archive_without_work"
        | "dms.archive_earlier_parts"
        | "dms.content_changed"
        | "dms.md_present"
        | "dms.not_renderable"
        | "dms.not_a_part"
        | "dms.part_follows_whole"
        | "dms.foreign_type"
        | "dms.reserved_room"
        | "dms.bad_binding"
        | "dms.too_many_loose"
        | "dms.upgrade_object_failed"
        | "dms.upgrade_mark_failed"
        | "dms.not_a_document"
        | "dms.channel_paused"
        | "dms.channel_managed"
        | "dms.document_managed"
        | "dms.sweep_locked"
        | "dms.channel_retired"
        | "dms.not_in_channel"
        | "dms.in_channel"
        | "dms.not_released"
        | "dms.frozen_in_channel"
        | "dms.no_placements"
        | "dms.channel_foreign_type"
        | "dms.moves_pending"
        | "dms.channel_foreign_documents"
        | "dms.source_in_use"
        | "dms.channel_active"
        | "dms.referenced"
        | "dms.open_tasks"
        | "dms.part_clone" => 409,
        // `dms.bad_source` is raised by no operation since 0.6.0 (`dms.bad_channel`); kept for older callers
        "dms.bad_source"
        | "dms.bad_channel"
        | "dms.no_module_room"
        | "dms.no_record"
        | "rights.denied"
        // the module's answer for an id the caller cannot read, as the kernel's
        | "object.not_found"
        // the kernel's answer for a step an invited agent may not take (seat, unseat)
        | "grant.reserved" => 404,
        "dms.render_mail"
        | "dms.bad_stage"
        | "dms.stage_mismatch"
        | "dms.too_many_images"
        // raised by no operation since 0.5.4 (a document without content answers `done`); kept
        // for older callers
        | "dms.no_content"
        | "dms.concern_not_readable"
        // raised by `addParts` only since 0.6.0: `import` stores without `duplicateOf` instead
        | "dms.too_many_duplicates"
        | "dms.not_an_archive"
        | "dms.container_chain"
        | "dms.nesting_limit"
        | "dms.unpack_payload"
        | "dms.unpack_outcome"
        | "dms.not_einvoice_media"
        | "dms.too_deep"
        | "dms.bad_parent" => 422,
        // the kernel's answer for a write a protected room refuses ([`protection`])
        "room.protected" => 403,
        _ => 400,
    }
}

/// A parameter error naming the parameter and the next step.
pub(crate) fn bad_param(param: &str, description: &str, hint: &str) -> String {
    error("dms.bad_params", description, json!({ "param": param, "hint": hint }))
}

/// An optional string parameter: absent, null or blank is `None`; any other JSON type is an error.
pub(crate) fn opt_str<'a>(params: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim()).filter(|s| !s.is_empty())),
        Some(_) => Err(bad_param(
            name,
            "expected a string",
            "give the value as a JSON string or leave it out",
        )),
    }
}

/// An optional string parameter kept verbatim (texts); any other JSON type is an error.
pub(crate) fn opt_text<'a>(params: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    match params.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(bad_param(
            name,
            "expected a string",
            "give the text as a JSON string or leave it out",
        )),
    }
}

/// An optional list of ids: strings, trimmed, without duplicates, at most `max`; anything else is an
/// error.
pub(crate) fn id_list(params: &Value, name: &str, max: usize, hint_more: &str) -> Result<Vec<String>, String> {
    let Some(v) = params.get(name).filter(|v| !v.is_null()) else {
        return Ok(vec![]);
    };
    let a = v
        .as_array()
        .ok_or_else(|| bad_param(name, "expected a list of ids", "give a JSON array of object ids"))?;
    let mut out: Vec<String> = vec![];
    for x in a {
        let id = x
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| bad_param(name, "every entry must be an object id", "give the ids as JSON strings"))?;
        if !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    if out.len() > max {
        return Err(bad_param(name, "too many ids", hint_more));
    }
    Ok(out)
}

/// A media type as the filters compare it: lower case, without parameters, `type/subtype`.
pub(crate) fn media_type_param(params: &Value, name: &str) -> Result<String, String> {
    let m = required(params, name, "give the media type, e.g. application/pdf")?;
    let n = normalize_media_type(m);
    match n.split_once('/') {
        Some((t, sub)) if !t.is_empty() && !sub.is_empty() && !sub.contains('/') => Ok(n),
        _ => Err(bad_param(name, "not a media type", "give type/subtype, e.g. application/pdf")),
    }
}

/// Lower case, without parameters (`text/plain; charset=utf-8` -> `text/plain`).
pub fn normalize_media_type(m: &str) -> String {
    m.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

pub(crate) fn required<'a>(params: &'a Value, name: &str, hint: &str) -> Result<&'a str, String> {
    opt_str(params, name)?.ok_or_else(|| bad_param(name, "a required parameter is missing", hint))
}

/// A string literal of the filter language.
pub(crate) fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// The one answer for an id the caller cannot read, whether no object has it, it was deleted or the
/// caller lacks the right to read it: `object.not_found` (404) with the id and nothing else, so that
/// no answer tells an existing object from an unknown id.
pub fn not_found(id: &str) -> String {
    error("object.not_found", "no object under this id", json!({ "id": id }))
}

/// The object `id` as the caller reads it; an object the caller cannot read is [`not_found`].
pub(crate) fn read_as_caller(caller: &dyn Host, id: &str) -> Result<Value, String> {
    match caller.get(id) {
        Err(e) if is_not_found(&e) => Err(not_found(id)),
        other => other,
    }
}

/// The object `id` read by the caller, then the carrier's view of it: an id either cannot read is
/// [`not_found`].
pub(crate) fn read_both(caller: &dyn Host, system: &dyn Host, id: &str) -> Result<Value, String> {
    read_as_caller(caller, id)?;
    match system.get(id) {
        Err(e) if is_not_found(&e) => Err(not_found(id)),
        other => other,
    }
}

/// The `error_id` of an error in the kernel's JSON form; `None` for other text.
pub(crate) fn error_id(e: &str) -> Option<String> {
    serde_json::from_str::<Value>(e).ok()?.get("error_id")?.as_str().map(String::from)
}

/// Whether a view of [`Host::get_view`] is of an object deleted earlier in the same order.
pub fn is_deleted_view(view: &Value) -> bool {
    view.get("deleted").and_then(Value::as_bool) == Some(true)
}

/// Whether a kernel error says the object is not there (or not visible to this identity): exactly
/// `object.not_found`, not any other missing thing (an upload, a text). An object deleted earlier
/// in the same order is not found for [`Host::get`] and [`Host::ends`].
pub(crate) fn is_not_found(e: &str) -> bool {
    error_id(e).as_deref() == Some("object.not_found")
}

/// Whether a kernel error ends the order for good: a failure in the database aborts its transaction,
/// and every further read or write of the order fails as well (`order.aborted`), so the module
/// passes such an error on instead of going on. The kernel names them: `order.retry` (a lock wait
/// that ran out, a deadlock), `order.aborted`, `value.not_unique`, `value.reserved`,
/// `config.exists`, `tx.unsupported`, `module.timeout`, and `internal` (with `sqlstate`, or a
/// connection that failed). Refusals of the kernel's checks (`object.not_found`, `rights.denied`,
/// `room.protected`, a filter refused) abort nothing.
pub(crate) fn aborts(e: &str) -> bool {
    matches!(
        error_id(e).as_deref(),
        Some(
            "order.retry"
                | "order.aborted"
                | "value.not_unique"
                | "value.reserved"
                | "config.exists"
                | "tx.unsupported"
                | "module.timeout"
                | "internal"
        )
    )
}

/// Whether the caller is a clerk in `room`. At a room the kernel answers only `create@ns:Type`, and
/// of the module's profiles only `dms:clerk` may create binders, so the question is
/// `create@dms:Binder` (not `create@dms:Document`, which importers have as well). The one place for
/// this question in `file`, `retry` and `sweepRecords`.
pub fn is_clerk_in(caller: &dyn Host, room: &str) -> Result<bool, String> {
    caller.may(room, &format!("create@{BINDER}"))
}

/// A local name for an object an order creates that no other call in the same order uses. The
/// kernel keeps one namespace of local names for the whole order, across every module, operation
/// and hook; each call runs in a new instance, so a counter alone repeats. The name hashes `parts`,
/// the clock and a counter with keys the standard library draws at random (from the host's random
/// source) in each instance.
pub fn local_ref(host: &dyn Host, prefix: &str, parts: &[&str]) -> String {
    use std::hash::BuildHasher;
    use std::sync::atomic::{AtomicU64, Ordering};
    static CALLS: AtomicU64 = AtomicU64::new(0);
    let key = (parts, host.millis(), CALLS.fetch_add(1, Ordering::Relaxed));
    format!("{prefix}-{:016x}", std::collections::hash_map::RandomState::new().hash_one(key))
}

/// The id the kernel reported for a local name of an order.
pub(crate) fn created(result: &Value, local: &str) -> Result<String, String> {
    result.get(local).and_then(Value::as_str).map(String::from).ok_or_else(|| {
        error(
            "dms.order_result",
            "the kernel did not report a created object",
            json!({ "ref": local }),
        )
    })
}

#[cfg(test)]
mod tests;
