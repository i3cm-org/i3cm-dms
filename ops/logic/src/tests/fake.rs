use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::{Value, json};

use crate::{Host, error};

pub const ID: &str = "00000000-0000-0000-0000-000000000001";

/// The account of the carrier in tests: `me` of every fake unless `me` is set, and `created_by`
/// of the loose objects the module created.
pub const CARRIER_ACCOUNT: &str = "acct-carrier";

/// The fields of an earlier version that the named filter `upgradeChannelFaults` asks for, besides
/// `state = 'failing'`, in its order.
pub const CHANNEL_FAULT_FILTER_FIELDS: [&str; 8] = [
    "failingSince",
    "lastErrorAt",
    "lastError",
    "lastErrorText",
    "lastErrorBy",
    "errorRun",
    "rejectedOpen",
    "lastRejectedAt",
];

/// A host in one identity: serves object views it can read (each end cut at 100 ids and named in
/// `referencesTruncated`, as the kernel does), `ends` per object and end, one query result, and
/// records the orders; every order answers with `created`. Errors come in the kernel's JSON form.
#[derive(Default)]
pub struct Fake {
    /// A clock for time budgets: the time of the next reading in ms (`None`: no clock); each
    /// reading advances it by `tick_ms`.
    pub clock: Cell<Option<u64>>,
    pub tick_ms: u64,
    /// What a query by a named filter (`@ns:name`) costs on the clock, in ms (a large stock's
    /// search).
    pub query_ms: u64,
    /// What a query by one named filter costs on the clock, in ms, instead of `query_ms`.
    pub query_ms_for: Vec<(String, u64)>,
    /// For each reading of the clock, the length of `trace` at that time.
    pub clock_reads: RefCell<Vec<usize>>,
    pub views: HashMap<String, Value>,
    pub images: Vec<String>,
    /// Ids at other ends, by end name (any object).
    pub ends_by: HashMap<String, Vec<String>>,
    /// Ids at an end of one object, by `(id, end)`; before `images` and `ends_by`, and those before
    /// the full list in the stored view.
    pub ends_of: HashMap<(String, String), Vec<String>>,
    pub query_items: Vec<Value>,
    pub created: Value,
    pub orders: RefCell<Vec<Value>>,
    pub queries: RefCell<Vec<Value>>,
    /// `{name: id}` for `rooms`; null means the module has no rooms here.
    pub rooms: Value,
    /// Arts `may` answers true for on any object, e.g. `write@dms:Rendition`.
    pub may: Vec<String>,
    /// `(id, art)` pairs `may` answers true for on that object only.
    pub may_on: Vec<(String, String)>,
    /// Every order fails with this error (recorded first, as the kernel aborts the whole order).
    pub fail_orders: Option<String>,
    /// An order failed; the kernel fails the whole call even if the code went on.
    pub poisoned: Cell<bool>,
    /// Ids this identity knows as rooms. At a room the kernel answers only `create@ns:Type`: a
    /// type right such as `write@ns:Type` asked there is `false`, whatever `may` lists.
    pub room_ids: Vec<String>,
    /// When set, the types this identity has `place` and `remove` for: an order places, moves or
    /// removes an object only if `*` or one of the object's original types is listed, as the
    /// kernel checks since 0.13.0-beta.3: an original type is an explicit type of its view that was
    /// not attached later (a type entry with `"later": true`, or one attached in the open call);
    /// types attached later, facets and failure types never count, and the parts (`images`,
    /// `parts`) follow without a check of their own (`rights.denied` otherwise).
    pub moves: Option<Vec<String>>,
    /// Texts by `(id, text type)` for `text`.
    pub texts: HashMap<(String, String), String>,
    /// A query of these types fails with this error (a kernel that refuses a filter).
    pub refuse_where: Option<(String, String)>,
    /// When set, `place`, `move` and `remove` in orders change the rooms `get` reports for the
    /// object, as the kernel does (`object.not_in_room` for a room it does not lie in,
    /// `object.last_room` for its last one).
    pub track_rooms: bool,
    /// Rooms changed by orders, when `track_rooms` is set.
    pub moved: RefCell<HashMap<String, Vec<String>>>,
    /// When set, reads see the `place` and `remove` operations ordered so far (the kernel's reads
    /// see the open order): a place adds a placement of origin `own`, a remove ends it, and
    /// `rooms` follows.
    pub live_placements: bool,
    /// The account of this identity; [`CARRIER_ACCOUNT`] when empty.
    pub me: String,
    /// When set, a query of a type that is no record type answers the items carrying the type
    /// (attached types included) that match the filter expression, if one is given.
    pub typed_queries: bool,
    /// An order with an operation at this object fails with this error, as a write the module
    /// cannot foresee (a lock someone holds on the object). An operation is at the object it
    /// changes: its `id`, the holder `from` of a link, or the local name `ref` of a create. The
    /// target `to` of a link is not: as in the kernel, a lock does not stop linking to an object.
    pub fail_at: Option<(String, String)>,
    /// More objects as `fail_at`, each with its error.
    pub fail_on: Vec<(String, String)>,
    /// When set, this identity's type rights as `art@type` (in every room), and its orders are
    /// checked as the kernel checks them, operation by operation: `create` needs `create` on each
    /// type; `place` and `move` need `place` on each explicit type of the object, or `create` for an
    /// object created earlier in the same call (by any identity), and `move` also `remove` for an
    /// object from before the call; `link` needs `write` on the holder's type (`create` suffices for
    /// an object of the call) and `read` on the target's type, or `write` (`create`) when the
    /// target's end is a datum too (`@partOf`); `remove` needs `remove` on each explicit type of an
    /// object from before the call; `hold` needs `write` on one of the object's types.
    /// Failures answer `rights.denied` with `art`, `type` and `op_index` (counted in that order).
    /// Types unknown to the test host are not checked.
    pub rights: Option<Vec<String>>,
    /// A query of one of these types fails with `type.unknown`, as the kernel answers for a type
    /// no installed module declares.
    pub unknown_types: Vec<String>,
    /// Ids whose reading fails with an error other than "not found".
    pub fail_get: Vec<String>,
    /// When set, the kernel's read rule for this identity (opt-in per test): it sees an object only
    /// when it may read at least one of the object's types (those of its view and those attached
    /// in the open call), sees only those types and parts, and its view's `rooms` lists rooms only
    /// when `base:Room` is among the types (rights at the root room: all rooms), else only the rooms
    /// of `room_reads`.
    pub reads: Option<Vec<String>>,
    /// When set, `get` of an id this identity has no view of answers a bare object (`{id}`)
    /// instead of `object.not_found`: a caller that reads every object of the tenant, for the id
    /// lists of `upgradeStock`.
    pub reads_all_ids: bool,
    /// With `reads` and without `base:Room` among them: the rooms this identity may read `base:Room`
    /// in or has an assignment in, decided per room, as the kernel lists an object's rooms.
    pub room_reads: Vec<String>,
    /// When set, orders change what this identity reads afterwards, as the kernel's reads see the
    /// open order ([`Fake::apply`]): `update`, `attach`, `detach` (of a type the object does not
    /// carry: `type.not_attached`, which fails the call), `delete` and `text`; and the module's
    /// after-hooks run per operation inside the order, as the kernel runs them: `onText` after a
    /// write or end of `dms:md`, `onContent` after `content`. Objects are read from `views`, then
    /// from `query_items`.
    pub live: bool,
    /// What this identity did, in order: `get <id>`, `ends <id> <end>`, `order <first op>`.
    pub trace: RefCell<Vec<String>>,
    /// The objects read with `get-with` and the ends named (each also in `trace` as `get <id>`).
    pub withs: RefCell<Vec<(String, Vec<String>)>>,
    /// When set, a query answers `next` for every full page, also the last one, as the kernel may:
    /// the page after it is then empty.
    pub next_on_full_page: bool,
    /// The objects as changed by orders, when `live` is set; shared by the identities of one call
    /// ([`Fake::share_live`]), whose reads all see the open order.
    pub state: Rc<RefCell<HashMap<String, Value>>>,
    /// Texts written by orders, when `live` is set (`None`: ended).
    pub live_texts: Rc<RefCell<LiveTexts>>,
    /// `may` answers `false` for every art on `tasks:Task` (a tenant without the module `tasks`, or
    /// a carrier without the rights); otherwise `true`, unless `rights` decides.
    pub tasks_denied: bool,
    /// The kernel since 0.13.0-alpha.2: a re-attached type starts empty. Without it (the default),
    /// the fake behaves as the kernels before: a detached type's values are kept
    /// ([`Fake::detached`]) and an `attach` revives every one it leaves out; one it names as `null`
    /// is cleared.
    pub fresh_attach: bool,
    /// With `reads`, the kernel's rule since 0.13.0-alpha.2 that every operation on an existing
    /// object needs read on it first (`object.not_found` otherwise, before any right is looked
    /// at): the object of `update`, `attach`, `detach`, `delete`, `freeze`, `hold`, `place`,
    /// `move`, `remove`, `content`, `text` and of `unlink` by end, and both ends of `link`. An
    /// object created in the call counts as readable, and so does one this identity attached a type
    /// it reads to earlier in the same order.
    pub read_first: bool,
    /// When set, `all_types` fails as a host without the carrier that reads every type.
    pub types_fail: bool,
    /// When set, the module's `before` hook `guardChannel` runs for each `attach` of `dms:Channel`
    /// in this identity's orders, as the kernel runs it (event `create`, in the writer's identity),
    /// with these accounts as the carriers it lets through; a refusal fails the order.
    pub guard_carriers: Option<Vec<String>>,
    /// The values of detached types, per object and type, shared with [`Fake::share_live`].
    pub detached: Rc<RefCell<Detached>>,
    /// Live references of other objects, as `(holder, type, field, target)`: `blockers` answers
    /// them, and an order is refused with `object.referenced` when one of them points into what
    /// the orders of this identity deleted (with the parts and images of the deleted, from their
    /// views), held by an object outside that set and not frozen, as the kernel checks at the end
    /// of the order. The links of the module's own records (`dms:RenderRecord.document`,
    /// `dms:UnpackRecord.document`) to a document with content, or to one no longer there, do not
    /// refuse: the hook `onGone`, which the test host does not run, takes them. An `unlink` by end of the holder ends its references at that end.
    pub referrers: RefCell<Vec<(String, String, String, String)>>,
    /// Holders of `referrers` this identity may not read: `blockers` counts them in `more_hidden`
    /// only.
    pub hidden_referrers: Vec<String>,
    /// `blockers` answers with this error (a trial refused for another reason).
    pub refuse_blockers: Option<String>,
    /// `blockers` answers questions about at most this many ids with an error (a trial refused for
    /// another reason, met only by the smaller questions of halving); 0: never.
    pub refuse_small_blockers: usize,
    /// The ids `blockers` was asked, per question.
    pub blockers_asked: RefCell<Vec<Vec<String>>>,
    /// Objects the orders of this identity deleted.
    pub deleted_by_orders: RefCell<std::collections::HashSet<String>>,
    /// Pending kernel API: the ids of the holders of each seat, by `(room, seat)`; `seat_holders`
    /// answers them as `{"seats": [{"name", "holders": [{"id", "type"}]}]}` (type `group` for ids
    /// starting with `g-`, else `account`); `seat` and `unseat` in orders change them (idempotent
    /// seat; `seat.not_holder` for an unseat of a holder not seated).
    pub seats: RefCell<HashMap<(String, String), Vec<String>>>,
    /// Pending kernel API: `(id, art)` pairs `may_caller` answers true for (the caller of the
    /// operation).
    pub may_caller_on: Vec<(String, String)>,
    /// The order runs for an agent a person invited: the kernel refuses `seat` and `unseat` in it
    /// (`grant.reserved`, reason `delegated`). Not a question the module can ask; set on the
    /// identity whose orders carry the `seat` and `unseat`.
    pub delegated: bool,
    /// Holders a `seat` operation passes over without an error (a seat the kernel did not take,
    /// for whatever reason): the order goes through, the holder is not seated.
    pub seat_ignored: Vec<String>,
    /// Kernel feature `host-room-protection`: rooms protected against writing, each with the room
    /// that protects it (itself or one above it); `room_protection` answers them as protected.
    pub protected: Vec<(String, String)>,
    /// A kernel without the feature `room-kind-later`: a room without a kind takes none from an
    /// update (`room.kind_fixed`), as outside a lifecycle hook there.
    pub kind_later_missing: bool,
    /// `room_protection` answers `room.unknown` for every room (an identity that neither reads
    /// the room nor may protect it).
    pub protection_unknown: bool,
    /// The rooms `room_protection` was asked about, in order.
    pub protection_asked: RefCell<Vec<String>>,
}

/// Ends of the types of the fake's objects that carry the names of ends of `tasks:Task`:
/// `concerns` of `dms:Document`, `parent` of `base:Room`.
pub const SHARED_ENDS: [(&str, &str); 2] = [(crate::DOCUMENT, "concerns"), (crate::ROOM, "parent")];

/// Whether another type of the object `v` has an end named `end` ([`SHARED_ENDS`]).
pub fn owns_end(v: &Value, end: &str) -> bool {
    SHARED_ENDS.iter().any(|(t, e)| *e == end && crate::view::has_type(v, t))
}

// the marks `tasks` 0.8 puts on an open task (`@requires(Task)`), detached with `tasks:Task`
use crate::task::TASK_MARKS;

/// The values of detached types, by object id and type.
pub type Detached = HashMap<(String, String), serde_json::Map<String, Value>>;

/// Whether the test files' hosts run with the read model (orders applied, after-hooks run): the
/// default. A test whose expectations predate it (each operation's own ops only) opts out first.
pub fn read_model() -> bool {
    !READ_MODEL_OFF.with(Cell::get)
}

/// Opts the test on this thread out of the read model (see [`read_model`]) while the guard lives;
/// dropping it at the end of the test turns the read model on again, also where tests share a
/// thread.
#[must_use]
pub fn without_read_model() -> ReadModelOff {
    READ_MODEL_OFF.with(|c| c.set(true));
    ReadModelOff
}

/// The guard of [`without_read_model`].
pub struct ReadModelOff;

impl Drop for ReadModelOff {
    fn drop(&mut self) {
        READ_MODEL_OFF.with(|c| c.set(false));
    }
}

/// Texts by `(id, text type)`, `None` when ended.
pub type LiveTexts = HashMap<(String, String), Option<String>>;

thread_local! {
    /// Whether the test on this thread asked for the fake without its read model.
    static READ_MODEL_OFF: Cell<bool> = const { Cell::new(false) };
    /// The objects created in the current call, with their types: one order of the call, whatever
    /// identity ordered them.
    static CALL: RefCell<HashMap<String, Vec<String>>> = RefCell::new(HashMap::new());
    /// Whether a call is open ([`new_call`] up to the end of [`atomically`]): only then are local
    /// names and ended texts checked across the orders of the call.
    static OPEN: Cell<bool> = const { Cell::new(false) };
    /// The local names used in the open call, by every identity: the kernel keeps one namespace of
    /// them for all orders and hooks of a call.
    static REFS: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
    /// Objects deleted in the open call.
    static DELETED: RefCell<std::collections::HashSet<String>> = RefCell::new(std::collections::HashSet::new());
    /// Texts written (`true`) or ended (`false`) in the open call, by `(id, text type)`.
    static TEXTS: RefCell<HashMap<(String, String), bool>> = RefCell::new(HashMap::new());
    /// Types attached in the open call, by object: reads in the same call see them, as the kernel's
    /// reads see the open order.
    static ATTACHED: RefCell<HashMap<String, Vec<String>>> = RefCell::new(HashMap::new());
}

/// Starts a new call: forgets the objects, local names and ended texts of the call before, and
/// checks from now on, as the kernel does, that
/// - a local name is used once in all orders of the call (`order.duplicate_ref` otherwise);
/// - a text that is ended exists (`text.none` otherwise): written before in the call, or listed
///   in the object's view (`texts`) or in `texts` of the host and not ended before in the call. Ending `dms:md`
///   runs the module's hook on `md` within the order, and the hook ends `dms:mdplain`: the test
///   host ends `mdplain` with it. The hook also creates the rendering record of a renderable
///   document that has none (no record among `query_items` or created in the call, none deleted
///   in the call): the test host takes its local name `dms-rr-<id>`, so a later create of the same
///   name in the call fails.
///
/// [`atomically`] starts a call and closes it at its end.
pub fn new_call() {
    CALL.with(|c| c.borrow_mut().clear());
    REFS.with(|c| c.borrow_mut().clear());
    TEXTS.with(|c| c.borrow_mut().clear());
    DELETED.with(|c| c.borrow_mut().clear());
    ATTACHED.with(|c| c.borrow_mut().clear());
    OPEN.with(|o| o.set(true));
}

/// Subtypes of the module's types that other modules declare, as `(subtype, supertype)`: the
/// kernel answers `write@ns:Type` also for an object of a subtype.
const SUPERTYPES: [(&str, &str); 2] = [("mail:Mail", "dms:Document"), ("mail:MailAttachment", "dms:Document")];

/// Types of accounts whose parts the test host shows only with `read` on that very type (see
/// [`Fake::rights`]).
const PER_PART_TYPES: [&str; 5] = [
    "base:Carrier",
    "base:Account",
    "base:AgentAccount",
    "base:PersonAccount",
    "base:Registered",
];

/// Ends whose target end is a datum too (`@partOf`): linking needs `write` on the target.
const DATUM_TARGETS: [&str; 2] = ["dms:Document.container", "dms:Image.document"];

/// Target types of references whose targets the test host may not know.
const TARGET_TYPES: [(&str, &str); 8] = [
    ("base:Room.parent", "base:Room"),
    ("dms:ScanSource.room", "base:Room"),
    ("dms:ScanSource.readers", "base:Carrier"),
    ("dms:Document.source", "dms:ScanSource"),
    ("dms:Channel.channelRoom", "base:Room"),
    ("dms:Channel.channelReaders", "base:Carrier"),
    ("dms:Document.channel", "dms:Channel"),
    ("dms:Channel.channelReleased", "dms:Document"),
];

/// Ids the kernel lists per end in an object view.
pub const VIEW_ENDS: usize = 100;

impl Fake {
    /// The named filters `@dms:upgrade…` of the catalog for the object `v`, as their text states:
    /// attached types, frozen, content and its media type, `md`, and the reverse ends
    /// `renderRecord` and `unpackRecord` (a record linking the document by `document`).
    pub fn upgrade_filter(&self, name: &str, v: &Value) -> bool {
        let id = v["id"].as_str().unwrap_or("");
        let linked = |t: &str| {
            self.views
                .values()
                .any(|r| crate::view::has_type(r, t) && r["references"]["document"].as_array().is_some_and(|a| a.iter().any(|x| x == id)))
        };
        let frozen = crate::view::is_frozen(v);
        let content = v.get("content").is_some_and(Value::is_object);
        match name {
            "Rendition" => crate::view::has_type(v, crate::RENDITION) && !(frozen && linked(crate::RENDER_RECORD)),
            "UnpackAttempt" => crate::view::has_type(v, crate::UNPACK) && !(frozen && linked(crate::UNPACK_RECORD)),
            "UnpackState" => {
                crate::view::attribute(v, crate::DOCUMENT, "unpackState").is_some_and(|x| !x.is_null())
                    && !(frozen && linked(crate::UNPACK_RECORD))
            }
            // since 0.8.0-alpha.2 every document with content: the step decides per document
            "MissingRecord" => content,
            // `archiveId.exists() and archiveSha256.empty() and not(_frozen = true)`
            "ArchiveHashes" => {
                !frozen
                    && crate::view::attribute(v, crate::DOCUMENT, "archiveId").is_some_and(|x| !x.is_null())
                    && crate::view::attribute(v, crate::DOCUMENT, "archiveSha256").is_none_or(Value::is_null)
            }
            "OpenRuns" | "UnpackPending" | "UnpackLogs" => {
                let at = |n: &str| crate::view::attribute(v, crate::UNPACK_RECORD, n).and_then(Value::as_str);
                let (state, outcome) = (at("unpackState"), at("unpackOutcome"));
                match name {
                    "OpenRuns" => outcome == Some("partial") || matches!(state, Some("waiting" | "stale")),
                    "UnpackPending" => state.is_none() && !matches!(outcome, Some("partial" | "ok" | "empty" | "skipped")),
                    _ => state.is_none() && matches!(outcome, Some("ok" | "empty" | "skipped")),
                }
            }
            "Mdplain" => crate::view::has_text(v, crate::TEXT_MD),
            "Channel" => {
                !frozen
                    && v["references"]["source"].as_array().is_some_and(|a| !a.is_empty())
                    && v["references"]["channel"].as_array().is_none_or(|a| a.is_empty())
            }
            // `channel.exists() and not(_room.channel.exists()) and not(_frozen = true)`: in no room
            // a channel of the test host links at `channelRoom`
            "InputRender" => crate::view::attribute(v, crate::RENDER_RECORD, "inputSha256").is_none(),
            "InputUnpack" => crate::view::attribute(v, crate::UNPACK_RECORD, "inputSha256").is_none(),
            "ContentPending" => crate::view::attribute(v, crate::DOCUMENT, "contentPending").is_some_and(|x| !x.is_null()),
            "ContentHash" => !frozen && crate::view::attribute(v, crate::DOCUMENT, "contentHash").is_some_and(|x| !x.is_null()),
            "Room" => {
                let rooms = self.moved.borrow().get(id).cloned().unwrap_or_else(|| crate::view::rooms_of(v));
                let channel_room = |r: &String| {
                    self.views
                        .values()
                        .any(|c| crate::view::has_type(c, crate::CHANNEL) && crate::view::listed(c, "channelRoom").contains(r))
                };
                !frozen && v["references"]["channel"].as_array().is_some_and(|a| !a.is_empty()) && !rooms.iter().any(channel_room)
            }
            // `channel.formerRooms.exists()`, `formerRooms.exists()` (the channel as orders left it)
            "MovedDocuments" => crate::view::listed(v, "channel")
                .iter()
                .any(|c| self.current(c).is_some_and(|cv| !crate::channel::former_rooms(&cv).is_empty())),
            "MovedChannels" => crate::view::has_type(v, crate::CHANNEL) && !crate::channel::former_rooms(v).is_empty(),
            // the step `tasks`: as the catalog states them (the agreement of the two record filters
            // with the code is a test of its own)
            // `((run.exists() and not(run < 3)) or state = 'failing') and channelRoom.exists()`
            "TaskChannels" => {
                let run = crate::view::attribute(v, crate::CHANNEL_FAULT, "run").and_then(Value::as_i64);
                (run.is_some_and(|r| r >= 3)
                    || crate::view::attribute(v, crate::CHANNEL, "state").and_then(Value::as_str) == Some("failing"))
                    && v["references"]["channelRoom"].as_array().is_some_and(|a| !a.is_empty())
            }
            // as the catalog states it (`state = 'failing' or <field>.exists() or …`; the
            // agreement with module.ts is a test of its own): the list `rejectedCases` is no term
            "ChannelFaults" => {
                crate::view::has_type(v, crate::CHANNEL)
                    && (crate::view::attribute(v, crate::CHANNEL, "state").and_then(Value::as_str) == Some("failing")
                        || CHANNEL_FAULT_FILTER_FIELDS
                            .iter()
                            .any(|f| crate::view::attribute(v, crate::CHANNEL, f).is_some_and(|x| !x.is_null())))
            }
            "TaskRenderRecords" => crate::task::given_up(crate::RENDER_RECORD, |n| crate::view::attribute(v, crate::RENDER_RECORD, n)),
            "TaskUnpackRecords" => crate::task::given_up(crate::UNPACK_RECORD, |n| crate::view::attribute(v, crate::UNPACK_RECORD, n)),
            "TaskMarks" => {
                crate::view::attribute(v, crate::UPGRADE_FAILURE, "tries")
                    .and_then(Value::as_i64)
                    .is_some_and(|t| t >= 3)
                    && crate::view::attribute(v, crate::UPGRADE_FAILURE, "acceptedAt").is_none_or(Value::is_null)
            }
            other => panic!("the test host does not know the filter upgrade{other}"),
        }
    }

    /// A host that can read one object, the one with id `ID`.
    pub fn new(view: Value) -> Self {
        let mut f = Fake::default();
        f.views.insert(ID.into(), view);
        f
    }
    pub fn with(mut self, id: &str, view: Value) -> Self {
        self.views.insert(id.into(), view);
        self
    }
    pub fn creating(mut self, created: Value) -> Self {
        self.created = created;
        self
    }
    /// The level of object `id` below the outermost whole of its `container` links, from the stored
    /// views (an unknown object, as one created in the open order, is a whole; a circle ends it).
    pub fn part_level(&self, id: &str) -> usize {
        let mut level = 0;
        let mut at = id.to_string();
        while let Some(v) = self.views.get(&at) {
            match crate::view::listed(v, crate::END_CONTAINER).into_iter().next() {
                Some(c) if level < 64 => {
                    level += 1;
                    at = c;
                }
                _ => break,
            }
        }
        level
    }
    /// All operations of all orders, in order.
    pub fn ops(&self) -> Vec<Value> {
        self.orders
            .borrow()
            .iter()
            .flat_map(|o| o.get("ops").unwrap_or(o).as_array().cloned().unwrap_or_default())
            .collect()
    }
}

/// Runs an operation as the kernel does: everything all identities order belongs to one order of
/// the call, without savepoints. When the operation answers with an error, or an order of it failed
/// (even if the code caught the error), all of it is discarded and the call fails.
pub fn atomically<T>(hosts: &[&Fake], op: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    new_call();
    let marks: Vec<usize> = hosts.iter().map(|h| h.orders.borrow().len()).collect();
    for h in hosts {
        h.poisoned.set(false);
    }
    let mut out = op();
    OPEN.with(|o| o.set(false));
    if out.is_ok() && hosts.iter().any(|h| h.poisoned.get()) {
        out = Err(error("order.failed", "an order of the call failed", json!({})));
    }
    if out.is_err() {
        for (h, m) in hosts.iter().zip(marks) {
            h.orders.borrow_mut().truncate(m);
        }
    }
    out
}

impl Host for Fake {
    fn me(&self) -> Result<String, String> {
        Ok(if self.me.is_empty() {
            CARRIER_ACCOUNT.into()
        } else {
            self.me.clone()
        })
    }
    fn get_with_view(&self, id: &str, ends: &[&str]) -> Result<Value, String> {
        self.withs
            .borrow_mut()
            .push((id.to_string(), ends.iter().map(|e| e.to_string()).collect()));
        let mut v = self.get_view(id)?;
        // only the named ends, as the kernel reports them
        if let Some(r) = v.get_mut("references").and_then(Value::as_object_mut) {
            r.retain(|k, _| ends.contains(&k.as_str()));
        }
        if let Some(t) = v.get_mut("referencesTruncated").and_then(Value::as_array_mut) {
            t.retain(|e| e.as_str().is_some_and(|e| ends.contains(&e)));
        }
        Ok(v)
    }
    fn get_view(&self, id: &str) -> Result<Value, String> {
        self.trace.borrow_mut().push(format!("get {id}"));
        if self.fail_get.iter().any(|f| f == id) {
            return Err(error("kernel.unavailable", "the read failed", json!({ "id": id })));
        }
        // an image listed in `images` or at the end `images` of a view, without a view of its own:
        // a plain image, not frozen
        let plain_image = || {
            let listed = self.images.iter().any(|i| i == id)
                || self
                    .views
                    .values()
                    .any(|v| crate::view::listed(v, "images").iter().any(|i| i == id));
            listed.then(|| json!({ "id": id, "types": [{ "type": "dms:Image" }] }))
        };
        if self.live && self.state.borrow().get(id).is_some_and(Value::is_null) {
            // as kernel 0.13.0-beta.2: an object that existed before the order and was deleted in
            // it is answered as it was before, marked `deleted`; one the order created is not found
            let before = self
                .views
                .get(id)
                .cloned()
                .or_else(|| self.query_items.iter().find(|v| v["id"] == id).cloned());
            return match before {
                Some(mut v) => {
                    v["deleted"] = json!(true);
                    Ok(v)
                }
                None => Err(error("object.not_found", "no object under this id", json!({ "id": id }))),
            };
        }
        let live = self.live.then(|| self.state.borrow().get(id).cloned()).flatten().or_else(|| {
            self.live
                .then(|| self.query_items.iter().find(|v| v["id"] == id).cloned())
                .flatten()
                .filter(|_| !self.views.contains_key(id))
        });
        // the kernel answers an unknown id as an object the reader may not read: one answer
        let mut v = live
            .or_else(|| self.views.get(id).cloned())
            .or_else(plain_image)
            .or_else(|| self.reads_all_ids.then(|| json!({ "id": id, "types": [] })))
            .ok_or_else(|| error("object.not_found", "no object under this id", json!({ "id": id })))?;
        if let Some(rooms) = self.moved.borrow().get(id) {
            v["rooms"] = json!(rooms);
        }
        if self.live_placements {
            for op in self.ops().iter().filter(|o| o["id"] == id) {
                let room = op["room"].clone();
                let Some(p) = v.get_mut("placements").and_then(Value::as_array_mut) else {
                    continue;
                };
                match op["op"].as_str() {
                    Some("place") => p.push(json!({ "room": room, "origin": "own" })),
                    Some("remove") => {
                        if let Some(at) = p.iter().position(|x| x["room"] == room && x["origin"] == "own") {
                            p.remove(at);
                        }
                    }
                    _ => continue,
                }
                let mut rooms: Vec<Value> = vec![];
                for x in p.iter() {
                    if !rooms.contains(&x["room"]) {
                        rooms.push(x["room"].clone());
                    }
                }
                v["rooms"] = json!(rooms);
            }
        }
        if let Some(reads) = &self.reads {
            let attached = if OPEN.with(Cell::get) {
                ATTACHED.with(|a| a.borrow().get(id).cloned()).unwrap_or_default()
            } else {
                vec![]
            };
            for t in attached {
                if !crate::view::has_type(&v, &t) {
                    if let Some(a) = v.get_mut("types").and_then(Value::as_array_mut) {
                        a.push(json!({ "type": t }));
                    } else {
                        v["types"] = json!([{ "type": t }]);
                    }
                }
            }
            let readable = |x: &Value| {
                x.get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| reads.iter().any(|r| r == t || r == "*"))
            };
            let any = v.get("types").and_then(Value::as_array).is_some_and(|a| a.iter().any(readable));
            if !any {
                return Err(error("object.not_found", "no object under this id", json!({ "id": id })));
            }
            for key in ["types", "parts"] {
                if let Some(a) = v.get_mut(key).and_then(Value::as_array_mut) {
                    a.retain(readable);
                }
            }
            if !reads.iter().any(|r| r == crate::ROOM || r == "*") {
                let listed: Vec<Value> = crate::view::rooms_of(&v)
                    .into_iter()
                    .filter(|r| self.room_reads.contains(r))
                    .map(Value::from)
                    .collect();
                v["rooms"] = Value::Array(listed);
            }
        }
        // the kernel's rights hold per part of an object, with no cover from a supertype: with
        // `rights` set, a type of accounts is shown (in `types` and `parts`) only to an identity
        // with `read` on that very type, and an account with none of them readable is not found
        if let Some(rights) = &self.rights {
            let readable = |t: &str| !PER_PART_TYPES.contains(&t) || rights.iter().any(|r| r == &format!("read@{t}"));
            let mut shown = false;
            let mut hidden = false;
            for key in ["types", "parts"] {
                if let Some(a) = v.get_mut(key).and_then(Value::as_array_mut) {
                    a.retain(|x| {
                        let t = x.get("type").and_then(Value::as_str).unwrap_or("");
                        let keep = readable(t);
                        hidden |= !keep;
                        shown |= keep && key == "types";
                        keep
                    });
                }
            }
            if hidden && !shown {
                return Err(error("object.not_found", "no object under this id", json!({ "id": id })));
            }
        }
        let mut cut = vec![];
        if let Some(refs) = v.get_mut("references").and_then(Value::as_object_mut) {
            for (end, ids) in refs.iter_mut() {
                if let Some(a) = ids.as_array_mut().filter(|a| a.len() > VIEW_ENDS) {
                    a.truncate(VIEW_ENDS);
                    cut.push(json!(end));
                }
            }
        }
        if !cut.is_empty() {
            let listed = v.get("referencesTruncated").and_then(Value::as_array).cloned().unwrap_or_default();
            for e in listed {
                if !cut.contains(&e) {
                    cut.push(e);
                }
            }
            v["referencesTruncated"] = json!(cut);
        }
        Ok(v)
    }
    fn ends_view(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        self.trace.borrow_mut().push(format!("ends {id} {end}"));
        let stored = self.views.get(id).map(|v| crate::view::listed(v, end));
        let ids: Vec<String> = if let Some(ids) = self.ends_of.get(&(id.to_string(), end.to_string())) {
            ids.clone()
        } else if end == "images" && !self.images.is_empty() {
            self.images.clone()
        } else if let Some(ids) = self.ends_by.get(end) {
            ids.clone()
        } else {
            stored.unwrap_or_else(|| panic!("no ends {end} at {id}"))
        };
        Ok(json!(ids.iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>()))
    }
    /// Pages `query_items` by `after` (an id) and `limit`, like the kernel. For the record types the
    /// filter expression is evaluated ([`matches_where`]) on the items of that type; for other types
    /// every item that is not a record is an answer (the tests give the hits).
    fn query(&self, type_: &str, filter: &Value) -> Result<Value, String> {
        self.queries.borrow_mut().push(filter.clone());
        if let Some(t) = self.clock.get()
            && filter.get("where").and_then(Value::as_str).is_some_and(|w| w.starts_with('@'))
        {
            let w = filter["where"].as_str().unwrap_or("");
            let cost = self.query_ms_for.iter().find(|(f, _)| f == w).map_or(self.query_ms, |(_, c)| *c);
            self.clock.set(Some(t + cost));
        }
        if self.unknown_types.iter().any(|t| t == type_) {
            return Err(error("type.unknown", "no such type", json!({ "type": type_ })));
        }
        let filtered: Vec<Value>;
        // with `live`, the items as orders changed them; deleted ones are gone
        let base: Vec<Value> = if self.live {
            let state = self.state.borrow();
            self.query_items
                .iter()
                .filter_map(|v| match v["id"].as_str().and_then(|i| state.get(i)) {
                    Some(x) if x.is_null() => None,
                    Some(x) => Some(x.clone()),
                    None => Some(v.clone()),
                })
                .collect()
        } else {
            self.query_items.clone()
        };
        // as the kernel: a query never answers a deleted object (marked as `get_view` shows it)
        let base: Vec<Value> = base.into_iter().filter(|v| !crate::is_deleted_view(v)).collect();
        let named = filter
            .get("where")
            .and_then(Value::as_str)
            .and_then(|w| w.strip_prefix("@dms:upgrade"));
        let items: &[Value] = if let Some(name) = named {
            // the named filters of `upgradeStock`, evaluated as the catalog states them
            filtered = base
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && self.upgrade_filter(name, v))
                .cloned()
                .collect();
            &filtered
        } else if [crate::RENDER_RECORD, crate::UNPACK_RECORD, crate::UPGRADE_FAILURE].contains(&type_) {
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            if let Some((t, e)) = &self.refuse_where
                && w.contains(t.as_str())
            {
                return Err(e.clone());
            }
            filtered = base
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && matches_where(v, type_, w))
                .cloned()
                .collect();
            &filtered
        } else if filter.get("where").and_then(Value::as_str).is_some_and(|w| w.contains("looseOf")) {
            // loose objects: by their own type and the filter expression
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            if let Some((t, e)) = &self.refuse_where
                && w.contains(t.as_str())
            {
                return Err(e.clone());
            }
            filtered = base
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && matches_where(v, type_, w))
                .cloned()
                .collect();
            &filtered
        } else if filter
            .get("where")
            .and_then(Value::as_str)
            .is_some_and(|w| w.contains("_content.sha256"))
        {
            // the duplicate search: by the kernel's fields of the content
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            filtered = base.iter().filter(|v| matches_where(v, type_, w)).cloned().collect();
            &filtered
        } else if self.typed_queries {
            let w = filter.get("where").and_then(Value::as_str).unwrap_or("");
            filtered = base
                .iter()
                .filter(|v| crate::view::has_type(v, type_) && (w.is_empty() || matches_where(v, type_, w)))
                .cloned()
                .collect();
            &filtered
        } else {
            // the records are found by their own type only
            filtered = base
                .iter()
                .filter(|v| {
                    ![crate::RENDER_RECORD, crate::UNPACK_RECORD]
                        .iter()
                        .any(|t| crate::view::has_type(v, t))
                })
                .cloned()
                .collect();
            &filtered
        };
        // the filter key `room` (kernel feature `query-room`): only objects placed in that room
        let in_room: Vec<Value>;
        let items: &[Value] = match filter.get("room").and_then(Value::as_str) {
            Some(r) => {
                in_room = items
                    .iter()
                    .filter(|v| crate::view::rooms_of(v).iter().any(|x| x == r))
                    .cloned()
                    .collect();
                &in_room
            }
            None => items,
        };
        let limit = filter.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize;
        let start = match filter.get("after").and_then(Value::as_str) {
            // ordered by id: after an id that has left the answers, the next greater one
            Some(a) => items.iter().position(|v| v["id"] == a).map_or_else(
                || items.iter().position(|v| v["id"].as_str() > Some(a)).unwrap_or(items.len()),
                |p| p + 1,
            ),
            None => 0,
        };
        let page: Vec<Value> = items.iter().skip(start).take(limit).cloned().collect();
        let next = if start + page.len() < items.len() || (self.next_on_full_page && limit > 0 && page.len() == limit) {
            page.last().map(|v| v["id"].clone())
        } else {
            None
        };
        Ok(json!({ "items": page, "next": next }))
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        let is_room = self.room_ids.iter().any(|r| r == id) || self.views.get(id).is_some_and(|v| crate::view::has_type(v, crate::ROOM));
        // at a room the kernel answers only `create@ns:Type`
        if is_room && !art.starts_with("create@") {
            return Ok(false);
        }
        let listed = |art: &str| self.may.iter().any(|a| a == art) || self.may_on.iter().any(|(i, a)| i == id && a == art);
        // the types of the object as this identity reads it (also as an open order changed it)
        let types: Vec<String> = self
            .state
            .borrow()
            .get(id)
            .filter(|v| self.live && !v.is_null())
            .cloned()
            .or_else(|| self.views.get(id).cloned())
            .and_then(|v| v.get("types").and_then(Value::as_array).cloned())
            .map(|a| a.iter().filter_map(|t| t["type"].as_str().map(String::from)).collect())
            .unwrap_or_default();
        // as the kernel: a right on one type (`read@T`, `write@T`, `history@T`) is `false` for an
        // object that does not carry the type, itself or as the supertype of one of its types,
        // whatever the identity's rights; tasks have their own rule below. A view without types
        // (or none: the test does not care about the object) carries any type
        let one_type = ["read@", "write@", "history@"].iter().find_map(|p| art.strip_prefix(p));
        if let Some(t) = one_type.filter(|_| !types.is_empty() && !art.ends_with(&format!("@{}", crate::task::TASK))) {
            let is_a = |x: &str| x == t || SUPERTYPES.iter().any(|(sub, sup)| *sub == x && *sup == t);
            if !types.iter().any(|x| is_a(x)) {
                return Ok(false);
            }
        }
        // as the kernel: `write` asks for each explicit type of the object, the task part too, each
        // as `write@ns:Type` would; a foreign part the identity may not write refuses it
        if art == "write" && !types.is_empty() {
            return Ok(types.iter().all(|t| self.may(id, &format!("write@{t}")).unwrap_or(false)));
        }
        if listed(art) {
            return Ok(true);
        }
        if art.ends_with(&format!("@{}", crate::task::TASK)) {
            return Ok(match &self.rights {
                Some(r) => r.iter().any(|x| x == art),
                None => !self.tasks_denied,
            });
        }
        // `write@ns:Type` for one type the object carries (checked above)
        if art.starts_with("write@") {
            return Ok(listed("write"));
        }
        Ok(false)
    }
    fn blockers(&self, ids: &[String]) -> Result<Value, String> {
        self.blockers_asked.borrow_mut().push(ids.to_vec());
        if let Some(e) = &self.refuse_blockers {
            return Err(e.clone());
        }
        if ids.len() <= self.refuse_small_blockers {
            return Err(error("object.not_found", "no such object", json!({})));
        }
        let mut all: Vec<String> = self.deleted_by_orders.borrow().iter().cloned().collect();
        all.extend(ids.iter().cloned());
        let set = self.deleted_set(all);
        let standing = self.standing(&set);
        let hidden = standing.iter().any(|(h, ..)| self.hidden_referrers.contains(h));
        let named: Vec<Value> = standing
            .iter()
            .filter(|(h, ..)| !self.hidden_referrers.contains(h))
            .map(|(h, t, f, x)| json!({ "object": h, "type": t, "field": f, "target": x }))
            .collect();
        Ok(json!({ "total": named.len(), "more_hidden": hidden, "blockers": named }))
    }
    /// Every type of the object, as the carrier `facets` reads them (all types): the view without
    /// the identity's read rule (`reads`, `rights`), with the types attached in the open call.
    fn all_types(&self, id: &str) -> Result<Vec<String>, String> {
        self.trace.borrow_mut().push(format!("types {id}"));
        if self.types_fail {
            return Err(error(
                "dms.types_unknown",
                "the module cannot read every type of the object",
                json!({ "id": id }),
            ));
        }
        let live = self.live.then(|| self.state.borrow().get(id).cloned()).flatten();
        if live.as_ref().is_some_and(Value::is_null) {
            return Err(error("object.not_found", "no object under this id", json!({ "id": id })));
        }
        let v = live
            .or_else(|| self.views.get(id).cloned())
            .or_else(|| self.query_items.iter().find(|v| v["id"] == id).cloned())
            .ok_or_else(|| error("object.not_found", "no object under this id", json!({ "id": id })))?;
        let mut types = crate::view::type_names(&v);
        if OPEN.with(Cell::get) {
            for t in ATTACHED.with(|a| a.borrow().get(id).cloned()).unwrap_or_default() {
                if !types.contains(&t) {
                    types.push(t);
                }
            }
        }
        Ok(types)
    }
    fn millis(&self) -> Option<u64> {
        self.clock_reads.borrow_mut().push(self.trace.borrow().len());
        let t = self.clock.get()?;
        self.clock.set(Some(t + self.tick_ms));
        Some(t)
    }
    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        if let Some(t) = self.live_texts.borrow().get(&(id.to_string(), text_type.to_string())) {
            return t
                .clone()
                .ok_or_else(|| error("object.not_found", "no such text", json!({ "id": id, "textType": text_type })));
        }
        self.texts
            .get(&(id.to_string(), text_type.to_string()))
            .cloned()
            .ok_or_else(|| error("object.not_found", "no such text", json!({ "id": id, "textType": text_type })))
    }
    fn rooms(&self) -> Result<Value, String> {
        Ok(if self.rooms.is_null() { json!({}) } else { self.rooms.clone() })
    }
    fn seat_holders(&self, room: &str, seat: Option<&str>) -> Result<Value, String> {
        self.trace.borrow_mut().push(format!("seats {room}"));
        let seats = self.seats.borrow();
        let mut out: Vec<Value> = seats
            .iter()
            .filter(|((r, s), _)| r == room && seat.is_none_or(|x| x == s))
            .map(|((_, s), h)| {
                let holders: Vec<Value> = h
                    .iter()
                    .map(|id| json!({ "id": id, "type": if id.starts_with("g-") { "group" } else { "account" } }))
                    .collect();
                json!({ "name": s, "holders": holders })
            })
            .collect();
        out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        Ok(json!({ "seats": out }))
    }
    fn may_caller(&self, id: &str, art: &str) -> Result<bool, String> {
        Ok(self.may_caller_on.iter().any(|(i, a)| i == id && a == art))
    }
    fn room_protection(&self, room: &str) -> Result<Value, String> {
        self.protection_asked.borrow_mut().push(room.to_string());
        if self.protection_unknown {
            return Err(error("room.unknown", "no such room", json!({ "room": room })));
        }
        let by = self.protected.iter().find(|(r, _)| r == room).map(|(_, p)| p.clone());
        Ok(json!({ "id": room, "protected": by.is_some(), "protectedBy": by }))
    }
    fn order(&self, real: &Value) -> Result<Value, String> {
        let first = real.get("ops").unwrap_or(real).get(0).cloned().unwrap_or(Value::Null);
        self.trace.borrow_mut().push(format!(
            "order {} {}",
            first["op"].as_str().unwrap_or(""),
            first["id"].as_str().unwrap_or("")
        ));
        // the module's unique local names, recorded under their fixed prefix so that tests compare
        // orders as before; the rights and the duplicate check see the real ones
        let normalized = normalize_refs(real);
        let ops = &normalized;
        self.orders.borrow_mut().push(ops.clone());
        if let Some(e) = &self.fail_orders {
            self.poisoned.set(true);
            return Err(e.clone());
        }
        for (at, e) in self.fail_at.iter().chain(self.fail_on.iter()) {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            if let Some(i) = list
                .iter()
                .position(|op| ["id", "from", "ref"].iter().any(|k| op[*k].as_str() == Some(at.as_str())))
            {
                self.poisoned.set(true);
                // as the kernel: the refusal names the operation that failed
                let mut err: Value = serde_json::from_str(e).unwrap_or(Value::Null);
                if let Some(p) = err.get_mut("params").and_then(Value::as_object_mut) {
                    p.entry("op_index").or_insert(json!(i));
                } else if err.is_object() && err.get("params").is_none() {
                    err["params"] = json!({ "op_index": i });
                }
                return Err(if err.is_object() { err.to_string() } else { e.clone() });
            }
        }
        // a protected room refuses every write in it (`room.protected`): a write at the room itself
        // (its update, a seat, a create or place in it) and at an object whose every room is
        // protected (one that also lies in an unprotected room is written through that one)
        if !self.protected.is_empty() {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            for (i, op) in list.iter().enumerate() {
                let by = |r: &str| self.protected.iter().find(|(p, _)| p == r).map(|(_, b)| b.clone());
                let mut hit = op["room"].as_str().and_then(by);
                for k in ["id", "from"] {
                    let Some(at) = op[k].as_str() else { continue };
                    hit = hit.or_else(|| by(at)).or_else(|| {
                        let rooms = self
                            .current(at)
                            .or_else(|| self.views.get(at).cloned())
                            .map(|v| crate::view::rooms_of(&v))?;
                        let all: Option<Vec<String>> = rooms.iter().map(|r| by(r)).collect();
                        all.filter(|a| !a.is_empty()).and_then(|a| a.into_iter().next())
                    });
                }
                if let Some(room) = hit {
                    self.poisoned.set(true);
                    return Err(error(
                        "room.protected",
                        "the room is protected against writing",
                        json!({ "room": room, "art": op["op"], "op_index": i }),
                    ));
                }
            }
        }
        // a frozen object refuses link and unlink at an end it holds (`object.frozen`)
        for op in ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default() {
            let holder = match op["op"].as_str() {
                Some("link") => op["from"].as_str(),
                Some("unlink") => op["id"].as_str(),
                _ => None,
            };
            if let Some(h) = holder
                && self.current(h).is_some_and(|v| crate::view::is_frozen(&v))
            {
                self.poisoned.set(true);
                return Err(error("object.frozen", "the object is frozen", json!({ "id": h })));
            }
        }
        // the kernel nests parts of one type at most four levels below the outermost whole
        for (i, op) in ops
            .get("ops")
            .unwrap_or(ops)
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            if op["op"] == "link" && op["reference"] == "dms:Document.container" {
                let level = self.part_level(op["to"].as_str().unwrap_or(""));
                if level + 1 > crate::loose::MAX_PART_LEVEL {
                    self.poisoned.set(true);
                    return Err(error(
                        "partOf.too_deep",
                        "parts nest too deep",
                        json!({ "max": crate::loose::MAX_PART_LEVEL, "op_index": i }),
                    ));
                }
            }
        }
        if self.track_rooms {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            for op in &list {
                let (Some(kind), Some(id), Some(room)) = (op["op"].as_str(), op["id"].as_str(), op["room"].as_str()) else {
                    continue;
                };
                if !matches!(kind, "place" | "move" | "remove") || !self.views.contains_key(id) {
                    continue;
                }
                let mut moved = self.moved.borrow_mut();
                let rooms = moved
                    .entry(id.to_string())
                    .or_insert_with(|| crate::view::rooms_of(&self.views[id]));
                let from = if kind == "move" {
                    op["from"].as_str()
                } else if kind == "remove" {
                    Some(room)
                } else {
                    None
                };
                if let Some(f) = from
                    && !rooms.iter().any(|r| r == f)
                {
                    self.poisoned.set(true);
                    return Err(error(
                        "object.not_in_room",
                        "the object does not lie in the room",
                        json!({ "id": id, "room": f }),
                    ));
                }
                if kind != "remove" && !rooms.iter().any(|r| r == room) {
                    rooms.push(room.to_string());
                }
                if let Some(f) = from {
                    if rooms.len() == 1 {
                        self.poisoned.set(true);
                        return Err(error("object.last_room", "the last placement stays", json!({ "id": id })));
                    }
                    rooms.retain(|r| r != f);
                }
            }
        }
        if let Some(allowed) = &self.moves {
            let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
            for op in list
                .iter()
                .filter(|o| matches!(o["op"].as_str(), Some("place" | "move" | "remove")))
            {
                let id = op["id"].as_str().unwrap_or("");
                // as the kernel: `*`, or one original type of the object itself; parts follow
                let Some(v) = self.views.get(id) else { continue };
                let original = original_types(id, v);
                if !allowed.iter().any(|a| a == "*" || original.contains(a)) {
                    self.poisoned.set(true);
                    return Err(error(
                        "rights.denied",
                        "no place or remove on * or on an original type of the object",
                        json!({ "id": id, "type": original.first().cloned().unwrap_or_else(|| "*".into()) }),
                    ));
                }
            }
        }
        // the order operations `seat` and `unseat` (kernel feature `seats`)
        for op in ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default() {
            let kind = op["op"].as_str().unwrap_or("");
            if kind != "seat" && kind != "unseat" {
                continue;
            }
            if self.delegated {
                self.poisoned.set(true);
                return Err(error(
                    "grant.reserved",
                    "an invited agent seats no one",
                    json!({ "reason": "delegated" }),
                ));
            }
            let key = (
                op["room"].as_str().unwrap_or("").to_string(),
                op["seat"].as_str().unwrap_or("").to_string(),
            );
            let holder = op["holder"].as_str().unwrap_or("").to_string();
            let mut seats = self.seats.borrow_mut();
            let holders = seats.entry(key).or_default();
            let seated = holders.contains(&holder);
            if kind == "seat" && !seated && !self.seat_ignored.contains(&holder) {
                holders.push(holder);
            } else if kind == "unseat" {
                if !seated {
                    self.poisoned.set(true);
                    return Err(error("seat.not_holder", "not a holder of the seat", json!({ "holder": holder })));
                }
                holders.retain(|h| *h != holder);
            }
        }
        if self.read_first && self.reads.is_some() {
            self.check_read_first(ops)?;
        }
        if let Some(carriers) = &self.guard_carriers {
            for op in ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default() {
                if op["op"] != "attach" || op["type"] != crate::CHANNEL {
                    continue;
                }
                let params = json!({ "phase": "before", "on": "create", "type": crate::CHANNEL, "id": op["id"], "op": op });
                if let Err(e) = crate::guard_channel(self, self, carriers, &params) {
                    self.poisoned.set(true);
                    return Err(e);
                }
            }
        }
        self.check_references(ops)?;
        self.check_task_marks(ops)?;
        self.check_rights(real)?;
        if self.live {
            self.apply(real)?;
        }
        let mut answer = if self.created.is_null() { json!({}) } else { self.created.clone() };
        for op in real.get("ops").unwrap_or(real).as_array().into_iter().flatten() {
            if let Some(local) = op["ref"].as_str()
                && let Some(prefix) = unique_prefix(local)
                && let Some(id) = answer.get(prefix).cloned()
            {
                answer[local] = id;
            }
        }
        Ok(answer)
    }
}

impl Fake {
    /// `ids` with the parts and images of each, over all levels, from the views.
    pub fn deleted_set(&self, ids: impl IntoIterator<Item = String>) -> std::collections::HashSet<String> {
        let mut set = std::collections::HashSet::new();
        let mut todo: Vec<String> = ids.into_iter().collect();
        while let Some(id) = todo.pop() {
            if !set.insert(id.clone()) {
                continue;
            }
            let mut below: Vec<String> = vec![];
            if let Some(v) = self.current(&id).or_else(|| self.views.get(&id).cloned()) {
                below.extend(crate::view::listed(&v, crate::END_PARTS));
                below.extend(crate::view::listed(&v, crate::END_IMAGES));
            }
            for end in [crate::END_PARTS, crate::END_IMAGES] {
                below.extend(self.ends_of.get(&(id.clone(), end.to_string())).cloned().unwrap_or_default());
            }
            todo.extend(below);
        }
        set
    }

    /// The references of `referrers` that stand in the way of deleting `set`.
    fn standing(&self, set: &std::collections::HashSet<String>) -> Vec<(String, String, String, String)> {
        self.referrers
            .borrow()
            .iter()
            .filter(|(h, _, _, t)| set.contains(t) && !set.contains(h) && !self.current(h).is_some_and(|v| crate::view::is_frozen(&v)))
            .cloned()
            .collect()
    }

    /// The kernel's check at the end of an order (see [`Fake::referrers`]).
    fn check_references(&self, ops: &Value) -> Result<(), String> {
        let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
        for op in list.iter().filter(|o| o["op"] == "unlink" && o["end"].is_string()) {
            let (h, e) = (op["id"].as_str().unwrap_or(""), op["end"].as_str().unwrap_or(""));
            self.referrers
                .borrow_mut()
                .retain(|(holder, _, field, _)| !(holder == h && field == e));
        }
        let deleting: Vec<String> = list
            .iter()
            .filter(|o| o["op"] == "delete")
            .filter_map(|o| o["id"].as_str().map(String::from))
            .collect();
        if deleting.is_empty() || self.referrers.borrow().is_empty() {
            return Ok(());
        }
        let mut all: Vec<String> = self.deleted_by_orders.borrow().iter().cloned().collect();
        all.extend(deleting.iter().cloned());
        let set = self.deleted_set(all);
        // the hook on deleted documents with content takes the records, also those of a document
        // deleted earlier in the order (no longer readable)
        let with_content = |x: &str| {
            self.current(x)
                .or_else(|| self.views.get(x).cloned())
                .is_none_or(|v| v.get("content").is_some_and(Value::is_object))
        };
        let own =
            |t: &str, f: &str, x: &str| (t == crate::RENDER_RECORD || t == crate::UNPACK_RECORD) && f == "document" && with_content(x);
        let standing: Vec<Value> = self
            .standing(&set)
            .into_iter()
            .filter(|(_, t, f, x)| !own(t, f, x))
            .map(|(h, t, f, x)| json!({ "object": h, "type": t, "field": f, "target": x }))
            .collect();
        if !standing.is_empty() {
            self.poisoned.set(true);
            return Err(error(
                "object.referenced",
                "live references point at what the order deletes",
                json!({ "blockers": standing, "total": standing.len(), "more_hidden": false }),
            ));
        }
        self.deleted_by_orders.borrow_mut().extend(deleting);
        Ok(())
    }

    /// The marks of an open task from `tasks` 0.8 ([`TASK_MARKS`]): the kernel asks `delete` on
    /// every type of an object it deletes, the marks included, which no carrier of `dms` holds. A
    /// `delete` of an object that carries one is refused (`rights.denied`, with `art`, `type` and
    /// `op_index`) unless the same order detached `tasks:Task` from it before (the marks go with
    /// it, as `tasks` detaches them).
    fn check_task_marks(&self, ops: &Value) -> Result<(), String> {
        let mut detached: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (i, op) in ops
            .get("ops")
            .unwrap_or(ops)
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let Some(id) = op["id"].as_str() else { continue };
            match op["op"].as_str() {
                Some("detach") if op["type"] == crate::task::TASK => {
                    detached.insert(id.to_string());
                }
                // an end name both the task and another type of the object have: the kernel cannot
                // tell them apart (`path.ambiguous`)
                Some("unlink") => {
                    let end = op["end"].as_str().unwrap_or("");
                    let ambiguous = crate::task::TASK_ENDS.contains(&end)
                        && self
                            .current(id)
                            .is_some_and(|v| crate::view::has_type(&v, crate::task::TASK) && owns_end(&v, end));
                    if ambiguous {
                        self.poisoned.set(true);
                        return Err(error(
                            "path.ambiguous",
                            "the end name belongs to more than one type of the object",
                            json!({ "id": id, "end": end, "op_index": i }),
                        ));
                    }
                }
                Some("delete") if !detached.contains(id) => {
                    let mark = self
                        .current(id)
                        .and_then(|v| TASK_MARKS.iter().find(|m| crate::view::has_type(&v, m)).copied());
                    if let Some(m) = mark {
                        self.poisoned.set(true);
                        return Err(error(
                            "rights.denied",
                            "no delete on a type of the object",
                            json!({ "id": id, "art": "delete", "type": m, "op_index": i }),
                        ));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Makes this identity and `other` live with one shared state, as two identities of one call:
    /// what one orders, the other reads. This identity's objects (`views`, and the records among its
    /// `query_items`) are known to both.
    pub fn share_live(&mut self, other: &mut Fake) {
        self.live = true;
        other.live = true;
        other.state = self.state.clone();
        other.live_texts = self.live_texts.clone();
        other.detached = self.detached.clone();
        other.fresh_attach = self.fresh_attach;
        let mut state = self.state.borrow_mut();
        for (id, v) in &self.views {
            state.entry(id.clone()).or_insert_with(|| v.clone());
        }
        for v in &self.query_items {
            let is_record = [crate::RENDER_RECORD, crate::UNPACK_RECORD, crate::UPGRADE_FAILURE]
                .iter()
                .any(|t| crate::view::has_type(v, t));
            if let (true, Some(id)) = (is_record, v["id"].as_str()) {
                state
                    .entry(id.to_string())
                    .or_insert_with(|| self.views.get(id).cloned().unwrap_or_else(|| v.clone()));
            }
        }
    }

    /// The values type `t` gets when it is attached to `id` with `given`: the values it had when it
    /// was detached (unless [`Fake::fresh_attach`]), overlaid with `given`, where `null` clears.
    pub fn attached_values(&self, id: &str, t: &str, given: &Value) -> Value {
        let mut out = if self.fresh_attach {
            serde_json::Map::new()
        } else {
            self.detached
                .borrow()
                .get(&(id.to_string(), t.to_string()))
                .cloned()
                .unwrap_or_default()
        };
        for (k, x) in given.as_object().into_iter().flatten() {
            if x.is_null() {
                out.remove(k);
            } else {
                out.insert(k.clone(), x.clone());
            }
        }
        Value::Object(out)
    }

    /// Keeps the values of type `t` at the view `v` of `id` as it is detached.
    pub fn keep_detached(&self, id: &str, t: &str, v: &Value) {
        let attrs = v["parts"]
            .as_array()
            .and_then(|p| p.iter().find(|x| x["type"] == t))
            .and_then(|p| p["attributes"].as_object())
            .cloned()
            .unwrap_or_default();
        self.detached.borrow_mut().insert((id.to_string(), t.to_string()), attrs);
    }

    /// The object as this identity reads it now, for [`Fake::apply`]; `None` when unknown or deleted.
    fn current(&self, id: &str) -> Option<Value> {
        if let Some(v) = self.state.borrow().get(id) {
            return (!v.is_null()).then(|| v.clone());
        }
        self.views
            .get(id)
            .cloned()
            .or_else(|| self.query_items.iter().find(|v| v["id"] == id).cloned())
    }

    /// Applies an order operation by operation (`live`), and runs the module's after-hooks per
    /// operation, as the kernel does.
    fn apply(&self, real: &Value) -> Result<(), String> {
        let fail = |e: String| {
            self.poisoned.set(true);
            Err(e)
        };
        for op in real.get("ops").unwrap_or(real).as_array().cloned().unwrap_or_default() {
            let kind = op["op"].as_str().unwrap_or("");
            let Some(id) = op["id"].as_str() else { continue };
            let Some(mut v) = self.current(id) else { continue };
            let mut hook: Option<&str> = None;
            match kind {
                "update" => {
                    // a room's kind is set once; a room that has none takes it later only from
                    // the identity that created it (where the fake knows the creator), as the
                    // kernel refuses outside a lifecycle hook
                    if let Some(k) = op["types"]["base:Room"]["kind"].as_str() {
                        let has = crate::view::attribute(&v, "base:Room", "kind")
                            .and_then(Value::as_str)
                            .filter(|x| !x.is_empty());
                        let creator = v.get("created_by").and_then(Value::as_str);
                        if has.is_some_and(|h| h != k)
                            || creator.is_some_and(|c| Some(c.to_string()) != self.me().ok())
                            || (self.kind_later_missing && has.is_none())
                        {
                            return fail(error(
                                "room.kind_fixed",
                                "the kind of a room is set once and never changes",
                                json!({ "room": id }),
                            ));
                        }
                    }
                    for (t, values) in op["types"].as_object().into_iter().flatten() {
                        let parts = v["parts"].as_array_mut();
                        let Some(part) = parts.and_then(|p| p.iter_mut().find(|x| x["type"] == t.as_str())) else {
                            return fail(error(
                                "type.not_attached",
                                "the object does not carry the type",
                                json!({ "id": id, "type": t }),
                            ));
                        };
                        if !part["attributes"].is_object() {
                            part["attributes"] = json!({});
                        }
                        for (k, x) in values.as_object().into_iter().flatten() {
                            if x.is_null() {
                                part["attributes"].as_object_mut().unwrap().remove(k);
                            } else {
                                part["attributes"][k] = kernel_spelling(t, k, x);
                            }
                        }
                    }
                }
                "attach" => {
                    let t = op["type"].as_str().unwrap_or("");
                    if crate::view::has_type(&v, t) {
                        return fail(error(
                            "type.attached",
                            "the object carries the type already",
                            json!({ "id": id, "type": t }),
                        ));
                    }
                    if !v["types"].is_array() {
                        v["types"] = json!([]);
                    }
                    if !v["parts"].is_array() {
                        v["parts"] = json!([]);
                    }
                    v["types"].as_array_mut().unwrap().push(json!({ "type": t }));
                    let mut values = self.attached_values(id, t, &op["values"]);
                    if let Some(map) = values.as_object_mut() {
                        for (k, x) in map.iter_mut() {
                            *x = kernel_spelling(t, k, x);
                        }
                    }
                    v["parts"].as_array_mut().unwrap().push(json!({ "type": t, "attributes": values }));
                }
                "detach" => {
                    let t = op["type"].as_str().unwrap_or("");
                    if !crate::view::has_type(&v, t) {
                        return fail(error(
                            "type.not_attached",
                            "the object does not carry the type",
                            json!({ "id": id, "type": t }),
                        ));
                    }
                    // the kernel (since 0.12.9) ends the links of a type it detaches: those at the
                    // ends of the task, not an end of the same name another type of the object has
                    if t == crate::task::TASK {
                        let own: Vec<&str> = crate::task::TASK_ENDS.iter().copied().filter(|e| owns_end(&v, e)).collect();
                        if let Some(refs) = v["references"].as_object_mut() {
                            for e in crate::task::TASK_ENDS.iter().filter(|e| !own.contains(e)) {
                                refs.remove(*e);
                            }
                        }
                    }
                    // the kernel refuses to detach a host type while a type that requires it is
                    // attached (`type.precondition`)
                    if t == crate::CHANNEL
                        && let Some(part) = [crate::CHANNEL_FAULT, crate::REJECTED_CASES]
                            .iter()
                            .find(|p| crate::view::has_type(&v, p))
                    {
                        return fail(error(
                            "integrity.violated",
                            "a type attached requires the type",
                            json!({ "id": id, "type": t, "requiredBy": part, "check": "type.precondition" }),
                        ));
                    }
                    self.keep_detached(id, t, &v);
                    // `tasks` detaches its marks with the task, in the same order
                    let marks: &[&str] = if t == crate::task::TASK { &TASK_MARKS } else { &[] };
                    for key in ["types", "parts"] {
                        if let Some(a) = v[key].as_array_mut() {
                            a.retain(|x| x["type"] != t && !marks.iter().any(|m| x["type"] == *m));
                        }
                    }
                }
                "unlink" => {
                    let end = op["end"].as_str().unwrap_or("");
                    if let Some(refs) = v["references"].as_object_mut() {
                        match op["target"].as_str() {
                            // without a target: every link at that end, none is no error
                            None => {
                                refs.remove(end);
                            }
                            Some(target) => {
                                if let Some(a) = refs.get_mut(end).and_then(Value::as_array_mut) {
                                    a.retain(|x| x.as_str() != Some(target));
                                }
                            }
                        }
                    }
                }
                "delete" => {
                    self.state.borrow_mut().insert(id.to_string(), Value::Null);
                    continue;
                }
                "text" => {
                    let t = op["textType"].as_str().unwrap_or("").to_string();
                    let content = op["content"].as_str().map(String::from);
                    if !v["texts"].is_array() {
                        v["texts"] = json!([]);
                    }
                    let texts = v["texts"].as_array_mut().unwrap();
                    texts.retain(|x| x.as_str() != Some(t.as_str()));
                    if content.is_some() {
                        texts.push(json!(t));
                    }
                    self.live_texts.borrow_mut().insert((id.to_string(), t.clone()), content);
                    if t == crate::TEXT_MD {
                        hook = Some("onText");
                    }
                }
                "content" => {
                    let mut c = json!({ "mediaType": op["mediaType"], "filename": op["filename"] });
                    if let Some(sha) = op["sha256"].as_str() {
                        c["sha256"] = json!(sha);
                    }
                    v["content"] = c;
                    hook = Some("onContent");
                }
                _ => {}
            }
            self.state.borrow_mut().insert(id.to_string(), v);
            let params = json!({ "id": id });
            let out = match hook {
                Some("onText") => crate::text::on_text(self, &params),
                Some("onContent") => crate::content::on_content(self, &params),
                _ => Ok(Value::Null),
            };
            if let Err(e) = out {
                return fail(e);
            }
        }
        Ok(())
    }

    /// The types of an object: from the call when it was created in it, else from its view.
    fn types_of(&self, id: &str) -> (bool, Vec<String>) {
        if let Some(t) = CALL.with(|c| c.borrow().get(id).cloned()) {
            return (true, t);
        }
        let t = self
            .views
            .get(id)
            .and_then(|v| v.get("types").and_then(Value::as_array))
            .map(|a| a.iter().filter_map(|t| t["type"].as_str().map(String::from)).collect())
            .unwrap_or_default();
        (false, t)
    }

    /// The record the module's hook on `md` creates when `md` of document `id` is ended: for a
    /// renderable document without a rendering record, under the local name `dms-rr-<id>`.
    fn hook_creates_record(&self, id: &str) {
        let Some(view) = self.views.get(id) else { return };
        let media = if crate::view::is_mail(view) {
            None
        } else {
            crate::records::record_media_type(view)
        };
        if !crate::records::renderable(media.as_deref()) {
            return;
        }
        let local = format!("dms-rr-{id}");
        let deleted = |r: &str| DELETED.with(|d| d.borrow().contains(r));
        let stored = self.query_items.iter().any(|v| {
            crate::view::has_type(v, crate::RENDER_RECORD)
                && crate::view::attribute(v, crate::RENDER_RECORD, "documentId").and_then(Value::as_str) == Some(id)
                && !deleted(v["id"].as_str().unwrap_or(""))
        });
        if !stored {
            REFS.with(|r| r.borrow_mut().insert(local));
        }
    }

    /// Whether this identity reads the object (see [`Fake::reads`]), without a trace of the read.
    fn sees(&self, id: &str) -> bool {
        let n = self.trace.borrow().len();
        let seen = self.get(id).is_ok();
        self.trace.borrow_mut().truncate(n);
        seen
    }

    /// The kernel's read-first rule (see [`Fake::read_first`]), operation by operation.
    fn check_read_first(&self, ops: &Value) -> Result<(), String> {
        let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
        let reads = self.reads.clone().unwrap_or_default();
        let mut known: std::collections::HashSet<String> = std::collections::HashSet::new();
        for op in &list {
            let kind = op["op"].as_str().unwrap_or("");
            let named = |k: &str| op[k].as_str().map(String::from);
            let ids: Vec<String> = match kind {
                "create" => {
                    known.extend(named("ref"));
                    vec![]
                }
                "link" => [named("from"), named("to")].into_iter().flatten().collect(),
                "unlink" if op["end"].is_string() => named("id").into_iter().collect(),
                "update" | "attach" | "detach" | "delete" | "freeze" | "hold" | "place" | "move" | "remove" | "content" | "text" => {
                    named("id").into_iter().collect()
                }
                _ => vec![],
            };
            for id in ids {
                let new = known.contains(&id) || CALL.with(|c| c.borrow().contains_key(&id));
                if !new && !self.sees(&id) {
                    self.poisoned.set(true);
                    return Err(error("object.not_found", "no object under this id", json!({ "id": id })));
                }
            }
            if kind == "attach" && op["type"].as_str().is_some_and(|t| reads.iter().any(|r| r == t || r == "*")) {
                known.extend(named("id"));
            }
        }
        Ok(())
    }

    /// Registers the objects an order creates and, when `rights` is set, checks each operation.
    fn check_rights(&self, ops: &Value) -> Result<(), String> {
        let list = ops.get("ops").unwrap_or(ops).as_array().cloned().unwrap_or_default();
        let answer = &self.created;
        let resolve = |x: &str| -> String {
            answer
                .get(x)
                .or_else(|| unique_prefix(x).and_then(|p| answer.get(p)))
                .and_then(Value::as_str)
                .unwrap_or(x)
                .to_string()
        };
        let has = |a: &str, t: &str| self.rights.as_ref().is_none_or(|r| r.iter().any(|x| *x == format!("{a}@{t}")));
        let denied = |art: &str, t: &str, i: usize| {
            self.poisoned.set(true);
            Err(error(
                "rights.denied",
                "the identity lacks a right",
                json!({ "art": art, "type": t, "op_index": i }),
            ))
        };
        let open = OPEN.with(Cell::get);
        for (i, op) in list.iter().enumerate() {
            if open
                && op["op"] == "create"
                && let Some(local) = op["ref"].as_str()
                && !REFS.with(|r| r.borrow_mut().insert(local.to_string()))
            {
                self.poisoned.set(true);
                return Err(error(
                    "order.duplicate_ref",
                    "local reference used twice",
                    json!({ "ref": local, "op_index": i }),
                ));
            }
            if open && op["op"] == "text" && !op["content"].is_null() {
                let key = (
                    resolve(op["id"].as_str().unwrap_or("")),
                    op["textType"].as_str().unwrap_or("").to_string(),
                );
                TEXTS.with(|e| e.borrow_mut().insert(key, true));
            }
            if open && op["op"] == "text" && op["content"].is_null() {
                let id = resolve(op["id"].as_str().unwrap_or(""));
                let text = op["textType"].as_str().unwrap_or("").to_string();
                let exists = |t: &str| {
                    let key = (id.clone(), t.to_string());
                    let stored = self.views.get(&id).is_some_and(|v| crate::view::has_text(v, t)) || self.texts.contains_key(&key);
                    TEXTS.with(|e| e.borrow().get(&key).copied()).unwrap_or(stored)
                };
                if !exists(&text) {
                    self.poisoned.set(true);
                    return Err(error(
                        "text.none",
                        "the object has no such text",
                        json!({ "id": id, "textType": text, "op_index": i }),
                    ));
                }
                let cascade = text == crate::TEXT_MD && exists(crate::TEXT_MDPLAIN);
                if text == crate::TEXT_MD {
                    self.hook_creates_record(&id);
                }
                TEXTS.with(|e| {
                    let mut e = e.borrow_mut();
                    e.insert((id.clone(), text.clone()), false);
                    if cascade {
                        e.insert((id.clone(), crate::TEXT_MDPLAIN.to_string()), false);
                    }
                });
            }
            if open && op["op"] == "delete" {
                let id = resolve(op["id"].as_str().unwrap_or(""));
                DELETED.with(|d| d.borrow_mut().insert(id));
            }
            match op["op"].as_str().unwrap_or("") {
                "create" => {
                    let types: Vec<String> = op["types"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
                    if let Some(t) = types.iter().find(|t| !has("create", t)) {
                        return denied("create", t, i);
                    }
                    if let Some(local) = op["ref"].as_str() {
                        CALL.with(|c| c.borrow_mut().insert(resolve(local), types));
                    }
                }
                // attaching a type needs create on it, as creating an object of it
                "attach" => {
                    let t = op["type"].as_str().unwrap_or("");
                    if open {
                        let id = resolve(op["id"].as_str().unwrap_or(""));
                        ATTACHED.with(|a| a.borrow_mut().entry(id).or_default().push(t.to_string()));
                    }
                    if !has("create", t) {
                        return denied("create", t, i);
                    }
                }
                // as the kernel since 0.13.0-beta.3: `place` (and `remove` for a move) on `*` or on
                // one original type of the object; an object created in the call counts with
                // `create` on one of its types
                kind @ ("place" | "move") => {
                    let id = resolve(op["id"].as_str().unwrap_or(""));
                    let (new, types) = self.types_of(&id);
                    let types = if new {
                        types
                    } else {
                        self.views.get(&id).map(|v| original_types(&id, v)).unwrap_or(types)
                    };
                    if types.is_empty() {
                        continue;
                    }
                    let one = |art: &str| has(art, "*") || types.iter().any(|t| has(art, t));
                    if !one("place") && !(new && types.iter().any(|t| has("create", t))) {
                        return denied(if new { "create" } else { "place" }, &types[0], i);
                    }
                    if kind == "move" && !new && !one("remove") {
                        return denied("remove", &types[0], i);
                    }
                }
                // removing needs `remove` on `*` or on one original type of the object
                "remove" => {
                    let id = resolve(op["id"].as_str().unwrap_or(""));
                    let (new, types) = self.types_of(&id);
                    let types = if new {
                        types
                    } else {
                        self.views.get(&id).map(|v| original_types(&id, v)).unwrap_or(types)
                    };
                    if !new && !types.is_empty() && !has("remove", "*") && !types.iter().any(|t| has("remove", t)) {
                        return denied("remove", &types[0], i);
                    }
                }
                // holding an object needs `write` on at least one of its types; an object created
                // earlier in the same call is not held at all
                "hold" => {
                    let (new, types) = self.types_of(&resolve(op["id"].as_str().unwrap_or("")));
                    if !new
                        && let Some(t) = types.first()
                        && !types.iter().any(|t| has("write", t))
                    {
                        return denied("write", t, i);
                    }
                }
                "link" => {
                    let reference = op["reference"].as_str().unwrap_or("");
                    let holder = reference.rsplit_once('.').map_or(reference, |(t, _)| t);
                    let (new, _) = self.types_of(&resolve(op["from"].as_str().unwrap_or("")));
                    if !has("write", holder) && !(new && has("create", holder)) {
                        return denied(if new { "create" } else { "write" }, holder, i);
                    }
                    let (tnew, mut ttypes) = self.types_of(&resolve(op["to"].as_str().unwrap_or("")));
                    if ttypes.is_empty()
                        && let Some((_, t)) = TARGET_TYPES.iter().find(|(r, _)| *r == reference)
                    {
                        ttypes.push(t.to_string());
                    }
                    let datum = DATUM_TARGETS.contains(&reference);
                    for t in &ttypes {
                        let ok = if datum {
                            has("write", t) || (tnew && has("create", t))
                        } else {
                            has("read", t)
                        };
                        if !ok {
                            return denied(
                                if !datum {
                                    "read"
                                } else if tnew {
                                    "create"
                                } else {
                                    "write"
                                },
                                t,
                                i,
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// A small part of the filter language, enough for the module's queries on records: terms joined
/// by ` and `, each `name = 'text'`, `name = true|false`, `name in ('a', 'b')`, `name.empty()` or
/// `name.exists()`; a name is an attribute of `type_` or a reference end of the item. Any other
/// term fails the test. A null attribute counts as empty.
pub fn matches_where(item: &Value, type_: &str, filter: &str) -> bool {
    filter.split(" and ").map(str::trim).filter(|t| !t.is_empty()).all(|term| {
        // `not(term)`
        if let Some(inner) = term.strip_prefix("not(").and_then(|t| t.strip_suffix(')')) {
            return !matches_where(item, type_, inner);
        }
        let value = |name: &str| -> Option<Value> {
            // the kernel's fields of the content: `_content.sha256`, `_content.mediaType`
            // the kernel's field of the frozen state
            if name == "_frozen" {
                return Some(json!(crate::view::is_frozen(item)));
            }
            if let Some(field) = name.strip_prefix("_content.") {
                return item.get("content").and_then(|c| c.get(field)).filter(|v| !v.is_null()).cloned();
            }
            crate::view::attribute(item, type_, name)
                .filter(|v| !v.is_null())
                .cloned()
                .or_else(|| {
                    let ends = crate::view::listed(item, name);
                    (!ends.is_empty()).then(|| json!(ends))
                })
        };
        if let Some(name) = term.strip_suffix(".empty()") {
            return value(name).is_none();
        }
        if let Some(name) = term.strip_suffix(".exists()") {
            return value(name).is_some();
        }
        if let Some((name, list)) = term.split_once(" in (") {
            let list = list.strip_suffix(')').unwrap_or_else(|| panic!("term {term}"));
            let v = value(name.trim());
            return list
                .split(", ")
                .any(|x| v.as_ref().and_then(Value::as_str) == Some(x.trim_matches('\'')));
        }
        if let Some((name, lit)) = term.split_once(" = ") {
            let v = value(name.trim());
            return match lit.trim() {
                "true" => v == Some(json!(true)),
                "false" => v == Some(json!(false)),
                l if l.starts_with('\'') => v.as_ref().and_then(Value::as_str) == Some(l.trim_matches('\'')),
                _ => panic!("term {term}"),
            };
        }
        panic!("the test host does not know the term {term}")
    })
}

/// The fixed prefix of one of the module's unique local names (`dms-import-<16 hex>`, …).
pub fn unique_prefix(s: &str) -> Option<&'static str> {
    let (head, tail) = s.rsplit_once('-')?;
    if tail.len() != 16 || !tail.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    ["dms-import", "dms-source", "dms-source-room", "dms-reader"]
        .into_iter()
        .find(|p| *p == head)
}

/// The order with the module's unique local names replaced by their prefixes.
fn normalize_refs(v: &Value) -> Value {
    match v {
        Value::String(s) => unique_prefix(s).map_or_else(|| v.clone(), |p| json!(p)),
        Value::Array(a) => Value::Array(a.iter().map(normalize_refs).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), normalize_refs(x))).collect()),
        _ => v.clone(),
    }
}

/// The kernel gives a stored `DateTime` back in its own spelling (`+00:00` for `Z`). The fake does
/// the same for the time of the unpacking log, so that a comparison of that time as text fails
/// here as it does against the kernel.
fn kernel_spelling(t: &str, k: &str, x: &Value) -> Value {
    match x.as_str() {
        Some(s) if t == "dms:UnpackLog" && k == "at" => {
            s.strip_suffix('Z').map_or_else(|| x.clone(), |base| json!(format!("{base}+00:00")))
        }
        _ => x.clone(),
    }
}

/// The ends of the references `guardChannel` keeps to one target: holder end, target end.
const ONE_TARGET_REFS: [(&str, &str, &str); 4] = [
    (crate::LINK_CHANNEL, "channel", "arrivals"),
    (crate::LINK_SOURCE, "source", "imports"),
    (crate::LINK_CHANNEL_ROOM, "channelRoom", "channel"),
    (crate::LINK_CHANNEL_RELEASED, "channelReleased", "releasedFrom"),
];

/// Plays the operations `ops` of one order on the reference ends of `views`, as the kernel keeps
/// them (a link adds a target, also a second one; an unlink at an end with a target ends that
/// link at both ends), and before each link of a reference [`ONE_TARGET_REFS`] names runs
/// `guardChannel` as `caller` at each end the module hooks, with a carrier `system` that reads the
/// state so far (objects it has no view of, created in the order, read as objects without links).
/// Answers the first refusal, with the index of the operation.
pub fn guard_links(caller: &Fake, carriers: &[String], views: &HashMap<String, Value>, ops: &[Value]) -> Result<(), (usize, String)> {
    let mut state = views.clone();
    let blank = |state: &mut HashMap<String, Value>, id: &str| {
        state
            .entry(id.to_string())
            .or_insert_with(|| json!({ "id": id, "types": [], "references": {} }));
    };
    let ends = |v: &mut Value, end: &str| -> Vec<Value> {
        if !v["references"].is_object() {
            v["references"] = json!({});
        }
        v["references"][end].as_array().cloned().unwrap_or_default()
    };
    for (i, op) in ops.iter().enumerate() {
        match op["op"].as_str() {
            Some("link") => {
                let reference = op["reference"].as_str().unwrap_or("");
                let Some((_, holder_end, target_end)) = ONE_TARGET_REFS.iter().find(|(r, _, _)| *r == reference) else {
                    continue;
                };
                let (from, to) = (op["from"].as_str().unwrap_or(""), op["to"].as_str().unwrap_or(""));
                blank(&mut state, from);
                blank(&mut state, to);
                // the hooks of the module at this reference: at the holder, and for the released
                // documents at the document's end too
                let mut at = vec![(
                    if reference == crate::LINK_CHANNEL_ROOM || reference == crate::LINK_CHANNEL_RELEASED {
                        crate::CHANNEL
                    } else {
                        crate::DOCUMENT
                    },
                    from,
                    *holder_end,
                    to,
                )];
                if reference == crate::LINK_CHANNEL_RELEASED {
                    at.push((crate::DOCUMENT, to, *target_end, from));
                }
                let system = Fake {
                    views: state.clone(),
                    ..Fake::default()
                };
                for (t, id, end, other) in at {
                    let p = json!({ "phase": "before", "on": "link", "type": t, "id": id, "end": end, "other": other,
                                    "reference": reference, "op": op });
                    crate::guard_channel(caller, &system, carriers, &p).map_err(|e| (i, e))?;
                }
                for (id, end, other) in [(from, *holder_end, to), (to, *target_end, from)] {
                    let v = state.get_mut(id).unwrap();
                    let mut list = ends(v, end);
                    list.push(json!(other));
                    v["references"][end] = Value::Array(list);
                }
            }
            Some("unlink") if op["end"].is_string() => {
                let (id, end) = (op["id"].as_str().unwrap_or(""), op["end"].as_str().unwrap_or(""));
                let Some(target) = op["target"].as_str() else { continue };
                // the opposite end: `channel` is a document's (to `arrivals`) or a room's (to
                // `channelRoom`)
                let room = state.get(id).is_some_and(|v| crate::view::has_type(v, crate::ROOM));
                let reverse = ONE_TARGET_REFS.iter().find_map(|(_, h, t)| {
                    if *h == end && !(end == "channel" && room) {
                        Some(*t)
                    } else if *t == end && (end != "channel" || room) {
                        Some(*h)
                    } else {
                        None
                    }
                });
                for (x, e, y) in [(id, Some(end), target), (target, reverse, id)] {
                    if let (Some(v), Some(e)) = (state.get_mut(x), e) {
                        let list: Vec<Value> = ends(v, e).into_iter().filter(|o| o.as_str() != Some(y)).collect();
                        v["references"][e] = Value::Array(list);
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// The original types of the object `id` with view `v`, as the kernel counts them for `place` and
/// `remove` since 0.13.0-beta.3: the explicit types of the view without those attached later (an
/// entry with `"later": true`) and without those attached in the open call.
pub fn original_types(id: &str, v: &Value) -> Vec<String> {
    let attached = if OPEN.with(Cell::get) {
        ATTACHED.with(|a| a.borrow().get(id).cloned()).unwrap_or_default()
    } else {
        vec![]
    };
    v.get("types")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|t| t.get("later").and_then(Value::as_bool) != Some(true))
        .filter_map(|t| t["type"].as_str().map(String::from))
        .filter(|t| !attached.contains(t))
        .collect()
}
