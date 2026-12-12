# incidentrail
2026-12-13 設計開始。競合の公開 README、GitHub 名称検索、cargo search、AWS 公式の ALB、CloudTrail、CloudWatch Logs、ECS 形式を確認。docs/architecture.md に設計図を保存。優先は v0.1.0。

## 2026-12-13 ローカル版の到達点

[GitHub リポジトリ](https://github.com/ritz-p/incidentrail)。実行ファイルやデモ一覧は Git 管理外です。再生成は空の出力先で `scripts/scenarios.ps1`、続いて `scripts/gallery-index.ps1` を実行します。原本を上書きしないため、出力には未使用の名前が必要です。

- v0.1.0 の CLI、ライブラリ、形式判定、補正、匿名化、統計、5 出力形式、ダッシュボード、サンプル、ドキュメントと CI 定義を保存。実装範囲は README.ja.md と docs/formats.md を参照。
- 次期機能の一部も実装。フィルター、手動イベント、注釈ファイル、相関、異常候補、SLO と追加の AWS 系パーサーがあります。ブラウザ単体の取り込み、planorama の描画、複数障害の自動分離は未実装です。
- D ドライブ上の Windows x64 GNU 版で cargo fmt --all -- --check、cargo build --locked、cargo clippy --locked --all-targets -- -D warnings、cargo test --locked（通常 30 件、文書 1 件）、release ビルドが成功。別枠で 10 万行テスト、1,000〜1 億行の計測を実施。[測定値](docs/performance.md) の件数上限に注意してください。
- 架空の 20 シナリオすべてで時系列、サービス、HTTP ステータスと統計、HTTP エラー率とレイテンシ異常の出現を検証。回答ファイルは解析対象外。実際のクラウドでの照合は行っていません。
- README の Windows と Cargo 双方の手順を確認。シナリオ 01 の HTML SHA-256 は `F95988578AD6EA984EAD5A97DBB6306C61E7D056DB4A2E851FF7A488A1918371`。Edge ローカルファイルで 1440 × 1080 と 390 × 840 の操作チェックを実施。docs/dashboard.png は実際の出力画面です。
- `cargo check --target wasm32-unknown-unknown --lib --locked --offline` 成功。実行・JS 接続は未確認。Linux、macOS、GitHub Actions、カバレッジ、Mutation testing、cargo-deny は未検証。

## 再開方法

環境構築は [CLI ガイド](docs/cli.md)、検証は [CONTRIBUTING.md](CONTRIBUTING.md)、今後の作業は [BACKLOG.md](BACKLOG.md) を参照してください。
