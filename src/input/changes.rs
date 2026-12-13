//! Project only reviewed fields. Plans and patches frequently contain credentials.
use super::{CHECK, Import, tags};
use crate::Event;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn probe(s: &str) -> Option<&'static str> {
    if s.contains("\"resource_changes\"") || s.contains("\"terraform_plan\"") {
        Some("terraform")
    } else if s.contains("\"workflow_runs\"")
        || s.contains("\"head_sha\"") && s.contains("\"workflow_id\"")
    {
        Some("github_actions")
    } else {
        None
    }
}
fn str_at<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn event(root: &Value, format: &str, source: &str) -> Event {
    let mut e = Event {
        format: format.into(),
        service: source.into(),
        ..Default::default()
    };
    for key in ["env", "region", "account", "version"] {
        tags::insert(&mut e.tags, key, str_at(root, key))
    }
    tags::insert(&mut e.tags, "service", str_at(root, "application_service"));
    e
}
fn send(i: &mut Import<'_>, e: Event, n: u64) {
    let projection = json!({"timestamp":e.original,"kind":e.kind,"change":e.metadata});
    i.send(e, n, projection.to_string())
}
fn terraform(i: &mut Import<'_>, root: &Value, line: u64) {
    let plan = root.get("terraform_plan").unwrap_or(root);
    let applied = if root.get("terraform_plan").is_some() {
        str_at(root, "applied_at")
    } else {
        ""
    };
    let mut seen = false;
    for (idx, row) in list(&plan["resource_changes"]).iter().enumerate() {
        let n = line + idx as u64;
        let change = &row["change"];
        let mut actions: Vec<_> = list(&change["actions"])
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if actions == ["no-op"] || actions == ["read"] {
            continue;
        }
        seen = true;
        if actions.is_empty()
            || actions
                .iter()
                .any(|a| !matches!(*a, "create" | "update" | "delete" | "forget" | "read"))
            || str_at(row, "address").is_empty()
        {
            i.issue(n, "invalid Terraform change", CHECK);
            continue;
        }
        let mut keys = BTreeSet::new();
        for name in ["before", "after", "after_unknown"] {
            if let Some(obj) = change[name].as_object() {
                for k in obj.keys() {
                    if change["before"].get(k) != change["after"].get(k)
                        || change["after_unknown"]
                            .get(k)
                            .is_some_and(|v| v != false && !v.is_null())
                    {
                        keys.insert(k);
                    }
                }
            }
        }
        let mut e = event(root, "terraform", "Terraform");
        e.original = if applied.is_empty() {
            str_at(plan, "timestamp")
        } else {
            applied
        }
        .into();
        e.resource = str_at(row, "address").into();
        e.resource_type = str_at(row, "type").into();
        e.kind = if applied.is_empty() {
            "terraform_plan"
        } else {
            "config_change"
        }
        .into();
        e.message = format!(
            "{} {} {}",
            if applied.is_empty() {
                "Planned"
            } else {
                "Applied"
            },
            actions.join("/"),
            e.resource_type
        );
        e.metadata = json!({"actions":std::mem::take(&mut actions),"fields":keys,"applied":!applied.is_empty(),"plan_timestamp":str_at(plan,"timestamp")});
        send(i, e, n)
    }
    if !seen {
        i.issue(
            line,
            "no actionable Terraform changes",
            "use terraform show -json on a plan containing changes",
        )
    }
}
fn github(i: &mut Import<'_>, root: &Value, line: u64) {
    let rows = if root.get("workflow_runs").is_some() {
        list(&root["workflow_runs"])
    } else {
        std::slice::from_ref(root)
    };
    if rows.is_empty() {
        i.issue(line, "no workflow runs", CHECK)
    }
    for (idx, row) in rows.iter().enumerate() {
        let n = line + idx as u64 * 2;
        let sha = str_at(row, "head_sha");
        let Some(run) = row["id"].as_u64() else {
            i.issue(n, "missing workflow run ID", CHECK);
            continue;
        };
        if !matches!(sha.len(), 40 | 64) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
            i.issue(n, "invalid workflow revision", CHECK);
            continue;
        }
        let repo = str_at(&row["repository"], "full_name");
        let commits: Vec<_> = list(&root["commits"])
            .iter()
            .filter(|v| {
                str_at(v, "sha") == sha
                    && (v.get("repository").is_none()
                        || str_at(&v["repository"], "full_name") == repo)
            })
            .collect();
        let mut files = BTreeSet::new();
        if let [commit] = commits.as_slice() {
            for file in list(&commit["files"]) {
                if let Some(s) = file["filename"].as_str() {
                    files.insert(s);
                }
            }
        }
        let prs: BTreeSet<_> = list(&row["pull_requests"])
            .iter()
            .filter_map(|pr| pr["number"].as_u64())
            .collect();
        let name = str_at(row, "name");
        let deploy = list(&root["deployment_workflows"])
            .iter()
            .any(|v| v.as_str() == Some(name))
            || row["deployment"] == true;
        let mut e = event(root, "github_actions", "GitHub Actions");
        e.deployment_id = format!("{run}-{}", row["run_attempt"].as_u64().unwrap_or(1));
        e.metadata = json!({"run":run,"repository":repo,"workflow":name,"sha":sha,"pull_requests":prs,
 "files":files,"ambiguous_commit":commits.len()>1,"deployment":deploy,"attempt":row["run_attempt"].as_u64()});
        let start = str_at(row, "run_started_at");
        e.original = if start.is_empty() {
            str_at(row, "created_at")
        } else {
            start
        }
        .into();
        if e.original.is_empty() {
            i.issue(n, "missing workflow start time", CHECK);
            continue;
        }
        e.kind = if deploy {
            "deploy_start"
        } else {
            "workflow_start"
        }
        .into();
        e.message = format!("Workflow {name} started");
        send(i, e.clone(), n);
        if str_at(row, "status") == "completed" {
            let result = str_at(row, "conclusion");
            let success = result == "success";
            let failure = matches!(result, "failure" | "timed_out" | "startup_failure");
            e.original = str_at(row, "updated_at").into();
            e.kind = match (deploy, success, failure) {
                (true, true, _) => "deploy_end",
                (true, _, true) => "deploy_failed",
                _ => "workflow_end",
            }
            .into();
            if failure {
                e.severity = "error".into()
            }
            e.metadata["conclusion"] = json!(result);
            e.message = format!("Workflow {name} {result}");
            send(i, e, n + 1)
        }
    }
}
pub(super) fn import(i: &mut Import<'_>, root: &Value, line: u64, format: &str) -> bool {
    if root.get("resource_changes").is_some()
        || root.get("terraform_plan").is_some()
        || format == "terraform"
    {
        terraform(i, root, line)
    } else if root.get("workflow_runs").is_some()
        || root.get("workflow_id").is_some() && root.get("head_sha").is_some()
        || format == "github_actions"
    {
        github(i, root, line)
    } else {
        return false;
    }
    true
}
