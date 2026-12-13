# 日本語と英語の調査レポート

```sh
incidentrail inventory examples/multiservice/inventory.toml -o bindings.toml
incidentrail analyze examples/multiservice/events --config bindings.toml --format html,pdf,markdown,postmortem --language ja -o orders
incidentrail analyze examples/multiservice/events --config bindings.toml --format html,pdf,markdown,postmortem --language en -o orders-en
```

`--language ja` が既定です。HTML は表示中にも言語を切り替えられます。上部の PDF ボタンで印刷画面を開き、PDF として保存します。元のログ本文、サービス名、設定済みのタイトル、理由コードは翻訳しません。CLI の Markdown とポストモーテムは生成時の言語を使います。英語のポストモーテムはエラーと変更を時系列に抜粋します。

PDF は保持した全範囲を対象にした A4 の要約です。画面のフィルター、拡大範囲、セッションの手入力は含みません。調査対象を絞るには CLI のフィルターを使います。先頭 12 区分、上位 5 候補、代表的な観測と根拠の抜粋を表示します。欄ごとの上限は 220 文字です。元のイベント番号は同じ条件で生成した HTML と対応します。保存後にマスクと改ページを確認してください。

CLI の `--format pdf` はローカルの Chrome、Chromium または Edge をヘッドレスで起動します。自動検出されない場合は環境変数 `INCIDENTRAIL_BROWSER` に信頼する実行ファイルの絶対パスを設定してください。PDF には新しい出力ファイルが必要です。ブラウザーを含まない Docker イメージや GUI のない環境では HTML を生成し、別の端末のブラウザーから印刷できます。一時ファイルとブラウザープロファイルには専用ディレクトリを使用し、処理後に削除します。強制終了時には一時データが残ることがあります。
