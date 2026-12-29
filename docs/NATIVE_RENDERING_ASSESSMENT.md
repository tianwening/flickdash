# 原生渲染架构升级可行性评估

2026-12-29 · 调研与代码审查报告 · 未修改任何业务代码

> **状态：参考项，暂不实施。** 2026-12-29 结论是保持 Tauri + React WebView 架构，本报告只作为将来遇到性能瓶颈时的选型资料。复核触发条件见下方「复核触发条件」，条件未出现前不安排 PoC 或迁移排期。

## 复核触发条件（出现任一项再重新评估）

以下指标都应在 **Release 构建 + 同机同数据** 口径下测量，阈值可按当时目标调整：

1. 隐藏态**全进程**常驻内存（主进程 + WebKit/WebView2 全部子进程）经 `scripts/residency-run.sh` 实测仍高于约 150 MB，且用户明确要求 "< 50 MB"。
2. 物理热键到可输入 P95 经实测仍 > 50 ms，或冷启动首帧 > 100 ms，且 Web 侧优化（IPC 分批、WebView 生命周期、前端渲染）已无空间。
3. 120/144 Hz 被确认为硬需求（现状 WKWebView 默认约 60 fps 上限无法满足）。
4. 出现 WebView 架构无法解决的新瓶颈，例如大列表滚动在 60 Hz 稳定掉帧、或 IME / 焦点问题再次反复且无法在 Tauri/系统 WebView 层修复。

复核时先做报告第 14 节的 PoC-0（补基线）与第 13 节的同环境 A/B，再按第 17 节的准入 / 停止条件决定。基线未测之前不要因为"原生渲染理论上更快"而启动迁移。

## 0. 结论摘要

**四个问题的直接回答**

| 问题 | 结论 | 一句话理由 |
| --- | --- | --- |
| 1. 收益大不大 | **中等偏小，且集中在结构性项** | 唤醒 P95（29.5–35.1 ms）与 1 万条匹配 P95（4.58–14 ms）**现在已经达标**。2026-12-29 补测 Release 全进程隐藏态内存后，macOS 总 `phys_footprint` 约 **77.9 MiB**（旧 Debug 采样为 155 MB），Windows 在启用 WebView2 `SetMemoryUsageTargetLevel(LOW)` + `TrySuspend` 后 60s 工作集从 **378.32 MiB 降至 55.51 MiB**（Private 216.20 → 181.52 MiB），macOS 亦已提供默认关闭的实验高刷开关（120 Hz 屏实测 P50 8 ms）。剩余差异主要在冷启动首帧（74–141 ms）与私有偏好长期风险。 |
| 2. 难度大不大 | **大** | GPUI 仍是 pre-1.0（0.30.0→0.4.1 一个月内多次改包名/API）；Windows 中文 IME 有未关闭的上游 bug；macOS 27 毛玻璃在 GPUI 上刚出过回归；启动器的非激活面板/焦点语义要从零重建（现有代码为此踩过 9 次坑）。 |
| 3. 改造点大不大 | **分层看：大头能复用，小头很重** | Rust `core` 33k 行 + `platform` 21k 行**零 Tauri 依赖**，可直接复用。但 28k 行主面板前端要重写，162 个 Tauri 命令要拆成"UI 无关服务 + UI 适配"，插件声明式 UI 要再写一套原生渲染器。总投入约 **200–365 人日**，约等于 `docs/PLAN.md` 原总预算（35–69 人日）的 **3–5 倍**。 |
| 4. 建议 | **暂不迁移；先做低成本优化 + 基线补测** | 加权评分：现状 Tauri **7.10**，Tauri + 按需 WebView 优化 **7.52**，GPUI 混合 **5.30**，纯 GPUI **5.63**，CPUI **5.55**，Slint/egui **6.30**。即使把性能权重提到 60%，Tauri+优化仍最高（7.24）。 |

**一句话结论**

当前架构的瓶颈不在"WebView 渲染不够快"，而在**常驻进程/内存、生命周期策略、IPC 载荷与跨平台成熟度**。把这几项在 Tauri 内做掉，收益与代价之比远高于现在切换 GPUI 或 CPUI；原生渲染应保持为"基线补测后、由数据触发的可选项"。

---

## 1. 评估方法与证据分级

本报告的全部结论标注三档来源，不混用：

| 档位 | 含义 | 举例 |
| --- | --- | --- |
| **已验证** | 本仓库代码、已成文的实测记录（`docs/STATUS.md`、`docs/WAKE_FREEZE_POSTMORTEM.md`）或 2026-12-29 检索到的官方资料 | 162 个 Tauri 命令；P95 29.5 ms；gpui 0.4.1 已上 crates.io |
| **理论推断** | 由已验证事实和已知机制推导，未在本机实测 | 混合方案下内存收益会被常驻 WebView 抵消 |
| **待验证** | 没有同环境实测数据，或上游资料存在冲突 | 原生方案的真实唤醒 P95、Windows 中文 IME、各框架的毛玻璃现状 |

**做了什么**

- 通读 `docs/PLAN.md`、`docs/STATUS.md`（3603 行）、`docs/WAKE_FREEZE_POSTMORTEM.md`、`docs/ARCHITECTURE_REVIEW.md`、`docs/THIRD_PARTY.md`。
- 统计 Rust 6 个 crate（约 79.8k 行）、前端 144 个 ts/tsx 文件（约 39.9k 行）、162 个 Tauri 命令、81 个 async 命令、79 处 `spawn_blocking`。
- 审查 `lib.rs` 的显示/隐藏/焦点/材质、`material.rs`、`state.rs`、`icon.rs`、`main.tsx`、`ipc.ts`、`tauri.conf.json`、`vite.config.ts`。
- 2026-12-29 检索 GPUI、GPUI Kit/gpui-component、tauri-plugin-gpui、CPUI/Winc、Slint、Iced、egui 的官方仓库、文档与 Issue。

**没做什么**

- 没有启动应用、没有跑基准、没有改任何文件、没有构建。
- 没有做同环境 A/B（本阶段不具备条件，见第 13、14 节）。
- 外部数据全部来自公开资料；不同项目的官方 Benchmark 只用于判断"机制上是否可能"，**不作为同环境性能结论**。

---

## 2. 当前架构分析

### 2.1 分层与规模（已验证）

```text
flickdash/
├── src/                      React 19 + TS + Vite 8 + Tailwind 4（144 文件，~39.9k 行）
│   ├── App.tsx               1945 行 主页/子视图外壳
│   ├── hooks/useLauncher.ts  3881 行 状态机、搜索、键盘、焦点、生命周期
│   ├── actions/registry.ts   1614 行 上下文动作构建
│   ├── components/           79 文件 20740 行（含设置 5156、图标 1650）
│   ├── launcher/             10 文件 1176 行 纯逻辑（subviews/keyboard/selection/ready/keepAlive）
│   ├── lib/                  26 文件 3735 行 纯逻辑（文件搜索/Emoji/剪贴板/计算器…）
│   ├── plugin/               3 文件 1050 行 插件树渲染（PluginView 1094 行）
│   ├── locales/              1889 键 × zh-CN / en-US
│   ├── ipc.ts                1073 行，162 个 invoke 调用点
│   └── styles.css            330 行（预算 350），约 20 个 --c-* 令牌
├── src-tauri/                Tauri 2.13.1（~79.8k 行 Rust）
│   ├── src/                  24495 行 app 壳：162 个命令、state、plugin、material、hotkey、tray、windows
│   └── crates/
│       ├── core/             33047 行 · 零 Tauri 依赖 · 索引/模糊匹配/排序/存储/剪贴板/导入/OAuth/插件协议
│       ├── platform/         20662 行 · 零 Tauri 依赖 · AppKit(NSWindow/NSPanel/NSVisualEffectView…) + Win32
│       ├── packages/         579 行 · 纯解析器
│       ├── geom/             353 行 · 纯几何
│       └── browser-bridge/   647 行 · 协议
├── plugin-runtime/           Node 子进程运行时（12 文件 3531 行 JS，产物 runtime.cjs 468 KB）
└── plugin 打包 / sdk / cli   @flickdash/api 类型合约
```

### 2.2 与 Tauri 的耦合面（已验证）

| 位置 | 耦合内容 | 规模 |
| --- | --- | --- |
| `crates/core`、`crates/platform` | **无** `tauri` 依赖（`rg` 仅命中注释与测试夹具路径） | 53.7k 行 |
| `src-tauri/src` | `#[tauri::command]` 162 个、`AppHandle` 出现在 27 个模块、`emit` 23 种事件、`tauri_plugin_global_shortcut`、`tauri-nspanel`、`tauri::window::Effect` | 24.5k 行 |

**这是本次评估最重要的既有资产**：核心业务已经满足 `docs/ARCHITECTURE_REVIEW.md` 定的边界（core 无窗口、无 AppHandle、可脱离 Tauri 单测）。换 UI 不需要重写 core，只需要重写 app 壳中"UI 适配"那一层。

### 2.3 主窗口与唤醒链路（已验证）

| 环节 | 现状 |
| --- | --- |
| 主窗口配置 | 720×460、`decorations:false`、`transparent:true`、`alwaysOnTop:true`、`visible:false`、`shadow:false`，启动即创建一个常驻 WebView |
| macOS 面板 | `tauri-nspanel 2.1.1` 把主窗口子类化成 `NSPanel`（`can_become_key_window:true`、`is_floating_panel:true`、`becomes_key_only_if_needed:false`），`show_and_make_key()` 不抢前台应用 |
| 焦点 | `focus_webview_with_retry()` 在 0/40/120/300 ms 重试 `makeFirstResponder(WKWebView)`；前端还有 0/16/40 ms 三次 `input.focus()` |
| 就绪判定 | 前端确认 `document.activeElement` 是搜索框后再上报 `report_ready`；隐藏时上报被拒 |
| 冷启动竞态 | `launcher://shown` 可能在 JS 订阅前发出，用 `shown_generation` 命令补查去重 |
| 材质 | `material.rs`：macOS 用 `NSVisualEffectView`，Windows 用 `Effect::Acrylic / Sidebar / Popover`，失败/降透明时回退实色；圆角 28 |
| 次要窗口 | 设置 780×580、便签、预览三个窗口由 `WebviewWindowBuilder` **按需创建**，`close()` 后由 Tauri 销毁 |
| 热键 | `tauri-plugin-global-shortcut`，macOS ⌘Space，Windows Ctrl+Space |

**关键事实**：`docs/WAKE_FREEZE_POSTMORTEM.md` 记录了 2026-12-20 至 12-23 的 **9 次唤醒/焦点/无响应事故**，根因全部落在 wry / tao / tauri-nspanel / NSPanel 的焦点状态机，包括"第二次呼出键盘失效""失焦误隐藏""面板可见但 WebView 不合成""图标同步提取阻塞主线程"等。这些经验是**当前架构最贵的沉没成本**，任何原生方案都要重新积累一遍。

### 2.4 数据流与 IPC（已验证）

| 项 | 数据 |
| --- | --- |
| 命令面 | `generate_handler!` 162 项，前端 `invoke` 162 个不同名字，`check:ipc` 162/162 通过 |
| 事件面 | 前端 `onEvent` 监听 27 种，`launcher://*` 为主 |
| 图标 | Rust 提取 PNG → base64 `data:image/png;base64,...` → `img`；缓存 256 条、并发 4 |
| 媒体/预览 | 自定义协议 `flickdash-media://`（视频/音频/PDF，支持 Range） |
| 最大载荷 | `file_recent` 1 万条 = **1.9 MB JSON / 约 20 ms**；10 万条 = **19.3 MB / 约 170 ms**（`docs/STATUS.md:533`） |
| 主线程约束 | 81 个 async 命令、79 处 `spawn_blocking`，并有 `scripts/check-main-thread.mjs` 门禁 |

**结论**：当前 IPC 的瓶颈不是"每个命令的固定开销"，而是**一次性把整张列表序列化成 JSON 传输**。这个问题在原生架构下同样存在（除非原生 UI 直接读 Rust 结构体引用），但在 Web 架构下**可以单独优化**（分批、游标、二进制通道）。

### 2.5 插件链路（已验证）

```text
Node 子进程（plugin-runtime，Receact reconciler）→ JSON 声明式树（RenderNode: id/type/props/children）
   → Rust 校验每一帧 → 事件到 WebView → React PluginView 渲染
```

- 树节点类型 20+：`List / Grid / Detail / Form.*(9 种字段) / Action / Markdown (12 种块) / 图标 (symbol/asset/blocked)`。
- `PluginView.tsx` 1094 行 + `pluginTree.ts` 552 行 + `pluginActions.ts` 464 行，共约 2.1k 行 TS。
- 这是**原生方案最容易被忽视的成本**：JS 运行时、沙箱、权限模型不用动，但**每个节点的渲染**要在原生框架里再实现一遍，或者退回到"插件视图用 WebView 兜底"。

### 2.6 前端结构（已验证）

| 子集 | 行数 | 是否适合原生重写 |
| --- | ---: | --- |
| 主面板 + 共享（App/useLauncher/actions/launcher/lib/plugin/图标/基础组件） | **28,026** | 候选范围，但其中约 5k 行是纯逻辑 |
| 设置 + 商店 + 导入 + 其他窗口 | **12,387** | 明确留在 Web |
| 纯逻辑模块（`src/launcher` + `src/lib` + `src/settings` + `src/plugin`） | ~8,500 | 可保留为 TS，也可逐步移植为 Rust 以统一测试 |
| 前端测试 | 57 个测试文件、554 项 | 纯逻辑测试可在原生方案里继续用 |

---

## 3. 当前项目的实际性能瓶颈

### 3.1 已有实测（已验证，均来自仓库记录）

| 指标 | 实测值 | 目标 | 状态 |
| --- | --- | --- | --- |
| 显示到可输入（Release，测试触发器，30 次） | 中位 **21.1 ms** / P95 **29.5 ms** / max 61.7 ms（另一轮 25.5 / 35.1 / 36.0） | 热键→可输入 P95 ≤ 50 ms | **达标** |
| 热唤醒（Debug/Release 混合，含面板层切换） | `ready in 56.8 ms (focus after 30.4 ms)` | — | 信息 |
| 冷启动首次显示 | 74–141 ms | — | **偏慢** |
| 1 万条本地匹配（Release 进程内） | P95 **4.58 ms**（索引）/ **2.55 ms**（文件） | P95 ≤ 20 ms | **达标** |
| 前端搜索输入→可见（Chromium 合成，50/1k/10k） | P50/P95 **33.3/33.5 ms**（2 帧确认口径） | 16 ms | **未达（60 Hz 下约 2 帧）** |
| 键盘导航（110 次） | P50/P95 33.3/34.1 ms | — | 信息 |
| 默认 WKWebView 滚动（60 fps 上限） | 短行列表 P95 **18–19 ms**、Emoji 冷滚 P95 24 ms、无 >33.3 ms 帧（早期记录 17–18 ms）；Chromium 为 16.7–16.8 ms | 60 Hz 16.67 ms | 基本达标（偶有 1–2 帧超预算） |
| 解锁 120 Hz（macOS 产品实验开关，默认关闭） | `appearance.high_refresh` 开启后 mean **8.34** / P50 **8** / P95 **10 ms**（默认 16.59 / 17 / 19 ms） | 120 Hz 8.33 ms | **已提供实验开关**（依赖私有偏好，待实窗与功耗验收） |
| 冷滚 Emoji（2,156 字符） | 修复前 top-cold P95 **557 ms**、max 818 ms；换字体栈后 P95 19 ms | — | 已修 |
| 隐藏常驻内存（macOS Release 全进程） | 主进程 26.6 MiB + 3 个 WebKit XPC 53.1 MiB，总 `phys_footprint` **77.9 MiB**（二次隐藏 87.2 MiB，退出残留 0） | 全套 < 50 MiB | 远低于早期 Debug 采样，仍高于 50 MiB |
| 隐藏常驻内存（Windows Release 全进程） | 对照组 60s WS **378.32 MiB** / Private **216.20 MiB**（6 个 `msedgewebview2.exe`）；启用挂起后 60s WS **55.51 MiB** / Private **181.52 MiB**（退出残留 0） | 全套 < 50 MiB | WorkingSet 大幅回收，Private 仍高于 50 MiB（`gpu-process` 占 84.8 MiB） |
| 安装包（Windows Release） | NSIS 3.52 MiB / MSI 4.58 MiB / EXE 7.98 MiB | ≤ 15 MiB | **达标** |
| 安装包（macOS 历史记录） | App 4.52 MiB / DMG 2.50 MiB | ≤ 15 MiB | 达标（版本较旧） |

### 3.2 真正的瓶颈排序（结合机制推断）

1. **常驻内存与进程数（结构性）**。WKWebView 在本机是 3 个以上辅助进程（WebContent + GPU + Networking），Debug 下 `WebContent` 就 155 MB；即使隐藏面板，WebView 仍驻留。这是"后台常驻 < 50 MB"无法达标的**唯一结构性原因**。原生渲染能省掉它，但前提是**不保留常驻 WebView**。
2. **高刷新率天花板（结构性）**。WKWebView 默认把页面更新锁在约 60 Hz，需要私有偏好才能解锁；对 120 Hz/144 Hz 屏幕，Web 侧**无法达到** 8.33/6.94 ms 帧预算。原生 GPU/CPU 渲染没有这个上限。
3. **冷启动首帧（可优化）**。冷启动首次显示 74–141 ms，主要花在 WebView 首次导航 + JS 解析 + 首屏渲染 + 字体。原生窗口可省掉 WebView 冷启动，但 GPUI 自身也有 Metal 管线/着色器编译成本（需实测）。
4. **IPC 大载荷（可优化，不属于渲染架构问题）**。1 万条 1.9 MB、10 万条约 19 MB，序列化 3.7–44 ms，传输与 JSON.parse 还要叠加。改成分批/游标或二进制即可，**不需要换渲染框架**。
5. **输入→可见 33 ms（口径问题 + 可优化）**。该数字含"等两帧"的测量口径；在 60 Hz 下 16.7 ms 的帧预算本身决定了"下一帧才看到"最少 ~16.7 ms。要到 16 ms 以内，需要 120 Hz 或原生"同帧"更新，**属于结构性收益**，但前提是用户真的在意这 17 ms。
6. **字体回退与 WebKit 行为差异（已修，仍是长期风险）**。Emoji 冷滚曾因字体栈选中"跑到 PingFang 再回退 Apple Color Emoji"导致单簇 560–690 ms；这类问题在 WebView 里会反复出现，原生文本栈也有自己的字体回退问题，不能视为零风险。

### 3.3 目前**没有**被证实是瓶颈的项

- GPU 利用率与帧率：60 Hz 下滚动稳定 16.7 ms，**不是**"GPU 跟不上"。
- Rust 侧搜索与排序：P95 远低于预算。
- 主线程阻塞：已有门禁与 async 化，最近一次采样主线程停在 `mach_msg_trap`（空闲）。

### 3.4 尚未实测、必须补的基线

以下全部为**待验证**，且直接决定"收益大不大"的答案：

- ~~Release 版**隐藏态全进程**常驻内存~~（2026-12-29 已补测主进程 + WebKit/WebView2 全部辅助进程；开启插件子进程后的增量仍待补测）。
- **物理热键**触发到可输入（现有 latency-run 走测试触发器，不含 OS 热键投递的 1–3 ms）。
- 空闲 CPU、GPU 占用与 30 分钟长跑内存曲线。
- 按键到字符显示延迟（`keydown` → 同帧/次帧呈现）。
- ~~120 Hz 屏上产品 WKWebView 的真实帧节奏~~（2026-12-29 已实测默认 P50 17 ms、开启实验开关 P50 8 ms）。
- Windows 开启 `TrySuspend` 后在真实桌面的物理热键唤醒延迟与输入就绪表现。
- 主窗口 WebView **销毁再重建**的时间与内存回收（决定"按需 WebView"是否可行）。

---

## 4. 渲染路线机制对比

### 4.1 四条路线的定性对比

| 维度 | WebView（现状） | Rust GPU 原生（GPUI） | Rust CPU 原生（CPUI / Slint software） | 混合（原生 + 按需 WebView） |
| --- | --- | --- | --- | --- |
| 实际渲染方式 | 系统 WebView 多进程 + GPU 合成（WKWebView: CoreAnimation/Metal；WebView2: D3D） | 自建 wgpu/blade 管线 → Metal / DX12 / Vulkan | 每帧 CPU 光栅化到共享缓冲 → 合成器上屏 | 主窗口原生；低频页面仍是 WebView |
| 布局计算 | WebKit/Blink 布局引擎（C++），已高度优化 | Rust 布局（taffy 式 flex），每次变更重算 | 立即模式，每帧重新声明并布局（不变则跳过） | 两套布局并存 |
| 文本排版与光栅 | 系统 CoreText / DirectWrite，**系统字体回退**，成熟但偶发回退开销 | 平台文本 API（CoreText/DirectWrite）或自选 cosmic-text；字距/字重/HarfBuzz 细节需自己调 | HarfRust/Skrifa + 自研光栅 | 同左 |
| GPU 初始化 | WebView 进程启动时才建 GPU 上下文；隐藏后仍在 | 进程启动建 Metal/DX 设备 + 编译着色器（冷启动有一次性成本） | **无 GPU 上下文** | 原生部分有，WebView 部分按需 |
| CPU→GPU 传输 | 增量（图层树、tile 上传） | 增量（scene → GPU buffer），每次窗口尺寸/内容变化上传 | 无 GPU 传输；整帧写入共享缓冲 | 两套 |
| Draw call | WebKit 批处理 | 每元素/批次，量级小（列表 20–40 行） | CPU 光栅全部像素 | — |
| 脏区/局部重绘 | WebKit 自管（保留/增量） | GPUI 有 scene 增量（依赖 tree 复用） | 立即模式重绘整窗（或自管 dirty） | — |
| 全量重绘成本 | 未量化；60 Hz 下 16.7 ms 内可完成 | 官方声称一帧绘制开销极低（未同环境验证） | CPUI 官方称整帧约 0.1 ms（M4 Pro，未同环境验证） | — |
| 纹理/图标缓存 | 浏览器图片解码缓存；当前用 base64 data URL | 自建纹理 atlas + 解码缓存 | 自建位图缓存 | 两套 |
| 显存/统一内存 | 多进程共享 GPU 内存；WebContent 额外 RSS | 纹理 + buffer，通常 < 50 MB | 仅位图缓冲（800×600 约 7.5 MB float 缓冲） | 两者相加 |
| 透明/阴影/圆角/模糊 | CSS + 系统材质（NSVisualEffectView / Acrylic），**当前已实现** | 透明窗口可；系统材质需自接 NSPanel/NSVisualEffectView；GPUI 在 macOS 27 的 Blurred 曾有回归 | 透明窗口可用；**模糊需软件卷积**（720×460 面板可接受，但 28 px 圆角+背景模糊是额外工作量） | 原生侧需自研材质 |
| 高刷新率 | **默认 60 fps 上限**（产品不可解锁） | 跟随显示器 | 跟随显示器（受 CPU 光栅成本限制） | — |
| 低性能/无 GPU 设备 | 由系统 WebView 兜底（可能软件合成） | **无官方软件回退**，需 GPU/驱动 | **天然适配**，无 GPU 依赖 | — |
| 管线复杂度 | 低（写 HTML/CSS） | 高（场景、布局、文本、输入、无障碍全部自建或依赖库） | 中（无 GPU 状态机，但每帧逻辑与 dirty 管理在应用侧） | 最高（两套并存） |
| 静态界面 vs 高频动态 | 静态几乎零成本；大 DOM 滚动是弱项 | 静态零成本（不重绘）；动态便宜 | 不变不重绘也接近零；高频滚动=每帧 CPU 光栅 | — |

### 4.2 必须说清的三件事

1. **WebView 不等于纯 CPU 渲染**。WKWebView 与 WebView2 都是"GPU 合成 + 多进程"。所以"GPU 一定比 WebView 快"不成立；真正区别在**进程模型、事件循环归属、帧调度上限、以及谁控制绘制**。
2. **GPU 原生不等于更快**。启动器是"小窗口、文本为主、短列表、短动画"，单帧像素量极小（720×460 ≈ 33 万像素）。CPUI 公开数据（整帧约 0.1 ms、10 万行滚动约 0.2 ms/帧）说明**CPU 光栅对这种规模绰绰有余**；GPUI 的 GPU 管线优势体现在"复杂编辑器/大画布/高频动画"，不是启动器。
3. **本轮真正能换来结构性收益的三项**：常驻内存（去掉常驻 WebView 进程）、高刷新率上限、冷启动首帧。三者都需要**主窗口原生**，而混合方案如果仍保留主 WebView 常驻，收益为 0。

### 4.3 一个容易被忽略的现状优势

当前 `WKWebView` 的 IME、无障碍、字体回退、剪贴板、拖拽、焦点语义全部由系统 WebView 负责，且**已经调通**（含 9 次修复）。自研原生 UI 要在每个框架里重新证明这些能力；`docs/WAKE_FREEZE_POSTMORTEM.md` 说明这类问题**修复成本远高于实现成本**。

---

## 5. 候选方案逐项分析

### 方案 A：维持 Tauri + WebView，做针对性优化

**再做哪些优化**

1. **WebView 生命周期**：设置/便签/预览窗口已按需创建；补"关闭即销毁"（确认 `close()` 后是否立即释放内存，而不是隐藏）；评估主窗口隐藏时销毁 WebView 再重建的代价（PoC）。
2. **IPC 载荷**：1 万行/1.9 MB → 分批（游标 + 每批 100–200 行）或二进制通道；图标从 base64 改为 `flickdash-media` 之类的协议直读或小尺寸 WebP。
3. **前端**：`useLauncher.ts` 3881 行是维护与性能双风险点，继续往 `src/launcher/*` 纯逻辑拆；`ResultRow` 已有虚拟列表；检查首屏字体加载。
4. **Rust 侧**：`file_recent` 全量编码改为分页；`command_icon` 已经是 async + 限流。
5. **窗口**：首帧前避免等待图标；`shown_generation` 已有；可补"预热后隐藏"策略。

**评价**

| 维度 | 评价 |
| --- | --- |
| 性能/资源 | 唤醒、搜索、滚动已达标。内存与 120 Hz 无法根本解决；但**按需 WebView + 分批 IPC** 能把"实际可感知"的差距缩小到"首次打开设置/商店的延迟"。 |
| 稳定性 | 最高。Tauri 2 成熟，现有 9 次踩坑经验已沉淀为代码。 |
| 维护性 | 最高。前端 554 项测试、Rust 930 项、i18n/对比度/IPC 门禁齐全。 |
| 成本 | 10–20 人日（不含基线补测）。 |

### 方案 B：GPUI + Tauri 混合架构

**形态**：主窗口 GPUI 原生；设置/商店/插件/AI/导入仍是 WebView。实现有五条子路径（详见第 6 节）：

- B1 单进程 `tauri-plugin-gpui`（TAO 持事件循环，GPUI 渲染进 Tauri 窗口）
- B2 多进程：GPUI 主进程 + Tauri 辅助进程（Web 窗口）
- B3 GPUI 主进程 + 按需启动的 WebView 辅助进程
- B4 Tauri 主进程 + GPUI 子进程原生窗口
- B5 移除 Tauri，GPUI 主进程 + `gpui-webview`/wry 按需 WebView

**评价**

| 维度 | 评价 |
| --- | --- |
| 性能/资源 | 主窗口可去掉常驻 WebView 进程，内存显著下降；解锁高刷；冷启动去掉 WebView 冷启动。但 GPUI 自身有 GPU 设备与着色器编译的一次性成本（待验证），且若保留 Web、需为它维护第二套运行时。 |
| 稳定性 | 低到中。GPUI pre-1.0、Windows IME open bug、macOS 27 毛玻璃回归刚修、`tauri-plugin-gpui` 0.1.x / 极早期。 |
| 维护性 | 中低。两套 UI 栈、两套打包、两套焦点语义；长期跟随 GPUI 上游。 |
| 成本 | 120–220 人日（不含设置页迁移）。 |

### 方案 C：纯 GPUI + Rust

理论上最轻（单进程、无 WebView、内存最低），但要把设置、商店、导入、插件 UI、Markdown、表单、图片预览全部原生化，等价于**重写整个前端 + 插件渲染协议**。仅当项目放弃"Web 生态复用"这一前提时才成立。

**评价**：性能/资源最好；成熟度、开发效率、插件生态最差。成本 200–365 人日。

### 方案 D：CPU 原生渲染（CPUI / Winc 路线）

**Winc 与 CPUI 的真实关系（已验证 · 2026-12-29 检索）**

- Winc（DEEIX-AI）是用 Rust + **CPUI** 写的桌面代码编辑器，约 7.8k stars；**Winc 本体是 GPL-3.0**（0.2.0 之前为 Apache-2.0）。
- **CPUI 是独立开源的 Rust crate**（`crates.io/cpui`，当前 **0.4.3**，**Apache-2.0**），仓库 `DEEIX-AI/cpui`，文档站 cpui.io，与 Winc 分开发布；`cpui-icons` 也独立发布（无依赖，提供几何/SVG）。**结论：可作为独立依赖复用，授权允许商用/闭源**（Apache-2.0 无 GPL 传染，Winc 的 GPL 不影响 CPUI 使用者）。
- **成熟度**：0.4.x；文档有 architecture / widgets / input / i18n / theming / packaging / performance / versioning 等章节；自称"平台已验证"macOS 13+ / Windows 10 / Linux glibc 2.28；但生态规模小（3k stars、182 forks），主要生产用户就是同厂 Winc（编辑器）。**不能默认它是"通用成熟 UI 框架"**，必须按 PoC 对待。
- **机制**：窗口来自 `winit`，渲染由 `cpu-render`（softbuffer 系）在 CPU 完成，**不创建 GPU 上下文**；立即模式；官方数据（**厂商自述，非同环境**）整帧约 0.1 ms、10 万行滚动约 0.2 ms/帧、800×600 空闲约 28 MB、hello 约 3 MB、macOS 0.1 s 内出窗、IME/剪贴板/文件对话框/无障碍走系统接口。

**对启动器的适配性（理论推断）**

- 优势：无 GPU 初始化与驱动兼容问题；低内存；小窗口 CPU 光栅成本极低；跨平台三端；原生适配器齐全。
- 风险：`winit` 的 macOS 窗口是普通 `NSWindow`，**没有 `NSPanel` 非激活语义**，要自己子类化（等于重走 `tauri-nspanel` 的路）；窗口模糊要自己接 `winit` 的 `set_blur` 或 `NSVisualEffectView`（winit 新版已提供公开实现，但它在 macOS 27 上的材质行为同样要验证）；立即模式 + 自管状态，对"高频输入 + 虚拟列表 + IME 组合 + 无障碍"仍需实测；**单厂商**维护，长期跟进风险高于 GPUI 之外的成熟项目。

**评价**：机制上最贴合"启动器"（小窗口、文本、无 GPU），但成熟度最低。**适合做 PoC 对照，不宜作为现阶段唯一押注**。

### 方案 E：其他 Rust 原生 UI 框架

| 框架 | 最新（2026-12） | 渲染后端 | 关键能力 | 适配点 | 主要风险 |
| --- | --- | --- | --- | --- | --- |
| **Slint 1.19** | 1.19（2026-11-16） | software / femtovg / skia（含 `skia-software`） | 声明式 `.slint` + Rust；`accessibility` feature 接系统；系统字体后台加载；winit 后端 | 有现成的软件渲染器；桌面端有商业使用 | **双许可**（GPLv3 / 免版税 / 商业），闭源分发需评估条款；IME 与 macOS 面板需验证 |
| **Iced 0.14** | 0.14（2025-12）/ 0.14.1 | wgpu 默认 + **tiny-skia 软件回退**（`ICED_BACKEND=tiny-skia`） | Elm 架构；AccessKit 无障碍；IME 持续改进；`iced_winit` | 默认带软件兜底；跨平台 | 大阴影/分层曲面下软件渲染慢（官方文档自述）；默认框体偏"通用应用"而非 Raycast 精致度 |
| **egui 0.38** | 0.38.1（2026-12-15） | wgpu / glow（eframe） | 立即模式；AccessKit（Win/macOS）；IME 改进；`egui_kittest` 测试 | 开发工具型 UI 极快；生态大 | **明确以"非原生观感"为目标**，做 Raycast 级视觉要大量自定义；每次 0.x 有破坏性变更 |

**结论**：Slint 是"成熟度 + 可验证性"最平衡的备选（有软件渲染、有可访问性、有商业背书）；Iced 有软件回退但视觉上限与生态一般；egui 不适合启动器这种要精致 UI 的产品。三者都**没有**现成的 `NSPanel` 非激活面板、托盘、热键、自动更新方案，需要 `winit` / `tray-icon` / `global-hotkey` 等自行拼装。

---

## 6. Tauri 与 GPUI 混合架构可行性（核心问题）

### 6.1 事件循环与主线程约束（已验证 + 推断）

- **macOS**：`NSApplication` 是进程单例，`[NSApp run]` 只能有一个主循环。Tauri 的 `tao` 已经接管；GPUI 自己的 macOS 平台层也有自己的 `App`/dispatch 机制。**两者若要同进程共存，必须有一方让出主循环控制权**。
- **Windows**：每个 UI 线程有消息循环（`GetMessage`）。`tao` 与 GPUI（其 Windows 后端基于 Win32 消息）同线程时同样只能有一个泵。
- **Linux**：Wayland/X11 事件循环由各框架自行处理，GPUI 的 Wayland 支持仍在推进；**不影响本项目**（交付目标是 macOS + Windows）。

### 6.2 已经出现的第三条路：`tauri-plugin-gpui`

2026-12 检索到一个社区插件 **`tauri-plugin-gpui` 0.1.1**（MIT，约 1 star，极早期）。其设计正好回答"单进程混合"：

- **TAO/Tauri 保持事件循环、生命周期与窗口权威**，GPUI 作为"内容渲染器"被附加到现有 Tauri 窗口（`Application::with_platform(TauriPlatform)`）；
- GPUI 通过 wgpu（macOS Metal / Windows DX12 / Linux Vulkan）直接渲染进 Tauri 窗口，**不创建 WebView**；
- 转发鼠标、滚轮、键盘、修饰键、IME 提交、文件拖放、焦点、缩放、主题变化、关闭请求；用 AccessKit 暴露无障碍；
- 同一个 GPUI 窗口里可以用 `webview_frame` 嵌入一个 **Tauri 子 WebView**（桌面端），即"GPUI 壳 + 局部 Web 页面"；
- **已知限制**：Wayland 不支持；Linux 的 IME 组合在进程内处理、其他平台只有 IME 提交文本；插件版本 0.1.x、单作者、无社区验证。

**这意味着单进程混合从"理论不可行"变为"有人做出可运行原型，但远未到生产可用"**。必须作为 PoC 验证，不能直接作为架构决策依据。

另一条对等路线是 **`gpui-component`（GPUI Kit）的 `webview` feature**：在 GPUI 窗口内部托管一个 wry WebView（GPUI 拥有事件循环）。同样属于早期能力。

### 6.3 五种子形态的对比

| 形态 | 事件循环归属 | 可行性 | 性能 | 稳定性 | 工程复杂度 | 资源占用 | 适用性 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **B1 单进程 Tauri + `tauri-plugin-gpui`** | TAO | 原型可行 | 主窗口去 WebView，省内存；仍是单进程 | **低**（插件 0.1.x，IME 仅提交文本） | 中（两套渲染在一个窗口，需 `webview_frame`） | 最低（单进程） | 仅 PoC |
| **B2 多进程：GPUI 主 + Tauri 辅助（Web 窗口）** | 各自独立 | **可行** | 主窗口快；Web 窗口按需 | 中（进程边界清晰，崩溃隔离） | 中高（IPC 协议、双打包、焦点协调） | 主进程低 + Web 进程按需 | **推荐的长期候选** |
| **B3 GPUI 主 + 按需 WebView 辅助进程** | 各自独立 | 可行（与 B2 同构，只是启动策略） | 同 B2，首开 Web 页有冷启动 | 中 | 中高（需进程池/超时/回收） | 最省（空闲无 Web 进程） | B2 的优化形态 |
| **B4 Tauri 主 + GPUI 子进程原生窗口** | 各自独立（GPUI 子进程） | 可行但方向反 | 主进程仍是 WebView，无内存收益 | 中 | 中高 | 主进程仍常驻 WebView | **不推荐**（收益倒挂） |
| **B5 移除 Tauri，GPUI + wry / `gpui-webview`** | GPUI | 可行（`gpui-webview` 已存在，实验性） | 同 B2/B3 且无 Tauri 运行时 | 低到中（要自建托盘/热键/更新/打包/权限） | **最高** | 最低 | 长期终态选项 |

### 6.4 "双运行时是否抵消收益"

**会用数据说话（待验证）**：

- 若采用 B2/B3 但 WebView 进程**常驻**：主内存省下的 100–155 MB 会被一个仍驻留的 WebView 进程抵消大半，只在高刷新与冷启动上有收益 → **不划算**。
- 若 WebView 进程**真正按需启动并可回收**：常驻态只剩原生主进程 + 系统守卫，收益成立。**但必须实测**"销毁 WebView 后 WebKit 是否真的退出、进程是否回收、再次创建要多久"（WKWebView 的 XPC 进程回收与 `WebView2` 的子进程回收行为不同，README/文档未给出确定性结论）。
- 双份打包/签名/更新是**固定长期成本**，不会随产品成熟消失。

**结论**：混合架构的收益上限 = "去掉常驻 WebView"，下限 = 0。只有把 WebView 生命周期做彻底（销毁/重建/回收）才能兑现收益。

### 6.5 Tauri 是否值得继续保留

| 若走混合 | Tauri 提供的价值 | 可替代性 |
| --- | --- | --- |
| 打包/签名/公证/自动更新 | Tauri CLI/bundler 已跑通（含 Windows NSIS/MSI、macOS DMG） | `cargo-bundle` / 手写 notarytool：中等工作量 |
| 托盘、全局热键、剪贴板、打开器 | 现成插件（已有 `tray` feature、`global-shortcut`） | `tray-icon` / `global-hotkey`：低到中 |
| Web 窗口与 IPC/权限/capabilities | 现成 | `wry` + 自建协议：中等 |
| 多窗口与焦点语义 | 已有 `tauri-nspanel` 与 9 次修复经验 | 自己维护 `NSPanel` 子类：高 |

**建议**：若走多进程混合，**保留 Tauri 作为 Web 侧壳层**（B2/B3），比"全部推倒重写"便宜得多；只有确定"再也不需要 Web 窗口"时才走 B5。Tauri 在混合架构里仍有实际价值，不是累赘；但**若主窗口全原生且插件/AI/设置也迁走**，Tauri 就只剩打包工具，可以降级为纯构建依赖。

---

## 7. GPUI 的成熟度与长期风险（截至 2026-12-29）

### 7.1 已核实的事实

| 项 | 状态 | 含义 |
| --- | --- | --- |
| 仓库与许可 | 2026-12-09 从 Zed 拆出为 `zed-industries/gpui`，**Apache-2.0**，发布到 crates.io（0.4.x，约 25 个 crate） | 可独立使用、可商用；但**仍在快速重构**（包名从 `gpui_*` 改为 `gpui_platform_*` / `gpui_renderer_*`） |
| 版本策略 | pre-1.0，MSRV 不承诺，破坏性变更频繁 | 每次升级都要跟迁移文档 |
| 平台 | macOS 最成熟（Zed 日常）；Windows 已可用；Linux 支持 Wayland/X11/FreeBSD，但仍在补 | Windows 是**真实交付目标**，要单独验 |
| 渲染 | Metal（macOS）/ DX12（Windows）/ Vulkan·GL（Linux）；**无官方软件回退**；有 fork 提供 `GPUI_RENDERER=software`（Windows WARP / Linux lavapipe，macOS 无） | 无 GPU / 远程桌面 / 虚拟机是风险；Zed 官方文档明确"需要 GPU 才能有效运行" |
| 文本 | 各平台原生文本栈（CoreText / DirectWrite / cosmic-text），字体回退与排版细节随平台 | 字体质量有保障，但跨平台一致性需验证 |
| IME（中文） | macOS 有 NSTextInputClient 且已修 CJK 优先；**Windows 仍有 open bug**（#56327 中文 IME 双插入/崩溃、#56149 候选窗位置），gpui-component #4181（失焦不结束组合，需等上游 `cancel_ime`） | **决定性风险**：项目基准语言是 zh-CN，Windows 中文输入是 P0 |
| 无障碍 | AccessKit 适配器存在于 GPUI / GPUI Kit（macOS/Windows/Linux） | 有基础；具体阅读器实测待做 |
| 组件库 | **GPUI Kit（gpui-component）1.2.0**：60–75+ 组件、虚拟化列表/表格、代码编辑器、主题、`webview` 特性；官方称由 **Longbridge Pro** 生产使用；拆为 `gpui-base` / `gpui-component` / `gpui-kit` | 是 GPUI 生态里最成熟的组件层 |
| 毛玻璃 | `window_background: Blurred` 在 **macOS 27 曾失效**（#64284，已由 Zed #65361 改为 `UnderWindowBackground` 修复）；GPUI Kit 已提 in-window backdrop 需求（#3598） | 需确认发布版含修复；否则与现状 `NSVisualEffectView` 方案有差距 |
| 工具链 | 需跟随 Rust 最新稳定版；~~crates.io~~ git 依赖一度是常态 | 构建/CI 成本上升 |

### 7.2 关键判断

- **"Zed 在用"不等于"项目能低成本用"**：Zed 是单一产品、单一团队、按自己的节奏升级；本项目的 P0 是**中文输入法 + 非激活面板 + Windows 存在感**，恰好是 GPUI 公开 Issue 最集中的区域。
- **GPUI 的能力上限很高**：Longbridge Pro 的商用验证、GPUI Kit 的组件成熟度、`tauri-plugin-gpui` 的存在，都说明"GPUI 做启动器"是可行的方向，不是幻想。
- **但当前时点的成熟度不足以直接接管 P0 主窗口**：至少要先 PoC 通过 "Windows 中文 IME + macOS NSPanel 非激活 + 毛玻璃 + 120Hz" 四项，才谈迁移。

---

## 8. 启动器系统交互能力矩阵

图例：**✅ 现成/已验证** · **🟡 框架有基础，需适配/验证** · **🔴 需自研或高风险** · **❌ 不支持**

| 能力 | 现状 Tauri | GPUI 纯/混合 | CPUI | Slint / Iced / egui |
| --- | --- | --- | --- | --- |
| 全局快捷键 | ✅ `tauri-plugin-global-shortcut`（已用） | 🟡 `global-hotkey` 等 | 🟡 同左 | 🟡 同左 |
| 非激活面板（不抢焦点） | ✅ `tauri-nspanel` `NSPanel`（9 次调通） | 🔴 GPUI 窗口模型需改 NSPanel/Popup 语义 | 🔴 winit 只给 NSWindow，需子类化 | 🔴 同左 |
| 快速显示/隐藏 | ✅ `show_and_make_key` + `focus_webview_with_retry` | 🟡 需重写焦点重试 | 🟡 需重写 | 🟡 需重写 |
| 置顶/层级 | ✅ `alwaysOnTop` + `PanelLevel::Floating` | 🟡 `WindowKind::Floating/PopUp` | 🟡 winit window level | 🟡 各自实现 |
| 无边框/透明 | ✅ `decorations:false` + `transparent:true` | ✅`WindowBackgroundAppearance::Transparent` | 🟡 透明窗口 | 🟡 透明窗口 |
| 毛玻璃/背景模糊 | ✅ NSVisualEffectView / Acrylic（含回退） | 🟡 GPUI `Blurred`（macOS 27 回归已修，待确认发布版）；Windows Acrylic 需自接 | 🔴 需自接系统材质或 CPU 卷积 | 🟡 `winit set_blur`（macOS 用公开 NSVisualEffectView）；Windows 需自接 |
| 阴影/圆角 | ✅ `shadow:false` + 自绘圆角 28 | 🟡 需自绘 | 🟡 CPU 自绘 | 🟡 自绘 |
| 跟随当前显示器/多屏 DPI | ✅ 已有 `center_on_pointer` 与 `place_on_builtin` | 🟡 需重做 | 🟡 需重做 | 🟡 需重做 |
| 全屏应用上唤醒 | ✅ 已验证（Space 属性、floating panel） | 🔴 需验证 collectionBehavior | 🔴 需验证 | 🔴 需验证 |
| 自动聚焦输入框 | ✅ `report_ready` + 重试 | 🟡 gpui 有 focus 系统，但需接回原流程 | 🟡 | 🟡 |
| Esc 快速隐藏/失焦自动隐藏/恢复焦点 | ✅ 已实现并踩过坑 | 🔴 全部重写（焦点状态机） | 🔴 全部重写 | 🔴 全部重写 |
| 系统应用图标 | ✅ `NSWorkspace`/Win32 + IconCache | 🟡 复用 `platform`，但要换纹理管线 | 🟡 复用 `platform` | 🟡 复用 `platform` |
| 文件/应用拖拽 | ✅ WebView + 平台拖拽 | 🟡 `tauri-plugin-gpui` 支持文件拖放；其他框架需自接 | 🟡 | 🟡 |
| 剪贴板监听 | ✅ `platform` 已实现 | ✅ 实现在 `platform`，与 UI 无关 | ✅ 同左 | ✅ 同左 |
| 系统权限/开机自启/托盘 | ✅ 现成 / 已有 `tray` feature | 🔴 需自研/自接 | 🔴 需自研 | 🔴 需自研 |
| 屏幕阅读器/无障碍 | ✅ 系统 WebView 自带 | 🟡 AccessKit/GPUI Kit | 🟡 AccessKit | 🟡 Slint feature / Iced AccessKit / egui AccessKit |
| 中文 IME | ✅ 系统 WebView（WKWebView/WebView2） | 🔴 **Windows 有 open bug**；macOS 可用 | 🟡 官方称走系统 IME，需实测 | 🟡 各自实现，成熟度不一 |
| 打包/签名/公证/自动更新 | ✅ 已跑通 | 🔴 需自建或保留 Tauri | 🔴 自建 | 🔴 自建 |

**结论**：启动器真正难的不是"画列表"，而是上表中的**焦点、面板语义、IME、材质、托盘/更新**。迁移把 8 项"已完成"变成"要重做"。这些能力**与渲染技术无关**，属于系统集成债；**保留 Tauri 的这部分资产**是混合方案最大的价值。

---

## 9. UI 设计及视觉表现

### 9.1 能复用的资产

| 资产 | 当前形态 | 原生复用方式 |
| --- | --- | --- |
| 设计令牌 | `styles.css` 中约 20 个 `--c-*` + 深浅主题 | 生成 Rust 侧主题常量（CSS → JSON → Rust 代码生成），但**没有现成机制** |
| 图标体系 | `Artwork.tsx` 846 行（SVG 内联）+ `FilterGlyphs` 529 行 + `MetricGlyphs` | SVG 文件可直接被原生 SVG 渲染器（GPUI Kit 有 Icon 组件但默认不带 SVG）或 `cpui-icons` 复用；Lucide 图标集可用 |
| 文字与 i18n | 1889 键 × 2 语言 JSON | 原生侧可直接加载同一份 JSON（GPUI/Slint 都能）；但 `t()` 的类型安全与 `check:i18n` 门禁需要重建 |
| 对比度门禁 | `contrast-check.mjs` 310/310 | 令牌不变则门禁可继续跑；原生组件颜色取自同一令牌 |
| 纯逻辑 | 键盘/选择/搜索守卫/子视图路由约 8.5k 行 | 可保留为 TS 规格，或逐步移植 Rust 并复用 57 个测试文件作为行为基准 |

### 9.2 必须重写的部分

- **28k 行主面板** React 组件与 Tailwind 原子类（搜索框、结果行、动作面板、筛选下拉、底栏胶囊、滚动条三态、18 个子视图）。
- **虚拟列表**（TanStack Virtual → 原生虚拟列表；GPUI Kit 有虚拟化组件，CPUI 有 10 万行级能力，但仍需把 18 个视图逐页接上）。
- **富文本与 Markdown**：插件树 20+ 节点类型（12 种 markdown 块、9 种表单控件、图标 symbol/asset/blocked 三种形态）。
- **滚动条三态**（`overlayScrollbar.ts` 三态交互）、**渐隐遮罩**、**悬浮底栏**、**玻璃材质下的选中/高亮对比度**。
- **动效**：目前基本是 CSS transition；原生需自建动画时间线，且要尊重"减少动态效果"。

### 9.3 视觉风险

现有 UI 已有专门的对比度门禁（310/310）与红线和 UI Parity 文档。原生渲染的文本抗锯齿、字重、行高、图标清晰度在 1× 与 2× 屏上是否一致，必须做**视觉回归对照**；这是"迁移后可能倒退"的高概率区域。

---

## 10. 插件生态及扩展能力

| 方面 | 是否受影响 | 说明 |
| --- | --- | --- |
| JS/TS 插件运行 | **不受影响** | 仍由 Node 子进程执行，`@flickdash/api`、`plugin-runtime` 不变 |
| 沙箱与权限隔离 | **不受影响** | Windows AppContainer + Job、macOS Seatbelt 在 `platform`；消息校验在 Rust |
| 插件与 Core 通信 | **不受影响** | 协议与校验都不依赖 UI |
| **插件 UI 渲染** | **影响最大** | 现在由 React `PluginView` 渲染声明式树；原生窗口下要**再写一套渲染器**（20+ 节点、表单、Markdown、图标三种形态），或允许"插件视图仍用 WebView"（破坏单窗口一致性） |
| 插件与原生 UI 交互 | 需重接 | 动作回传、Toast/HUD、表单状态、焦点、键盘（⌘K/⌘P、回车） |
| 插件崩溃隔离/资源限制 | 不受影响 | 由进程管理负责 |
| 插件 API 兼容 | 协议不变则兼容 | 但**渲染差异**会让插件作者看到不一致的行为（例如表单控件间距、Markdown 排版） |

**建议**：如果未来走原生，**插件声明式 UI 协议保持不变**，把"React 渲染器"和"原生渲染器"作为同一棵树的两个后端；不要为了原生去改插件作者面对的 API。但这是**长期双轨成本**，必须在决策时计入。

---

## 11. Rust Core 解耦与架构设计评估

### 11.1 现状评估（已验证）

- `crates/core`（33k 行）与 `crates/platform`（20.7k 行）**已零 Tauri 依赖**，可在 `cargo test` 下独立测试。这是过去 10 天里最有价值的架构决定。
- `src-tauri/src`（24.5k 行）中，**约 60–70% 是 UI 无关的应用服务**（命令编排、插件会话、工具能力、导入、搜索编排），只是被"写在 Tauri 命令函数里"。
- 依赖方向目前是：`app(src) → core / platform`，`core → geom`，`platform → geom / packages`。**没有循环，方向正确。**

### 11.2 若走混合，应该怎么拆

```text
flickdash/
├── crates/
│   ├── core/            已有，零 UI 依赖（索引/搜索/排序/存储/剪贴板/导入/OAuth/插件协议）
│   ├── platform/        已有，零 UI 依赖（AppKit/Win32 薄适配：窗口、焦点、剪贴板、图标、托盘…）
│   ├── geom/ packages/ browser-bridge/   已有
│   ├── app/             【新增】UI 无关应用服务层：从 src-tauri/src 下沉
│   │                    命令编排、动作解析、搜索会话、插件会话、设置模型、事件总线
│   ├── ui-native/       【新增】GPUI 或 CPUI 主窗口（只依赖 app + core 类型）
│   └── ui-web/          【已有】前端（构建产物），由 shell 承载
├── src-tauri/           瘦身为 "Web 窗口宿主 + 打包 + 托盘 + 热键"（或改为 shell-native）
└── plugin-runtime/ sdk/ cli/   不变
```

**依赖方向**：`ui-native → app → core/platform`；`ui-web`（经 shell）`→ app`（IPC）。**禁止** `ui-* → ui-*`。

**避免过度抽象的做法**

1. **先下沉，后抽象**：第一阶段只把 `src-tauri/src` 中的服务函数挪进 `app` crate，不做 trait 抽象；只有当第二个 UI 真的调用同一服务时，再抽公共接口。
2. **不复制状态**：`app` 持有唯一状态（store、index、plugin_session），两个 UI 只是订阅者；事件用稳定 ID（沿用现有 i18n 错误码 / notice 约定）。
3. **不提前做"通用 UI 协议"**：插件树是唯一的跨 UI 协议，保持现状即可；其他 UI 状态各自持有视图态。

### 11.3 IPC 与序列化瓶颈（无论是否迁移都要处理）

| 现状 | 问题 | 建议 |
| --- | --- | --- |
| 1 万行 = 1.9 MB JSON；10 万行 = 19.3 MB / 170 ms | 全量序列化 + 解析 + 跨 WebView 复制 | 分页/游标（每批 100–200 行）或二进制（bincode/MessagePack）；先出基线再改 |
| 图标 = base64 data URL | 增加 33% 体积 + 解码成本 + 内存 | 走协议直读或原生纹理缓存 |
| 162 个命令 | 扁平、无分组 | 原生侧可以按域聚合（如 `search_session` 一次返回多段），Web 侧保持兼容包装 |
| 79 处 `spawn_blocking` | 每命令各自调度 | 原生 UI 可复用同一线程池，但需自己的异步桥（GPUI executor / tokio） |

---

## 12. 迁移成本与长期维护（估算）

### 12.1 工作量（人日，1 人 + AI 辅助，含调试）

| 阶段 | 内容 | 估算 |
| --- | --- | ---: |
| 0 | 基线补测（Release 全进程内存、物理热键、空闲 CPU/GPU、120 Hz、按键→字符） | 3–5 |
| 1 | Tauri 侧优化（WebView 生命周期、IPC 分批、图标、useLauncher 拆分） | 10–20 |
| 2 | Rust Core 下沉（`app` crate 抽离、命令改服务、事件总线） | 20–35 |
| 3 | GPUI PoC（主窗口：面板/搜索框/虚拟列表/图标/热键/焦点/中文 IME，macOS + Windows） | 15–25 |
| 4 | 混合运行验证（`tauri-plugin-gpui` 或 `gpui-webview` 或辅助进程） | 10–20 |
| 5 | 主面板 UI 重写（18 子视图 + 动作面板 + 筛选 + 底栏 + 图标 + 滚动条） | 60–120 |
| 6 | 插件视图原生渲染器（20+ 节点 + 表单 + Markdown + 图标） | 20–35 |
| 7 | 系统能力重做（托盘/热键/材质/焦点/多屏/DPI/拖拽） | 20–35 |
| 8 | 设计系统与视觉对齐（令牌/主题/动效/对比度/视觉回归） | 15–25 |
| 9 | Windows 专项（IME/消息循环/毛玻璃/安装包） | 15–30 |
| 10 | 自动化测试与回归、打包签名更新 | 25–45 |
| **合计** | | **213–395 人日** |

对比：`docs/PLAN.md` 原总预算 280–550 小时 ≈ **35–69 人日**。原生迁移约等于**再做一个 3–5 倍规模的项目**。

### 12.2 长期维护（年）

| 项 | 估算 |
| --- | ---: |
| 跟随 GPUI（或所选框架）上游升级（含破坏性变更迁移） | 10–20 人日/年 |
| 双 UI 栈（Web + 原生）与新功能双份实现 | 15–25 人日/年 |
| 原生侧系统兼容（macOS 新版本材质、Windows IME、DPI） | 10–20 人日/年 |
| **合计** | **35–65 人日/年** |

### 12.3 其他成本项

- **构建/CI**：GPUI 依赖 wgpu + 平台 crate，Release 编译时间显著上升（LTO + 25 个 crate），CI 成本上升；Windows 需要额外的 wgpu/DX 依赖与测试机。
- **安装包**：原生窗口可能反而让包体变小（无 WebView 依赖），但 GPUI + wgpu 引入更多二进制体积；需实测。
- **AI 辅助开发可行性**：React/TS 的语料与模式远多于 GPUI（且 GPUI 每版 API 在变）；原生开发的 AI 辅助效率会明显低于现有前端。CPUI/GPUI 文档仍在快速变化，训练数据滞后是现实风险。

---

## 13. 性能测试计划（统一、可复现）

### 13.1 环境矩阵

| 维度 | 固定项 |
| --- | --- |
| 机器 | Mac（M1 Pro / macOS 27.3，内建屏 1512×982 @120Hz）+ Windows 实机（待接入） |
| 分辨率/刷新 | 1× 与 2×；60 Hz 与 120/144 Hz（有则测） |
| 构建 | **Release**（`opt-level="z"`, LTO, panic=abort，与现状一致）；关闭 debug 日志 |
| 数据 | 合成：50 / 1,000 / 10,000（必要时 100,000）条命令与文件；2,150 Emoji；5k 书签、2k 标签页 |
| 状态 | 冷缓存（首次启动）与热缓存（重复显示）分开统计 |
| 样本 | 每格 ≥ 30 次（延迟类），≥ 100 帧（帧率类）；输出 P50 / P95 / P99 / max |

### 13.2 指标与工具（优先复用仓库已有脚本）

| 指标 | 现有工具 | 需新增 |
| --- | --- | --- |
| 显示→可输入（测试触发器） | `scripts/latency-run.sh 30` | — |
| 物理热键→可输入 | 无（需人工按键，或加 CGEvent/低层钩子） | 物理热键采集脚本 |
| 冷启动首帧 | `latency-run.sh` 首次样本 | 明确拆出"冷/热"两列 |
| 隐藏态常驻内存（全进程） | `scripts/residency-run.sh`（当前只统计主进程 + 插件子进程） | **扩展到 WebKit XPC / WebView2 子进程** |
| 空闲 CPU/GPU | 无 | `powermetrics` / `top` 采样，30 分钟曲线 |
| 搜索延迟 | `home_bench --release`、Rust perf 单测 | 原生侧等价基准 |
| 滚动帧 | `scripts/scroll-perf.mjs`（WKWebView，120Hz 解锁仅宿主）；`scripts/home-browser.mjs`（Chromium） | 原生侧帧时间采集（同口径） |
| 键盘导航 | `home-browser.mjs` 内已有 | 原生侧键盘注入 |
| 输入→结果可见 | Chromium 合成（33.3 ms） | WKWebView 内复测 + 原生侧同口径 |
| 安装包体积 | `scripts/perf-report.sh`、`du` | 原生会产出多个二进制，分别计 |
| WebView 销毁→重建 | 无 | 新脚本：关闭设置/隐藏主窗后 RSS 变化与重建耗时 |

### 13.3 报告口径

- 同一份 Markdown 表格同时列出 **Web（现状）** 与 **候选** 的 P50/P95/P99、进程 RSS 之和、CPU/GPU、包体，**加一列"是否同机同版"**。
- 明确写出**排除项**：不计 Windows 热键投递差异、不计屏幕休眠等异常样本。
- 不引用官方 Benchmark（如 GPUI、CPUI 自带数字）作为同环境对比；只能作为机制说明。

---

## 14. PoC 验证计划

**准入**：仅在 13 节的基线出结果、且满足第 17 节准入条件时启动。

### PoC-0 现状基线（1–2 天）

- Release 构建下测隐藏常驻内存（含 WebKit 子进程）、空闲 CPU/GPU、物理热键 P95、120 Hz 帧节奏。
- 测 `WebviewWindow::close()` 后 WebKit 进程是否回收；测主窗口隐藏后再显示的内存与时间。
- **产出**：一张"现状真实成本"表。若内存/高刷都不达标，才进入 PoC-1。

### PoC-1 GPUI 启动器最小件（5–8 天）

- 单窗口：显示/隐藏、非激活（`WindowKind::PopUp` 或自定义 NSPanel）、置顶、全屏 Space 唤醒。
- 搜索框：输入、中文 IME（**macOS 与 Windows 都测**）、组合态、Esc/Backspace/回车。
- 列表：虚拟滚动 1 万条、图标纹理缓存、高亮文字、键盘上下选择。
- 全局热键（`global-hotkey`）与唤醒延迟测量。
- 毛玻璃（`Blurred` 或自接 `NSVisualEffectView`）对照。
- **通过判据**：macOS + Windows 中文输入正确；非激活不抢焦点；唤醒 P95 ≤ 25 ms（比现状优 ≥ 30%）；常驻内存明显低于现状；120 Hz 下无掉帧。

### PoC-2 混合运行（3–5 天）

- 路线一：`tauri-plugin-gpui`（0.1.x）搭一个"GPUI 主窗口 + Tauri 设置窗口"；验证事件循环、焦点、IME、子 WebView。
- 路线二：GPUI 主进程 + 按需 Tauri 辅助进程（启动/退出/超时/回收）。
- **通过判据**：两条路线均能在同一构建里跑通"原生主窗 + 设置 Web 窗"；Web 进程空闲时可被回收；无死锁/崩溃。

### PoC-3 同环境 A/B（3–5 天）

- 把 PoC-1 的最小件与现状在**同一台 Mac、同一份合成数据**上跑 13.2 的全部指标。
- **通过判据**：见第 17 节。

### PoC-4 CPUI 对照（3–5 天，可选）

- 用 CPUI 0.4.x 复刻 PoC-1 的最小件（尤其是 120 Hz 下的 CPU 光栅成本与内存）。
- 目的不是选 CPUI，而是验证"CPU 光栅是否已经足够"这一假设；若足够，说明 GPU 不是必要项，可降低对 GPUI 的依赖。

---

## 15. 分阶段迁移路线图（若 PoC 通过）

| 阶段 | 内容 | 出口条件 | 回退 |
| --- | --- | --- | --- |
| P0 | 基线补测 + Tauri 侧优化（IPC 分批、WebView 生命周期、图标） | 数据改善且不影响现有体验 | 随时可停 |
| P1 | 抽离 `app` crate（UI 无关服务层），命令改薄适配 | 现有测试全绿、IPC 不变 | 保留旧命令包装 |
| P2 | 原生主窗口 PoC（仅搜索框 + 列表 + 热键） | PoC 通过 | 特性开关关闭 |
| P3 | 原生主窗口替换主页（保留 Web 子视图） | 视觉回归通过 | 开关切回 Web |
| P4 | 插件视图原生渲染器（或临时 WebView 兜底） | 插件样本全过 | 插件用 WebView |
| P5 | 逐个子视图迁移（先高频：剪贴板/文件/Emoji，后低频） | 每页可回退 | 每页开关 |
| P6 | 设置/商店/导入永久留 Web；按需 WebView 进程化 | 内存达标 | — |
| P7 | 决定是否移除 Tauri（仅当 Web 窗口也不再需要） | — | — |

每个阶段都必须保留**特性开关**与**旧实现**，直到该视图通过回归。

---

## 16. 关键技术风险与应对

| 风险 | 概率 | 影响 | 应对 |
| --- | --- | --- | --- |
| Windows 中文 IME 在 GPUI 有未修 bug（双插入/候选窗/失焦不结束组合） | 高 | 高（P0） | PoC-1 强制覆盖；不行就不迁；或等上游修复合入再评估 |
| GPUI 破坏性 API 变更 / 包名重构 | 高 | 中 | 锁定版本、仅在 PoC 中升级；长期需评估维护预算 |
| GPUI 无软件回退，无 GPU/远程桌面/虚拟机失败 | 中 | 中高 | 保留 Tauri 回退路径；或选带软件回退的框架 |
| macOS 新版本材质/毛玻璃回归（NSVisualEffectView 行为变化） | 中 | 中 | PoC 中验证 27；保留实色回退（现状已有） |
| Tauri 与 GPUI 事件循环/焦点冲突（`tauri-plugin-gpui` 尚早期） | 中 | 高 | 优先多进程；单进程仅 PoC |
| 双运行时内存抵消收益 | 中高 | 高 | 必须实测 WebView 销毁/回收；否则不迁 |
| 插件 UI 双轨渲染不一致 | 高 | 中 | 协议不变；插件 UI 视觉回归套件 |
| 视觉质量/对比度回退 | 中 | 中 | 复用对比度门禁；加入原生视觉截图基线 |
| 工作量超支（213–395 人日） | 高 | 高 | 分阶段门禁；每阶段独立验收 |
| 单人维护成本上升 | 高 | 高 | 只在第 17 节条件全部满足时才启动 |

---

## 17. 迁移准入条件与停止条件

### 准入（全部满足才启动正式迁移）

1. Release 实测：隐藏态**全进程**常驻内存 ≥ 150 MB，且"< 50 MB"是**硬性需求**。
2. 现有架构经 P0 优化后，物理热键 P95 仍 > 50 ms，或冷启动首帧 > 100 ms，且 Web 侧无法再降。
3. 120/144 Hz **被确认为硬需求**（现状 WKWebView 默认 60 fps 上限无法满足）。
4. PoC-1 在 **macOS + Windows** 均通过：中文 IME、非激活面板、全屏唤醒、失焦隐藏与焦点恢复、120 Hz 帧率、常驻内存、唤醒延迟。
5. PoC-3 同环境对比：原生方案在"唤醒 P95 / 常驻内存 / 冷启动"三项中至少两项**优于现状 ≥ 30%**，且其余不劣化 ≥ 10%。
6. 插件视图方案（原生渲染器或 WebView 兜底）已确定，且不破坏插件 API 与安全性。
7. 已确认可接受 35–65 人日/年的长期双栈维护成本。

### 停止条件（任一触发即停止或回退）

1. Windows 中文 IME 在 PoC 中不可用，且上游无修复排期。
2. 需要长期维护 GPUI fork 才能满足材质/IME/性能。
3. 同环境 PoC 未能达到上表第 5 条。
4. WebView 销毁后无法回收，混合方案内存收益被抵消。
5. 插件 UI 需要修改协议或牺牲第三方扩展开放性。
6. 维护成本估计超过 60 人日/年，或单人 + AI 无法在上游节奏内跟进。

---

## 18. 候选方案量化评分

权重采用题目建议值（性能与资源 30%、稳定性 20%、长期可维护 15%、跨平台 10%、开发效率 10%、UI 设计 10%、插件生态 5%）。**评分是工程判断（1–10），不是实测**；含义：A 现状 Tauri、A+ Tauri + 按需 WebView/IPC 优化、B GPUI 混合、C 纯 GPUI、D CPUI（CPU 原生）、E1 Slint、E2 Iced、E3 egui。

| 方案 | 性能资源 30% | 稳定成熟 20% | 长期维护 15% | 跨平台 10% | 开发效率 10% | UI 设计 10% | 插件生态 5% | **加权总分** |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **A+ Tauri + 优化** | 6.8 | 7.0 | 7.5 | 8.0 | 8.0 | 9.0 | 9.0 | **7.52** |
| **A 现状 Tauri** | 6.0 | 6.5 | 7.0 | 8.0 | 8.0 | 9.0 | 9.0 | **7.10** |
| E1 Slint | 6.5 | 6.5 | 6.0 | 7.0 | 5.5 | 6.5 | 5.0 | **6.30** |
| E3 egui | 6.5 | 7.0 | 6.5 | 7.0 | 6.0 | 4.5 | 4.5 | **6.30** |
| E2 Iced | 6.0 | 5.5 | 5.5 | 6.5 | 5.0 | 5.5 | 5.0 | **5.68** |
| C 纯 GPUI | 8.0 | 4.0 | 4.5 | 5.0 | 3.5 | 6.5 | 5.0 | **5.63** |
| D CPUI | 7.5 | 4.0 | 4.0 | 6.5 | 4.5 | 5.5 | 5.0 | **5.55** |
| B GPUI 混合 | 7.0 | 4.0 | 4.0 | 5.0 | 4.0 | 6.0 | 6.0 | **5.30** |

**权重的敏感性**：如果把"性能及资源"提到 60%（其余按比例压缩），总分变为 A+ **7.24**、C **6.68**、A **6.67**、D **6.42**、B **6.06**。**结论不变**：除非同时把"稳定性/维护性/开发效率"权重压到极低，并接受 P0 风险，原生方案才会反超。

**为什么这样打分**

- A 的"性能资源"只有 6：不是渲染慢，而是内存（155 MB WebContent）与 60 fps 上限是结构性的；A+ 给 6.8 是因为按需 WebView + 分批 IPC 能缓解可感知部分。
- B/C/D 的"稳定性/维护性/开发效率"低：GPUI 与 CPUI 都是 pre-1.0，Windows IME、NSPanel、毛玻璃、插件渲染器都需自证；双栈会放大维护负担。
- Slint/egui 在"成熟度/生态"上高于 GPUI/CPUI，但 UI 精致度与启动器适配性（非激活面板、毛玻璃）仍不足，所以总分为中游。
- 插件生态分：A/A+ 9（现成）；B 6（协议不变但渲染要重做或兜底）；C/D 5（纯原生必须重写渲染器）；Slint/Iced/egui 5。

---

## 19. 最终技术选型建议

### 立即可做（不迁移，1–2 周）

1. **补基线**：Release 全进程内存、物理热键、空闲 CPU/GPU、120 Hz 帧节奏、WebView 销毁回收。这是所有讨论的前提，**数据出来之前不做架构承诺**。
2. **Tauri 侧优化（方案 A+）**：IPC 分批/游标；图标去 base64；设置/便签/预览窗口关闭即销毁并验证内存回收；`useLauncher.ts` 继续拆分。
3. **把 `src-tauri/src` 的服务函数下沉到新 `app` crate**（与是否迁移无关的架构卫生），为将来任何 UI 变化留出余地。

### 中期（按月）

- 若基线显示"内存/高刷"是硬需求：先做 **PoC-1（GPUI）与 PoC-4（CPUI）各 5 天左右的对照**，重点看 Windows 中文 IME 与非激活面板是否过关。
- 混合形态**优先选 B2/B3（多进程）**，并用 `tauri-plugin-gpui` 做单进程可行性参考，不把它当生产依赖。
- 同期评估 Slint 作为"更稳的原生备选"（软件渲染器 + 成熟许可），但它的视觉自由度需先验证。

### 长期建议

**当前最优解是"方案 A+：Tauri + 按需 WebView 生命周期 + IPC 优化"，保留原生渲染为"数据触发"的选项。** 只有当第 17 节准入条件全部成立时，才进入以 GPUI（或 CPUI）为主窗口的逐步迁移，并始终保持回退开关。

---

## 20. 参考资料（2026-12-29 检索）

| 主题 | 来源 |
| --- | --- |
| GPUI 独立仓库 / Apache-2.0 / crates.io | https://zed.dev/blog/gpui-own-repository · https://github.com/zed-industries/gpui · https://crates.io/crates/gpui |
| GPUI 平台与 Linux 要求 | https://github.com/zed-industries/gpui/blob/main/docs/src/platforms/linux.md |
| Zed 依赖 GPUI 的包重命名（API 变动实例） | https://github.com/zed-industries/zed/pull/68052 |
| GPUI Windows 中文 IME Issue | https://github.com/zed-industries/zed/issues/56327 · https://github.com/zed-industries/zed/issues/56149 |
| GPUI 失焦不结束 IME 组合 | https://github.com/longbridge/gpui-component/issues/4181 |
| GPUI macOS 27 毛玻璃回归与修复 | https://github.com/zed-industries/zed/issues/64284 · https://github.com/zed-industries/zed/commit/90d8514059561f0e44af0a32e84e1c329cef3232 |
| GPUI Kit / gpui-component 1.2.0（组件、Longbridge Pro 生产验证、webview 特性） | https://github.com/longbridge/gpui-component · https://docs.rs/crate/gpui-component/latest |
| GPUI Kit 的 in-window backdrop 需求 | https://github.com/longbridge/gpui-kit/issues/3598 |
| tauri-plugin-gpui 0.1.1（TAO 持循环、GPUI 渲染进 Tauri 窗口、webview_frame、限制） | https://github.com/Ziinc/tauri-plugin-gpui · https://docs.rs/tauri-plugin-gpui/latest/tauri_plugin_gpui/ |
| CPUI 官方与文档（Apache-2.0、0.4.3、winit + CPU 光栅、性能自述） | https://github.com/DEEIX-AI/cpui · https://cpui.io/ · https://docs.rs/cpui/latest/cpui/ |
| Winc（CPUI 的首个生产用户，GPL-3.0 应用） | https://github.com/DEEIX-AI/Winc |
| Slint 1.19 发布说明（软件渲染、Skia software、可访问性 feature、双许可） | https://slint.dev/blog/slint-1.19-released · https://github.com/slint-ui/slint |
| Iced 0.14 / tiny-skia 软件回退 / ICED_BACKEND | https://docs.iced.rs/iced/enum.Backend.html · https://docs.rs/crate/iced/latest |
| egui 0.38.1（AccessKit、IME、立即模式定位） | https://github.com/emilk/egui/releases · https://docs.rs/crate/egui/latest |
| winit 的 macOS `set_blur` 改用公开 NSVisualEffectView | https://github.com/rust-windowing/winit/releases |
| NSPanel / NSNonactivatingPanelMask 语义 | https://developer.apple.com/documentation/appkit/nshudwindowmask |
| Tauri 2 插件与生命周期（参考资料） | https://tauri.app/develop/plugins/ |

**仓库内证据**：`docs/STATUS.md`（性能、包体、测试基线）、`docs/WAKE_FREEZE_POSTMORTEM.md`（9 次唤醒/焦点事故）、`docs/ARCHITECTURE_REVIEW.md`（分层决定）、`docs/THIRD_PARTY.md`（依赖与许可）、`src-tauri/Cargo.toml` 与各 crate 清单、`src-tauri/src/lib.rs`、`src-tauri/src/material.rs`、`src/ipc.ts`。

---

## 附录 A：已验证 / 理论推断 / 待验证 一览

| 结论 | 档位 |
| --- | --- |
| core/platform 零 Tauri 依赖；162 命令；28k 主面板前端；1889 i18n 键 | 已验证 |
| 唤醒 P95 29.5–35.1 ms、万条匹配 P95 4.58–14 ms、60 Hz 滚动 16.7 ms | 已验证（仓库实测） |
| WebContent 约 155 MB（Debug 采样）；WKWebView 默认 60 fps 上限 | 已验证（仓库采样/记录） |
| 1 万行 1.9 MB、10 万行 19.3 MB 的 IPC 载荷 | 已验证（仓库实测） |
| GPUI pre-1.0、Apache-2.0、Windows IME open bug、macOS 27 毛玻璃回归已修、无官方软件回退 | 已验证（公开资料） |
| tauri-plugin-gpui 0.1.x 可用但极早期 | 已验证（公开资料） |
| CPUI 0.4.3 / Apache-2.0 / winit + CPU 光栅；Winc 为 GPL-3.0 应用 | 已验证（公开资料）；"是否适合启动器"为推断 |
| "原生主窗口能把全进程常驻内存压到 50 MB 以下" | **待验证**（无同环境数据） |
| "原生唤醒 P95 能低于 25 ms" | **待验证** |
| "WebView 销毁后进程会回收" | **待验证**（平台差异大） |
| "GPU 原生在 720×460 文本列表上比 WebView 更快" | 推断：不太可能显著；帧预算已满足 |
| "CPU 光栅（CPUI）足够支撑启动器" | 推断：机制上合理；需 PoC |
| "混合方案双运行时成本可被内存收益覆盖" | **待验证**，取决于 WebView 生命周期策略 |

## 附录 B：本报告没有改动的文件

- 业务代码：零改动。
- `docs/STATUS.md`：未写入（当前工作区本身有未提交改动，避免与你的编辑冲突）；需要的话我可以补一条记录。
- 新增：仅 `docs/NATIVE_RENDERING_ASSESSMENT.md`（本文件）。
