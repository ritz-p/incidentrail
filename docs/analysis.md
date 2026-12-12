# Reading the analysis

Statistics use the retained, filtered events. Limit the analysis to a service and a single suspected incident before interpreting duration or estimating an SLO. The program does not fetch a baseline, reconcile copies of the same request recorded by different layers, or check that all sources were available throughout the interval. Choose one measurement point for request SLOs. An observation is one record with an HTTP status. A repeated request ID is a correlation clue and does not itself reduce counts.

## Configuration

Defaults for the analysis section follow. The period overrides are optional.

```toml
[analysis]
slo_type = "requests"
target_pct = 99.9
latency_limit_ms = 500.0
# period_requests = 1000000
# period_seconds = 2592000
error_threshold_pct = 5.0
min_requests = 5
proximity_seconds = 60
window_seconds = 300
moving_windows = 5
```

## Counts and estimates

* HTTP codes 100–399 count as non-failed and 400–599 as failed. The error rate is 100 × failed / requests. The affected request count is the count of failed observations. This convention includes 4xx responses and counts any recorded 1xx response. Select relevant access logs and check for intermediate responses before quoting the result.
* Error event counts also include critical/error severity, application errors, timeouts, connection errors, failed deployments and failed health checks. Breakdowns omit absent service, resource or endpoint fields. Error ranking groups by error code when present, otherwise category. A retry can produce several records.
* Latency statistics use all finite nonnegative duration observations in milliseconds. Percentiles use nearest rank, i.e. element ceil(n × p / 100) in one-based ascending order. Missing durations do not contribute. Unknown timestamps remain in totals and ID-based correlations but do not contribute to temporal metrics.
* A possible incident starts at the earliest timed error event excluding 4xx responses. A second error or an explicit alert, recognition or recovery marker is required. The estimated end is the earliest health recovery, alert resolution or recovery confirmation at or after the last such error. A lone successful request cannot end the incident. Concurrent incidents can merge into one estimate. A marker from another service can affect the estimate.
* Detection, recognition and response use the first alert, recognition and response_start respectively. Confirmation uses the first recovery_confirmed marker at or after the last error. All delays are from estimated onset. Negative delays and insufficient evidence produce null. The evidence object maps each time to its event ID. Durations refer to one incident. There is no cross-incident MTTD or MTTR.
* The baseline covers timed requests strictly before onset. The comparison interval runs from onset through estimated recovery, or through the available logs when the end is unknown. Each of the first 512 timed changes has before and after counts over [t−window,t) and [t,t+window) for all selected services. Check changes_total to spot a truncated list.

## Classification and correlation

Explicit kind values are retained. Built-in rules first examine AWS actions and ECS event wording, then status codes and English or Japanese message terms. They are heuristics. A deployment rollback decision may be mentioned without execution. Prefer explicit labels for manual records.

|Group|Kinds|
|---|---|
|Requests and application|request, http_error, app_error, timeout, connection_error|
|Change|deploy_start, deploy_end, deploy_failed, rollback, resource_start, resource_stop, scaling, config_change|
|Availability|health_failed, health_recovered, alert, alert_resolved|
|Response|recognition, investigation_start, response_start, recovery_confirmed, manual, other|

Links connect consecutive occurrences of matching request, trace, deployment, task or container IDs, or a matching resource ARN. A confirmed link confirms only the shared value. Inferred links use a nearby resource name match with equal service, account and region fields (which can be missing), or a prior change on the same service followed by an error. A temporal link connects adjacent records on different services if at least one is a change or error. Inferred and temporal links require a separation no greater than proximity_seconds. For a given pair only the first matching reason is retained. The first 10,000 links are exported and links_truncated indicates more candidates. An absent link means the relationship is unknown. Timing does not establish causation.

## Anomaly candidates

For a span of S integer seconds, UTC bins cover max(1, ceil(S/1440)) seconds each, aligned to the Unix epoch. RPS divides the count by this width. Initial and final bins can have partial coverage. A missing interval and actual inactivity can look identical. All flags record the observed value, comparator threshold, target interval and example evidence IDs. The first 256 flags are exported. The gap flag covers consecutive empty bins and references the observations bounding the gap.

* Fixed limits require at least min_requests observations per bin for HTTP error rate ≥ error_threshold_pct or mean latency > latency_limit_ms. The same minimum applies to repeated errors of one type and to the total error count before testing resource concentration ≥ 80%.
* A rolling comparison considers the previous moving_windows bins. A sustained baseline averaging at least min_requests observations per bin enables traffic tests (≥ 2× or ≤ 0.5× average), an error rate rise of at least five percentage points or mean latency > 2× baseline. The latter two also require min_requests current observations. Rates and latencies use observation-weighted baselines. Resource starts and health failures trigger at ≥ max(3, 2× prior mean). Resource starts are only a proxy for task churn. An unseen error type after warm-up and at least moving_windows consecutive empty bins followed by activity also produce candidates.
* Fixed thresholds are auditable but require tuning. Moving averages adapt to recent traffic and can absorb slow degradation. Standard deviation describes dispersion, while Z-scores normalize deviations and are unstable with tiny variance or heavy tails. EWMA weights recent observations and adds a smoothing parameter. Change-point techniques can detect sustained shifts but require segmentation choices and false-positive evaluation. These last four are design options only.

## SLO arithmetic

Choose requests for HTTP success, latency for the fraction of measured responses at or under latency_limit_ms, or time for estimated availability. For time, the period observed runs between the first and last timed records, assumed continuously covered, and the bad duration is the estimated incident interval. Time estimates require both incident boundaries. A quiet interval alone cannot prove uptime.

With observed volume N, observed bad units B, and target fraction T, the observed SLI is 100 × (1 − B/N). Burn rate is (B/N)/(1−T). The allowed budget is P × (1−T), where P defaults to N or comes from period_requests or period_seconds. Consumption is 100 × B / budget. Remaining units can be negative. repeat_consumed_pct doubles consumption to model one equally large recurrence within the same period. Periods shorter than observed coverage yield null budget metrics. Time estimates and overridden periods carry assumed=true. Overrides change budget calculations only. They assume zero additional bad units outside the supplied data. They do not extrapolate the measured SLI.

For example, 2 failures among 100 requests at a 99% target give a 98% observed SLI and 2× burn rate. Assuming 1,000 requests in the period allows 10 failures. The observed failures consume 20%, leaving 8 units. One recurrence would bring consumption to 40%.
