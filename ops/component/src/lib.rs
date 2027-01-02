//! The dms module's code as a WebAssembly component (world `i3cm:module`): dispatches operations and
//! hooks by name to `dms-logic`, with the kernel's connection as host.

wit_bindgen::generate!({ path: "../wit", world: "module" });

use dms_logic::{CARRIER_FACETS, CARRIER_READERS, CARRIER_ROOMS, CARRIER_SYSTEM, GUARD_CARRIERS};
use serde_json::{Value, json};

struct Dms;

/// The accounts of the carriers the guard hooks let through ([`GUARD_CARRIERS`]).
fn guard_carriers(conn: &Connection) -> Result<Vec<String>, String> {
    GUARD_CARRIERS.iter().map(|c| conn.impersonate(c).map(|h| h.me())).collect()
}

struct Kernel<'a>(&'a Connection);

fn parse(text: String) -> Result<Value, String> {
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

impl dms_logic::Host for Kernel<'_> {
    fn get_view(&self, id: &str) -> Result<Value, String> {
        parse(self.0.get(id)?)
    }

    fn get_with_view(&self, id: &str, ends: &[&str]) -> Result<Value, String> {
        parse(self.0.get_with(id, &serde_json::json!({ "ends": ends }).to_string())?)
    }

    fn me(&self) -> Result<String, String> {
        Ok(self.0.me())
    }

    fn ends_view(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        parse(self.0.ends(id, end, offset, limit)?)
    }

    fn query(&self, type_: &str, filter: &Value) -> Result<Value, String> {
        parse(self.0.query(type_, &filter.to_string())?)
    }

    fn order(&self, ops: &Value) -> Result<Value, String> {
        parse(self.0.order(&ops.to_string())?)
    }

    fn rooms(&self) -> Result<Value, String> {
        parse(self.0.rooms()?)
    }

    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        // no fallback room: the module asks `create@…` only at rooms
        self.0.may(id, art, None)
    }

    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        self.0.text(id, text_type)
    }

    fn blockers(&self, ids: &[String]) -> Result<Value, String> {
        parse(self.0.blockers(ids)?)
    }

    // kernel feature `seats` (WIT i3cm:module@0.13.0; docs/developer/pending-kernel-api.md)
    fn seat_holders(&self, room: &str, seat: Option<&str>) -> Result<Value, String> {
        parse(self.0.seat_holders(room, seat)?)
    }

    fn may_caller(&self, id: &str, art: &str) -> Result<bool, String> {
        self.0.may_caller(id, art)
    }

    // kernel feature `host-room-protection` (WIT i3cm:module@0.13.0, kernel 0.13.0-beta.6)
    fn room_protection(&self, room: &str) -> Result<Value, String> {
        parse(self.0.room_protection(room)?)
    }

    fn millis(&self) -> Option<u64> {
        // WASI monotonic clock, counted from the first reading in this instance
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        let start = *START.get_or_init(std::time::Instant::now);
        u64::try_from(start.elapsed().as_millis()).ok()
    }
}

/// The current time as RFC 3339 (WASI wall clock).
fn now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    dms_logic::time::rfc3339(secs)
}

impl Guest for Dms {
    fn run(conn: &Connection, op: String, params: String) -> Result<String, String> {
        let params: Value = serde_json::from_str(&params).unwrap_or(Value::Null);
        let caller = Kernel(conn);
        // one budget of questions about references per call ([`dms_logic::blocked::per_call`])
        let result = dms_logic::blocked::per_call(|| -> Result<Value, String> {
            match op.as_str() {
                "import" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::import(&caller, &Kernel(&system), &params, &now())
                }
                "render" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::render(&caller, &Kernel(&system), &params, &now())
                }
                "addParts" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::add_parts(&caller, &Kernel(&system), &params, &now())
                }
                "finishUnpack" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::finish_unpack(&caller, &Kernel(&system), &params, &now())
                }
                "finishEInvoice" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::finish_einvoice(&caller, &Kernel(&system), &params, &now())
                }
                "file" => {
                    // moves as `system`; the types of the document are read as `facets` (every type)
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let facets = conn.impersonate(CARRIER_FACETS)?;
                    let mover = dms_logic::Mover {
                        system: &Kernel(&system),
                        facets: &Kernel(&facets),
                    };
                    dms_logic::file::file(&caller, &mover, &params)
                }
                "releaseFromChannel" => {
                    // moves as `system`; the types of the document are read as `facets` (every type)
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let facets = conn.impersonate(CARRIER_FACETS)?;
                    let mover = dms_logic::Mover {
                        system: &Kernel(&system),
                        facets: &Kernel(&facets),
                    };
                    dms_logic::release_from_channel(&caller, &mover, &params)
                }
                "returnToChannel" => {
                    // moves as `system`; the types of the document are read as `facets` (every type)
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let facets = conn.impersonate(CARRIER_FACETS)?;
                    let mover = dms_logic::Mover {
                        system: &Kernel(&system),
                        facets: &Kernel(&facets),
                    };
                    dms_logic::return_to_channel(&caller, &mover, &params)
                }
                "releaseChannel" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::release_channel(&caller, &Kernel(&system), &params)
                }
                "retry" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::retry(&caller, &Kernel(&system), &params)
                }
                "alignRooms" => {
                    // moves as `system`; the types of a follower are read as `facets` (every type)
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let facets = conn.impersonate(CARRIER_FACETS)?;
                    let mover = dms_logic::Mover {
                        system: &Kernel(&system),
                        facets: &Kernel(&facets),
                    };
                    dms_logic::align_rooms(&caller, &mover, &params)
                }
                "dismiss" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::dismiss(&caller, &Kernel(&system), &params)
                }
                "sweepRecords" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::sweep_records(&caller, &Kernel(&system), &params)
                }
                "createChannel" => {
                    let rooms = conn.impersonate(CARRIER_ROOMS)?;
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::create_channel(&caller, &Kernel(&rooms), &Kernel(&system), &params)
                }
                "setChannelState" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::set_channel_state(&caller, &Kernel(&system), &params, &now())
                }
                "reportChannel" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::report_channel(&caller, &Kernel(&system), &params, &now())
                }
                "resolveChannel" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::resolve_channel(&caller, &Kernel(&system), &params, &now())
                }
                "myChannels" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::my_channels(&caller, &Kernel(&system), &params)
                }
                "mayIngest" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::may_ingest(&caller, &Kernel(&system), &params)
                }
                "adoptChannel" => {
                    // `facets` attaches the channel type to the other module's object, which `system`
                    // cannot read
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let facets = conn.impersonate(CARRIER_FACETS)?;
                    dms_logic::adopt_channel(&caller, &Kernel(&system), &Kernel(&facets), &params)
                }
                "guardChannel" => {
                    // a `before` hook in the writer's identity: the module's own carriers pass
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let carriers = guard_carriers(conn)?;
                    dms_logic::guard_channel(&caller, &Kernel(&system), &carriers, &params)
                }
                // a `before` hook in the deleter's identity on every document delete: a standalone
                // document is deleted with `delete@dms:Document`; `facets` reads the object's true
                // types, impersonated only when the first checks do not decide
                "guardDocument" if params.get("on").and_then(Value::as_str) == Some("delete") => {
                    let read = |id: &str| -> Result<Value, String> {
                        let facets = conn.impersonate(CARRIER_FACETS)?;
                        parse(facets.get(id)?)
                    };
                    dms_logic::content::guard_delete(&caller, &read, &|| guard_carriers(conn), &params)
                }
                // a link at the part's end of the module's part references, or an attach of a
                // document or image type to an existing object: only a part new in the order, an
                // object of that type already, or the module's carriers (looked up only then);
                // `facets` reads the object's true types. An attach that gives `contentPending` is
                // checked for that as well
                "guardDocument" if dms_logic::wholes::guards(&params) => {
                    let read = |id: &str| -> Result<Value, String> {
                        let facets = conn.impersonate(CARRIER_FACETS)?;
                        parse(facets.get(id)?)
                    };
                    let module_of = |account: &str| -> Option<String> {
                        let system = conn.impersonate(CARRIER_SYSTEM).ok()?;
                        dms_logic::channel::carrier_module(&Kernel(&system), account)
                    };
                    let out = dms_logic::wholes::guard(&caller, &read, &|| guard_carriers(conn), &module_of, &params)?;
                    if dms_logic::content::gives_content_pending(&params) {
                        let system = conn.impersonate(CARRIER_SYSTEM)?;
                        let carriers = guard_carriers(conn)?;
                        dms_logic::guard_document(&caller, &Kernel(&system), &carriers, &params)
                    } else {
                        Ok(out)
                    }
                }
                // a `before` hook in the writer's identity on every document write: the carriers are
                // looked up only for a write that gives `contentPending`
                "guardDocument" if !dms_logic::content::gives_content_pending(&params) => Ok(json!({})),
                "guardDocument" => {
                    // the module's own carriers pass
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let carriers = guard_carriers(conn)?;
                    dms_logic::guard_document(&caller, &Kernel(&system), &carriers, &params)
                }
                // the lifecycle hook runs as the module's first carrier, `system`, already, which
                // seats the readers; the kinds of the channels' rooms are set as `rooms`, which may
                // create rooms under `dms`; the assignments of the former reader profiles are read
                // and ended as `readers`, which may grant assignments
                "upgradeChannels" => {
                    let rooms = conn.impersonate(CARRIER_ROOMS)?;
                    let readers = conn.impersonate(CARRIER_READERS)?;
                    dms_logic::upgrade_channels(&caller, &Kernel(&rooms), &Kernel(&readers), &params)
                }
                // the transaction hook runs as the module's first carrier, `system`, already, and only
                // reads
                "checkArchives" => dms_logic::check_archives(&caller, &params),
                // a hook after every detach on documents: only a detach of the unpacking's work type is
                // looked at, as the carrier
                "onUnpackDetached" if !dms_logic::archives::detaches_pending(&params) => Ok(json!({ "logged": false })),
                "onUnpackDetached" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::on_unpack_detached(&Kernel(&system), &params, &now())
                }
                // the reader assignments the upgrade kept at the room are ended as `readers`
                "deleteChannel" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let readers = conn.impersonate(CARRIER_READERS)?;
                    dms_logic::delete_channel(&caller, &Kernel(&system), &Kernel(&readers), &params)
                }
                // the operation of the seat `recipients` of a channel's room: seats and unseats as `system`
                "setChannelReaders" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::set_channel_readers(&caller, &Kernel(&system), &params)
                }
                // the upload into a binder, called by the kernel only (`kernelOnly`): the caller's
                // rights through `may-caller` on the call's handle; creates, places and files as
                // `system`
                "intoBinder" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::into_binder(&caller, &Kernel(&system), &params, &now())
                }
                "onContent" => {
                    // the hook runs in the writer's identity; the carrier sees and discards everything
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::on_content_at(&Kernel(&system), &params, Some(&now()))
                }
                // a hook after every create of a document: only a clone (`clonedFrom`) is
                // looked at, as the carrier
                "onCloned" if params.get("clonedFrom").and_then(Value::as_str).is_none_or(str::is_empty) => Ok(json!({ "cloned": false })),
                "onCloned" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::on_cloned_at(&Kernel(&system), &params, Some(&now()))
                }
                "onText" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::on_text(&Kernel(&system), &params)
                }
                "onGone" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::on_gone(&Kernel(&system), &params)
                }
                "upgradeStock" => {
                    // the step that moves documents reads their types as `facets` (every type); the
                    // reader assignments the update passed over in protected rooms are caught up
                    // as `readers`, which reads and ends them; the channel rooms the update left
                    // without their kind get it as `rooms`, which created them (`roomKindLater`)
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    let facets = conn.impersonate(CARRIER_FACETS)?;
                    let readers = conn.impersonate(CARRIER_READERS)?;
                    let rooms = conn.impersonate(CARRIER_ROOMS)?;
                    let mover = dms_logic::Mover {
                        system: &Kernel(&system),
                        facets: &Kernel(&facets),
                    };
                    let (readers, rooms) = (Kernel(&readers), Kernel(&rooms));
                    dms_logic::upgrade_stock_carriers(&caller, &mover, Some(&readers), Some(&rooms), &params, Some(&now()))
                }
                "acceptFailure" => {
                    let system = conn.impersonate(CARRIER_SYSTEM)?;
                    dms_logic::accept_failure(&caller, &Kernel(&system), &params, &now())
                }
                other => Err(dms_logic::error(
                    "dms.unknown_operation",
                    "no such operation",
                    json!({ "op": other }),
                )),
            }
        });
        result.map(|v| v.to_string())
    }
}

export!(Dms);
