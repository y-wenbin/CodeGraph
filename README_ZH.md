<p align="center">
  <img src="docs/assets/images/the-cartographer-banner-zh.png" alt="The Cartographer：面向你与 AI 编程助手的免费、平台无关、本地优先知识图谱" width="100%">
</p>

<p align="center">
  <a href="https://github.com/y-wenbin/the-cartographer/stargazers"><img alt="GitHub Stars" src="https://img.shields.io/github/stars/y-wenbin/the-cartographer?style=flat&color=2a49c9"></a>
  <a href="https://github.com/y-wenbin/the-cartographer/releases"><img alt="版本" src="https://img.shields.io/github/v/release/y-wenbin/the-cartographer?style=flat&color=2a49c9&label=version"></a>
  <a href="https://www.npmjs.com/package/@y-wenbin/the-cartographer"><img alt="npm 安装量" src="https://img.shields.io/npm/dt/%40y-wenbin%2Fthe-cartographer?style=flat&color=2a49c9&label=installs"></a>
  <img alt="19 个 MCP 工具" src="https://img.shields.io/badge/MCP%20tools-19-2a49c9">
  <img alt="16 种语言" src="https://img.shields.io/badge/languages-16-2a49c9">
  <a href="LICENSE-MIT"><img alt="许可证：MIT 或 Apache-2.0" src="https://img.shields.io/badge/license-MIT%20or%20Apache--2.0-2a49c9"></a>
</p>

<p align="left">
  <strong>🌐 语言：</strong>
  <a href="README.md">English</a> ·
  <strong>简体中文</strong> ·
  <a href="README_JA.md">日本語</a>
  <br>
  <strong>📖 页面导航：</strong>
  <a href="#演示">演示</a> ·
  <a href="#简介">简介</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="#使用场景">使用场景</a> ·
  <a href="#工作原理">工作原理</a> ·
  <a href="#许可证">许可证</a>
  <br>
  <strong>📚 文档链接：</strong>
  <a href="docs/quickstart_ZH.md">快速入门</a> ·
  <a href="docs/explorer.md">Explorer</a> ·
  <a href="docs/cli-reference.md">CLI</a> ·
  <a href="docs/mcp-reference.md">MCP 工具</a> ·
  <a href="docs/configuration.md">配置</a> ·
  <a href="docs/troubleshooting.md">故障排查</a>
</p>

<br>

---

# 演示

https://github.com/user-attachments/assets/c9fe22c7-f292-4b77-9b95-7355b6362110

<p align="center"><a href="docs/assets/video/the-cartographer-walkthrough-zh.mp4">观看中文字幕完整演示视</a></p>

<br>

---

# 简介

**The Cartographer 是一款面向你与 AI 编程助手的免费、平台无关、本地优先知识图谱工具。**

做产品从来不只是读懂代码——真正的上下文往往散落在需求工单、设计稿、原型和架构决策里。当这些信息彼此割裂时，无论是开发者还是 AI 助手，都只能靠猜来判断模块之间怎么关联、改一行代码会影响到哪里。

The Cartographer 只需读取一次代码仓库，就能把整个项目的脉络绘成一张地图，并在本地 SQLite 图谱中持续保持最新。

<br>

## 为什么与众不同

1. **打通“产品到代码”的完整链路，而不只是代码搜索**
   大多数工具只停留在函数和导入关系。如果你的团队使用设计工具和工单系统，The Cartographer 能把一个功能的完整垂直切片串起来：
   ```text
   工单 → 功能 → 设计稿 → 按钮 → 处理函数 → 路由 → 服务层 → 数据表或事件 → 端到端测试
   ```
   如果你只关注代码本身，它会自动跳过产品层，零配置构建纯粹的代码图谱。

2. **对把握程度与盲区保持彻底坦诚**
   每条连线都记录来源（语法树、框架规则、Git 历史、产品清单或 Agent 备注）。只有源码明确证明目标时才标记为*确定*；证据不足则标为*推断*，或直接记入未解析列表并写明原因，每次回复也都会交代哪些内容被截断或未能完整读取。

3. **100% 本地免费，同时服务开发者与 AI 助手**
   单个原生可执行文件 + 一个本地 SQLite 文件，无云端、零遥测，MIT / Apache-2.0 双许可开源。支持 16 种语言与主流 AI 工具（19 个 MCP 工具，单次回复 ≤ 24,000 字符），自带可视化 Explorer 与 CI 依赖门禁 `the-cartographer check`。

<br>

---

## 作者寄语

<table width="100%">
  <tr>
    <td width="22%" align="center"><img src="docs/assets/images/creator-avatar.png" alt="y-wenbin" width="84"><br><a href="https://github.com/y-wenbin">y-wenbin</a></td>
    <td width="78%" align="left"><em>“The Cartographer 最初只是我写给自己用的小工具，后来决定开源，希望能帮到你，让产品开发更顺手一些。它的灵感来自 <a href="https://github.com/Graphify-Labs/graphify">Graphify</a> 和 <a href="https://github.com/tt-a1i/archify">Archify</a>，不过在实现思路上有所不同，建议你也去看看它们的仓库，挑最适合自己工作流的工具。我自己在做产品方面还在不断学习，非常欢迎大家提出建设性的反馈！”</em></td>
  </tr>
</table>

<br>

### 名字与标志的由来

- **雪鸮（*ukpik*）：** 在因纽特文化中，雪鸮象征着安静的向导与智慧的守护者。我希望能让这个工具扮演这样的角色——静静陪在你和 AI 助手身旁，俯瞰全局，帮你找到方向。
- **The Cartographer（制图师）：** 制图师负责绘制地图。地图不会替你走完旅程，但它会清楚地告诉你现在身在何处、各处如何相连，以及挪动一处会牵动什么。

<br>

---

## 支持的语言（16 种）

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

## 亲自浏览可视化图谱

Explorer 直接编译在 `the-cartographer` 二进制中，无需额外安装。打开后的起始页提供三个入口问题（*这个功能做了什么？*、*改这里会影响什么？*、*当前分支改了什么结构？*），点选即可直达对应视图。

**Flow**、**Impact** 和 **Changes** 视图都会先用一句话给出结论。以示例应用中的 *Pay Now* 按钮为例，Flow 会总结道：*“Pay Now 经过 2 个包中的 3 个函数，请求 POST /api/orders，写入 orders，读取 inventory，并发布 order.created 事件。”*

**Map** 视图会绘制仓库中的每个符号，并支持三种布局自由切换：**Ring**（依赖关系）、**Web**（模块聚类）和 **Tree**（层级结构）。

<br>

<p align="center"><img src="docs/assets/gifs/map.gif" alt="Explorer 地图在 Ring、Web 和 Tree 三种布局之间平滑切换" width="100%"></p>

<br>

<table width="100%">
  <tr>
    <th width="22%" align="left">视图</th>
    <th width="78%" align="left">解答的问题</th>
  </tr>
  <tr><td><strong>Start</strong></td><td>你想了解什么？</td></tr>
  <tr><td><strong>Map</strong></td><td>整个代码库是如何组织的？</td></tr>
  <tr><td><strong>Data</strong></td><td>每张数据表或事件分别被谁读写？</td></tr>
  <tr><td><strong>Product</strong></td><td>每个功能是否都有对应的设计稿、实现和测试？</td></tr>
  <tr><td><strong>Health</strong></td><td>代码库中哪些地方比较脆弱？</td></tr>
  <tr><td><strong>Changes</strong></td><td>当前分支对整体结构带来了哪些变化？</td></tr>
  <tr><td><strong>Links</strong></td><td>与这个符号直接相连的节点有哪些？</td></tr>
  <tr><td><strong>Flow</strong></td><td>一步步的执行链路是怎样的？</td></tr>
  <tr><td><strong>Impact</strong></td><td>如果修改这里，可能会波及哪些地方？</td></tr>
</table>

<br>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/images/explorer-ring-dark.png">
    <img src="docs/assets/images/explorer-ring-light.png" alt="Explorer Ring 布局展示所有符号与跨文件依赖" width="100%">
  </picture>
</p>

完整视图说明和快捷键请查看 [Explorer 指南](docs/explorer.md)。

<br>

---

# 快速开始

> **之前在用 CodeGraph？** 这是同一个项目的新名字，现有配置会继续生效。变更详情请见 [从 CodeGraph 迁移](docs/migrating-from-codegraph.md)。

<br>

### 添加到你的 AI 编程助手

一键配置，无需预装（需要 Node.js 18 及以上）：

<a href="https://cursor.com/en/install-mcp?name=the-cartographer&amp;config=eyJjb21tYW5kIjoibnB4IiwiYXJncyI6WyIteSIsIkB5LXdlbmJpbi90aGUtY2FydG9ncmFwaGVyQGxhdGVzdCIsIm1jcCJdfQ=="><img alt="添加到 Cursor" src="https://cursor.com/deeplink/mcp-install-dark.svg" height="28"></a>
<a href="https://vscode.dev/redirect?url=vscode%3Amcp%2Finstall%3F%257B%2522name%2522%253A%2522the-cartographer%2522%252C%2522command%2522%253A%2522npx%2522%252C%2522args%2522%253A%255B%2522-y%2522%252C%2522%2540y-wenbin%252Fthe-cartographer%2540latest%2522%252C%2522mcp%2522%255D%257D"><img alt="安装到 VS Code" src="https://img.shields.io/badge/VS%20Code-Install%20The%20Cartographer-2a49c9?style=for-the-badge" height="28"></a>

或者直接将下面这段话粘贴给你的 AI 助手：

```text
帮我安装 The Cartographer。运行：npx -y @y-wenbin/the-cartographer setup --harness auto --scope global
告诉我它修改了哪些文件；如果有文件未自动修改，把打印出的配置片段展示给我，并在修改前先询问我。
最后提醒我重启当前助手以加载 The Cartographer。
```

<br>

<p align="center"><img src="docs/assets/gifs/install.gif" alt="让 AI 编程助手自动运行 setup 和 doctor 安装 The Cartographer" width="90%"></p>

<br>

<table width="100%">
  <tr>
    <th width="30%" align="left">AI 工具</th>
    <th width="70%" align="left">插件 / 安装命令</th>
  </tr>
  <tr>
    <td>Claude Code</td>
    <td><code>/plugin marketplace add y-wenbin/the-cartographer</code>，然后 <code>/plugin install the-cartographer@y-wenbin-the-cartographer</code></td>
  </tr>
  <tr>
    <td>OpenAI Codex</td>
    <td><code>codex plugin marketplace add y-wenbin/the-cartographer</code>，随后在插件列表中安装</td>
  </tr>
  <tr>
    <td>Cursor、VS Code / Copilot、Antigravity、OpenCode</td>
    <td><code>npx -y @y-wenbin/the-cartographer setup --harness auto --scope global</code></td>
  </tr>
</table>

插件会固定运行对应发行版本，更新插件即可同步升级。其他安装方式的升级方法见 [Harness 指南](docs/harnesses/README.md#getting-new-versions)。

<br>

### 1. 安装命令行工具

所有安装脚本在解压前都会校验 SHA-256 哈希值。

**macOS & Linux（x64 / ARM64）**
```sh
curl -fsSL https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.sh | sh
```

**Windows PowerShell（x64 / ARM64）**
```powershell
irm https://raw.githubusercontent.com/y-wenbin/the-cartographer/main/install.ps1 | iex
```

**免安装直接运行（`npx`）**
```sh
npx -y @y-wenbin/the-cartographer doctor
```

**从源码构建**（需要 Rust 1.80+、Node 20+、`pnpm`）
```sh
git clone https://github.com/y-wenbin/the-cartographer.git
cd the-cartographer
pnpm --dir packages/explorer-ui install && pnpm --dir packages/explorer-ui build
cargo install --path crates/cartographer-cli
```

检查安装状态：
```sh
the-cartographer doctor
```

<br>

### 2. 建立索引并打开 Explorer

直接对 AI 助手说：
```text
用 The Cartographer 为这个项目构建知识图谱，然后打开 Explorer。
```

<br>

<p align="center"><img src="docs/assets/gifs/quickstart.gif" alt="构建知识图谱并启动 Explorer" width="90%"></p>

<br>

或手动执行：
```sh
cd /path/to/your/repo
the-cartographer index
the-cartographer serve
```

在浏览器打开 <http://127.0.0.1:7420>。索引保存在 `.cartographer/graph.db`，并自动写入 `.git/info/exclude` 保持 `git status` 干净（旁边的 `graph.db.lock` 用于防止并发写入备注）。如果只通过 AI 助手使用，也可以跳过 `index`——首次提问时会自动构建索引。

<br>

### 3. 连接 AI 助手并提出第一个问题

若未使用上方的一键安装，可自动检测并配置本机已安装的 AI 工具（加 `--dry-run` 可先预览变动）：

```sh
the-cartographer setup --harness auto --scope global
```

*（各工具的单独配置见 [Harness 指南](docs/harnesses/README.md)。）* 接着可以这样提问：

```text
用 The Cartographer 介绍一下这个仓库的整体结构，并列出改动风险最高的三个符号及原因。
```

想用示例项目 10 分钟完整体验一遍图谱与 CI 规则？请看 [快速入门指南](docs/quickstart_ZH.md)。

<br>

---

# 使用场景

### The Cartographer 擅长解决什么问题？

<table width="100%">
  <tr>
    <th width="46%" align="left">你想知道的问题</th>
    <th width="18%" align="center">文本搜索</th>
    <th width="18%" align="center">语言服务器 (LSP)</th>
    <th width="18%" align="center">The Cartographer</th>
  </tr>
  <tr><td>这个名称出现在哪里？</td><td align="center">✓</td><td align="center">✓</td><td align="center">✓</td></tr>
  <tr><td>谁调用了这个函数？</td><td align="center">部分</td><td align="center">✓</td><td align="center">✓</td></tr>
  <tr><td>这次改动之后应该跑哪些测试？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>哪个界面按钮触发了这段代码？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>一次点击会读写哪些表或事件？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>哪些代码属于这个需求工单？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>CI 能否拦截不合规范的依赖路径？</td><td align="center"></td><td align="center"></td><td align="center">✓</td></tr>
  <tr><td>能否跨文件安全重命名符号？</td><td align="center"></td><td align="center">✓</td><td align="center"></td></tr>
</table>

The Cartographer 与你的编辑器相辅相成，而不是用来替代语言服务器。

<br>

### 从按钮点击一路追踪到数据库

```sh
the-cartographer trace-ux "Pay Now"
```

<p align="center"><img src="docs/assets/gifs/trace-ux.gif" alt="从 Pay Now 按钮经由 API 路由追踪到数据表与事件" width="100%"></p>

一条命令即可串联 `Pay Now` → `handlePay` → `POST /api/orders` → `saveOrderRecord` → `inventory` / `orders` / `order.created`，同时列出关联的原型稿与端到端测试。

<br>

### 为 AI 提供精准上下文与影响范围

修改共享代码前，Agent 调用 `context_pack`，在指定的 Token 预算内一次性拿到调用方、接口契约、数据表、事件、架构备注与产品上下文。

<p align="center"><img src="docs/assets/gifs/agent.gif" alt="context_pack 返回 saveOrderRecord 的完整结构化上下文" width="90%"></p>

<br>

随后通过 `impact_analysis`（或 `the-cartographer impact`）沿调用链、导入、HTTP 路由和事件列出所有依赖方和可达测试：

<p align="center"><img src="docs/assets/gifs/impact.gif" alt="在 Explorer 中查找符号并打开 Impact 视图查看受影响符号与需运行的测试" width="100%"></p>

例如在[示例应用](fixtures/product-demo)中查询 `saveOrderRecord`：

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

受影响符号默认追踪 3 层（超出时会明确提示），测试会追踪到 10 层以跨越 API 边界；列表默认最多返回 50 条，而 `totals` 始终保留完整总数。在本仓库随机抽取的 6 个符号中，完整阅读受影响文件的字符数是 `impact_analysis` 回复的 **6 到 70 倍**（其中 `detect_file_cycles` 为 **7.3 倍**）。

<br>

### 把设计原因留在代码旁边

Agent 可通过 `upsert_concept` 把“为什么这么写”（`why`、`rejected`、`if_broken`、`source`）记录到 `.cartographer/knowledge.yaml`，像普通代码一样参与 Git 评审。每条备注都锚定在具体符号和真实提交上——一旦对应代码发生变动或被删除，备注会自动标为过期，直到有人重新确认：

```json
"stale": true,
"stale_reason": "the code of `function::api/orders.ts::saveOrderRecord` changed after it was verified at f5c2cb6",
"summary": "[STALE: do not rely on this] saveOrderRecord writes the order before the event goes out."
```

<br>

### 在合并前拦截违规依赖

在 `.cartographer/policy.yaml` 中编写架构规则：

```yaml
version: 1
forbid_paths:
  - name: ui-must-not-touch-tables
    from: "web/**"
    to: "kind:table"
    max_depth: 2
max_cycles: 0
```

在本地或 GitHub Actions 中运行 `the-cartographer check`。一旦违规就会以退出码 `1` 失败并打印精确路径；若规则选择器匹配到 `0` 个文件同样会报错，避免像 `webb/**` 这样的拼写错误让 CI 假通过（如需允许为空，可设 `allow_empty: true`）。默认情况下，`forbid_paths` 只追踪置信度 `≥ 0.90` 的连线（可通过 [`min_confidence`](docs/configuration.md#rules) 调整），不会因为猜测而误报。

<br>

<p align="center"><img src="docs/assets/gifs/policy.gif" alt="the-cartographer check 拦截前端直接写入数据表的违规路径" width="90%"></p>

<br>

提 PR 时，运行 `the-cartographer pr-walkthrough --base main --format md` 可以自动生成从分支分叉点起的结构变化摘要，并在 `main` 已向前推进时给出提示。全部 8 个实战示例见 [使用场景文档](docs/use-cases.md)。

<br>

---

# 工作原理

The Cartographer 将整个项目建模为**符号**（函数、按钮、路由、表、工单）以及它们之间的**连线**。以下所有动图均来自真实示例项目的实际输出。

- [为什么选择 SQLite、WAL 与 FTS5？](#为什么选择-sqlitewal-与-fts5)
- [多语言代码如何汇成一张图谱？](#多语言代码如何汇成一张图谱)
- [工单、功能与设计稿如何接入图谱？](#工单功能与设计稿如何接入图谱)

<br>

### 为什么选择 SQLite、WAL 与 FTS5？

<table width="100%">
  <tr>
    <th width="28%" align="left">需求</th>
    <th width="42%" align="left">技术选型</th>
    <th width="30%" align="left">权衡代价</th>
  </tr>
  <tr>
    <td>零安装、无后台服务、免登录</td>
    <td>在 <code>the-cartographer</code> 内嵌 <strong>SQLite</strong>，整个图谱就是单文件 <code>.cartographer/graph.db</code></td>
    <td>图遍历通过递归 SQL 实现，而非专用图查询语言</td>
  </tr>
  <tr>
    <td>边更新索引边查询</td>
    <td><strong>WAL</strong>（预写日志）将写入与读取隔离</td>
    <td>同时仅支持单写者，且数据库需放在本地磁盘而非网络盘</td>
  </tr>
  <tr>
    <td>毫秒级模糊查找符号</td>
    <td><strong>FTS5</strong> 全文索引，与图谱在同一事务内更新</td>
    <td>数据库体积略大；基于词法检索而非向量语义</td>
  </tr>
</table>

<br>

**SQLite：每次提问都沿着连线展开。** 一张表存符号，一张表存连线。查询谁依赖 `orders` 时，SQLite 通过索引逐跳查找指向它的连线；每个文件都在单个事务内原子提交，中断也不会留下半成品。

<p align="center"><img src="docs/assets/gifs/how-graph.gif" alt="在 SQLite 中从 orders 表向上追踪调用链与测试" width="100%"></p>

<br>

**WAL：谁都不必等待索引器。** 写入会先进入预写日志，读取方继续看到上一份已提交的完整版本，因此保存文件并重新索引时，AI 助手依然能即时回答问题。

<p align="center"><img src="docs/assets/gifs/how-wal.gif" alt="WAL 模式让读取不必等待索引写入" width="100%"></p>

<br>

**FTS5：按词快速检索。** 查找时会依次尝试精确名称、FTS5 词索引和子串匹配。在包含 23,922 个符号的测试仓库中，FTS5 词查找耗时 **< 0.4 ms**，而全表扫描约需 15 ms。

<p align="center"><img src="docs/assets/gifs/how-search.gif" alt="精确匹配、FTS5 词索引、子串匹配的查找顺序" width="100%"></p>

<br>

### 多语言代码如何汇成一张图谱？

无论什么语言，每个文件都会走完相同的五步确定性流程——无需编译项目，也不调用大模型：

<p align="center"><img src="docs/assets/gifs/how-pipeline.gif" alt="从源码文件到 SQLite 图谱的五步流水线" width="100%"></p>

1. **发现文件** — 跳过 `.gitignore` 忽略项、构建目录与未改动文件。
2. **识别语言** — 根据扩展名判断，并对存在歧义的 `.h`、`.m` 文件检查文件头部内容。
3. **解析结构** — 通过 [Tree-sitter](https://tree-sitter.github.io/tree-sitter/) 提取符号、导入和调用。
4. **解析引用** — 跨文件匹配调用目标，并附带明确的置信度。
5. **跨层关联** — 通过框架规则连接路由、数据表、事件与 UI 元素。

<br>

**不同语言在共享契约处汇合。** TypeScript 无法直接调用 Python 函数，但两者都会提到 `POST /api/orders`、`orders` 或 `order.created`。The Cartographer 将这些契约建模为独立节点，把两侧连到一起。

<p align="center"><img src="docs/assets/gifs/how-languages.gif" alt="TypeScript、Python 与 Go 通过共享路由、事件和数据表相连" width="100%"></p>

<br>

<details>
<summary><strong>调用解析规则与置信度说明</strong></summary>

<br>

同名函数随处可见，因此系统会从最近的作用域开始逐级查找，并为每条连线记录把握程度：

<p align="center"><img src="docs/assets/gifs/how-resolve.gif" alt="调用解析优先级与置信度评分" width="100%"></p>

<table width="100%">
  <tr>
    <th width="56%" align="left">源码中的证据</th>
    <th width="20%" align="right">置信度</th>
    <th width="24%" align="left">标记</th>
  </tr>
  <tr><td>同一作用域内声明，或同文件类型上的方法</td><td align="right">0.95</td><td>确定 (Certain)</td></tr>
  <tr><td>明确导入，或跨文件已知类型上的方法</td><td align="right">0.90</td><td>确定 (Certain)</td></tr>
  <tr><td>名称吻合，但接收者类型或导入不明确</td><td align="right">0.60 – 0.72</td><td>推断 (Inferred)</td></tr>
  <tr><td>多个候选目标同样吻合</td><td align="right">0.40</td><td>歧义 (Ambiguous)</td></tr>
</table>

如果以上都不满足，则不建立连线——错误的连线比缺失更危险。系统会将该调用记入 `unresolved_calls` 并标注原因（`unexported_target`、`cross_language`、`external_module`、`builtin_method`、`common_name`、`other_symbol` 或 `ambiguous`）。如需编译器级别的精确解析，可导入 [SCIP 索引](docs/configuration.md#scip-indexes)。

</details>

<details>
<summary><strong>保存文件后的增量更新与耗时</strong></summary>

<br>

增量更新只重新解析发生改动的文件，跨文件连线则基于已存储的引用重建，确保结果与全量重建完全一致。

<table width="100%">
  <tr>
    <th width="50%" align="left">Apple Silicon Mac（步骤 1–4）</th>
    <th width="25%" align="right">读取文件数</th>
    <th width="25%" align="right">耗时</th>
  </tr>
  <tr><td>本仓库，首次全量索引</td><td align="right">257</td><td align="right">约 0.34 秒</td></tr>
  <tr><td>本仓库，修改 1 个文件</td><td align="right">1</td><td align="right">约 0.20 秒</td></tr>
  <tr><td>大型项目，首次全量索引</td><td align="right">2,156</td><td align="right">约 3.3 秒</td></tr>
</table>

每次 MCP 查询都会自动刷新改动文件，并明确列出因语法错误或嵌套过深而未能完整读取的文件。

</details>

<br>

### 工单、功能与设计稿如何接入图谱？

工单、功能和设计稿同样是图谱中的一等节点，来自以下四个来源：

<p align="center"><img src="docs/assets/gifs/how-links.gif" alt="将提交记录、注释、product.yaml 与工单系统接入图谱" width="100%"></p>

<br>

<table width="100%">
  <tr>
    <th width="24%" align="left">来源</th>
    <th width="42%" align="left">你需要做的</th>
    <th width="34%" align="left">建立的关联</th>
  </tr>
  <tr><td>Git 提交信息</td><td>写上工单编号（如 <code>SHOP-12 Save each order once</code>）</td><td>工单 → 修改过的文件与函数</td></tr>
  <tr><td>代码注释</td><td>添加 <code>// @ticket SHOP-12</code> 或 Figma / Framer 链接</td><td>工单或设计稿 → 对应代码</td></tr>
  <tr><td><a href="docs/configuration.md#features"><code>.cartographer/product.yaml</code></a></td><td>按路由、目录或按钮定义功能</td><td>功能 → 代码、设计稿、规范与工单</td></tr>
  <tr><td><a href="docs/configuration.md#tickets">工单系统</a></td><td>运行 <code>the-cartographer sync-tickets</code>（支持 JSON/YAML/CSV、GitHub Issues 或自定义脚本）</td><td>工单标题、状态及所属功能</td></tr>
</table>

前两种方式完全免配置。由于 `product.yaml` 使用选择器而非写死函数清单，这些路径下的新增代码会自动归入对应功能。

<br>

<details>
<summary><strong>一条提交记录如何精准定位到某个函数？</strong></summary>

<br>

工具会将 Git diff 的变更行号区间与函数的起止行号求交集（默认回溯最近 200 次提交，可通过 [`tickets.diff_hunk_commits`](docs/configuration.md#link-tickets-to-code) 调整）。

<p align="center"><img src="docs/assets/gifs/how-commit.gif" alt="通过 diff 行号交集将 SHOP-12 提交关联到 save_order 函数" width="100%"></p>

</details>

<br>

---

## 坦诚的局限性

- **仅做静态分析** — 不会执行你的程序，因此动态拼接的调用可能会遗漏。
- **严格的确定性标准** — 仅凭作用域、导入或显式类型确认的连线才标为确定。普通函数的返回值、循环/闭包变量、解构或列表元素、联合类型、无类型参数、别名导入（`import { save as store }`）、接口动态分派以及包装处理函数（`asyncHandler(save)`）都会保留为推断、歧义或未解析。需要编译器级精度请导入 [SCIP 索引](docs/configuration.md#scip-indexes)。
- **没有调用方 ≠ 死代码** — 无法确认的调用只计数不连线，调用方为空不代表该函数无人调用。
- **影响分析沿调用链展开** — 仅在签名中引用了某个类的函数不会被计入调用影响范围。
- **请保留完整的 CI 测试** — 推荐测试仅覆盖图谱中可见的路径，不能替代全量测试。

<br>

---

## 文档索引

<table width="100%">
  <tr>
    <th width="26%" align="left">文档</th>
    <th width="74%" align="left">内容概览</th>
  </tr>
  <tr><td><a href="docs/quickstart_ZH.md">快速入门</a></td><td>约 10 分钟从零构建图谱、接入 AI 助手并配置第一条 CI 规则</td></tr>
  <tr><td><a href="docs/use-cases.md">使用场景</a></td><td>8 个带真实输出的实战工作流</td></tr>
  <tr><td><a href="docs/explorer.md">Explorer</a></td><td>所有视图详解、截图与快捷键</td></tr>
  <tr><td><a href="docs/cli-reference.md">CLI 参考</a></td><td>全部命令、参数与环境变量</td></tr>
  <tr><td><a href="docs/mcp-reference.md">MCP 参考</a></td><td>19 个工具、4 个提示词、4 类资源及 HTTP 守护进程配置</td></tr>
  <tr><td><a href="docs/configuration.md">配置指南</a></td><td>功能清单（<code>product.yaml</code>）、架构策略（<code>policy.yaml</code>）、工单、设计稿与 SCIP</td></tr>
  <tr><td><a href="docs/harnesses/README.md">Harness 指南</a></td><td>Claude Code、Antigravity、Codex、Cursor、OpenCode、DeepSeek 接入说明</td></tr>
  <tr><td><a href="docs/troubleshooting.md">故障排查</a></td><td>常见问题与快速修复</td></tr>
  <tr><td><a href="docs/migrating-from-codegraph.md">从 CodeGraph 迁移</a></td><td>更名后的变化与向后兼容说明</td></tr>
  <tr><td><a href="SECURITY.md">安全说明</a></td><td>本地信任模型、<code>--read-only</code> 与校验和验证</td></tr>
</table>

<br>

---

## 参与贡献

欢迎提交 Bug 报告、想法和 Pull Request！发起 PR 前请阅读 [CONTRIBUTING.md](CONTRIBUTING.md) 并运行完整测试：

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

<br>

## 致谢

本项目在开发过程中得到了以下 AI 编程助手的协助：

<p align="left">
  <img height="32" alt="Anthropic" src="https://github.com/user-attachments/assets/7978b6b8-a03b-4db6-b4ca-2f643b3c99d7" />&nbsp;&nbsp;&nbsp;
  <img height="32" alt="Gemini" src="https://github.com/user-attachments/assets/5b64a424-3410-49d0-9e75-34bd57168433" />
</p>

<br>

---

# 许可证

The Cartographer 采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双重许可，你可以任选其一。

