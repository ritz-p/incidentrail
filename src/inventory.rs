//! Offline join of AWS CLI snapshots to private, time-bounded ALB bindings.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    net::IpAddr,
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub struct Args {
    /// TOML manifest of saved local AWS CLI JSON files and validity intervals
    manifest: PathBuf,
    /// New private TOML file. Standard output is disabled
    #[arg(short, long)]
    output: PathBuf,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    snapshots: Vec<Snapshot>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    target_group: String,
    valid_from: DateTime<Utc>,
    valid_to: DateTime<Utc>,
    target_groups: PathBuf,
    target_health: PathBuf,
    network_interfaces: PathBuf,
    load_balancers: Option<PathBuf>,
    tasks: Option<PathBuf>,
    #[serde(default)]
    environment: String,
}

#[derive(Clone, Serialize)]
struct Resource {
    #[serde(rename = "type")]
    kind: &'static str,
    id: String,
    name: String,
    ip: IpAddr,
    port: u16,
    account: String,
    region: String,
    environment: String,
    target_group: String,
    valid_from: DateTime<Utc>,
    valid_to: DateTime<Utc>,
    #[serde(skip)]
    evidence: String,
}

type Result<T> = std::result::Result<T, &'static str>;
const MIB: u64 = 1024 * 1024;

fn read(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let fail = "cannot read regular inventory file within size limit";
    if !path.symlink_metadata().map_err(|_| fail)?.is_file() {
        return Err(fail);
    }
    let mut data = Vec::new();
    File::open(path)
        .map_err(|_| fail)?
        .take(limit + 1)
        .read_to_end(&mut data)
        .map_err(|_| fail)?;
    if data.len() as u64 > limit {
        return Err(fail);
    }
    Ok(data)
}

struct Sources {
    base: PathBuf,
    remaining: u64,
}
impl Sources {
    fn rows(&mut self, path: &Path, field: &str) -> Result<Vec<Value>> {
        if path.components().any(|c| {
            !matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        }) {
            return Err("use relative paths inside the manifest directory");
        }
        let file = self.base.join(path);
        if !file
            .canonicalize()
            .map_err(|_| "cannot locate snapshot")?
            .starts_with(&self.base)
        {
            return Err("snapshot outside the manifest directory");
        }
        let bytes = read(&file, self.remaining.min(32 * MIB))?;
        self.remaining -= bytes.len() as u64;
        let mut v: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid AWS JSON")?;
        if ["NextToken", "nextToken", "NextMarker"]
            .iter()
            .any(|k| !v[*k].is_null())
            || v.get("failures")
                .is_some_and(|f| !f.as_array().is_some_and(Vec::is_empty))
        {
            return Err("incomplete AWS response, resolve pagination or failures first");
        }
        match v.get_mut(field).map(Value::take) {
            Some(Value::Array(rows)) => Ok(rows),
            _ => Err("unexpected AWS response shape"),
        }
    }
}

fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control))
        .ok_or("missing or invalid AWS identifier")
}

fn arn<'a>(s: &'a str, service: &str, prefix: &str) -> Result<(&'a str, &'a str, &'a str)> {
    let parts: Vec<_> = s.splitn(6, ':').collect();
    if s.len() > 2048
        || s.chars().any(char::is_whitespace)
        || parts.len() != 6
        || parts[0] != "arn"
        || !parts[1].starts_with("aws")
        || parts[2] != service
        || parts[3].is_empty()
        || parts[4].len() != 12
        || !parts[4].bytes().all(|b| b.is_ascii_digit())
        || !parts[5].starts_with(prefix)
        || parts[5].len() == prefix.len()
    {
        return Err("invalid ARN or unsupported resource type");
    }
    Ok((parts[1], parts[3], parts[4]))
}

fn unique<'a>(rows: &'a [Value], key: &str, id: &str) -> Result<(usize, &'a Value)> {
    let mut matches = rows.iter().enumerate().filter(|(_, v)| v[key] == id);
    let (n, row) = matches.next().ok_or("missing inventory reference")?;
    if matches.next().is_some() {
        return Err("ambiguous inventory reference");
    }
    Ok((n + 1, row))
}

fn boundary(task: &Value, key: &str, fallback: DateTime<Utc>) -> Result<DateTime<Utc>> {
    let err = "expected an RFC 3339 ECS lifecycle timestamp or integer epoch seconds";
    match &task[key] {
        Value::Null => Ok(fallback),
        Value::String(s) => s.parse().map_err(|_| err),
        v => v
            .as_i64()
            .and_then(|t| DateTime::from_timestamp(t, 0))
            .ok_or(err),
    }
}

struct Task {
    row: usize,
    id: String,
    name: String,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    ip: Option<IpAddr>,
}

fn task_index(
    rows: Vec<Value>,
    snap: &Snapshot,
    scope: (&str, &str, &str),
) -> Result<BTreeMap<String, Vec<Task>>> {
    let mut tasks = BTreeMap::<String, Vec<Task>>::new();
    for (i, row) in rows.iter().enumerate() {
        let id = text(row, "taskArn")?;
        if arn(id, "ecs", "task/")? != scope {
            return Err("task account or region mismatch");
        }
        if !row["lastStatus"].is_null()
            && row["lastStatus"] != "RUNNING"
            && row["startedAt"].is_null()
        {
            continue;
        }
        let start = boundary(row, "startedAt", snap.valid_from)?.max(snap.valid_from);
        let end = boundary(row, "stoppedAt", snap.valid_to)?.min(snap.valid_to);
        if start >= end {
            continue;
        }
        if row["lastStatus"] == "STOPPED" && row["stoppedAt"].is_null() {
            return Err("stopped task missing stoppedAt");
        }
        let name = row["group"]
            .as_str()
            .and_then(|s| s.strip_prefix("service:"))
            .unwrap_or_default();
        if name.len() > 255 || name.chars().any(char::is_control) {
            return Err("invalid ECS service name");
        }
        for a in row["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["type"] == "ElasticNetworkInterface")
        {
            let details = a["details"]
                .as_array()
                .ok_or("missing attachment details")?;
            let eni = text(unique(details, "name", "networkInterfaceId")?.1, "value")?;
            let ip = if details.iter().any(|d| d["name"] == "privateIPv4Address") {
                Some(
                    text(unique(details, "name", "privateIPv4Address")?.1, "value")?
                        .parse()
                        .map_err(|_| "invalid task IP")?,
                )
            } else {
                None
            };
            tasks.entry(eni.to_owned()).or_default().push(Task {
                row: i + 1,
                id: id.into(),
                name: name.into(),
                start,
                end,
                ip,
            });
        }
    }
    Ok(tasks)
}

fn interfaces(
    rows: Vec<Value>,
    vpc: &str,
    account: &str,
) -> Result<BTreeMap<IpAddr, (String, usize)>> {
    let mut index = BTreeMap::new();
    for (i, row) in rows.iter().enumerate() {
        if text(row, "VpcId")? != vpc || text(row, "OwnerId")? != account {
            continue;
        }
        let eni = text(row, "NetworkInterfaceId")?;
        let mut add = |s: &str| {
            let ip = s.parse().map_err(|_| "invalid ENI IP address")?;
            if index
                .insert(ip, (eni.to_owned(), i + 1))
                .is_some_and(|(_, n)| n != i + 1)
            {
                return Err("ambiguous ENI address in VPC");
            }
            Ok(())
        };
        if let Some(ip) = row["PrivateIpAddress"].as_str() {
            add(ip)?;
        }
        for (field, key) in [
            ("PrivateIpAddresses", "PrivateIpAddress"),
            ("Ipv6Addresses", "Ipv6Address"),
        ] {
            for address in row[field].as_array().into_iter().flatten() {
                add(text(address, key)?)?;
            }
        }
    }
    Ok(index)
}

#[derive(Default)]
struct Output {
    resources: Vec<Resource>,
    unmatched: usize,
}
impl Output {
    fn snapshot(&mut self, n: usize, s: &Snapshot, src: &mut Sources) -> Result<()> {
        if s.environment.len() > 512 || s.environment.chars().any(char::is_control) {
            return Err("invalid environment");
        }
        if s.valid_from >= s.valid_to {
            return Err("invalid validity interval");
        }
        let scope = arn(&s.target_group, "elasticloadbalancing", "targetgroup/")?;
        let (_, region, account) = scope;
        let groups = src.rows(&s.target_groups, "TargetGroups")?;
        let (g, group) = unique(&groups, "TargetGroupArn", &s.target_group)?;
        if group["TargetType"] != "ip" {
            return Err("only IP target groups are supported");
        }
        let vpc = text(group, "VpcId")?;
        let mut evidence = format!("snapshot={n} target_groups={g}");
        if let Some(path) = &s.load_balancers {
            let lbs = src.rows(path, "LoadBalancers")?;
            let links = group["LoadBalancerArns"]
                .as_array()
                .filter(|v| !v.is_empty() && v.len() <= 16)
                .ok_or("no load balancer link")?;
            for link in links {
                let id = link.as_str().ok_or("invalid load balancer ARN")?;
                let (l, lb) = unique(&lbs, "LoadBalancerArn", id)?;
                if arn(id, "elasticloadbalancing", "loadbalancer/app/")? != scope
                    || text(lb, "VpcId")? != vpc
                {
                    return Err("ALB scope mismatch");
                }
                evidence.push_str(&format!(" load_balancers={l}"));
            }
        }
        let enis = interfaces(
            src.rows(&s.network_interfaces, "NetworkInterfaces")?,
            vpc,
            account,
        )?;
        let tasks = match &s.tasks {
            Some(path) => task_index(src.rows(path, "tasks")?, s, scope)?,
            None => BTreeMap::new(),
        };
        for (i, row) in src
            .rows(&s.target_health, "TargetHealthDescriptions")?
            .iter()
            .enumerate()
        {
            if self.resources.len() >= 10_000 {
                return Err("split inventory into at most 10000 bindings");
            }
            let target = &row["Target"];
            let ip: IpAddr = text(target, "Id")?
                .parse()
                .map_err(|_| "invalid IP target")?;
            let port = target["Port"]
                .as_u64()
                .filter(|p| (1..=65535).contains(p))
                .ok_or("invalid target port")? as u16;
            let Some((eni, e)) = enis.get(&ip) else {
                self.unmatched += 1;
                continue;
            };
            let binding = Resource {
                kind: "eni",
                id: eni.clone(),
                name: String::new(),
                ip,
                port,
                region: region.into(),
                account: account.into(),
                environment: s.environment.clone(),
                target_group: s.target_group.clone(),
                valid_from: s.valid_from,
                valid_to: s.valid_to,
                evidence: format!("{evidence} target_health={} network_interfaces={e}", i + 1),
            };
            if s.tasks.is_none() {
                self.resources.push(binding);
                continue;
            }
            let Some(candidates) = tasks.get(eni) else {
                self.unmatched += 1;
                continue;
            };
            for t in candidates {
                if self.resources.len() >= 10_000 {
                    return Err("split inventory into at most 10000 bindings");
                }
                if ip.is_ipv4() && t.ip.is_some_and(|addr| addr != ip) {
                    return Err("ECS and ENI address mismatch");
                }
                self.resources.push(Resource {
                    kind: "ecs_task",
                    id: t.id.clone(),
                    name: t.name.clone(),
                    valid_from: t.start,
                    valid_to: t.end,
                    evidence: format!("{} tasks={}", binding.evidence, t.row),
                    ..binding.clone()
                });
            }
        }
        Ok(())
    }

    fn encode(&mut self) -> Result<String> {
        let rows = &mut self.resources;
        if rows.is_empty() {
            return Err("no targets with matching inventory evidence");
        }
        rows.sort_by(|a, b| {
            a.target_group
                .cmp(&b.target_group)
                .then((a.ip, a.port, a.valid_from).cmp(&(b.ip, b.port, b.valid_from)))
        });
        for pair in rows.windows(2) {
            let [a, b] = pair else { unreachable!() };
            if a.target_group == b.target_group
                && a.ip == b.ip
                && a.port == b.port
                && b.valid_from < a.valid_to
            {
                return Err("overlapping target bindings, narrow validity intervals");
            }
        }
        let mut out = String::from(
            "# PRIVATE inventory. Source numbers are one-based manifest and JSON array positions.\n",
        );
        for row in rows {
            let body = toml::to_string(&row).map_err(|_| "invalid binding data")?;
            out.push_str(&format!("\n# {}\n[[resources]]\n{body}", row.evidence));
        }
        Ok(out)
    }
}

pub fn run(a: Args) -> std::result::Result<u8, String> {
    if a.output == Path::new("-") {
        return Err("private inventory requires a new local file".into());
    }
    let bytes = read(&a.manifest, MIB)?;
    let manifest: Manifest =
        toml::from_str(std::str::from_utf8(&bytes).map_err(|_| "expected UTF-8 manifest")?)
            .map_err(|_| "invalid inventory manifest")?;
    let mut sources = Sources {
        base: a
            .manifest
            .canonicalize()
            .map_err(|_| "invalid manifest location")?
            .parent()
            .ok_or("missing base directory")?
            .to_owned(),
        remaining: 128 * MIB,
    };
    let mut output = Output::default();
    for (i, s) in manifest.snapshots.iter().enumerate() {
        output
            .snapshot(i + 1, s, &mut sources)
            .map_err(|why| format!("snapshot {}: {why}", i + 1))?;
    }
    let data = output.encode()?;
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(a.output)
        .map_err(|_| "choose a new inventory output file")?
        .write_all(data.as_bytes())
        .map_err(|_| "inventory write failed")?;
    eprintln!(
        "private inventory: {} bindings, {} unmatched targets",
        output.resources.len(),
        output.unmatched
    );
    Ok(0)
}
