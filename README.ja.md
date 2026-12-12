# incidentrail

複数のログと手動記録を UTC で統合し、障害対応の時系列と報告書の下書きを作る Rust 製 CLI です。生成した HTML は単独で開けます。解析と閲覧には認証情報、ネットワーク、Web サーバー、生成 AI は不要です。

[English](README.md) · [CLI と設定](docs/cli.md) · [ログの取得方法](docs/formats.md) · [レポート操作](docs/dashboard.md) · [未実装と計画](BACKLOG.md)

![架空の ECS 障害を解析した画面](docs/dashboard.png)

## Windows で試す

下記の[ビルド手順](#ソースからビルド)で Rust とリンカーを用意し、プロジェクトのルートで PowerShell から以下を実行します。出力先がある場合は別名を指定します。

```powershell
cargo build --release --locked
.\target\release\incidentrail.exe sample
.\target\release\incidentrail.exe inspect sample/logs
.\target\release\incidentrail.exe validate sample/logs
.\target\release\incidentrail.exe analyze sample/logs --config sample/report.toml --format html,markdown,json,csv,svg --output report --review
.\target\release\incidentrail.exe timeline sample/logs --timezone Asia/Tokyo --errors --service ALB
```

`report.html` の ALB レーンでホイールを回し、エラーのみに絞って記録をクリックすると、出典や関連イベントが表示されます。注釈を残すには「注釈を保存」で別ファイルに保存します。`report.md` の原因や対策の欄は担当者が確認して記入してください。

この例では 6 ファイルから 351 件のイベントを読み、HTTP 325 件中 79 件が失敗します。復旧までの 6 分 3 秒は観測からの推定です。期間内の 25 万リクエストは SLO 試算のための仮定です。サンプルはすべて架空で、正解データは `logs` ディレクトリの外に置きます。

## どのリソースに失敗が集中したかを調べる

サンプルで `env:production service:checkout version:v2` を検索し、リソース別のレーンに切り替えます。検索を解除して 2 つの ECS タスクを比較すると、片方に失敗 79 件が集中し、もう片方は 246 件すべて成功しています。対応の根拠はサンプルに同梱した[有効期間付きの対応表](docs/resources.md)です。失敗の集中だけでは原因を断定できません。

[レポート](docs/dashboard.md)の各イベントから、[同一トレース](docs/traces.md)に含まれる ALB とアプリのログや、[デプロイ前後の失敗率](docs/versions.md)を確認できます。「構成図」では [planorama のサンプル](examples/planorama-sample.svg)を開き、手動でリソースを割り当てられます。読み込んだ構成図の名前は画面上で匿名化されません。


## 2 サービスをまたぐ注文の調査

```sh
incidentrail inventory examples/multiservice/inventory.toml -o private.toml
incidentrail analyze examples/multiservice/events --config private.toml --format html,postmortem -o orders
incidentrail analyze examples/telemetry -o signals.html
```

[演習データ](examples/multiservice/README.md)には注文 6 件を 4 か所から観測したログが含まれます。`orders.html` の「原因調査」で依存関係、異常の順序、過去との比較、類似エラー、調査候補を確認し、`orders.postmortem.md` の根拠番号から元のイベントをたどれます。[対応表](docs/inventory.md)の出力には実際の識別子が含まれるため、共有範囲に注意してください。

- [時系列指標と OpenTelemetry](docs/telemetry.md) · [原因調査](docs/investigation.md) · [障害振り返り](docs/postmortem.md)
- [保存した検索、周辺ログ、設定差分、調査セッション](docs/workspace.md)
- [ログ追尾と外部ソート](docs/streaming.md) · [独自形式と匿名化](docs/controls.md) · [Docker と各 OS の配布物](docs/distribution.md)

## 失敗が集中したタスクを探す

注文の演習で「障害診断」を開き、決済サービスのカナリア版（2 件中 2 件失敗）と安定版（4 件中 0 件失敗）を比較します。件数が少ないので信頼度は限定的です。「フロー」で各リクエストの経路をたどり、ダッシュボードで平常時と応答時間の分布を比較できます。

- [発生源候補と根拠の確認](docs/diagnosis.md)・[アカウントとリージョンの境界](docs/scopes.md)
- [サービスマップ・ウォーターフォール・リプレイ](docs/flows.md)・[ダッシュボードの編集と保存](docs/boards.md)
- [AWS・Kubernetes の入力](docs/platform.md)・[Terraform と GitHub Actions の変更履歴](docs/changes.md)・[任意の AWS 収集](docs/collect.md)
- [日英の切り替えと PDF 出力](docs/reports.md)　HTML は閲覧中にも言語を切り替えられます。CLI の PDF 出力には Chrome、Chromium または Edge を使います。
## ソースからビルド

rustup とリンカーを用意します。Windows の MSVC は Visual Studio Build Tools の C++ デスクトップ開発と Windows SDK が必要です。[GNU 版の手順](docs/cli.md)も用意しています。Linux は GCC 等、macOS は Xcode Command Line Tools が必要です。Rust 1.98.1 を指定しています。依存の初回取得時は通信が必要です。取得済みなら Cargo に `--offline` を追加できます。

```sh
git clone https://github.com/ritz-p/incidentrail.git
cd incidentrail
cargo build --release --locked
cargo run --release --locked -- sample example-data
cargo run --release --locked -- analyze example-data/logs --config example-data/report.toml --output example.html
```

## 解析前の確認

- ALB、CloudTrail、CloudWatch Logs、ECS、汎用 JSON、JSONL、CSV、時刻付きテキスト、手動記録と gzip に対応します。取得方法と追加形式の範囲は[形式一覧](docs/formats.md)を確認してください。
- 既定で匿名化します。固有名詞、未知の秘密情報や手入力した注釈が残る場合があります。共有前に HTML の埋め込みデータも確認してください。
- 詳細保持は既定で選択した入力の先頭 25,000 件までで、別途サイズ制限があります。全件の件数と、保持範囲に基づく時系列・統計・相関・SLO を区別してください。複数障害は単一期間にまとまる場合があります。
- 現段階は開発中の v0.1.0 と次期機能の一部です。ブラウザでのログ直接解析は未実装です。

[設計](docs/architecture.md) · [集計式](docs/analysis.md) · [性能実測](docs/performance.md) · [競合比較](docs/comparison.md) · [開発ガイド](CONTRIBUTING.md) · [planorama 連携](docs/planorama.md) · [進捗](PROGRESS.md) · [MIT ライセンス](LICENSE)
