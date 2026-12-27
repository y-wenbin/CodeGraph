# 快速入门

[English](quickstart.md) · **简体中文** · [日本語](quickstart_JA.md)

CodeGraph 是免费、不绑定任何系统、本地运行的知识图谱，供你和智能体共用。本指南大约需要十分钟。完成后，你会有一个建好索引的代码库、一个已连接的编程智能体和一条 CI 规则。

## 开始之前

你需要：

- macOS、Linux 或 Windows（x64 或 ARM64）
- git
- 一个终端

从源码构建还需要 Rust 1.80 以上、Node 20 以上和 pnpm。

## 1. 安装 CodeGraph

**直接告诉你的编程智能体**

```text
从 https://github.com/y-wenbin/CodeGraph 安装 CodeGraph
```

![让 Claude Code 安装 CodeGraph](assets/gifs/install.gif)

如果想自己安装，请使用下面的任一命令。

**macOS 和 Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.sh | sh
```

脚本会把 `codegraph` 放到 `~/.local/bin`。如果这个目录不在 `PATH` 中，脚本会打印需要添加的那一行。

**Windows（PowerShell）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/CodeGraph/main/install.ps1 | iex
```

**从源码构建**

```sh
git clone https://github.com/y-wenbin/CodeGraph.git
cd CodeGraph
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/codegraph-cli
```

请先构建 Explorer，再运行 `cargo install`，因为它会被打包进可执行文件。

检查安装是否正常：

```sh
codegraph doctor
```

结果中应有 `"status": "ok"` 和 `"embedded_ui_available": true`。

## 2. 准备示例应用

示例是一个小型结账页面，带有接口、设计稿、工单和测试。你也可以用自己的代码库，直接跳到第 3 步。

在 CodeGraph 目录中运行：

```sh
cp -R fixtures/product-demo ~/codegraph-demo
cd ~/codegraph-demo
git init
git add -A
git commit -m "Start the demo"
```

## 3. 建立索引

```sh
codegraph index
```

如果编程智能体已经连接，也可以直接用自己的话告诉它：

![让 Claude Code 构建知识图谱，直到 Explorer 打开](assets/gifs/quickstart.gif)

CodeGraph 只写入一个数据库文件：`.codegraph/graph.db`。它还会让 git 忽略这个文件，避免误提交。

修改文件后，再次运行 `codegraph index` 即可。它只读取改动过的文件。

## 4. 四处看看

```sh
codegraph serve
```

打开 <http://127.0.0.1:7420>，然后试试：

1. 按 <kbd>⌘K</kbd>（或 <kbd>Ctrl K</kbd>），输入 `pay`。
2. 选择 **Pay Now**。
3. 按 <kbd>7</kbd> 打开 **Flow**。
4. 点击播放按钮。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="Flow 视图从 Pay Now 追踪到数据库">
</picture>

你会看到从按钮到 `orders` 表的每一步。要停止服务，在终端按 <kbd>Ctrl C</kbd>。

## 5. 在终端里提问

```sh
codegraph locate "Pay Now"
codegraph trace-ux "Pay Now"
codegraph impact saveOrderRecord
codegraph context saveOrderRecord
```

| 命令 | 告诉你什么 |
| --- | --- |
| `locate` | 某个东西在哪里 |
| `trace-ux` | 点击之后会发生什么 |
| `impact` | 一次改动可能影响什么 |
| `context` | 编辑之前该读什么 |

每个命令都输出 JSON。加上 `--compact` 可以输出为一行。

## 6. 连接编程智能体

选择你用的工具：

| 工具 | 命令 |
| --- | --- |
| Claude Code | `claude mcp add --scope user codegraph -- codegraph mcp` |
| Codex | `codex mcp add codegraph -- codegraph mcp` |
| Cursor | `codegraph setup --harness cursor --scope project` |
| VS Code / Copilot | `codegraph setup --harness vscode --scope global` |
| OpenCode | `codegraph setup --harness opencode --scope global` |
| Antigravity | `codegraph setup --harness antigravity --scope global` |
| DeepSeek Harness | `codegraph setup --harness deepseek-harness --scope project` |
| 其他 MCP 工具 | `codegraph setup --harness generic-mcp --scope project` |

`setup` 会保留你已有的设置。加上 `--dry-run` 可以先查看会改动哪些文件。

重新启动智能体，然后粘贴：

```text
使用 CodeGraph。我想修改 saveOrderRecord。
请先获取它的上下文和影响范围，
再告诉我可能会影响什么，以及应该检查哪些界面。
```

## 7. 添加第一条规则

新建 `.codegraph/policy.yaml`：

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

运行检查：

```sh
codegraph check
```

你会得到 `"passed": true` 和退出码 0。如果有人在 `web` 目录里直接写 SQL，检查就会失败，并显示具体路径。要在每个拉取请求上运行它，请看[拦下不允许的依赖](use-cases.md#5-block-a-dependency-that-you-do-not-allow)（英文）。

## 接下来

- [使用场景](use-cases.md)（英文）：八个完整示例
- [Explorer](explorer.md)（英文）：八个视图和快捷键
- [配置](configuration.md)（英文）：你自己的功能、工单和设计稿
- [故障排查](troubleshooting.md)（英文）：遇到问题时查看
