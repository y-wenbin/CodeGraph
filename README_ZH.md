<p align="center">
  <img src="docs/assets/images/codegraph-banner-zh.png" alt="CodeGraph：免费、不绑定任何系统、本地运行的知识图谱，供你和智能体共用" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/CodeGraph/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/CodeGraph?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/CodeGraph/releases"><img alt="版本" src="https://img.shields.io/github/v/release/y-wenbin/CodeGraph?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/codegraph"><img alt="npm 安装量" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fcodegraph?style=flat&color=2a49c9&label=installs"></a>
  <img alt="19 个 MCP 工具" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 种语言" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="许可证：MIT 或 Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

**当前语言：**

| 🌐 | [English](README.md) | **简体中文** | [日本語](README_JA.md) |
| :---: | :---: | :---: | :---: |

<p align="center">
  <img src="docs/assets/images/codegraph-cover.png" alt="CodeGraph Explorer 封面：在深色和浅色主题下展示 Ring、Web 与 Impact 视图" width="100%">
</p>

**目录**

| 本页导航 | | | | | |
| :---: | :---: | :---: | :---: | :---: | :---: |
| [简介](#简介) | [效果演示](#效果演示) | [快速开始](#快速开始) | [使用场景](#使用场景) | [工作原理](#工作原理) | [许可证](#许可证) |
| **重要文档** | | | | | |
| [配置指南](docs/configuration.md) | [Explorer](docs/explorer.md) | [命令行](docs/cli-reference.md) | [MCP 工具](docs/mcp-reference.md) | [故障排查](docs/troubleshooting.md) | [快速入门](docs/quickstart_ZH.md) |

---

# 简介

**CodeGraph 是免费、不绑定任何系统、本地运行的知识图谱，供你和智能体共用。**

构建一个产品从来不只是读懂代码本身——我们还需要把外部系统的上下文与知识融会贯通，比如工单系统、设计稿、原型和关键的架构决策。

把这些产品背景和代码连接起来之后，无论是开发者还是 AI 编程智能体，都能在动笔修改之前看清：这段代码属于哪个产品功能、上下游依赖是什么、改动后会波及哪些界面和测试。

CodeGraph 读取你的代码库，并把这些结构化知识实时保存在本地 SQLite 图谱中。

## CodeGraph 有什么不同？

**免费。** CodeGraph 以 MIT 或 Apache-2.0 许可证开源，不需要注册账号。

**不绑定任何系统。** CodeGraph 努力适配你现有的产品研发环境，而不是让你改变习惯去迁就它。它支持 16 种语言，并可作为插件接入你常用的 AI 工具：Claude Code、Google Antigravity、Codex CLI、Cursor、OpenCode、DeepSeek Harness，或任何支持 MCP / 命令行的智能体。

如果你正在做完整产品，并且用到了工单管理和设计工具，CodeGraph 可以把一条功能链路从头连到尾：

```text
工单 → 功能 → 设计稿 → 按钮 → 处理函数 → 路由 → 服务 → 数据表或事件 → E2E 测试
```

如果你只处理纯代码项目，CodeGraph 会自动略过上面这些外围层，安静地为你构建一张纯粹的代码图谱。

**本地运行。** CodeGraph 只有一个原生可执行文件和一个本地 SQLite 数据库——不需要云服务，也没有任何遥测。所有工作都保存在本地。

**供你和智能体共用。** 智能体、人和 CI 使用同一张图谱。智能体通过 MCP（支持 stdio 与 HTTP，共 19 个工具）按 token 预算获取精炼的 JSON；你可以通过内置的 Explorer 可视化浏览整个项目；CI 则用 `codegraph check` 在合并前拦下违规依赖。

**每条连线都标明来源。** 无论是语法树解析、框架规则、git 历史、产品清单，还是经过提交锚定验证的智能体知识（对应代码变动时会自动标为过期），事实与推断一目了然。

| 作者寄语 | |
| :---: | :--- |
| <img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br>[y-wenbin](https://github.com/y-wenbin) | *“CodeGraph 最初是我为了自己日常开发做的工具，后来决定将它开源。希望它能真正帮到你，让产品开发的过程更顺手、更安心。CodeGraph 在构思上受到过 [Graphify](https://github.com/Graphify-Labs/graphify) 和 [Archify](https://github.com/tt-a1i/archify) 等 GitHub 项目的启发，但在具体实现和取舍上有所不同。非常建议你也去看看它们的仓库，按自己的场景选择最合适的工具。最后，我在做产品这件事上仍在不断学习和摸索，非常欢迎任何坦诚、有建设性的反馈，一起把 CodeGraph 打磨得更好！”* |

---

# 效果演示

<p align="center">
  <a href="docs/assets/video/codegraph-walkthrough-zh.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="在 Explorer 中查找并选中一个符号，再打开 Impact，看到 26 个受影响的符号和 8 个测试" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/codegraph-walkthrough-zh.mp4">观看完整演示视频（75 秒，中文字幕，无声音）</a></p>

## 亲自浏览你的图谱

Explorer 直接打包在 `codegraph` 可执行文件内部，不需要额外安装前端环境。它不会只给你粗略摘要，而是把代码库中的每一个符号都画出来，并提供三种可自由切换的地图布局：**Ring（环形图）**看依赖关系，**Web（网状图）**看模块聚合，**Tree（树状图）**看层级支撑。

<p align="center"><img src="docs/assets/gifs/map.gif" alt="地图在 Ring、Web 与 Tree 三种布局之间平滑切换" width="100%"></p>

| 视图 | 回答的问题 |
| --- | --- |
| **Map** | 这个代码库是怎么组织起来的？ |
| **Data** | 每张数据表或事件由谁读、由谁写？ |
| **Product** | 每个功能都有设计稿、实现和测试吗？ |
| **Health** | 哪些地方比较脆弱？ |
| **Changes** | 这次改动给结构带来了什么变化？ |
| **Links** | 这个符号直接连着哪些上下游？ |
| **Flow** | 运行时一步步发生了什么？ |
| **Impact** | 改了这里，可能会影响什么？ |

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="CodeGraph Explorer 环形视图展示全部符号与跨文件依赖" width="100%">
  </picture>
</p>

完整八个视图的截图说明和快捷键请见 [Explorer 指南](docs/explorer.md)（英文）。

---

# 快速开始

### 一键接入编程智能体

点一下即可，无需预先安装（需要 Node.js 18 或更高版本）：

<a href="https://cursor.com/en/install-mcp?name=codegraph&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi9jb2RlZ3JhcGgiLCJtY3AiXX0%3D"><img alt="将 CodeGraph 添加到 Cursor" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522codegraph%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fcodegraph%2522%252C%2522mcp%2522%255D%257D"><img alt="在 VS Code 中安装 CodeGraph" src="https://img.shields.io/badge/VS%20Code-Install%20CodeGraph-2a49c9?style=for-the-badge" height="28"></a>

也可以把下面这段话直接发给任意编程智能体：

```text
请帮我安装 CodeGraph。运行：npx -y @y-wenbin/codegraph setup --harness auto --scope global
告诉我它改动了哪些文件。如果有文件未被改动，把它输出的配置片段给我看，并在编辑该文件前先征求我的同意。
最后提醒我重启智能体以加载 CodeGraph。
```

<p align="center"><img src="docs/assets/gifs/install.gif" alt="让 Claude Code 安装 CodeGraph：它自行阅读安装说明、完成安装、接入并验证" width="90%"></p>

### 1. 安装命令行工具

所有安装脚本与启动器在解压前都会自动校验 GitHub Release 发布的 SHA-256 校验和。

**macOS 和 Linux（x64 / ARM64）**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
```

**Windows（PowerShell，支持 x64 与 ARM64）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.ps1 | iex
```

**免预装直接通过 `npx` 运行**

```sh
npx -y @y-wenbin/codegraph doctor
```

**从源码构建**（需要 Rust 1.80+、Node 20+ 和 `pnpm`）

```sh
git clone https://github.com/y-wenbin/CodeGraph.git
cd CodeGraph
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/codegraph-cli
```

安装完成后检查一下环境：

```sh
codegraph doctor
```

### 2. 建立索引并打开 Explorer

直接告诉你的智能体：

```text
用 CodeGraph 为这个项目构建知识图谱，然后打开 Explorer。
```

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="让 Claude Code 构建知识图谱：它读取设计稿、索引代码、建立关联，然后打开 Explorer" width="90%"></p>

也可以自己运行：

```sh
cd /path/to/your/repo
codegraph index
codegraph serve
```

在浏览器打开 <http://127.0.0.1:7420>。CodeGraph 会生成 `.codegraph/graph.db`，并自动将其写入 `.git/info/exclude`，不会弄脏 `git status`。

### 3. 连接你的编程智能体

让 CodeGraph 自动识别并接入本机已安装的智能体工具（保留原有配置）：

```sh
codegraph setup --harness auto --scope global
```

想先预览改动可以加上 `--dry-run`。也可以单独指定工具：

- **Claude Code**：`claude mcp add --scope user codegraph -- codegraph mcp`（或运行 `codegraph setup --harness claude-code --scope global`，直接安全合并到 `~/.claude.json`）
- **Google Antigravity / Codex / Cursor / VS Code / OpenCode / DeepSeek Harness**：详见[接入指南](docs/harnesses/README.md)（英文）

### 4. 问第一个问题

把下面这段话直接发给你的智能体：

```text
用 CodeGraph 说明这个代码库是怎么组织的。
然后告诉我改动风险最大的三个符号，以及原因。
```

如果你想花十分钟跟着示例应用跑通全部流程并加上第一条 CI 规则，请看[完整快速入门](docs/quickstart_ZH.md)。

---

# 使用场景

### 你平时最常问的问题是什么？

| 你的问题 | 文本搜索 | 语言服务器 | CodeGraph |
| --- | :---: | :---: | :---: |
| 这个名字出现在哪里？ | ✓ | ✓ | ✓ |
| 谁调用了这个函数？ | 部分 | ✓ | ✓ |
| 改完之后该跑哪些测试？ | | | ✓ |
| 哪个按钮会触发这段代码？ | | | ✓ |
| 一次点击会读写哪些表或事件？ | | | ✓ |
| 这个工单涉及哪些代码？ | | | ✓ |
| CI 能拦下不允许的依赖吗？ | | | ✓ |
| 能安全地全局重命名这个符号吗？ | | ✓ | |

CodeGraph 与编辑器相辅相成，而不是用来替代语言服务器。

### 从一次点击追踪到数据库

```sh
codegraph trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Flow 视图依次播放七个步骤，从 Pay Now 按钮一路追踪到 orders 表与 order.created 事件" width="100%"></p>

一条命令就能看清从按钮出发，经过 `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created` 的完整链路，并一并列出关联的设计稿和 E2E 测试。

### 给智能体恰到好处的上下文

编辑共享代码前，智能体通过 `context_pack` 和 `impact_analysis` 在你设定的 token 预算内一次获取调用方、接口契约、数据表、事件、ADR 批注和产品上下文，不再盲目翻几十个文件。

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="询问修改 saveOrderRecord 之前需要了解什么：context_pack 仅用 295 个 token 返回调用方、数据表、事件、界面、功能、工单以及缺少的测试" width="90%"></p>

### 在合并之前拦下违规依赖

在 `.codegraph/policy.yaml` 中写下团队约定：

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

在本地或 CI 中运行 `codegraph check`。一旦出现违规路径，命令会以退出码 `1` 结束并指出精确的违规链路。

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="询问改动是否符合架构规则：codegraph check 发现 web 目录中的 saveDraft 直接写入了 orders 表" width="90%"></p>

更多真实输出案例（包括 PR 架构走查、ADR 批注和离线单文件 HTML 导出）请查看[使用场景](docs/use-cases.md)（英文）。

---

## 工作原理

CodeGraph 把你的项目变成一张图谱：**符号**（函数、按钮、路由、数据表、工单），以及它们之间的**连线**。本节说明图谱如何存储，不同语言的代码如何相连，以及工单和功能如何加入其中。

图中的名称、连线和置信度都是 CodeGraph 的真实输出，来自两个很小的示例项目。

- [为什么选择 SQLite、WAL 和 FTS5？](#为什么选择-sqlitewal-和-fts5)
- [多种语言的代码如何变成一张图谱？](#多种语言的代码如何变成一张图谱)
- [工单、功能和设计稿如何加入图谱？](#工单功能和设计稿如何加入图谱)

### 为什么选择 SQLite、WAL 和 FTS5？

图谱要留在你的电脑上，要在几毫秒内回答问题，还要同时供智能体、Explorer 和 CI 使用。由此有了三个选择：

| 需求 | 选择 | 代价 |
| --- | --- | --- |
| 不必安装、运行或登录任何服务 | **SQLite** 内置在 `codegraph` 程序里，整张图谱就是一个文件：`.codegraph/graph.db` | 沿连线查找需要递归查询，而图数据库有专门的查询语言 |
| 更新图谱的同时也能读取 | **WAL**（预写日志）把新的改动放在单独的文件里，直到写完 | 同一时间只能有一个写入者，文件必须在本地磁盘上，不能放在网络盘 |
| 不记得准确名称也能找到符号 | **FTS5** 是 SQLite 自带的单词索引，与图谱在同一个事务中更新 | 数据库文件更大，也不支持按含义搜索 |

**SQLite：问题沿着连线走。** 一张表存符号，另一张表存连线。要找出谁依赖 `orders`，SQLite 先查指向它的连线，再查指向那些结果的连线。索引会直接定位到匹配的行。

<p align="center"><img src="docs/assets/gifs/how-graph-zh.gif" alt="左边是连线表，右边是图谱。查询谁依赖 orders 表：第一步找到 save_order 和 SendReceipt，第二步找到 create_order 和 test_save_order" width="100%"></p>

文件也是整体保存的：一个文件的符号和它的“已完成”标记在同一个事务中写入。即使索引中断，也不会留下只存了一半的文件。

**WAL：没有人需要等索引器。** 没有 WAL 时，正在读取的程序可能挡住写入的程序，反过来也一样。有了 WAL，新的行写进日志，读取者看到的始终是上一个完成的版本。刚保存的文件还在索引时，智能体照样可以提问。

<p align="center"><img src="docs/assets/gifs/how-wal-zh.gif" alt="索引器把新的行写入日志，SQLite 之后再把日志复制到主文件，智能体、Explorer 和 codegraph check 同时读取两者。时间线显示：没有 WAL 时问题要等待，使用 WAL 时立即得到回答" width="100%"></p>

**FTS5：直接查单词。** FTS5 就像书末的索引：每个单词都列出用到它的符号。CodeGraph 先找完全一致的名称，再查单词索引，如果结果还没排满，再匹配名称的一部分。

<p align="center"><img src="docs/assets/gifs/how-search-zh.gif" alt="搜索 orders：名称完全一致的得 100 分，单词索引匹配的六个结果得 50 分，名称部分匹配的两个结果得 10 分" width="100%"></p>

在一个有 23,922 个符号的测试项目中，查一个单词不到 0.4 毫秒，而逐行读完整张表约需 15 毫秒。

### 多种语言的代码如何变成一张图谱？

无论用什么语言，每个文件都经过同样的五步。不需要编译，也不用 AI 模型，所以同样的代码总会得到同样的图谱。

<p align="center"><img src="docs/assets/gifs/how-pipeline-zh.gif" alt="从文件到图谱的五步：查找文件，选择语言，用 Tree-sitter 读取结构，连接不同文件中的名称，用规则连接各层。结果保存在 .codegraph/graph.db" width="100%"></p>

1. **查找文件。** 跳过 git 忽略的内容、构建目录，以及没有变化的文件。
2. **选择语言。** 由扩展名决定。`.h` 和 `.m` 由多种语言共用，所以还会查看文件开头的内容。
3. **读取结构。** [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) 把每个文件变成语法树。CodeGraph 保存其中的符号，并记下所有导入和调用，留给下一步。
4. **连接名称。** 为每个调用找到它所指的符号。
5. **连接各层。** 用规则找出路由、数据表、事件和按钮。

**不同的语言，在共用的东西上相遇。** TypeScript 不能直接调用 Python 函数，但两边都提到了 `POST /api/orders`。CodeGraph 把这个路由也当作一个符号，让两边都连到它。数据表和事件也是如此。

<p align="center"><img src="docs/assets/gifs/how-languages-zh.gif" alt="TypeScript、Python 和 Go 文件与图谱并排显示。TypeScript 函数 pay 与 Python 函数 create_order 在路由 POST /api/orders 相遇，Python 与 Go 在事件 order.created 和数据表 orders 相遇" width="100%"></p>

<details>
<summary><strong>CodeGraph 怎么知道一个调用指的是哪个函数？</strong></summary>

<br>

很多函数会重名，所以 CodeGraph 从最近的地方找起。每条连线都会记录是怎么找到的，以及有多确定。如果所有线索都不符合，就不连线：缺一条连线，比连错一条更容易发现。

<p align="center"><img src="docs/assets/gifs/how-resolve-zh.gif" alt="为 save_order 调用依次检查五项：同一文件、导入的文件、对象名称、同一目录里唯一、整个项目里唯一。第二项匹配，连线的置信度为 0.90" width="100%"></p>

如果需要编译器级别的精确度，可以导入 [SCIP 索引](docs/configuration.md#scip-indexes)。

</details>

<details>
<summary><strong>保存文件时会发生什么？</strong></summary>

<br>

只会重新读取你改动的文件。其他文件的导入和调用早已存在数据库里，文件之间的连线直接从那里重建，结果与重新索引时一样。

| 在 Apple Silicon Mac 上 | 读取的文件数 | 索引时间 |
| --- | ---: | ---: |
| 本仓库，首次索引 | 141 | 约 0.14 秒 |
| 本仓库，改动一个文件后 | 1 | 约 0.08 秒 |
| 更大的项目，首次索引 | 2,156 | 约 3.3 秒 |

以上时间包含第 1 到第 4 步。第 5 步还需要一点时间：改动一个文件后，整条命令约用 0.17 秒。

</details>

### 工单、功能和设计稿如何加入图谱？

工单、功能和设计稿同样是符号。CodeGraph 从四个地方找到它们，并分别连到所属的代码。

<p align="center"><img src="docs/assets/gifs/how-links-zh.gif" alt="代码注释、product.yaml、工单系统和提交信息，分别通向 Figma 设计稿、Checkout 功能和工单 SHOP-12，再连到所属的界面、按钮、路由和函数" width="100%"></p>

| 位置 | 你要做的 | 连接的内容 |
| --- | --- | --- |
| 提交信息 | 写上工单编号，例如 `SHOP-12 Save each order once` | 工单与你改动的文件和函数 |
| 代码里的注释 | 写 `// @ticket SHOP-12`，或粘贴 Figma、Framer 地址 | 工单或设计稿与这段代码 |
| [`.codegraph/product.yaml`](docs/configuration.md#features) | 为功能命名，并列出它的路由、目录或按钮 | 功能与它的代码、设计稿、需求文档和工单 |
| [你的工单系统](docs/configuration.md#tickets) | 运行 `codegraph sync-tickets`，数据可以来自 JSON、YAML 或 CSV 导出文件、GitHub Issues，或你自己的脚本 | 每个工单的标题、状态，以及对应的功能 |

前两种不需要任何设置。你可以从它们开始，以后再添加功能。

注释会在你保存文件后自动读取。提交信息则在运行 `codegraph index` 时读取。

`product.yaml` 用路由、目录和按钮来描述功能，而不是列出固定的函数。之后加到这些位置的新代码会自动归入该功能。

<details>
<summary><strong>一次提交如何对应到具体的函数？</strong></summary>

<br>

Git 记录了每次提交改动的行，图谱则知道每个函数覆盖哪些行。两者重叠的地方，CodeGraph 就会加上连线。

<p align="center"><img src="docs/assets/gifs/how-commit-zh.gif" alt="提交 SHOP-12 改动了 api/store.py 的第 2 行。第 1 到 3 行属于 save_order，所以这个函数会连到工单；第 6 到 7 行的 total 则不会" width="100%"></p>

改动的行是与当前代码对比的。如果代码后来移动过，较早提交的连线可能会有偏差。CodeGraph 默认读取最近 200 次提交，可以用 [`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code) 修改这个数字。

</details>

连接完成后，从哪一头都能提问：`codegraph ticket SHOP-12` 列出工单背后的代码，`codegraph impact save_order` 显示一处改动可能影响什么。

## 支持的语言（16 种）

TypeScript（`.ts`/`.tsx`）、JavaScript（`.js`/`.jsx`）、Java、Python、Go、Rust、R、C++、C、C#、Swift、MATLAB、Ruby、Kotlin、PHP 和 Rattle（`.rt`）。

## 坦诚说明它的局限

- CodeGraph 只做静态代码分析，不会运行你的程序，因此运行时动态拼装的调用可能无法捕获。
- 部分连线来自启发式推断，每一条都标明了来源与置信度。如果需要编译器级别的精确解析，可以导入 [SCIP 索引](docs/configuration.md#scip-indexes)。
- 推荐运行的测试仅覆盖图谱中可见的路径——在 CI 中请继续保留完整测试套件。

## 文档索引

| 文档 | 内容说明 |
| --- | --- |
| [快速入门](docs/quickstart_ZH.md) | 约十分钟跑通索引、智能体接入与第一条 CI 规则 |
| [使用场景](docs/use-cases.md)（英文） | 八个带真实输出的实战案例 |
| [Explorer](docs/explorer.md)（英文） | 八个视图详解、截图与全部快捷键 |
| [命令行参考](docs/cli-reference.md)（英文） | 全部命令、参数与环境变量 |
| [MCP 参考](docs/mcp-reference.md)（英文） | 19 个工具、4 个提示词、4 个资源与 HTTP 守护服务 |
| [配置指南](docs/configuration.md)（英文） | 功能清单、策略规则、工单、设计稿与 SCIP 配置 |
| [接入指南](docs/harnesses/README.md)（英文） | Claude Code、Antigravity、Codex、Cursor、OpenCode 与 DeepSeek 配置 |
| [故障排查](docs/troubleshooting.md)（英文） | 常见问题与解决方法 |
| [安全说明](SECURITY.md)（英文） | 本地信任模型、`--read-only` 与校验和验证 |

---

## 参与贡献

非常欢迎提交 Issue、建议或 Pull Request。动手之前请先看一眼 [CONTRIBUTING.md](CONTRIBUTING.md)，提交前请运行完整测试：

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

# 许可证

CodeGraph 采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双重许可证，你可以任选其一。
