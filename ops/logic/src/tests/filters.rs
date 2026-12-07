//! The named filters of `module.ts` evaluated against sample documents: every media type the tool
//! families handle (and two they do not), fresh and after every recorded attempt. A small evaluator
//! reads the subset of the filter language the work lists use.

use std::collections::BTreeSet;

use crate::render::{FAMILIES, handles, is_last_stage};

const LISTS: [&str; 7] = [
    "needsMdTextLayer",
    "needsMdOcr",
    "needsMdOcrFirst",
    "needsMdDocling",
    "needsMdConvert",
    "needsMdText",
    "needsMd",
];
const STAGES: [&str; 4] = ["docling", "ocr", "convert", "text"];
const OUTCOMES: [&str; 5] = ["ok", "poor", "empty", "skipped", "failed"];
const PDF: &str = "application/pdf";

/// A document as the filters see it.
struct Doc<'a> {
    content: bool,
    md: bool,
    media: &'a str,
    rendition: Option<(&'a str, &'a str, i64)>,
    unpack: Option<(&'a str, i64, i64)>,
    state: Option<&'a str>,
    frozen: bool,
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
            "_content" => self.content.then(|| Val::Str("content".into())),
            "_frozen" => Some(Val::Bool(self.frozen)),
            "_texts.md" => self.md.then(|| Val::Str("md".into())),
            "_content.mediaType" => self.content.then(|| Val::Str(self.media.into())),
            "mdStage" => self.rendition.map(|r| Val::Str(r.0.into())),
            "mdOutcome" => self.rendition.map(|r| Val::Str(r.1.into())),
            "mdTries" => self.rendition.map(|r| Val::Num(r.2)),
            "unpackOutcome" => self.unpack.map(|u| Val::Str(u.0.into())),
            "unpackTries" => self.unpack.map(|u| Val::Num(u.1)),
            "unpackParts" => self.unpack.map(|u| Val::Num(u.2)),
            "unpackState" => self.state.map(|s| Val::Str(s.into())),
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
            let head = format!("  {name}: {{ type: \"dms:Document\", where: `");
            let from = src.find(&head).unwrap_or_else(|| panic!("filter {name}")) + head.len();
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

/// The work lists a document belongs in, written out from the ladder: fresh documents go to the
/// first family of their media type; a failure below three tries goes back to its family; a PDF
/// judged poor or empty climbs from the text layer to OCR and from OCR to docling.
fn expected(doc: &Doc) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    if !doc.content || doc.md {
        return out;
    }
    let pdf = doc.media == PDF;
    let family = |stage: &str| -> Vec<&'static str> {
        if !handles(stage, Some(doc.media)) {
            return vec![];
        }
        match stage {
            "text" if pdf => vec!["needsMdTextLayer"],
            "text" => vec!["needsMdText"],
            "ocr" => vec!["needsMdOcr", "needsMdOcrFirst"],
            "docling" => vec!["needsMdDocling"],
            "convert" => vec!["needsMdConvert"],
            s => panic!("{s}"),
        }
    };
    match doc.rendition {
        None if pdf => out.extend(["needsMdTextLayer", "needsMdOcrFirst"]),
        None => out.extend(STAGES.iter().flat_map(|s| family(s))),
        Some((stage, "failed", tries)) if tries < 3 => out.extend(family(stage)),
        Some(("text", "poor" | "empty", _)) if pdf => out.extend(["needsMdOcr", "needsMdOcrFirst"]),
        Some(("ocr", "poor" | "empty", _)) if pdf => {
            out.insert("needsMdDocling");
        }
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
    for m in &media {
        for (content, md) in [(true, false), (true, true), (false, false)] {
            for r in &states {
                let doc = Doc {
                    content,
                    md,
                    media: m,
                    rendition: *r,
                    unpack: None,
                    state: None,
                    frozen: false,
                };
                let got: BTreeSet<&str> = filters.iter().filter(|(_, f)| matches(f, &doc)).map(|(n, _)| *n).collect();
                assert_eq!(got, expected(&doc), "{m} content={content} md={md} {r:?}");
                // a frozen document is in no list: its rendering cannot be recorded yet
                let frozen = Doc { frozen: true, ..doc };
                assert!(
                    !filters.iter().any(|(_, f)| matches(f, &frozen)),
                    "frozen {m} content={content} md={md} {r:?}"
                );
                // a list hands a document only to a family that handles its media type, so `render`
                // accepts the family's report; poor hands it on exactly where the stage is not the last
                for name in &got {
                    let family = match *name {
                        "needsMdTextLayer" | "needsMdText" => "text",
                        "needsMdOcr" | "needsMdOcrFirst" => "ocr",
                        "needsMdDocling" => "docling",
                        "needsMdConvert" => "convert",
                        _ => continue,
                    };
                    assert!(handles(family, Some(m)), "{name} takes {m}");
                }
                if let Some((stage, "poor", _)) = r
                    && content
                    && !md
                    && handles(stage, Some(m))
                {
                    assert_eq!(got.is_empty(), is_last_stage(Some(m), stage), "{m} poor at {stage}");
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 1500, "{checked}");
}

/// The unpackers' work list: archives of the handled media types with content, not unpacked yet
/// or failed fewer than three times, without `unpackState`; never other documents.
#[test]
fn needs_unpack_takes_archives_until_they_are_closed() {
    use crate::unpack::{ARCHIVES, is_archive};
    let (_, f) = named(&["needsUnpack"]).pop().unwrap();
    for quoted in f.split('\'').skip(1).step_by(2).filter(|q| q.contains('/')) {
        assert!(ARCHIVES.contains(&quoted), "needsUnpack names {quoted}");
    }
    let mut media: Vec<&str> = ARCHIVES.to_vec();
    media.extend([
        "application/pdf",
        "application/x-7z-compressed",
        "application/vnd.rar",
        "application/ms-tnef",
    ]);
    let mut states = vec![None];
    for outcome in ["partial", "ok", "empty", "skipped", "failed"] {
        for tries in 0..=3 {
            for parts in [0, 49, 50] {
                states.push(Some((outcome, tries, parts)));
            }
        }
    }
    let mut taken = 0;
    for m in &media {
        for content in [true, false] {
            for state in [None, Some("waiting"), Some("started")] {
                for u in &states {
                    let doc = Doc {
                        content,
                        md: false,
                        media: m,
                        rendition: None,
                        unpack: *u,
                        state,
                        frozen: false,
                    };
                    // an archive with parts or inside one still being unpacked is never offered:
                    // a lock takes all parts
                    let want = content
                        && is_archive(Some(m))
                        && state.is_none()
                        && match u {
                            None => true,
                            Some(("failed", t, _)) => *t < 3,
                            Some(_) => false,
                        };
                    assert_eq!(matches(&f, &doc), want, "{m} content={content} {state:?} {u:?}");
                    assert!(!matches(&f, &Doc { frozen: true, ..doc }), "frozen {m}");
                    taken += usize::from(want);
                }
            }
        }
    }
    assert_eq!(taken, ARCHIVES.len() * (1 + 3 * 3));
}
