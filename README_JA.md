<p align="center">
  <img src="docs/assets/images/codegraph-banner-ja.png" alt="CodeGraph：無料・システム非依存・ローカル完結の知識グラフを、あなたとエージェントに" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/CodeGraph/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/CodeGraph?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/CodeGraph/releases"><img alt="バージョン" src="https://img.shields.io/github/v/release/y-wenbin/CodeGraph?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/codegraph"><img alt="npm インストール数" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fcodegraph?style=flat&color=2a49c9&label=installs"></a>
  <img alt="MCP ツール 19 種" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 言語" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="ライセンス：MIT または Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

**表示中の言語：**

| 🌐 | [English](README.md) | [简体中文](README_ZH.md) | **日本語** |
| :---: | :---: | :---: | :---: |

<p align="center">
  <img src="docs/assets/images/codegraph-cover.png" alt="ダークテーマとライトテーマで Ring・Web・Impact ビューを表示する CodeGraph Explorer" width="100%">
</p>

**目次**

| このページの目次 | | | | | |
| :---: | :---: | :---: | :---: | :---: | :---: |
| [概要](#概要) | [デモ](#デモ) | [クイックスタート](#クイックスタート) | [ユースケース](#ユースケース) | [仕組み](#仕組み) | [ライセンス](#ライセンス) |
| **主要リンク** | | | | | |
| [設定](docs/configuration.md) | [Explorer](docs/explorer.md) | [CLI](docs/cli-reference.md) | [MCP ツール](docs/mcp-reference.md) | [トラブルシューティング](docs/troubleshooting.md) | [クイックスタート](docs/quickstart_JA.md) |

---

# 概要

**CodeGraph は、あなたとエージェントのための、無料・システム非依存・ローカル完結の知識グラフです。**

プロダクトをつくることは、コードベースだけを理解することではありません。チケット管理ツールやデザイン、プロトタイプ、設計上の判断といった外部システムの文脈もあわせて捉える必要があります。

こうしたプロダクトの文脈をコードと結びつけることで、開発者も AI コーディングエージェントも「このコードがどの機能につながり、何に依存し、変更すると何が壊れうるか」を編集前に正確に把握できるようになります。

CodeGraph はリポジトリを一度読み取り、その知識をローカルの SQLite グラフとして常に最新に保ちます。

## CodeGraph の特徴

**無料。** CodeGraph は MIT または Apache-2.0 ライセンスのオープンソースで、アカウント登録も要りません。

**システム非依存。** CodeGraph は特定の開発スタックを押しつけるのではなく、いま使っているプロダクト開発の仕組みに寄り添うことを目指しています。16 言語に対応し、Claude Code、Google Antigravity、Codex CLI、Cursor、OpenCode、DeepSeek Harness など、MCP やシェルが使える好みの AI ハーネスに組み込めます。

チケット管理やデザインツールを使ってプロダクトを開発している場合、CodeGraph は機能の端から端までをつなげます。

```text
チケット → 機能 → デザイン → ボタン → ハンドラー → ルート → サービス → テーブル／イベント → E2E テスト
```

コードだけを扱うリポジトリなら、上記の外側の層は出さず、純粋なコードのグラフだけを構築します。

**ローカル完結。** 単一のネイティブバイナリとローカル SQLite データベースだけで動き、クラウドサービスもテレメトリもありません。作業内容はすべて手元に残ります。

**あなたとエージェントのために。** エージェント、人、CI が同じグラフを参照します。AI エージェントは MCP（stdio / HTTP 対応、全 19 ツール）からトークン予算内に収まった JSON を受け取り、人はバイナリ内蔵の Explorer で全体を視覚的に探索し、CI は `codegraph check` でマージ前にルール違反を検知します。

**すべてのリンクに出どころがあります。** 構文解析、フレームワークルール、git 履歴、プロダクト定義、あるいはコミットで裏付けられたエージェント知識（対象コードが変わると自動で古い印が付く）のいずれに由来するかを明示します。

| 開発者からのメッセージ | |
| :---: | :--- |
| <img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br>[y-wenbin](https://github.com/y-wenbin) | *「CodeGraph はもともと自分用のツールとして作り始めましたが、やがてオープンソースとして公開することに決めました。皆さんのプロダクト開発が少しでも快適になり、役に立てば嬉しく思います。CodeGraph は [Graphify](https://github.com/Graphify-Labs/graphify) や [Archify](https://github.com/tt-a1i/archify) といった GitHub プロジェクトからインスピレーションを得ていますが、実装やアプローチは異なります。ぜひそれぞれのリポジトリも訪れて、ご自身の用途に最も合うものを比べてみてください。私自身まだプロダクトづくりを学んでいる途中ですので、CodeGraph をより良くするための建設的なフィードバックを心から歓迎します！」* |

---

# デモ

<p align="center">
  <a href="docs/assets/video/codegraph-walkthrough-ja.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="Explorer でシンボルを検索して選択し、Impact を開くと影響を受ける 26 個のシンボルと 8 個のテストが表示される様子" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/codegraph-walkthrough-ja.mp4">ウォークスルー動画を見る（75 秒、日本語字幕、音声なし）</a></p>

## 自分で探索してみる

Explorer は `codegraph` バイナリにそのまま組み込まれているため、追加インストールは不要です。要約だけで終わらせず、リポジトリ内のすべてのシンボルを 3 つのレイアウトで切り替えながら眺められます。**Ring** は依存関係、**Web** はまとまり、**Tree** は土台と階層を示します。

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Ring・Web・Tree の 3 つのレイアウト間を滑らかに切り替えるマップ" width="100%"></p>

| ビュー | 答えられる質問 |
| --- | --- |
| **Map** | このコードベースはどう組み立てられているか？ |
| **Data** | 各テーブルやイベントを読み書きしているのは何か？ |
| **Product** | すべての機能にデザイン・実装・テストがそろっているか？ |
| **Health** | 壊れやすい箇所はどこか？ |
| **Changes** | この作業で構造はどう変わったか？ |
| **Links** | このシンボルと直接つながっているのは何か？ |
| **Flow** | 実行すると順番に何が起きるか？ |
| **Impact** | ここを変えると何が影響を受けるか？ |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="全シンボルとファイル間の依存関係を示す CodeGraph Explorer の Ring レイアウト" width="100%">
  </picture>
</p>

全 8 ビューのスクリーンショットとショートカット一覧は [Explorer ガイド](docs/explorer.md)（英語）をご覧ください。

---

# クイックスタート

### コーディングエージェントに追加する

ワンクリックで追加できます。事前のインストールは不要です（Node.js 18 以降が必要）。

<a href="https://cursor.com/en/install-mcp?name=codegraph&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi9jb2RlZ3JhcGgiLCJtY3AiXX0%3D"><img alt="CodeGraph を Cursor に追加" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522codegraph%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fcodegraph%2522%252C%2522mcp%2522%255D%257D"><img alt="CodeGraph を VS Code にインストール" src="https://img.shields.io/badge/VS%20Code-Install%20CodeGraph-2a49c9?style=for-the-badge" height="28"></a>

または、次のプロンプトをエージェントに貼り付けてください。

```text
CodeGraph をインストールしてください。実行するコマンド：npx -y @y-wenbin/codegraph setup --harness auto --scope global
変更したファイルを教えてください。変更されなかったファイルがあれば、表示された設定例を見せて、編集する前に私に確認してください。
最後に、CodeGraph を読み込むためにエージェントを再起動するよう知らせてください。
```

<p align="center"><img src="docs/assets/gifs/install.gif" alt="Claude Code に CodeGraph のインストールを頼むと、手順の確認、インストール、接続、動作確認まで自動で進む様子" width="90%"></p>

### 1. インストール

どのインストーラーも、展開前に GitHub Releases の SHA-256 チェックサムを検証します。

**macOS・Linux（x64 / ARM64）**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
```

**Windows（PowerShell、x64 / ARM64 対応）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.ps1 | iex
```

**事前インストール不要で `npx` から試す**

```sh
npx -y @y-wenbin/codegraph doctor
```

**ソースからビルド**（Rust 1.80 以降、Node 20 以降、`pnpm` が必要）

```sh
git clone https://github.com/y-wenbin/CodeGraph.git
cd CodeGraph
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/codegraph-cli
```

動作確認：

```sh
codegraph doctor
```

### 2. インデックスを作成して開く

エージェントに頼みます。

```text
CodeGraph でこのプロジェクトの知識グラフを作成し、Explorer を開いてください。
```

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="Claude Code に知識グラフの作成を頼むと、デザインの読み取り、コードのインデックス作成、関連付けを経て Explorer が開く様子" width="90%"></p>

自分で実行することもできます。

```sh
cd /path/to/your/repo
codegraph index
codegraph serve
```

ブラウザーで <http://127.0.0.1:7420> を開きます。`.codegraph/graph.db` は自動で `.git/info/exclude` に登録されるため、`git status` を汚しません。

### 3. コーディングエージェントを接続する

インストール済みのハーネスを自動検出し、既存設定を保ったまま接続できます。

```sh
codegraph setup --harness auto --scope global
```

先に変更予定のファイルを確認したい場合は `--dry-run` を付けてください。ツールごとの手順：

- **Claude Code**：`claude mcp add --scope user codegraph -- codegraph mcp`（または `codegraph setup --harness claude-code --scope global` で `~/.claude.json` に安全に追記）
- **Google Antigravity / Codex / Cursor / VS Code / OpenCode / DeepSeek Harness**：詳しくは[ハーネスガイド](docs/harnesses/README.md)（英語）へ

### 4. 最初の質問をしてみる

次のプロンプトをエージェントに貼り付けてみてください。

```text
CodeGraph を使って、このリポジトリの構成を説明してください。
そのうえで、変更のリスクが最も高いシンボルを 3 つ、理由とともに教えてください。
```

サンプルアプリと最初の CI ルールまで試せる約 10 分のガイドは[クイックスタート全文](docs/quickstart_JA.md)にあります。

---

# ユースケース

### 何を知りたいですか？

| 知りたいこと | テキスト検索 | 言語サーバー | CodeGraph |
| --- | :---: | :---: | :---: |
| この名前はどこにあるか | ✓ | ✓ | ✓ |
| この関数を呼び出しているのはどこか | 一部 | ✓ | ✓ |
| 変更のあと、どのテストを実行すべきか | | | ✓ |
| どのボタンがこのコードを動かすか | | | ✓ |
| 1 回のクリックでどのテーブル／イベントに触れるか | | | ✓ |
| このチケットに関係するコードはどれか | | | ✓ |
| 許可していない依存を CI で止められるか | | | ✓ |
| このシンボルを安全に一括リネームできるか | | ✓ | |

CodeGraph はエディターと並べて使う道具であり、言語サーバーの代わりではありません。

### クリックからデータベースまでたどる

```sh
codegraph trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Pay Now ボタンから API ルート、orders テーブル、order.created イベントまでを順に再生する Flow ビュー" width="100%"></p>

1 回の問い合わせで、`handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created` の流れと、紐づくデザインや E2E テストをまとめて確認できます。

### トークン予算内で必要な文脈だけをエージェントに渡す

共有コードを編集する前に、`context_pack` と `impact_analysis` で呼び出し元・契約・テーブル・イベント・ADR メモ・プロダクト文脈を過不足なく渡せます。

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="saveOrderRecord を変更する前に知るべきことをたずねると、context_pack が 295 トークンで呼び出し元・テーブル・イベント・画面・機能・チケットと、テストがないことを返す様子" width="90%"></p>

### 望ましくない依存をマージ前に止める

`.codegraph/policy.yaml` にアーキテクチャのルールを書きます。

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

ローカルや CI で `codegraph check` を実行すると、違反があれば終了コード `1` で具体的な経路を表示します。

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="変更がアーキテクチャのルールに合っているかをたずねると、web 配下の saveDraft が orders テーブルへ直接書き込んでいることを codegraph check が見つける様子" width="90%"></p>

PR 構造ウォークスルー、ADR メモ、オフライン HTML エクスポートを含む全 8 件の実例は[ユースケース](docs/use-cases.md)（英語）をご覧ください。

---

## 仕組み

CodeGraph は、プロジェクトを 1 つのグラフにします。**シンボル**（関数、ボタン、ルート、テーブル、チケット）と、その間の**つながり**です。ここでは、グラフの保存方法、異なる言語のコードのつなぎ方、チケットや機能の加え方を説明します。

図に出てくる名前、つながり、確信度は、2 つの小さなサンプルプロジェクトで CodeGraph が実際に出力したものです。

- [なぜ SQLite、WAL、FTS5 なのか？](#なぜ-sqlitewalfts5-なのか)
- [さまざまな言語のコードが、どう 1 つのグラフになる？](#さまざまな言語のコードがどう-1-つのグラフになる)
- [チケット、機能、デザインは、どうグラフに加わる？](#チケット機能デザインはどうグラフに加わる)

### なぜ SQLite、WAL、FTS5 なのか？

グラフは手元のマシンに置き、数ミリ秒で答え、エージェント、Explorer、CI が同時に使えなければなりません。そこで、次の 3 つを選びました。

| 必要なこと | 選んだもの | その代わりに |
| --- | --- | --- |
| インストールも起動もサインインも不要 | **SQLite** は `codegraph` 本体に組み込まれ、グラフは `.codegraph/graph.db` という 1 つのファイルです | つながりをたどるには再帰クエリが必要です。グラフデータベースには専用の問い合わせ言語があります |
| 更新中でもグラフを読める | **WAL**（先行書き込みログ）は、完了するまで新しい変更を別のファイルに置きます | 書き込みは一度に 1 つだけ。ファイルはネットワークドライブではなくローカルディスクに置く必要があります |
| 正確な名前を知らなくても探せる | **FTS5** は SQLite 標準の単語索引で、グラフと同じトランザクションで更新されます | データベースのファイルが大きくなり、意味による検索はできません |

**SQLite：質問が、つながりをたどる。** シンボルの表と、つながりの表があります。`orders` に依存するものを探すとき、SQLite はまず `orders` を指すつながりを、次にそれらを指すつながりを調べます。索引があるので、該当する行に直接たどり着きます。

<p align="center"><img src="docs/assets/gifs/how-graph-ja.gif" alt="つながりの表とグラフ。orders テーブルに依存するものを調べると、1 段目で save_order と SendReceipt、2 段目で create_order と test_save_order が見つかる" width="100%"></p>

ファイルもまとめて保存します。シンボルと「完了」の印を 1 つのトランザクションで書き込むので、索引作成が途中で止まっても、半分だけ保存されたファイルは残りません。

**WAL：インデクサーを待たなくてよい。** WAL がないと、読み取り中のプログラムが書き込みを止めることがあり、その逆も起こります。WAL があれば、新しい行はログに入り、読む側には最後に完了した版が見え続けます。保存したばかりのファイルを処理している間も、エージェントは質問できます。

<p align="center"><img src="docs/assets/gifs/how-wal-ja.gif" alt="インデクサーがログに行を追加し、あとで SQLite がログを本体にコピーする。エージェント、Explorer、codegraph check は両方を読む。時系列の図では、WAL なしの質問は待たされ、WAL ありではすぐに答えが返る" width="100%"></p>

**FTS5：単語から引く。** FTS5 は本の巻末にある索引と同じで、単語ごとに、それを使うシンボルが並んでいます。CodeGraph は、まず完全に一致する名前、次に単語の索引、結果に空きがあれば名前の一部、という順に探します。

<p align="center"><img src="docs/assets/gifs/how-search-ja.gif" alt="orders を検索した結果。完全一致は 100 点、単語の索引で見つかった 6 件は 50 点、名前の一部が一致した 2 件は 10 点" width="100%"></p>

23,922 個のシンボルがあるテスト用プロジェクトでは、単語を引くのに 0.4 ミリ秒もかかりませんでした。全行を読むと約 15 ミリ秒でした。

### さまざまな言語のコードが、どう 1 つのグラフになる？

どの言語のファイルも、同じ 5 つの手順を通ります。ビルドも AI モデルも使わないので、同じコードからは必ず同じグラフができます。

<p align="center"><img src="docs/assets/gifs/how-pipeline-ja.gif" alt="ファイルからグラフまでの 5 つの手順。ファイルを探す、言語を選ぶ、Tree-sitter で構造を読む、ファイルをまたいで名前をつなぐ、ルールで層をつなぐ。結果は .codegraph/graph.db に保存される" width="100%"></p>

1. **ファイルを探す。** git の無視対象、ビルド用フォルダ、変更のないファイルは飛ばします。
2. **言語を選ぶ。** 拡張子で決まります。`.h` と `.m` は複数の言語で使われるため、ファイルの冒頭も確認します。
3. **構造を読む。** [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) が各ファイルを構文木に変えます。CodeGraph はシンボルを保存し、次の手順のためにすべてのインポートと呼び出しを書き留めます。
4. **名前をつなぐ。** それぞれの呼び出しを、それが指すシンボルに結び付けます。
5. **層をつなぐ。** ルールでルート、テーブル、イベント、ボタンを見つけます。

**違う言語は、共有しているもので出会う。** TypeScript から Python の関数は直接呼べませんが、どちらにも `POST /api/orders` が出てきます。CodeGraph はこのルートも 1 つのシンボルとして扱い、両側をつなぎます。テーブルとイベントも同じです。

<p align="center"><img src="docs/assets/gifs/how-languages-ja.gif" alt="TypeScript、Python、Go のファイルとグラフ。TypeScript の pay と Python の create_order はルート POST /api/orders で出会い、Python と Go はイベント order.created とテーブル orders で出会う" width="100%"></p>

<details>
<summary><strong>呼び出しがどの関数を指すか、どう判断する？</strong></summary>

<br>

同じ名前の関数はたくさんあるので、CodeGraph はいちばん近い場所から順に探します。どのつながりにも、見つけた方法と確信度が記録されます。どの手がかりにも合わなければ、つなぎません。間違ったつながりより、足りないつながりのほうが気付きやすいからです。

<p align="center"><img src="docs/assets/gifs/how-resolve-ja.gif" alt="save_order の呼び出しについて、同じファイル、インポート先、対象の名前、同じフォルダに 1 つ、プロジェクトに 1 つ、の順に確認する。2 番目で見つかり、確信度は 0.90" width="100%"></p>

コンパイラ並みの精度が必要なら、[SCIP インデックス](docs/configuration.md#scip-indexes)を取り込めます。

</details>

<details>
<summary><strong>ファイルを保存すると、何が起きる？</strong></summary>

<br>

読み直すのは、変更したファイルだけです。ほかのファイルのインポートと呼び出しはすでにデータベースにあるので、ファイル間のつながりはそこから作り直します。結果は、最初から索引を作ったときと同じです。

| Apple Silicon の Mac で測定 | 読んだファイル | 索引の時間 |
| --- | ---: | ---: |
| このリポジトリ、初回 | 141 | 約 0.14 秒 |
| このリポジトリ、1 ファイル変更後 | 1 | 約 0.08 秒 |
| より大きなプロジェクト、初回 | 2,156 | 約 3.3 秒 |

この時間は手順 1 から 4 までのものです。手順 5 にはもう少しかかり、1 ファイル変更後のコマンド全体では約 0.17 秒でした。

</details>

### チケット、機能、デザインは、どうグラフに加わる？

チケット、機能、デザインもシンボルです。CodeGraph は 4 つの場所からそれらを見つけ、関係するコードにつなぎます。

<p align="center"><img src="docs/assets/gifs/how-links-ja.gif" alt="コメント、product.yaml、チケット管理ツール、コミットメッセージから、Figma のデザイン、Checkout 機能、チケット SHOP-12 へ。そこから、関係する画面、ボタン、ルート、関数につながる" width="100%"></p>

| 場所 | すること | つながるもの |
| --- | --- | --- |
| コミットメッセージ | `SHOP-12 Save each order once` のようにチケット ID を書く | チケットと、変更したファイルや関数 |
| コードのコメント | `// @ticket SHOP-12` と書く。または Figma や Framer の URL を貼る | チケットやデザインと、そのコード |
| [`.codegraph/product.yaml`](docs/configuration.md#features) | 機能に名前を付け、ルート、フォルダ、ボタンを並べる | 機能と、そのコード、デザイン、仕様書、チケット |
| [チケット管理ツール](docs/configuration.md#tickets) | `codegraph sync-tickets` を実行する。JSON、YAML、CSV の書き出し、GitHub Issues、自作のスクリプトが使えます | 各チケットのタイトルと状態、対応する機能 |

最初の 2 つに設定は要りません。まずはそこから始めて、機能はあとで追加できます。

コメントは、ファイルを保存すると自動で読み込まれます。コミットメッセージは `codegraph index` を実行したときに読み込まれます。

`product.yaml` は、決まった関数の一覧ではなく、ルート、フォルダ、ボタンで機能を表します。その場所に新しく加えたコードは、自動でその機能に入ります。

<details>
<summary><strong>コミットから、どうやって 1 つの関数がわかる？</strong></summary>

<br>

Git は各コミットで変更された行を記録し、グラフは各関数がどの行にあるかを知っています。両者が重なるところに、CodeGraph がつながりを加えます。

<p align="center"><img src="docs/assets/gifs/how-commit-ja.gif" alt="コミット SHOP-12 は api/store.py の 2 行目を変更した。1 から 3 行目は save_order なので、この関数がチケットにつながる。6 から 7 行目の total はつながらない" width="100%"></p>

変更された行は、現在のコードと照らし合わせます。そのため、あとでコードが移動していると、古いコミットのつながりはずれることがあります。読み込むのは、標準で直近 200 件のコミットです。件数は [`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code) で変更できます。

</details>

つながったあとは、どちらからでも質問できます。`codegraph ticket SHOP-12` はチケットに関わるコードを、`codegraph impact save_order` は変更が影響しそうな範囲を表示します。

## 対応言語（16 言語）

TypeScript（`.ts`/`.tsx`）、JavaScript（`.js`/`.jsx`）、Java、Python、Go、Rust、R、C++、C、C#、Swift、MATLAB、Ruby、Kotlin、PHP、Rattle（`.rt`）。

## 限界について（正直な補足）

- CodeGraph は静的解析であり、コードを実行しないため、実行時に動的に組み立てられる呼び出しは見落とす場合があります。
- 一部のリンクは推測に基づき、出どころと確信度が明記されます。コンパイラ並みの精度が必要な場合は [SCIP インデックス](docs/configuration.md#scip-indexes)を取り込めます。
- テスト提案はグラフ上で辿れる範囲に限られるため、CI では引き続き全テストを実行してください。

## ドキュメント

| ガイド | 内容 |
| --- | --- |
| [クイックスタート](docs/quickstart_JA.md) | 約 10 分で最初のグラフ・エージェント接続・CI ルールまで体験 |
| [ユースケース](docs/use-cases.md)（英語） | 実際の出力付き 8 つの実践例 |
| [Explorer](docs/explorer.md)（英語） | 全 8 ビューの解説・スクリーンショット・ショートカット |
| [CLI リファレンス](docs/cli-reference.md)（英語） | 全コマンド・オプション・環境変数 |
| [MCP リファレンス](docs/mcp-reference.md)（英語） | 19 ツール・4 プロンプト・4 リソース・HTTP デーモン |
| [設定](docs/configuration.md)（英語） | 機能・ルール・チケット・デザイン・SCIP の設定 |
| [ハーネスガイド](docs/harnesses/README.md)（英語） | Claude Code・Antigravity・Codex・Cursor・OpenCode・DeepSeek への接続 |
| [トラブルシューティング](docs/troubleshooting.md)（英語） | よくある問題と解決策 |
| [セキュリティ](SECURITY.md)（英語） | ローカル完結の信頼モデル・`--read-only`・チェックサム検証 |

---

## コントリビューション

バグ報告、改善提案、プルリクエストを歓迎します。はじめに [CONTRIBUTING.md](CONTRIBUTING.md) に目を通し、次のコマンドでテストを実行してください。

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

# ライセンス

CodeGraph は [MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のデュアルライセンスです。いずれかを選択して利用できます。
