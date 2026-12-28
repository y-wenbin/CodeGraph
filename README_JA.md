<p align="center">
  <img src="docs/assets/images/the-cartographer-banner-ja.png" alt="The Cartographer：無料・システム非依存・ローカル完結の知識グラフを、あなたとエージェントに" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/the-cartographer/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/the-cartographer?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/the-cartographer/releases"><img alt="バージョン" src="https://img.shields.io/github/v/release/y-wenbin/the-cartographer?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/the-cartographer"><img alt="npm インストール数" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fthe-cartographer?style=flat&color=2a49c9&label=installs"></a>
  <img alt="MCP ツール 19 種" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 言語" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="ライセンス：MIT または Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

**表示中の言語：**

<table>
  <tr>
    <th width="150" align="center">🌐</th>
    <th width="350" align="center"><a href="README.md">English</a></th>
    <th width="350" align="center"><a href="README_ZH.md">简体中文</a></th>
    <th width="350" align="center"><strong>日本語</strong></th>
  </tr>
</table>

<p align="center">
  <img src="docs/assets/images/the-cartographer-cover.png" alt="ダークテーマとライトテーマで Ring・Web・Impact ビューを表示する Explorer" width="100%">
</p>

**目次**

<table>
  <tr>
    <th width="200" align="center">このページの目次</th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
  </tr>
  <tr>
    <td align="center"><a href="#概要">概要</a></td>
    <td align="center"><a href="#デモ">デモ</a></td>
    <td align="center"><a href="#クイックスタート">クイックスタート</a></td>
    <td align="center"><a href="#ユースケース">ユースケース</a></td>
    <td align="center"><a href="#仕組み">仕組み</a></td>
    <td align="center"><a href="#ライセンス">ライセンス</a></td>
  </tr>
  <tr>
    <td align="center"><strong>主要リンク</strong></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/configuration.md">設定</a></td>
    <td align="center"><a href="docs/explorer.md">Explorer</a></td>
    <td align="center"><a href="docs/cli-reference.md">CLI</a></td>
    <td align="center"><a href="docs/mcp-reference.md">MCP ツール</a></td>
    <td align="center"><a href="docs/troubleshooting.md">トラブルシューティング</a></td>
    <td align="center"><a href="docs/quickstart_JA.md">クイックスタート</a></td>
  </tr>
</table>

---

# 概要

**The Cartographer は、あなたとエージェントのための、無料・システム非依存・ローカル完結の知識グラフです。**

プロダクトをつくることは、コードベースだけを理解することではありません。チケット管理ツールやデザイン、プロトタイプ、設計上の判断といった外部システムの文脈もあわせて捉える必要があります。

こうしたプロダクトの文脈をコードと結びつけることで、開発者も AI コーディングエージェントも「このコードがどの機能につながり、何に依存し、変更すると何が壊れうるか」を編集前に正確に把握できるようになります。

The Cartographer はリポジトリを一度読み取って地図を描き、それをローカルの SQLite グラフとして常に最新に保ちます。

## The Cartographer の特徴

**無料。** The Cartographer は MIT または Apache-2.0 ライセンスのオープンソースで、アカウント登録も要りません。

**システム非依存。** 特定の開発スタックを押しつけるのではなく、いま使っているプロダクト開発の仕組みに寄り添うことを目指しています。16 言語に対応し、Claude Code、Google Antigravity、Codex CLI、Cursor、OpenCode、DeepSeek Harness など、MCP やシェルが使える好みの AI ハーネスに組み込めます。

チケット管理やデザインツールを使ってプロダクトを開発している場合、The Cartographer は機能の端から端までをつなげます。

```text
チケット → 機能 → デザイン → ボタン → ハンドラー → ルート → サービス → テーブル／イベント → E2E テスト
```

コードだけを扱うリポジトリなら、上記の外側の層は出さず、純粋なコードのグラフだけを構築します。

**ローカル完結。** 単一のネイティブバイナリとローカル SQLite データベースだけで動き、クラウドサービスもテレメトリもありません。作業内容はすべて手元に残ります。

**あなたとエージェントのために。** エージェント、人、CI が同じグラフを参照します。AI エージェントは MCP（stdio / HTTP 対応、全 19 ツール）で質問し、1 回につき最大 24,000 文字の簡潔な JSON を受け取り、人はバイナリ内蔵の Explorer で全体を視覚的に探索し、CI は `the-cartographer check` でマージ前にルール違反を検知します。

**どのリンクも、どれだけ確かかを示します。** 構文木、フレームワークのルール、git 履歴、プロダクト定義、エージェントのメモのうち、どこから来たかを記録します。呼び出しのリンクが「確実」になるのは、その場所で名前が何を指すかをソースコードから読み取れる場合だけです。根拠が弱ければ推測と明記するか、つながずに理由を付けて未解決として数えます。

**答えは、足りないものも伝えます。** 質問した名前をどう見つけたか、結果が途中で切れていないか、その理由は何か、きちんと読めなかったファイルはどれかを示します。返すのは事実と件数です。変更しても安全かどうかは、あなたが判断します。

<table>
  <tr>
    <th width="260" align="center">開発者からのメッセージ</th>
    <th width="940" align="left"></th>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br><a href="https://github.com/y-wenbin">y-wenbin</a></td>
    <td><em>「The Cartographer はもともと自分用のツールとして作り始めましたが、やがてオープンソースとして公開することに決めました。皆さんのプロダクト開発が少しでも快適になり、役に立てば嬉しく思います。The Cartographer は <a href="https://github.com/Graphify-Labs/graphify">Graphify</a> や <a href="https://github.com/tt-a1i/archify">Archify</a> といった GitHub プロジェクトからインスピレーションを得ていますが、実装やアプローチは異なります。ぜひそれぞれのリポジトリも訪れて、ご自身の用途に最も合うものを比べてみてください。私自身まだプロダクトづくりを学んでいる途中ですので、The Cartographer をより良くするための建設的なフィードバックを心から歓迎します！」</em></td>
  </tr>
</table>

<table>
  <tr>
    <th width="260" align="center">シロフクロウ</th>
    <td width="940" align="left">イヌイットの伝統では、シロフクロウ（<em>ukpik</em>）は道案内役、そして知恵の守り手としてよく語られます。このツールも、そんな存在であってほしいと願っています。あなたとエージェントのそばに静かにいて、全体を見渡し、道を見つける手助けをする存在です。</td>
  </tr>
  <tr>
    <th width="260" align="center">名前について</th>
    <td width="940" align="left">Cartographer は、地図を描く人のことです。このプロジェクトが最初からしてきたのも、同じことでした。コードベースと、そのまわりにあるプロダクト、デザイン、チケットを、人もエージェントも読める 1 枚の地図にすることです。地図が代わりに歩いてくれるわけではありません。いまどこにいるのか、何と何がつながっているのか、どこかを動かすと何に響くのかを示してくれます。</td>
  </tr>
</table>

---

# デモ

<p align="center">
  <a href="docs/assets/video/the-cartographer-walkthrough-ja.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="Explorer でシンボルを検索して選択し、Impact を開くと、影響を受けるシンボルと実行すべきテストが表示される様子" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/the-cartographer-walkthrough-ja.mp4">ウォークスルー動画を見る（78 秒、日本語字幕、音声なし）</a></p>

## 自分で探索してみる

Explorer は `the-cartographer` バイナリに組み込まれているため、追加インストールは不要です。最初に開くのは Start ページです。「この機能は何をするか」「ここを変えると何が壊れるか」「このブランチで何が変わったか」の 3 つから選ぶと、答えの出るビューに移ります。

Flow、Impact、Changes の先頭には、1 文の結論が出ます。サンプルアプリの Pay Now ボタンなら、Flow の結論はこうです。*「Pay Now reaches 3 functions across 2 packages, requests POST /api/orders, writes to orders, reads inventory and publishes order.created.」*（2 つのパッケージにある 3 つの関数を通り、`POST /api/orders` を呼び、`orders` に書き込み、`inventory` を読み、`order.created` を発行する）

マップにはすべてのシンボルが描かれ、3 つのレイアウトを切り替えられます。**Ring** は依存関係、**Web** はまとまり、**Tree** は土台と階層を示します。

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Ring・Web・Tree の 3 つのレイアウト間を滑らかに切り替えるマップ" width="100%"></p>

<table>
  <tr>
    <th width="260" align="left">ビュー</th>
    <th width="940" align="left">答えられる質問</th>
  </tr>
  <tr>
    <td><strong>Start</strong></td>
    <td>何を知りたいか？</td>
  </tr>
  <tr>
    <td><strong>Map</strong></td>
    <td>このコードベースはどう組み立てられているか？</td>
  </tr>
  <tr>
    <td><strong>Data</strong></td>
    <td>各テーブルやイベントを読み書きしているのは何か？</td>
  </tr>
  <tr>
    <td><strong>Product</strong></td>
    <td>すべての機能にデザイン・実装・テストがそろっているか？</td>
  </tr>
  <tr>
    <td><strong>Health</strong></td>
    <td>壊れやすい箇所はどこか？</td>
  </tr>
  <tr>
    <td><strong>Changes</strong></td>
    <td>この作業で構造はどう変わったか？</td>
  </tr>
  <tr>
    <td><strong>Links</strong></td>
    <td>このシンボルと直接つながっているのは何か？</td>
  </tr>
  <tr>
    <td><strong>Flow</strong></td>
    <td>実行すると順番に何が起きるか？</td>
  </tr>
  <tr>
    <td><strong>Impact</strong></td>
    <td>ここを変えると何が影響を受けるか？</td>
  </tr>
</table>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="全シンボルとファイル間の依存関係を示す Explorer の Ring レイアウト" width="100%">
  </picture>
</p>

各ビューの説明とショートカット一覧は [Explorer ガイド](docs/explorer.md)（英語）をご覧ください。

---

# クイックスタート

**CodeGraph をお使いでしたか？** 同じプロジェクトの名前が変わったもので、これまでの設定はそのまま使えます。変わった点は [CodeGraph からの移行](docs/migrating-from-codegraph.md)（英語）にまとめています。

### コーディングエージェントに追加する

ワンクリックで追加できます。事前のインストールは不要です（Node.js 18 以降が必要）。

<a href="https://cursor.com/en/install-mcp?name=the-cartographer&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi90aGUtY2FydG9ncmFwaGVyQGxhdGVzdCIsIm1jcCJdfQ=="><img alt="The Cartographer を Cursor に追加" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522the-cartographer%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fthe-cartographer%2540latest%2522%252C%2522mcp%2522%255D%257D"><img alt="The Cartographer を VS Code にインストール" src="https://img.shields.io/badge/VS%20Code-Install%20The%20Cartographer-2a49c9?style=for-the-badge" height="28"></a>

または、次のプロンプトをエージェントに貼り付けてください。

```text
The Cartographer をインストールしてください。実行するコマンド：npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
変更したファイルを教えてください。変更されなかったファイルがあれば、表示された設定例を見せて、編集する前に私に確認してください。
最後に、The Cartographer を読み込むためにエージェントを再起動するよう知らせてください。
```

<p align="center"><img src="docs/assets/gifs/install.gif" alt="コーディングエージェントに The Cartographer のインストールを頼むと、the-cartographer setup を実行し、続く the-cartographer doctor がバージョン 0.3.0 と状態 ok を表示する様子" width="90%"></p>

<table>
  <tr>
    <th width="330" align="left">エージェント</th>
    <th width="870" align="left">プラグインとしてインストール</th>
  </tr>
  <tr>
    <td>Claude Code</td>
    <td><code>/plugin marketplace add y-wenbin/the-cartographer</code>、続けて <code>/plugin install the-cartographer@y-wenbin-the-cartographer</code></td>
  </tr>
  <tr>
    <td>OpenAI Codex</td>
    <td><code>codex plugin marketplace add y-wenbin/the-cartographer</code> のあと、プラグイン一覧から The Cartographer をインストール</td>
  </tr>
  <tr>
    <td>Cursor、VS Code / Copilot、Antigravity、OpenCode</td>
    <td><code>npx -y @y-wenbin/the-cartographer setup --harness auto --scope global</code></td>
  </tr>
</table>

プラグインは、一緒にリリースされたバージョンの The Cartographer を動かします。新しいバージョンにするには、プラグインを更新してください。ほかの方法で入れた場合の更新は[ハーネスガイド](docs/harnesses/README.md#getting-new-versions)（英語）にあります。

### 1. インストール

どのインストーラーも、展開前に GitHub Releases の SHA-256 チェックサムを検証します。

**macOS・Linux（x64 / ARM64）**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

**Windows（PowerShell、x64 / ARM64 対応）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**事前インストール不要で `npx` から試す**

```sh
npx -y @y-wenbin/the-cartographer doctor
```

**ソースからビルド**（Rust 1.80 以降、Node 20 以降、`pnpm` が必要）

```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

動作確認：

```sh
the-cartographer doctor
```

### 2. インデックスを作成して開く

エージェントに頼みます。

```text
The Cartographer でこのプロジェクトの知識グラフを作成し、Explorer を開いてください。
```

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="コーディングエージェントに知識グラフの作成を頼むと、the-cartographer index を実行してから Explorer を起動し、Start ページ、Ring マップの順に表示される様子" width="90%"></p>

自分で実行することもできます。

```sh
cd /path/to/your/repo
the-cartographer index
the-cartographer serve
```

ブラウザーで <http://127.0.0.1:7420> を開きます。`.cartographer/graph.db` は自動で `.git/info/exclude` に登録されるため、`git status` を汚しません。隣にできる `graph.db.lock` は、2 つのプログラムが同時にメモを書き換えるのを防ぐための正常なファイルです。

エージェントからしか使わないなら、`the-cartographer index` は省けます。最初の質問のときにインデックスが作られます。とても大きなリポジトリでは、1 分以上かかることがあります。

### 3. コーディングエージェントを接続する

上のワンクリック追加を済ませた場合、この手順は不要です。そうでなければ、インストール済みのハーネスを自動検出し、既存設定を保ったまま接続できます。

```sh
the-cartographer setup --harness auto --scope global
```

先に変更予定のファイルを確認したい場合は `--dry-run` を付けてください。ツールごとの手順：

- **Claude Code**：`claude mcp add --scope user the-cartographer -- the-cartographer mcp`（または `the-cartographer setup --harness claude-code --scope global` で `~/.claude.json` に安全に追記）
- **Google Antigravity / Codex / Cursor / VS Code / OpenCode / DeepSeek Harness**：詳しくは[ハーネスガイド](docs/harnesses/README.md)（英語）へ

### 4. 最初の質問をしてみる

次のプロンプトをエージェントに貼り付けてみてください。

```text
The Cartographer を使って、このリポジトリの構成を説明してください。
そのうえで、変更のリスクが最も高いシンボルを 3 つ、理由とともに教えてください。
```

サンプルアプリと最初の CI ルールまで試せる約 10 分のガイドは[クイックスタート全文](docs/quickstart_JA.md)にあります。

---

# ユースケース

### 何を知りたいですか？

<table>
  <tr>
    <th width="510" align="left">知りたいこと</th>
    <th width="210" align="center">テキスト検索</th>
    <th width="240" align="center">言語サーバー</th>
    <th width="240" align="center">The Cartographer</th>
  </tr>
  <tr>
    <td>この名前はどこにあるか</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>この関数を呼び出しているのはどこか</td>
    <td align="center">一部</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>変更のあと、どのテストを実行すべきか</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>どのボタンがこのコードを動かすか</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>1 回のクリックでどのテーブル／イベントに触れるか</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>このチケットに関係するコードはどれか</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>許可していない依存を CI で止められるか</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>このシンボルを安全に一括リネームできるか</td>
    <td align="center"></td>
    <td align="center">✓</td>
    <td align="center"></td>
  </tr>
</table>

The Cartographer はエディターと並べて使う道具であり、言語サーバーの代わりではありません。

### クリックからデータベースまでたどる

```sh
the-cartographer trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Pay Now ボタンから API ルート、orders テーブル、order.created イベントまでを順に再生する Flow ビュー" width="100%"></p>

1 回の問い合わせで、`handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created` の流れと、紐づくデザインや E2E テストをまとめて確認できます。

### トークン予算内で必要な文脈だけをエージェントに渡す

共有コードを編集する前に、エージェントは `context_pack` を呼び、指定したトークン予算の中で、呼び出し元・契約・テーブル・イベント・メモ・関連するプロダクトの文脈を受け取ります。

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="saveOrderRecord を変更する前に知るべきことをたずねると、context_pack が呼び出し元・テーブル・イベント・画面・機能・チケットと、直接呼び出すテストがないことを返す様子" width="90%"></p>

次に `impact_analysis`（または `the-cartographer impact`）が、そのコードに依存するものと、そこに届くテストを一覧にします。たどるのは、呼び出し、インポート、HTTP ルート、イベントです。[サンプルアプリ](fixtures/product-demo)の `saveOrderRecord` では、答えの一部は次のとおりです。

```json
"status": "partial",
"reasons": [{ "code": "depth_limit_reached", "message": "More dependents lie beyond depth 3." }],
"totals": { "affected_symbols": 4, "affected_files": 2, "tests_to_run": 1 },
"tests_to_run": [{
  "file": "tests/checkout.spec.ts",
  "symbols": [{
    "name": "testExpressCheckoutE2e",
    "line": 1,
    "depth": 5,
    "path": ["registerOrderRoutes", "POST /api/orders", "handlePay", "Pay Now"]
  }]
}]
```

影響を受けるシンボルは、指定しなければ深さ 3 までで、その先があれば答えに書かれます。テストは深さ 10 まで探すので、API の向こう側にあるブラウザーテストも見つかり、そこまでの経路もわかります。各リストは既定で 50 件までで、`limit` で変えられます。`totals` は常に全体の件数です。

こうした答えは、元のコードよりずっと短くなります。ただし、どれだけ短いかは質問によって変わります。このリポジトリでは、`detect_file_cycles` の変更が影響する 8 個のファイルの全文は、合わせると、それらを一覧にした答えの 7.3 倍の長さです。測る前に選んだ 6 つのシンボルでは、6 倍から 70 倍の幅がありました。影響の大きいシンボルでは、答えに載るファイルが最初の 50 件までになるので、それも倍率が高い理由の一つです。自分で確かめるには、`impact_analysis` の答えと、影響を受けるファイルの文字数を数えてください。

### 理由をコードのそばに残す

エージェントは `upsert_concept` ツールで、コードがなぜそうなっているかを書き残せます。メモは `.cartographer/knowledge.yaml` に入るので、ほかのファイルと同じようにレビューできます。理由（`why`）のほか、採らなかった案（`rejected`）、崩れたときに起きること（`if_broken`）、出典（`source`）も書けます。

メモは、説明している関数と、実在するコミットに結び付きます。その関数が変わったり消えたりすると、誰かがコードを読み直して保存し直すまで、メモは古いものとして扱われます。

```json
"stale": true,
"stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at f5c2cb6",
"summary": "[STALE: do not rely on this] saveOrderRecord writes the order before the event goes out."
```

The Cartographer にわかるのは、コードが変わったことです。メモがもともと正しかったかどうかはわかりません。

### 望ましくない依存をマージ前に止める

`.cartographer/policy.yaml` にアーキテクチャのルールを書きます。

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

ローカルや CI で `the-cartographer check` を実行すると、違反があれば終了コード `1` で具体的な経路を表示します。

確認できなかったルールも失敗になります。`web/**` を `webb/**` と書き間違えた場合は、合格にはならず、次のように表示されます。

```text
this rule checked 0 files: `from: webb/**` matched 0 nodes. Correct the selector, or set `allow_empty: true` if this layer does not exist yet
```

知らないキーや、`--policy` で指定したファイルがない場合もエラーです。`forbid_paths` がたどるのは確信度 0.90 以上のつながりだけなので、推測が原因でビルドが失敗することはありません。この基準は [`min_confidence`](docs/configuration.md#rules) で変えられます。

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="変更がアーキテクチャのルールに合っているかをたずねると、web 配下の saveDraft が orders テーブルへ直接書き込んでいることを the-cartographer check が見つける様子" width="90%"></p>

プルリクエストには `the-cartographer pr-walkthrough --base main --format md` が使えます。構造の変化をまとめるコマンドで、ブランチが `main` から分かれたコミットと比べ、その後 `main` が進んでいればそれも知らせます。

メモやオフライン HTML エクスポートを含む全 8 件の実例は[ユースケース](docs/use-cases.md)（英語）をご覧ください。

---

## 仕組み

The Cartographer は、プロジェクトを 1 つのグラフにします。**シンボル**（関数、ボタン、ルート、テーブル、チケット）と、その間の**つながり**です。ここでは、グラフの保存方法、異なる言語のコードのつなぎ方、チケットや機能の加え方を説明します。

図に出てくる名前、つながり、確信度は、2 つの小さなサンプルプロジェクトで The Cartographer が実際に出力したものです。

- [なぜ SQLite、WAL、FTS5 なのか？](#なぜ-sqlitewalfts5-なのか)
- [さまざまな言語のコードが、どう 1 つのグラフになる？](#さまざまな言語のコードがどう-1-つのグラフになる)
- [チケット、機能、デザインは、どうグラフに加わる？](#チケット機能デザインはどうグラフに加わる)

### なぜ SQLite、WAL、FTS5 なのか？

グラフは手元のマシンに置き、数ミリ秒で答え、エージェント、Explorer、CI が同時に使えなければなりません。そこで、次の 3 つを選びました。

<table>
  <tr>
    <th width="320" align="left">必要なこと</th>
    <th width="480" align="left">選んだもの</th>
    <th width="400" align="left">その代わりに</th>
  </tr>
  <tr>
    <td>インストールも起動もサインインも不要</td>
    <td><strong>SQLite</strong> は <code>the-cartographer</code> 本体に組み込まれ、グラフは <code>.cartographer/graph.db</code> という 1 つのファイルです</td>
    <td>つながりをたどるには再帰クエリが必要です。グラフデータベースには専用の問い合わせ言語があります</td>
  </tr>
  <tr>
    <td>更新中でもグラフを読める</td>
    <td><strong>WAL</strong>（先行書き込みログ）は、完了するまで新しい変更を別のファイルに置きます</td>
    <td>書き込みは一度に 1 つだけ。ファイルはネットワークドライブではなくローカルディスクに置く必要があります</td>
  </tr>
  <tr>
    <td>正確な名前を知らなくても探せる</td>
    <td><strong>FTS5</strong> は SQLite 標準の単語索引で、グラフと同じトランザクションで更新されます</td>
    <td>データベースのファイルが大きくなり、意味による検索はできません</td>
  </tr>
</table>

**SQLite：質問が、つながりをたどる。** シンボルの表と、つながりの表があります。`orders` に依存するものを探すとき、SQLite はまず `orders` を指すつながりを、次にそれらを指すつながりを調べます。索引があるので、該当する行に直接たどり着きます。

<p align="center"><img src="docs/assets/gifs/how-graph-ja.gif" alt="つながりの表とグラフ。orders テーブルに依存するものを調べると、1 段目で save_order と SendReceipt、2 段目で create_order と test_save_order が見つかる" width="100%"></p>

ファイルもまとめて保存します。シンボルと「完了」の印を 1 つのトランザクションで書き込むので、索引作成が途中で止まっても、半分だけ保存されたファイルは残りません。

**WAL：インデクサーを待たなくてよい。** WAL がないと、読み取り中のプログラムが書き込みを止めることがあり、その逆も起こります。WAL があれば、新しい行はログに入り、読む側には最後に完了した版が見え続けます。保存したばかりのファイルを処理している間も、エージェントは質問できます。

<p align="center"><img src="docs/assets/gifs/how-wal-ja.gif" alt="インデクサーがログに行を追加し、あとで SQLite がログを本体にコピーする。エージェント、Explorer、the-cartographer check は両方を読む。時系列の図では、WAL なしの質問は待たされ、WAL ありではすぐに答えが返る" width="100%"></p>

**FTS5：単語から引く。** FTS5 は本の巻末にある索引と同じで、単語ごとに、それを使うシンボルが並んでいます。The Cartographer は、まず完全に一致する名前、次に単語の索引、結果に空きがあれば名前の一部、という順に探します。

<p align="center"><img src="docs/assets/gifs/how-search-ja.gif" alt="orders を検索した結果。名前の完全一致が先頭で、単語の索引で見つかったもの、名前の一部が一致したものが続く" width="100%"></p>

23,922 個のシンボルがあるテスト用プロジェクトでは、単語を引くのに 0.4 ミリ秒もかかりませんでした。全行を読むと約 15 ミリ秒でした。

### さまざまな言語のコードが、どう 1 つのグラフになる？

どの言語のファイルも、同じ 5 つの手順を通ります。ビルドも AI モデルも使わないので、同じコードからは必ず同じグラフができます。

<p align="center"><img src="docs/assets/gifs/how-pipeline-ja.gif" alt="ファイルからグラフまでの 5 つの手順。ファイルを探す、言語を選ぶ、Tree-sitter で構造を読む、ファイルをまたいで名前をつなぐ、ルールで層をつなぐ。結果は .cartographer/graph.db に保存される" width="100%"></p>

1. **ファイルを探す。** git の無視対象、ビルド用フォルダ、変更のないファイルは飛ばします。
2. **言語を選ぶ。** 拡張子で決まります。`.h` と `.m` は複数の言語で使われるため、ファイルの冒頭も確認します。
3. **構造を読む。** [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) が各ファイルを構文木に変えます。The Cartographer はシンボルを保存し、次の手順のためにすべてのインポートと呼び出しを書き留めます。
4. **名前をつなぐ。** それぞれの呼び出しを、それが指すシンボルに結び付けます。
5. **層をつなぐ。** ルールでルート、テーブル、イベント、ボタンを見つけます。

**違う言語は、共有しているもので出会う。** TypeScript から Python の関数は直接呼べませんが、どちらにも `POST /api/orders` が出てきます。The Cartographer はこのルートも 1 つのシンボルとして扱い、両側をつなぎます。テーブルとイベントも同じです。

<p align="center"><img src="docs/assets/gifs/how-languages-ja.gif" alt="TypeScript、Python、Go のファイルとグラフ。TypeScript の pay と Python の create_order はルート POST /api/orders で出会い、Python と Go はイベント order.created とテーブル orders で出会う" width="100%"></p>

<details>
<summary><strong>呼び出しがどの関数を指すか、どう判断する？</strong></summary>

<br>

同じ名前の関数はたくさんあるので、The Cartographer はいちばん近い場所から順に探します。どのつながりにも確信度が記録されます。

<p align="center"><img src="docs/assets/gifs/how-resolve-ja.gif" alt="save_order の呼び出しについて、同じファイル、インポート先、対象の名前、同じフォルダに 1 つ、プロジェクトに 1 つ、の順に確認する。2 番目で見つかり、確信度は 0.90" width="100%"></p>

<table>
  <tr>
    <th width="660" align="left">ソースコードからわかること</th>
    <th width="200" align="right">確信度</th>
    <th width="340" align="left">印</th>
  </tr>
  <tr>
    <td>呼び出しを囲む範囲で宣言されている、または同じファイルの型に属する</td>
    <td align="right">0.95</td>
    <td>確実</td>
  </tr>
  <tr>
    <td>明確なインポートで取り込まれている、または別のファイルの型に属する</td>
    <td align="right">0.90</td>
    <td>確実</td>
  </tr>
  <tr>
    <td>名前は合うが、オブジェクトの型やインポートがはっきりしない</td>
    <td align="right">0.60〜0.72</td>
    <td>推測（Inferred）</td>
  </tr>
  <tr>
    <td>同じくらい合うものが複数ある</td>
    <td align="right">0.40</td>
    <td>あいまい（Ambiguous）</td>
  </tr>
</table>

どれにも当てはまらなければ、つなぎません。間違ったつながりは気付きにくく、足りないつながりより困るからです。代わりに、呼び出しと理由を記録します。理由は `unexported_target`、`cross_language`、`external_module`、`builtin_method`、`common_name`、`other_symbol`、`ambiguous` のいずれかです。呼び出し元の見落としになりうるものは影響範囲の答えに示され、`the-cartographer capabilities` ではプロジェクト全体の件数がわかります。

コンパイラ並みの精度が必要なら、[SCIP インデックス](docs/configuration.md#scip-indexes)を取り込めます。

</details>

<details>
<summary><strong>ファイルを保存すると、何が起きる？</strong></summary>

<br>

読み直すのは、変更したファイルだけです。ほかのファイルのインポートと呼び出しはすでにデータベースにあるので、ファイル間のつながりはそこから作り直します。結果は、最初から索引を作ったときと同じです。

<table>
  <tr>
    <th width="600" align="left">Apple Silicon の Mac で測定</th>
    <th width="300" align="right">読んだファイル</th>
    <th width="300" align="right">索引の時間</th>
  </tr>
  <tr>
    <td>このリポジトリ、初回</td>
    <td align="right">257</td>
    <td align="right">約 0.34 秒</td>
  </tr>
  <tr>
    <td>このリポジトリ、1 ファイル変更後</td>
    <td align="right">1</td>
    <td align="right">約 0.20 秒</td>
  </tr>
  <tr>
    <td>より大きなプロジェクト、初回</td>
    <td align="right">2,156</td>
    <td align="right">約 3.3 秒</td>
  </tr>
</table>

この時間は手順 1 から 4 までのものです。手順 5 にはもう少しかかり、1 ファイル変更後のコマンド全体では約 0.17 秒でした。

エージェントが何かをする必要はありません。MCP の答えを返す前に、変更されたファイルを毎回読み直します。更新できなかったファイルや、構文エラーや深すぎる入れ子のために一部しか読めなかったファイルは、答えの中で名前を挙げます。アップグレードでデータベースの形式が変わったときは、最初のインデックス作成で全ファイルを一度読み直します。

</details>

### チケット、機能、デザインは、どうグラフに加わる？

チケット、機能、デザインもシンボルです。The Cartographer は 4 つの場所からそれらを見つけ、関係するコードにつなぎます。

<p align="center"><img src="docs/assets/gifs/how-links-ja.gif" alt="コメント、product.yaml、チケット管理ツール、コミットメッセージから、Figma のデザイン、Checkout 機能、チケット SHOP-12 へ。そこから、関係する画面、ボタン、ルート、関数につながる" width="100%"></p>

<table>
  <tr>
    <th width="260" align="left">場所</th>
    <th width="540" align="left">すること</th>
    <th width="400" align="left">つながるもの</th>
  </tr>
  <tr>
    <td>コミットメッセージ</td>
    <td><code>SHOP-12 Save each order once</code> のようにチケット ID を書く</td>
    <td>チケットと、変更したファイルや関数</td>
  </tr>
  <tr>
    <td>コードのコメント</td>
    <td><code>// @ticket SHOP-12</code> と書く。または Figma や Framer の URL を貼る</td>
    <td>チケットやデザインと、そのコード</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md#features"><code>.cartographer/product.yaml</code></a></td>
    <td>機能に名前を付け、ルート、フォルダ、ボタンを並べる</td>
    <td>機能と、そのコード、デザイン、仕様書、チケット</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md#tickets">チケット管理ツール</a></td>
    <td><code>the-cartographer sync-tickets</code> を実行する。JSON、YAML、CSV の書き出し、GitHub Issues、自作のスクリプトが使えます</td>
    <td>各チケットのタイトルと状態、対応する機能</td>
  </tr>
</table>

最初の 2 つに設定は要りません。まずはそこから始めて、機能はあとで追加できます。

コメントは、ファイルを保存すると自動で読み込まれます。コミットメッセージは `the-cartographer index` を実行したときに読み込まれます。

`product.yaml` は、決まった関数の一覧ではなく、ルート、フォルダ、ボタンで機能を表します。その場所に新しく加えたコードは、自動でその機能に入ります。

<details>
<summary><strong>コミットから、どうやって 1 つの関数がわかる？</strong></summary>

<br>

Git は各コミットで変更された行を記録し、グラフは各関数がどの行にあるかを知っています。両者が重なるところに、The Cartographer がつながりを加えます。

<p align="center"><img src="docs/assets/gifs/how-commit-ja.gif" alt="コミット SHOP-12 は api/store.py の 2 行目を変更した。1 から 3 行目は save_order なので、この関数がチケットにつながる。6 から 7 行目の total はつながらない" width="100%"></p>

変更された行は、現在のコードと照らし合わせます。そのため、あとでコードが移動していると、古いコミットのつながりはずれることがあります。読み込むのは、標準で直近 200 件のコミットです。件数は [`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code) で変更できます。

</details>

つながったあとは、どちらからでも質問できます。`the-cartographer ticket SHOP-12` はチケットに関わるコードを、`the-cartographer impact save_order` は変更が影響しそうな範囲を表示します。

## 対応言語（16 言語）

TypeScript（`.ts`/`.tsx`）、JavaScript（`.js`/`.jsx`）、Java、Python、Go、Rust、R、C++、C、C#、Swift、MATLAB、Ruby、Kotlin、PHP、Rattle（`.rt`）。

## 限界について（正直な補足）

- The Cartographer は静的解析であり、コードを実行しないため、実行時に動的に組み立てられる呼び出しは見落とす場合があります。
- リンクが確実になるのは、スコープ内の宣言、宣言までたどれるインポート、コードに書かれた型または生成された型のどれかがある場合だけです。それ以外は確信度 0.90 未満の印付きの推測になるか、リンクになりません。
- 次のものは、推測、あいまい、または未解決のままです。普通の関数の戻り値、ループ変数とクロージャの変数、リストの要素と分割代入したフィールド、共用体型と型のない引数、同じパッケージの別ファイルにあってインポートせずに使う型、インターフェースの呼び出しで実際に動く実装、オブジェクトリテラル内の関数や別名を付けた関数（`import { save as store }`）、`asyncHandler(save)` のように包まれたハンドラー。コンパイラ並みの精度が必要な場合は [SCIP インデックス](docs/configuration.md#scip-indexes)を取り込めます。
- 行き先を決められない呼び出しは、つながずに数えるだけです。呼び出し元の一覧が空でも、誰も呼んでいない証拠にはなりません。
- 影響範囲は呼び出しをたどり、型注釈は見ません。シグネチャにクラス名が出てくるだけの関数は一覧に出ません。
- テスト提案はグラフ上で辿れる範囲に限られるため、CI では引き続き全テストを実行してください。

## ドキュメント

<table>
  <tr>
    <th width="260" align="left">ガイド</th>
    <th width="940" align="left">内容</th>
  </tr>
  <tr>
    <td><a href="docs/quickstart_JA.md">クイックスタート</a></td>
    <td>約 10 分で最初のグラフ・エージェント接続・CI ルールまで体験</td>
  </tr>
  <tr>
    <td><a href="docs/use-cases.md">ユースケース</a>（英語）</td>
    <td>実際の出力付き 8 つの実践例</td>
  </tr>
  <tr>
    <td><a href="docs/explorer.md">Explorer</a>（英語）</td>
    <td>各ビューの解説・スクリーンショット・ショートカット</td>
  </tr>
  <tr>
    <td><a href="docs/cli-reference.md">CLI リファレンス</a>（英語）</td>
    <td>全コマンド・オプション・環境変数</td>
  </tr>
  <tr>
    <td><a href="docs/mcp-reference.md">MCP リファレンス</a>（英語）</td>
    <td>19 ツール・4 プロンプト・4 リソース・HTTP デーモン</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md">設定</a>（英語）</td>
    <td>機能・ルール・チケット・デザイン・SCIP の設定</td>
  </tr>
  <tr>
    <td><a href="docs/harnesses/README.md">ハーネスガイド</a>（英語）</td>
    <td>Claude Code・Antigravity・Codex・Cursor・OpenCode・DeepSeek への接続</td>
  </tr>
  <tr>
    <td><a href="docs/troubleshooting.md">トラブルシューティング</a>（英語）</td>
    <td>よくある問題と解決策</td>
  </tr>
  <tr>
    <td><a href="docs/migrating-from-codegraph.md">CodeGraph からの移行</a>（英語）</td>
    <td>名前の変更で変わること、そのまま使えるもの</td>
  </tr>
  <tr>
    <td><a href="SECURITY.md">セキュリティ</a>（英語）</td>
    <td>ローカル完結の信頼モデル・<code>--read-only</code>・チェックサム検証</td>
  </tr>
</table>

---

## コントリビューション

バグ報告、改善提案、プルリクエストを歓迎します。はじめに [CONTRIBUTING.md](CONTRIBUTING.md) に目を通し、次のコマンドでテストを実行してください。

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

# ライセンス

The Cartographer は [MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のデュアルライセンスです。いずれかを選択して利用できます。
