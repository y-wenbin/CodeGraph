<p align="center">
  <img src="docs/assets/images/the-cartographer-banner-zh.png" alt="The Cartographer：免费、不绑定任何系统、本地运行的知识图谱，供你和智能体共用" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/the-cartographer/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/the-cartographer?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/the-cartographer/releases"><img alt="版本" src="https://img.shields.io/github/v/release/y-wenbin/the-cartographer?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/the-cartographer"><img alt="npm 安装量" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fthe-cartographer?style=flat&color=2a49c9&label=installs"></a>
  <img alt="19 个 MCP 工具" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 种语言" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="许可证：MIT 或 Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

**当前语言：**

<table>
  <tr>
    <th width="150" align="center">🌐</th>
    <th width="350" align="center"><a href="README.md">English</a></th>
    <th width="350" align="center"><strong>简体中文</strong></th>
    <th width="350" align="center"><a href="README_JA.md">日本語</a></th>
  </tr>
</table>

<p align="center">
  <img src="docs/assets/images/the-cartographer-cover.png" alt="Explorer 封面：在深色和浅色主题下展示 Ring、Web 与 Impact 视图" width="100%">
</p>

**目录**

<table>
  <tr>
    <th width="200" align="center">本页导航</th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
    <th width="200" align="center"></th>
  </tr>
  <tr>
    <td align="center"><a href="#简介">简介</a></td>
    <td align="center"><a href="#效果演示">效果演示</a></td>
    <td align="center"><a href="#快速开始">快速开始</a></td>
    <td align="center"><a href="#使用场景">使用场景</a></td>
    <td align="center"><a href="#工作原理">工作原理</a></td>
    <td align="center"><a href="#许可证">许可证</a></td>
  </tr>
  <tr>
    <td align="center"><strong>重要文档</strong></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center"></td>
  </tr>
  <tr>
    <td align="center"><a href="docs/configuration.md">配置指南</a></td>
    <td align="center"><a href="docs/explorer.md">Explorer</a></td>
    <td align="center"><a href="docs/cli-reference.md">命令行</a></td>
    <td align="center"><a href="docs/mcp-reference.md">MCP 工具</a></td>
    <td align="center"><a href="docs/troubleshooting.md">故障排查</a></td>
    <td align="center"><a href="docs/quickstart_ZH.md">快速入门</a></td>
  </tr>
</table>

---

# 简介

**The Cartographer 是免费、不绑定任何系统、本地运行的知识图谱，供你和智能体共用。**

构建一个产品从来不只是读懂代码本身——我们还需要把外部系统的上下文与知识融会贯通，比如工单系统、设计稿、原型和关键的架构决策。

把这些产品背景和代码连接起来之后，无论是开发者还是 AI 编程智能体，都能在动笔修改之前看清：这段代码属于哪个产品功能、上下游依赖是什么、改动后会波及哪些界面和测试。

The Cartographer 读取你的代码库，为它画出一张地图，并把这张地图保存在本地的 SQLite 图谱中，随代码保持更新。

## The Cartographer 有什么不同？

**免费。** The Cartographer 以 MIT 或 Apache-2.0 许可证开源，不需要注册账号。

**不绑定任何系统。** 它努力适配你现有的产品研发环境，而不是让你改变习惯去迁就它。它支持 16 种语言，并可作为插件接入你常用的 AI 工具：Claude Code、Google Antigravity、Codex CLI、Cursor、OpenCode、DeepSeek Harness，或任何支持 MCP / 命令行的智能体。

如果你正在做完整产品，并且用到了工单管理和设计工具，The Cartographer 可以把一条功能链路从头连到尾：

```text
工单 → 功能 → 设计稿 → 按钮 → 处理函数 → 路由 → 服务 → 数据表或事件 → E2E 测试
```

如果你只处理纯代码项目，The Cartographer 会自动略过上面这些外围层，安静地为你构建一张纯粹的代码图谱。

**本地运行。** 它只有一个原生可执行文件和一个本地 SQLite 数据库——不需要云服务，也没有任何遥测。所有工作都保存在本地。

**供你和智能体共用。** 智能体、人和 CI 使用同一张图谱。智能体通过 MCP（支持 stdio 与 HTTP，共 19 个工具）提问，得到精简的 JSON，每次回答最多 24,000 个字符；你可以通过内置的 Explorer 可视化浏览整个项目；CI 则用 `the-cartographer check` 在合并前拦下违规依赖。

**每条连线都说明有多确定。** 连线会记录自己的来源：语法树、框架规则、git 历史、产品清单，或智能体留下的笔记。只有源代码能说明某个名称在那里指的是什么，调用连线才算确定。证据不足的会标为推测，或者干脆不连，并连同原因记为未解析。

**回答会说明缺了什么。** 每个回答都会告诉你：它如何匹配你问的名称，结果有没有被截短、为什么，以及哪些文件没能完整读取。它给出的是事实和总数，改动是否安全仍由你判断。

<table>
  <tr>
    <th width="260" align="center">作者寄语</th>
    <th width="940" align="left"></th>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br><a href="https://github.com/y-wenbin">y-wenbin</a></td>
    <td><em>“The Cartographer 最初是我为了自己日常开发做的工具，后来决定将它开源。希望它能真正帮到你，让产品开发的过程更顺手、更安心。The Cartographer 在构思上受到过 <a href="https://github.com/Graphify-Labs/graphify">Graphify</a> 和 <a href="https://github.com/tt-a1i/archify">Archify</a> 等 GitHub 项目的启发，但在具体实现和取舍上有所不同。非常建议你也去看看它们的仓库，按自己的场景选择最合适的工具。最后，我在做产品这件事上仍在不断学习和摸索，非常欢迎任何坦诚、有建设性的反馈，一起把 The Cartographer 打磨得更好！”</em></td>
  </tr>
</table>

<table>
  <tr>
    <th width="260" align="center">雪鸮</th>
    <td width="940" align="left">在因纽特人的传统里，雪鸮（<em>ukpik</em>）常被说成是引路者，也是智慧的守护者。我希望这个工具也能这样：安静地陪在你和智能体身边，看得见全貌，帮你们找到路。</td>
  </tr>
  <tr>
    <th width="260" align="center">名字的由来</th>
    <td width="940" align="left">Cartographer 是绘制地图的人。这个项目从一开始做的就是这件事：把代码库，连同它周围的产品、设计和工单，画成一张人和智能体都能读懂的地图。地图不会替你走路。它让你看到自己在哪里、什么和什么相连，以及动了一处会牵动哪些地方。</td>
  </tr>
</table>

---

# 效果演示

<p align="center">
  <a href="docs/assets/video/the-cartographer-walkthrough-zh.mp4">
    <img src="docs/assets/gifs/impact.gif" alt="在 Explorer 中查找并选中一个符号，再打开 Impact，查看受影响的符号和需要运行的测试" width="100%">
  </a>
</p>

<p align="center"><a href="docs/assets/video/the-cartographer-walkthrough-zh.mp4">观看完整演示视频（78 秒，中文字幕，无声音）</a></p>

## 亲自浏览你的图谱

Explorer 直接打包在 `the-cartographer` 可执行文件里，不需要另外安装。打开后首先是 Start 页，上面有三个问题：这个功能做了什么？改了这里会影响什么？这个分支改了什么？选一个，就会进入能回答它的视图。

Flow、Impact 和 Changes 都以一句话的结论开头。以示例应用的 Pay Now 按钮为例，Flow 会显示：*“Pay Now reaches 3 functions across 2 packages, requests POST /api/orders, writes to orders, reads inventory and publishes order.created.”*（经过两个包里的 3 个函数，请求 `POST /api/orders`，写入 `orders`，读取 `inventory`，并发布 `order.created`。）

地图会画出每一个符号，有三种布局可以切换：**Ring（环形图）**看依赖关系，**Web（网状图）**看模块聚合，**Tree（树状图）**看层级支撑。

<p align="center"><img src="docs/assets/gifs/map.gif" alt="地图在 Ring、Web 与 Tree 三种布局之间平滑切换" width="100%"></p>

<table>
  <tr>
    <th width="260" align="left">视图</th>
    <th width="940" align="left">回答的问题</th>
  </tr>
  <tr>
    <td><strong>Start</strong></td>
    <td>你想了解什么？</td>
  </tr>
  <tr>
    <td><strong>Map</strong></td>
    <td>这个代码库是怎么组织起来的？</td>
  </tr>
  <tr>
    <td><strong>Data</strong></td>
    <td>每张数据表或事件由谁读、由谁写？</td>
  </tr>
  <tr>
    <td><strong>Product</strong></td>
    <td>每个功能都有设计稿、实现和测试吗？</td>
  </tr>
  <tr>
    <td><strong>Health</strong></td>
    <td>哪些地方比较脆弱？</td>
  </tr>
  <tr>
    <td><strong>Changes</strong></td>
    <td>这次改动给结构带来了什么变化？</td>
  </tr>
  <tr>
    <td><strong>Links</strong></td>
    <td>这个符号直接连着哪些上下游？</td>
  </tr>
  <tr>
    <td><strong>Flow</strong></td>
    <td>运行时一步步发生了什么？</td>
  </tr>
  <tr>
    <td><strong>Impact</strong></td>
    <td>改了这里，可能会影响什么？</td>
  </tr>
</table>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="Explorer 环形视图展示全部符号与跨文件依赖" width="100%">
  </picture>
</p>

每个视图的说明和快捷键请见 [Explorer 指南](docs/explorer.md)（英文）。

---

# 快速开始

**之前用的是 CodeGraph？** 这是同一个项目，只是换了名字，你现有的配置可以继续使用。具体变化请看[从 CodeGraph 迁移](docs/migrating-from-codegraph.md)（英文）。

### 一键接入编程智能体

点一下即可，无需预先安装（需要 Node.js 18 或更高版本）：

<a href="https://cursor.com/en/install-mcp?name=the-cartographer&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi90aGUtY2FydG9ncmFwaGVyQGxhdGVzdCIsIm1jcCJdfQ=="><img alt="将 The Cartographer 添加到 Cursor" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522the-cartographer%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fthe-cartographer%2540latest%2522%252C%2522mcp%2522%255D%257D"><img alt="在 VS Code 中安装 The Cartographer" src="https://img.shields.io/badge/VS%20Code-Install%20The%20Cartographer-2a49c9?style=for-the-badge" height="28"></a>

也可以把下面这段话直接发给任意编程智能体：

```text
请帮我安装 The Cartographer。运行：npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
告诉我它改动了哪些文件。如果有文件未被改动，把它输出的配置片段给我看，并在编辑该文件前先征求我的同意。
最后提醒我重启智能体以加载 The Cartographer。
```

<p align="center"><img src="docs/assets/gifs/install.gif" alt="让编程智能体安装 The Cartographer：它运行 the-cartographer setup，再由 the-cartographer doctor 报告版本 0.3.0、状态 ok" width="90%"></p>

<table>
  <tr>
    <th width="330" align="left">智能体</th>
    <th width="870" align="left">以插件方式安装</th>
  </tr>
  <tr>
    <td>Claude Code</td>
    <td><code>/plugin marketplace add y-wenbin/the-cartographer</code>，然后 <code>/plugin install the-cartographer@y-wenbin-the-cartographer</code></td>
  </tr>
  <tr>
    <td>OpenAI Codex</td>
    <td><code>codex plugin marketplace add y-wenbin/the-cartographer</code>，然后在插件列表中安装 The Cartographer</td>
  </tr>
  <tr>
    <td>Cursor、VS Code / Copilot、Antigravity、OpenCode</td>
    <td><code>npx -y @y-wenbin/the-cartographer setup --harness auto --scope global</code></td>
  </tr>
</table>

插件固定运行与它一同发布的那个 The Cartographer 版本，更新插件就能得到新版本。其他安装方式如何更新，请见[接入指南](docs/harnesses/README.md#getting-new-versions)（英文）。

### 1. 安装命令行工具

所有安装脚本与启动器在解压前都会自动校验 GitHub Release 发布的 SHA-256 校验和。

**macOS 和 Linux（x64 / ARM64）**

```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

**Windows（PowerShell，支持 x64 与 ARM64）**

```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**免预装直接通过 `npx` 运行**

```sh
npx -y @y-wenbin/the-cartographer doctor
```

**从源码构建**（需要 Rust 1.80+、Node 20+ 和 `pnpm`）

```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install
pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

安装完成后检查一下环境：

```sh
the-cartographer doctor
```

### 2. 建立索引并打开 Explorer

直接告诉你的智能体：

```text
用 The Cartographer 为这个项目构建知识图谱，然后打开 Explorer。
```

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="让编程智能体构建知识图谱：它运行 the-cartographer index，再启动 Explorer，先打开 Start 页面，然后显示 Ring 地图" width="90%"></p>

也可以自己运行：

```sh
cd /path/to/your/repo
the-cartographer index
the-cartographer serve
```

在浏览器打开 <http://127.0.0.1:7420>。The Cartographer 会生成 `.cartographer/graph.db`，并自动将其写入 `.git/info/exclude`，不会弄脏 `git status`。旁边的 `graph.db.lock` 是正常文件，用来防止两个程序同时改动你的笔记。

如果你只通过智能体使用，可以不运行 `the-cartographer index`。第一次提问时会自动建立索引，在非常大的代码库里可能需要一分钟或更久。

### 3. 连接你的编程智能体

如果已经用上面的方式一键接入，可以跳过这一步。否则，让 The Cartographer 自动识别并接入本机已安装的智能体工具（保留原有配置）：

```sh
the-cartographer setup --harness auto --scope global
```

想先预览改动可以加上 `--dry-run`。也可以单独指定工具：

- **Claude Code**：`claude mcp add --scope user the-cartographer -- the-cartographer mcp`（或运行 `the-cartographer setup --harness claude-code --scope global`，直接安全合并到 `~/.claude.json`）
- **Google Antigravity / Codex / Cursor / VS Code / OpenCode / DeepSeek Harness**：详见[接入指南](docs/harnesses/README.md)（英文）

### 4. 问第一个问题

把下面这段话直接发给你的智能体：

```text
用 The Cartographer 说明这个代码库是怎么组织的。
然后告诉我改动风险最大的三个符号，以及原因。
```

如果你想花十分钟跟着示例应用跑通全部流程并加上第一条 CI 规则，请看[完整快速入门](docs/quickstart_ZH.md)。

---

# 使用场景

### 你平时最常问的问题是什么？

<table>
  <tr>
    <th width="510" align="left">你的问题</th>
    <th width="210" align="center">文本搜索</th>
    <th width="240" align="center">语言服务器</th>
    <th width="240" align="center">The Cartographer</th>
  </tr>
  <tr>
    <td>这个名字出现在哪里？</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>谁调用了这个函数？</td>
    <td align="center">部分</td>
    <td align="center">✓</td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>改完之后该跑哪些测试？</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>哪个按钮会触发这段代码？</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>一次点击会读写哪些表或事件？</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>这个工单涉及哪些代码？</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>CI 能拦下不允许的依赖吗？</td>
    <td align="center"></td>
    <td align="center"></td>
    <td align="center">✓</td>
  </tr>
  <tr>
    <td>能安全地全局重命名这个符号吗？</td>
    <td align="center"></td>
    <td align="center">✓</td>
    <td align="center"></td>
  </tr>
</table>

The Cartographer 与编辑器相辅相成，而不是用来替代语言服务器。

### 从一次点击追踪到数据库

```sh
the-cartographer trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="Flow 视图依次播放七个步骤，从 Pay Now 按钮一路追踪到 orders 表与 order.created 事件" width="100%"></p>

一条命令就能看清从按钮出发，经过 `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created` 的完整链路，并一并列出关联的设计稿和 E2E 测试。

### 给智能体恰到好处的上下文

编辑共享代码前，智能体先调用 `context_pack`，在它设定的 token 预算内获取调用方、接口契约、数据表、事件、批注和相关的产品上下文。

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="询问修改 saveOrderRecord 之前需要了解什么：context_pack 返回调用方、数据表、事件、界面、功能和工单，并说明没有测试直接调用它" width="90%"></p>

接着，`impact_analysis`（或 `the-cartographer impact`）列出哪些代码依赖它，以及哪些测试会经过它。它会沿着调用、导入、HTTP 路由和事件查找。下面是[示例应用](fixtures/product-demo)中 `saveOrderRecord` 的部分回答：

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

受影响的符号默认只查到深度 3，回答里会写明；需要更多时可以加大深度。测试会一直查到深度 10，所以它能找到 API 另一端的浏览器测试，并列出中间的路径。每个列表默认最多 50 项，可以用 `limit` 调整；`totals` 始终是完整的数量。

这样的回答比它背后的代码短得多，但具体短多少，要看你问的是什么。在本代码库中，改动 `detect_file_cycles` 会影响 8 个文件，它们的全文总长度是列出它们的那份回答的 7.3 倍。在测量之前选定的六个符号里，这个倍数在 6 到 70 之间。影响较大的符号，回答只列出前 50 个文件，这也是倍数更高的原因之一。想自己核对，可以数一数 `impact_analysis` 的回答和受影响文件各有多少个字符。

### 把原因留在代码旁边

智能体可以用 `upsert_concept` 工具记下代码为什么写成这样。笔记保存在 `.cartographer/knowledge.yaml`，你可以像审查其他文件一样审查它。笔记可以写明原因（`why`）、否决过的方案（`rejected`）、一旦不成立会怎样（`if_broken`），以及出处（`source`）。

每条笔记都对应它描述的函数，以及一个必须真实存在的提交。函数改动或消失后，笔记会被标为过期，直到有人重新读过代码并再次保存：

```json
"stale": true,
"stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at f5c2cb6",
"summary": "[STALE: do not rely on this] saveOrderRecord writes the order before the event goes out."
```

The Cartographer 能发现代码变了，但无法判断笔记当初写得对不对。

### 在合并之前拦下违规依赖

在 `.cartographer/policy.yaml` 中写下团队约定：

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

在本地或 CI 中运行 `the-cartographer check`。一旦违规，命令会以退出码 `1` 结束，并列出具体的路径。

没能检查的规则同样算失败。如果把 `web/**` 误写成 `webb/**`，你看到的不会是通过，而是：

```text
this rule checked 0 files: `from: webb/**` matched 0 nodes. Correct the selector, or set `allow_empty: true` if this layer does not exist yet
```

写错的键名，以及 `--policy` 指定了不存在的文件，也都会报错。`forbid_paths` 只沿着置信度不低于 0.90 的连线查找，所以推测的连线不会让构建失败。这个门槛可以用 [`min_confidence`](docs/configuration.md#rules) 调整。

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="询问改动是否符合架构规则：the-cartographer check 发现 web 目录中的 saveDraft 直接写入了 orders 表" width="90%"></p>

对于 Pull Request，`the-cartographer pr-walkthrough --base main --format md` 会总结结构上的变化。它从你的分支离开 `main` 的那个提交开始比较；如果 `main` 之后又有新提交，也会告诉你。

全部八个案例（包括批注和离线 HTML 导出）请查看[使用场景](docs/use-cases.md)（英文）。

---

## 工作原理

The Cartographer 把你的项目变成一张图谱：**符号**（函数、按钮、路由、数据表、工单），以及它们之间的**连线**。本节说明图谱如何存储，不同语言的代码如何相连，以及工单和功能如何加入其中。

图中的名称、连线和置信度都是 The Cartographer 的真实输出，来自两个很小的示例项目。

- [为什么选择 SQLite、WAL 和 FTS5？](#为什么选择-sqlitewal-和-fts5)
- [多种语言的代码如何变成一张图谱？](#多种语言的代码如何变成一张图谱)
- [工单、功能和设计稿如何加入图谱？](#工单功能和设计稿如何加入图谱)

### 为什么选择 SQLite、WAL 和 FTS5？

图谱要留在你的电脑上，要在几毫秒内回答问题，还要同时供智能体、Explorer 和 CI 使用。由此有了三个选择：

<table>
  <tr>
    <th width="320" align="left">需求</th>
    <th width="480" align="left">选择</th>
    <th width="400" align="left">代价</th>
  </tr>
  <tr>
    <td>不必安装、运行或登录任何服务</td>
    <td><strong>SQLite</strong> 内置在 <code>the-cartographer</code> 程序里，整张图谱就是一个文件：<code>.cartographer/graph.db</code></td>
    <td>沿连线查找需要递归查询，而图数据库有专门的查询语言</td>
  </tr>
  <tr>
    <td>更新图谱的同时也能读取</td>
    <td><strong>WAL</strong>（预写日志）把新的改动放在单独的文件里，直到写完</td>
    <td>同一时间只能有一个写入者，文件必须在本地磁盘上，不能放在网络盘</td>
  </tr>
  <tr>
    <td>不记得准确名称也能找到符号</td>
    <td><strong>FTS5</strong> 是 SQLite 自带的单词索引，与图谱在同一个事务中更新</td>
    <td>数据库文件更大，也不支持按含义搜索</td>
  </tr>
</table>

**SQLite：问题沿着连线走。** 一张表存符号，另一张表存连线。要找出谁依赖 `orders`，SQLite 先查指向它的连线，再查指向那些结果的连线。索引会直接定位到匹配的行。

<p align="center"><img src="docs/assets/gifs/how-graph-zh.gif" alt="左边是连线表，右边是图谱。查询谁依赖 orders 表：第一步找到 save_order 和 SendReceipt，第二步找到 create_order 和 test_save_order" width="100%"></p>

文件也是整体保存的：一个文件的符号和它的“已完成”标记在同一个事务中写入。即使索引中断，也不会留下只存了一半的文件。

**WAL：没有人需要等索引器。** 没有 WAL 时，正在读取的程序可能挡住写入的程序，反过来也一样。有了 WAL，新的行写进日志，读取者看到的始终是上一个完成的版本。刚保存的文件还在索引时，智能体照样可以提问。

<p align="center"><img src="docs/assets/gifs/how-wal-zh.gif" alt="索引器把新的行写入日志，SQLite 之后再把日志复制到主文件，智能体、Explorer 和 the-cartographer check 同时读取两者。时间线显示：没有 WAL 时问题要等待，使用 WAL 时立即得到回答" width="100%"></p>

**FTS5：直接查单词。** FTS5 就像书末的索引：每个单词都列出用到它的符号。The Cartographer 先找完全一致的名称，再查单词索引，如果结果还没排满，再匹配名称的一部分。

<p align="center"><img src="docs/assets/gifs/how-search-zh.gif" alt="搜索 orders：名称完全一致的排在最前，其次是单词索引匹配的结果，最后是名称部分匹配的结果" width="100%"></p>

在一个有 23,922 个符号的测试项目中，查一个单词不到 0.4 毫秒，而逐行读完整张表约需 15 毫秒。

### 多种语言的代码如何变成一张图谱？

无论用什么语言，每个文件都经过同样的五步。不需要编译，也不用 AI 模型，所以同样的代码总会得到同样的图谱。

<p align="center"><img src="docs/assets/gifs/how-pipeline-zh.gif" alt="从文件到图谱的五步：查找文件，选择语言，用 Tree-sitter 读取结构，连接不同文件中的名称，用规则连接各层。结果保存在 .cartographer/graph.db" width="100%"></p>

1. **查找文件。** 跳过 git 忽略的内容、构建目录，以及没有变化的文件。
2. **选择语言。** 由扩展名决定。`.h` 和 `.m` 由多种语言共用，所以还会查看文件开头的内容。
3. **读取结构。** [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) 把每个文件变成语法树。The Cartographer 保存其中的符号，并记下所有导入和调用，留给下一步。
4. **连接名称。** 为每个调用找到它所指的符号。
5. **连接各层。** 用规则找出路由、数据表、事件和按钮。

**不同的语言，在共用的东西上相遇。** TypeScript 不能直接调用 Python 函数，但两边都提到了 `POST /api/orders`。The Cartographer 把这个路由也当作一个符号，让两边都连到它。数据表和事件也是如此。

<p align="center"><img src="docs/assets/gifs/how-languages-zh.gif" alt="TypeScript、Python 和 Go 文件与图谱并排显示。TypeScript 函数 pay 与 Python 函数 create_order 在路由 POST /api/orders 相遇，Python 与 Go 在事件 order.created 和数据表 orders 相遇" width="100%"></p>

<details>
<summary><strong>The Cartographer 怎么知道一个调用指的是哪个函数？</strong></summary>

<br>

很多函数会重名，所以 The Cartographer 从最近的地方找起，每条连线都会记录有多确定：

<p align="center"><img src="docs/assets/gifs/how-resolve-zh.gif" alt="为 save_order 调用依次检查五项：同一文件、导入的文件、对象名称、同一目录里唯一、整个项目里唯一。第二项匹配，连线的置信度为 0.90" width="100%"></p>

<table>
  <tr>
    <th width="660" align="left">源代码能说明什么</th>
    <th width="200" align="right">置信度</th>
    <th width="340" align="left">标记</th>
  </tr>
  <tr>
    <td>它在调用处的外层声明，或属于同一文件里的类型</td>
    <td align="right">0.95</td>
    <td>确定</td>
  </tr>
  <tr>
    <td>由明确的导入引入，或属于另一个文件里的类型</td>
    <td align="right">0.90</td>
    <td>确定</td>
  </tr>
  <tr>
    <td>名称符合，但对象的类型或导入不明确</td>
    <td align="right">0.60 到 0.72</td>
    <td>推测（Inferred）</td>
  </tr>
  <tr>
    <td>有几个同样符合</td>
    <td align="right">0.40</td>
    <td>有歧义（Ambiguous）</td>
  </tr>
</table>

如果都不符合，就不连线。连错比缺少更糟，因为你不会察觉。The Cartographer 会记下这次调用和原因：`unexported_target`、`cross_language`、`external_module`、`builtin_method`、`common_name`、`other_symbol` 或 `ambiguous`。如果这些调用可能是遗漏的调用方，影响分析的回答会提到它们；`the-cartographer capabilities` 则统计整个项目的数量。

如果需要编译器级别的精确度，可以导入 [SCIP 索引](docs/configuration.md#scip-indexes)。

</details>

<details>
<summary><strong>保存文件时会发生什么？</strong></summary>

<br>

只会重新读取你改动的文件。其他文件的导入和调用早已存在数据库里，文件之间的连线直接从那里重建，结果与重新索引时一样。

<table>
  <tr>
    <th width="600" align="left">在 Apple Silicon Mac 上</th>
    <th width="300" align="right">读取的文件数</th>
    <th width="300" align="right">索引时间</th>
  </tr>
  <tr>
    <td>本仓库，首次索引</td>
    <td align="right">257</td>
    <td align="right">约 0.34 秒</td>
  </tr>
  <tr>
    <td>本仓库，改动一个文件后</td>
    <td align="right">1</td>
    <td align="right">约 0.20 秒</td>
  </tr>
  <tr>
    <td>更大的项目，首次索引</td>
    <td align="right">2,156</td>
    <td align="right">约 3.3 秒</td>
  </tr>
</table>

以上时间包含第 1 到第 4 步。第 5 步还需要一点时间：改动一个文件后，整条命令约用 0.17 秒。

智能体不需要为此做任何事。每次 MCP 回答之前都会先重新读取改动过的文件；没能更新的文件，或因语法错误或嵌套过深只读了一部分的文件，都会在回答中列出。如果升级改变了数据库格式，第一次索引会把所有文件重读一遍。

</details>

### 工单、功能和设计稿如何加入图谱？

工单、功能和设计稿同样是符号。The Cartographer 从四个地方找到它们，并分别连到所属的代码。

<p align="center"><img src="docs/assets/gifs/how-links-zh.gif" alt="代码注释、product.yaml、工单系统和提交信息，分别通向 Figma 设计稿、Checkout 功能和工单 SHOP-12，再连到所属的界面、按钮、路由和函数" width="100%"></p>

<table>
  <tr>
    <th width="260" align="left">位置</th>
    <th width="540" align="left">你要做的</th>
    <th width="400" align="left">连接的内容</th>
  </tr>
  <tr>
    <td>提交信息</td>
    <td>写上工单编号，例如 <code>SHOP-12 Save each order once</code></td>
    <td>工单与你改动的文件和函数</td>
  </tr>
  <tr>
    <td>代码里的注释</td>
    <td>写 <code>// @ticket SHOP-12</code>，或粘贴 Figma、Framer 地址</td>
    <td>工单或设计稿与这段代码</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md#features"><code>.cartographer/product.yaml</code></a></td>
    <td>为功能命名，并列出它的路由、目录或按钮</td>
    <td>功能与它的代码、设计稿、需求文档和工单</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md#tickets">你的工单系统</a></td>
    <td>运行 <code>the-cartographer sync-tickets</code>，数据可以来自 JSON、YAML 或 CSV 导出文件、GitHub Issues，或你自己的脚本</td>
    <td>每个工单的标题、状态，以及对应的功能</td>
  </tr>
</table>

前两种不需要任何设置。你可以从它们开始，以后再添加功能。

注释会在你保存文件后自动读取。提交信息则在运行 `the-cartographer index` 时读取。

`product.yaml` 用路由、目录和按钮来描述功能，而不是列出固定的函数。之后加到这些位置的新代码会自动归入该功能。

<details>
<summary><strong>一次提交如何对应到具体的函数？</strong></summary>

<br>

Git 记录了每次提交改动的行，图谱则知道每个函数覆盖哪些行。两者重叠的地方，The Cartographer 就会加上连线。

<p align="center"><img src="docs/assets/gifs/how-commit-zh.gif" alt="提交 SHOP-12 改动了 api/store.py 的第 2 行。第 1 到 3 行属于 save_order，所以这个函数会连到工单；第 6 到 7 行的 total 则不会" width="100%"></p>

改动的行是与当前代码对比的。如果代码后来移动过，较早提交的连线可能会有偏差。默认读取最近 200 次提交，可以用 [`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code) 修改这个数字。

</details>

连接完成后，从哪一头都能提问：`the-cartographer ticket SHOP-12` 列出工单背后的代码，`the-cartographer impact save_order` 显示一处改动可能影响什么。

## 支持的语言（16 种）

TypeScript（`.ts`/`.tsx`）、JavaScript（`.js`/`.jsx`）、Java、Python、Go、Rust、R、C++、C、C#、Swift、MATLAB、Ruby、Kotlin、PHP 和 Rattle（`.rt`）。

## 坦诚说明它的局限

- The Cartographer 只做静态代码分析，不会运行你的程序，因此运行时动态拼装的调用可能无法捕获。
- 只有三种情况下连线才算确定：作用域内的声明、能追踪到声明的导入，以及代码写明或构造出的类型。其余的要么是带标记的推测，置信度低于 0.90，要么没有连线。
- 以下情况只能是推测、有歧义或无法解析：普通函数的返回值，循环变量和闭包变量，列表元素和解构出的字段，联合类型和没有类型的参数，不经导入就使用的同一个包里其他文件的类型，接口调用实际运行的是哪个实现，对象字面量里的函数或换了名称的函数（`import { save as store }`），以及被包装的处理函数，例如 `asyncHandler(save)`。如果需要编译器级别的精确解析，可以导入 [SCIP 索引](docs/configuration.md#scip-indexes)。
- 无法确定目标的调用只计数，不连线。所以，调用方列表为空并不能证明没有代码调用这个函数。
- 影响分析沿着调用查找，不看类型标注。只在签名里提到某个类的函数不会列出。
- 推荐运行的测试仅覆盖图谱中可见的路径——在 CI 中请继续保留完整测试套件。

## 文档索引

<table>
  <tr>
    <th width="260" align="left">文档</th>
    <th width="940" align="left">内容说明</th>
  </tr>
  <tr>
    <td><a href="docs/quickstart_ZH.md">快速入门</a></td>
    <td>约十分钟跑通索引、智能体接入与第一条 CI 规则</td>
  </tr>
  <tr>
    <td><a href="docs/use-cases.md">使用场景</a>（英文）</td>
    <td>八个带真实输出的实战案例</td>
  </tr>
  <tr>
    <td><a href="docs/explorer.md">Explorer</a>（英文）</td>
    <td>所有视图详解、截图与全部快捷键</td>
  </tr>
  <tr>
    <td><a href="docs/cli-reference.md">命令行参考</a>（英文）</td>
    <td>全部命令、参数与环境变量</td>
  </tr>
  <tr>
    <td><a href="docs/mcp-reference.md">MCP 参考</a>（英文）</td>
    <td>19 个工具、4 个提示词、4 个资源与 HTTP 守护服务</td>
  </tr>
  <tr>
    <td><a href="docs/configuration.md">配置指南</a>（英文）</td>
    <td>功能清单、策略规则、工单、设计稿与 SCIP 配置</td>
  </tr>
  <tr>
    <td><a href="docs/harnesses/README.md">接入指南</a>（英文）</td>
    <td>Claude Code、Antigravity、Codex、Cursor、OpenCode 与 DeepSeek 配置</td>
  </tr>
  <tr>
    <td><a href="docs/troubleshooting.md">故障排查</a>（英文）</td>
    <td>常见问题与解决方法</td>
  </tr>
  <tr>
    <td><a href="docs/migrating-from-codegraph.md">从 CodeGraph 迁移</a>（英文）</td>
    <td>新名字改变了什么，哪些可以照常使用</td>
  </tr>
  <tr>
    <td><a href="SECURITY.md">安全说明</a>（英文）</td>
    <td>本地信任模型、<code>--read-only</code> 与校验和验证</td>
  </tr>
</table>

---

## 参与贡献

非常欢迎提交 Issue、建议或 Pull Request。动手之前请先看一眼 [CONTRIBUTING.md](CONTRIBUTING.md)，提交前请运行完整测试：

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

# 许可证

The Cartographer 采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双重许可证，你可以任选其一。
