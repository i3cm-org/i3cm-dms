mod binder;
mod blocked;
mod channel;
mod checks;
mod clone;
mod content;
mod declared;
mod deleted;
mod einvoice;
mod fake;
mod filters;
mod followers;
mod hooks;
mod import;
mod loose;
mod mdplain;
mod notfound;
mod one_target;
mod open_tasks;
mod parts;
mod placement;
mod records;
mod release;
mod release_channel;
mod render;
mod retry;
mod seats;
mod source;
mod tasks;
mod unpack;
mod upgrade;
mod wholes;

/// `i3cm/module.ts` as text.
pub fn module_src() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap()
}

/// `i3cm/module.ts` with every run of white space made one space.
pub fn module_flat() -> String {
    module_src().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The declarations in `module.ts` that the component relies on: the carriers it impersonates, the
/// operations allowed to do so, and the hook. Read as text, as the catalog tool does.
#[test]
fn module_declares_carriers_operations_and_hook() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let (ns, name) = crate::CARRIER_SYSTEM.split_once(':').unwrap();
    assert!(flat.contains(r#"name: "dms", requires"#) && ns == "dms");
    assert!(flat.contains(&format!(r#"{{ name: "{name}", profiles: ["keeper"] }}"#)), "carrier");
    for op in [
        "import",
        "render",
        "addParts",
        "finishUnpack",
        "finishEInvoice",
        "retry",
        "sweepRecords",
    ] {
        assert!(
            flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["{name}"] }}"#)),
            "operation {op}"
        );
    }
    // the operations that move documents read their types as `facets` (every type)
    for op in ["file", "releaseFromChannel", "returnToChannel", "alignRooms"] {
        assert!(
            flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["{name}", "facets"] }}"#)),
            "operation {op}"
        );
    }
    // upgradeStock also catches up the reader assignments the update passed over in protected
    // rooms, as `readers`, and gives their channel rooms the kind later as `rooms`
    assert!(flat.contains(&format!(
        r#"{{ name: "upgradeStock", impersonates: ["{name}", "facets", "readers", "rooms"] }}"#
    )));
    // hook handlers run only as hooks
    for op in ["onContent", "onText", "onGone", "onCloned"] {
        assert!(
            flat.contains(&format!(r#"{{ name: "{op}", impersonates: ["{name}"], hookOnly: true }}"#)),
            "hook operation {op}"
        );
    }
    assert!(
        !flat.contains("setMdplain") && !flat.contains("needsMdplain"),
        "mdplain is cut by the module"
    );
    let rooms = crate::CARRIER_ROOMS.split_once(':').unwrap().1;
    assert!(
        flat.contains(&format!(r#"{{ name: "{rooms}", profiles: ["roomMaker"] }}"#)),
        "carrier rooms"
    );
    assert!(
        flat.contains(&format!(r#"{{ name: "createChannel", impersonates: ["{rooms}", "{name}"] }}"#)),
        "operation createChannel"
    );
    // the scan source's own operations are gone: a scanner is a channel of kind `scanner`
    assert!(
        !flat.contains(r#"name: "createScanSource""#) && !flat.contains(r#"name: "deleteScanSource""#),
        "createScanSource and deleteScanSource are gone"
    );
    let component = include_str!("../../component/src/lib.rs");
    assert!(!component.contains("ScanSource") && !component.contains("scan_source"));
    // the carrier rooms only makes rooms; the caller creates the channel and system links it
    let room_maker = &flat[flat.find(r#"name: "roomMaker""#).unwrap()..flat.find(r#"name: "readerGrantor""#).unwrap()];
    assert!(!room_maker.contains("dms:ScanSource"), "{room_maker}");
    assert!(
        flat.contains(r#"{ type: "dms:Document", on: "content", phase: "after", op: "onContent" }"#),
        "hook"
    );
    assert!(
        flat.contains(r#"{ type: "dms:Document", on: "text", textType: "dms:md", phase: "after", op: "onText" }"#),
        "text hook on md"
    );
    assert!(
        flat.contains(r#"{ filter: "@stored", on: "leave", op: "onGone" }"#)
            && flat.contains(r#"stored: { type: "dms:Document", where: "_content.exists()" }"#),
        "filter hook on deleted documents"
    );
    // the readers' links are weak: the kernel ends them when a reader is deleted, no hook
    assert!(
        !flat.contains("onCarrierGone") && !flat.contains(r#"type: "base:Carrier""#),
        "no hook on carriers"
    );
    // `source` is linked by the module's carriers only (guardChannel), no hook of its own
    assert!(
        !flat.contains("checkSourceLink")
            && flat.contains(r#"{ type: "dms:Document", on: "link", end: "source", phase: "before", op: "guardChannel" }"#),
        "the guard on linking a source"
    );
    let component = include_str!("../../component/src/lib.rs");
    assert!(!component.contains("checkSourceLink") && !component.contains("check_source_link"));
    // clerks move documents through `file` only; they read rooms, so that `may` answers at a room
    let clerk = &flat[flat.find(r#"name: "clerk""#).unwrap()..flat.find(r#"name: "channelReader""#).unwrap()];
    assert!(
        !clerk.contains(r#""place""#) && !clerk.contains(r#""remove""#),
        "clerk has no place or remove"
    );
    assert!(clerk.contains(r#"{ sign: "+", art: ["read"], types: ["base:Room"], room: "root" }"#));
    // clerks read the records and start work again through `retry`; they write no record
    assert!(clerk.contains(r#"{ sign: "+", art: ["read"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" }"#));
    assert!(!clerk.contains("dms:Rendition") && !clerk.contains("dms:UnpackAttempt"));
    assert!(clerk.contains(r#"{ sign: "+", art: ["write", "create", "delete"], types: ["dms:Document", "dms:Binder"], room: "root" }"#));
    // images come from the renderers through the module; a clerk edits and deletes them only
    assert!(clerk.contains(r#"{ sign: "+", art: ["write", "delete"], types: ["dms:Image"], room: "root" }"#));
    assert_eq!(clerk.matches("dms:Image").count(), 1, "the clerk names images once: no create");
    // the unpacker locks and fails the work type and creates nothing; the carrier creates and
    // deletes parts only
    let unpacker = &flat[flat.find(r#"name: "unpacker""#).unwrap()..flat.find(r#"name: "importer""#).unwrap()];
    assert_eq!(unpacker.matches("dms:Document").count(), 1, "the unpacker names documents once");
    assert!(unpacker.contains(r#"{ sign: "+", art: ["read", "derive"], types: ["dms:Document"], room: "root" }"#));
    assert!(unpacker.contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:UnpackPending"], room: "root" }"#));
    assert!(unpacker.contains(r#"{ sign: "+", art: ["read"], types: ["dms:UnpackLog"], room: "root" }"#));
    assert!(!unpacker.contains("dms:UnpackRecord"), "no records of unpacking any more");
    assert_eq!(unpacker.matches(r#"sign: "+""#).count(), 3, "three rights");
    // the e-invoice drone reads documents, locks and fails its work type, reads the log; writes
    // no document and creates nothing
    let reader = &flat[flat.find(r#"name: "einvoiceReader""#).unwrap()..flat.find(r#"name: "channelAdmin""#).unwrap()];
    assert!(reader.contains(r#"name: "einvoiceReader", assign: "account", rights: ["#));
    // declared at the placeholder room: assigned at the rooms of the channels it reads
    assert!(reader.contains(r#"{ sign: "+", art: ["read"], types: ["dms:Document"], room: "dms-nobody" }"#));
    assert!(reader.contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:EInvoicePending"], room: "dms-nobody" }"#));
    assert!(reader.contains(r#"{ sign: "+", art: ["read"], types: ["dms:EInvoiceLog"], room: "dms-nobody" }"#));
    assert!(!reader.contains(r#"room: "root""#));
    assert_eq!(reader.matches(r#"sign: "+""#).count(), 3, "three rights");
    assert!(!reader.contains(r#""create""#) && !reader.contains(r#""delete""#) && !reader.contains(r#""derive""#));
    assert!(component.contains(r#""finishEInvoice" =>"#));
    // the transaction hook, run once at the end of an order
    assert!(flat.contains(r#"{ name: "checkArchives", hookOnly: true }"#));
    assert!(flat.contains(
        r#"{ type: "dms:Document", phase: "transaction", on: ["create", "content", "attach", "detach", "part"], op: "checkArchives" }"#
    ));
    assert!(component.contains(r#""checkArchives" =>"#));
    // the hook after a detach that writes the log of a discarded unpacking
    assert!(flat.contains(r#"{ name: "onUnpackDetached", impersonates: ["system"], hookOnly: true }"#));
    assert!(flat.contains(r#"{ type: "dms:Document", on: "detach", phase: "after", op: "onUnpackDetached" }"#));
    assert!(component.contains(r#""onUnpackDetached" =>"#));
    // the carrier deletes documents without a condition; the code deletes only parts of the archive
    assert!(flat.contains(r#"{ sign: "+", art: ["delete"], types: ["dms:Document"], room: "root" }"#));
    // the core checks a conditional create of a carrier in a module operation at the end of the
    // order against the caller (the unpacker), who may not create documents: unconditional
    assert!(flat.contains(r#"{ sign: "+", art: ["create"], types: ["dms:Document"], room: "root" }"#));
    assert!(!flat.contains(r#"art: ["create", "delete"], types: ["dms:Document"]"#));
    // `import` reads the end `room` of a scan source as `system`; `get` lists only readable targets
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:Room"], room: "root" }"#),
        "keeper reads rooms"
    );
    // the carrier creates the images of renderers, the renderer creates none
    assert!(keeper.contains(r#"{ sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:Image"], room: "root" }"#));
    let renderer = &flat[flat.find(r#"name: "renderer""#).unwrap()..flat.find(r#"name: "unpacker""#).unwrap()];
    assert!(
        !renderer.contains(r#"art: ["create"], types: ["dms:Image"]"#),
        "renderer creates no images"
    );
    assert!(!renderer.contains(r#""create"], types: ["dms:Image""#));
    // renderers have the derived texts written, also on frozen documents, and write their records
    assert!(renderer.contains(r#"{ sign: "+", art: ["read", "derive"], types: ["dms:Document"], room: "root" }"#));
    assert!(renderer.contains(r#"{ sign: "+", art: ["read", "write"], types: ["dms:RenderRecord"], room: "dms-work" }"#));
    assert!(!renderer.contains("dms:Rendition"));
    // the carrier writes derived texts of frozen documents and keeps the records
    assert!(keeper.contains(r#"{ sign: "+", art: ["derive"], types: ["dms:Document"], room: "root" }"#));
    assert!(keeper.contains(
        r#"{ sign: "+", art: ["read", "create", "write", "delete"], types: ["dms:RenderRecord", "dms:UnpackRecord"], room: "dms-work" }"#
    ));
    // readers read no records
    let reader = &flat[flat.find(r#"name: "reader""#).unwrap()..flat.find(r#"name: "clerk""#).unwrap()];
    assert!(!reader.contains("Record") && !reader.contains("dms:Rendition") && !reader.contains("dms:UnpackAttempt"));
}

/// `src` with every run of white space made one space.
fn flat_of(src: &str) -> String {
    src.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Binders hold their documents in the kernel's folder part since 0.8.0: `base:Folder.items` is a
/// datum of the binder, so filing a document into a binder needs write on the binder and read on
/// the document; `name` and `items` are no attributes of `dms:Binder` any more. The view `binders`
/// counts, lists and takes dropped files over `items`; every document node shows its folders over
/// the kernel's end `_folders`, next to `concerns`.
#[test]
fn binders_hold_their_documents_in_items() {
    let types = flat_of(include_str!("../../../i3cm/types/documents.ts"));
    let binder = &types[types.find("export class Binder extends Folder {").unwrap()..];
    let binder = &binder[..binder.find('}').unwrap()];
    assert!(!binder.contains("items") && !binder.contains("name"), "{binder}");
    assert!(!types.contains(r#""binders">"#), "the end binders is gone");
    // a binder is never frozen
    let from = types.find("export class Binder extends Folder {").unwrap();
    let deco = &types[types[..from].rfind("@ns(").unwrap()..from];
    assert!(deco.trim().starts_with(r#"@ns("dms") @noFreeze"#), "a binder never freezes: {deco}");
    // the document keeps `concerns` as its own datum
    assert!(types.contains(r#"@weak concerns!: Ref<AnyObject, "documents">[];"#));

    let aspects = flat_of(include_str!("../../../i3cm/aspects/documents.ts"));
    let view = &aspects[aspects.find(r#"export const binders = aspect("binders""#).unwrap()..];
    let view = &view[..view[1..].find("export const").map_or(view.len(), |i| i + 1)];
    assert!(view.contains(r#"documentCount: "items.count()""#), "{view}");
    assert!(
        view.contains(r#"documents: { path: "items", folder: true, dropType: "dms:Document" }"#),
        "{view}"
    );
    assert!(view.contains(r#"documents: { path: "items", columns:"#), "{view}");
    assert!(
        !view.contains(r#"path: "documents""#) && !view.contains("documents.count()"),
        "{view}"
    );
    let node = &aspects[aspects.find("const documentNode = {").unwrap()..];
    let node = &node[..node.find("};").unwrap()];
    assert!(
        node.contains(r#"tabs: { concerns: { path: "concerns" }, binders: { path: "_folders" } }"#),
        "{node}"
    );
    assert!(node.contains(r#"concerns: "concerns.count()""#));
    // every view that shows documents names the new tab
    for lang in [include_str!("../../../i3cm/i18n/en.ftl"), include_str!("../../../i3cm/i18n/de.ftl")] {
        for aspect in ["filing", "senders", "unfiled", "binders", "channels", "rendering", "untextured"] {
            assert!(lang.contains(&format!("dms-{aspect}--label-binders = ")), "{aspect}");
        }
    }
}

/// Documents, binders and scan sources have a default view, so that the default search (and the
/// search field of the UI) finds them: an icon of `i3cm/ui/icons/`, the views that show them, and
/// a description in English and German whose values stand outside any emphasis. Types without one
/// stay out of the default search: images (parts of their document), the records, the upgrade
/// marks, and the two attachable types.
#[test]
fn searchable_types_have_a_default_view() {
    let types = flat_of(include_str!("../../../i3cm/types/documents.ts"));
    let deco_of = |class: &str| {
        let from = types
            .find(&format!("export class {class} {{"))
            .or_else(|| types.find(&format!("export class {class} extends ")))
            .unwrap();
        let start = types[..from].rfind("*/").unwrap() + 2;
        types[start..from].trim().to_string()
    };
    let wanted = [
        (
            "Document",
            r#"@defaultView({ icon: "document.svg", views: ["dms:filing", "dms:senders", "dms:unfiled"] })"#,
        ),
        ("Binder", r#"@defaultView({ icon: "binder.svg", views: ["dms:binders"] })"#),
        ("Channel", r#"@defaultView({ icon: "channel.svg", views: ["dms:channels"] })"#),
    ];
    for (class, view) in wanted {
        assert!(deco_of(class).contains(view), "{class}: {}", deco_of(class));
    }
    for class in [
        "Image",
        "RenderRecord",
        "UnpackRecord",
        "UpgradeFailure",
        "Rendition",
        "UnpackAttempt",
        // deprecated, no longer created: found as the channel it is
        "ScanSource",
    ] {
        assert!(!deco_of(class).contains("@defaultView"), "{class}");
    }
    assert!(!types.contains("@iconWeight"));

    // every view named shows the type as its entry
    let aspects = flat_of(include_str!("../../../i3cm/aspects/documents.ts"));
    for (aspect, entry) in [
        ("filing", "Document"),
        ("senders", "Document"),
        ("unfiled", "Document"),
        ("binders", "Binder"),
        ("channels", "Channel"),
    ] {
        let at = aspects.find(&format!(
            r#"export const {aspect} = aspect("{aspect}", {{ entry: {{ type: "dms:{entry}""#
        ));
        assert!(at.is_some(), "{aspect}");
    }

    // the icons are plain SVG in the colour of the frame
    for icon in [
        include_str!("../../../i3cm/ui/icons/document.svg"),
        include_str!("../../../i3cm/ui/icons/binder.svg"),
        include_str!("../../../i3cm/ui/icons/channel.svg"),
    ] {
        assert!(icon.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""), "{icon}");
        assert!(icon.contains("stroke=\"currentColor\""), "{icon}");
        for banned in ["style", "<script", "<image", "<text", "<a ", "href", "<!"] {
            assert!(!icon.contains(banned), "{banned} in {icon}");
        }
    }

    // a description in both languages, names present, no emphasis around a value
    for lang in [include_str!("../../../i3cm/i18n/en.ftl"), include_str!("../../../i3cm/i18n/de.ftl")] {
        for class in ["Document", "Binder", "Channel"] {
            assert!(lang.contains(&format!("dms-{class}-name = ")), "{class}");
            let key = format!("dms-{class}--view-description = ");
            let line = lang.lines().find(|l| l.starts_with(&key)).unwrap_or_else(|| panic!("{key}"));
            assert!(line.contains("{ $"), "{line}");
            assert!(!line.contains('*') && !line.contains('_') && !line.contains('`'), "{line}");
        }
        for class in ["Image", "RenderRecord", "UnpackRecord", "UpgradeFailure", "ScanSource"] {
            assert!(!lang.contains(&format!("dms-{class}--view-description")), "{class}");
        }
    }
}

/// Kernel 0.12 refuses profiles with conditions: no right in `profiles` has `when` or a sign other
/// than `+`. `channelReader` has one right at the empty placeholder room, which the module declares;
/// the deprecated `sourceReader` and `sourceAdmin` have none.
#[test]
fn profiles_have_no_conditions() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let profiles = &flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()];
    // code only: comments may speak of conditions
    let mut code = String::new();
    let mut rest = profiles;
    while let Some(i) = rest.find("/*") {
        code.push_str(&rest[..i]);
        rest = &rest[i + rest[i..].find("*/").unwrap() + 2..];
    }
    code.push_str(rest);
    assert!(!code.contains("when"), "a right with a condition");
    assert!(!code.contains(r#"sign: "-""#), "a right with the sign -");
    assert_eq!(code.matches("{ sign:").count(), code.matches(r#"sign: "+""#).count());
    // the deprecated profiles stay declared without rights: what is left of their assignments
    // gives nothing, and the carrier `readers` may end those of `sourceReader`
    let reader = &code[code.find(r#"name: "sourceReader""#).unwrap()..code.find(r#"name: "renderer""#).unwrap()];
    assert!(
        reader.starts_with(r#"name: "sourceReader", assign: "data", rights: [] },"#),
        "{reader}"
    );
    assert_eq!(reader.matches("{ sign:").count(), 0, "no right");
    let admin = &code[code.find(r#"name: "sourceAdmin""#).unwrap()..code.find(r#"name: "intakeResponsible""#).unwrap()];
    assert!(admin.starts_with(r#"name: "sourceAdmin", rights: [] },"#), "{admin}");
    assert_eq!(admin.matches("{ sign:").count(), 0, "no right");
    let reader = &code[code.find(r#"name: "channelReader""#).unwrap()..code.find(r#"name: "sourceReader""#).unwrap()];
    assert_eq!(reader.matches("{ sign:").count(), 1, "one right");
    assert!(reader.contains(
        r#"{ sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:Channel", "dms:ChannelFault", "dms:RejectedCases"], room: "dms-nobody" }"#
    ));
    assert!(flat.contains(&format!(
        r#"export const rooms: string[] = ["dms", "{}", "{}"];"#,
        crate::WORK_ROOM,
        crate::PLACEHOLDER_ROOM
    )));
    // placeholder until the kernel tag with room kinds exists (see the comment in module.ts)
    assert!(flat.contains(r#"version: "0.8.0-alpha.7", minKernel: "0.13.0-beta.6""#));
    let cargo = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml")).unwrap();
    assert!(cargo.contains(r#"version = "0.8.0-alpha.7""#), "workspace version");
    // the profiles of seats name no fixed room and are no data profiles (the kernel refuses both
    // at a seat); the e-invoice seat takes accounts only
    let seat = &code[code.find(r#"name: "readsChannel""#).unwrap()..];
    let (reads_channel, reads_einvoices) = seat.split_at(seat.find(r#"name: "readsEInvoices""#).unwrap());
    // persons and groups of persons: `assign` stays at its default `person` (the kernel refuses a
    // group only at a seat whose profiles are for accounts)
    assert!(reads_channel.starts_with(r#"name: "readsChannel", rights: ["#), "{reads_channel}");
    assert!(reads_channel.contains(
        r#"{ sign: "+", art: ["read"], types: ["dms:Document", "dms:Image", "dms:Channel", "dms:ChannelFault", "dms:RejectedCases"] }"#
    ));
    assert!(reads_einvoices.starts_with(r#"name: "readsEInvoices", assign: "account", rights: ["#));
    for p in [reads_channel, reads_einvoices] {
        assert!(!p.contains("room:"), "a seat profile with a fixed room: {p}");
    }
    assert_eq!(reads_einvoices.matches("{ sign:").count(), 3);
}

/// The kind of the channels' rooms with its two seats, the folder type of binders, and the
/// declarations the kernel's rooms, seats and folders rely on.
#[test]
fn rooms_seats_and_folders_are_declared() {
    let flat = module_flat();
    let kinds = &flat[flat.find("export const roomKinds: RoomKindDef[] = [").unwrap()..flat.find("export const folderTypes").unwrap()];
    assert!(
        kinds.contains(
            r#"name: "channel", title: { de: "Kanalraum", en: "Channel room" }, serves: { type: "dms:Channel", via: "channelRoom" }"#
        ),
        "{kinds}"
    );
    assert!(kinds.contains(r#"{ name: "recipients", title: { de: "Empfänger", en: "Recipients" }, profiles: ["readsChannel"], fill: "operation", operation: "dms:setChannelReaders","#), "{kinds}");
    assert!(
        kinds.contains(
            r#"{ name: "einvoiceProcessor", title: { de: "E-Rechnungs-Verarbeiter", en: "E-invoice processors" }, profiles: ["readsEInvoices"], fill: "grant" }"#
        ),
        "{kinds}"
    );
    // the former names stay declared, deprecated, for one version (the update moves their holders)
    assert!(kinds.contains(r#"{ name: "readers", title: { de: "Leser (veraltet)", en: "Readers (deprecated)" }, profiles: ["readsChannel"], fill: "operation", operation: "dms:setChannelReaders","#), "{kinds}");
    assert!(
        kinds.contains(
            r#"{ name: "einvoice", title: { de: "E-Rechnung (veraltet)", en: "E-invoices (deprecated)" }, profiles: ["readsEInvoices"], fill: "grant" }"#
        ),
        "{kinds}"
    );
    assert_eq!(crate::KIND_CHANNEL, "dms:channel");
    assert!(
        flat.contains(
            r#"export const folderTypes: FolderTypeDef[] = [ { type: "dms:Binder", accepts: ["dms:Document"], itemsFrom: "items", nameFrom: "name", upload: "dms:intoBinder" }, ];"#
        )
    );
    assert!(flat.contains(r#"{ name: "intoBinder", impersonates: ["system"], kernelOnly: true }"#));
    assert!(flat.contains(r#"{ name: "setChannelReaders", impersonates: ["system"] }"#));
    assert!(flat.contains(r#"{ name: "upgradeChannels", hookOnly: true, impersonates: ["rooms", "readers"] }"#));
    // the former reader assignments, read and ended by the upgrade hook as `readers` with a plain
    // query on the indexed attribute `profile`, no named filter
    assert!(!flat.contains("upgradeReaderAssignments"));
    assert_eq!(
        crate::seats::WHERE_READER_ASSIGNMENTS,
        "profile in ('dms:channelReader', 'dms:sourceReader', 'dms:einvoiceReader')"
    );
    // the kernel runs no hooks on `place` and `remove` yet (its module check refuses them): the
    // guard is written, but neither declared nor dispatched
    assert!(!flat.contains(r#" on: "place""#) && !flat.contains(r#" on: "remove""#));
    assert!(!flat.contains(r#"name: "guardPlacement""#));
    // the binders of earlier versions are moved by the kernel's module sync (feature
    // `folder-supertype`), from the reference and attribute `dms:Binder` no longer declares
    let types = flat_of(include_str!("../../../i3cm/types/documents.ts"));
    let binder = &types[types.find("export class Binder extends Folder {").unwrap()..];
    let binder = &binder[..binder.find('}').unwrap()];
    assert!(!binder.contains("name") && !binder.contains("items"), "{binder}");
    // the readers are the seat's: no hook on the end any more, and the carrier `system` seats
    assert!(!flat.contains(r#"end: "channelReaders""#));
    assert!(!flat.contains(r#"op: "keepReaders""#) && !flat.contains(r#"name: "keepReaders""#));
    let keeper = &flat[flat.find(r#"name: "keeper""#).unwrap()..flat.find(r#"name: "roomMaker""#).unwrap()];
    assert!(keeper.contains(r#"{ sign: "+", art: ["grant"], types: ["base:GroupMembership"], room: "dms" }"#));
    // the step `contentHash` finds only this module's hashes (`HASH_PREFIX`): a hash another
    // module wrote would be walked again in every run
    assert!(flat.contains(&format!(
        r#"upgradeContentHash: {{ type: "dms:Document", where: "contentHash.startsWith('{}') and not(_frozen = true)" }}"#,
        crate::HASH_PREFIX
    )));
    // the part `base:Group`, where the kernel marks a seat group (`seat`): the right on
    // `base:Carrier` does not read it, so without this right no group's kind is known
    assert!(
        keeper.contains(r#"{ sign: "+", art: ["read"], types: ["base:Group"], room: "root" }"#),
        "keeper reads groups"
    );
    let types = flat_of(include_str!("../../../i3cm/types/documents.ts"));
    assert!(types.contains(r#"@seat("channel", ["recipients", "readers"]) @weak channelReaders!: Ref<Carrier, "readableChannels">[];"#));
    assert!(
        types.contains("export class Binder extends Folder { description?: string; }"),
        "binder"
    );
    let component = include_str!("../../component/src/lib.rs");
    for op in ["setChannelReaders", "intoBinder"] {
        assert!(component.contains(&format!("\"{op}\" =>")), "{op}");
    }
    assert!(!component.contains("\"guardPlacement\" =>"));
    assert!(!component.contains("keepReaders"));
}

/// The ladder of a PDF in the work lists: text layer first, then docling whatever the text layer's
/// outcome; no OCR list is left, fresh images go to docling at once, records of the former family
/// `ocr` go to docling.
#[test]
fn pdf_ladder_runs_text_layer_then_docling() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let filter = |name: &str| -> String {
        let from = flat.find(&format!("{name}: {{")).unwrap_or_else(|| panic!("filter {name}"));
        let rest = &flat[from..];
        rest[..rest.find(" },").unwrap()].to_string()
    };
    for gone in ["needsMdOcr", "needsMdOcrFirst"] {
        assert!(!flat.contains(&format!("{gone}: {{")), "{gone} is gone");
    }
    let pdf = "mediaType = 'application/pdf'";
    let layer = filter("needsMdTextLayer");
    assert!(
        layer.contains(&format!("{pdf} and (mdStage.empty() or (mdStage = 'text'")),
        "text layer first"
    );
    let docling = filter("needsMdDocling");
    assert!(
        docling.contains(&format!(
            "({pdf} and mdStage = 'text' and not(mdOutcome = 'failed' and mdTries < 3))"
        )),
        "docling after the text layer, whatever its outcome"
    );
    assert!(
        docling.contains("'image/gif') and mdStage = 'ocr')"),
        "records of the former OCR to docling"
    );
    // fresh PDFs: text layer only; fresh images and Office files: docling
    let fresh = docling.split(" or ").find(|p| p.contains("mdStage.empty()")).unwrap();
    assert!(!fresh.contains("application/pdf") && fresh.contains("image/jpeg") && fresh.contains("mdStage.empty()"));
    // a failure retries its own family and moves nothing up the ladder
    assert!(layer.contains("(mdStage = 'text' and mdOutcome = 'failed' and mdTries < 3)") && !layer.contains("image/"));
    assert!(docling.contains("mdStage = 'docling' and mdOutcome = 'failed' and mdTries < 3)"));
    for name in ["needsMdTextLayer", "needsMdDocling", "needsMdConvert", "needsMdText", "needsMd"] {
        let f = filter(name);
        assert_eq!(f.matches('(').count(), f.matches(')').count(), "{name}: parentheses");
    }
    let overview = filter("needsMd");
    assert!(overview.contains(&format!("({pdf} and mdStage = 'text')")));
    assert!(overview.contains("'image/gif') and mdStage = 'ocr')"));
    // a retry only for the family that handles the media type, as in the work lists
    assert!(
        !overview.contains("(mdOutcome = 'failed' and mdTries < 3)"),
        "needsMd retries per family"
    );
    // docling ends the ladder: no list takes a document after docling judged it poor or empty
    for name in ["needsMdTextLayer", "needsMdDocling", "needsMdConvert", "needsMdText", "needsMd"] {
        let f = filter(name);
        assert!(!f.contains("mdStage = 'docling' and mdOutcome in"), "{name} after docling");
        assert!(!f.contains("mdStage in ('text', 'ocr', 'docling')"), "{name} after docling");
    }
    assert!(!filter("needsMdText").contains("application/pdf"));
    // text parts of mails go to the text family
    for media in [
        "message/delivery-status",
        "text/rfc822-headers",
        "text/calendar",
        "application/ics",
        "text/x-amp-html",
    ] {
        assert!(filter("needsMdText").contains(&format!("'{media}'")), "needsMdText {media}");
        assert_eq!(
            overview.matches(&format!("'{media}'")).count(),
            3,
            "needsMd {media}: listed, retried and by the mark of new content"
        );
        for other in ["needsMdTextLayer", "needsMdDocling", "needsMdConvert"] {
            assert!(!filter(other).contains(&format!("'{media}'")), "{other} {media}");
        }
    }
}

#[test]
fn time_stamps_are_rfc3339_in_utc() {
    use crate::time::rfc3339;
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(rfc3339(1_795_902_600), "2026-11-28T21:50:00Z");
    assert_eq!(rfc3339(4_107_542_399), "2100-02-28T23:59:59Z");
}

#[test]
fn time_stamps_are_read_as_times() {
    use crate::time::{is_date, parse_rfc3339};
    assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some((0, 0)));
    assert_eq!(parse_rfc3339("2026-11-28T21:50:00.5Z"), Some((1_795_902_600, 500_000_000)));
    assert_eq!(
        parse_rfc3339("2026-11-28T22:50:00.123456+01:00"),
        Some((1_795_902_600, 123_456_000))
    );
    assert!(parse_rfc3339("2026-11-28T10:00:00Z") < parse_rfc3339("2026-11-28T10:00:00.5Z"));
    for bad in [
        "2026-11-28",
        "2026-02-30T00:00:00Z",
        "2026-11-28T25:00:00Z",
        "2026-11-28T10:00:00",
        "2026-11-28T10:00:00.Z",
    ] {
        assert_eq!(parse_rfc3339(bad), None, "{bad}");
    }
    assert!(is_date("2024-02-29") && !is_date("2025-02-29") && !is_date("2100-02-29") && is_date("2000-02-29"));
    assert!(!is_date("2026-13-01") && !is_date("2026-04-31") && !is_date("2026-1-01") && !is_date("+026-01-01"));
}

/// Only `import` (as the caller) and `addParts` (as the carrier, parts only) create documents.
#[test]
fn documents_are_created_in_two_places_only() {
    let sources = [
        ("import.rs", include_str!("import.rs")),
        ("unpack.rs", include_str!("unpack.rs")),
        ("render.rs", include_str!("render.rs")),
        ("content.rs", include_str!("content.rs")),
        ("source.rs", include_str!("source.rs")),
        ("channel.rs", include_str!("channel.rs")),
        ("text.rs", include_str!("text.rs")),
        ("gone.rs", include_str!("gone.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("time.rs", include_str!("time.rs")),
        ("view.rs", include_str!("view.rs")),
        ("mdplain.rs", include_str!("mdplain.rs")),
        ("parts.rs", include_str!("parts.rs")),
        ("records.rs", include_str!("records.rs")),
        ("file.rs", include_str!("file.rs")),
        ("retry.rs", include_str!("retry.rs")),
        ("loose.rs", include_str!("loose.rs")),
        ("upgrade.rs", include_str!("upgrade.rs")),
    ];
    let creating: Vec<&str> = sources
        .iter()
        .filter(|(_, s)| s.contains(r#""op": "create""#) && s.contains("DOCUMENT: attrs"))
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(creating, vec!["import.rs", "unpack.rs"]);
}

/// An object lies in several rooms: the object view names `rooms`, and no code reads a single
/// `room` from it (`rooms_of` reads the list).
#[test]
fn no_code_reads_a_single_room() {
    let sources = [
        ("import.rs", include_str!("import.rs")),
        ("unpack.rs", include_str!("unpack.rs")),
        ("render.rs", include_str!("render.rs")),
        ("content.rs", include_str!("content.rs")),
        ("source.rs", include_str!("source.rs")),
        ("channel.rs", include_str!("channel.rs")),
        ("text.rs", include_str!("text.rs")),
        ("gone.rs", include_str!("gone.rs")),
        ("lib.rs", include_str!("lib.rs")),
        ("time.rs", include_str!("time.rs")),
        ("view.rs", include_str!("view.rs")),
        ("mdplain.rs", include_str!("mdplain.rs")),
        ("parts.rs", include_str!("parts.rs")),
        ("records.rs", include_str!("records.rs")),
        ("file.rs", include_str!("file.rs")),
        ("retry.rs", include_str!("retry.rs")),
        ("loose.rs", include_str!("loose.rs")),
        ("upgrade.rs", include_str!("upgrade.rs")),
        ("component", include_str!("../../component/src/lib.rs")),
    ];
    for (name, src) in sources {
        for pattern in [r#"get("room")"#, r#"["room"]"#, r#"get("_room")"#, ".room("] {
            assert!(!src.contains(pattern), "{name} reads a single room: {pattern}");
        }
    }
    let view = serde_json::json!({ "rooms": ["r1", { "id": "r2" }], "room": "old" });
    assert_eq!(crate::view::rooms_of(&view), vec!["r1", "r2"]);
    assert!(crate::view::rooms_of(&serde_json::json!({ "room": "old" })).is_empty());
}

/// Frozen documents are in the work lists again: the filters read the records, which never freeze,
/// so no filter names `_frozen` (at a record it would always hold and only read like an exclusion),
/// and no record carries a copy `frozen` of its document.
#[test]
fn work_lists_leave_out_no_frozen_document() {
    let src = module_src();
    // the work lists; the filters of `upgradeStock` find the stock, not work
    let filters: String = src[src.find("export const filters").unwrap()..]
        .lines()
        .filter(|l| !l.trim_start().starts_with("upgrade"))
        .collect();
    assert!(!filters.contains("_frozen"), "a filter names _frozen");
    let types = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/types/documents.ts")).unwrap();
    for record in ["RenderRecord", "UnpackRecord"] {
        let from = types
            .find(&format!("export class {record} {{"))
            .unwrap_or_else(|| panic!("{record}"));
        let body = &types[from..from + types[from..].find("\n}").unwrap()];
        assert!(!body.contains("frozen"), "{record} has a field frozen");
        let deco = &types[types[..from].rfind("@ns(").unwrap()..from];
        assert!(deco.contains("@noFreeze"), "{record} never freezes");
    }
    assert!(types.contains("@derivedTexts(\"md\", \"mdplain\")"));
    // the work lists are on the records
    let flat = module_flat();
    for name in ["needsMdDocling", "needsMdTextLayer", "needsMdConvert", "needsMdText", "needsMd"] {
        assert!(
            flat.contains(&format!(
                r#"{name}: {{ type: "dms:RenderRecord", where: `((document.contentPending.empty() or caughtUp = true) and hasMd = false"#
            )),
            "{name}"
        );
    }
    // the unpackers' work list is on the work type at the archive, which holds it open for freezing
    assert!(flat.contains(r#"unpack: { type: "dms:UnpackPending", where: "sha256.exists()" }"#));
    assert!(!flat.contains("needsUnpack"));
    let from = types.find("export class UnpackPending {").expect("UnpackPending");
    let deco = &types[types[..from].rfind("@ns(").unwrap()..from];
    for d in ["@noFreeze", "@retries(3)", "@failureContext(\"unpack\")"] {
        assert!(deco.contains(d), "UnpackPending {d}");
    }
    // since kernel 0.13.0-beta.3 every type but an original one moves with the object, and typecat
    // warns about the mark (`movesWithHost.no_effect`): the module's facets no longer carry it
    assert!(
        !types.contains("@movesWithHost") && !types.contains("movesWithHost,"),
        "no @movesWithHost"
    );
    // the e-invoice drones' work list, on their work type, as the unpackers'
    assert!(flat.contains(r#"einvoice: { type: "dms:EInvoicePending", where: "einvoiceSha256.exists()" }"#));
    let from = types.find("export class EInvoicePending {").expect("EInvoicePending");
    let deco = &types[types[..from].rfind("@ns(").unwrap()..from];
    for d in ["@requires(Document)", "@noFreeze", "@retries(3)", "@failureContext(\"einvoice\")"] {
        assert!(deco.contains(d), "EInvoicePending {d}");
    }
    let from = types.find("export class EInvoiceLog {").expect("EInvoiceLog");
    let deco = &types[types[..from].rfind("@ns(").unwrap()..from];
    assert!(!deco.contains("@noFreeze"), "the log freezes with its document");
    // attachable types: every attribute name carries the prefix, so that a condition of another
    // module naming an attribute without its type stays unambiguous at a document
    for class in ["EInvoicePending", "EInvoiceLog"] {
        let from = types.find(&format!("export class {class} {{")).expect(class);
        let body = &types[from..from + types[from..].find("\n}").unwrap()];
        let names: Vec<&str> = body
            .lines()
            .skip(1)
            .map(|l| l.trim().trim_start_matches("@indexed ").trim())
            .filter(|l| !l.is_empty() && !l.starts_with("/") && !l.starts_with('*'))
            .map(|l| l.split(['!', '?', ':']).next().unwrap())
            .collect();
        assert!(!names.is_empty(), "{class}");
        for n in names {
            assert!(n.starts_with("einvoice"), "{class}.{n} without the prefix einvoice");
        }
    }
}

/// The kernel the module is built and checked against is the one it requires: `minKernel`, the
/// `kernel-ref` of the CI job and the kernel tag the load check checks out name the same version in
/// full, and `tools/catalog-check` uses the tag's commit, which ci.yml names. The WIT copy names
/// the same tag and commit.
#[test]
fn the_kernel_versions_agree() {
    let module = include_str!("../../../i3cm/module.ts");
    let min = module.split(r#"minKernel: ""#).nth(1).and_then(|r| r.split('"').next()).unwrap();
    let tag = format!("v{min}");
    let ci = include_str!("../../../.github/workflows/ci.yml");
    let refs: Vec<&str> = ci
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            l.strip_prefix("kernel-ref:").or_else(|| l.strip_prefix("ref:"))
        })
        .map(|r| r.split('#').next().unwrap().trim())
        .collect();
    assert_eq!(refs, [tag.as_str(), tag.as_str()], "kernel-ref of ci, ref of kernel-model");
    let check = include_str!("../../../tools/catalog-check/Cargo.toml");
    let rev = check.split(r#"rev = ""#).nth(1).and_then(|r| r.split('"').next()).unwrap();
    assert_eq!(rev.len(), 40, "a full commit: {rev}");
    assert!(
        check.contains(&format!("(tag {tag}, its commit)")),
        "tools/catalog-check names {tag}"
    );
    assert!(
        ci.contains(&format!("the tag {tag} (commit {})", &rev[..7])),
        "ci.yml names the commit of {tag} that tools/catalog-check uses ({rev})"
    );
    // the WIT copy is the tag's
    let wit = include_str!("../../wit/module.wit");
    let first = wit.lines().next().unwrap();
    assert!(
        first.contains(&format!("at the tag {tag} (commit {rev})")),
        "the WIT copy names the tag"
    );
    // the features the module relies on
    assert!(module.contains(
        r#"kernelFeatures: ["blockers", "clone", "weak-references", "room-kinds", "seats", "folders", "folder-supertype", "query-room", "get-with", "host-room-protection"]"#
    ));
}

/// Who each profile is meant for (`assign`, a hint for user interfaces): the readers of channels
/// are assigned by the module from `channelReaders`, never by hand; the profiles of drones and of
/// the module's carriers are for accounts; every other profile is for persons (the default).
#[test]
fn profiles_say_who_they_are_meant_for() {
    let flat = module_flat();
    let profiles = &flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()];
    let names: Vec<&str> = profiles
        .match_indices("{ name: \"")
        .map(|(i, m)| {
            let rest = &profiles[i + m.len()..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect();
    // the profiles end before the room kinds, whose seats are named too
    let names: Vec<&str> = names.into_iter().take_while(|n| *n != "channel").collect();
    assert_eq!(names.len(), 19, "{names:?}");
    for name in names {
        let assign = match name {
            "channelReader" | "sourceReader" => Some("data"),
            "renderer" | "unpacker" | "einvoiceReader" | "readsEInvoices" | "importer" | "keeper" | "roomMaker" | "readerGrantor"
            | "facetKeeper" => Some("account"),
            _ => None,
        };
        let head = format!("{{ name: \"{name}\",");
        match assign {
            Some(a) => assert!(profiles.contains(&format!("{head} assign: \"{a}\",")), "{name}"),
            None => {
                let at = profiles.find(&head).unwrap();
                let decl = &profiles[at..];
                let decl = &decl[..decl.find(" rights: [").or_else(|| decl.find(" includes:")).unwrap_or(decl.len())];
                assert!(!decl.contains("assign:"), "{name}: {decl}");
            }
        }
    }
}

/// The module names itself in its pages and the administration tree.
#[test]
fn module_title_in_both_languages() {
    for lang in [include_str!("../../../i3cm/i18n/en.ftl"), include_str!("../../../i3cm/i18n/de.ftl")] {
        assert!(
            lang.lines()
                .any(|l| l.starts_with("dms-module-title = ") && l.len() > "dms-module-title = ".len())
        );
        assert!(!lang.contains("dms-inbox--"));
    }
}

/// The types a profile has the art `art` on at the root room, as `module.ts` declares them.
fn arts_at_root(profile: &str, next: &str, art: &str) -> Vec<String> {
    let flat = module_flat();
    let section = &flat[flat.find(&format!(r#"name: "{profile}""#)).unwrap()..flat.find(&format!(r#"name: "{next}""#)).unwrap()];
    let mut out = vec![];
    for right in section.split(r#"{ sign: "+", art: ["#).skip(1) {
        let (arts, rest) = right.split_once(']').unwrap();
        if !arts.split(", ").any(|a| a == format!("\"{art}\"")) || !rest.contains(r#"room: "root""#) {
            continue;
        }
        let types = rest.split_once("types: [").unwrap().1.split_once(']').unwrap().0;
        out.extend(types.split(", ").map(|t| t.trim_matches('"').to_string()));
    }
    out
}

/// Deleting a document checks every explicit type it carries: a clerk who may delete documents may
/// delete an archive with each type of its unpacking (the work type, the log, the kernel's failure),
/// and so may the carrier, which deletes parts and archives.
#[test]
fn a_clerk_and_the_carrier_may_delete_an_archive_with_each_facet() {
    let facets = [
        "dms:UnpackPending",
        "dms:UnpackLog",
        "dms:UnpackPendingFailure",
        "dms:EInvoicePending",
        "dms:EInvoiceLog",
        "dms:EInvoicePendingFailure",
    ];
    for (profile, next) in [("clerk", "channelReader"), ("keeper", "roomMaker")] {
        let deletes = arts_at_root(profile, next, "delete");
        assert!(deletes.iter().any(|t| t == "dms:Document"), "{profile}: {deletes:?}");
        for f in facets {
            assert!(
                deletes.iter().any(|t| t == f),
                "{profile} may delete an archive carrying {f}: {deletes:?}"
            );
        }
    }
}

/// Every arm of the component that impersonates a carrier belongs to an operation that declares the
/// carrier in `impersonates`: otherwise the kernel refuses the impersonation
/// (`module.impersonate_denied`) and aborts the order the operation or hook runs in.
#[test]
fn every_impersonation_of_the_component_is_declared() {
    let component = include_str!("../../component/src/lib.rs");
    let flat = module_flat();
    let body = &component[component.find("match op.as_str() {").expect("the dispatch")..];
    let body = &body[..body.find("other => Err(").expect("the end of the dispatch")];
    // the arms in order: an arm starts at a line whose first token is a quoted operation name
    let mut arms: Vec<(String, String)> = vec![];
    for line in body.lines() {
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix('"')
            && let Some((name, after)) = rest.split_once('"')
            && (after.trim_start().starts_with("=>") || after.trim_start().starts_with("if "))
        {
            arms.push((name.to_string(), String::new()));
        }
        if let Some((_, code)) = arms.last_mut() {
            code.push_str(line);
            code.push('\n');
        }
    }
    assert!(arms.len() > 20, "{} arms", arms.len());
    let carriers = [
        ("CARRIER_SYSTEM", "system"),
        ("CARRIER_ROOMS", "rooms"),
        ("CARRIER_READERS", "readers"),
        ("CARRIER_FACETS", "facets"),
    ];
    let mut checked = 0;
    for (name, code) in &arms {
        let start = flat
            .find(&format!(r#"{{ name: "{name}""#))
            .unwrap_or_else(|| panic!("{name} is declared in module.ts"));
        let decl = &flat[start..start + flat[start..].find('}').unwrap()];
        for (konst, carrier) in carriers {
            if code.contains(&format!("impersonate({konst})")) {
                checked += 1;
                let declared = decl
                    .split_once("impersonates: [")
                    .map(|(_, r)| r.split_once(']').unwrap().0.contains(&format!("\"{carrier}\"")))
                    .unwrap_or(false);
                assert!(declared, "{name} impersonates {carrier} but declares: {decl}");
            }
        }
    }
    assert!(checked > 20, "{checked} impersonations checked");
}

/// Every carrier whose profiles write a type the guard hooks guard is let through by them: it is
/// in `GUARD_CARRIERS`, which the component impersonates for both guards, and both guard
/// operations declare it in `impersonates`. A carrier added later without that fails here.
#[test]
fn the_guards_let_every_writing_carrier_through() {
    let flat = module_flat();
    // the guarded types: those of the hooks that run guardChannel or guardDocument
    let hooks = &flat[flat.find("export const hooks").unwrap()..];
    let mut guarded: Vec<String> = vec![];
    for entry in hooks.split("{ type: \"").skip(1) {
        let t = &entry[..entry.find('"').unwrap()];
        let decl = &entry[..entry.find('}').unwrap()];
        if (decl.contains(r#"op: "guardChannel""#) || decl.contains(r#"op: "guardDocument""#)) && !guarded.iter().any(|g| g == t) {
            guarded.push(t.to_string());
        }
    }
    assert!(
        guarded.iter().any(|g| g == crate::CHANNEL) && guarded.iter().any(|g| g == crate::DOCUMENT),
        "{guarded:?}"
    );
    let profiles = &flat[flat.find("export const profiles").unwrap()..flat.find("export const carriers").unwrap()];
    let carriers = &flat[flat.find("export const carriers").unwrap()..];
    let carriers = &carriers[..carriers.find("];").unwrap()];
    let names: Vec<&str> = crate::GUARD_CARRIERS.iter().map(|c| c.split_once(':').unwrap().1).collect();
    let mut writers = vec![];
    for entry in carriers.split("{ name: \"").skip(1) {
        let carrier = &entry[..entry.find('"').unwrap()];
        let list = entry.split_once("profiles: [").unwrap().1.split_once(']').unwrap().0;
        for p in list.split(',').map(|p| p.trim().trim_matches('"')) {
            let at = profiles
                .find(&format!("{{ name: \"{p}\","))
                .unwrap_or_else(|| panic!("profile {p}"));
            let rest = &profiles[at + 1..];
            let decl = &profiles[at..at + 1 + rest.find("{ name: \"").unwrap_or(rest.len())];
            assert!(
                !decl.contains("includes:"),
                "profile {p} of a carrier includes others; read them too"
            );
            for right in decl.split("{ sign: \"+\"").skip(1) {
                let right = &right[..right.find('}').unwrap()];
                let list_of = |key: &str| -> Vec<String> {
                    right
                        .split_once(key)
                        .map(|(_, r)| r.split_once(']').unwrap().0)
                        .unwrap_or("")
                        .split(',')
                        .map(|x| x.trim().trim_matches('"').to_string())
                        .collect()
                };
                let writes = list_of("art: [").iter().any(|a| a != "read" && a != "history");
                let hits = list_of("types: [").iter().any(|t| t == "*" || guarded.contains(t));
                if writes && hits && !writers.contains(&carrier) {
                    writers.push(carrier);
                }
            }
        }
    }
    assert!(writers.contains(&"system") && writers.contains(&"facets"), "{writers:?}");
    for w in &writers {
        assert!(
            names.contains(w),
            "carrier {w} writes a guarded type, but the guards do not let it through"
        );
    }
    for op in ["guardChannel", "guardDocument"] {
        let at = flat.find(&format!(r#"{{ name: "{op}""#)).unwrap();
        let decl = &flat[at..at + flat[at..].find('}').unwrap()];
        for n in &names {
            assert!(decl.contains(&format!("\"{n}\"")), "{op} impersonates {n}: {decl}");
        }
    }
    let component = include_str!("../../component/src/lib.rs");
    assert_eq!(component.matches("let carriers = guard_carriers(conn)?;").count(), 3);
    assert!(component.contains("GUARD_CARRIERS.iter().map(|c| conn.impersonate(c)"));
}

/// The weak references (`@weak`, kernel feature `weak-references`): the readers, `concerns` and the
/// links of the module's records and loose objects to their document protect nothing and end
/// when the target is deleted; a channel's room, the parts' and images' wholes (`@partOf`, where
/// the kernel refuses it) and `channel` of a document are not weak.
#[test]
fn weak_references_are_the_documented_ones() {
    let types = flat_of(include_str!("../../../i3cm/types/documents.ts"));
    for weak in [
        r#"@weak concerns!: Ref<AnyObject, "documents">[];"#,
        r#"@noClone @weak containerOf?: Ref<Document, "looseParts", "0..n">;"#,
        r#"@weak document?: Ref<Document, "renderRecord", "0..1">;"#,
        r#"@weak document?: Ref<Document, "unpackRecord", "0..1">;"#,
        r#"@weak of?: Ref<Document, "looseImages", "0..n">;"#,
        r#"@weak channelReaders!: Ref<Carrier, "readableChannels">[];"#,
        r#"@weak readers!: Ref<Carrier, "readableScanSources">[];"#,
    ] {
        assert!(types.contains(weak), "{weak}");
    }
    assert_eq!(types.matches("@weak ").count(), 7, "no other weak reference");
    assert!(!types.contains("@partOf @weak") && !types.contains("@weak @partOf"));
    assert!(types.contains(r#"channelRoom?: Ref<Room, "channel", "0..1">;"#) && !types.contains("@weak channelRoom"));
}
