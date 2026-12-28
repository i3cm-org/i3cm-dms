//! The named filters of `module.ts` evaluated against sample records: every media type the tool
//! families handle (and two they do not), fresh and after every recorded attempt. The filters read
//! the records (`dms:RenderRecord`, `dms:UnpackRecord`) and of the document only its mark
//! `contentPending` (`document.contentPending`): a record exists only for a document with content,
//! and it knows nothing of the document being frozen. A small
//! evaluator reads the subset of the filter language the work lists use; a path it does not know
//! (such as `_frozen` or `_content`) fails the test.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use crate::docling::{DOCLING_AFTER_TYPES, DOCLING_AFTER_WHERE, DOCLING_BACKLOG_WHERE, IMAGE_TYPES, Queue, docling_after};
use crate::render::{FAMILIES, handles, is_last_stage};

const LISTS: [&str; 5] = ["needsMdTextLayer", "needsMdDocling", "needsMdConvert", "needsMdText", "needsMd"];
/// The event lists of the renderers and the work list each stands for.
const EVENTS: [(&str, &str); 7] = [
    ("needsMdTextEvents", "needsMdText"),
    ("needsMdTextLayerEvents", "needsMdTextLayer"),
    ("needsMdDoclingEvents", "needsMdDocling"),
    ("needsMdConvertEvents", "needsMdConvert"),
    ("needsMdDoclingAfterEvents", "needsMdDoclingAfter"),
    ("needsMdDoclingBacklogEvents", "needsMdDoclingBacklog"),
    ("needsMdEvents", "needsMd"),
];
/// The stages a record may name: the families of `render`, and `ocr` of records from earlier
/// versions.
const STAGES: [&str; 4] = ["docling", "ocr", "convert", "text"];
const OUTCOMES: [&str; 5] = ["ok", "poor", "empty", "skipped", "failed"];
const PDF: &str = "application/pdf";

/// A record as the filters see it: of a document with content.
struct Doc<'a> {
    md: bool,
    media: &'a str,
    rendition: Option<(&'a str, &'a str, i64)>,
    unpack: Option<(&'a str, i64, i64)>,
    state: Option<&'a str>,
    /// `doclingOutcome`, `doclingTries` (`None`: empty).
    docling: Option<(&'a str, Option<i64>)>,
    backlog: Option<bool>,
    /// The document's mark `contentPending` (new content the record has not caught up with).
    pending: Option<&'a str>,
    /// `caughtUp` of the record.
    caught: Option<bool>,
}

#[derive(Debug, PartialEq)]
enum Val {
    Str(String),
    Num(i64),
    Bool(bool),
}

impl Doc<'_> {
    fn get(&self, path: &str) -> Option<Val> {
        match path {
            "hasMd" => Some(Val::Bool(self.md)),
            "mediaType" => Some(Val::Str(self.media.into())),
            "mdStage" => self.rendition.map(|r| Val::Str(r.0.into())),
            "mdOutcome" => self.rendition.map(|r| Val::Str(r.1.into())),
            "mdTries" => Some(Val::Num(self.rendition.map_or(0, |r| r.2))),
            "unpackOutcome" => self.unpack.map(|u| Val::Str(u.0.into())),
            "unpackTries" => self.unpack.map(|u| Val::Num(u.1)),
            "unpackParts" => self.unpack.map(|u| Val::Num(u.2)),
            "unpackState" => self.state.map(|s| Val::Str(s.into())),
            "doclingOutcome" => self.docling.map(|d| Val::Str(d.0.into())),
            "doclingTries" => self.docling.and_then(|d| d.1).map(Val::Num),
            "doclingBacklog" => self.backlog.map(Val::Bool),
            "document.contentPending" => self.pending.map(|p| Val::Str(p.into())),
            "caughtUp" => self.caught.map(Val::Bool),
            other => panic!("unknown path {other}"),
        }
    }
}

#[derive(Debug, PartialEq, Clone)]
enum Tok {
    Open,
    Close,
    Comma,
    Eq,
    Less,
    Word(String),
    Call(String, String),
    Str(String),
    Num(i64),
}

fn tokens(src: &str) -> Vec<Tok> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            c if c.is_whitespace() => i += 1,
            '(' => (out.push(Tok::Open), i += 1).1,
            ')' => (out.push(Tok::Close), i += 1).1,
            ',' => (out.push(Tok::Comma), i += 1).1,
            '=' => (out.push(Tok::Eq), i += 1).1,
            '<' => (out.push(Tok::Less), i += 1).1,
            '\'' => {
                let end = i + 1 + chars[i + 1..].iter().position(|&c| c == '\'').expect("closing quote");
                out.push(Tok::Str(chars[i + 1..end].iter().collect()));
                i = end + 1;
            }
            c if c.is_ascii_digit() => {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                out.push(Tok::Num(chars[start..i].iter().collect::<String>().parse().unwrap()));
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                if chars.get(i) == Some(&'(') && chars.get(i + 1) == Some(&')') {
                    let (path, method) = word.rsplit_once('.').expect("a call on a path");
                    out.push(Tok::Call(path.into(), method.into()));
                    i += 2;
                } else {
                    out.push(Tok::Word(word));
                }
            }
            other => panic!("unexpected character {other}"),
        }
    }
    out
}

struct Eval<'a> {
    toks: Vec<Tok>,
    at: usize,
    doc: &'a Doc<'a>,
}

impl Eval<'_> {
    fn next(&mut self) -> Tok {
        self.at += 1;
        self.toks[self.at - 1].clone()
    }
    fn peek_word(&self, w: &str) -> bool {
        matches!(self.toks.get(self.at), Some(Tok::Word(x)) if x == w)
    }
    fn or(&mut self) -> bool {
        let mut v = self.and();
        while self.peek_word("or") {
            self.at += 1;
            v |= self.and();
        }
        v
    }
    fn and(&mut self) -> bool {
        let mut v = self.atom();
        while self.peek_word("and") {
            self.at += 1;
            v &= self.atom();
        }
        v
    }
    fn atom(&mut self) -> bool {
        match self.next() {
            Tok::Open => {
                let v = self.or();
                assert_eq!(self.next(), Tok::Close);
                v
            }
            // `not(x)`: the logic is two-valued, so a comparison with an absent value is false and
            // its `not` true
            Tok::Word(w) if w == "not" && self.toks.get(self.at) == Some(&Tok::Open) => {
                self.at += 1;
                let v = self.or();
                assert_eq!(self.next(), Tok::Close);
                !v
            }
            Tok::Call(path, method) => match method.as_str() {
                "exists" => self.doc.get(&path).is_some(),
                "empty" => self.doc.get(&path).is_none(),
                m => panic!("unknown method {m}"),
            },
            Tok::Word(path) => {
                let have = self.doc.get(&path);
                match self.next() {
                    Tok::Eq => have == Some(self.literal()),
                    Tok::Less => {
                        let Val::Num(n) = self.literal() else { panic!("< needs a number") };
                        matches!(have, Some(Val::Num(h)) if h < n)
                    }
                    Tok::Word(w) if w == "in" => {
                        assert_eq!(self.next(), Tok::Open);
                        let mut any = false;
                        loop {
                            any |= have.as_ref() == Some(&self.literal());
                            match self.next() {
                                Tok::Comma => {}
                                Tok::Close => break,
                                t => panic!("unexpected {t:?} in a list"),
                            }
                        }
                        any
                    }
                    t => panic!("unexpected {t:?} after {path}"),
                }
            }
            t => panic!("unexpected {t:?}"),
        }
    }
    fn literal(&mut self) -> Val {
        match self.next() {
            Tok::Str(s) => Val::Str(s),
            Tok::Num(n) => Val::Num(n),
            Tok::Word(w) if w == "true" || w == "false" => Val::Bool(w == "true"),
            t => panic!("expected a literal, got {t:?}"),
        }
    }
}

fn filters() -> Vec<(&'static str, String)> {
    named(&LISTS)
}

fn named(names: &[&'static str]) -> Vec<(&'static str, String)> {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    names
        .iter()
        .map(|name| {
            let head = format!("  {name}: {{ type: \"");
            let at = src.find(&head).unwrap_or_else(|| panic!("filter {name}"));
            let from = at + src[at..].find("where: `").unwrap() + "where: `".len();
            let len = src[from..].find('`').unwrap();
            (*name, src[from..from + len].to_string())
        })
        .collect()
}

fn matches(filter: &str, doc: &Doc) -> bool {
    let mut e = Eval {
        toks: tokens(filter),
        at: 0,
        doc,
    };
    let v = e.or();
    assert_eq!(e.at, e.toks.len(), "trailing tokens in {filter}");
    v
}

/// Whether a record as the module writes it (with its copies `hasMd` and `mediaType`) is in the
/// named filter.
pub(super) fn record_in(name: &'static str, record: &Value) -> bool {
    let text = |k: &str| record.get(k).and_then(Value::as_str);
    let doc = Doc {
        md: record.get("hasMd").and_then(Value::as_bool).unwrap_or(false),
        media: text("mediaType").expect("a media type"),
        rendition: text("mdStage").map(|st| {
            (
                st,
                text("mdOutcome").expect("an outcome"),
                record.get("mdTries").and_then(Value::as_i64).unwrap_or(0),
            )
        }),
        unpack: None,
        state: None,
        docling: text("doclingOutcome").map(|o| (o, record.get("doclingTries").and_then(Value::as_i64))),
        backlog: record.get("doclingBacklog").and_then(Value::as_bool),
        pending: text("document.contentPending"),
        caught: record.get("caughtUp").and_then(Value::as_bool),
    };
    matches(&named(&[name])[0].1, &doc)
}

/// The work lists a document belongs in, written out from the ladder: a fresh PDF goes to its text
/// layer, any other fresh document to the family that handles its media type (an image and an
/// Office file to docling); a failure below three tries goes back to its family; after its text
/// layer a PDF goes to docling whatever the outcome; a record of the former family OCR (a PDF or
/// an image) goes to docling whatever its outcome.
fn expected(doc: &Doc) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    if doc.md {
        return out;
    }
    let pdf = doc.media == PDF;
    let image = IMAGE_TYPES.contains(&doc.media);
    let family = |stage: &str| -> Vec<&'static str> {
        if !handles(stage, Some(doc.media)) {
            return vec![];
        }
        match stage {
            "text" if pdf => vec!["needsMdTextLayer"],
            "text" => vec!["needsMdText"],
            "docling" => vec!["needsMdDocling"],
            "convert" => vec!["needsMdConvert"],
            s => panic!("{s}"),
        }
    };
    match doc.rendition {
        None if pdf => out.extend(["needsMdTextLayer"]),
        None => out.extend(STAGES.iter().flat_map(|s| family(s))),
        Some(("text", "failed", tries)) if pdf && tries < 3 => out.extend(family("text")),
        Some(("text", _, _)) if pdf => {
            out.insert("needsMdDocling");
        }
        Some(("ocr", _, _)) if pdf || image => {
            out.insert("needsMdDocling");
        }
        Some((stage, "failed", tries)) if tries < 3 => out.extend(family(stage)),
        Some(_) => {}
    }
    if !out.is_empty() {
        out.insert("needsMd");
    }
    out
}

#[test]
fn work_lists_take_the_documents_of_the_ladder() {
    let filters = filters();
    let mut media: Vec<&str> = FAMILIES.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    media.sort();
    media.dedup();
    // every media type the filters name is one a family handles, so the samples cover all of them
    for (name, f) in &filters {
        for quoted in f.split('\'').skip(1).step_by(2).filter(|q| q.contains('/')) {
            assert!(media.contains(&quoted), "{name} names {quoted}, which no family handles");
        }
    }
    media.extend(["application/zip", "message/rfc822"]);
    let mut states = vec![None];
    for stage in STAGES {
        for outcome in OUTCOMES {
            for tries in 1..=3 {
                states.push(Some((stage, outcome, tries)));
            }
        }
    }
    let mut checked = 0;
    for (name, f) in &filters {
        let head = format!("  {name}: {{ type: \"dms:RenderRecord\", where: `");
        assert!(
            crate::tests::module_src().contains(&head),
            "{name} is a filter on rendering records: {f}"
        );
    }
    for m in &media {
        for md in [false, true] {
            for r in &states {
                let doc = Doc {
                    md,
                    media: m,
                    rendition: *r,
                    unpack: None,
                    state: None,
                    docling: None,
                    backlog: None,
                    pending: None,
                    caught: None,
                };
                let got: BTreeSet<&str> = filters.iter().filter(|(_, f)| matches(f, &doc)).map(|(n, _)| *n).collect();
                assert_eq!(got, expected(&doc), "{m} md={md} {r:?}");
                // a list hands a document only to a family that handles its media type, so `render`
                // accepts the family's report; poor hands it on exactly where the stage is not the last
                for name in &got {
                    let family = match *name {
                        "needsMdTextLayer" | "needsMdText" => "text",
                        "needsMdDocling" => "docling",
                        "needsMdConvert" => "convert",
                        _ => continue,
                    };
                    assert!(handles(family, Some(m)), "{name} takes {m}");
                }
                if let Some((stage, "poor", _)) = r
                    && !md
                    && handles(stage, Some(m))
                {
                    assert_eq!(got.is_empty(), is_last_stage(Some(m), stage), "{m} poor at {stage}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 1000, "{checked}");
}

/// The kernel refuses a filter with more than this many terms (`filter.too_complex`).
const MAX_TERMS: usize = 32;

/// Every filter with a backquoted condition stays within the kernel's limit of terms. A term is a
/// leaf of the condition, counted on the tokens: a comparison (`=`, `<`; a `<=` would count twice,
/// so the count errs high), an `in (…)` list (one term however long) or a call (`.empty()`,
/// `.exists()`); `and`, `or` and brackets are no terms. The kernel counts the same leaves.
#[test]
fn every_filter_stays_within_the_kernels_term_limit() {
    let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../i3cm/module.ts")).unwrap();
    let mut seen = 0;
    for (at, head) in src.match_indices("where: `") {
        let from = at + head.len();
        let len = src[from..].find('`').unwrap();
        let terms = tokens(&src[from..from + len])
            .iter()
            .filter(|t| matches!(t, Tok::Eq | Tok::Less | Tok::Call(..)) || matches!(t, Tok::Word(w) if w == "in"))
            .count();
        assert!(terms <= MAX_TERMS, "filter at byte {at} has {terms} terms");
        seen += 1;
    }
    assert_eq!(
        seen,
        LISTS.len() + 4 + EVENTS.len(),
        "the five render lists, the two of docling after, the two records given up and the event lists"
    );
}

/// The attributes of a sample record as the module reads them, for [`docling_after`].
fn attributes(doc: &Doc) -> Map<String, Value> {
    let mut a = Map::new();
    for path in [
        "hasMd",
        "mediaType",
        "mdStage",
        "mdOutcome",
        "mdTries",
        "doclingOutcome",
        "doclingTries",
        "doclingBacklog",
    ] {
        if let Some(v) = doc.get(path) {
            a.insert(
                path.into(),
                match v {
                    Val::Str(s) => json!(s),
                    Val::Num(n) => json!(n),
                    Val::Bool(b) => json!(b),
                },
            );
        }
    }
    a
}

fn queue(doc: &Doc) -> Option<Queue> {
    let a = attributes(doc);
    docling_after(|name| a.get(name))
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// docling after an earlier stage: the function and the two named filters give the same answer
/// for every sample record (every media type of the families, with and without `md`, every stage
/// and outcome, every docling outcome and try, with and without the backlog mark), and no record
/// is in both lists. The conditions in `module.ts` are the constants next to the function.
#[test]
fn docling_after_and_its_two_filters_agree() {
    let lists = named(&["needsMdDoclingAfter", "needsMdDoclingBacklog"]);
    let (after, backlog) = (&lists[0].1, &lists[1].1);
    assert_eq!(flat(after), flat(DOCLING_AFTER_WHERE), "needsMdDoclingAfter");
    assert_eq!(flat(backlog), flat(DOCLING_BACKLOG_WHERE), "needsMdDoclingBacklog");
    for name in ["needsMdDoclingAfter", "needsMdDoclingBacklog"] {
        assert!(crate::tests::module_src().contains(&format!("  {name}: {{ type: \"dms:RenderRecord\", where: `hasMd = true")));
    }
    let mut media: Vec<&str> = FAMILIES.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    media.sort();
    media.dedup();
    media.push("application/zip");
    for m in DOCLING_AFTER_TYPES {
        assert!(handles("docling", Some(m)), "the family docling takes {m}");
    }
    let mut renditions = vec![None];
    for stage in STAGES {
        for outcome in OUTCOMES {
            renditions.push(Some((stage, outcome, 1)));
        }
    }
    // tries 0 and empty as well: the module never writes them so, the function and the filters
    // still agree (empty tries is no number below three)
    let mut doclings = vec![None];
    for outcome in OUTCOMES {
        doclings.push(Some((outcome, None)));
        for tries in 0..=3 {
            doclings.push(Some((outcome, Some(tries))));
        }
    }
    let (mut current, mut kept) = (0, 0);
    for m in &media {
        for md in [false, true] {
            for r in &renditions {
                for d in &doclings {
                    for b in [None, Some(true), Some(false)] {
                        let doc = Doc {
                            md,
                            media: m,
                            rendition: *r,
                            unpack: None,
                            state: None,
                            docling: *d,
                            backlog: b,
                            pending: None,
                            caught: None,
                        };
                        let q = queue(&doc);
                        let (in_after, in_backlog) = (matches(after, &doc), matches(backlog, &doc));
                        let case = format!("{m} md={md} {r:?} {d:?} backlog={b:?}");
                        assert_eq!(in_after, q == Some(Queue::Current), "{case}");
                        assert_eq!(in_backlog, q == Some(Queue::Backlog), "{case}");
                        assert!(!(in_after && in_backlog), "{case}: in both");
                        current += usize::from(in_after);
                        kept += usize::from(in_backlog);
                    }
                }
            }
        }
    }
    assert!(current > 0 && kept > 0, "{current} {kept}");
}

/// A sample record for the cases one by one.
fn at<'a>(
    media: &'a str,
    md: bool,
    rendition: Option<(&'a str, &'a str, i64)>,
    docling: Option<(&'a str, Option<i64>)>,
    backlog: Option<bool>,
) -> Doc<'a> {
    Doc {
        md,
        media,
        rendition,
        unpack: None,
        state: None,
        docling,
        backlog,
        pending: None,
        caught: None,
    }
}

/// The lists of `module.ts` a record is in: the render lists and the two of docling after.
fn lists(doc: &Doc) -> BTreeSet<&'static str> {
    let mut all = LISTS.to_vec();
    all.extend(["needsMdDoclingAfter", "needsMdDoclingBacklog"]);
    named(&all).into_iter().filter(|(_, f)| matches(f, doc)).map(|(n, _)| n).collect()
}

fn only(names: &[&'static str]) -> BTreeSet<&'static str> {
    names.iter().copied().collect()
}

const JPEG: &str = "image/jpeg";
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

/// The ladder without OCR: every PDF and every image goes to docling. A fresh image is in
/// `needsMdDocling` and in no OCR list; a PDF whose text layer left no `md` goes there too, and so
/// does a record of the former OCR without `md`, also after three failures. A record of the former
/// OCR with `md`, and a PDF whose text layer left `md` (judged `ok` or `poor`), wait for docling in
/// `needsMdDoclingAfter`.
#[test]
fn every_pdf_and_image_goes_to_docling() {
    // a fresh image: docling at once; no OCR list is declared any more
    let src = crate::tests::module_src();
    assert!(!src.contains("needsMdOcr"), "no OCR list");
    for media in IMAGE_TYPES {
        assert_eq!(
            lists(&at(media, false, None, None, None)),
            only(&["needsMdDocling", "needsMd"]),
            "{media}"
        );
    }
    // a fresh PDF: its text layer first, never docling first
    assert_eq!(lists(&at(PDF, false, None, None, None)), only(&["needsMdTextLayer", "needsMd"]));
    // the text layer left no md: docling, whatever the outcome; a failure below three tries goes
    // back to the text layer
    for (outcome, tries) in [("empty", 1), ("poor", 1), ("skipped", 1), ("ok", 1), ("failed", 3)] {
        let d = at(PDF, false, Some(("text", outcome, tries)), None, None);
        assert_eq!(lists(&d), only(&["needsMdDocling", "needsMd"]), "text {outcome} {tries}");
    }
    for tries in [1, 2] {
        let d = at(PDF, false, Some(("text", "failed", tries)), None, None);
        assert_eq!(lists(&d), only(&["needsMdTextLayer", "needsMd"]), "text failed {tries}");
    }
    // a record of the former OCR without md: docling, whatever the outcome, also after three
    // failures
    for media in [PDF, JPEG] {
        for (outcome, tries) in [("failed", 3), ("failed", 1), ("empty", 1), ("poor", 1), ("skipped", 1)] {
            let d = at(media, false, Some(("ocr", outcome, tries)), None, None);
            assert_eq!(lists(&d), only(&["needsMdDocling", "needsMd"]), "{media} ocr {outcome} {tries}");
        }
    }
    // a record of the former OCR with md judged ok or poor: docling after an earlier stage
    for media in [PDF, JPEG] {
        for outcome in ["ok", "poor"] {
            let d = at(media, true, Some(("ocr", outcome, 1)), None, None);
            assert_eq!(queue(&d), Some(Queue::Current), "{media} ocr {outcome}");
            assert_eq!(lists(&d), only(&["needsMdDoclingAfter"]), "{media} ocr {outcome}");
        }
    }
    // a PDF whose text layer left md, judged ok or poor: the text stays as provisional md, docling
    // follows
    for outcome in ["ok", "poor"] {
        let d = at(PDF, true, Some(("text", outcome, 1)), None, None);
        assert_eq!(queue(&d), Some(Queue::Current), "text {outcome}");
        assert_eq!(lists(&d), only(&["needsMdDoclingAfter"]), "text {outcome}");
    }
    // the poor text layer is no last stage: poor hands on, and its md is a provisional text
    assert!(!is_last_stage(Some(PDF), "text"));
    for media in [PDF, JPEG, DOCX] {
        assert!(is_last_stage(Some(media), "docling"), "{media}");
    }
}

/// The cases of docling after an earlier stage one by one.
#[test]
fn docling_after_takes_provisional_texts_of_pdfs_and_texts_of_the_former_ocr() {
    // not a DOCX, and not after docling itself
    assert_eq!(queue(&at(DOCX, true, Some(("docling", "ok", 1)), None, None)), None);
    assert_eq!(queue(&at(PDF, true, Some(("docling", "ok", 1)), None, None)), None);
    assert_eq!(queue(&at(JPEG, true, Some(("docling", "poor", 1)), None, None)), None);
    // an image never has a text layer; a text of another type is no provisional text
    assert_eq!(queue(&at("text/plain", true, Some(("text", "ok", 1)), None, None)), None);
    // a record of the former OCR with md is current work, a PDF judged poor without md climbs the
    // ladder to docling
    let pdf_poor = at(PDF, false, Some(("ocr", "poor", 1)), None, None);
    assert_eq!(lists(&pdf_poor), only(&["needsMdDocling", "needsMd"]));
    // after docling: skipped, ok, poor, the third failure and a failure without tries leave both
    // lists; failed below three comes back
    for (outcome, tries, back) in [
        ("skipped", Some(1), false),
        ("ok", Some(1), false),
        ("poor", Some(1), false),
        ("failed", Some(0), true),
        ("failed", Some(1), true),
        ("failed", Some(2), true),
        ("failed", Some(3), false),
        ("failed", None, false),
    ] {
        for r in [("ocr", "poor", 1), ("text", "poor", 1), ("text", "ok", 1)] {
            let media = if r.0 == "ocr" { JPEG } else { PDF };
            let d = at(media, true, Some(r), Some((outcome, tries)), None);
            assert_eq!(queue(&d).is_some(), back, "{r:?} {outcome} {tries:?}");
            assert_eq!(lists(&d).is_empty(), !back, "{r:?} {outcome} {tries:?}");
        }
    }
    // the backlog: also without a stage (stage unknown), never in the current list
    for r in [None, Some(("ocr", "ok", 1)), Some(("text", "poor", 1))] {
        let d = at(PDF, true, r, None, Some(true));
        assert_eq!(queue(&d), Some(Queue::Backlog), "{r:?}");
        assert_eq!(lists(&d), only(&["needsMdDoclingBacklog"]), "{r:?}");
        let done = at(PDF, true, r, Some(("ok", Some(1))), Some(true));
        assert!(lists(&done).is_empty() && queue(&done).is_none(), "{r:?} after ok");
    }
}

/// The step `tasks` of `upgradeStock` finds exactly the rendering records the module treats as given
/// up (`crate::task::given_up`): without `md`, failed three times at the last stage of their media
/// type, so in none of the work lists any more. A PDF whose text layer failed goes on to docling,
/// and a record of the former family `ocr` goes to docling: neither is given up.
#[test]
fn records_given_up_are_those_the_step_tasks_finds() {
    let (_, render) = named(&["upgradeTaskRenderRecords"]).pop().unwrap();
    let mut media: Vec<&str> = FAMILIES.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    media.sort();
    media.dedup();
    let mut given_up = 0;
    for m in &media {
        for md in [false, true] {
            let mut renditions = vec![None];
            for stage in STAGES {
                for outcome in OUTCOMES {
                    for tries in 0..=4 {
                        renditions.push(Some((stage, outcome, tries)));
                    }
                }
            }
            for r in renditions {
                let doc = Doc {
                    md,
                    media: m,
                    rendition: r,
                    unpack: None,
                    state: None,
                    docling: None,
                    backlog: None,
                    pending: None,
                    caught: None,
                };
                let a = attributes(&doc);
                let code = crate::task::given_up(crate::RENDER_RECORD, |n| a.get(n));
                assert_eq!(matches(&render, &doc), code, "{m} md={md} {r:?}");
                // given up means: in no work list
                if code {
                    assert!(expected(&doc).is_empty(), "{m} {r:?} is given up but listed");
                    given_up += 1;
                }
                // failed three times at a stage that hands on is not given up
                if let Some(("text", "failed", t)) = r
                    && *m == PDF
                    && t >= 3
                {
                    assert!(!code);
                }
            }
        }
    }
    assert!(given_up > 0);

    let (_, unpack) = named(&["upgradeTaskUnpackRecords"]).pop().unwrap();
    for state in [None, Some("waiting"), Some("stale")] {
        for outcome in ["partial", "ok", "empty", "skipped", "failed"] {
            for tries in 0..=4 {
                let doc = Doc {
                    md: false,
                    media: "application/zip",
                    rendition: None,
                    unpack: Some((outcome, tries, 0)),
                    state,
                    docling: None,
                    backlog: None,
                    pending: None,
                    caught: None,
                };
                let mut a = Map::new();
                a.insert("unpackOutcome".into(), json!(outcome));
                a.insert("unpackTries".into(), json!(tries));
                if let Some(s) = state {
                    a.insert("unpackState".into(), json!(s));
                }
                let code = crate::task::given_up(crate::UNPACK_RECORD, |n| a.get(n));
                assert_eq!(matches(&unpack, &doc), code, "{state:?} {outcome} {tries}");
                assert_eq!(code, state.is_none() && outcome == "failed" && tries >= 3);
            }
        }
    }
}

/// New content: while the document carries the mark `contentPending`, every record of it is offered
/// by the mark (the family that starts the new media type: a PDF with its text layer, any other
/// type with its family; an archive to the unpackers), never by its own fields, which are of the
/// earlier content; a record that says `caughtUp` goes by its own fields again.
#[test]
fn a_marked_document_is_offered_by_its_new_media_type() {
    let mut media: Vec<&str> = FAMILIES.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    media.sort();
    media.dedup();
    for old in [
        None,
        Some(("docling", "ok", 1)),
        Some(("docling", "failed", 3)),
        Some(("text", "failed", 1)),
    ] {
        for m in &media {
            let mut doc = at(PDF, old.is_some_and(|o| o.1 == "ok"), old, None, None);
            doc.pending = Some(m);
            let first = if *m == PDF {
                "text"
            } else {
                FAMILIES.iter().find(|(_, t)| t.contains(m)).unwrap().0
            };
            let want: BTreeSet<&str> = [
                "needsMd",
                match first {
                    "text" if *m == PDF => "needsMdTextLayer",
                    "text" => "needsMdText",
                    "docling" => "needsMdDocling",
                    "convert" => "needsMdConvert",
                    f => panic!("family {f}"),
                },
            ]
            .into();
            assert_eq!(lists(&doc), want, "{m} after {old:?}");
            doc.caught = Some(true);
            assert_eq!(
                lists(&doc),
                lists(&at(PDF, old.is_some_and(|o| o.1 == "ok"), old, None, None)),
                "{m} caught up"
            );
        }
        // a media type no family takes: in no list until a clerk's retry
        let mut doc = at(PDF, false, old, None, None);
        doc.pending = Some("application/octet-stream");
        assert!(lists(&doc).is_empty(), "{old:?}");
    }
}

/// The unpackers' work list since 0.7.0: the work type at the archive, no condition of the module's
/// own (the kernel leaves out failed archives and those in their waiting time).
#[test]
fn the_unpackers_list_is_the_work_type() {
    let src = crate::tests::module_src();
    assert!(src.contains("  unpack: { type: \"dms:UnpackPending\", where: \"sha256.exists()\" },"));
    assert!(!src.contains("needsUnpack:"));
}

/// The event lists are bindable (no path over a reference, no `%me`, no time, no `first`) and are
/// their work lists without the mark of new content: a record of a document without the mark, or
/// one that caught up, is in an event list exactly when it is in the work list; a record in a work
/// list that is not in its event list is there by the mark of its document, which
/// `contentPendingEvents` reports.
#[test]
fn event_lists_follow_the_work_lists_without_the_mark() {
    let src = crate::tests::module_src();
    assert!(src.contains(r#"  contentPendingEvents: { type: "dms:Document", where: "contentPending.exists()" },"#));
    let mut media: Vec<&str> = FAMILIES.iter().flat_map(|(_, t)| t.iter().copied()).collect();
    media.sort();
    media.dedup();
    media.extend(["application/zip", "message/rfc822"]);
    let mut states = vec![None];
    for stage in STAGES {
        for outcome in OUTCOMES {
            for tries in [1, 3] {
                states.push(Some((stage, outcome, tries)));
            }
        }
    }
    let mut checked = 0;
    let mut by_mark = 0;
    for (ev, list) in EVENTS {
        let events = &named(&[ev])[0].1;
        let work = &named(&[list])[0].1;
        assert!(
            src.contains(&format!("  {ev}: {{ type: \"dms:RenderRecord\", where: `")),
            "{ev} is a filter on rendering records"
        );
        // outside the quoted media types (`officedocument.…`)
        let bare: String = events.split('\'').step_by(2).collect();
        for bad in ["document.", "%me", "now()", "today()", "first", "contentPending", "caughtUp"] {
            assert!(!bare.contains(bad), "{ev} uses {bad}");
        }
        // the fields of docling after count only in its list
        let after = ev.starts_with("needsMdDoclingAfter") || ev.starts_with("needsMdDoclingBacklog");
        let dockets: &[Option<(&str, Option<i64>)>] = if after { &[None, Some(("failed", Some(1)))] } else { &[None] };
        let backlogs: &[Option<bool>] = if after { &[None, Some(true)] } else { &[None] };
        for m in &media {
            for md in [false, true] {
                for r in &states {
                    for &d in dockets {
                        for &backlog in backlogs {
                            for pending in [None, Some(PDF)] {
                                for caught in [None, Some(true)] {
                                    let doc = Doc {
                                        md,
                                        media: m,
                                        rendition: *r,
                                        unpack: None,
                                        state: None,
                                        docling: d,
                                        backlog,
                                        pending,
                                        caught,
                                    };
                                    let (e, w) = (matches(events, &doc), matches(work, &doc));
                                    if pending.is_none() || caught == Some(true) {
                                        assert_eq!(e, w, "{ev}: {m} md={md} {r:?} {d:?} {backlog:?} {pending:?} {caught:?}");
                                    } else if w && !e {
                                        by_mark += 1;
                                    }
                                    checked += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(checked > 10000 && by_mark > 0, "{checked} {by_mark}");
}

/// The named filters in a text that do not carry their module: `@name` after a quote, a backtick,
/// a blank or a parenthesis, with a name that starts with a lower-case letter and has no `:`.
fn unqualified_filters(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = vec![];
    for (i, _) in text.match_indices('@') {
        let before = if i == 0 { b' ' } else { bytes[i - 1] };
        if !matches!(before, b'"' | b'`' | b' ' | b'(' | b'\'') {
            continue;
        }
        let name: String = text[i + 1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == ':' || *c == '_')
            .collect();
        if name.starts_with(|c: char| c.is_ascii_lowercase()) && !name.contains(':') {
            found.push(format!("@{name}"));
        }
    }
    found
}

/// Kernel 0.13.0-beta.3 answers a lock by filter and the events of a filter whose name lacks its
/// module (`@open` instead of `@ns:open`) with 400 `filter.unknown`. The module's code and the
/// conditions of its catalog name every named filter with its module (`@dms:…`, `@tasks:open`), as
/// the drone and client contracts do, so none of them depends on the short form. The hooks of a
/// filter (`{ filter: "@stored", … }`) name the module's own filter by its declaration and are not
/// conditions.
#[test]
fn named_filters_carry_their_module() {
    assert_eq!(
        unqualified_filters(r#"Some("@dms:upgradeRoom") "@open" (@tasks:open and @done)"#),
        vec!["@open", "@done"]
    );
    assert!(unqualified_filters(r#"format!("write@{CHANNEL}") contains('@')"#).is_empty());
    let sources = [
        ("archives.rs", include_str!("../archives.rs")),
        ("blocked.rs", include_str!("../blocked.rs")),
        ("channel.rs", include_str!("../channel.rs")),
        ("clone.rs", include_str!("../clone.rs")),
        ("content.rs", include_str!("../content.rs")),
        ("declared.rs", include_str!("../declared.rs")),
        ("docling.rs", include_str!("../docling.rs")),
        ("einvoice.rs", include_str!("../einvoice.rs")),
        ("fault.rs", include_str!("../fault.rs")),
        ("file.rs", include_str!("../file.rs")),
        ("follow.rs", include_str!("../follow.rs")),
        ("gone.rs", include_str!("../gone.rs")),
        ("import.rs", include_str!("../import.rs")),
        ("lib.rs", include_str!("../lib.rs")),
        ("loose.rs", include_str!("../loose.rs")),
        ("mdplain.rs", include_str!("../mdplain.rs")),
        ("parts.rs", include_str!("../parts.rs")),
        ("binder.rs", include_str!("../binder.rs")),
        ("placement.rs", include_str!("../placement.rs")),
        ("seats.rs", include_str!("../seats.rs")),
        ("records.rs", include_str!("../records.rs")),
        ("release.rs", include_str!("../release.rs")),
        ("render.rs", include_str!("../render.rs")),
        ("retry.rs", include_str!("../retry.rs")),
        ("source.rs", include_str!("../source.rs")),
        ("task.rs", include_str!("../task.rs")),
        ("text.rs", include_str!("../text.rs")),
        ("time.rs", include_str!("../time.rs")),
        ("unpack.rs", include_str!("../unpack.rs")),
        ("upgrade.rs", include_str!("../upgrade.rs")),
        ("view.rs", include_str!("../view.rs")),
        ("component", include_str!("../../../component/src/lib.rs")),
    ];
    for (name, src) in sources {
        let code: Vec<&str> = src.lines().filter(|l| !l.trim_start().starts_with("//")).collect();
        let found = unqualified_filters(&code.join("\n"));
        assert!(found.is_empty(), "{name} names a filter without its module: {found:?}");
    }
    let module = crate::tests::module_src();
    let mut conditions = 0;
    for (at, _) in module.match_indices("where: ") {
        let rest = &module[at + "where: ".len()..];
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '`')) else {
            continue;
        };
        let body = &rest[1..];
        let end = body.find(quote).expect("a closed condition");
        let found = unqualified_filters(&format!(" {}", &body[..end]));
        assert!(found.is_empty(), "module.ts names a filter without its module: {found:?}");
        conditions += 1;
    }
    assert!(conditions > 40, "{conditions} conditions read");
    assert!(module.contains("@tasks:open"), "the tasks' filter is named with its module");
}
