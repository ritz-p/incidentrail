//! Cross-boundary evidence is kept apart from per-account request counts.
use super::{
    is_error, status,
    traces::{scope, valid_id},
};
use crate::Event;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
struct Group<'a> {
    services: BTreeSet<&'a str>,
    observations: usize,
    errors: usize,
    requests: usize,
    failed: usize,
    examples: Vec<u64>,
    failures: Vec<u64>,
}
fn area(e: &Event) -> (&str, &str, &str) {
    let (env, account) = scope(e);
    (env, account, &e.region)
}
fn service(e: &Event) -> &str {
    e.tags.get("service").map_or(&e.service, String::as_str)
}
fn known(e: &Event) -> bool {
    let (env, account, region) = area(e);
    [env, account, region, &e.trace_id]
        .into_iter()
        .all(valid_id)
}
pub(super) fn summarize(events: &[Event]) -> Value {
    let mut groups = BTreeMap::<_, Group>::new();
    let mut spans = BTreeMap::new();
    for e in events {
        let g = groups.entry(area(e)).or_default();
        g.services.insert(service(e));
        g.observations += 1;
        if g.examples.len() < 4 {
            g.examples.push(e.id)
        }
        if is_error(e) {
            g.errors += 1;
            if g.failures.len() < 4 {
                g.failures.push(e.id)
            }
        }
        if let Some(code) = status(e) {
            g.requests += 1;
            g.failed += usize::from(code >= 400)
        }
        if known(e) {
            if let Some(span) = e.tags.get("span_id").filter(|s| valid_id(s)) {
                spans
                    .entry((area(e).0, &e.trace_id, span.as_str()))
                    .and_modify(|item: &mut Option<&Event>| {
                        if item
                            .is_some_and(|old| area(old) != area(e) || service(old) != service(e))
                        {
                            *item = None
                        }
                    })
                    .or_insert(Some(e));
            }
        }
    }
    let keys: BTreeMap<_, _> = groups
        .keys()
        .copied()
        .enumerate()
        .map(|(i, k)| (k, i))
        .collect();
    let mut links = vec![];
    let mut ambiguous = 0;
    let mut seen = BTreeSet::new();
    for e in events.iter().filter(|e| known(e)) {
        let Some(parent) = e.metadata["parent_span_id"]
            .as_str()
            .filter(|s| valid_id(s))
        else {
            continue;
        };
        match spans.get(&(area(e).0, &e.trace_id, parent)) {
            Some(Some(p)) if area(p) != area(e) => {
                let from = keys[&area(p)];
                let to = keys[&area(e)];
                if seen.insert((from, to, &e.trace_id, parent, service(e))) && links.len() < 512 {
                    links.push(json!({"from":from,"to":to,"trace_id":e.trace_id,"parent":p.id,"child":e.id,"caller":service(p),"callee":service(e)}))
                }
            }
            Some(None) => ambiguous += 1,
            _ => (),
        }
    }
    let areas:Vec<_>=groups.into_iter().map(|((env,account,region),g)|json!({
 "env":env,"account":account,"region":region,"services":g.services,"observations":g.observations,"errors":g.errors,
 "requests":g.requests,"failed":g.failed,"evidence":if g.failures.is_empty(){g.examples}else{g.failures}
 })).collect();
    json!({"groups":areas,"handoffs":links,"total_handoffs":seen.len(),"ambiguous":ambiguous})
}
