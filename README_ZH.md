<p align="center">
  <img src="docs/assets/images/codegraph-banner.png" alt="CodeGraph 雪鸮标志" width="440">
</p>

<p align="center"><strong>免费、本地运行、不绑定任何系统的产品与代码知识图谱，助你更稳妥地构建和交付产品。</strong></p>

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

| 本页导航 | | | | |
| :---: | :---: | :---: | :---: | :---: |
| [简介](#简介) | [效果演示](#效果演示) | [快速开始](#快速开始) | [使用场景](#使用场景) | [许可证](#许可证) |
| **重要文档** | | | | |
| [配置指南](docs/configuration.md) | [Explorer](docs/explorer.md) | [命令行](docs/cli-reference.md) | [MCP 工具](docs/mcp-reference.md) | [故障排查](docs/troubleshooting.md) |

---

# 简介

构建一个产品从来不只是读懂代码本身——我们还需要把外部系统的上下文与知识融会贯通，比如工单系统、设计稿、原型和关键的架构决策。

把这些产品背景和代码连接起来之后，无论是开发者还是 AI 编程智能体，都能在动笔修改之前看清：这段代码属于哪个产品功能、上下游依赖是什么、改动后会波及哪些界面和测试。

CodeGraph 读取你的代码库，并把这些结构化知识实时保存在本地 SQLite 图谱中。

## CodeGraph 有什么不同？

**不绑定任何工具与流程。** CodeGraph 努力适配你现有的产品研发环境，而不是让你改变习惯去迁就它。

如果你正在做完整产品，并且用到了工单管理和设计工具，CodeGraph 可以把一条功能链路从头连到尾：

```text
工单 → 功能 → 设计稿 → 按钮 → 处理函数 → 路由 → 服务 → 数据表或事件 → E2E 测试
```

如果你只处理纯代码项目，CodeGraph 会自动略过上面这些外围层，安静地为你构建一张纯粹的代码图谱。

**智能体、人和 CI 共用同一张图谱。** 智能体通过 MCP（支持 stdio 与 HTTP，共 19 个工具）按 token 预算获取精炼的 JSON；你可以通过内置的 Explorer 可视化浏览整个项目；CI 则用 `codegraph check` 在合并前拦下违规依赖。

**每条连线都标明来源。** 无论是语法树解析、框架规则、git 历史、产品清单，还是经过提交锚定验证的智能体知识（对应代码变动时会自动标为过期），事实与推断一目了然。

**数据始终留在你的设备上。** CodeGraph 只有一个原生可执行文件和一个本地 SQLite 数据库——不需要云服务，不需要注册账号，也没有任何遥测。它可以作为插件接入你常用的 AI 工具（Claude Code、Google Antigravity、Codex CLI、Cursor、OpenCode、DeepSeek Harness 或任何支持 MCP / 命令行的智能体），所有工作都保存在本地。

| 作者寄语 | |
| :---: | :--- |
| <img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br>[y-wenbin](https://github.com/y-wenbin) | *“CodeGraph 最初是我为了自己日常开发做的工具，后来决定将它开源。希望它能真正帮到你，让产品开发的过程更顺手、更安心。CodeGraph 在构思上受到过 [Graphify](https://github.com/Graphify-Labs/graphify) 和 [Archify](https://github.com/tt-a1i/archify) 等 GitHub 项目的启发，但在具体实现和取舍上有所不同。非常建议你也去看看它们的仓库，按自己的场景选择最合适的工具。最后，我在做产品这件事上仍在不断学习和摸索，非常欢迎任何坦诚、有建设性的反馈，一起把 CodeGraph 打磨得更好！”* |

---

# 效果演示

<p align="center">
  <a href="docs/assets/video/codegraph-walkthrough-zh.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="在 Explorer 中查找并选中一个符号，再打开 Impact，看到 25 个受影响的符号和 7 个测试" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/codegraph-walkthrough-zh.mp4">观看完整演示视频（68 秒，中文字幕，无声音）</a></p>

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

### 1. 安装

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

```sh
cd /path/to/your/repo
codegraph index
codegraph serve
```

在浏览器打开 <http://127.0.0.1:7420>。CodeGraph 会生成 `.codegraph/graph.db`，并自动将其写入 `.git/info/exclude`，不会弄脏 `git status`。

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="终端运行 codegraph index 索引 131 个文件，然后运行 codegraph serve" width="82%"></p>

### 3. 连接你的编程智能体

让 CodeGraph 自动识别并接入本机已安装的智能体工具（保留原有配置）：

```sh
codegraph setup --harness auto --scope global
```

想先预览改动可以加上 `--dry-run`。也可以单独指定工具：

- **Claude Code**：`claude mcp add --scope user codegraph -- codegraph mcp`（或运行 `codegraph setup --harness claude-code --scope global`，直接安全合并到 `~/.claude.json`）
- **Google Antigravity / Codex / Cursor / OpenCode / DeepSeek Harness**：详见[接入指南](docs/harnesses/README.md)（英文）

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

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="对 saveOrderRecord 调用 context_pack，仅用 295 个 token 返回调用方、数据表、事件、界面、功能和工单" width="90%"></p>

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

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="codegraph check 检测到 web 目录中的 saveDraft 直接写入了 orders 表并报错拦截" width="90%"></p>

更多真实输出案例（包括 PR 架构走查、ADR 批注和离线单文件 HTML 导出）请查看[使用场景](docs/use-cases.md)（英文）。

---

## 工作原理

```mermaid
flowchart LR
  A[你的源码文件] -->|Tree-sitter| B[符号与调用关系]
  B -->|框架规则| C[路由、数据表、事件、界面]
  D[Git、工单、设计稿] --> E
  C --> E[(SQLite WAL + FTS5)]
  E --> F[MCP 服务<br>给智能体]
  E --> G[Explorer 界面<br>给人看]
  E --> H[codegraph check<br>给 CI 把关]
```

1. **解析。** Tree-sitter 直接解析源码，无需先编译项目。
2. **连接。** 确定性规则识别 HTTP 路由、SQL/ORM 表、事件、UI 控件、功能开关、原型、git diff-hunk 工单以及经提交验证的智能体知识。
3. **持续保鲜。** 命令行查询、MCP 服务与 Explorer 都会在检测到文件变动时自动运行增量 `O(dirty)` 更新。

整个建图与查询过程完全确定，不依赖大语言模型，同样的代码永远得到同样的图谱。以本代码库为例（131 个文件，Apple Silicon），首次索引约 0.3 秒，单文件增量更新不到 1 秒，FTS5 符号检索约 20 毫秒。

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
