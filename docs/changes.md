# 変更履歴

`incidentrail analyze examples/changes -o changes.html` を実行します。変更履歴タブから、対象のサービスで直前・直後に観測したエラーの元ログに移動できます。両側の窓は 5 分で、開始を含み終了を含みません。環境、リージョン、アカウント、対象サービスが一致する記録だけを数えます。空欄どうしは一致します。変更の成功と障害発生の因果関係は確定できません。

- [Terraform plan JSON](https://developer.hashicorp.com/terraform/internals/json-format) の `resource_changes` を読みます。計画時刻のイベントは変更実績に含めません。適用を確認できた場合に限り [例](../examples/changes/plan.json) のラッパーに `applied_at` を RFC 3339 形式で追加してください。各リソースの変更種別と差のある最上位フィールド名を保持し、変更前後の値・変数は出力しません。read と no-op は対象外です。
- [GitHub Actions の実行履歴](https://docs.github.com/en/rest/actions/workflow-runs) の `workflow_runs` または単一の実行 JSON に対応します。[例](../examples/changes/actions.json) のように同じリポジトリのコミット詳細を `commits` に入れると完全一致の SHA でファイル名を照合します。複数一致ならファイルを採用しません。PR は実行に付属する番号を使い、パッチ本文は破棄します。`deployment_workflows` に列挙したワークフローのみデプロイとして扱います。完了には更新時刻を使用します。上書きされた実行履歴や取得していないファイルは復元できません。

通常の AWS 解析と同様に外部通信しません。既定では識別子やホスト名に似たファイル名に別名が付く場合があります。リポジトリ・コミット情報などの共有範囲に注意してください。
