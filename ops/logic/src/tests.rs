use std::cell::RefCell;

use serde_json::{Value, json};

use crate::{Host, on_content};

const ID: &str = "00000000-0000-0000-0000-000000000001";

/// A host serving one object view and recording the orders.
struct Fake {
    view: Value,
    /// Ids returned by `ends` for `images`, all of them; paged by `offset` and `limit`.
    images: Vec<String>,
    orders: RefCell<Vec<Value>>,
}

impl Fake {
    fn new(view: Value) -> Self {
        Fake {
            view,
            images: vec![],
            orders: RefCell::new(vec![]),
        }
    }
    fn ops(&self) -> Vec<Value> {
        self.orders
            .borrow()
            .iter()
            .flat_map(|o| o.as_array().cloned().unwrap_or_default())
            .collect()
    }
}

impl Host for Fake {
    fn get(&self, _id: &str) -> Result<Value, String> {
        Ok(self.view.clone())
    }
    fn ends(&self, _id: &str, end: &str, offset: u32, limit: u32) -> Result<Value, String> {
        assert_eq!(end, "images");
        Ok(json!(
            self.images.iter().skip(offset as usize).take(limit as usize).collect::<Vec<_>>()
        ))
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        self.orders.borrow_mut().push(ops.clone());
        Ok(json!({}))
    }
}

fn view(hash: Option<&str>, media: &str, texts: &[&str], images: &[&str], rendition: bool) -> Value {
    let mut types = vec![json!({ "type": "dms:Document", "implied": false })];
    if rendition {
        types.push(json!({ "type": "dms:Rendition", "implied": false }));
    }
    let mut refs = json!({});
    if !images.is_empty() {
        refs["images"] = json!(images);
    }
    json!({
        "id": ID,
        "types": types,
        "parts": [ { "type": "dms:Document", "attributes": { "title": "Invoice", "contentHash": hash } } ],
        "content": { "sha256": "bbbb", "mediaType": media, "size": 10, "filename": "a.pdf" },
        "texts": texts,
        "references": refs,
    })
}

fn run(f: &Fake) -> Value {
    on_content(
        f,
        &json!({ "phase": "after", "on": "content", "type": "dms:Document", "id": ID, "op": "onContent" }),
    )
    .unwrap()
}

#[test]
fn first_content_sets_the_hash_only() {
    let f = Fake::new(view(None, "application/pdf", &[], &[], false));
    let out = run(&f);
    assert_eq!(out["changed"], true);
    assert_eq!(out["replaced"], false);
    assert_eq!(
        f.ops(),
        vec![json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentHash": "sha256:bbbb" } } })]
    );
}

#[test]
fn same_content_writes_nothing() {
    let f = Fake::new(view(
        Some("sha256:bbbb"),
        "application/pdf",
        &["dms:md", "dms:mdplain"],
        &["i1"],
        true,
    ));
    let out = run(&f);
    assert_eq!(out["changed"], false);
    assert!(f.orders.borrow().is_empty(), "the hook chain must end");
}

#[test]
fn replaced_content_discards_texts_images_and_rendition() {
    let f = Fake::new(view(
        Some("sha256:aaaa"),
        "application/pdf",
        &["dms:md", "dms:mdplain"],
        &["i1", "i2"],
        true,
    ));
    let out = run(&f);
    assert_eq!(out["replaced"], true);
    assert_eq!(out["imagesDeleted"], 2);
    assert_eq!(
        f.ops(),
        vec![
            json!({ "op": "update", "id": ID, "types": { "dms:Document": { "contentHash": "sha256:bbbb" } } }),
            json!({ "op": "text", "id": ID, "textType": "dms:md", "content": null }),
            json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null }),
            json!({ "op": "delete", "id": "i1" }),
            json!({ "op": "delete", "id": "i2" }),
            json!({ "op": "detach", "id": ID, "type": "dms:Rendition" }),
        ]
    );
    assert_eq!(f.orders.borrow().len(), 1, "one order call");
}

#[test]
fn replaced_content_ends_only_present_texts_and_keeps_mail_texts() {
    let f = Fake::new(view(Some("sha256:aaaa"), "text/plain", &["dms:txt", "dms:mdplain"], &[], false));
    run(&f);
    let ops = f.ops();
    assert_eq!(ops.len(), 2);
    assert_eq!(
        ops[1],
        json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": null })
    );
}

#[test]
fn mails_are_left_alone() {
    let f = Fake::new(view(None, "message/rfc822", &["dms:md"], &[], false));
    assert_eq!(run(&f)["changed"], false);
    let f = Fake::new(view(Some("sha256:aaaa"), "Message/RFC822", &["dms:md"], &[], false));
    assert_eq!(run(&f)["changed"], false);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn hash_of_another_method_is_kept() {
    let f = Fake::new(view(Some("mailv2:cccc"), "application/pdf", &["dms:md"], &["i1"], true));
    assert_eq!(run(&f)["reason"], "hash of another method");
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn without_content_nothing_happens() {
    let mut v = view(None, "application/pdf", &[], &[], false);
    v["content"] = Value::Null;
    let f = Fake::new(v);
    assert_eq!(run(&f)["changed"], false);
    assert!(f.orders.borrow().is_empty());
}

#[test]
fn many_images_are_read_page_by_page() {
    let mut v = view(Some("sha256:aaaa"), "application/pdf", &[], &["i0"], false);
    v["referencesTruncated"] = json!(["images"]);
    let mut f = Fake::new(v);
    f.images = (0..1203).map(|i| format!("i{i}")).collect();
    let out = run(&f);
    assert_eq!(out["imagesDeleted"], 1203);
    let deletes = f.ops().iter().filter(|o| o["op"] == "delete").count();
    assert_eq!(deletes, 1203);
}

#[test]
fn missing_id_is_an_error() {
    let f = Fake::new(view(None, "application/pdf", &[], &[], false));
    let e = on_content(&f, &json!({})).unwrap_err();
    assert!(e.contains("dms.bad_params"));
}

/// The declarations in `module.ts` that the component relies on: the carrier it impersonates, the
/// operation allowed to do so, and the hook calling it. Read as text, as the catalog tool does.
#[test]
fn module_declares_carrier_operation_and_hook() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let flat: String = src.split_whitespace().collect::<Vec<_>>().join(" ");
    let (ns, name) = crate::CARRIER_SYSTEM.split_once(':').unwrap();
    assert!(flat.contains(r#"name: "dms", requires"#) && ns == "dms");
    assert!(flat.contains(&format!(r#"{{ name: "{name}", profiles: ["keeper"] }}"#)), "carrier");
    assert!(
        flat.contains(&format!(r#"{{ name: "onContent", impersonates: ["{name}"] }}"#)),
        "operation"
    );
    assert!(
        flat.contains(r#"{ type: "dms:Document", on: "content", phase: "after", op: "onContent" }"#),
        "hook"
    );
}
