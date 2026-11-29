use serde_json::{Value, json};

use super::fake::{Fake, ID};
use crate::set_mdplain;

fn doc(texts: &[&str]) -> Value {
    json!({ "id": ID, "texts": texts, "content": { "sha256": "abc", "mediaType": "application/pdf" } })
}

fn caller(may: &[&str]) -> Fake {
    let mut f = Fake::new(json!({ "id": ID }));
    f.may = may.iter().map(|s| s.to_string()).collect();
    f
}

#[test]
fn mdplain_is_written_as_the_carrier_for_renderers_and_clerks() {
    for right in ["write@dms:Rendition", "write@dms:Document", "create@dms:Rendition"] {
        let c = caller(&[right]);
        let system = Fake::new(doc(&["dms:md"]));
        assert_eq!(
            set_mdplain(&c, &system, &json!({ "id": ID, "mdplain": "# A" })).unwrap(),
            json!({ "id": ID })
        );
        assert!(c.ops().is_empty());
        assert_eq!(
            system.ops(),
            vec![json!({ "op": "text", "id": ID, "textType": "dms:mdplain", "content": "# A" })]
        );
    }
}

#[test]
fn refusals_write_nothing() {
    for (c, view, p, expected) in [
        (caller(&[]), doc(&["dms:md"]), json!({ "id": ID, "mdplain": "a" }), "rights.denied"),
        (
            caller(&["write@dms:Rendition"]),
            doc(&[]),
            json!({ "id": ID, "mdplain": "a" }),
            "dms.no_md",
        ),
        (
            caller(&["write@dms:Rendition"]),
            doc(&["dms:md", "dms:mdplain"]),
            json!({ "id": ID, "mdplain": "a" }),
            "dms.mdplain_present",
        ),
        (
            caller(&["write@dms:Rendition"]),
            doc(&["dms:md"]),
            json!({ "id": ID, "mdplain": " " }),
            "\"param\":\"mdplain\"",
        ),
        (
            caller(&["write@dms:Rendition"]),
            doc(&["dms:md"]),
            json!({ "id": ID, "mdplain": 5 }),
            "\"param\":\"mdplain\"",
        ),
        (
            caller(&["write@dms:Rendition"]),
            doc(&["dms:md"]),
            json!({ "id": ID, "mdplain": "![](data:image/png;base64,AA)" }),
            "dms.md_inline_image",
        ),
        (
            Fake::default(),
            doc(&["dms:md"]),
            json!({ "id": ID, "mdplain": "a" }),
            "object.not_found",
        ),
    ] {
        let system = Fake::new(view);
        let e = set_mdplain(&c, &system, &p).unwrap_err();
        assert!(e.contains(expected), "{expected}: {e}");
        assert!(system.ops().is_empty());
    }
}

#[test]
fn a_kernel_without_create_in_may_counts_as_no() {
    struct Old;
    impl crate::Host for Old {
        fn get(&self, _id: &str) -> Result<Value, String> {
            Ok(json!({}))
        }
        fn order(&self, _ops: &Value) -> Result<Value, String> {
            Ok(json!({}))
        }
        fn may(&self, _id: &str, art: &str) -> Result<bool, String> {
            if art.starts_with("create") {
                Err(r#"{"error_id":"module.bad_art"}"#.into())
            } else {
                Ok(false)
            }
        }
    }
    let system = Fake::new(doc(&["dms:md"]));
    let e = set_mdplain(&Old, &system, &json!({ "id": ID, "mdplain": "a" })).unwrap_err();
    assert!(e.contains("rights.denied"), "{e}");
    assert!(system.ops().is_empty());
}
