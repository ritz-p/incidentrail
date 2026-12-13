# CLI と設定

## 導入

以下では実行ファイルを `incidentrail` と表記します。ビルド後、PowerShell では `.\target\release\incidentrail.exe` に読み替えてください。

標準構成では Rust 1.98.1 と OS のネイティブリンカーを用い、ルートで `cargo build --locked --release` を実行します。Windows MSVC には C++ ビルドツールと SDK が必要です。GNU 版では次の手順も使えます。

```powershell
rustup toolchain install 1.98.1-x86_64-pc-windows-gnu --profile minimal --component rustfmt,clippy
. .\scripts\windows-gnu.ps1 -ToolBin 'C:\llvm-mingw\bin'
cargo build --release --locked
```

GNU 版を使う場合は [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw/releases) の x86_64 版を展開し、上の例にあるパスを実際の展開先に置き換えてください。スクリプトはこの PowerShell セッションの Rust ツールチェーン、リンカー、検索パスを設定します。実行ファイルの配布先でのビルド環境は不要です。

## コマンド

|操作|動作|
|---|---|
|`incidentrail init [path]`|設定例を新規作成。既定は incidentrail.toml。読み込みには明示的な --config が必要|
|`incidentrail sample [path] --scenario 1`|架空ログの生成。既定は sample。1〜20 または all を指定。対象は logs 配下のみ|
|`incidentrail sample bench --rows 100000`|連番のテキストをストリーム生成。保存に十分な空き容量が必要|
|`incidentrail inspect logs`|判定形式、確信度、レコード数、診断を JSON に出力|
|`incidentrail validate logs`|全件確認。解析失敗、未解決時刻を終了コードにも反映|
|`incidentrail timeline logs`|時刻、サービス、重要度、分類、メッセージ、出典をタブ区切りで出力|
|`incidentrail summary logs`|全件カウンターと保持した記録に基づく stats を JSON で出力|
|`incidentrail analyze logs`|既定は report.html。指定した形式でレポートを新規作成|
|`incidentrail --version` / `incidentrail analyze --help`|バージョン、フラグ一覧|

```sh
incidentrail analyze logs/a.gz logs/other --format html,json,markdown,csv,svg -o outage
incidentrail analyze logs --timezone Asia/Tokyo --from "2026-12-13 01:00:00" --to "2026-12-13 03:00:00" -o window.html
incidentrail analyze logs --config incidentrail.toml --review --profile --verbose -o team.html
incidentrail analyze - --input-format jsonl -o - --format json
incidentrail timeline logs --errors --service ALB --search checkout
incidentrail summary logs --dedup --max-events 10000
```

## 調査と出力

- `--env`、`--region`、`--account` で[調査範囲](scopes.md)を絞れます。[障害診断](diagnosis.md)の母集団も変わります。
- `--language ja`（既定）または `--language en` で出力言語を選択します。`--format html,pdf` で HTML と PDF を同時に保存できます。必要なブラウザーと出力範囲は[日英のレポート](reports.md)を参照してください。
- [collect](collect.md) は AWS の収集計画を表示します。`--execute` 指定時に AWS CLI v2 で取得します。収集したファイルは未マスクです。
## フラグの意味

- 入力は複数指定可能。ディレクトリは常に再帰走査しファイルパス順。子のシンボリックリンクは辿りません。入力の `-` は標準入力です。ログ以外のファイルを同じディレクトリに置かないでください。
- `--output / -o` は 1 形式なら正確なファイル名、複数なら拡張子を置き換える共通名です。`-` は単一形式の標準出力。既存ファイルは上書きしません。`--format` は analyze 専用で html,markdown (md),postmortem,json,csv,svg。省略時は拡張子から選択します。
- `--input-format` は全入力に適用します。値は[形式一覧](formats.md)にある小文字名。`auto` で自動判定します。確信度は検出ルールの重みで統計的な確率ではありません。
- `--timezone` は表示と CLI の境界時刻用。既定 UTC。IANA 名を推奨。`--input-timezone` はタイムゾーンが無い元ログのみに使用します。`--from`、`--to` は補正後時刻の両端を含みます。時刻不明の記録は時間指定があると除外されます。
- `--service`、`--severity`、`--kind`、`--resource`、`--search`、`--errors`、`--changes`、`--deploys` は AND 条件です。キーワード検索は元レコードと本文を小文字化して比較します。照合は匿名化前です。`--title` はレポート名を上書きします。
- `--dedup` は時刻、サービス、形式、保持された raw が一致する記録を集約します。時刻不明は保持します。匿名化で異なる値が同じになる可能性があります。HTML での表示上の集約は統計に影響しません。
- `--max-events` は詳細保持の上限（既定 25,000）。先に入力順で保持し、その後で時刻整列します。別途 1 レコードあたり raw のバイト数 × 3 + 1,024 を累積して 64 MiB に制限します。プロセスの RSS の上限ではありません。診断の詳細は最初の 1,000 件です。truncated=true のときは期間やサービスを絞って再実行してください。
- `--mask` は追加の置換文字列。複数指定可。秘密をコマンド履歴に残さないため設定ファイルを推奨します。`--no-mask` は元ファイル名・機密情報を含むローカル調査専用。`--review` は一部の IP、メール、アカウント、トークン候補の件数を標準エラーに表示します。検出 0 は安全性の保証になりません。
- `--verbose / -v` はファイル別の進捗、`--profile` は計測結果。`--quiet / -q` は通常の診断・進捗・警告を抑制します。失敗終了時のメッセージは残ります。出力内容は抑制しません。
- 終了コード 0 は処理完了で部分成功を含みます。1 は入出力または設定エラー、2 は引数の構文エラー、3 は有効レコードなし、または validate の未解決時刻・解析失敗です。

## TOML

[設定例](../incidentrail.example.toml)の title、summary は表示文、timezone と input_timezone は上記と同じ意味です。mask は大文字小文字を区別するリテラルの配列です。設定ファイルの未知キーは拒否します。

```toml
[[files]]
suffix = "legacy.log"
format = "text"
timezone = "Asia/Tokyo"
offset_seconds = -2
offset_ms = 150

[[rules]]
service = "checkout"
pattern = "(?i)backend deadline"
status = 504
kind = "timeout"
severity = "error"
```

files はパス末尾が一致した先頭の設定を使います。上記は時計の進みを 1.85 秒差し引きます。明示された時差はファイルの timezone より優先します。rules は正規表現と、指定した service、status のすべてに合う先頭の分類を適用します。severity は省略できます。フィールド条件だけなら pattern = ".*" を使用してください。[analysis セクションと算出方法](analysis.md)も参照してください。

## FAQ とトラブルシューティング

**時刻が ? と表示される。** 元日時、時刻の欠落、夏時間の重複、時差を確認します。推測で補完しません。取り込み元の仕様を確認してから入力側の timezone を指定してください。

**実ファイル名を知りたい。** 同じ入力を指定して `incidentrail inspect logs --no-mask` を手元で実行します。並び順が F001、F002 に対応します。ファイルを追加・削除した場合、番号も変わります。

**文字化けや欠落がある。** validate の位置とヒントを確認します。UTF-8 以外は原本を残して変換し、巨大な JSON 配列は独立した JSONL に分割します。HTTP の層をまたぐ重複計上にも注意してください。

**共有前に何を確認するか。** 既定では IP、ARN、AWS アカウント、リソース、メール、ホスト、認証ヘッダー、Cookie、クエリ等を規則で置換します。同一実行の同一種類・同一値を同じラベルにします。URL パス、独自ヘッダー、ID、エンコード済み値、任意の本文は残ることがあります。JSON と HTML の埋め込みデータ、タイトル、CSV、注釈を必ず確認し、必要に応じて追加マスクや入力の除外を行います。注釈は別ファイルです。

[inventory](inventory.md) · [tail / sort](streaming.md) · [独自パーサー](controls.md) · [時系列データ](telemetry.md) · [ポストモーテム](postmortem.md)
