# Resource investigation

`stats.resource_stats` groups retained observations by resource key. HTTP error rate uses 4xx and 5xx over all HTTP observations. P95 uses nearest rank on available duration measurements. At least `analysis.min_requests` samples per metric are required for a decision. Rate ≥ `error_threshold_pct` or P95 > `latency_limit_ms` flags a candidate. Rows include reason codes and up to three example event IDs. `unknown` indicates insufficient samples, `observed` means no tested threshold was exceeded. Neither state proves health. One event can be associated with a load balancer, group, target and task. Never sum across rows to derive total traffic or infer the root cause.

## 対応表

`sample` のシナリオ 01 は架空の対応表を report.toml に含みます。`analyze sample/logs --config sample/report.toml` で利用できます。次の例の期間は補正後 UTC で開始を含み終了を含みません。

```toml
[[files]]
suffix = "alb.log"
env = "production"
region = "ap-northeast-1"

[[resources]]
ip = "10.0.0.42"
port = 8080
type = "ecs_task"
id = "t2"
name = "checkout"
environment = "production"
version = "v2"
region = "ap-northeast-1"
valid_from = "2026-12-12T16:54:00Z"
valid_to = "2026-12-12T17:11:00Z"
```

`files` の env、account、region は欠落時のみ補います。`resources` は IP・ポート・id が必須で、type は ecs_task が既定です。account、region、target_group（ARN）指定時は完全一致のみ採用します。environment は既存の環境と矛盾しない場合に限り補完します。期間やスコープの省略は全期間・全対象を意味するため、IP 再利用時は必ず指定してください。`binding_status` は explicit（明示対応）、ambiguous（重複）、unknown_time、no_match、conflict を区別します。対応はユーザー提供情報であり、通信や因果関係を証明しません。対応表は共有しないでください。

ALB records include a destination (`target` with port), routing group (`target_group`) and load balancer when present. The HTTP result is the load balancer response. `metadata.target_status` records the upstream response, with `-` meaning unavailable. A missing response does not establish a cause. Endpoints are grouped within the target group or load balancer. ECS service events extract task and deployment mentions. [EventBridge ECS Task State Change](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/ecs_task_events.html) JSON also identifies the cluster, task, task definition and containers. A task lifecycle event alone does not prove that it handled a request.

Use `format` for the source and `tags.service` for the logical application. The normalized tag allowlist includes env, service, version, region, account, cloud, az, span_id, cluster and host. JSON tag maps, `["env:prod"]`, comma-separated `ddtags`, JSON fields, CSV columns and text `key=value` are supported. Explicit fields take priority over tag arrays within one record. Outer fields override embedded app fields. Missing environment and version remain unset. The same resource across different known environments gets distinct keys. Application labels and versions are visible by design. Use extra literal masks for private values.

One observation contributes once to the timeline and request totals. In JSON, `resource` is still the primary identifier. `resources` adds the observed and associated identifiers, with a type (`kind`), role, source of the match (`evidence`), display identifier (`id`) and report-local grouping key (`key`). The same key can appear in several roles. Keys cannot be compared between separately generated reports. Use `--resource` with an original identifier to match any role before redaction. The default export replaces identifiers with aliases. Review free text before sharing.
