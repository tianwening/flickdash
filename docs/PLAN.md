# 个人跨平台启动器开发计划

2026-12-18 · 规划稿 · 建议在新仓库中保存为 `docs/PLAN.md`

目标是在 macOS 和 Windows 上用同一套键盘操作，快速打开应用、查找常用内容、运行命令和使用 Flickdash 原生扩展。两个平台都要交付可安装的客户端。主安装包尽量小，未启用插件的用户无需安装 Node.js。

**首个决策点**是用 20～40 小时验证两端的唤起体验、包体和一条真实插件流程。完成实测后再决定是否扩大兼容范围。这个阶段计入下文总预算。

## 当前执行顺序

以[扩展平台路线](EXTENSIONS.md)为准。先完成[数据迁移](RAYCAST_IMPORT.md)和[SDK 预览](SDK.md)，再验证样本插件和商店。下文的早期 Raycast 兼容实验、样本和工时仅作历史参考。

## 1. 开发从哪里开始

建议建一个独立的 GitHub **Private** 仓库，暂名 `launcher`，可在 GitHub 创建时勾选 README，然后克隆到本机。保留现有 Tinycast 仓库。两个仓库各有自己的 Git 历史和远端。

```text
~/Project/
├── launcher/                 新仓库，Codex 主文件夹
│   ├── AGENTS.md             新项目自己的协作规则
│   └── docs/PLAN.md          本文的工作副本
└── tinycast/                 上游源码，仅供查阅
```

1. 在 Codex 桌面端用新仓库创建本地项目。选择「编辑项目 / Edit project」→「添加文件夹 / Add folder」加入现有的 `tinycast`。确认 `launcher` 是「主文件夹 / Make primary」。
2. 在新项目开一个会话，粘贴下一节的开工提示。Codex 可以从 Tinycast 根目录复制这一份文档。也可以用 Finder 复制到新仓库的 `docs` 文件夹，改名为 `PLAN.md`。
3. 后续以新仓库中的计划、测试记录和规则为准。只提交新项目文件。无需复制整个 Tinycast、建立子模块或迁移这段聊天。
4. 两个附加文件夹都可能被编辑。「只读参考」是协作约定。如果需要严格限制写入，只挂新仓库，查阅上游时用下文的固定版本链接或系统只读权限。若界面没有多文件夹选项，也可以直接使用这一方案。
5. 在 Windows 上克隆同一个私人仓库。需要本地参考时将 Tinycast 单独克隆到旁边并重新添加。聊天同步不会把 Mac 上的源文件带到 Windows。远程执行任务也不能假设本机路径可见。

参考 [Codex 本地项目与多个文件夹](https://learn.chatgpt.com/docs/projects#use-local-projects-for-folders-and-codebases) 和 [AGENTS.md 的读取规则](https://learn.chatgpt.com/docs/agent-configuration/agents-md)。

## 2. 新项目第一条消息

以下内容可以直接复制。若已手动放好计划，跳过复制步骤即可。

```text
请先核对主工作目录和 Git 远端，确认当前在我的新启动器仓库。
Tinycast 是另一个仓库，只允许查阅，禁止向其中写入或提交。
如果 docs/PLAN.md 不存在，请从附加的 tinycast 根目录复制 LAUNCHER_PLAN.md
到新仓库的 docs/PLAN.md。若已存在，保留现有内容。先读计划和已有项目规则。
请把计划中的协作规则落实到新仓库 AGENTS.md，保留已有规则。
先完成 M0 双平台验证，检查本机开发环境，建立最小项目和双平台构建检查。
默认独立实现，先用一个可信的本地预编译插件验证，不复制 Tinycast 源码。
如果我还没给插件名单，先用自写测试插件打通流程，并标明真实插件待验。
在 docs/STATUS.md 记录已测平台、产物大小、失败项和下一步。
未实际运行的 Windows 或 macOS 测试要标为待验。先不发布、不推送。
```

### 新仓库 AGENTS.md 建议内容

```markdown
# 开发约定
- 开工前读取 docs/PLAN.md 和已有的 docs/STATUS.md。只在本仓库写文件。
- Tinycast 只供查阅。禁止在其目录中生成文件、修改 Git 状态或提交。
- 禁止递归删除、批量删除、通配符删除或删除目录。删除前确认目标是单个明确路径的普通文件。
- 双平台都是交付目标。核心业务使用 Rust，系统差异放到平台适配层。
- 默认独立实现。引入第三方代码前记录来源、版本、许可证和用途。
- 插件按需启用。禁止提交密钥、剪贴板数据、个人配置、下载的插件或真实用户数据。
- 每阶段记录两端构建和实测结果，明确区分已通过、失败、未测。
```

主文件夹决定新会话的默认工作目录、Git 操作和项目规则发现位置。Tinycast 自己的 Swift、Xcode 和 macOS 版本规则只适用于它自己的项目。

## 3. 需要用户提供什么

| 时机 | 用户提供 | Codex 承担 |
| --- | --- | --- |
| 开始 | 私人仓库或本地空目录，确认项目名 | 检查工具链、建立工程、编写规则、构建和测试 |
| M0 | 常用的 3～5 个插件名称或商店链接，说明最常用的命令 | 检查平台声明、依赖和权限，做一条真实端到端验证 |
| M1 前 | 列出每天必用的功能和两端期望的快捷键 | 排优先级，评估系统冲突，锁定第一版范围 |
| 双端验收 | 提供可用的 Windows 环境，必要时亲自授予系统权限、登录服务并反馈手感 | 准备安装包、执行可用环境中的测试、定位双端差异 |

不需要提前安装整套开发工具，也无需上传 Raycast 配置、令牌或剪贴板历史。开始时记录 macOS 和 Windows 版本、CPU 架构，按自己的两台机器优先构建。缺少某个平台时先用 GitHub Actions 编译和跑自动化测试，交互验收留给真实桌面。

| 优先级 | 功能或插件名 | 常用命令及预期结果 | Mac / Windows | 验证状态 |
| --- | --- | --- | --- | --- |
| P0 | 启动应用 | 输入中英文关键词，回车打开并还原焦点 | 两端 | 待测 |
| P0 | 自选插件 1 | 填写一次从输入到结果的完整操作 | 待确认 | 待选 |
| P1 | 自选插件 2 | 填写需要登录、文件或网络的操作 | 待确认 | 待选 |

## 4. 技术路线

| 层 | 首选实现 | 边界 |
| --- | --- | --- |
| 桌面壳 | Tauri 2 | 生命周期、托盘、窗口、IPC、打包。Mac 用 WKWebView，Windows 用 WebView2 |
| 界面 | React、TypeScript、Vite、Tailwind CSS v4、shadcn/ui（Radix UI）、CSS 变量 | 键盘导航、搜索、列表、设置、插件组件展示。基础原语置于 `src/components/ui/`，复用 `--c-*` 浅色/深色主题变量 |
| 核心 | Rust、SQLite、模糊匹配库 | 应用索引、排序、命令、历史、偏好。核心可脱离 Tauri 做单元测试 |
| 系统适配 | macOS 的 AppKit、辅助功能 API 和 Windows 的 Win32、UI Automation | 快捷键、窗口焦点、剪贴板、粘贴、应用枚举，按需写少量原生桥接 |
| 插件 | 按需启动的 Node.js 子进程、TypeScript SDK | 执行可信插件，暴露 @flickdash/api，输出可校验的组件树。宿主处理交互和系统能力 |

首版先保留桌面应用、Rust 核心、插件运行器三个部分。用一份命令模型表示应用、网址、脚本和插件操作。用户按回车时由 Rust 根据命令 ID 分派，前端不拼接 Shell 字符串。双端共用配置格式，路径、凭证和权限留在本机。

### 插件执行流程

1. 读取本地预编译插件的 `package.json`、命令和 `platforms`。先验证明确支持双端的插件。仅支持 macOS 的 AppleScript 命令在 Windows 标明不可用。
2. Rust 启动指定版本的 Node.js 子进程，用独立通信通道传递请求、结果和取消信号。M0 使用开发机已有 Node.js。正式版本再决定是否按需下载并校验运行时。
3. 在子进程中加载预编译 CommonJS，按会话提供 `@flickdash/api`，冻结旧兼容接口。先支持 `no-view`，再用 React Reconciler 生成列表、详情和动作的结构化数据。
4. Rust 校验消息后交给 React 渲染。动作通过会话 ID 和处理器 ID 回传。关闭窗口后丢弃过期结果，超时或崩溃可回收子进程。
5. M0 仅运行已审查的可信样例。普通 Node.js 进程能直接访问文件和子进程，IPC 校验与独立进程都不能单独构成安全沙箱。开放任意第三方安装前评估并验证两端的系统级隔离。插件代码不进入拥有 Tauri 权限的主 WebView。

先实现本地安装，再评估 GitHub 和商店下载。商店接口可能变化，接入前核对使用条款、插件许可证和更新校验。版本、运行时和卸载由 Rust 统一管理。不要依赖 Tinycast、Raycast 客户端或两个项目目录在运行时存在。

## 5. Tinycast 参考地图

固定参考版本为 [abue-ammar/tinycast @ 78ad5a9b](https://github.com/abue-ammar/tinycast/tree/78ad5a9bb6785de6a0944ce606dd7538c862b1d7)。以下路径均相对于 Tinycast 仓库根目录，可从本地附加目录或上游版本查阅。

| 参考路径 | 值得研究的行为 | 新项目处理方式 |
| --- | --- | --- |
| `docs/features/launcher.md`、`docs/features/palette.md` | 搜索排序、焦点、键盘操作 | 用自己的验收场景驱动 Rust 和 React 实现 |
| `docs/features/extensions.md` | 插件加载、命令模式、兼容缺口 | 建立兼容测试表，优先验证实际操作 |
| `Scripts/raycast-runtime/src/index.js`、`reconciler.js`、`api/components.js` | React 树序列化、动作回传、生命周期 | 优先参考协议设计，按需独立实现 |
| `Scripts/raycast-runtime/src/node-shims.js` | Node 模拟能力和 macOS 假设 | 优先实际 Node API，单独测试 Windows 盘符和分隔符 |
| `Tinycast/Features/Extensions/Service/ExtensionHostBridge.swift` | 剪贴板、存储、OAuth 和宿主调用 | 用 Rust 和平台接口实现 |
| `docs/features/clipboard.md`、`docs/features/hotkeys.md` | 历史去重、权限和快捷键冲突 | 用合成数据写双端回归测试 |

**默认只参考设计，不直接移植代码。** Tinycast 的 JavaScript 部分有复用价值，但运行时依赖自己的宿主桥和 macOS 假设。在 Node 下直接加载整套模拟层会引入冲突。若独立实现耗时过高，再单独评估复用范围和收益。

直接复制或改编源码前先核对上游 `LICENSE`、`NOTICE.md` 和具体文件的第三方许可。Tinycast 使用 AGPL-3.0。私人本机使用、向他人分发和通过网络向他人提供修改版的义务可能不同。私有仓库本身不改变许可证。复用时记录来源、版本、改动、授权和所需声明，未来对外提供前再核查。

## 6. 阶段、工时和完成标准

单人配合 AI 开发的粗估，包含调试。各阶段按增量计算，常用功能名单确认后调整。上一轮的 280～550 小时按以下顺序重新分配。

| 阶段 | 工时 | 交付和验收 |
| --- | ---: | --- |
| M0 技术验证 | 20～40 | 两端可构建最小包。热键呼出、中文输入、打开应用、Esc 收起并还原焦点。一个可信插件完成一次真实操作，记录运行时增量。缺少实测条件就标记待验 |
| M1 日常启动器 | 50～90 | 应用索引、模糊排序、别名、快捷链接、计算器、常用命令。重启后偏好保留，快捷键冲突给出提示 |
| M2 高频功能 | 50～100 | 根据用户清单实现剪贴板、文本片段、文件搜索、窗口管理。逐项验证两端粘贴、权限和路径行为 |
| M3 原生扩展 | 110～220 | 安装、偏好、存储、列表与动作、表单、按需 OAuth、后台命令。按真实插件逐个验收，单个插件失效不拖垮主程序 |
| M4 稳定使用 | 50～100 | 双端回归、安装升级、性能优化。剩余预算按需要选择 AI 或配置同步 |
| **合计** | **280～550** | 每周投入 10 小时约 28～55 周。覆盖个人常用集合，不承诺全商店可用 |

**M0 结束时先复盘。** 如果关键插件依赖专属服务或平台二进制，优先评估用自写命令替代。若热键和焦点体验不达标，先改平台窗口处理。若超出体积预算，分开检查核心、资源、WebView2 安装方式和插件运行时，避免先重写整个 UI。

主页命令完整浏览与虚拟滚动按[长列表规范](design/LARGE_LISTS.md)实施，配合[上下文动作规划](design/CONTEXT_ACTIONS.md)分阶段交付。

2026-12-27 · 上下文动作规划的窗口部分完成第一期：「搜索窗口」「工作区」两个子页已实现并接入统一动作、筛选与返回规则，窗口页另有按应用或屏幕的 ⌘P 筛选与最小化动作；同批补齐「搜索文件正文」和「截图搜索」（macOS 用 Spotlight 与系统 Vision，Windows 用 Windows Search 与 Tesseract）。Windows 目标与真机表现仍待验，进度见 [STATUS.md](STATUS.md)。

2026-12-28 · 补齐窗口页「移动到显示器」（跨屏保留相对位置与 DPI）、进程结束前的启动身份校验、Windows 进程 CPU 数据，并把 macOS 面板手动位置持久化到本机 SQLite。Windows 与 macOS 真机验收项见 [STATUS.md](STATUS.md)。

2026-12-28 · 推进三个重点：Windows 插件运行时落地 Job Object 强制容器（进程树回收、单活动进程、1 GiB 内存上限，AppContainer/令牌隔离仍待做）、商店链路客户端侧收口（默认索引统一 `main/dist/registry.json`、CLI `keygen`/`sign`、release 默认强制签名、v1→v2 更新与回滚互操作），并完成 macOS 自动化全量复验；远端商店发布、生产密钥与双端真机验收仍待用户在有权限的环境完成，见 [STATUS.md](STATUS.md)。

2026-12-28 · 收口本轮发布前风险并继续不依赖真机的后续项：P0–P2 审查修复和 `Network.fetch` 宿主侧取消已提交；扩展仓库完成自包含签名器、纯内存轮换演练、审核/发布/回滚流程与手动签名发布工作流；macOS 隐藏自检与 Release 性能基线通过（索引 1 万条 P95 4.58 ms、文件 1 万条 P95 2.55 ms）。当前重点转为 Windows AppContainer + Job 真机验收与双端真机验收，其次是真实服务验收、GitHub signing secret 配置后实跑，以及官网开发者中心内容；现状见 [STATUS.md](STATUS.md)。

2026-12-28 · 合并进程监控与系统监控为单一 `processes` 子视图（顶部 CPU / 内存 / 磁盘仪表 + 分组进程列表，保留筛选、复制指标、结束前确认与启动身份复验，旧 `system-monitor` 搜索入口落到同页）；Windows 插件运行时接入 AppContainer + Job Object 原子启动（空能力列表、最小只读 ACL、仅 stdin/stdout/stderr 句柄继承、`CREATE_SUSPENDED` 后挂 Job 再恢复，任何隔离失败均终止启动）。macOS 侧 930 项 Rust 测试、双目标 Clippy、前端 552 项测试与构建通过；AppContainer 真机行为、Windows 整仓构建和双端实机交互仍待验。

2026-12-29 · 原生渲染架构评估结论：保持 Tauri + React WebView 架构，**暂不迁移 GPUI / CPUI / Slint 等原生 UI**。现有实测已满足延迟目标（唤醒 P95 29.5–35.1 ms、1 万条匹配 P95 4.58–14 ms），未达标项集中在常驻内存（Debug 下 WebKit WebContent 约 155 MB）、WKWebView 默认约 60 fps 上限与冷启动首帧，且需先补 Release 基线再判断是否构成真实瓶颈。完整评估、方案评分与复核触发条件作为参考项保存于 [原生渲染架构评估](NATIVE_RENDERING_ASSESSMENT.md)，条件出现前不安排 PoC 或迁移。

## 7. 如何判断做得好不好

- **包体**：以单平台、单架构的 Release 安装包为准，首版争取 ≤15 MB。分别记录主安装包、首次下载量、安装后磁盘占用、Node 和插件增量。Windows 默认使用已有 WebView2，缺失时另计下载量。
- **响应**：每端记录硬件、操作系统和数据量。预热后执行 30 次，记录中位数与 P95。目标为热键触发到可输入 P95 ≤50 ms，1 万条记录的本地匹配 P95 ≤20 ms。目标尚未实测。
- **资源**：分别测量隐藏空闲、打开面板、运行插件和退出插件一分钟后的进程树。注明各系统的内存统计口径。
- **插件**：以「插件、命令、平台、版本」为一条记录，区分能加载、能渲染、完成主流程、部分可用、失败、平台不支持和未测试。两个平台分别统计。列明样本和分母，单独报告必用但平台不支持的命令。
- **隐私**：测试只用合成数据与临时配置，凭证保存在系统凭证库。默认不上传剪贴板和配置，不在日志中输出用户内容。

官方资料：[Raycast 扩展清单](https://developers.raycast.com/information/manifest) · [Tauri Windows 安装选项](https://v2.tauri.app/distribute/windows-installer/)
