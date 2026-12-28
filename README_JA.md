<p align="center">
  <img src="docs/assets/images/the-cartographer-banner-ja.png" alt="The Cartographer：あなたと AI エージェントのための、無料・ツール非依存・ローカル完結のナレッジグラフ" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/the-cartographer/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/the-cartographer?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/the-cartographer/releases"><img alt="バージョン" src="https://img.shields.io/github/v/release/y-wenbin/the-cartographer?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/the-cartographer"><img alt="npm インストール数" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fthe-cartographer?style=flat&color=2a49c9&label=installs"></a>
  <img alt="19 個の MCP ツール" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 言語対応" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="ライセンス: MIT または Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

<p align="left">
  <strong>🌐 言語：</strong>
  <a href="README.md">English</a> ·
  <a href="README_ZH.md">简体中文</a> ·
  <br>
  <strong>📖 目次：</strong>
  <a href="#デモ">デモ</a> ·
  <a href="#概要">概要</a> ·
  <a href="#クイックスタート">クイックスタート</a> ·
  <a href="#ユースケース">ユースケース</a> ·
  <a href="#仕組み">仕組み</a> ·
  <a href="#ライセンス">ライセンス</a>
  <br>
  <strong>📚 ドキュメント：</strong>
  <a href="docs/quickstart_JA.md">クイックスタート</a> ·
  <a href="docs/explorer.md">Explorer</a> ·
  <a href="docs/cli-reference.md">CLI</a> ·
  <a href="docs/mcp-reference.md">MCP ツール</a> ·
  <a href="docs/configuration.md">設定</a> ·
  <a href="docs/troubleshooting.md">トラブルシューティング</a>
</p>

<br>

---

# デモ

https://github.com/user-attachments/assets/8d01af56-5afd-419c-ac7c-a5ee01ed1927

<p align="center"><a href="docs/assets/video/the-cartographer-walkthrough-ja.mp4">日本語字幕付きのフルデモ動画を見る</a></p>

<br>

---

# 概要

**The Cartographer は、あなたと AI コーディングエージェントのための、無料・ツール非依存・ローカル完結のナレッジグラフです。**

プロダクト開発はコードを読むだけでは終わりません。チケット、デザイン、プロトタイプ、設計判断といった外部の文脈がバラバラのままだと、人間も AI エージェントも「どこがどう繋がっているのか」「ここを変えたら何が壊れるのか」を推測に頼ることになります。

The Cartographer はリポジトリを一度読み込むだけで全体の地図を描き、ローカルの SQLite グラフで常に最新に保ちます。

<br>

## 他のツールとの 3 つの違い

1. **単なるコード検索ではなく、プロダクトからコードまで一気通貫**
   多くのツールはシンボルやインポート止まりです。デザインツールやチケット管理と連携すれば、機能の縦断スライスを 1 つのグラフに結びます。
   ```text
   チケット → 機能 → デザイン → ボタン → ハンドラ → ルート → サービス → テーブル／イベント → E2E テスト
   ```
   純粋なコードベースだけで使う場合は、追加設定なしでそれらの層を自動的に省きます。

2. **確信度と省いた情報を徹底的に正直に伝える**
   すべてのリンクに出典（構文木・フレームワーク規約・Git 履歴・プロダクト定義・エージェントメモ）を記録します。ソースコードが明確に裏付ける呼び出しのみ*確実*とし、それ以外は推測ラベルを付けるか理由付きで未解決として集計。切り詰めや読み取れなかったファイルも隠さず伝えます。

3. **完全ローカル・無料・人とエージェントの両方に最適化**
   単一のネイティブバイナリとローカル SQLite ファイルだけで完結（クラウド不要・テレメトリなし、MIT / Apache-2.0）。16 言語と主要 AI ツールに対応し、MCP（19 ツール、最大 24,000 文字）・内蔵 Explorer・CI 門番 `the-cartographer check` がすべて同じグラフを共有します。

<br>

---

## 作者より

<table width="100%">
  <tr>
    <td width="22%" align="center"><img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br><a href="https://github.com/y-wenbin">y-wenbin</a></td>
    <td width="78%" align="left"><em>「The Cartographer はもともと自分用のツールとして作り始めましたが、皆さんのプロダクト開発にも役立てばと思いオープンソースにしました。<a href="https://github.com/Graphify-Labs/graphify">Graphify</a> や <a href="https://github.com/tt-a1i/archify">Archify</a> から着想を得つつも独自のアプローチをとっているので、ぜひそれぞれのリポジトリも見て、ご自身の用途に合うものを比べてみてください。私自身まだプロダクトづくりを学んでいる途中ですので、建設的なフィードバックをいつでも歓迎します！」</em></td>
  </tr>
</table>

<br>

### 名前とマスコットに込めた思い

- **シロフクロウ（*ukpik*）：** イヌイットの伝承で、シロフクロウは静かな案内人であり知恵の守り手とされています。あなたとエージェントのそばに静かに佇み、全体を見渡して道筋を示す——そんな存在でありたいと思っています。
- **The Cartographer（地図製作者）：** 地図製作者は地図を描きます。地図はあなたの代わりに旅をしてくれるわけではありませんが、現在地や繋がり、そして何かを動かしたときにどこへ影響が出るのかを教えてくれます。

<br>

---

## 対応言語（16 言語）

<table width="100%">
  <tr>
    <td width="20%" align="center"><img height="32" alt="TypeScript" src="https://github.com/user-attachments/assets/4389b910-0ff5-47ee-874d-2b52ef0ee5f2" /><br><strong>TypeScript</strong><br><sub><code>.ts</code> <code>.tsx</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="JavaScript" src="https://github.com/user-attachments/assets/1ddbbb22-6fac-4772-b005-73c6378511e6" /><br><strong>JavaScript</strong><br><sub><code>.js</code> <code>.jsx</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Java" src="https://github.com/user-attachments/assets/1851a1e8-c6ff-400b-a20e-ac6d4797dbfc" /><br><strong>Java</strong><br><sub><code>.java</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Python" src="https://github.com/user-attachments/assets/4688d7fc-a5b3-4c75-9d9c-2c7e5971b66b" /><br><strong>Python</strong><br><sub><code>.py</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Go" src="https://github.com/user-attachments/assets/e780653e-3e7c-43fd-b9d0-59aaff1615f3" /><br><strong>Go</strong><br><sub><code>.go</code></sub></td>
  </tr>
  <tr>
    <td width="20%" align="center"><img height="32" alt="Rust" src="https://github.com/user-attachments/assets/76cb2552-052a-4ea5-ae32-0ab7f5ac1809" /><br><strong>Rust</strong><br><sub><code>.rs</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="R" src="https://github.com/user-attachments/assets/7a205700-f692-4666-8d93-c090c1be6ad0" /><br><strong>R</strong><br><sub><code>.r</code> <code>.R</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="C++" src="https://github.com/user-attachments/assets/6f8449f9-3202-41df-8a2d-cbdc8b87d723" /><br><strong>C++</strong><br><sub><code>.cpp</code> <code>.hpp</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="C" src="https://github.com/user-attachments/assets/547c0ba3-2005-4276-8127-b560d4b7cf17" /><br><strong>C</strong><br><sub><code>.c</code> <code>.h</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="C#" src="https://github.com/user-attachments/assets/c9c7274f-6340-4d9f-a72c-ffa419f93fdb" /><br><strong>C#</strong><br><sub><code>.cs</code></sub></td>
  </tr>
  <tr>
    <td width="20%" align="center"><img height="32" alt="Swift" src="https://github.com/user-attachments/assets/0be191cd-0e0b-45a7-9b51-c9cb27a35478" /><br><strong>Swift</strong><br><sub><code>.swift</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="MATLAB" src="https://github.com/user-attachments/assets/4aac14f7-0448-419d-8e79-1890382efee1" /><br><strong>MATLAB</strong><br><sub><code>.m</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Ruby" src="https://github.com/user-attachments/assets/4514ab42-13a7-4d13-a52e-dfe5bc68517a" /><br><strong>Ruby</strong><br><sub><code>.rb</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="Kotlin" src="https://github.com/user-attachments/assets/07a13790-e7cb-47b8-9020-f035d80c2b77" /><br><strong>Kotlin</strong><br><sub><code>.kt</code> <code>.kts</code></sub></td>
    <td width="20%" align="center"><img height="32" alt="PHP" src="https://github.com/user-attachments/assets/a38c80d0-e9b7-4d23-ab4f-f9ce63b85763" /><br><strong>PHP</strong><br><sub><code>.php</code></sub></td>
  </tr>
  <tr>
    <td width="20%" align="center"><img height="32" alt="Rattle" src="https://github.com/user-attachments/assets/f9d84b7a-d87b-446c-bf8a-972574bcb3ec" /><br><strong>Rattle</strong><br><sub><code>.rt</code></sub></td>
    <td width="20%"></td>
    <td width="20%"></td>
    <td width="20%"></td>
    <td width="20%"></td>
  </tr>
</table>

<br>

---

## Explorer で視覚的に探索する

Explorer は `the-cartographer` バイナリに内蔵されているため、追加インストールは不要です。起動すると Start 画面に 3 つの問い（*この機能は何をしている？*、*ここを変えると何が壊れる？*、*このブランチで何が変わった？*）が並び、そのまま目的のビューへ移動できます。

**Flow**・**Impact**・**Changes** は冒頭に一文の要約を表示します。サンプルアプリの *Pay Now* ボタンなら、Flow は次のように答えます：*「Pay Now は 2 パッケージ・3 関数を経由し、POST /api/orders を呼び出し、orders に書き込み、inventory を読み取り、order.created を発行します。」*

**Map** では全シンボルを **Ring**（依存関係）、**Web**（まとまり）、**Tree**（階層）の 3 レイアウトで切り替えられます。

<br>

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Ring・Web・Tree の 3 レイアウトを滑らかに切り替える Explorer マップ" width="100%"></p>

<br>

<table width="100%">
  <tr>
    <th width="22%" align="left">ビュー</th>
    <th width="78%" align="left">答えてくれる問い</th>
  </tr>
  <tr><td><strong>Start</strong></td><td>何を知りたいですか？</td></tr>
  <tr><td><strong>Map</strong></td><td>コードベース全体はどう構成されている？</td></tr>
  <tr><td><strong>Data</strong></td><td>各テーブルやイベントを誰が読み書きしている？</td></tr>
  <tr><td><strong>Product</strong></td><td>各機能にデザイン・実装・テストが揃っている？</td></tr>
  <tr><td><strong>Health</strong></td><td>コードベースのどこが脆い？</td></tr>
  <tr><td><strong>Changes</strong></td><td>このブランチの変更は構造にどう影響した？</td></tr>
  <tr><td><strong>Links</strong></td><td>このシンボルに直接繋がっているものは？</td></tr>
  <tr><td><strong>Flow</strong></td><td>ステップごとに何が実行される？</td></tr>
  <tr><td><strong>Impact</strong></td><td>ここを変更すると何が壊れうる？</td></tr>
</table>

<br>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="全シンボルとファイル間依存を表示する Explorer Ring レイアウト" width="100%">
  </picture>
</p>

全ビューの解説とキーボードショートカットは [Explorer ガイド](docs/explorer.md) をご覧ください。

<br>

---

# クイックスタート

> **CodeGraph から移行される方へ：** 同じプロジェクトの名称変更版です。既存の設定はそのまま動作します。変更点は [CodeGraph からの移行ガイド](docs/migrating-from-codegraph.md) をご覧ください。

<br>

### AI コーディングエージェントに追加する

ワンクリックで導入可能（事前インストール不要・Node.js 18 以上が必要）：

<a href="https://cursor.com/en/install-mcp?name=the-cartographer&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi90aGUtY2FydG9ncmFwaGVyQGxhdGVzdCIsIm1jcCJdfQ=="><img alt="Cursor に追加" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522the-cartographer%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fthe-cartographer%2540latest%2522%252C%2522mcp%2522%255D%257D"><img alt="VS Code にインストール" src="https://img.shields.io/badge/VS%20Code-Install%20The%20Cartographer-2a49c9?style=for-the-badge" height="28"></a>

または、以下のプロンプトをエージェントのチャットに貼り付けてください：

```text
The Cartographer をインストールしてください。次のコマンドを実行します：npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
変更したファイルを教えてください。自動編集されなかったファイルがあれば出力された設定スニペットを見せ、編集前に確認してください。
最後に、The Cartographer を読み込むためエージェントの再起動をリマインドしてください。
```

<br>

<p align="center"><img src="docs/assets/gifs/install.gif" alt="AI エージェントに The Cartographer の setup と doctor を実行してもらう様子" width="90%"></p>

<br>

<table width="100%">
  <tr>
    <th width="30%" align="left">エージェント</th>
    <th width="70%" align="left">プラグイン／セットアップコマンド</th>
  </tr>
  <tr>
    <td>Claude Code</td>
    <td><code>/plugin marketplace add y-wenbin/the-cartographer</code> のあと <code>/plugin install the-cartographer@y-wenbin-the-cartographer</code></td>
  </tr>
  <tr>
    <td>OpenAI Codex</td>
    <td><code>codex plugin marketplace add y-wenbin/the-cartographer</code> のあとプラグイン一覧からインストール</td>
  </tr>
  <tr>
    <td>Cursor / VS Code / Copilot / Antigravity / OpenCode</td>
    <td><code>npx -y @y-wenbin/the-cartographer setup --harness auto --scope global</code></td>
  </tr>
</table>

プラグインはリリース時のバージョンを固定実行するため、プラグインを更新すると最新版になります。その他の導入方法の更新手順は [Harness ガイド](docs/harnesses/README.md#getting-new-versions) を参照してください。

<br>

### 1. CLI をインストールする

すべてのインストーラは展開前に SHA-256 チェックサムを検証します。

**macOS & Linux（x64 / ARM64）**
```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

**Windows PowerShell（x64 / ARM64）**
```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**`npx` で事前インストールなしに実行**
```sh
npx -y @y-wenbin/the-cartographer doctor
```

**ソースからビルド**（Rust 1.80+、Node 20+、`pnpm` が必要）
```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install && pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

動作確認：
```sh
the-cartographer doctor
```

<br>

### 2. リポジトリをインデックスして Explorer を開く

エージェントに頼む場合：
```text
The Cartographer でこのプロジェクトのナレッジグラフを作成し、Explorer を開いてください。
```

<br>

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="ナレッジグラフを構築して Explorer を起動する様子" width="90%"></p>

<br>

手動で実行する場合：
```sh
cd /path/to/your/repo
the-cartographer index
the-cartographer serve
```

ブラウザで <http://127.0.0.1:7420> を開きます。グラフは `.cartographer/graph.db` に保存され、`.git/info/exclude` に自動追記されるため `git status` を汚しません（横の `graph.db.lock` はメモの同時編集を防ぐためのファイルです）。エージェント経由のみで使う場合は `index` を省略しても初回質問時に自動で構築されます。

<br>

### 3. エージェントを接続して最初の質問をする

ワンクリック導入を使っていない場合は、インストール済みのハーネスを自動設定できます（`--dry-run` で事前確認可能）：

```sh
the-cartographer setup --harness auto --scope global
```

*（個別の設定手順は [Harness ガイド](docs/harnesses/README.md) へ。）* 準備ができたら試してみてください：

```text
The Cartographer を使ってこのリポジトリの構造を説明してください。
そのうえで、変更リスクが最も高いシンボルを 3 つ、理由とあわせて挙げてください。
```

サンプルアプリと CI ルールまで約 10 分で試せる手順は [クイックスタートガイド](docs/quickstart_JA.md) をご覧ください。

<br>

---

# ユースケース

### The Cartographer の立ち位置

<table width="100%">
  <tr>
    <th width="46%" align="left">知りたいこと</th>
    <th width="18%" align="center">テキスト検索</th>
    <th width="18%" align="center">LSP</th>
    <th width="18%" align="center">The Cartographer</th>
  </tr>
  <tr><td>この名前はどこに出現する？</td><td align="center">✓</td><td align="center">✓</td><td align="center">✓</td></tr>
  <tr><td>この関数を誰が呼んでいる？</td><td align="center">一部</td><td align="center">✓</td><td align="center">✓</td></tr>
  <tr><td>この変更後にどのテストを回すべき？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>どの UI ボタンがこのコードを呼ぶ？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>1 回のクリックでどのテーブル／イベントに触れる？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>このチケットに属するコードはどれ？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>CI で望ましくない依存経路をブロックできる？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>ファイル横断で安全にリネームできる？</td><td align="center"></td><td align="center">✓</td><td align="center"></td></tr>
</table>

The Cartographer はエディタの LSP を置き換えるのではなく、補完するツールです。

<br>

### ボタンクリックからデータベースまでを一気に追跡

```sh
the-cartographer trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Pay Now ボタンから API ルートを経由してテーブルとイベントまで追跡する様子" width="100%"></p>

1 回の呼び出しで `Pay Now` → `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created` を辿り、関連プロトタイプや E2E テストもあわせて表示します。

<br>

### 必要な文脈と影響範囲をコンパクトに渡す

共有コードを編集する前に、エージェントは `context_pack` で呼び出し元・契約・テーブル・イベント・設計メモ・プロダクト文脈を予算内に収めて取得します。

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="saveOrderRecord の構造化コンテキストを返す context_pack" width="90%"></p>

<br>

さらに `impact_analysis`（または `the-cartographer impact`）で呼び出し・インポート・HTTP ルート・イベントを横断し、影響範囲と関連テストを洗い出します：

<p align="center"><img src="docs/assets/gifs/impact.gif" alt="Explorer でシンボルを検索し Impact ビューで影響範囲と実行すべきテストを確認する様子" width="100%"></p>

[サンプルアプリ](fixtures/product-demo)の `saveOrderRecord` の例：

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

影響シンボルはデフォルトで深さ 3 まで（超える場合は明記）、テストは API 境界を越えるため深さ 10 まで探索します。各リストは 50 件上限で、`totals` には常に全件が入ります。本リポジトリの 6 シンボルでの計測では、影響ファイルを丸ごと読むより `impact_analysis` の方が **6〜70 倍** 短い結果になりました（`detect_file_cycles` では **7.3 倍**）。

<br>

### 「なぜそう書いたか」をコードのそばに残す

`upsert_concept` を使うと、エージェントが設計意図（`why`、`rejected`、`if_broken`、`source`）を `.cartographer/knowledge.yaml` に記録でき、通常のファイル同様にレビューできます。各メモは対象シンボルと実在するコミットに紐づき、コードが変わったり消えたりすると自動で古い（stale）印が付きます：

```json
"stale": true,
"stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at f5c2cb6",
"summary": "[STALE: do not rely on this] saveOrderRecord writes the order before the event goes out."
```

<br>

### マージ前に禁止された依存を CI で止める

`.cartographer/policy.yaml` にアーキテクチャルールを記述します：

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

ローカルや GitHub Actions で `the-cartographer check` を実行すると、違反時に終了コード `1` で正確な経路を出力します。さらに `webb/**` のようなタイプミスで対象が `0` 件になったルールもエラーとして検知します（意図的なら `allow_empty: true` を指定）。デフォルトでは確信度 `0.90` 以上のリンクのみ検査するため（[`min_confidence`](docs/configuration.md#rules) で変更可能）、推測リンクでビルドが落ちることはありません。

<br>

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="UI からデータベースへの直接書き込みを検出する the-cartographer check" width="90%"></p>

<br>

PR 向けには `the-cartographer pr-walkthrough --base main --format md` が分岐元コミットからの構造変化を要約し、`main` が先に進んでいることも知らせます。全 8 例は [ユースケース集](docs/use-cases.md) をご覧ください。

<br>

---

# 仕組み

The Cartographer はプロジェクトを**シンボル**（関数・ボタン・ルート・テーブル・チケット）とその間の**リンク**として表現します。以下の図はいずれもサンプルプロジェクトの実出力です。

- [なぜ SQLite・WAL・FTS5 なのか？](#なぜ-sqlitewalfts5-なのか)
- [多言語のコードが 1 つのグラフになるまで](#多言語のコードが-1-つのグラフになるまで)
- [チケット・機能・デザインの取り込み方](#チケット機能デザインの取り込み方)

<br>

### なぜ SQLite・WAL・FTS5 なのか？

<table width="100%">
  <tr>
    <th width="28%" align="left">要件</th>
    <th width="42%" align="left">選択</th>
    <th width="30%" align="left">トレードオフ</th>
  </tr>
  <tr>
    <td>セットアップ不要・デーモン不要・ログイン不要</td>
    <td><code>the-cartographer</code> に <strong>SQLite</strong> を組み込み、単一ファイル <code>.cartographer/graph.db</code> で完結</td>
    <td>グラフ探索は専用クエリ言語ではなく再帰 SQL を使用</td>
  </tr>
  <tr>
    <td>インデックス更新中も止めずに問い合わせたい</td>
    <td><strong>WAL</strong>（Write-Ahead Log）で書き込みと読み取りを分離</td>
    <td>同時書き込みは 1 つまで。ネットワークドライブではなくローカルディスクが必要</td>
  </tr>
  <tr>
    <td>正確な名前を知らなくても高速検索したい</td>
    <td>グラフと同一トランザクションで更新される <strong>FTS5</strong> 全文索引</td>
    <td>DB ファイルはやや大きくなる。意味検索ではなく語彙検索</td>
  </tr>
</table>

<br>

**SQLite：すべての問い合わせはリンクを辿る。** 1 つのテーブルにシンボル、もう 1 つにリンクを格納します。`orders` への依存を調べるときはインデックスを使ってリンクをホップごとに遡り、ファイル単位で原子的にコミットするため中断しても壊れません。

<p align="center"><img src="docs/assets/gifs/how-graph.gif" alt="SQLite で orders テーブルから呼び出し元とテストへ辿る様子" width="100%"></p>

<br>

**WAL：インデックス更新を誰も待たない。** 新しい行は先行書き込みログへ記録され、読み取り側は直前の完了済みスナップショットを参照し続けるため、ファイル保存直後でもエージェントを待たせません。

<p align="center"><img src="docs/assets/gifs/how-wal.gif" alt="WAL によりインデックス更新中も読み取りを待たせない仕組み" width="100%"></p>

<br>

**FTS5：単語索引ですばやく検索。** 完全一致 → FTS5 単語索引 → 部分一致の順に検索します。23,922 シンボルの検証プロジェクトでは **0.4 ms 未満**（全行スキャンは約 15 ms）でした。

<p align="center"><img src="docs/assets/gifs/how-search.gif" alt="完全一致・FTS5 単語索引・部分一致の検索順序" width="100%"></p>

<br>

### 多言語のコードが 1 つのグラフになるまで

どの言語でも同じ 5 ステップの決定論的パイプラインで処理します（ビルド不要・AI モデル不使用）：

<p align="center"><img src="docs/assets/gifs/how-pipeline.gif" alt="ファイルから SQLite グラフまでの 5 ステップ" width="100%"></p>

1. **ファイル探索** — gitignore 対象、ビルド出力、未変更ファイルをスキップ。
2. **言語判定** — 拡張子に加え、曖昧な `.h` や `.m` は先頭行も確認。
3. **構造解析** — [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) でシンボル・インポート・呼び出しを抽出。
4. **名前解決** — 確信度付きでファイル間の呼び出しを接続。
5. **レイヤー結合** — フレームワーク規約でルート・テーブル・イベント・UI を連結。

<br>

**異なる言語は共有コントラクトで繋がる。** TypeScript から Python の関数を直接呼ぶことはできませんが、双方が `POST /api/orders`・`orders`・`order.created` を参照します。これらを独立したノードとして両側を結びます。

<p align="center"><img src="docs/assets/gifs/how-languages.gif" alt="TypeScript・Python・Go が共通のルート・イベント・テーブルで繋がる様子" width="100%"></p>

<br>

<details>
<summary><strong>呼び出し解決のルールと確信度</strong></summary>

<br>

同名の関数は多いため、最も近いスコープから順に確認し、確信度を記録します：

<p align="center"><img src="docs/assets/gifs/how-resolve.gif" alt="呼び出し解決の優先順位と確信度" width="100%"></p>

<table width="100%">
  <tr>
    <th width="56%" align="left">ソース上の根拠</th>
    <th width="20%" align="right">確信度</th>
    <th width="24%" align="left">ラベル</th>
  </tr>
  <tr><td>同一スコープ内の宣言、または同一ファイル内の型のメソッド</td><td align="right">0.95</td><td>確実 (Certain)</td></tr>
  <tr><td>明確なインポート、または他ファイルの既知の型のメソッド</td><td align="right">0.90</td><td>確実 (Certain)</td></tr>
  <tr><td>名前は一致するが、レシーバ型やインポートが不明確</td><td align="right">0.60 – 0.72</td><td>推測 (Inferred)</td></tr>
  <tr><td>複数候補が同等に一致</td><td align="right">0.40</td><td>曖昧 (Ambiguous)</td></tr>
</table>

どれにも当てはまらない場合はリンクを張りません（誤ったリンクは見落としより危険なため）。代わりに `unresolved_calls` へ理由（`unexported_target`、`cross_language`、`external_module`、`builtin_method`、`common_name`、`other_symbol`、`ambiguous`）付きで記録します。コンパイラレベルの精度が必要な場合は [SCIP インデックス](docs/configuration.md#scip-indexes) を取り込めます。

</details>

<details>
<summary><strong>ファイル保存時の差分更新と速度</strong></summary>

<br>

変更されたファイルだけを再解析し、保存済みの参照情報からファイル間リンクを再構築するため、差分更新の結果は新規インデックスと完全に一致します。

<table width="100%">
  <tr>
    <th width="50%" align="left">Apple Silicon Mac（ステップ 1–4）</th>
    <th width="25%" align="right">読み込みファイル数</th>
    <th width="25%" align="right">所要時間</th>
  </tr>
  <tr><td>本リポジトリ（初回）</td><td align="right">257</td><td align="right">約 0.34 秒</td></tr>
  <tr><td>本リポジトリ（1 ファイル編集後）</td><td align="right">1</td><td align="right">約 0.20 秒</td></tr>
  <tr><td>大規模プロジェクト（初回）</td><td align="right">2,156</td><td align="right">約 3.3 秒</td></tr>
</table>

MCP への問い合わせごとに変更ファイルを自動更新し、構文エラーや深すぎるネストで一部しか読めなかったファイルも明示します。

</details>

<br>

### チケット・機能・デザインの取り込み方

チケット・機能・デザインもグラフ内のノードとして、以下の 4 箇所から取り込まれます：

<p align="center"><img src="docs/assets/gifs/how-links.gif" alt="コミット・コメント・product.yaml・チケット管理をグラフに取り込む流れ" width="100%"></p>

<br>

<table width="100%">
  <tr>
    <th width="24%" align="left">情報源</th>
    <th width="42%" align="left">行うこと</th>
    <th width="34%" align="left">結ばれる関係</th>
  </tr>
  <tr><td>コミットメッセージ</td><td>チケット ID を記載（例：<code>SHOP-12 Save each order once</code>）</td><td>チケット → 変更ファイル・関数</td></tr>
  <tr><td>コード内コメント</td><td><code>// @ticket SHOP-12</code> や Figma / Framer の URL を記載</td><td>チケット／デザイン → 該当コード</td></tr>
  <tr><td><a href="docs/configuration.md#features"><code>.cartographer/product.yaml</code></a></td><td>ルート・フォルダ・ボタンで機能を定義</td><td>機能 → コード・デザイン・仕様・チケット</td></tr>
  <tr><td><a href="docs/configuration.md#tickets">チケット管理ツール</a></td><td><code>the-cartographer sync-tickets</code> を実行（JSON/YAML/CSV、GitHub Issues、独自スクリプト）</td><td>チケット名・状態・機能</td></tr>
</table>

最初の 2 つは設定不要です。`product.yaml` は関数一覧ではなくセレクタで定義するため、該当パスに増えたコードも自動で機能に紐づきます。

<br>

<details>
<summary><strong>コミットが 1 つの関数に正確に紐づく仕組み</strong></summary>

<br>

Git の差分ハンクと関数の行範囲が重なる部分を紐づけます（デフォルトは直近 200 コミット。[`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code) で変更可能）。

<p align="center"><img src="docs/assets/gifs/how-commit.gif" alt="差分ハンクと save_order の行範囲の重なりから SHOP-12 を紐づける図" width="100%"></p>

</details>

<br>

---

## 正直な制約事項

- **静的解析のみ** — プログラムを実行しないため、動的に組み立てられる呼び出しは見落とすことがあります。
- **厳格な確実性基準** — スコープ・インポート・明示的な型から裏付けられるリンクのみ「確実」とします。通常関数の戻り値、ループ／クロージャ変数、分割代入や配列要素、ユニオン型、型注釈のない引数、エイリアス付きインポート（`import { save as store }`）、インターフェースの実装振り分け、ラッパー関数（`asyncHandler(save)`）などは推測・曖昧・未解決のまま残ります。コンパイラ精度が必要なら [SCIP インデックス](docs/configuration.md#scip-indexes) を併用してください。
- **呼び出し元 0 件 ≠ 未使用** — 特定できない呼び出しは件数のみ記録するため、呼び出し元が空でもデッドコードとは限りません。
- **呼び出しベースの影響分析** — シグネチャの型参照のみを行う関数は影響一覧に含まれません。
- **CI の全テストは維持してください** — 推奨テストはグラフ上で可視な経路のみに基づきます。

<br>

---

## ドキュメント

<table width="100%">
  <tr>
    <th width="26%" align="left">ガイド</th>
    <th width="74%" align="left">内容</th>
  </tr>
  <tr><td><a href="docs/quickstart_JA.md">クイックスタート</a></td><td>ゼロから約 10 分でグラフ作成・エージェント接続・CI ルール導入まで</td></tr>
  <tr><td><a href="docs/use-cases.md">ユースケース</a></td><td>実出力付きの 8 つの実践ワークフロー</td></tr>
  <tr><td><a href="docs/explorer.md">Explorer</a></td><td>全ビューの解説・スクリーンショット・ショートカット</td></tr>
  <tr><td><a href="docs/cli-reference.md">CLI リファレンス</a></td><td>全コマンド・フラグ・環境変数</td></tr>
  <tr><td><a href="docs/mcp-reference.md">MCP リファレンス</a></td><td>19 ツール・4 プロンプト・4 リソース・HTTP デーモン設定</td></tr>
  <tr><td><a href="docs/configuration.md">設定ガイド</a></td><td>機能（<code>product.yaml</code>）・ポリシー（<code>policy.yaml</code>）・チケット・デザイン・SCIP</td></tr>
  <tr><td><a href="docs/harnesses/README.md">Harness ガイド</a></td><td>Claude Code / Antigravity / Codex / Cursor / OpenCode / DeepSeek 設定手順</td></tr>
  <tr><td><a href="docs/troubleshooting.md">トラブルシューティング</a></td><td>よくある問題と解決策</td></tr>
  <tr><td><a href="docs/migrating-from-codegraph.md">CodeGraph からの移行</a></td><td>名称変更で変わった点とそのまま動く点</td></tr>
  <tr><td><a href="SECURITY.md">セキュリティ</a></td><td>ローカル信頼モデル・<code>--read-only</code>・チェックサム検証</td></tr>
</table>

<br>

---

## コントリビューション

バグ報告・アイデア・Pull Request はいつでも歓迎です。PR の前に [CONTRIBUTING.md](CONTRIBUTING.md) を読み、テスト一式を実行してください：

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

<br>

## 謝辞

本プロジェクトは、以下の AI コーディングアシスタントの助けを借りて制作されました：

<p align="left">
  <img height="32" alt="Anthropic" src="https://github.com/user-attachments/assets/7978b6b8-a03b-4db6-b4ca-2f643b3c99d7" />&nbsp;&nbsp;&nbsp;
  <img height="32" alt="Gemini" src="https://github.com/user-attachments/assets/5b64a424-3410-49d0-9e75-34bd57168433" />
</p>

<br>

---

# ライセンス

The Cartographer は [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のデュアルライセンスで提供されます。
