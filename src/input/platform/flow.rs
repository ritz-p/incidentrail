use super::{Event, Result, aws, json};
use std::{collections::BTreeMap, net::IpAddr};

const DEFAULT: &str = "version account-id interface-id srcaddr dstaddr srcport dstport protocol packets bytes start end action log-status";

fn header(row: &[&str]) -> bool {
    ["interface-id", "start", "end", "action", "log-status"]
        .iter()
        .all(|s| row.contains(s))
}
pub(in crate::input) fn is_flow(s: &str) -> bool {
    let row: Vec<_> = s.split_ascii_whitespace().take(129).collect();
    header(&row)
        || (row.len() == 14
            && row[0] == "2"
            && matches!(row[13], "OK" | "NODATA" | "SKIPDATA")
            && matches!(row[12], "ACCEPT" | "REJECT" | "-"))
}

#[derive(Default)]
pub(in crate::input) struct Flow {
    columns: BTreeMap<String, usize>,
    invalid: bool,
}
impl Flow {
    fn columns(&mut self, names: &[&str]) -> Result<()> {
        self.columns.clear();
        self.invalid = true;
        if names.len() > 128 || !header(names) {
            return Err("incomplete or oversized flow header");
        }
        for (i, key) in names.iter().enumerate() {
            if self.columns.insert((*key).into(), i).is_some() {
                return Err("duplicate flow field");
            }
        }
        self.invalid = false;
        Ok(())
    }

    pub(in crate::input) fn parse(&mut self, raw: &str) -> Result<Option<Event>> {
        let row: Vec<_> = raw.split_ascii_whitespace().take(129).collect();
        if row.contains(&"interface-id") || row.contains(&"log-status") {
            self.columns(&row)?;
            return Ok(None);
        }
        if self.invalid {
            return Err("flow records need a valid header");
        }
        if self.columns.is_empty() {
            if row.first() != Some(&"2") {
                return Err("expected version 2 flow record or explicit field header");
            }
            self.columns(&DEFAULT.split_ascii_whitespace().collect::<Vec<_>>())?;
        }
        if row.len() != self.columns.len() {
            return Err("flow header and column count differ");
        }
        let get = |name: &str| self.columns.get(name).map_or("", |&i| row[i]);
        let optional = |name: &str| match get(name) {
            "-" | "" => None,
            s => Some(s),
        };
        let number = |name: &str, limit: u64| -> Result<Option<u64>> {
            optional(name)
                .map(|s| {
                    s.parse::<u64>()
                        .ok()
                        .filter(|n| *n <= limit)
                        .ok_or("invalid flow counter, port or protocol")
                })
                .transpose()
        };
        let start = number("start", 9_999_999_999)?.ok_or("missing flow start")?;
        let end = number("end", 9_999_999_999)?.ok_or("missing flow end")?;
        if end < start {
            return Err("flow interval ends before start");
        }
        let status = get("log-status");
        let action = get("action");
        let (kind, severity) = match (status, action) {
            ("OK", "ACCEPT") => ("flow_accept", "info"),
            ("OK", "REJECT") => ("flow_reject", "warn"),
            ("NODATA", "-") => ("flow_nodata", "info"),
            ("SKIPDATA", "-") => ("flow_skipped", "warn"),
            _ => return Err("invalid flow action or logging status"),
        };
        let eni = optional("interface-id").ok_or("missing flow interface")?;
        let mut e = aws("vpc_flow", "VPC", "eni", eni);
        e.original = start.to_string();
        e.kind = kind.into();
        e.severity = severity.into();
        e.account = optional("account-id")
            .filter(|s| *s != "unknown")
            .unwrap_or_default()
            .into();
        e.region = optional("region").unwrap_or_default().into();
        for (key, kind) in [
            ("vpc-id", "vpc"),
            ("subnet-id", "subnet"),
            ("instance-id", "ec2_instance"),
        ] {
            if let Some(id) = optional(key) {
                e.reference(kind, id, "scope", "observed")
            }
        }
        let protocol = number("protocol", 255)?;
        let srcport = number("srcport", 65535)?;
        let dstport = number("dstport", 65535)?;
        let packets = number("packets", u64::MAX)?;
        let bytes = number("bytes", u64::MAX)?;
        for (key, role) in [("srcaddr", "source"), ("dstaddr", "destination")] {
            if let Some(addr) = optional(key) {
                let ip = addr.parse::<IpAddr>().map_err(|_| "invalid flow address")?;
                e.reference("ip", &ip.to_string(), role, "observed");
            }
        }
        e.message = format!(
            "VPC Flow {status} {action} · {} bytes · {} packets",
            get("bytes"),
            get("packets")
        );
        e.metadata = json!({"start":start,"end":end,"action":action,"log_status":status,
            "protocol":protocol,"srcport":srcport,"dstport":dstport,"packets":packets,"bytes":bytes,
            "direction":optional("flow-direction"),"tcp_flags":number("tcp-flags",255)?});
        let ids = e
            .resources
            .iter()
            .map(|r| json!({"resource":r.id,"role":r.role}))
            .collect::<Vec<_>>();
        e.raw=json!({"resource":eni,"fields":e.metadata,"resources":ids,"region":e.region,"account":e.account}).to_string();
        Ok(Some(e))
    }
}
