# 入力形式と収集方法

incidentrail はローカルで保存済みのファイルを読みます。以下の AWS CLI コマンド名は、ログを用意する側での取得方法を示します。分析中にクラウドへの接続や認証は発生しません。AWS の実アカウントを使った検証は行っていません。形式に合わせた架空データをテストに使っています。

## 初期対応

|形式名|用意するファイル|読み取る範囲・注意点|
|---|---|---|
|`alb`|[ALB のアクセスログ](https://docs.aws.amazon.com/elasticloadbalancing/latest/application/load-balancer-access-logs.html)を S3 から取得した `.log.gz` または展開済みファイル|時刻は応答生成時刻。第9列の ELB ステータスを使い、遅延は第7列の **target_processing_time** を秒から ms に変換。負値は不明。全経路の応答時間とは異なる。URL のパス、LB、ターゲット、Trace Root、エラー理由を抽出。末尾の新フィールドは無視|
|`cloudtrail`|S3 の[証跡ログ](https://docs.aws.amazon.com/awscloudtrail/latest/userguide/cloudtrail-log-file-examples.html)の `Records`、または [aws cloudtrail lookup-events](https://docs.aws.amazon.com/cli/latest/reference/cloudtrail/lookup-events.html) の既定 JSON の `Events`|イベント名、時刻、リージョン、アカウント、先頭のリソース等。`CloudTrailEvent` が JSON 文字列なら補助情報も取得。digest、Insights の特殊形式や署名検証は対象外|
|`cloudwatch`|[aws logs filter-log-events](https://docs.aws.amazon.com/cli/latest/reference/logs/filter-log-events.html) または [get-log-events](https://docs.aws.amazon.com/cli/latest/reference/logs/get-log-events.html) の `events` 配列、[展開済みサブスクリプション](https://docs.aws.amazon.com/AmazonCloudWatch/latest/logs/SubscriptionFilters.html) の `logEvents`|Unix ミリ秒、取り込み時刻、ストリーム、本文。本文が JSON オブジェクトなら request ID 等も抽出。Base64 の自動復号は行わない|
|`text` / `cloudwatch`|[CloudWatch Logs の S3 エクスポート](https://docs.aws.amazon.com/AmazonCloudWatch/latest/logs/S3ExportTasksConsole.html)のうち 1 行が時刻と本文で始まるテキスト|ファイル名に cloudwatch がなければ text として読み、設定で明示も可能。オフセットがなければ取得側で確認したタイムゾーンを設定。エクスポート順を時刻順と仮定しない|
|`ecs`|[aws ecs describe-services](https://docs.aws.amazon.com/cli/latest/reference/ecs/describe-services.html) の JSON から `services[].events[]`|サービス ARN または名前をリソースに使う。各 `createdAt` は時差付き ISO または Unix 秒。取得時点でサービスに残っている履歴のみ。タスクの完全な状態履歴を復元する機能はない|
|`json` / `jsonl`|JSON オブジェクト、配列、または 1 行 1 オブジェクトの JSON Lines|複数行の単一 JSON は `.json`、大規模な独立レコードは `.jsonl` を推奨。配列とサービスのラッパーを JSONL に混ぜない|
|`csv`|ヘッダー付き CSV、TSV またはセミコロン区切り|時刻の列名で区切りを判定。引用符付きカンマ、引用符内の改行を受理。列数不一致や重複ヘッダーは診断に記録|
|`text`|時刻、空白、メッセージの順。先頭時刻の角括弧は任意|`service=api`、`status=502`、`request_id=a`、`trace_id=b` 等を抽出。インデントや `Caused by:` 等は直前の行の続き。時刻のない独立行は時刻不明|
|`manual`|上記の JSON、JSONL、CSV、テキストを `manual.*` または `manual-*` として保存|JSON / CSV の 1 行だけを手動扱いにする場合は `manual` に true を指定。YAML は未対応|

## 追加形式の対応範囲

- `access` は [Apache Common / Combined](https://httpd.apache.org/docs/2.4/logs.html) および [Nginx combined](https://nginx.org/en/docs/http/ngx_http_log_module.html) のアクセスログをコピーして入力。時刻、リクエスト、ステータスを取得します。独自書式は自動変換しません。
- `lambda` は [Lambda の JSON システムログ](https://docs.aws.amazon.com/lambda/latest/dg/monitoring-cloudwatchlogs-logformat.html)の `time`、`type`、`record.requestId`、`record.metrics.durationMs` を対象にします。CloudWatch のイベント本文を 1 件ずつ JSONL に保存した形式です。プレーンテキストの REPORT 行から実行統計を復元する機能はありません。
- `docker` は [json-file](https://docs.docker.com/engine/logging/drivers/json-file/) 形式の既存のエクスポートやスナップショットを使用します。デーモン管理下のファイルは直接操作しません。`stream`、`time`、`log` がある JSONL を自動判定します。
- `journal` は [journalctl -o json](https://www.freedesktop.org/software/systemd/man/latest/journalctl.html) の 1 行 1 件の UTF-8 JSON。`__REALTIME_TIMESTAMP` は[マイクロ秒](https://www.freedesktop.org/software/systemd/man/latest/systemd.journal-fields.html)として扱います。バイナリ journal や `-o export` 形式は未対応です。
- `rds`、`elasticache` は [aws rds describe-events](https://docs.aws.amazon.com/cli/latest/reference/rds/describe-events.html) と [aws elasticache describe-events](https://docs.aws.amazon.com/cli/latest/reference/elasticache/describe-events.html) の JSON です。`Events[].Date`、`Message`、`SourceIdentifier`、`SourceType` を取得。自動判定は db-、cache- で始まる型および replication-group に限ります。
- CodeDeploy、Kubernetes、GitHub Actions、Datadog、Slack、Google Cloud、Azure 等の専用形式は未対応です。対応する汎用フィールドに変換すると取り込めます。形式ごとのテストは [tests/input.rs](../tests/input.rs) にあります。

### NLB TLS 接続ログ

`nlb` は [Network Load Balancer のアクセスログ](https://docs.aws.amazon.com/elasticloadbalancing/latest/network/load-balancer-access-logs.html) 用です。S3 から保存した gzip または展開済みテキストを入力します。TLS リスナーの接続が対象です。TCP や UDP のフローログは対象に含みません。

- 空白区切りの `tls 3.0` を認識し、接続終了時刻（第 3 列）、ロードバランサー（第 4 列）、接続時間とハンドシェイク時間（第 8、9 列、ms）、TLS アラート、プロトコル、接続開始時刻、検証結果（第 23 列）を読み取ります。接続終了時刻にオフセットがないログは、取得元のタイムゾーンを確認して設定してください。旧 `tls 2.0` は同じ順序で第 22 列まであるものだけを読み、検証結果を不明とします。
- `Failed:理由` は接続エラーです。欠落したハンドシェイク時間だけで失敗を決めません。TLS 接続は HTTP リクエスト件数にも HTTP 応答時間の分布にも加えません。共有用レポートの元ログ欄は証明書サブジェクトなどを除いた抽出フィールドです。

### CloudFront W3C 標準アクセスログ

`cloudfront` は [CloudFront 標準ログ](https://docs.aws.amazon.com/AmazonCloudFront/latest/DeveloperGuide/standard-logs-reference.html) のうち、S3 に保存されたタブ区切り W3C 形式に対応します。先頭の `#Version:` と `#Fields:` を残してください。`#Fields:` は必須です。先頭 8 行に列定義がある場合に自動認識します。

- 必須列は `date`、`time`、`cs-uri-stem`、`sc-status` です。列の順序をヘッダーから読み、途中で再掲された定義も反映します。日時は仕様に従い UTC の応答終了時刻です。`cs(Host)`、`cs-method`、`x-edge-request-id`、`time-taken`（秒から ms に換算）等も利用できます。
- `sc-status=000` は応答前のクライアント切断です。時系列に残し、HTTP ステータス付きの成功・失敗件数には含めません。共有用レポートの元ログ欄ではクエリ、Cookie、Referer 等を除いた項目を表示します。リアルタイムログ、Parquet、任意の区切り記号には未対応です。

### API Gateway REST アクセスログ

`apigateway` は [REST API のアクセスログ](https://docs.aws.amazon.com/apigateway/latest/developerguide/set-up-logging.html) で、[コンテキスト変数](https://docs.aws.amazon.com/apigateway/latest/developerguide/api-gateway-variables-for-access-logging.html) を以下のキー名に割り当てた JSON を読みます。CloudWatch Logs の本文を取り出し、1 行 1 オブジェクトの JSONL で保存します。CloudWatch の `events` ラッパーごと読み込む場合は `cloudwatch` として扱い、時刻は外側のイベントに従います。

```json
{"requestId":"$context.requestId","extendedRequestId":"$context.extendedRequestId","requestTimeEpoch":"$context.requestTimeEpoch","httpMethod":"$context.httpMethod","resourcePath":"$context.resourcePath","status":"$context.status","responseLatency":"$context.responseLatency","apiId":"$context.apiId","xrayTraceId":"$context.xrayTraceId"}
```

必須項目は `requestId` または `extendedRequestId`、`httpMethod`、`resourcePath`、`status` です。時刻は `requestTimeEpoch`（Unix ms）を優先し、なければ `requestTime`（例 `01/Jan/2026:09:00:00 +0900`）を使います。時刻がなければ形式を明示して時刻不明のまま保持できます。`responseLatency` は ms です。リクエスト ID は利用者提供の値の場合があり、一致だけで原因は特定できません。実行ログ、HTTP API、WebSocket API 固有の書式は対象外です。

複数の HTTP 観測点を同時に解析すると、同じ通信が CloudFront、ALB などで複数回記録されます。利用者リクエストの母数を求めるときは、集計対象を単一の観測点に絞ってください。

## 基盤と変更履歴

[AWS と Kubernetes の対応形式](platform.md)と [Terraform と GitHub Actions の変更履歴](changes.md) を参照してください。サンプルは `examples/platform` と `examples/changes` にあります。[AWS の収集コマンド](collect.md)は CloudWatch Logs と CloudTrail が対象です。
## データ例

```json
[
  {"timestamp":"2026-01-01T00:00:00Z","service":"api","status":503,"latency_ms":90,"message":"upstream unavailable","request_id":"r-1","trace_id":"t-1","resource":"example"},
  {"timestamp":"2026-01-01 09:01:00","timezone":"Asia/Tokyo","manual":true,"kind":"recognition","message":"当番がアラートを確認"}
]
```

```csv
timestamp,kind,message,manual
2026-01-01T09:02:00+09:00,investigation_start,調査開始,true
2026-01-01T09:08:00+09:00,recovery_confirmed,エラーの消失を確認,true
```

汎用フィールドには `timestamp`、`time`、`ts`、`@timestamp` 等の時刻と、`message`、`service`、`severity`、`status`、`latency_ms`、`endpoint`、`request_id`、`trace_id`、`task_id`、`container_id`、`deployment_id`、`resource`、`account`、`region`、`error_code`、`kind` があります。すべて任意です。汎用の遅延はミリ秒です。HTTP のステータスは 100〜599 の数値を対象にします。

## 時刻とファイル単位の補正

```toml
[[files]]
suffix = "api.log.gz"
format = "text"
timezone = "Asia/Tokyo"
offset_seconds = -1
offset_ms = 250
```

この設定では、上記の末尾名に一致した入力に −750 ms を加算します。埋め込みのオフセット、レコードの timezone、ファイル設定の順に優先し、補正は UTC 変換後に加算します。ログの元時刻と補正量を両方残します。時刻のない行、タイムゾーンが不明な日時、夏時間移行で曖昧な日時や存在しない日時は `utc = null` です。

RFC 3339、ISO 8601 の秒までの基本形・拡張形、UTC、JST、±HHMM、±HH:MM、Apache 時刻、Unix 秒（小数可）を扱います。小数部は 9 桁までです。単位が指定されていない Unix 整数の桁数は符号を除き 10 桁以下を秒、11〜13 桁を ms、14〜16 桁を µs、17 桁以上を ns と解釈します。1970 年付近など桁数が曖昧な場合は、オフセット付き ISO 形式に変換してください。ナノ秒精度の小数時刻を JSON で扱う場合は文字列で保存してください。

## 制約と診断

先頭 32 KiB を調べ、構造、特徴的なフィールド、ファイル名を使ってファイル単位で判定します。確信度は規則による目安です。明示指定は 100、構造の強い一致は 90 台、名前だけなら 70 前後、未知のテキストは 10 です。誤判定時は `[[files]]` の `format` を指定してください。

UTF-8 と先頭 BOM、LF、CRLF、gzip（マジックまたは .gz、連結メンバー可）に対応します。テキスト、CSV、JSONL の 1 レコードは改行を含め最大 1 MiB、単一の JSON 文書は展開後最大 16 MiB です。上限超過は診断に記録します。特大 CSV レコードでは以後の境界が保証できないため、そのファイルを打ち切ります。文字コード不正、壊れた gzip、途中で切れた JSON は入力を修復して再実行してください。空行は無視します。

行番号は 1 始まりで、複数行 CSV やスタックトレースは先頭行、配列や AWS JSON ラッパー内はレコード順の通し番号です。JSON 配列内の元ログ表示は該当オブジェクトの再シリアライズです。共有用出力では匿名化されるため、原本の証拠保全は入力側で行ってください。

## 独自パーサーの追加

現行版の拡張は Rust ソースの変更と再ビルドで行います。事前変換で対応できる場合は、上記の JSONL として書き出すのが最も簡単です。

1. [input.rs](../src/input.rs) の `FORMATS` に形式名を追加します。たとえば自社の JSONL に `queue_event_id` と `queued_at` が常にあれば、[object.rs](../src/input/object.rs) の `signature` で両フィールドがあるときにその形式名を返します。単独では識別できない一般的なキーは、他の形式との取り違えを防ぐために組み合わせてください。
2. 既存の JSON オブジェクト形式なら `from_value` に形式固有の変換を追加します。仮に `queued_at` が Unix ミリ秒なら `event.original` に文字列表現を残し、`normalize` の単位指定を `Some(3)` にします。独自の配列ラッパーなら `Import::json` に展開処理も追加します。テキスト形式は [plain.rs](../src/input/plain.rs) で行を変換し、`detect` の自動判定と明示指定の両方で `Encoding::Plain` を選びます。
3. 変換ができない場合は診断理由を返します。理由やヒントに元の値を直接含めないでください。元ログと位置の付与・時刻補正は `Import::send` に任せ、分類、匿名化、集計は既存の後続処理に渡します。新しい機密項目を追加する場合は匿名化対象も見直します。
4. 通常、欠損、未知フィールド、不正時刻、gzip、明示指定、他形式との誤判定を [入力テスト](../tests/input.rs) に加え、`cargo test --test input` と全体テストで検証します。
