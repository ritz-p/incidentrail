# AWS の記録を収集する

`collect` は既定で計画のみを表示します。`--execute` と未使用の `.jsonl` 出力先を指定した場合に AWS CLI v2 を起動します。通常の解析、HTML、inventory から AWS への通信はありません。

```sh
incidentrail collect --log-group /demo/checkout --stream-prefix api --region us-west-2 --from 2026-01-01T00:00:00Z --to 2026-01-01T00:05:00Z
incidentrail collect --resource checkout --region us-west-2 --profile investigation --from 2026-01-01T00:00:00Z --to 2026-01-01T00:05:00Z --execute -o trail.jsonl
```

[CloudWatch Logs](https://docs.aws.amazon.com/cli/latest/reference/logs/filter-log-events.html) はロググループと任意のストリーム接頭辞、[CloudTrail](https://docs.aws.amazon.com/cli/latest/reference/cloudtrail/lookup-events.html) は ResourceName を指定します。必要な読み取り権限はそれぞれ logs:FilterLogEvents と cloudtrail:LookupEvents です。資格情報は AWS CLI 側で管理してください。時刻は開始を含み終了を含みません。CloudWatch はミリ秒、CloudTrail は秒単位です。ページ取得は AWS CLI が行い、未取得のページを検知した場合は中断します。上限は既定 1,000 件（`--max-items` で最大 10,000 件）、応答 64 MiB、1 行 1 MiB です。

出力は未マスクの原本です。アクセス制限したフォルダーに保存し、共有には解析後のレポートを確認して使ってください。別々のプロファイルを使う場合は `[[files]]` でアカウントとリージョンを設定してください。
