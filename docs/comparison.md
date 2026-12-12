# 競合と名称の調査
2026-12-13 に公開資料を確認。GitHub の incidentrail in:name と cargo search incidentrail --limit 5 は該当なし。検索時点の結果であり予約・商標確認はしていない。

|プロジェクト|入力とクラウド|実行・依存|統合・相関・可視化|報告書|規模・拡張|ライセンス・保守の手掛かり|
|---|---|---|---|---|---|---|
|[PostmortemForge](https://github.com/smartsmiledev/PostmortemForge)|アプリ、メトリクス、デプロイのエクスポート|ローカル|オフセットとドリフト補正、レーンの図例|行範囲の根拠付き|3 系統、上限未確認|MIT、テストを掲載、2026-09-04|
|[incident-timeline-generator](https://github.com/bibigon14/incident-timeline-generator)|git、アラート、Prometheus 等|Go CLI、選択した信号源に接続|時刻統合、表|Markdown 雛形|入力源別、上限未確認|MIT、CI とリリース手順あり、2026-11-06|
|[logmerger](https://github.com/ptmcg/logmerger)|テキスト、gzip、CSV、JSONL 等|Python、ローカル|時刻で横並びの TUI|CSV 等、原因記述なし|日時書式追加、上限未確認|MIT、CLI 仕様公開、2025-11-15|
|[lnav](https://github.com/tstack/lnav)|JSONL、journal 等、多形式|ローカル端末|自動判別、SQL、統合表示|専用雛形未確認|形式定義、索引|BSD-2-Clause、ビルド CI、2026-12-12|
|[Offline Incident Timeline](https://github.com/JasonStys/offline-incident-timeline-pwa)|JSON、CSV|PWA、IndexedDB または Windows|相関、UTC 絞り込み、チャート|JSON、CSV|上限、索引、表示領域に比例した描画|MIT、1.1.0 の検証資料、2026-12-11|
|[incident-postmortem-generator](https://github.com/Merkuryo/incident-postmortem-generator)|YAML、ログ抜粋、対話|Claude またはローカル Ollama|LLM 要約、HTML|Markdown、HTML、JSON|Jinja2、規模未確認|MIT、参照時 1 コミット、2026-05-31|
|[Plaso](https://github.com/log2timeline/plaso)|システム上の各種証跡|Python、ローカル|フォレンジック時系列、別ツールで分析|専用雛形未確認|パーサー、ストレージ|Apache-2.0、公開ソースと文書、2026-11-25|

同名リポジトリが複数ある場合はリンク先に限定した。保守欄は公開物の有無で継続保守を保証しない。ベンチマークによる優劣は未検証。時計補正や出典付き文書、オフライン閲覧は既存例がある。incidentrail は AWS の複数のエクスポートを直接読み、時刻不明を保留し、同じ匿名化済みデータから操作可能な単一 HTML と手直し可能な報告書を作る組み合わせを重視する。

日付は GitHub REST API の pushed_at（UTC）。調査時点では全 7 件で archived=false。更新日はリリース日やサポート期限を示さない。
