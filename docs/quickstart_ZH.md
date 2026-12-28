# 快速入门

[English](quickstart.md) · **简体中文** · [日本語](quickstart_JA.md)

The Cartographer 是免费、不绑定任何系统、本地运行的知识图谱，供你和智能体共用。本指南大约需要十分钟。完成后，你会有一个建好索引的代码库、一个已连接的编程智能体和一条 CI 规则。

## 开始之前

你需要：

- macOS、Linux 或 Windows（x64 或 ARM64）
- git
- 一个终端

从源码构建还需要 Rust 1.80 以上、Node 20 以上和 pnpm。

## 之前用的是 CodeGraph？

The Cartographer 就是原来的 CodeGraph，只是换了名字。按第 1 步安装即可。原有的 `.codegraph` 目录、数据库和 `CODEGRAPH_…` 环境变量都可以继续使用。如果想把目录也换成新名字，先关闭编程工具并停止 `serve`，再在项目中运行：

```sh
the-cartographer migrate
```

`.codegraph/` 会改名为 `.cartographer/`，`.codegraphignore` 会改名为 `.cartographerignore`，数据库里保存的路径也会一起更新，笔记和连线都会保留。加上 `--home`，则处理主目录下的 `~/.codegraph`。如果项目是多人共用的，请等大家都装好新版本再运行，因为旧版本找不到新目录。

新旧名称对照，以及少数需要自己动手修改的地方，见[从 CodeGraph 迁移](migrating-from-codegraph.md)（英文）。

## 1. 安装 The Cartographer

**直接告诉你的编程智能体**

```text
从 https://github.com/y-wenbin/the-cartographer 安装 The Cartographer
```

![让编程智能体安装 The Cartographer：它运行 the-cartographer setup，再由 the-cartographer doctor 报告版本 0.3.0、状态 ok](assets/gifs/install.gif)

如果想自己安装，请使用下面的任一命令。

**macOS 和 Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

脚本会把 `the-cartographer` 放到 `~/.local/bin`。如果这个目录不在 `PATH` 中，脚本会打印需要添加的那一行。

**Windows（PowerShell）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**从源码构建**

```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

请先构建 Explorer，再运行 `cargo install`，因为它会被打包进可执行文件。

检查安装是否正常：

```sh
the-cartographer doctor
```

结果中应有 `"status": "ok"` 和 `"embedded_ui_available": true`。

## 2. 准备示例应用

示例是一个小型结账页面，带有接口、设计稿、工单和测试。你也可以用自己的代码库，直接跳到第 3 步。

在克隆下来的目录中运行：

```sh
cp -R fixtures/product-demo ~/cartographer-demo
cd ~/cartographer-demo
git init
git add -A
git commit -m "Start the demo"
```

## 3. 建立索引

```sh
the-cartographer index
```

如果编程智能体已经连接，也可以直接用自己的话告诉它：

![让编程智能体构建知识图谱：它运行 the-cartographer index，再启动 Explorer，先打开 Start 页面，然后显示 Ring 地图](assets/gifs/quickstart.gif)

The Cartographer 只写入一个数据库文件：`.cartographer/graph.db`。它还会让 git 忽略这个文件，避免误提交。

修改文件后不需要重新建立索引。每次提问时，The Cartographer 会先读取改动过的文件。

## 4. 四处看看

```sh
the-cartographer serve
```

打开 <http://127.0.0.1:7420>，页面会问你想了解什么。试试：

1. 在 **What does this feature do?** 下，点击 **Choose where it starts**。
2. 输入 `pay`，选择 **Pay Now**，**Flow** 随即打开。
3. 点击播放按钮。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/explorer-flow-dark.png">
  <img src="assets/images/explorer-flow-light.png" alt="Flow 视图从 Pay Now 追踪到数据库">
</picture>

你会看到从按钮到 `orders` 表的每一步。要停止服务，在终端按 <kbd>Ctrl C</kbd>。

## 5. 在终端里提问

```sh
the-cartographer locate "Pay Now"
the-cartographer trace-ux "Pay Now"
the-cartographer impact saveOrderRecord
the-cartographer context saveOrderRecord
```

<table>
<tr>
<th width="400" align="left">命令</th>
<th width="800" align="left">告诉你什么</th>
</tr>
<tr>
<td><code>locate</code></td>
<td>某个东西在哪里</td>
</tr>
<tr>
<td><code>trace-ux</code></td>
<td>点击之后会发生什么</td>
</tr>
<tr>
<td><code>impact</code></td>
<td>一次改动可能影响什么</td>
</tr>
<tr>
<td><code>context</code></td>
<td>编辑之前该读什么</td>
</tr>
</table>

每个命令都输出 JSON。加上 `--compact` 可以输出为一行。

留意 `impact` 结果中的 `status`。这里是 `partial`，因为默认深度 3 之外还有更多代码。加上 `--depth 6` 再试一次，就能看到全部。

## 6. 连接编程智能体

选择你用的工具：

<table>
<tr>
<th width="400" align="left">工具</th>
<th width="800" align="left">命令</th>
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
<td>其他 MCP 工具</td>
<td><code>the-cartographer setup --harness generic-mcp --scope project</code></td>
</tr>
</table>

`setup` 会保留你已有的设置。加上 `--dry-run` 可以先查看会改动哪些文件。

重新启动智能体，然后粘贴：

```text
使用 The Cartographer。我想修改 saveOrderRecord。
请先获取它的上下文和影响范围，
再告诉我可能会影响什么，以及应该检查哪些界面。
```

## 7. 添加第一条规则

新建 `.cartographer/policy.yaml`：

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
the-cartographer check
```

你会得到 `"passed": true` 和退出码 0。如果有人在 `web` 目录里直接写 SQL，检查就会失败，并显示具体路径。要在每个拉取请求上运行它，请看[拦下不允许的依赖](use-cases.md#5-block-a-dependency-that-you-do-not-allow)（英文）。

## 接下来

- [使用场景](use-cases.md)（英文）：八个完整示例
- [Explorer](explorer.md)（英文）：各个视图和快捷键
- [配置](configuration.md)（英文）：你自己的功能、工单和设计稿
- [故障排查](troubleshooting.md)（英文）：遇到问题时查看
