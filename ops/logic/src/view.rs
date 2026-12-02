//! Reading the kernel's object view.

use serde_json::Value;

use crate::Host;

/// Ids read per call of `ends` when an object has more references at an end than `get` lists.
const PAGE: u32 = 500;

/// Value of an attribute in the part of `type_` of an object view; `None` when absent or null.
pub fn attribute<'a>(view: &'a Value, type_: &str, name: &str) -> Option<&'a Value> {
    view.get("parts")?
        .as_array()?
        .iter()
        .find(|p| p.get("type").and_then(Value::as_str) == Some(type_))?
        .get("attributes")?
        .get(name)
        .filter(|v| !v.is_null())
}

pub fn has_text(view: &Value, text_type: &str) -> bool {
    view.get("texts")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(text_type)))
}

pub fn has_type(view: &Value, type_: &str) -> bool {
    view.get("types")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.get("type").and_then(Value::as_str) == Some(type_)))
}

pub fn media_type(view: &Value) -> Option<&str> {
    view.get("content")?.get("mediaType")?.as_str()
}

pub fn is_mail(view: &Value) -> bool {
    media_type(view).is_some_and(|m| {
        m.split(';')
            .next()
            .unwrap_or("")
            .trim()
            .eq_ignore_ascii_case(crate::MAIL_MEDIA_TYPE)
    })
}

/// Ids listed at a reference end of an object view (at most what the view lists).
pub fn listed(view: &Value, end: &str) -> Vec<String> {
    strings(view.get("references").and_then(|r| r.get(end)))
}

/// All ids at a reference end: from the view, or page by page when the view lists only the first.
pub fn all_ends(host: &dyn Host, id: &str, view: &Value, end: &str) -> Result<Vec<String>, String> {
    let truncated = view
        .get("referencesTruncated")
        .and_then(Value::as_array)
        .is_some_and(|t| t.iter().any(|x| x.as_str() == Some(end)));
    if !truncated {
        return Ok(listed(view, end));
    }
    let mut all = vec![];
    loop {
        let page = strings(Some(&host.ends(id, end, all.len() as u32, PAGE)?));
        let n = page.len();
        all.extend(page);
        if n < PAGE as usize {
            return Ok(all);
        }
    }
}

pub fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default()
}
