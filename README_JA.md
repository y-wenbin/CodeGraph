<p align="center">
  <img src="docs/assets/images/codegraph-banner.png" alt="CodeGraph シロフクロウのバナー" width="440">
</p>

<p align="center"><strong>プロダクトの構築と出荷を支える、無料・ローカル完結・システム非依存のナレッジグラフ。</strong></p>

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

| このページの目次 | | | | |
| :---: | :---: | :---: | :---: | :---: |
| [概要](#概要) | [デモ](#デモ) | [クイックスタート](#クイックスタート) | [ユースケース](#ユースケース) | [ライセンス](#ライセンス) |
| **主要リンク** | | | | |
| [設定](docs/configuration.md) | [Explorer](docs/explorer.md) | [CLI](docs/cli-reference.md) | [MCP ツール](docs/mcp-reference.md) | [トラブルシューティング](docs/troubleshooting.md) |

---

# 概要

プロダクトをつくることは、コードベースだけを理解することではありません。チケット管理ツールやデザイン、プロトタイプ、設計上の判断といった外部システムの文脈もあわせて捉える必要があります。

こうしたプロダクトの文脈をコードと結びつけることで、開発者も AI コーディングエージェントも「このコードがどの機能につながり、何に依存し、変更すると何が壊れうるか」を編集前に正確に把握できるようになります。

CodeGraph はリポジトリを一度読み取り、その知識をローカルの SQLite グラフとして常に最新に保ちます。

## CodeGraph の特徴

**環境やツールに縛られないこと。** CodeGraph は特定の開発スタックを押しつけるのではなく、いま使っているプロダクト開発の仕組みに寄り添うことを目指しています。

チケット管理やデザインツールを使ってプロダクトを開発している場合、CodeGraph は機能の端から端までをつなげます。

```text
チケット → 機能 → デザイン → ボタン → ハンドラー → ルート → サービス → テーブル／イベント → E2E テスト
```

コードだけを扱うリポジトリなら、上記の外側の層は出さず、純粋なコードのグラフだけを構築します。

**エージェント、人、CI が同じグラフを参照します。** AI エージェントは MCP（stdio / HTTP 対応、全 19 ツール）からトークン予算内に収まった JSON を受け取り、人はバイナリ内蔵の Explorer で全体を視覚的に探索し、CI は `codegraph check` でマージ前にルール違反を検知します。

**すべてのリンクに出どころがあります。** 構文解析、フレームワークルール、git 履歴、プロダクト定義、あるいはコミットで裏付けられたエージェント知識（対象コードが変わると自動で古い印が付く）のいずれに由来するかを明示します。

**すべて手元のマシンで完結します。** 単一のネイティブバイナリとローカル SQLite データベースだけで動き、クラウドサービスもアカウントもテレメトリもありません。Claude Code、Google Antigravity、Codex CLI、Cursor、OpenCode、DeepSeek Harness など好みの AI ハーネスにプラグインとして組み込め、作業内容はすべて手元に残ります。

| 開発者からのメッセージ | |
| :---: | :--- |
| <img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br>[y-wenbin](https://github.com/y-wenbin) | *「CodeGraph はもともと自分用のツールとして作り始めましたが、やがてオープンソースとして公開することに決めました。皆さんのプロダクト開発が少しでも快適になり、役に立てば嬉しく思います。CodeGraph は [Graphify](https://github.com/Graphify-Labs/graphify) や [Archify](https://github.com/tt-a1i/archify) といった GitHub プロジェクトからインスピレーションを得ていますが、実装やアプローチは異なります。ぜひそれぞれのリポジトリも訪れて、ご自身の用途に最も合うものを比べてみてください。私自身まだプロダクトづくりを学んでいる途中ですので、CodeGraph をより良くするための建設的なフィードバックを心から歓迎します！」* |

---

# デモ

<p align="center">
  <a href="docs/assets/video/codegraph-walkthrough-ja.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="Explorer でシンボルを検索して選択し、Impact を開くと影響を受ける 25 個のシンボルと 7 個のテストが表示される様子" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/codegraph-walkthrough-ja.mp4">ウォークスルー動画を見る（68 秒、日本語字幕、音声なし）</a></p>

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

```sh
cd /path/to/your/repo
codegraph index
codegraph serve
```

ブラウザーで <http://127.0.0.1:7420> を開きます。`.codegraph/graph.db` は自動で `.git/info/exclude` に登録されるため、`git status` を汚しません。

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="codegraph index で 131 ファイルを解析し、続けて codegraph serve を起動する様子" width="82%"></p>

### 3. コーディングエージェントを接続する

インストール済みのハーネスを自動検出し、既存設定を保ったまま接続できます。

```sh
codegraph setup --harness auto --scope global
```

先に変更予定のファイルを確認したい場合は `--dry-run` を付けてください。ツールごとの手順：

- **Claude Code**：`claude mcp add --scope user codegraph -- codegraph mcp`（または `codegraph setup --harness claude-code --scope global` で `~/.claude.json` に安全に追記）
- **Google Antigravity / Codex / Cursor / OpenCode / DeepSeek Harness**：詳しくは[ハーネスガイド](docs/harnesses/README.md)（英語）へ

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

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="saveOrderRecord の context_pack が 295 トークンで呼び出し元・テーブル・イベント・画面・機能・チケットを返す様子" width="90%"></p>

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

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="web 配下の saveDraft が orders テーブルへ直接書き込む違反を codegraph check が検知する様子" width="90%"></p>

PR 構造ウォークスルー、ADR メモ、オフライン HTML エクスポートを含む全 8 件の実例は[ユースケース](docs/use-cases.md)（英語）をご覧ください。

---

## 仕組み

```mermaid
flowchart LR
  A[ソースファイル] -->|Tree-sitter| B[シンボルと呼び出し]
  B -->|フレームワークルール| C[ルート・テーブル・イベント・画面]
  D[Git・チケット・デザイン] --> E
  C --> E[(SQLite WAL + FTS5)]
  E --> F[MCP サーバー<br>エージェント向け]
  E --> G[Explorer UI<br>人向け]
  E --> H[codegraph check<br>CI 向け]
```

1. **解析。** Tree-sitter がビルド不要でシンボル・インポート・継承・呼び出しを抽出します。
2. **接続。** 決定的なルールで HTTP ルート、SQL/ORM テーブル、イベント、UI 要素、機能フラグ、プロトタイプ、git diff-hunk チケット、コミット検証済みのエージェント知識を結びつけます。
3. **鮮度の維持。** CLI クエリ、MCP サーバー、Explorer のいずれも、変更されたファイルを自動で差分更新（`O(dirty)`）します。

処理はすべて決定的で、グラフ構築に LLM は使いません。このリポジトリ（131 ファイル、Apple Silicon）では初回インデックスが約 0.3 秒、1 ファイル変更後の差分更新は 1 秒未満、FTS5 検索は約 20 ミリ秒で完了します。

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
