use super::{
    AnalysisConfig, Event, LIMIT, Map, Reverse, Serialize, Time, Value, fraction, is_error, json,
    service, status, valid_id,
};
use crate::analysis::latency;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    let n = values.len();
    values[(n - 1) / 2] * 0.5 + values[n / 2] * 0.5
}

#[derive(Serialize)]
struct Baseline {
    mean: f64,
    stddev: f64,
    median: f64,
    mad: f64,
}
fn baseline(values: &[f64]) -> Baseline {
    let n = values.len() as f64;
    let mean = values.iter().map(|x| x / n).sum::<f64>();
    let stddev = values
        .iter()
        .map(|x| (x - mean).powi(2) / n)
        .sum::<f64>()
        .sqrt();
    let center = median(values.to_vec());
    let mad = median(values.iter().map(|v| (v - center).abs()).collect());
    Baseline {
        mean,
        stddev,
        median: center,
        mad,
    }
}

#[derive(Default)]
struct Bin {
    count: usize,
    errors: usize,
    requests: usize,
    failed: usize,
    samples: usize,
    latency_mean: f64,
    first: u64,
    error: Option<u64>,
    slowest: Option<(f64, u64)>,
}

impl Bin {
    fn observe(&mut self, e: &Event) {
        if self.count == 0 {
            self.first = e.id;
        }
        self.count += 1;
        if is_error(e) {
            self.errors += 1;
            self.error.get_or_insert(e.id);
        }
        if let Some(code) = status(e) {
            self.requests += 1;
            self.failed += usize::from(code >= 400);
        }
        if let Some(ms) = latency(e) {
            self.samples += 1;
            self.latency_mean += (ms - self.latency_mean) / self.samples as f64;
            if self.slowest.is_none_or(|(x, _)| ms > x) {
                self.slowest = Some((ms, e.id));
            }
        }
    }
    fn observation(&self, metric: &str, min: usize) -> Option<(f64, usize, u64)> {
        let id = self.error.unwrap_or(self.first);
        match metric {
            "http_pct" if self.requests >= min => {
                Some((fraction(self.failed, self.requests)?, self.requests, id))
            }
            "latency_ms" if self.samples >= min => {
                Some((self.latency_mean, self.samples, self.slowest?.1))
            }
            "errors" => Some((self.errors as f64, self.count, id)),
            _ => None,
        }
    }
}

#[derive(Serialize)]
struct Signal<'a> {
    service: &'a str,
    format: &'a str,
    metric: &'static str,
    start: Option<Time>,
    value: f64,
    samples: usize,
    baseline: Baseline,
    history: Vec<f64>,
    threshold: f64,
    change_point: bool,
    evidence: Vec<u64>,
}

fn signals<'a>(rows: &[(Time, &'a Event)], cfg: &AnalysisConfig, out: &mut Vec<Signal<'a>>) {
    let window = cfg.window_seconds.clamp(1, 86400) as i64;
    let n = cfg.moving_windows.clamp(2, 60);
    let mut bins = Map::<_, Bin>::new();
    for &(time, e) in rows {
        bins.entry(time.timestamp().div_euclid(window))
            .or_default()
            .observe(e);
    }
    let bin: Vec<_> = bins.into_iter().collect();
    let first = rows[0].1;
    for metric in ["http_pct", "latency_ms", "errors"] {
        let samples: Vec<_> = bin
            .iter()
            .map(|(_, b)| b.observation(metric, cfg.min_requests))
            .collect();
        let mut latest = None;
        let mut emitted = false;
        let mut last_flag = None;
        for i in n..bin.len() {
            let Some((value, count, id)) = samples[i] else {
                continue;
            };
            if bin[i].0 - bin[i - n].0 != n as i64 {
                continue;
            }
            let Some(previous) = samples[i - n..i]
                .iter()
                .map(|x| x.map(|v| v.0))
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            let base = baseline(&previous);
            let floor = match metric {
                "http_pct" => cfg.error_threshold_pct,
                "latency_ms" => (base.median * 0.25).max(1.),
                _ => cfg.min_requests.max(2) as f64,
            };
            // Compare the current and next bins to the same earlier baseline.
            // Never treat missing bins or insufficient samples as zero.
            let threshold =
                (base.mean + 3. * base.stddev).max(base.median + (4.4478 * base.mad).max(floor));
            let flagged = value >= threshold;
            let mut evidence = vec![samples[i - 1].unwrap().2, id];
            let next = samples
                .get(i + 1)
                .copied()
                .flatten()
                .filter(|s| bin[i + 1].0 == bin[i].0 + 1 && s.0 >= threshold);
            let change_point = flagged && next.is_some() && last_flag != Some(i - 1);
            if let Some((_, _, next_id)) = next.filter(|_| change_point) {
                evidence.push(next_id);
            }
            let signal = Signal {
                service: service(first),
                format: &first.format,
                metric,
                start: Time::from_timestamp(bin[i].0 * window, 0),
                value,
                samples: count,
                baseline: base,
                history: previous,
                threshold,
                change_point,
                evidence,
            };
            if flagged {
                last_flag = Some(i);
                out.push(signal);
                emitted = true;
            } else {
                latest = Some(signal);
            }
        }
        if !emitted {
            out.extend(latest);
        }
    }
}

#[derive(Serialize)]
struct Gap<'a> {
    service: &'a str,
    source: &'a str,
    format: &'a str,
    from: Time,
    until: Time,
    gap_ms: i64,
    cadence_ms: f64,
    open: bool,
    evidence: [u64; 2],
}

fn gaps<'a>(rows: &[(Time, &'a Event)], last: (Time, &Event), out: &mut Vec<Gap<'a>>) {
    let intervals: Vec<_> = rows
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).num_milliseconds())
        .filter(|x| *x > 0)
        .map(|x| x as f64)
        .collect();
    if intervals.len() < 4 {
        return;
    }
    let cadence_ms = median(intervals);
    for (i, &(from, e)) in rows.iter().enumerate() {
        let pair = rows.get(i + 1);
        let &(until, next) = pair.unwrap_or(&last);
        let gap_ms = (until - from).num_milliseconds();
        if gap_ms as f64 >= (5. * cadence_ms).max(1000.) {
            out.push(Gap {
                service: service(e),
                source: &e.source,
                format: &e.format,
                from,
                until,
                gap_ms,
                cadence_ms,
                open: pair.is_none(),
                evidence: [e.id, next.id],
            });
        }
    }
}

#[derive(Serialize)]
struct Offset<'a> {
    reference: &'a str,
    source: &'a str,
    field: &'static str,
    matches: usize,
    median_ms: f64,
    mad_ms: f64,
    evidence: Vec<[u64; 2]>,
}

fn clocks<'a>(rows: &[(Time, &'a Event)]) -> Vec<Offset<'a>> {
    let mut ids: Map<_, Map<_, _>> = Map::new();
    for &(t, e) in rows {
        if !valid_id(&e.source) {
            continue;
        }
        let key = if valid_id(&e.trace_id) {
            ("trace_id", &e.trace_id)
        } else if valid_id(&e.request_id) {
            ("request_id", &e.request_id)
        } else {
            continue;
        };
        ids.entry(key)
            .or_default()
            .entry(e.source.as_str())
            .or_insert((t, e.id));
    }
    let mut pairs: Map<_, Vec<_>> = Map::new();
    for ((field, _), group) in ids {
        // Compare each source to one reference to avoid all-pairs blowup.
        let mut entries = group.into_iter();
        let Some((reference, (anchor, id))) = entries.next() else {
            continue;
        };
        for (source, (t, event_id)) in entries {
            pairs
                .entry((reference, source, field))
                .or_default()
                .push(((t - anchor).num_milliseconds() as f64, [id, event_id]));
        }
    }
    let mut result = vec![];
    for ((reference, source, field), samples) in pairs {
        if samples.len() < 3 {
            continue;
        }
        let center = median(samples.iter().map(|x| x.0).collect());
        let mad = median(samples.iter().map(|x| (x.0 - center).abs()).collect());
        result.push(Offset {
            reference,
            source,
            field,
            matches: samples.len(),
            median_ms: center,
            mad_ms: mad,
            evidence: samples.iter().take(3).map(|x| x.1).collect(),
        });
    }
    result.sort_by_key(|x| Reverse(x.matches));
    result
}

pub(super) fn analyze(events: &[&Event], cfg: &AnalysisConfig, area: &mut Value) {
    let rows: Vec<_> = events
        .iter()
        .filter_map(|&e| e.utc.map(|t| (t, e)))
        .collect();
    let mut streams: Map<_, Vec<_>> = Map::new();
    let mut sources: Map<_, Vec<_>> = Map::new();
    for &(t, e) in &rows {
        let name = service(e);
        if valid_id(name) {
            streams.entry((name, &e.format)).or_default().push((t, e));
        }
        sources
            .entry((&e.source, name, &e.format))
            .or_default()
            .push((t, e));
    }
    let mut points = vec![];
    for stream in streams.values() {
        signals(stream, cfg, &mut points);
    }
    points.sort_by_key(|p| Reverse((p.change_point, p.value >= p.threshold, p.start)));
    let mut breaks = vec![];
    if let Some(&last) = rows.last() {
        for stream in sources.values() {
            gaps(stream, last, &mut breaks);
        }
    }
    breaks.sort_by_key(|b| Reverse(b.gap_ms));
    let mut offsets = clocks(&rows);
    area["timing_totals"] =
        json!({"signals":points.len(),"gaps":breaks.len(),"offsets":offsets.len()});
    points.truncate(LIMIT);
    breaks.truncate(LIMIT);
    offsets.truncate(LIMIT);
    area["signals"] = json!(points);
    area["gaps"] = json!(breaks);
    area["offsets"] = json!(offsets);
}
