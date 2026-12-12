use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeDelta, TimeZone, Utc};
use chrono_tz::Tz;
use regex::Regex;
use std::sync::LazyLock;

const INVALID: &str = "invalid or out-of-range timestamp";
static SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:Z|UTC|JST|[+-][0-9]{2}:?[0-9]{2})$").unwrap());

fn fixed(s: &str) -> Option<FixedOffset> {
    match s {
        "UTC" | "utc" | "Z" | "z" => FixedOffset::east_opt(0),
        "JST" | "jst" => FixedOffset::east_opt(32400),
        _ => s.parse().ok(),
    }
}

pub fn valid_zone(zone: &str) -> bool {
    fixed(zone).is_some() || zone.parse::<Tz>().is_ok()
}

fn precision(n: usize) -> &'static str {
    match n {
        0 => "s",
        1..=3 => "ms",
        4..=6 => "us",
        _ => "ns",
    }
}

fn epoch(s: &str, unit: Option<u32>) -> Option<(DateTime<Utc>, &'static str)> {
    let (whole, fraction) = s.split_once('.').unwrap_or((s, ""));
    let digits = whole.trim_start_matches('-').len();
    let scale = unit.unwrap_or(match digits {
        1..=10 => 0,
        11..=13 => 3,
        14..=16 => 6,
        _ => 9,
    });
    if scale + fraction.len() as u32 > 9
        || fraction.len() > 9
        || (fraction.is_empty() && s.contains('.'))
        || !fraction.bytes().all(|x| x.is_ascii_digit())
    {
        return None;
    }
    let nanos = format!("{whole}{fraction}")
        .parse::<i128>()
        .ok()?
        .checked_mul(10_i128.pow(9 - scale - fraction.len() as u32))?;
    Some((
        DateTime::from_timestamp(
            nanos.div_euclid(1_000_000_000).try_into().ok()?,
            nanos.rem_euclid(1_000_000_000) as u32,
        )?,
        precision(scale as usize + fraction.len()),
    ))
}

fn calendar(s: &str, zone: &str) -> Result<(DateTime<Utc>, String, &'static str), String> {
    let (date, zone) = if let Some(m) = SUFFIX.find(s) {
        (s[..m.start()].trim_end(), m.as_str())
    } else {
        (s, zone)
    };
    let n = date
        .rsplit_once(['.', ','])
        .map_or(0, |(_, tail)| tail.len());
    if n > 9 {
        return Err(INVALID.into());
    }
    let date = date.replace(',', ".");
    let naive = [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y/%m/%d %H:%M:%S%.f",
        "%d/%b/%Y:%H:%M:%S%.f",
        "%Y%m%dT%H%M%S%.f",
    ]
    .iter()
    .find_map(|fmt| NaiveDateTime::parse_from_str(&date, fmt).ok())
    .ok_or(INVALID)?;
    let utc = if let Some(z) = fixed(zone) {
        naive.and_local_timezone(z).single().map(|dt| dt.to_utc())
    } else {
        let z = zone
            .parse::<Tz>()
            .map_err(|_| "timezone missing or invalid")?;
        z.from_local_datetime(&naive).single().map(|dt| dt.to_utc())
    }
    .ok_or("ambiguous or nonexistent local time")?;
    Ok((
        utc,
        if zone.eq_ignore_ascii_case("z") {
            "UTC".into()
        } else {
            zone.into()
        },
        precision(n),
    ))
}

pub(super) fn parse(
    s: &str,
    zone: &str,
    offset_ms: i64,
    unit: Option<u32>,
) -> Result<(DateTime<Utc>, String, String), String> {
    let s = s.trim();
    let (time, zone, precision) = if s
        .trim_start_matches('-')
        .bytes()
        .all(|x| x.is_ascii_digit() || x == b'.')
    {
        let (t, p) = epoch(s, unit).ok_or(INVALID)?;
        (t, "UTC".to_string(), p)
    } else if let Ok(t) = DateTime::parse_from_rfc3339(s) {
        let n = s.split_once('.').map_or(0, |(_, tail)| {
            tail.bytes().take_while(u8::is_ascii_digit).count()
        });
        if n > 9 {
            return Err(INVALID.into());
        }
        (
            t.to_utc(),
            if s.ends_with(['z', 'Z']) {
                "UTC".into()
            } else {
                t.offset().to_string()
            },
            precision(n),
        )
    } else {
        calendar(s, zone)?
    };
    let adjusted = time
        .checked_add_signed(TimeDelta::try_milliseconds(offset_ms).ok_or(INVALID)?)
        .ok_or(INVALID)?;
    Ok((adjusted, zone, precision.into()))
}

/// Convert epoch or calendar timestamps to UTC. Offset is additive, in milliseconds.
/// Missing and ambiguous calendar zones never default to the host's timezone.
pub fn timestamp(
    s: &str,
    zone: &str,
    offset_ms: i64,
) -> Result<(DateTime<Utc>, String, String), String> {
    parse(s, zone, offset_ms, None)
}
