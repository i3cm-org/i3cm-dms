use serde_json::{Value, json};

use super::fake::Fake;
use crate::parts::{PARTS_PER_CALL, delete_parts, plan_delete_parts};

const ARCHIVE: &str = "zip";

fn node(id: &str, container: Option<&str>, parts: &[String]) -> Value {
    let mut refs = json!({ "parts": parts });
    if let Some(c) = container {
        refs["container"] = json!([c]);
    }
    json!({ "id": id, "types": [{ "type": "dms:Document" }], "references": refs })
}

/// An archive with `n` direct parts `p1…pn`.
fn flat(n: usize) -> Fake {
    let parts: Vec<String> = (1..=n).map(|i| format!("p{i}")).collect();
    let mut f = Fake::default().with(ARCHIVE, node(ARCHIVE, None, &parts));
    for p in &parts {
        f = f.with(p, node(p, Some(ARCHIVE), &[]));
    }
    f
}

/// What the kernel does with the deletions: the objects go, and with them their place at `parts`.
fn apply(f: &mut Fake) {
    let deleted: Vec<String> = f
        .ops()
        .iter()
        .filter(|o| o["op"] == "delete")
        .map(|o| o["id"].as_str().unwrap().to_string())
        .collect();
    f.orders.borrow_mut().clear();
    for d in &deleted {
        f.views.remove(d);
    }
    for v in f.views.values_mut() {
        if let Some(a) = v["references"]["parts"].as_array_mut() {
            a.retain(|x| !deleted.iter().any(|d| x == d));
        }
    }
}

#[test]
fn a_batch_deletes_at_most_fifty_parts_and_reports_more() {
    let mut f = flat(60);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (50, 0, true));
    assert_eq!(f.orders.borrow().len(), 1, "one order");
    assert!(f.ops().iter().all(|o| o["op"] == "delete" && o["id"] != ARCHIVE));
    apply(&mut f);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (10, 0, false));
    apply(&mut f);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.more), (0, false));
    assert!(f.orders.borrow().is_empty(), "nothing to delete, no order");
}

/// Only documents bound to the archive by `container` go; anything else stops the batch before a
/// single deletion.
#[test]
fn a_target_that_is_not_a_part_is_refused_and_nothing_is_deleted() {
    let parts: Vec<String> = vec!["p1".into(), "rec".into()];
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &parts))
        .with("p1", node("p1", Some(ARCHIVE), &[]))
        // a record (or a part of another archive) at the end
        .with(
            "rec",
            json!({ "id": "rec", "types": [{ "type": "dms:RenderRecord" }], "references": { "document": ["p1"] } }),
        );
    let e = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap_err();
    assert!(
        e.contains("dms.not_a_part") && e.contains("\"status\":409") && e.contains("rec"),
        "{e}"
    );
    assert!(f.orders.borrow().is_empty());

    let other = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["p1".into()]))
        .with("p1", node("p1", Some("other-zip"), &[]));
    assert!(
        plan_delete_parts(&other, ARCHIVE, PARTS_PER_CALL)
            .unwrap_err()
            .contains("dms.not_a_part")
    );
}

#[test]
fn frozen_parts_are_kept_and_counted() {
    let mut f = flat(3);
    f.views.get_mut("p2").unwrap()["frozen"] = json!(true);
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (2, 1, false));
    assert!(!f.ops().iter().any(|o| o["id"] == "p2"));
}

/// The budget counts documents over the whole tree: an inner ZIP with 200 files is emptied leaves
/// first and goes itself only when empty; five calls delete all 201.
#[test]
fn the_budget_runs_over_the_tree_leaves_first() {
    let leaves: Vec<String> = (1..=200).map(|i| format!("leaf{i}")).collect();
    let mut f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &leaves));
    for l in &leaves {
        f = f.with(l, node(l, Some("inner"), &[]));
    }
    // the view lists 100 of the 200 and says so; the rest comes from `ends`
    let inner = crate::Host::get(&f, "inner").unwrap();
    assert_eq!(inner["references"]["parts"].as_array().unwrap().len(), 100);
    assert_eq!(inner["referencesTruncated"], json!(["parts"]));
    for call in 1..=5 {
        let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
        assert!(out.deleted <= PARTS_PER_CALL, "call {call}");
        let ops = f.ops();
        if call < 5 {
            assert_eq!(out.deleted, 50, "call {call}");
            assert!(out.more, "call {call}");
            assert!(ops.iter().all(|o| o["id"] != "inner"), "the inner ZIP stays while it has parts");
        } else {
            assert_eq!(ops, vec![json!({ "op": "delete", "id": "inner" })]);
            assert!(!out.more);
        }
        apply(&mut f);
    }
    assert_eq!(f.views.len(), 1, "only the archive is left");
}

/// A part above a frozen one stays, and the batch does not ask for more.
#[test]
fn an_inner_archive_with_a_frozen_part_stays() {
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &["a".into(), "b".into()]))
        .with("a", node("a", Some("inner"), &[]))
        .with("b", json!({ "id": "b", "frozen": true, "references": { "container": ["inner"] } }));
    let out = plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.ops, vec![json!({ "op": "delete", "id": "a" })]);
    assert_eq!((out.kept, out.more), (1, false));
}

/// 50 deletable parts and a frozen one: one batch, no `more`.
#[test]
fn more_only_while_deletable_parts_remain() {
    let mut f = flat(51);
    f.views.get_mut("p51").unwrap()["frozen"] = json!(true);
    let out = plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (50, 1, false));
    // the frozen one first: the same
    let mut f = flat(51);
    f.views.get_mut("p1").unwrap()["frozen"] = json!(true);
    let out = plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (50, 1, false));
}

/// The images of a part go with it and count in the budget.
#[test]
fn images_of_deleted_parts_count_in_the_budget() {
    let mut f = flat(3);
    let images: Vec<String> = (0..30).map(|i| format!("img{i}")).collect();
    f.views.get_mut("p1").unwrap()["references"]["images"] = json!(images);
    let out = plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.images, out.more), (3, 30, false));
    let out = plan_delete_parts(&f, ARCHIVE, 20).unwrap();
    // p1 alone exceeds the budget: a batch of its own
    assert_eq!((out.deleted, out.images, out.more), (1, 30, true));
    // more images than a view lists: all are counted
    let many: Vec<String> = (0..150).map(|i| format!("img{i}")).collect();
    f.views.get_mut("p2").unwrap()["references"]["images"] = json!(many);
    let out = plan_delete_parts(&f, ARCHIVE, 1000).unwrap();
    assert_eq!(out.images, 180);
}

/// Nesting deeper than 32 archives is refused with `dms.nesting_limit` before anything is
/// deleted; a circle of parts with `dms.container_chain`, the archive contains itself.
#[test]
fn nesting_deeper_than_the_limit_is_refused() {
    let chain = |n: usize| {
        let mut f = Fake::default().with(ARCHIVE, node(ARCHIVE, None, &["n1".into()]));
        for i in 1..=n {
            let parent = if i == 1 { ARCHIVE.to_string() } else { format!("n{}", i - 1) };
            let kids: Vec<String> = if i < n { vec![format!("n{}", i + 1)] } else { vec![] };
            f = f.with(&format!("n{i}"), node(&format!("n{i}"), Some(&parent), &kids));
        }
        f
    };
    assert_eq!(plan_delete_parts(&chain(32), ARCHIVE, PARTS_PER_CALL).unwrap().deleted, 32);
    let e = plan_delete_parts(&chain(33), ARCHIVE, PARTS_PER_CALL).unwrap_err();
    assert!(
        e.contains("dms.nesting_limit") && e.contains("a clerk unlinks") && !e.contains("circle"),
        "{e}"
    );
}

#[test]
fn a_circle_of_parts_is_refused() {
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &[ARCHIVE.into()]));
    let mut f = f;
    f.views.get_mut(ARCHIVE).unwrap()["references"]["container"] = json!(["inner"]);
    let e = plan_delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap_err();
    assert!(e.contains("dms.container_chain") && e.contains("archive.recursive"), "{e}");
}

fn refer(f: &Fake, holder: &str, type_: &str, field: &str, target: &str) {
    f.referrers
        .borrow_mut()
        .push((holder.into(), type_.into(), field.into(), target.into()));
}

fn with_content(mut v: Value) -> Value {
    v["content"] = json!({ "sha256": "ab" });
    v
}

fn deleted(f: &Fake) -> Vec<String> {
    crate::blocked::deleted_ids(&f.ops())
}

/// A part a live reference points at (someone's task concerns it) stays and is named; the rest
/// of the batch is deleted in one order, which the kernel takes.
#[test]
fn a_referenced_part_stays_and_the_others_go() {
    let f = flat(3);
    refer(&f, "task-1", "tasks:Task", "concerns", "p2");
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!((out.deleted, out.kept, out.more), (2, 0, false));
    assert_eq!(out.referenced.items, vec!["p2".to_string()]);
    assert_eq!(deleted(&f), vec!["p1", "p3"]);
    assert!(!f.poisoned.get(), "the order went through");
    assert_eq!(f.blockers_asked.borrow().len(), 3, "the page, the page without p2, the batch");
}

/// Below a referenced leaf the inner archive stays (it would take the leaf along), its other
/// leaves go; a reference from another part that stays counts as well (round two), one of the
/// module's own records does not (the hook on deleted documents takes it).
#[test]
fn a_referenced_leaf_keeps_its_wholes_and_holders_that_stay_count() {
    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["inner".into(), "p9".into(), "p8".into()]))
        .with("inner", node("inner", Some(ARCHIVE), &["l1".into(), "l2".into()]))
        .with("l1", node("l1", Some("inner"), &[]))
        .with("l2", node("l2", Some("inner"), &[]))
        .with("p9", node("p9", Some(ARCHIVE), &[]))
        .with("p8", with_content(node("p8", Some(ARCHIVE), &[])));
    refer(&f, "binder-1", "dms:Binder", "items", "l1");
    // p9 is a duplicate of l1's whole: once `inner` stays, p9 is in the way of nothing, but p9
    // pointing at p8 matters only if p9 stays: it goes, so p8 goes too
    refer(&f, "p9", "dms:Document", "duplicateOf", "p8");
    // a record of p8, which has content: taken by the hook, not in the way
    refer(&f, "rec-8", "dms:RenderRecord", "document", "p8");
    // l2 points at p9: l2 goes, so nothing stands in p9's way
    refer(&f, "l2", "dms:Document", "duplicateOf", "p9");
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    // `inner` would take the referenced l1 along: it counts as referenced too
    assert_eq!(out.referenced.items, vec!["l1".to_string(), "inner".to_string()]);
    assert_eq!(deleted(&f), vec!["l2", "p9", "p8"]);
    assert!(!f.poisoned.get());

    // a holder left out points at another part: that part stays too
    f.orders.borrow_mut().clear();
    f.deleted_by_orders.borrow_mut().clear();
    f.referrers.borrow_mut().clear();
    refer(&f, "task-1", "tasks:Task", "concerns", "p9");
    refer(&f, "p9", "dms:Document", "duplicateOf", "p8");
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.referenced.items, vec!["p9".to_string(), "p8".to_string()]);
    assert_eq!(deleted(&f), vec!["l1", "l2", "inner"]);
    assert!(!f.poisoned.get());
}

/// References the carrier may not read: the kernel says only that there are more; the parts are
/// then asked in halves. A question the kernel refuses for another reason leaves the batch as it
/// was, and the kernel decides.
#[test]
fn hidden_references_are_asked_in_halves_and_a_refused_question_changes_nothing() {
    let mut f = flat(3);
    refer(&f, "secret", "other:Thing", "about", "p3");
    f.hidden_referrers = vec!["secret".into()];
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.referenced.items, vec!["p3".to_string()]);
    assert_eq!(deleted(&f), vec!["p1", "p2"]);

    let mut f = flat(2);
    f.refuse_blockers = Some(crate::error("blockers.unavailable", "no", json!({})));
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert!(out.referenced.is_empty());
    assert_eq!(deleted(&f), vec!["p1", "p2"]);
}

/// The budget goes to the parts that can go: with the first 50 parts referenced, the batch takes
/// the next ones instead of deleting nothing.
#[test]
fn referenced_parts_do_not_use_the_budget() {
    let f = flat(60);
    for i in 1..=5 {
        refer(&f, &format!("t{i}"), "tasks:Task", "concerns", &format!("p{i}"));
    }
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.referenced.len(), 5);
    assert_eq!((out.deleted, out.more), (50, true));
    assert!(!deleted(&f).iter().any(|d| ["p1", "p2", "p3", "p4", "p5"].contains(&d.as_str())));
    assert!(!f.poisoned.get());
}

/// One hidden reference among 16 parts costs a question per half on the way down to it, not one
/// per part.
#[test]
fn halving_finds_a_hidden_reference_with_few_questions() {
    let mut f = flat(16);
    refer(&f, "secret", "other:Thing", "about", "p11");
    f.hidden_referrers = vec!["secret".into()];
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.referenced.items, vec!["p11".to_string()]);
    assert!(!out.referenced.is_more());
    assert_eq!((out.deleted, out.more), (15, false));
    assert!(!deleted(&f).contains(&"p11".to_string()));
    assert!(!f.poisoned.get());
    // the page, 2 halves of 8, 2 of 4, 2 of 2, 2 single ones; the rest; the batch
    assert_eq!(f.blockers_asked.borrow().len(), 11);
}

/// One call of an operation asks at most `QUESTIONS` questions: past them, only what was proven
/// free is deleted, and the answer says that more is left (`more`, `referenced.more`).
#[test]
fn the_budget_of_questions_ends_with_what_was_proven_free() {
    let mut f = flat(40);
    for p in ["p5", "p20", "p35"] {
        refer(&f, &format!("secret-{p}"), "other:Thing", "about", p);
    }
    f.hidden_referrers = vec!["secret-p5".into(), "secret-p20".into(), "secret-p35".into()];
    let out = crate::blocked::per_call(|| delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap());
    assert!(f.blockers_asked.borrow().len() <= crate::blocked::QUESTIONS);
    let gone = deleted(&f);
    assert!(
        !gone.is_empty() && gone.iter().all(|d| !["p5", "p20", "p35"].contains(&d.as_str())),
        "{gone:?}"
    );
    assert!(out.more && out.referenced.is_more(), "{out:?}");
    assert!(!f.poisoned.get());
    let mut answer = json!({});
    out.referenced.answer(&mut answer, crate::blocked::Reader::None);
    assert_eq!(answer["referenced"]["more"], true, "{answer}");
}

/// A page whose parts are all referenced: the next page is asked in the same call, and its parts
/// go.
#[test]
fn a_page_full_of_referenced_parts_asks_the_next_page() {
    let f = flat(crate::parts::PAGE + 10);
    for i in 1..=crate::parts::PAGE {
        refer(&f, &format!("t{i}"), "tasks:Task", "concerns", &format!("p{i}"));
    }
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(f.blockers_asked.borrow().len(), 3, "two pages, the batch");
    assert_eq!((out.deleted, out.more), (10, false));
    assert_eq!(out.referenced.items.len(), crate::parts::PAGE);
    assert!(!out.referenced.is_more());
    assert!(!f.poisoned.get());
}

/// Every page a call may ask is full of referenced parts: nothing deleted, `more` false (another
/// call would find the same), and `referenced.more` says that parts beyond the pages wait.
#[test]
fn pages_full_of_referenced_parts_delete_nothing_and_say_so() {
    use crate::parts::{PAGE, PAGES};
    let f = flat(PAGE * PAGES + 10);
    for i in 1..=PAGE * PAGES {
        refer(&f, &format!("t{i}"), "tasks:Task", "concerns", &format!("p{i}"));
    }
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(f.blockers_asked.borrow().len(), PAGES);
    assert_eq!((out.deleted, out.more), (0, false));
    assert_eq!(out.referenced.items.len(), PAGE * PAGES);
    assert!(out.referenced.is_more());
    assert!(f.orders.borrow().is_empty());
}

/// A record's link to a part without content counts as a reference (the hook on deleted
/// documents runs only for documents with content); with content it does not.
#[test]
fn a_record_counts_where_its_document_has_no_content() {
    let f = flat(2);
    refer(&f, "rec-1", "dms:RenderRecord", "document", "p1");
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.referenced.items, vec!["p1".to_string()]);
    assert_eq!(deleted(&f), vec!["p2"]);
    assert!(!f.poisoned.get());

    let f = Fake::default()
        .with(ARCHIVE, node(ARCHIVE, None, &["p1".into(), "p2".into()]))
        .with("p1", with_content(node("p1", Some(ARCHIVE), &[])))
        .with("p2", node("p2", Some(ARCHIVE), &[]));
    refer(&f, "rec-1", "dms:RenderRecord", "document", "p1");
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert!(out.referenced.is_empty());
    assert_eq!(deleted(&f), vec!["p1", "p2"]);
    assert!(!f.poisoned.get());
}

/// While halving, a question the kernel refuses counts as referenced: those parts stay.
#[test]
fn a_refused_question_while_halving_leaves_the_parts_out() {
    let mut f = flat(4);
    refer(&f, "secret", "other:Thing", "about", "p3");
    f.hidden_referrers = vec!["secret".into()];
    f.refuse_small_blockers = 2;
    let out = delete_parts(&f, ARCHIVE, PARTS_PER_CALL).unwrap();
    assert_eq!(out.referenced.items, vec!["p1", "p2", "p3", "p4"]);
    assert_eq!((out.deleted, out.more), (0, false));
    assert!(f.orders.borrow().is_empty());
}
