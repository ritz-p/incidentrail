//! Scope names by the supplied cluster and namespace. A ReplicaSet name is
//! not evidence of Deployment ownership. Only use declared associations.
use super::{Event, Result, Value, json, object, required, tags, text};
fn pick<'a>(v: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter()
        .map(|k| text(v, k))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

fn identity(
    cluster: &str,
    namespace: &str,
    kind: &str,
    name: &str,
    uid: &str,
) -> Result<(&'static str, String)> {
    let (resource, namespaced) = match kind {
        "Node" => ("k8s_node", false),
        "Namespace" => ("k8s_namespace", false),
        "Pod" => ("k8s_pod", true),
        "Deployment" => ("k8s_deployment", true),
        "ReplicaSet" => ("k8s_replicaset", true),
        "StatefulSet" => ("k8s_statefulset", true),
        "DaemonSet" => ("k8s_daemonset", true),
        "Job" => ("k8s_job", true),
        "Service" => ("k8s_service", true),
        _ => return Err("unsupported Kubernetes object kind"),
    };
    if name.is_empty()
        || (namespaced && namespace.is_empty())
        || [name, namespace, uid]
            .iter()
            .any(|s| s.contains('/') || s.len() > 512)
    {
        return Err("missing or invalid Kubernetes name or namespace");
    }
    let mut id = if namespaced {
        format!("{cluster}/{namespace}/{name}")
    } else {
        format!("{cluster}/{name}")
    };
    // A Pod may be recreated with the same name. Keep name-only log
    // references distinct from observations of a known Pod generation.
    if kind == "Pod" && !uid.is_empty() {
        id.push('/');
        id.push_str(uid)
    }
    Ok((resource, id))
}

fn related(
    e: &mut Event,
    cluster: &str,
    namespace: &str,
    kind: &str,
    name: &str,
    uid: &str,
) -> Result<()> {
    if !name.is_empty() {
        let (ty, id) = identity(cluster, namespace, kind, name, uid)?;
        if ty != e.resource_type || id != e.resource {
            e.reference(ty, &id, "context", "observed");
        }
    }
    Ok(())
}

pub(super) fn event(v: &Value, parent: &Value) -> Result<Event> {
    let k = &v["kubernetes"];
    let cluster = [
        text(k, "cluster_name"),
        text(k, "cluster"),
        text(v, "cluster"),
        text(parent, "cluster"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();
    if cluster.len() > 512 {
        return Err("invalid Kubernetes cluster");
    }
    let mut e;
    if v["kind"] == "Event" {
        let obj = if v["regarding"].is_object() {
            &v["regarding"]
        } else {
            &v["involvedObject"]
        };
        let ns = text(obj, "namespace");
        let kind = required(obj, "kind")?;
        let (ty, id) = identity(cluster, ns, kind, required(obj, "name")?, text(obj, "uid"))?;
        let reason = required(v, "reason")?;
        let severity = match text(v, "type") {
            "Warning"
                if matches!(
                    reason,
                    "Failed"
                        | "FailedScheduling"
                        | "BackOff"
                        | "Unhealthy"
                        | "FailedMount"
                        | "NodeNotReady"
                        | "OOMKilling"
                ) =>
            {
                "error"
            }
            "Warning" => "warn",
            _ => "info",
        };
        let count = v
            .pointer("/series/count")
            .and_then(Value::as_u64)
            .or_else(|| v["count"].as_u64())
            .or_else(|| v["deprecatedCount"].as_u64())
            .unwrap_or(1);
        let when = [
            text(&v["series"], "lastObservedTime"),
            text(v, "lastTimestamp"),
            text(v, "deprecatedLastTimestamp"),
            text(v, "eventTime"),
            text(v, "firstTimestamp"),
            text(&v["metadata"], "creationTimestamp"),
        ]
        .into_iter()
        .find(|s| !s.is_empty())
        .unwrap_or_default();
        e = Event {
            format: "kubernetes".into(),
            service: "Kubernetes".into(),
            resource_type: ty.into(),
            resource: id,
            original: when.into(),
            severity: severity.into(),
            kind: "k8s_event".into(),
            message: format!("{kind} · {reason} × {count}"),
            metadata: json!({"object_kind":kind,"reason":reason,"type":text(v,"type"),"count":count}),
            ..Default::default()
        };
        if severity == "error" {
            e.error_code = reason.into()
        }
        if kind != "Node" && kind != "Namespace" {
            related(&mut e, cluster, ns, "Namespace", ns, "")?
        }
        let other = &v["related"];
        if other.is_object() {
            related(
                &mut e,
                cluster,
                text(other, "namespace"),
                text(other, "kind"),
                text(other, "name"),
                text(other, "uid"),
            )?;
        }
        for src in [&v["source"], &v["deprecatedSource"]] {
            if src["component"] == "kubelet" {
                related(&mut e, cluster, "", "Node", text(src, "host"), "")?
            }
        }
    } else if k.is_object() {
        let ns = pick(k, &["namespace_name", "namespace"]);
        let pod = pick(k, &["pod_name", "pod"]);
        let node = pick(k, &["node_name", "host", "node"]);
        let deploy = pick(k, &["deployment_name", "deployment"]);
        let pod_id = pick(k, &["pod_id", "pod_uid"]);
        let (kind, name, uid) = [
            ("Pod", pod, pod_id),
            ("Deployment", deploy, ""),
            ("Node", node, ""),
            ("Namespace", ns, ""),
        ]
        .into_iter()
        .find(|(_, s, _)| !s.is_empty())
        .ok_or("missing Kubernetes object identity")?;
        let (ty, id) = identity(cluster, ns, kind, name, uid)?;
        e = object::from_value(v, &Value::Null, "kubernetes")?;
        e.resource_type = ty.into();
        e.resource = id;
        e.metadata = json!({"object_kind":kind});
        if e.service.is_empty() {
            e.service = "Kubernetes".into()
        }
        related(&mut e, cluster, ns, "Node", node, "")?;
        related(&mut e, cluster, ns, "Deployment", deploy, "")?;
        related(&mut e, cluster, ns, "Namespace", ns, "")?;
        if !pod.is_empty() && !text(k, "container_name").is_empty() {
            let id = format!("{}/{}", e.resource, text(k, "container_name"));
            e.reference("k8s_container", &id, "container", "observed");
        }
    } else {
        return Err("expected a Kubernetes Event or enriched log");
    }
    tags::extract(&mut e, v);
    tags::insert(&mut e.tags, "cluster", cluster);
    Ok(e)
}
