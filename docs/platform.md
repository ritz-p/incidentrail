# ネットワーク、DB、Kubernetes、AWS Health のログを重ねる

[架空の 7 ファイル](../examples/platform/) をまとめて処理できます。コマンドはローカルのファイルだけを読みます。

```sh
cargo run --release --locked -- validate examples/platform
cargo run --release --locked -- analyze examples/platform --format html,json --output platform
```

取り込まれるのは 15 イベントです。HTTP ステータスを持つ 3 件は CloudFront から来ます。ほかに WAF の判断 2 件、VPC フロー 3 件、DB の測定点 3 件、Kubernetes のイベントとログ 3 件、AWS Health の通知 1 件があります。

通常は内容から自動判定します。形式を固定するときは、該当ファイルだけを指定して `--input-format` に以下の名前を渡してください。ファイルにアカウント、リージョン、環境が含まれない場合、確認できた値を `[[files]]` で補えます。別々の環境を同じ設定で処理しないでください。

```toml
[[files]]
suffix = "private-db.json"
format = "performance_insights"
account = "123456789012"
region = "us-west-2"
env = "production"
```

## VPC Flow Logs • `vpc_flow`

[AWS の標準フィールド](https://docs.aws.amazon.com/vpc/latest/userguide/flow-log-records.html) のバージョン 2、または 128 列までの空白区切りヘッダー付き出力に対応します。独自の列順を使う場合、先頭行には少なくとも `interface-id start end action log-status` を含めてください。

- タイムラインの位置は開始時刻です。メタデータの `start` と `end` は元の Unix 秒です。ポート、プロトコル番号、パケット数、バイト数などは存在する場合だけ値が入ります。
- `flow_accept` と `flow_reject` は ACCEPT と REJECT の観測記録です。ENI、送信元と宛先の IP、VPC、サブネット、インスタンスの記録から該当リソースをたどれます。REJECT だけで拒否した設定を特定できません。
- `flow_nodata` は NODATA、`flow_skipped` は SKIPDATA です。欠測したカウンターをゼロに置き換えません。

## AWS WAF • `waf`

[WAF ログ](https://docs.aws.amazon.com/waf/latest/developerguide/logging-fields.html) の JSON または JSON Lines を読み、最終アクションを `waf_allow`、`waf_block`、`waf_captcha`、`waf_challenge` に分類します。Web ACL、終了ルール、保護対象、リクエスト ID を確認できます。グローバル ACL から処理リージョンは推定しません。

レスポンスコードが明記されていれば `metadata.response_code` に保持します。WAF の判断だけから返されたステータスや HTTP リクエスト件数は補いません。クエリ、ヘッダー、本文は取り込み対象外です。

## CloudFront • `cloudfront`

[標準ログ](https://docs.aws.amazon.com/AmazonCloudFront/latest/DeveloperGuide/standard-logs-reference.html) のタブ区切り W3C 出力で、`#Fields:` にある列名を参照します。エッジ拠点は `cloudfront_edge` リソースです。詳細結果、レスポンス結果、最終結果の順に、認識できる明示的な分類を使います。

| 記録例 | 種別 |
| --- | --- |
| `ClientGeoBlocked`、`InvalidRequestBlocked` | `edge_block` |
| `LambdaExecutionError`、`CapacityExceeded` | `edge_error` |
| `OriginReadError`、`OriginConnectError` | `origin_error` |

一般的な 403 から WAF ブロックを断定したり、502 だけで障害箇所を推測したりしません。応答前の切断を示す 000 は HTTP 分母から外します。

## RDS Performance Insights • `performance_insights`

[GetResourceMetrics の JSON](https://docs.aws.amazon.com/cli/latest/reference/pi/get-resource-metrics.html) で、`Identifier` と `MetricList` を含む応答を読みます。対象は `db.load.avg` と `db.sampledload.avg` です。1 測定点につき 1 件の `metric` イベントになります。

「時系列指標」で DB ごとの平均アクティブセッション数（AAS）を確認できます。総負荷と `db.wait_event.name` または `db.wait_event.type` ごとの内訳は別系列です。総負荷に内訳を加算しないでください。SQL 文やユーザー名はラベルに含めません。未対応の系列や不完全なページは診断に残します。DB の内部 ID と表示名は区別します。

## Kubernetes • `kubernetes`

[Event](https://kubernetes.io/docs/reference/kubernetes-api/core/event-v1/) の `involvedObject` と `regarding`、EventList、List、`kubernetes` オブジェクト付き構造化ログを扱います。

- 反復イベントは最後に観測した時刻の 1 件として表示し、`metadata.count` に回数を保持します。FailedScheduling、BackOff、Unhealthy などの Warning はエラーとして示します。
- 構造化ログには `kubernetes.cluster_name`、`namespace_name`、`pod_name`、`pod_id`、`host`、`deployment_name`、`container_name` を指定できます。ログ本文は `log` または `message` です。
- 名前空間内のオブジェクトはクラスタと名前空間を含むキーで識別します。Pod の UID も利用し、世代不明の記録とは分けます。Deployment は明示された情報のみを使い、Pod 名の接尾辞から推測しません。複数クラスタを比較する場合はクラスタを指定してください。省略すると同一スコープ内の同名オブジェクトを区別できません。

## AWS Health • `aws_health`

[EventBridge の AWS Health 通知](https://docs.aws.amazon.com/health/latest/ug/aws-health-events-eventbridge-schema.html) と [DescribeEvents の JSON](https://docs.aws.amazon.com/cli/latest/reference/health/describe-events.html) に対応します。通知の受信時刻と対象事象の開始時刻を区別し、タイムラインには開始時刻を使います。EventBridge では `detail.affectedAccount` と `detail.eventRegion` を参照します。管理アカウントの受信情報を対象情報として流用しません。

`ACCOUNT_SPECIFIC` で開始と終了がわかる事象について、保持された AWS 記録から同一アカウント、リージョン、対象サービスで、開始以上かつ終了未満の候補を検索します。環境を指定した場合は環境も一致させます。対象エンティティが明記されているときは、いずれかの対象リソースとの一致も必要です。公開通知、期間未確定、スコープ不明の通知は自動照合しません。

JSON 出力の該当イベントで `metadata.candidate_ids` と `metadata.match_basis` を確認してください。事象ごとに同一スコープの先頭 2,048 件まで検索し、候補を最大 20 件返します。打ち切った場合は `metadata.candidates_truncated` が true になります。サンプルでは開始時刻の RDS 測定点 2 件だけが対象で、終了時刻ちょうどの測定点は対象外です。候補との時間的な重なりだけでは障害原因を判定できません。

## プライバシーと出典

新しい形式の `raw` は分析対象の項目を選んで再構成した記録です。完全な元データは手元のファイルで確認してください。複数系列を含む JSON のレコード番号は展開順です。ログ本文やパスには機密の文字列が含まれる場合があります。共有前に内容を確認し、必要な値を追加マスクしてください。
