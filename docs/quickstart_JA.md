# クイックスタート

[English](quickstart.md) · [简体中文](quickstart_ZH.md) · **日本語**

CodeGraph は、あなたとエージェントのための、無料・システム非依存・ローカル完結の知識グラフです。このガイドは約 10 分で終わります。最後には、インデックス済みのリポジトリ、接続済みのコーディングエージェント、CI ルール 1 つがそろいます。

## 始める前に

必要なもの：

- macOS、Linux、Windows のいずれか（x64 または ARM64）
- git
- ターミナル

ソースからビルドする場合は、Rust 1.80 以降、Node 20 以降、pnpm も必要です。

## 1. CodeGraph をインストールする

**コーディングエージェントに頼む**

```text
https://github.com/y-wenbin/CodeGraph から CodeGraph をインストールして
```

![Claude Code に CodeGraph のインストールを頼む](assets/gifs/install.gif)

自分でインストールする場合は、次のいずれかのコマンドを使います。

**macOS と Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
```

スクリプトは `codegraph` を `~/.local/bin` に置きます。このフォルダーが `PATH` にない場合は、追加する行を表示します。

**Windows（PowerShell）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.ps1 | iex
```

**ソースからビルド**

```sh
git clone https://github.com/y-wenbin/CodeGraph.git
cd CodeGraph
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/codegraph-cli
```

Explorer はバイナリに組み込まれます。`cargo install` の前にビルドしてください。

インストールを確認します。

```sh
codegraph doctor
```

`"status": "ok"` と `"embedded_ui_available": true` が表示されれば成功です。

## 2. サンプルアプリを用意する

サンプルは小さな決済ページで、API、デザイン、チケット、テストが付いています。自分のリポジトリを使う場合は、手順 3 に進んでください。

CodeGraph のフォルダーで次のコマンドを実行します。

```sh
cp -R fixtures/product-demo ~/codegraph-demo
cd ~/codegraph-demo
git init
git add -A
git commit -m "Start the demo"
```

## 3. インデックスを作成する

```sh
codegraph index
```

コーディングエージェントを接続済みなら、自分の言葉で頼むこともできます。

![Claude Code に知識グラフの作成を頼み、Explorer が開くまで](assets/gifs/quickstart.gif)

CodeGraph が書き込むデータベースは `.codegraph/graph.db` の 1 つだけです。git の無視対象にも登録するので、誤ってコミットすることはありません。

ファイルを変更したら、もう一度 `codegraph index` を実行します。読み取るのは変更されたファイルだけです。

## 4. 見てまわる

```sh
codegraph serve
```

<http://127.0.0.1:7420> を開き、次の操作を試します。

1. <kbd>⌘K</kbd>（または <kbd>Ctrl K</kbd>）を押し、`pay` と入力する。
2. **Pay Now** を選ぶ。
3. <kbd>7</kbd> を押して **Flow** を開く。
4. 再生ボタンを押す。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="Flow ビューが Pay Now からデータベースまでをたどる">
</picture>

ボタンから `orders` テーブルまでの各ステップが表示されます。サーバーを止めるには、ターミナルで <kbd>Ctrl C</kbd> を押します。

## 5. ターミナルで質問する

```sh
codegraph locate "Pay Now"
codegraph trace-ux "Pay Now"
codegraph impact saveOrderRecord
codegraph context saveOrderRecord
```

| コマンド | わかること |
| --- | --- |
| `locate` | どこにあるか |
| `trace-ux` | クリックのあと何が起きるか |
| `impact` | 変更が何に影響するか |
| `context` | 編集の前に何を読むべきか |

どのコマンドも JSON を出力します。`--compact` を付けると 1 行になります。

## 6. コーディングエージェントを接続する

使っているツールを選びます。

| ツール | コマンド |
| --- | --- |
| Claude Code | `claude mcp add --scope user codegraph -- codegraph mcp` |
| Codex | `codex mcp add codegraph -- codegraph mcp` |
| Cursor | `codegraph setup --harness cursor --scope project` |
| VS Code / Copilot | `codegraph setup --harness vscode --scope global` |
| OpenCode | `codegraph setup --harness opencode --scope global` |
| Antigravity | `codegraph setup --harness antigravity --scope global` |
| DeepSeek Harness | `codegraph setup --harness deepseek-harness --scope project` |
| その他の MCP ツール | `codegraph setup --harness generic-mcp --scope project` |

`setup` は既存の設定を残します。`--dry-run` を付けると、変更するファイルを先に確認できます。

エージェントを再起動し、次のプロンプトを貼り付けます。

```text
CodeGraph を使ってください。saveOrderRecord を変更したいです。
まずコンテキストと影響範囲を取得してください。
そのうえで、何が壊れる可能性があり、どの画面を確認すべきか教えてください。
```

## 7. 最初のルールを追加する

`.codegraph/policy.yaml` を作成します。

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

チェックを実行します。

```sh
codegraph check
```

`"passed": true` と終了コード 0 が返ります。`web` フォルダーに SQL を直接書くと、チェックは失敗し、その経路を表示します。プルリクエストごとに実行する方法は、[許可していない依存を止める](use-cases.md#5-block-a-dependency-that-you-do-not-allow)（英語）にあります。

## 次に読むもの

- [ユースケース](use-cases.md)（英語）：8 つの実例
- [Explorer](explorer.md)（英語）：8 つのビューとショートカット
- [設定](configuration.md)（英語）：自分の機能、チケット、デザイン
- [トラブルシューティング](troubleshooting.md)（英語）：困ったとき
