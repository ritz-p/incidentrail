use super::{Report, display, md};
use serde_json::Value;
fn show(v: &Value) -> String {
    match v {
        Value::Null => "Unknown".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) if a.is_empty() => "None".into(),
        Value::Array(a) => a.iter().map(show).collect::<Vec<_>>().join(", "),
        _ => v.to_string(),
    }
}
use crate::analysis::{is_change, is_error};
use std::fmt::Write;

pub(super) fn render(r: &Report, review: bool) -> String {
    let s = &r.stats;
    let mut out = format!(
        "# {}\n\n## {}\n\n{}\n\n",
        md(&r.title),
        if review {
            "Incident review · draft"
        } else {
            "Incident summary"
        },
        md(&r.summary)
    );
    if !r.masked {
        out.push_str("> Private report. Redaction is disabled.\n\n")
    }
    if r.truncated {
        out.push_str("> Partial data. Only retained events contribute to these results.\n\n")
    }
    writeln!(out,"{} retained events, {} rejected records and {} unresolved timestamps. HTTP failures {} / {} observations. Multiple observation points can record one request.\n",r.events.len(),r.failed,r.unknown,s["failed"],s["requests"]).unwrap();
    let zone = r.timezone.parse().unwrap_or(chrono_tz::UTC);
    writeln!(out, "## Incident times (UTC)\n").unwrap();
    for (label, key) in [
        ("Estimated start", "start"),
        ("Detection", "detected"),
        ("Acknowledgement", "recognized"),
        ("Response", "response_started"),
        ("Estimated recovery", "end"),
        ("Recovery confirmed", "recovery_confirmed"),
    ] {
        writeln!(
            out,
            "- {label} {} · Evidence {}",
            show(&s[key]),
            show(&s["evidence"][key])
        )
        .unwrap();
    }
    out.push_str("\n## Impact and evidence\n\n");
    for area in s["diagnosis"]["areas"].as_array().into_iter().flatten() {
        let req = &area["requests"];
        writeln!(out,"- {} / {} / {} · {} services with errors · {} failures in {} requests after grouping matching request IDs · {} observations without an ID",md(&show(&area["env"])),md(&show(&area["account"])),md(&show(&area["region"])),area["blast"]["services"].as_object().map_or(0,|v|v.len()),req["failed"],req["requests"],req["unidentified"]).unwrap()
    }
    out.push_str("\n## Investigation candidates\n\nScores indicate review order. Check the underlying evidence before assigning a cause.\n\n");
    for c in s["investigation"]["ranking"]
        .as_array()
        .into_iter()
        .flatten()
        .take(5)
    {
        let a = &c["attribution"];
        writeln!(out,"- {} / {} ({}, {} confidence) · {} errors · Evidence #{} · Counterexamples {} · Missing {}",md(&show(&c["service"])),md(&show(&c["resource_id"])),show(&a["role"]),show(&a["confidence"]),c["errors"],c["first_error_id"],md(&show(&a["counterexamples"])),md(&show(&a["missing"]))).unwrap()
    }
    writeln!(
        out,
        "\n## Timeline ({})\n\n|Time|Service|Type|Observation|Source|\n|---|---|---|---|---|",
        md(&r.timezone)
    )
    .unwrap();
    for e in r
        .events
        .iter()
        .filter(|e| !review || is_error(e) || is_change(e))
    {
        writeln!(
            out,
            "|{}|{}|{}|{}|#{} {}:{}|",
            display(e, zone),
            md(&e.service),
            md(&e.kind),
            md(&e.message),
            e.id,
            md(&e.source),
            e.line
        )
        .unwrap();
    }
    if review {
        out.push_str("\n## Review notes\n\n- Customer impact and duration\n- Confirmed cause and supporting evidence\n- Contributing factors and open questions\n- Mitigation and verification\n\n## Follow-up actions\n\n|Action|Owner|Due date|Completion criteria|\n|---|---|---|---|\n| | | | |\n")
    }
    out
}
