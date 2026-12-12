# AWS CLI の保存済み JSON から対応表を作る

`incidentrail inventory` は手元の JSON から ALB の宛先 IP とポートに対応する ECS タスクまたは ENI を調べ、[構成ファイル](../incidentrail.example.toml) と同じ形式の `[[resources]]` を生成します。AWS API やネットワークへのアクセスは発生しません。

```sh
incidentrail inventory private/inventory.toml --output private/bindings.toml
incidentrail analyze events --config private/bindings.toml --output exercise.html
```

入力も出力も機密情報として扱ってください。対応表には IP、アカウント、ARN、サービス名などが入ります。共有するログディレクトリの外に置き、アクセスを制限してください。コマンドは新規ファイルだけを作成し、標準出力への書き出しを拒否します。Unix の作成モードは 0600 です。成功時は件数だけを標準エラーに出力します。

## マニフェスト

`private/inventory.toml` の記入例です。JSON ファイルはこのファイルと同じディレクトリか、その下に配置します。

```toml
[[snapshots]]
target_group = "arn:aws:elasticloadbalancing:us-west-2:123456789012:targetgroup/shop/0123456789abcdef"
valid_from = "2026-01-01T12:00:00Z"
valid_to = "2026-01-01T12:05:00Z"
target_groups = "groups.json"
target_health = "shop-health.json"
network_interfaces = "enis.json"
load_balancers = "albs.json"
tasks = "tasks.json"
environment = "demo"
```

| キー | 保存した AWS CLI の応答 | 照合の根拠 |
| --- | --- | --- |
| `target_groups` | [elbv2 describe-target-groups](https://docs.aws.amazon.com/cli/latest/reference/elbv2/describe-target-groups.html) | ARN の完全一致、対象の VPC、ターゲット種別 `ip` |
| `target_health` | [elbv2 describe-target-health](https://docs.aws.amazon.com/cli/latest/reference/elbv2/describe-target-health.html) | 指定グループの `Target.Id` と `Target.Port` |
| `network_interfaces` | [ec2 describe-network-interfaces](https://docs.aws.amazon.com/cli/latest/reference/ec2/describe-network-interfaces.html) | 同一 VPC と所有アカウントのプライベート IPv4 または IPv6 |
| `load_balancers`（任意） | [elbv2 describe-load-balancers](https://docs.aws.amazon.com/cli/latest/reference/elbv2/describe-load-balancers.html) | グループが参照する ALB の ARN、アカウント、リージョン、VPC を追加検証 |
| `tasks`（任意） | [ecs describe-tasks](https://docs.aws.amazon.com/cli/latest/reference/ecs/describe-tasks.html) | ECS の ENI アタッチメントにある `networkInterfaceId`、タスク ARN、取得できた IPv4、稼働期間 |

`target_health` の応答だけでは対象グループを特定できません。取得時の対象 ARN を `target_group` に明示してください。`environment` は任意の環境ラベルです。グループや期間が異なる場合は `[[snapshots]]` を繰り返します。別アカウントやリージョン、別時点の応答を混ぜず、各 CLI の応答は投影や省略のない JSON を用意してください。

## 時間と競合

- 確認できた有効期間を RFC 3339 で指定します。開始を含み、終了を含みません。ある時点の記録だけで前後の稼働は保証できません。ECS の `startedAt` と `stoppedAt` があれば、指定期間との共通部分に絞ります。これらの値は RFC 3339 または整数の Unix 秒を受け付けます。
- `tasks` を省略すると ENI を出力します。指定時はタスクまで辿れた宛先だけを出力し、`group` が `service:` で始まるとサービス名を採用します。ヘルス状態や IP の一致だけでタスクを推定しません。
- 対応表の直前のコメントはマニフェストのスナップショット番号と各 JSON 配列の要素番号です。いずれも 1 から始まります。照合元のファイルを手元に残してください。分析時は既存の明示対応として扱います。
- 同一グループ、IP、ポートで有効期間が重なる候補や同一 VPC 内の IP の重複などはエラーです。IP が再利用された場合は古い ENI と新しい ENI を別のスナップショットに分けてください。宛先の対応先がない場合は件数を報告し、全件未対応なら出力しません。
- マニフェストは 1 MiB、各 JSON は 32 MiB、繰り返し読み込みを含む JSON 合計は 128 MiB、対応表は 10,000 件が上限です。ページ継続トークンや ECS の取得失敗を含む応答は受け付けません。
