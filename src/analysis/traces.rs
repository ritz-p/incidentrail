//! Report-local groups of observations that carry the same typed identifier.
//! A missing partition attribute is never a wildcard.
use super::is_error;
use crate::Event;
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn scope(e: &Event) -> (&str, &str) {
    let env = e.tags.get("env").map(String::as_str).unwrap_or("");
    let account = if e.account.is_empty() {
        e.tags.get("account").map(String::as_str).unwrap_or("")
    } else {
        &e.account
    };
    (env, account)
}

pub(super) fn valid_id(id: &str) -> bool {
    let id = id.trim();
    !id.is_empty()
        && !id.bytes().all(|b| matches!(b, b'0' | b'-'))
        && !["?", "null", "none", "unknown", "n/a", "undefined"]
            .iter()
            .any(|s| id.eq_ignore_ascii_case(s))
}

#[derive(Default)]
struct Group {
    ids: Vec<u64>,
    errors: usize,
}

/// Each retained event contributes to at most two groups. Order is inherited
/// from the UTC-sorted event list, including unresolved times at the end.
pub fn traces(events: &[Event]) -> Value {
    let mut groups = BTreeMap::new();
    for e in events {
        let (env, account) = scope(e);
        for (field, id) in [("request_id", &e.request_id), ("trace_id", &e.trace_id)] {
            if !valid_id(id) {
                continue;
            }
            let group = groups
                .entry((field, id, env, account))
                .or_insert_with(Group::default);
            group.ids.push(e.id);
            group.errors += usize::from(is_error(e));
        }
    }
    let mut rows: Vec<_> = groups.into_iter().collect();
    rows.sort_by_key(|(_, g)| std::cmp::Reverse((g.ids.len() > 1, g.errors, g.ids.len())));
    Value::Array(rows.into_iter().map(|((field,id,env,account),group)|{
        json!({"field":field,"id":id,"env":env,"account":account,"ids":group.ids,"errors":group.errors})
    }).collect())
}
