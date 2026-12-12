# Local telemetry

`incidentrail analyze examples/telemetry -o signals.html`

Use the metrics tab to select a measured series and inspect nearby observations. Keep scope labels consistent across sources. The graph separates labels, sources and units. Temporal proximity alone cannot identify a cause. Values are observations, without interpolation or counter resets inferred. Untimed rows remain in the event list.

- [CloudWatch](https://docs.aws.amazon.com/AmazonCloudWatch/latest/APIReference/API_MetricDataResult.html) JSON from GetMetricData and standard GetMetricStatistics statistics. Supply unique labels for separate queries. A mismatched timestamp/value array is rejected.
- [Prometheus query API](https://prometheus.io/docs/prometheus/latest/querying/api/) matrix and vector JSON, with seconds since epoch and finite numeric sample values. Native histograms and exposition text are unsupported.
- [OTLP JSON](https://opentelemetry.io/docs/specs/otlp/) resourceLogs, resourceSpans and resourceMetrics. Unix nanoseconds, scalar attributes, gauge and sum samples and available count/sum/min/max for distribution points are supported. No Protobuf, histogram buckets or collector connection. Trace and span IDs correlate logs and spans. Use `peer_service` and `parent_span_id` at top level or inside metadata in generic JSON. Avoid counting one HTTP operation at multiple observation points.

Forced input formats are `cloudwatch_metrics`, `prometheus` and `otlp`. Source locations in multi-record exports use point ordinals. Review labels before sharing. Mask sensitive business names using [custom redaction](controls.md).
