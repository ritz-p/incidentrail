# planorama との連携案

2026-12-13 の調査に基づく v0.3 以降の提案です。現時点でこの形式の入出力や構成図連携は実装していません。planorama 本体に変更はありません。

## 既存のインターフェース

[ritz-p/planorama](https://github.com/ritz-p/planorama) は Terraform plan JSON を受け取り、SVG または単一 HTML を生成します。[ブラウザ用 API](https://github.com/ritz-p/planorama/blob/main/docs/browser.md) と [Rust のインベントリ処理](https://github.com/ritz-p/planorama/blob/main/src/resource_inventory.rs) には `inspect_resources` があります。行には state、selector、元の address、resource_type、module、mode と current / deposed の件数があります。同一アドレスの各世代の生データや ARN は含みません。

[生成済み SVG 例](https://github.com/ritz-p/planorama/blob/main/examples/diagram.svg) には architecture-entities、resource-references のメタデータ、および data-architecture-id や data-terraform-address などの属性があります。[HTML ビューアー](https://github.com/ritz-p/planorama/blob/main/docs/viewer.md) は選択、状態を区別した検索、関連リソースの移動に対応します。図の表示対象が絞られている場合もあります。DOM の属性や要素 ID の生成規則を恒久的な接続仕様として使うと、表示方法の変更で対応付けが壊れます。

## 対応付け

1. 利用者が対象時点を確認した構成図に一意な `diagram_id` を割り当てます。plan は予定構成を含み、適用実績を証明しません。作成時刻と適用確認時刻を別々に残します。
2. 構成側では state、元の Terraform アドレス、mode、世代を組にします。単独 plan なら state は null を使います。名前付き state の selector は分割せず、そのまま渡します。配列添字、for_each キー、モジュール階層は保持します。current と deposed を判別できなければ候補に留めます。
3. ローカルで明示した対応表を最優先し、次にアカウント・リージョンを含む ARN の完全一致を使います。ARN は別途用意された許可済みの一覧からのみ取得します。最後に種別・アカウント・リージョン・リソース名を併用した一致を候補にします。候補が複数、時点が不整合、図の対象外の場合は自動確定しません。ECS タスクとサービスの関係も、識別子の単純な部分一致で結びません。
4. 手元の対応表には `resource`、`selector`、`generation`、`valid_from`、`valid_to` を持たせ、必要に応じてキーの失効と再利用を区別します。規則の競合とイベント未対応件数を別枠で提示します。時刻不明のイベントは期間限定の対応に自動適用しません。
5. 結果に共有用の一時的な resource_key を付けます。図とイベントに同じ一時キーだけを渡し、元の対応表を隔離します。[planorama の匿名化](https://github.com/ritz-p/planorama/blob/main/docs/anonymization.md) と incidentrail の別々の仮名を、名前が同じという理由で対応させることはできません。インベントリも元の識別情報を含むため、共有対象から除外します。

## 共通 JSON の例

架空の局所的な対応です。構成側は `resources`、ログ側は `events` と `buckets` を供給し、任意のオフライン変換器で結合します。図から生成する target は図ごとの不透明な識別子です。

```json
{
  "schema": "incidentrail.overlay/1",
  "diagram_id": "demo-v3",
  "as_of": "2026-01-01T00:00:00Z",
  "applied_at": null,
  "resources": [
    {"resource_key": "r1", "target": "node-A", "type": "aws_ecs_service"}
  ],
  "events": [
    {
      "id": "e42",
      "utc": "2026-01-01T00:00:13.405Z",
      "resource_key": "r1",
      "match": "explicit",
      "kind": "health_failed",
      "severity": "error",
      "evidence": {"source": "F002", "record": 9}
    }
  ],
  "buckets": [
    {
      "resource_key": "r1",
      "from": "2026-01-01T00:00:00Z",
      "to": "2026-01-01T00:01:00Z",
      "requests": 120,
      "failed": 6,
      "coverage": "partial"
    }
  ]
}
```

時刻は UTC の RFC 3339、期間は開始を含み終了を含まない区間です。照合の根拠は explicit、arn、name_candidate、unknown に分けます。後ろの 2 種は自動的に確定表示しません。集計と個別イベントは別系列です。母数ゼロならエラー率は不明です。欠測や部分取り込み時は coverage に明示し、欠測を成功として数えません。未対応のメジャー版、異なる diagram_id、重複 ID、壊れた参照や期間は診断して処理を止めます。生ログ、Terraform 属性値、機密の対応表を埋め込まず、文字列はテキストとして描画します。

## 画面と責務

- 構成図は既存の線種や Terraform 変更色を保持します。ログについては別の枠、バッジ、パターンを重ねます。静的依存線から障害伝播は推論しません。実際に複数箇所で観測したリクエストの情報は識別子と時刻を添え、別の表示切替を設けます。
- 再生・一時停止、1 倍 / 2 倍 / 10 倍、指定時刻移動で、選択窓の失敗率、母数、欠測状態、直近のヘルスチェックを更新します。色だけに頼らず値も表示します。選択したリソースから対応イベント、照合根拠、出典を開きます。
- 同幅の前後区間を比較し、エラーの減少と人が記録した復旧確認を区別します。複数障害の区間をまたがないか、対応するサービスと時刻を利用者が確認します。
- planorama には、描画対象ごとの一時キーを取得するバージョン付き一覧と、ローカル JSON を利用者が選ぶ任意の表示機能を提案します。incidentrail 側には対応表照合、匿名化済み交換ファイルの生成、単独での整合性検証を追加します。双方とも相手側のバイナリや API を起動時依存に加えません。

最初の結合テストでは名前が同じ別 state、世代交代、別リージョン、欠測、時計補正、図からの除外、元 ARN の漏えい、匿名化を別々に行ったファイルの混在を検証します。
