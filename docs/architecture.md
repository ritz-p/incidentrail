# 設計方針 v0.1

複数のリソースを含む記録の扱いは [リソース調査](resources.md) を参照してください。

```mermaid
flowchart LR
 CLI --> Config
 CLI --> Walk[Sorted files or stdin]
 Walk --> Gzip --> Probe --> Parser
 Parser --> Record --> Time[UTC and provenance]
 Time --> Classify --> Select
 Select --> Retain[Whole-input counters and bounded details]
 Retain --> Mask[Shared redaction]
 Mask --> Sort[Stable sort and optional deduplication]
 Sort --> Analyzer[Statistics and evidence]
 Analyzer --> Exporter
 Exporter --> HTML
 Exporter --> Markdown
 Exporter --> JSON
 Exporter --> CSV
 Exporter --> SVG
 Parser --> Diagnostics --> Mask
```

ファイル探索と出力先管理は CLI に限定する。ライブラリ側は Read と構造化イベントを境界とする。拡張は入力ごとの検出・変換、共通 Event を読む解析関数、Report を読むレンダラーを独立して追加する。動的プラグインは読み込まない。将来はファイルを JS 側で選択し Web Worker から共通処理を呼べるようにする。

各レコードの時刻文字列、タイムゾーンの根拠、補正ミリ秒、ファイルと行またはレコード番号を残す。比較キーは UTC、入力順、レコード順。不明時刻は末尾に保留する。フィルターや集約による母数の変化を明示する。識別子一致と時間差、推定と手動報告を分離し、原因は人が確認する。

通常はイベント保持数を制限し、超過を黙って捨てない。大規模処理では件数、失敗数等の全件カウンターと表示用サンプルを分ける。行と構造化文書に上限を設ける。再現性のためファイル順、集計キー順と同時刻順を固定する。性能計測値は通常レポート外に置く。

匿名化は全出力形式の共通処理にする。ログ由来のテキストは HTML として解釈しない。HTML は外部資産や通信を使わず、ローカルの注釈ファイルのみ明示的に取り込む。入力は読み取り専用。
