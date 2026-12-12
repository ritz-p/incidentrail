# 演習 • checkout と payments の障害を切り分ける

架空の注文システムです。外部の ALB が checkout に、内部の ALB が payments にリクエストを振り分けます。payments は安定版とカナリア版の 2 タスクで動作します。2 つの ALB がほぼ同時にエラーを記録した場合に、影響を受けた利用者のリクエストと、問題が集中したタスクを調べてください。

## 実行方法

リポジトリのルートで、新しい出力先を指定します。ログの入力には `events` だけを使います。`snapshots` は [inventory コマンド](../../docs/inventory.md) で使う AWS CLI の応答例です。

```sh
cargo run --release --locked -- inventory examples/multiservice/inventory.toml --output exercise-bindings.toml
cargo run --release --locked -- analyze examples/multiservice/events --config exercise-bindings.toml --output exercise.html
```

1. 2 つの ALB で失敗したリクエストを trace ID で突き合わせます。外部と内部で返されたステータスは同じでしょうか。
2. `payments` のアプリログに絞り、バージョンごとに失敗率と母数を比較します。障害中に正常だったタスクはどれでしょうか。
3. 変更履歴とログを並べ、どの時点でエラーを観測できたか、復旧と判断するには何が不足しているかを確認します。

<details>
<summary>検証用の期待値</summary>

UTC 12:02 にカナリア配信を開始し、12:03 と 12:05 に payments 2.0 が 503、同じ trace の checkout が 502 を返します。payments 1.9 は途中の 12:04 を含む 4 件とも成功し、2.0 は 2 件中 2 件で失敗します。12:06 のロールバック後、12:07 に成功を 1 件観測します。根本原因や完全復旧の断定には追加の証拠が必要です。

全 26 イベントのうち 2 件は変更記録です。残りは 6 件の注文を各 4 箇所で観測した記録です。失敗した 2 注文について 8 件のエラー記録があり、数え方で母数が異なります。ALB の全 12 件が対応表で ECS タスクに結び付きます。ターゲットヘルスの取得時点ではいずれも healthy です。

Windows ではビルド後に以下の検証を実行できます。結果は指定した新規ディレクトリに残ります。

```powershell
./examples/multiservice/verify.ps1 -Binary ./target/release/incidentrail.exe -Destination ./work/multiservice-check
```

</details>
