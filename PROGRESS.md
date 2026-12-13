# incidentrail
2026-12-13 設計開始。競合の公開 README、GitHub 名称検索、cargo search、AWS 公式の ALB、CloudTrail、CloudWatch Logs、ECS 形式を確認。docs/architecture.md に設計図を保存。優先は v0.1.0。

## 2026-12-13 障害診断・基盤ログ・画面と出力（Issue #51〜#76）

- [障害診断](docs/diagnosis.md)で発生源候補と経路を区別し、影響範囲、リクエスト単位の集計、変化点、障害グループ、欠損、時刻差、信頼度を確認できます。注文の演習で payments の少数例が先頭に出ることを確認しました。実障害での精度は未評価です。
- [基盤](docs/platform.md)と[変更履歴](docs/changes.md)は保存ファイルで検証しました。[収集](docs/collect.md)は模擬 AWS CLI で確認し、実アカウントには接続していません。
- Windows x64 GNU で fmt、Clippy、通常テスト 86 件、文書テスト 1 件、Wasm ライブラリ check を実行。リリース構成で 10 万行テスト 1.35 秒、stages の 25,000 行で正規化 187 ms、関連付け込み統計 496 ms（各 1 回）。
- 架空の 20 シナリオを再生成して検証。Edge の 1440×1080、390×840 と追加 6 レポートで操作を確認し、注文演習の[日英 PDF](docs/reports.md) を各 2 ページ確認しました。
## 2026-12-13 調査・データ取り込み・配布（Issue #22〜#42）

- [調査手順](README.ja.md)に 2 サービスの演習、時系列データ、原因調査、調査ノート、ポストモーテム、ストリーム処理、独自形式、配布の各ガイドを掲載しました。
- Windows x64 GNU で fmt、Clippy、ビルド、通常テスト 61 件、文書テスト 1 件、Wasm ライブラリ check を実行。リリース構成の 10 万行テストは 0.75 秒、stages の 25,000 行で関連付け込み統計は 128 ms（各 1 回）。sort は 2,000 行ごとの分割で 10 万行を出力しました。識別子辞書はデータの種類数に応じて増えます。
- 20 シナリオの再生成と Windows Edge の表示・操作検証、2 サービス演習の 26 件・12 転送・3 タスク・6 トレースを検証。01 の SHA-256 は `CDA46BCE985CD0D9A63FCCA8AE91E9721A658A0CE94122E9C9E32DB393877814`。非 root の Docker コンテナでネットワークを無効化し、時系列のサンプル 8 件を検証しました。
- 実環境での精度は未評価です。原因候補のスコアは確率ではありません。署名やパッケージレジストリへの公開は含みません。リリースはタグ作成時の下書きまでです。
## 2026-12-13 リソース別の調査機能（Issue #1〜#10）

- [リソースと対応表](docs/resources.md)、[属性検索とレーン](docs/dashboard.md)、[トレース](docs/traces.md)、[デプロイ前後の比較](docs/versions.md)、[planorama の構成図](docs/planorama.md)を追加。構成図は利用者が選んだ SVG の情報から再描画します。planorama 本体への変更はありません。
- Windows x64 GNU、オフラインで fmt、Clippy（警告をエラー扱い）、debug と release ビルド、通常テスト 44 件、ドキュメントテスト 1 件、Wasm ライブラリの check に成功。別枠で 10 万行テスト 0.84 秒、stages の 25,000 行で正規化を含む解析 115 ms、関連付けを含む統計 116 ms。いずれも単発測定です。
- 架空の 20 シナリオを再生成。01 の 351 件では 2 タスクの HTTP 失敗数が 79/79 と 0/246 になり、同じ Trace ID の ALB と Checkout が 1 組あります。Edge で 1440 × 1080 と 390 × 840 の表示・操作を検証。HTML の SHA-256 は `7DE63B354B70FAF50219B4F3A766B422014FE0ED7A6BE39813B1B2E14736E5F3`。
- 実環境での照合は未検証です。構成図のノード対応は手動で全期間固定です。ログに識別子がなく、有効な対応表もない場合は転送先のタスクを推測しません。相関や失敗の偏りだけで原因は確定できません。

## 2026-12-13 初期ローカル版の到達点（上記変更前）

[GitHub リポジトリ](https://github.com/ritz-p/incidentrail)。実行ファイルやデモ一覧は Git 管理外です。再生成は空の出力先で `scripts/scenarios.ps1`、続いて `scripts/gallery-index.ps1` を実行します。原本を上書きしないため、出力には未使用の名前が必要です。

- v0.1.0 の CLI、ライブラリ、形式判定、補正、匿名化、統計、5 出力形式、ダッシュボード、サンプル、ドキュメントと CI 定義を保存。実装範囲は README.ja.md と docs/formats.md を参照。
- 次期機能の一部も実装。フィルター、手動イベント、注釈ファイル、相関、異常候補、SLO と追加の AWS 系パーサーがあります。ブラウザ単体の取り込み、planorama の描画、複数障害の自動分離は未実装です。
- D ドライブ上の Windows x64 GNU 版で cargo fmt --all -- --check、cargo build --locked、cargo clippy --locked --all-targets -- -D warnings、cargo test --locked（通常 30 件、文書 1 件）、release ビルドが成功。別枠で 10 万行テスト、1,000〜1 億行の計測を実施。[測定値](docs/performance.md) の件数上限に注意してください。
- 架空の 20 シナリオすべてで時系列、サービス、HTTP ステータスと統計、HTTP エラー率とレイテンシ異常の出現を検証。回答ファイルは解析対象外。実際のクラウドでの照合は行っていません。
- README の Windows と Cargo 双方の手順を確認。シナリオ 01 の HTML SHA-256 は `F95988578AD6EA984EAD5A97DBB6306C61E7D056DB4A2E851FF7A488A1918371`。Edge ローカルファイルで 1440 × 1080 と 390 × 840 の操作チェックを実施。docs/dashboard.png は実際の出力画面です。
- `cargo check --target wasm32-unknown-unknown --lib --locked --offline` 成功。実行・JS 接続は未確認。Linux、macOS、GitHub Actions、カバレッジ、Mutation testing、cargo-deny は未検証。

## 再開方法

環境構築は [CLI ガイド](docs/cli.md)、検証は [CONTRIBUTING.md](CONTRIBUTING.md)、今後の作業は [BACKLOG.md](BACKLOG.md) を参照してください。
