# クイックスタート

[English](quickstart.md) · [简体中文](quickstart_ZH.md) · **日本語**

The Cartographer は、あなたとエージェントのための、無料・システム非依存・ローカル完結の知識グラフです。このガイドは約 10 分で終わります。最後には、インデックス済みのリポジトリ、接続済みのコーディングエージェント、CI ルール 1 つがそろいます。

## 始める前に

必要なもの：

- macOS、Linux、Windows のいずれか（x64 または ARM64）
- git
- ターミナル

ソースからビルドする場合は、Rust 1.80 以降、Node 20 以降、pnpm も必要です。

## CodeGraph をお使いでしたか？

The Cartographer は、CodeGraph の新しい名前です。手順 1 のとおりにインストールしてください。これまでの `.codegraph` フォルダー、データベース、`CODEGRAPH_…` 環境変数はそのまま使えます。フォルダー名も新しくしたいときは、コーディングツールを閉じ、`serve` を止めてから、プロジェクトの中で次を実行します。

```sh
the-cartographer migrate
```

`.codegraph/` は `.cartographer/` に、`.codegraphignore` は `.cartographerignore` に変わります。データベースに保存されたパスも同時に更新され、メモやつながりはそのまま残ります。`--home` を付けると、ホームフォルダーの `~/.codegraph` が対象になります。チームで共有しているプロジェクトでは、全員が新しいバージョンを入れてから実行してください。古いバージョンは新しいフォルダーを見つけられません。

新旧の名前の一覧と、自分で変更が必要なものは、[CodeGraph からの移行](migrating-from-codegraph.md)（英語）にあります。

## 1. The Cartographer をインストールする

**コーディングエージェントに頼む**

```text
https://github.com/y-wenbin/the-cartographer から The Cartographer をインストールして
```

![コーディングエージェントに The Cartographer のインストールを頼むと、the-cartographer setup を実行し、続く the-cartographer doctor がバージョン 0.3.0 と状態 ok を表示する様子](assets/gifs/install.gif)

自分でインストールする場合は、次のいずれかのコマンドを使います。

**macOS と Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

スクリプトは `the-cartographer` を `~/.local/bin` に置きます。このフォルダーが `PATH` にない場合は、追加する行を表示します。

**Windows（PowerShell）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**ソースからビルド**

```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

Explorer はバイナリに組み込まれます。`cargo install` の前にビルドしてください。

インストールを確認します。

```sh
the-cartographer doctor
```

`"status": "ok"` と `"embedded_ui_available": true` が表示されれば成功です。

## 2. サンプルアプリを用意する

サンプルは小さな決済ページで、API、デザイン、チケット、テストが付いています。自分のリポジトリを使う場合は、手順 3 に進んでください。

クローンしたフォルダーで次のコマンドを実行します。

```sh
cp -R fixtures/product-demo ~/cartographer-demo
cd ~/cartographer-demo
git init
git add -A
git commit -m "Start the demo"
```

## 3. インデックスを作成する

```sh
the-cartographer index
```

コーディングエージェントを接続済みなら、自分の言葉で頼むこともできます。

![コーディングエージェントに知識グラフの作成を頼むと、the-cartographer index を実行してから Explorer を起動し、Start ページ、Ring マップの順に表示される様子](assets/gifs/quickstart.gif)

The Cartographer が書き込むデータベースは `.cartographer/graph.db` の 1 つだけです。git の無視対象にも登録するので、誤ってコミットすることはありません。

ファイルを変更しても、インデックスを作り直す必要はありません。質問のたびに、変更されたファイルを先に読み取ります。

## 4. 見てまわる

```sh
the-cartographer serve
```

<http://127.0.0.1:7420> を開くと、何を知りたいかを聞かれます。次の操作を試します。

1. **What does this feature do?** の **Choose where it starts** を選ぶ。
2. `pay` と入力し、**Pay Now** を選ぶ。**Flow** が開きます。
3. 再生ボタンを押す。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="Flow ビューが Pay Now からデータベースまでをたどる">
</picture>

ボタンから `orders` テーブルまでの各ステップが表示されます。サーバーを止めるには、ターミナルで <kbd>Ctrl C</kbd> を押します。

## 5. ターミナルで質問する

```sh
the-cartographer locate "Pay Now"
the-cartographer trace-ux "Pay Now"
the-cartographer impact saveOrderRecord
the-cartographer context saveOrderRecord
```

<table>
<tr>
<th width="400" align="left">コマンド</th>
<th width="800" align="left">わかること</th>
</tr>
<tr>
<td><code>locate</code></td>
<td>どこにあるか</td>
</tr>
<tr>
<td><code>trace-ux</code></td>
<td>クリックのあと何が起きるか</td>
</tr>
<tr>
<td><code>impact</code></td>
<td>変更が何に影響するか</td>
</tr>
<tr>
<td><code>context</code></td>
<td>編集の前に何を読むべきか</td>
</tr>
</table>

どのコマンドも JSON を出力します。`--compact` を付けると 1 行になります。

`impact` の結果にある `status` を見てください。ここでは `partial` です。既定の深さ 3 より先にもコードがあるためです。`--depth 6` を付けてもう一度実行すると、すべて表示されます。

## 6. コーディングエージェントを接続する

使っているツールを選びます。

<table>
<tr>
<th width="400" align="left">ツール</th>
<th width="800" align="left">コマンド</th>
</tr>
<tr>
<td>Claude Code</td>
<td><code>claude mcp add --scope user the-cartographer -- the-cartographer mcp</code></td>
</tr>
<tr>
<td>Codex</td>
<td><code>codex mcp add the-cartographer -- the-cartographer mcp</code></td>
</tr>
<tr>
<td>Cursor</td>
<td><code>the-cartographer setup --harness cursor --scope project</code></td>
</tr>
<tr>
<td>VS Code / Copilot</td>
<td><code>the-cartographer setup --harness vscode --scope global</code></td>
</tr>
<tr>
<td>OpenCode</td>
<td><code>the-cartographer setup --harness opencode --scope global</code></td>
</tr>
<tr>
<td>Antigravity</td>
<td><code>the-cartographer setup --harness antigravity --scope global</code></td>
</tr>
<tr>
<td>DeepSeek Harness</td>
<td><code>the-cartographer setup --harness deepseek-harness --scope project</code></td>
</tr>
<tr>
<td>その他の MCP ツール</td>
<td><code>the-cartographer setup --harness generic-mcp --scope project</code></td>
</tr>
</table>

`setup` は既存の設定を残します。`--dry-run` を付けると、変更するファイルを先に確認できます。

エージェントを再起動し、次のプロンプトを貼り付けます。

```text
The Cartographer を使ってください。saveOrderRecord を変更したいです。
まずコンテキストと影響範囲を取得してください。
そのうえで、何が壊れる可能性があり、どの画面を確認すべきか教えてください。
```

## 7. 最初のルールを追加する

`.cartographer/policy.yaml` を作成します。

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
the-cartographer check
```

`"passed": true` と終了コード 0 が返ります。`web` フォルダーに SQL を直接書くと、チェックは失敗し、その経路を表示します。プルリクエストごとに実行する方法は、[許可していない依存を止める](use-cases.md#5-block-a-dependency-that-you-do-not-allow)（英語）にあります。

## 次に読むもの

- [ユースケース](use-cases.md)（英語）：8 つの実例
- [Explorer](explorer.md)（英語）：各ビューとショートカット
- [設定](configuration.md)（英語）：自分の機能、チケット、デザイン
- [トラブルシューティング](troubleshooting.md)（英語）：困ったとき
