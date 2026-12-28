# 机器可执行任务清单（无需人工在场）

当前任务按[原生扩展与迁移路线](EXTENSIONS.md)推进。优先验收[导入](RAYCAST_IMPORT.md)和[SDK](SDK.md)，其后为三个自研插件、商店发布链路与官网文档。以下批次为历史记录。

**第二批全部 P0 + P1（[开发交接第 4 节](HANDOFF_2026-12-21.md)）已于 2026-12-22 完成并通过统一验收。** 下一轮可推进 P2（E4 正式图标与隔离打包检查）或进入第 5 节需要人工/实机权限的 macOS 回归与 Windows 真机验收。Tinycast 只读对照见 [TINYCAST_COMPATIBILITY.md](TINYCAST_COMPATIBILITY.md)，导入范围见 [RAYCAST_IMPORT.md](RAYCAST_IMPORT.md)。本文保留原始任务定义与历史批次记录。

## 2026-12-28 · 原生插件平台第二阶段（当前清单）

已完成并自动化验证（详见 [STATUS](STATUS.md) 首条及 [SDK_API_MATRIX](SDK_API_MATRIX.md)）：

- [x] 原生 SDK 类型/运行时/Rust 宿主一致性核对；会话级 `environment`、`AbortSignal` 取消、会话停止后旧回调失效、稳定错误码。
- [x] Network / Secrets / OAuth 运行时—宿主协议与正反测试；Storage 与偏好命名空间隔离。
- [x] 权限声明、默认拒绝、逐条宿主校验、撤销即停会话、升级新增权限确认与回滚。
- [x] `@flickdash/cli`：create/build/validate/test/dev/package、三模板、CommonJS external 合约、确定性归档、隔离 dev 目录与监听重建。
- [x] 官方插件 `official-plugins/developer-tools`、`translate`、`github` 的源码、双语、单元与模拟端到端测试、CLI 打包。
- [x] 商店清单/归档互操作、Ed25519 可选签名校验、更新失败回滚、安装/更新权限差异 UI。
- [x] 商店更新确认逻辑共享（`extensionUpdateConfirmation`）与组件级回归：新增权限/域名差异、仅授权新增项、已安装权限不重复授权、详情页缺失元数据时禁用更新、商店更新主动作。
- [x] macOS Seatbelt + Node 20+ 权限模型（默认开启）、派生运行时前清空宿主环境变量与安全边界文档；Windows AppContainer + Job Object 强制容器已实现并通过 Windows 目标 clippy（真机待验，见下）。
- [x] Raycast 导入端到端脚本 21/21 与 Rust 迁移测试通过（仅合成数据）。
- [x] 文档：[SDK_API_MATRIX](SDK_API_MATRIX.md)、[PLUGIN_CLI](PLUGIN_CLI.md)、[PLUGIN_SECURITY](PLUGIN_SECURITY.md)、[PLUGIN_DEVELOPMENT](PLUGIN_DEVELOPMENT.md)、[STORE_RELEASE](STORE_RELEASE.md)。

未完成 / 下一步（按优先级）：

- [ ] **P0 Windows 强制隔离**：AppContainer + Job Object 强制容器代码已落地（无网络能力、插件/运行时/Node 目录最小只读 ACL、受控句柄继承、`CREATE_SUSPENDED` 后绑入 Job 再恢复、容器创建/启动步骤失败即拒绝启动；`flickdash-platform` Windows 目标 clippy 通过）。**仍待**：Windows 真机验证 `windows_job_containment_tracks_and_terminates_the_child`、AppContainer 网络/文件/注册表/子进程隔离、真机 Node 在容器内的响应与回收、Program Files 与版本管理器 Node 的 ACL 行为、整仓 Windows 目标编译；在此之前保持第三方插件仅受信、商店不开放。
- [ ] **P0 双端实机验收**：macOS Tauri Dev 的 Seatbelt 插件启动（品牌、路径、真实 UI 加载）、Windows 真机全链路、真实系统钥匙串、真实粘贴与选区权限。
- [x] **P0 商店真实链路（客户端 + 索引发布）**：默认索引 `main/dist/registry.json`；CLI `keygen`/`sign` 与 Rust 校验逐字节互通；客户端内置生产公钥并默认强制签名（`FLICKDASH_ALLOW_UNSIGNED_REGISTRY` 显式豁免）；v1→v2 更新权限保留与篡改/截断回滚互操作测试。扩展仓库 `main = 4013a83` 已发布签名 `dist/registry.json` 与原生合约 `hello-flickdash-0.1.0.zip`，新增自包含 `scripts/sign-registry.mjs`、纯内存 `scripts/rotation-drill.mjs`、`.github/workflows/publish-registry.yml` 与 `docs/REVIEW.md` 审核/发布/回滚流程；生产 Keychain 私钥临时重签结果与已发布字节一致，扩展 CI run `52282283298` / `52282852236` 通过。私钥仅在本机 Keychain（service `flickdash-registry-signing`，account `flickdash-store-2026`）。**仍待**：双端真机安装/更新/回滚、真实密钥替换、把私钥写入 GitHub secret 后实跑签名发布工作流、真实提交审核案例。
- [ ] **P1 真实服务验收**：DeepL（Translate）与 GitHub OAuth/API（GitHub）的真实账号/回调/分页验收；未授权前保持“待验”。
- [x] **P1 取消/超时增强**：已完成宿主侧取消令牌与 `Network.fetch` 独立线程执行：`AbortSignal` 与会话结束发送 `cancelHostCall`，按调用/会话取消并关闭在途 socket，TLS 握手与响应读取可立即中断，取消后不再回复迟到结果。新增 3 项 Rust 单测与运行时协议回归，workspace 924 项、运行时 111 项通过。
- [x] **P1 商店更新 UI 回归**：`extensionUpdateConfirmation` 单元测试与 `extensionUpdateUi.test.mjs` 组件级回归（更新确认只授权新增权限、详情页展示权限差异、商店更新行使用升级动作）；交互式点击确认仍待真实 Tauri Dev 人工验收。
- [ ] **P2 官网开发者中心**：快速开始、SDK API Reference、UI 组件参考、插件教程、权限说明、示例项目、发布审核流程、版本兼容与升级指南（均见 EXTENSIONS.md TODO）。
- [ ] **P2 兼容层**：继续冻结扩展 Raycast 兼容层，只保留既有回归/安全/数据迁移修复。

### 第十七至二十三批完成情况（2026-12-24，性能 / 对比度 / Windows 自检 / 几何与偏好收口）

| 能力 | 状态 | 主要交付 | 真机待验 |
| --- | --- | --- | --- |
| 10k 文件搜索性能 | 代码完成 / 自动测试通过 | `src/components/FileSearch.tsx` 单遍过滤 + `Uint8Array` 分隔符表 + 零分配 ASCII 快路径；median `8.95 ms` → `1.07 ms`，p95 `9.45 ms` → `2.33 ms` | 无（合成数据） |
| Tailwind 对比度审计 | 代码完成 / 自动测试通过 | `scripts/contrast-check.mjs` 解析 Tailwind v4 `oklch()` 与 `@apply`；graded 310 → 550，Tailwind 审计 60 → 270，覆盖 `hover-elevated` / `hover-selected` / `soft-sunken` / `overlay` | Acrylic 材质目视对照 |
| 共享几何 crate | 代码完成 / 自动测试通过 | 新增 `src-tauri/crates/geom`（零第三方依赖、零 C 依赖）；`window_ops` 与 `window_layout` 改用统一原语 | 真实多屏 DPI |
| 偏好 manifest 独立 IPC | 代码完成 / 自动测试通过 | `plugin_preferences_manifest` 命令 + `src/ipc.ts` / `src/types.ts` / `PluginPreferences.tsx` 接线；错误码已收口到双语词典 | 两端 GUI 真实读写 |
| Windows 平台层自检 | 代码完成 / 自动测试通过 | `scripts/verify-windows-parity.mjs`（76 passed / 0 failed）、三个 Windows-only 适配器用例共 26 项、平台无关逻辑模块 27 项 | Windows 原生探针（`workflow_dispatch`） |
| 运行时压测与回归 | 代码完成 / 自动测试通过 | `plugin-runtime/test/stress-compat.test.mjs`、`launch-command.test.mjs`；runtime 100/100，`plugin-compat` 11 entries / 0 残留子进程 | 真实商店插件 |
| OAuth 离线夹具 | 代码完成 / 自动测试通过 | `src-tauri/crates/core/tests/oauth_offline_fixture.rs` 纯内存伪授权服务器（5/5） | 真实授权服务器 |

### 第十五批完成情况（2026-12-24，Windows 平台层、插件宿主能力、片段触发与开机自启）

| 能力 | 状态 | 主要交付 | 真机待验 |
| --- | --- | --- | --- |
| Windows 平台层补齐 | 代码完成 / 自动测试通过 | `crates/platform/src/locale.rs`、`windows_clipboard.rs`、`windows_keyring.rs`（macOS 单测 10 项，`flickdash-platform` 118/118，Windows 目标 Clippy 零警告） | Windows 剪贴板、Credential Manager、`.lnk` |
| 选区读取 | 代码完成 / 自动测试通过 | `crates/platform/src/selection.rs`（macOS 辅助功能，其他平台返回 `error.selection.unsupported`） | macOS 辅助功能实机读取 |
| 浏览器标签通信 | 代码完成 / 自动测试通过 | `browser-extension/background.js`、`src-tauri/src/browser_tabs.rs`、`src-tauri/src/plugin.rs`、`plugin-runtime/src/api.js` | 真实浏览器扩展加载与通信 |
| `WindowManagement` 最小实现 | 代码完成 / 自动测试通过 | `getWindowsOnActiveDesktop`、`getActiveWindow`、`setWindowBounds`，已更新 `docs/TINYCAST_COMPATIBILITY.md` | macOS AX / Windows 实机窗口移动 |
| 主搜索框片段触发与表单防护 | 代码完成 / 自动测试通过 | `src/snippetSearch.ts`（13/13）、`src/pluginViewForm.test.mjs`（9/9）、`src/tsxHarness.mjs` | 两端 GUI 实机交互 |
| 开机自启 | 代码完成 / 自动测试通过 | `crates/platform/src/autostart.rs`、`src-tauri/src/autostart.rs`、`autostart_status` / `autostart_set`、`GeneralPage.tsx` | macOS LaunchAgent / Windows `Run` 实机加载 |

### 第五批完成情况（2026-12-23，五项核心能力离线适配收口）

| 能力 | 状态 | 主要交付 | 待人工真机验收 |
| --- | --- | --- | --- |
| 剪贴板监听与隐私接线 | 代码与离线单测已通过 | `crates/platform/src/clipboard.rs`、`src-tauri/src/tools.rs` | 真实系统剪贴板、排除应用、跨应用粘贴 |
| 文件搜索授权目录扫描 | 代码与离线单测已通过 | `crates/core/src/files.rs`（`scan_authorized_dirs`）、`src-tauri/src/tools.rs` | 真实目录权限与性能 |
| 窗口管理原生薄适配 | 代码与双端 Clippy 已通过 | `crates/platform/src/window_ops.rs` | macOS AX 授权移动、Windows 实机 `SetWindowPos` |
| 系统凭证库薄适配 | 代码与双端 Clippy 已通过 | `crates/platform/src/keyring.rs` | 真实 Keychain / Credential Manager CRUD |
| 浏览器扩展与宿主安装器 | 代码与离线单测已通过 | `browser-extension/background.js`、`crates/platform/src/browser_host.rs` | 真实浏览器加载与 Native Messaging 通信 |
| `RAYCFG3` 解密与导入映射 | 代码与离线单测已通过 | `crates/core/src/raycast_import.rs`、`docs/THIRD_PARTY.md` | 真实 `.rayconfig` 文件与两端 GUI 导入 |

### 第四批完成情况（2026-12-23，R1–R5 + 共享文件收口）

| 编号 | 任务 | 状态 | 主要交付 | 遗留 |
| --- | --- | --- | --- | --- |
| R1 | 凭证库 + 密码偏好 + OAuth | 完成 | `crates/platform/src/keyring.rs`、`src-tauri/src/secret_backend.rs`、`src-tauri/src/preferences.rs`、`src-tauri/src/oauth_host.rs` | 真实系统 Keychain 接入、OAuth 真实授权服务器往返 |
| R2 | `@raycast/utils` + 宿主查询 API + C7 升级 | 完成 | `plugin-runtime/src/{main,api,utils}.js`、`scripts/plugin-compat.mjs`、4 个新夹具、`plugin-runtime/test/host-api.test.mjs` | 真实商店插件 |
| R3 | 剪贴板隐私 + 文件增量 + 窗口几何 | 完成 | `src-tauri/src/tools.rs`、`crates/platform/src/window_ops.rs`、`src/components/settings/PrivacyAndFilesPage.tsx` | 真实剪贴板、真实目录索引、真实窗口移动 |
| R4 | 混沌压测 + 隐藏自检升级 | 完成 | `crates/core/tests/fuzz_and_chaos.rs`（6 项）、`src-tauri/src/selftest.rs` | 无 |
| R5 | E4 图标 + Release 打包实测 | 完成 | `scripts/make-icon.mjs`、`src-tauri/icons/`、Release 体积与 10k P95 数据 | Windows 安装包实机 |
| 主控 | 共享文件收口 | 完成 | `crates/core/src/capabilities.rs`（+10 项能力）、`src-tauri/src/{plugin,state,tools,lib}.rs`、`src/{types,ipc,privacyPolicy,pluginPreferencesTarget}.ts`、`src/components/{SettingsView,PluginManager}.tsx`、`src/hooks/useLauncher.ts` | 无 |

下一轮机器可执行建议：把「隐私与文件」设置页的策略与目录授权做成可回归的端到端脚本；给 `OAuth` 宿主补一个不联网的伪授权服务器夹具；给 `launchCommand` 补跨扩展调度的双夹具回归；把 `window_ops.rs` 的几何计算接到 `window_layout` 模型上复用。

### 第二批完成情况（2026-12-22，未含 P2）

| 交接编号 | 任务 | 状态 | 主要交付 | 遗留 |
| --- | --- | --- | --- | --- |
| P0 · C8 | 运行时异常恢复 | 完成 | `src-tauri/crates/core/src/host.rs`（修复 7 处缺陷，14/14 通过） | 非 Unix PID 退出校验 |
| P0 · C7 | 插件兼容报告脚本 | 完成 | `scripts/plugin-compat.mjs`、`scripts/fixtures/plugin-compat/`、报告在 `src-tauri/target/handoff.zRwBNcOl/plugin-compat/` | 真实商店插件与 Windows 真机 |
| P0 · C6 | 注册表边界回归 | 完成 | `src-tauri/crates/core/src/registry.rs`（修复 4 处缺陷，18/18 通过） | Windows 目录硬链接与 `tar.exe -tvf` |
| P0 · 主控 | 生命周期联调 | 完成 | `src-tauri/src/{state,plugin,selftest}.rs`、`SELFTEST OK` 退出 0 | GUI 关闭事件实机表现 |
| P1 | 插件偏好表单 | 完成 | `src/components/PluginPreferences.tsx`、`src/pluginPreferences.test.mjs`（7/7）、`src-tauri/src/preferences.rs`（3/3） | 拉取扩展 manifest 的独立 IPC |
| P1 | 文本片段独立入口 | 完成 | `src/components/SnippetsView.tsx`、`src/snippetsView.test.mjs`（9/9）、主面板子视图接线 | 真实系统剪贴板写入 |
| P1 | 窗口布局预览 | 完成 | `src/components/WindowLayoutView.tsx`、`src/windowLayoutView.test.mjs`（7/7）、主面板子视图接线 | 真实窗口移动与热键注册 |

### 第一批完成情况（2026-12-21）

| 交接编号 | 任务 | 状态 | 主要交付 | 遗留 |
| --- | --- | --- | --- | --- |
| P0-1 | 剪贴板历史 | 完成 | `src/components/ClipboardHistory.tsx`、`src/clipboardHistory.test.mjs`（13 项）、`src-tauri/src/tools.rs` 内存历史接线 | 真实系统剪贴板、跨应用粘贴、敏感应用排除 |
| P0-2 | 文件搜索 | 完成 | `src/components/FileSearch.tsx`、`src/fileSearch.test.mjs`（18 项）、`tools.rs` 的 `FileRow` 与 `search_rows()` | 授权目录索引、增量更新 |
| P0-3 | Raycast 插件兼容 | 完成（最小兼容范围） | `plugin-runtime/src/{forms,icons,markdown,validation}.js`、`api.js` 扩展、`src/pluginTree.ts`、`src/components/PluginView.tsx`、`plugin-runtime/test/compat.test.mjs`（25 项） | 模态确认、系统应用与选区、窗口管理、OAuth、外部资源、`@raycast/utils`、`PluginView.tsx` 直接渲染测试 |
| P0-4 | Raycast 数据导入 | 完成（不含解密） | `src-tauri/crates/core/src/raycast_import.rs`、`src-tauri/src/import.rs`、`src/components/ImportView.tsx`、`src/components/settings/ImportPage.tsx`、`scripts/raycast-import-*.mjs` | `.rayconfig` 解密、真实 Raycast 导出文件 |
| 主控 | 接线与统一验收 | 完成 | `src/{App.tsx,ipc.ts,types.ts,subviews.ts,styles.css}`、`src/hooks/useLauncher.ts`、`src-tauri/src/{commands,state,lib,selftest}.rs`、三个文档 | 两端 GUI、Windows 真机与安装包 |

2026-12-20 夜整理 · 依据 [PLAN.md](PLAN.md)、[STATUS.md](STATUS.md) 第 9–11 节、[ACCEPTANCE.md](ACCEPTANCE.md)、[ARCHITECTURE_REVIEW.md](ARCHITECTURE_REVIEW.md)

本清单只收录**不需要人工按键、不需要抢焦点、不需要显示窗口**的任务。凡是需要真实物理热键、输入法选词、Windows 实机、Acrylic 目视对照的项，一律留在 [STATUS.md 第 11.6 节](STATUS.md) 的人工待办里，不在此列。

## 0. 通用约束与统一验收

- 只在 `/Users/jerry/Project/flickdash` 写文件；Tinycast 只读。未经明确要求不提交、不推送、不建分支、不改历史。
- 删除只能一次一个明确路径的普通文件，禁止递归/通配符/目录删除。
- 测试只用合成数据与临时目录（`tempfile` / `mktemp -d`），临时产物放 `src-tauri/target/` 下本次新建目录。启动任何实例都显式传 `FLICKDASH_DATA_DIR` 与 `FLICKDASH_CLIPBOARD=memory`。
- 新增第三方依赖前先在 [THIRD_PARTY.md](THIRD_PARTY.md) 登记来源、版本、许可证、用途；默认自写实现。
- 每完成一项，跑一次统一验收（见下），并把结果按「已通过 / 失败 / 待验」写回 [STATUS.md](STATUS.md) 与 [ACCEPTANCE.md](ACCEPTANCE.md)。区分**代码完成**、**构建通过**、**实机通过**。

```sh
# 统一验收（本机全绿基线：core 103 / app 25 / platform 3、npm test 21）
cd src-tauri && cargo test --workspace --offline && cargo clippy --workspace --all-targets --offline -- -D warnings
cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline -- -D warnings
cd .. && npm test && npm run typecheck && npm run build && npm run runtime:build && node plugin-runtime/test/smoke.mjs
git diff --check
```

## A. 安全与数据正确性（P0，优先做）

| # | 任务 | 主要文件 | 机器验收 | 估时 |
| --- | --- | --- | --- | --- |
| A1 | **收紧插件 `System.open` 目标校验**。现状：`capabilities::validate_target` 在字符串里没有冒号时直接 `Ok(())`，且白名单含 `file:`；`plugin.rs` 随后交给 `platform::open_target`，macOS 对无 scheme 的值回退成 `fileURLWithPath`，Windows 走 `ShellExecuteW`。等于插件可以用 `"whoami"`、`"C:\\…"`、`"file:///…"` 打开/执行任意本地目标，与 `core::link` 只允许 http/https 的规则不一致。做法：在 core 新建统一的「宿主打开目标」规则（http/https/mailto 允许；`file:` 与裸路径要么禁止，要么走单独的显式受控入口并记录），`capabilities.rs` 与 `plugin.rs` 共用；非法目标零次调用打开器（用计数器证明，参照 `link.rs` 的现有测试写法）。 | `src-tauri/crates/core/src/capabilities.rs:142`、`src-tauri/src/plugin.rs:139`、新增 `src-tauri/crates/core/src/open_target.rs` | core 单测：裸路径、`whoami`、`file:///etc/passwd`、`C:\Windows\…`、`javascript:` 全部拒绝且打开器调用数为 0；`https://example.com`、`mailto:a@b.c` 通过 | 2–3 h |
| A2 | **设置写入白名单与取值校验收进 core**。现状 `settings_set` 只拦 `hotkey`，其余任意键任意值都能写库。做法：core 提供纯函数 `settings::validate(key, value)`（已知键集合 + 取值域：`search.sensitivity∈{low,medium,high}`、`appearance∈{auto,light,dark}`、`appearance.material∈{glass,solid}`、`history.enabled∈{true,false}`），`commands.rs` 调用后再写库。 | `src-tauri/src/commands.rs:990`、新增 `src-tauri/crates/core/src/settings.rs`、`src/settings.ts` 常量对齐 | core 单测覆盖未知键、非法取值、边界长度；前端 `settings.test.mjs` 补同名规则一致性用例 | 1.5–2 h |
| A3 | **Node 解释器解析改纯函数并修 Windows 家目录**。现状 `node.rs` 直接读 `HOME`（Windows 常为空）与 `PATH`，无法单测；Windows 只查 `ProgramFiles`/`LOCALAPPDATA` 两处。做法：拆成 `resolve_from(home: &Path, path: &OsStr, well_known: &[PathBuf]) -> Option<PathBuf>` 纯函数，Windows 侧改用 `USERPROFILE`（回退 `HOME`），补 `C:\Program Files\nodejs`、`scoop`、`choco` 常见路径；保留 `FLICKDASH_NODE` 优先。 | `src-tauri/src/node.rs:12`、`src-tauri/src/node.rs:110` | 用 `tempdir` 造 fnm/nvm/volta/asdf/mise/`.n` 目录夹具，单测断言选中「最近修改」的安装、Windows 相对布局、缺 node 时返回 `None` | 2 h |
| A4 | **插件存储配额、键校验与原子写**。现状 `storage.rs` 只校验扩展名，键与值无上限，写入是直接覆盖。做法：加键字符集与长度上限、单扩展条目数与总字节上限、值大小上限；写入改为临时文件 + `rename`；错误分类返回。 | `src-tauri/crates/core/src/storage.rs:18` | 单测：超长键/超多条目/超大值被拒且旧数据不变；写入中断（只写临时文件）后原文件完好；`get/set/remove/all` 往返 | 1.5 h |
| A5 | **补 schema 迁移回归**。现状 `SCHEMA_VERSION = 2`，只有「迁移失败不动原库」的用例，没有「带真实数据的旧库升级后内容保留」。做法：构造 v1 布局的库文件（含别名、链接、历史、usage），走 `prepare` 升级，断言数据完整、`user_version` 正确；为将来 v3 预留可测试的迁移步骤表。 | `src-tauri/crates/core/src/store.rs:182` | core 单测：v1→v2 数据保留、只读库升级失败不动文件、重复打开幂等 | 2 h |

## B. 平台层与 Windows（本机可编译/可单测的部分）

| # | 任务 | 主要文件 | 机器验收 | 估时 |
| --- | --- | --- | --- | --- |
| B1 | **把 Windows 纯逻辑抽成跨平台可测模块**：`.lnk` 标题清洗（去掉 ` - Shortcut` 之类后缀、非法字符）、路径归一（盘符大小写、`/`↔`\`、UNC）、Start Menu 作用域拼装（接受 env 映射参数而非直接读环境变量）。 | `src-tauri/crates/platform/src/windows.rs:26`、新增 `src-tauri/crates/platform/src/paths.rs`（`cfg` 无关） | 在 macOS 上 `cargo test -p flickdash-platform` 即可跑；覆盖盘符、UNC、尾分隔符、空值 | 2 h |
| B2 ◐ | **Windows `.lnk` 目标与图标**：实现读取 ShellLink（`IShellLinkW` 或解析 `.lnk` 二进制头）拿到真实目标路径与显示名，图标用 `SHGetFileInfo`/`ExtractIconEx` 输出 64×64 PNG（与 macOS 口径一致）。本机只能编译验证，实机待验。 | `src-tauri/crates/platform/src/windows.rs:134`、`Cargo.toml` 的 `windows` features | `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc -- -D warnings` 通过；接口有 macOS 侧可跑的回退单测（无图标时返回 `None` 不 panic） | 3–4 h |
| B3 ◐ | **Windows 焦点与前台应用补全**：`activate_self` 现为 no-op，`frontmost_application` 的 `name` 为空字符串。补 `GetWindowThreadProcessId` + 进程名（`QueryFullProcessImageNameW`），必要时 `AttachThreadInput` 提升前台切换成功率。 | `src-tauri/crates/platform/src/windows.rs:115`、`src-tauri/crates/platform/src/windows.rs:134` | Windows 目标 clippy 通过；把「是否需要 attach」的判定写成纯函数并单测 | 2–3 h |
| B4 | **macOS 本地化应用名**：现状三条读取途径都拿不到系统自带应用的中文名（`备忘录` 等）。补读 bundle 内 `*.lproj/InfoPlist.strings`（`CFBundleDisplayName`/`CFBundleName`），按当前语言与 `Base` 回退，结果并入 `keywords`，使中文查询可命中。 | `src-tauri/crates/platform/src/macos.rs`、`src-tauri/crates/core/src/index.rs:111` | 用 `tempdir` 造合成 `.app`（含 `zh-Hans.lproj/InfoPlist.strings`）单测：中文名进入 keywords、`search("备忘")` 命中；无 lproj 时行为不变 | 2–3 h |
| B5 ✅ | **非拉丁文字匹配（拼音）**：现状中文只能精确匹配。自写一份「汉字→全拼/首字母」映射（数据来源与许可在 THIRD_PARTY.md 说明，不引第三方 crate），在 core 里作为附加匹配字段参与打分，不改变现有排序语义。 | 新增 `src-tauri/crates/core/src/pinyin.rs`、`src-tauri/crates/core/src/index.rs:137` | core 单测：`weixin`/`wx` 命中「微信」、`shezhi`/`sz` 命中「设置」、英文应用不受影响、10k 条性能预算仍达标（跑 `search_latency_over_ten_thousand_entries`） | 4–6 h |
| B6 ✅ | **图标缓存的失效与一致性**：`IconCache` 无失效路径，应用更新图标或命令 ID 变化后会长期返回旧值。补「按索引版本号失效」「rescan 后清理不存在的 ID」「缓存容量淘汰顺序可测」。 | `src-tauri/src/icons.rs:40`、`src-tauri/src/commands.rs:333` | app 单测：容量淘汰、rescan 后旧 ID 被清、订阅者仍被唤醒（不回归 11.8 修过的挂起问题） | 1.5 h |

## C. 插件运行时与兼容层

| # | 任务 | 主要文件 | 机器验收 | 估时 |
| --- | --- | --- | --- | --- |
| C1 | **补 Form 系列组件**。`tree.rs` 的 `ALLOWED_TYPES` 已允许 `Form.*`，但 `api.js` 没有导出，插件一用就报未知组件。补 `Form`、`TextField`、`PasswordField`、`TextArea`、`Checkbox`、`Dropdown`、`TagPicker`、`DatePicker`、`FilePicker`、`Separator`、`Description`、`LinkAccessory` 的最小实现与值收集。 | `plugin-runtime/src/api.js:250`、`plugin-runtime/src/reconciler.js` | 新增 `plugin-runtime/test/form.test.mjs`（`node --test`，不启 GUI）：渲染树结构、`onSubmit` 句柄、值类型、缺省值 | 4–5 h |
| C2 | **补 Grid 系列组件**与 `List.Item.Detail`、`Detail.Metadata.*` 槽位（`ALLOWED_TYPES` 已允许，运行时缺实现）。 | `plugin-runtime/src/api.js:88`、`plugin-runtime/src/reconciler.js:185` | 运行时单测断言 Grid/Section/EmptyView/Dropdown 的序列化结果与槽位归属 | 2–3 h |
| C3 ◐(动作面板) | **前端渲染 Form/Grid**：`PluginView.tsx` 现在只处理 `Detail` 与 List/Grid 项的标题副标题。补表单控件渲染、值状态、提交动作、`ActionPanel` 菜单（`⌘K` 打开动作列表、上下选择、回车执行），并保持 `selection.ts` 的纯函数语义。 | `src/components/PluginView.tsx:11`、`src/pluginTree.ts:55`、`src/hooks/useLauncher.ts` | 新增 `src/pluginView.test.mjs` 用同一组模拟树验证「换视图不影响选中与执行」；`npm run typecheck` + `npm test` 绿 | 5–7 h |
| C4 | **`getPreferenceValues()` 真实现**：现在恒返回 `{}`。补 manifest `preferences` 解析（type/required/default/label/placeholder）、按扩展命名空间持久化、启动会话时注入 context，并在设置页留出只读的偏好查看入口（不做编辑 UI 也可）。 | `src-tauri/crates/core/src/manifest.rs:50`、`src-tauri/src/plugin.rs:118`、`plugin-runtime/src/api.js:246` | core 单测覆盖 required 缺失报错、default 生效、非法 type 拒绝；运行时单测断言注入值可读 | 4–5 h |
| C5 ✅ | **动作与导航栈的运行时单测**：`Action.Push`/`pop`/`Action.CopyToClipboard`/`OpenInBrowser`/`showToast`/`showHUD` 目前只有 selftest 的一条链路覆盖。补 `plugin-runtime/test/actions.test.mjs`，含 push 后 `navigationDepth` 变化、pop 到根、动作句柄 ID 稳定性。 | `plugin-runtime/src/api.js:144`、`plugin-runtime/test/smoke.mjs` 参考 | `node --test plugin-runtime/test/*.test.mjs` 全绿，且不启动任何窗口 | 2–3 h |
| C6 | **插件安装 / 启用 / 卸载（本地，不联网）**：现状只扫描 `FLICKDASH_PLUGIN_DIR` 或数据目录下 `plugins`，无启用开关、无版本与卸载。补 core 的「本地目录/本地压缩包 → 校验 manifest → 落到数据目录 → 写启用状态」流程，命令 ID 保持稳定，禁用时不进索引也不启子进程。 | `src-tauri/src/state.rs:357`、新增 `src-tauri/crates/core/src/registry.rs`、`store.rs` 新表（配合 A5 的迁移测试） | core 单测：非法 manifest 拒绝、重名冲突、禁用后 `search` 不含该命令、卸载后存储与索引清理；selftest 扩展一条安装→启用→执行→卸载链路 | 6–8 h |
| C7 | **插件兼容测试表脚本化**：把「插件 / 命令 / 平台 / 版本 → 能加载 / 能渲染 / 完成主流程 / 部分可用 / 失败 / 平台不支持」做成可重跑的夹具测试，输出 JSON 与 Markdown 片段，供回填 STATUS 第 7 节。夹具全部自写（不下载真实商店插件）。 | 新增 `scripts/plugin-compat.mjs`、`plugin-runtime/test/fixtures/` | `node scripts/plugin-compat.mjs` 退出码 0 并生成表格；覆盖 no-view / view / menu-bar / 平台声明为 Windows-only 四种情形 | 3–4 h |
| C8 | **运行时消息边界的健壮性测试**：`host.rs` 已有超长行丢弃与非法类型拒绝，补「会话 ID 乱序」「generation 过期」「子进程崩溃后重启」「超时回收」的确定性单测（用假 runtime 脚本，不依赖真实插件）。 | `src-tauri/crates/core/src/host.rs:309`、`src-tauri/crates/core/src/host.rs:540` | `cargo test -p flickdash-core host::` 全绿，且 node 不可用时优雅跳过（保持现有写法） | 2–3 h |

## D. 前端质量（纯机器，不启 GUI）

| # | 任务 | 主要文件 | 机器验收 | 估时 |
| --- | --- | --- | --- | --- |
| D1 | **给 `pluginTree.ts` 补单测**（目前完全没有）：`collectItems`、`activeScreen`、`navigationDepth`、`rootComponent`、`actionsOf`、`primaryAction`、`searchHandler`、`filtersLocally`、`matchesFilter`、`handlerOf`。 | 新增 `src/pluginTree.test.mjs` | `npm test` 从 21 项增加且全绿 | 1–1.5 h |
| D2 ✅ | **从 `useLauncher.ts`（727 行）抽出纯逻辑并测**：激活守卫、就绪探测判定、toast 队列、图标请求去重、显示编号去重（`shown_generation` 与事件双路径）。视图与控制边界保持不变。 | `src/hooks/useLauncher.ts:125`、新增 `src/ready.ts`、`src/toasts.ts`、对应 `*.test.mjs` | 新增单测覆盖「事件先到 / 补查先到 / 同一编号重复」「toast 上限与超时」；`npm test` + `typecheck` 绿 | 3–4 h |
| D3 | **拆分 `SettingsView.tsx`（770 行）**为六个页面子组件（通用 / 快捷键 / 别名 / 链接 / 历史 / 关于）+ 共用表单控件，属性与回调驱动，不改行为。 | `src/components/SettingsView.tsx:1`、新增 `src/components/settings/*.tsx` | `npm run typecheck`、`npm run build`、`npm test` 全绿；`settings.test.mjs` 不需要改断言 | 2–3 h |
| D4 | **颜色对比度自动检查**：读取 `styles.css` 的 CSS 变量，校验浅色/深色 × 玻璃/实色下正文、次要文字、选中行、警告色的 WCAG AA 对比度，作为测试跑。 | 新增 `scripts/contrast-check.mjs`、`src/styles.css:17` | `node scripts/contrast-check.mjs` 退出码 0，并接入 `npm test` 或 CI | 1.5–2 h |
| D5 | **键盘与输入法判定的边界补测**：`keyboard.ts` 已有测试，补 `keyCode 229`、组合中按 Enter/Esc、`nextIndex` 空列表与越界、按住方向键重复。 | `src/keyboard.ts:17`、`src/keyboard.test.mjs` | `npm test` 绿 | 0.5–1 h |
| D6 | **高亮位置与折叠文本的一致性**：`Highlighted.tsx` 直接用 `positions` 索引原文，而 core 的 positions 基于「折叠后」的字符序列（全角→半角、去分隔符），长文本被 `MAX_TEXT=256` 截断时也可能错位。核对并把映射统一到 core 输出（或在前端做安全钳制），补回归测试。 | `src/components/Highlighted.tsx:6`、`src-tauri/crates/core/src/fuzzy.rs:91`、`src-tauri/crates/core/src/index.rs:157` | core 单测：全角查询、含分隔符标题、超 256 字符标题的 positions 均落在原文范围内；前端单测断言不越界 | 2–3 h |

## E. 工程化 / CI / 交付物

| # | 任务 | 主要文件 | 机器验收 | 估时 |
| --- | --- | --- | --- | --- |
| E1 | **CI 触发器补 `push: branches: [main]`**。现状只有 `pull_request` 与 `workflow_dispatch`，主干提交不跑 CI（这也是「远端 CI 最新成功仍是旧工作流」的原因之一）。 | `.github/workflows/ci.yml:3` | 本地 YAML 解析通过；远端生效需推送后才能确认（记为待验，不擅自推送） | 0.2 h |
| E2 | **CI 补齐机器可跑的检查步骤**：`bash scripts/latency-run.sh --self-test`（不显示窗口）、`cargo test --release` 的性能预算断言、`plugin-runtime` 单测（C1/C2/C5 落地后）、`scripts/contrast-check.mjs`（D4）、Windows 目标的 `--all-targets` clippy、`residency-run.sh` 的 1 分钟短采样。 | `.github/workflows/ci.yml:9` | 每步在本地先跑通并记录退出码；YAML 解析通过 | 1.5–2 h |
| E3 | **rustfmt 落地**：本机 `cargo fmt` 不可用（无 `cargo-fmt`），但 `/opt/homebrew/bin/rustfmt` 可用，代码目前未按 rustfmt 格式化。用 `rustfmt --edition 2021` 逐文件跑一遍（明确文件列表，不用通配符删除/批量改写脚本），再全量复跑测试；CI 加 `rustfmt --check`。 | 全部 `*.rs` | `rustfmt --check --edition 2021 <files>` 无 diff；`cargo test --workspace` 与 clippy 全绿；单独一次「仅格式化」改动，便于 review | 1–1.5 h |
| E4 | **应用图标真做**：`icon.icns` 仍是脚本生成的占位图（与列表里的应用图标无关）。扩展 `make-icon.mjs` 产出多尺寸 PNG，用 `iconutil` 生成 icns、写 ico 与 Windows Store 尺寸，记录体积前后差。 | `scripts/make-icon.mjs:1`、`src-tauri/icons/`、`src-tauri/tauri.conf.json:36` | 重新 `npm run app:build` 后 DMG ≤15 MB 且体积变化记录在案；`file` 校验 icns/ico 头 | 2–3 h |
| E5 | **性能与体积自动报告**：新增 `scripts/perf-report.sh`，一次性汇总 Release 构建体积（App/DMG/可执行文件/runtime.cjs）、1 万条匹配中位与 P95、空查询、`--self-test` 结果，输出可直接粘进 STATUS 的 Markdown 表格。 | 新增 `scripts/perf-report.sh`、参考 `scripts/latency-run.sh` | 脚本退出码 0 且**不显示任何窗口**（只跑 release 单测与 `du`/`stat`） | 1.5–2 h |
| E6 ◐ | **托盘图标（代码 + 编译 + 单测，默认关闭）**：STATUS 记录「托盘图标仍没有」。加 `tray-icon` feature、菜单模型纯函数（显示/隐藏、重新扫描、打开设置、退出）、设置项默认关闭；**本轮不实际启用**，避免菜单栏出现新图标。 | `src-tauri/Cargo.toml:23`、新增 `src-tauri/src/tray.rs`、`src-tauri/src/lib.rs:429` | 菜单模型纯函数单测；`cargo clippy --workspace --all-targets -D warnings`；实机行为记为待验 | 2–3 h |
| E7 | **文档同步**：把本轮新增的设置键、Tauri 命令、插件安装流程、Windows 状态写进 `README.md`、`STATUS.md`、`ACCEPTANCE.md`；每项明确「代码完成 / 构建通过 / 实机待验」。 | `README.md:1`、`docs/STATUS.md:249`、`docs/ACCEPTANCE.md:27` | 文档与实际命令、键名逐条核对（可用脚本比对 `invoke` 名称与 `generate_handler` 列表） | 1–1.5 h |
| E8 | **IPC 面一致性检查脚本**：自动比对 `src/ipc.ts` 里的 `invoke("…")` 名称、`src-tauri/src/lib.rs` 的 `generate_handler!` 注册列表、`src/types.ts` 的类型，防止三者漂移。 | 新增 `scripts/check-ipc.mjs`、`src/ipc.ts:18`、`src-tauri/src/lib.rs:429` | `node scripts/check-ipc.mjs` 退出码 0，故意删一个命令能报错 | 1 h |

## F. M2 前置（纯 core，可选，不接系统能力）

| # | 任务 | 主要文件 | 机器验收 | 估时 |
| --- | --- | --- | --- | --- |
| F1 ✅(core) | **剪贴板历史 core 模型**：条目去重（按内容哈希）、上限与淘汰、置顶、按类型（文本/图片占位）、时间戳。只跑 `FLICKDASH_CLIPBOARD=memory`，不读真实剪贴板。 | 新增 `src-tauri/crates/core/src/clipboard.rs`、`store.rs` 新表 | core 单测：去重、上限淘汰、置顶不被淘汰、序列化往返 | 3–4 h |
| F2 ✅(core) | **文本片段（snippets）core 模型**：片段 CRUD、关键词触发、占位符展开（日期、剪贴板、光标位置）、动态值求值器为纯函数。 | 新增 `src-tauri/crates/core/src/snippet.rs` | 单测覆盖占位符展开、嵌套与未知占位符、光标标记位置正确 | 3–4 h |
| F3 ✅(core) | **文件搜索 core**：作用域枚举（接受注入的目录列表，不真扫用户目录）、排序、路径显示裁剪、1 万条级性能断言（合成数据）。 | 新增 `src-tauri/crates/core/src/files.rs`、参考 `src-tauri/crates/core/src/index.rs:111` | 单测 + Release 性能用例（P95 预算写进断言，参照现有 `search_latency_over_ten_thousand_entries`） | 4–5 h |
| F4 ✅(core) | **窗口管理命令模型（仅建模）**：把「左半屏 / 右半屏 / 最大化 / 居中」等做成 core 的命令与几何计算纯函数，平台层实现留待有 Windows 环境时补。 | 新增 `src-tauri/crates/core/src/window_layout.rs` | 单测覆盖各种屏幕尺寸与 DPI 下的几何结果、多显示器选择规则 | 2–3 h |

## 今晚优先级（以此处为准）

## 2026-12-21 夜批次后续结果

F1–F4 安全接线、C6 本地安装管理、C1–C4 最小兼容、D6、D3、E2、E3、E7 已完成本地集成。第 0 节当前基线为 app 45、core 251、platform 76、前端 130、运行时 45。构建使用独立 `--outDir` 保留原 `dist`。详细限制和实测见 STATUS 首条及 ACCEPTANCE 首节。C7/C8、E4、远端 CI、安装包和所有实机项仍待验。下方为历史记录。

## 2026-12-21 夜批次结果（以本清单为准的 P0–P2）

| 级别 | 项 | 结果 |
| --- | --- | --- |
| P0 | B6 应用重扫图标缓存失效 | 完成：Rust 代际 + 在途唤醒重试 + 前端图标纪元，app 单测 3 项、前端用例覆盖旧纪元不落地 |
| P0 | D2 快速连续搜索/迟到结果/隐藏再呼出/误执行保护 | 完成：抽出 searchGuards/toasts/ready 纯模块，修复 8 类缺陷，新增前端用例 39 项 |
| P0 | 通用拼音（B5 扩展） | 完成：GB2312 6763 字表（Unihan 派生，已登记 THIRD_PARTY），多音字前 3 读音，51 精调名不回退，10k P95 10.7 ms |
| P0 | 排序 / A2 白名单 / D4 对比度回归 | 保持通过；白名单新增 tray.enabled |
| P1 | 插件动作面板 + 键盘导航 | 完成（代码+单测+SSR 冒烟）：pluginActions 状态机 28 用例、PluginView ⌘K 接线 App.tsx；真实焦点行为待实机 |
| P1 | B2/B3 Windows 图标、.lnk、焦点 | 代码完成 + macOS 纯逻辑单测 56 项 + Windows 目标 clippy；FFI 全部实机待验 |
| P1 | E6 托盘（默认关闭） | 代码 + 模型单测完成；feature 未编译进默认构建，实机待验 |
| P2 | F1–F4 core 模型 | 完成：93 项单测、schema v3 迁移回归、文件搜索 10k P95 10.6 ms；app 层/前端接线留待下轮 |
| P1 | C5 运行时动作/导航单测 | 完成：40 用例，修复跨会话误伤、stop 空树、非活动屏可派发 3 处真实缺陷 |

未完成/剩余：C3 的 Form/Grid 渲染其余部分、C1/C2/C4/C6/C7/C8、D3/D6、E2/E3/E4/E7 完整落地、F1–F4 的 app 层与前端接入、Windows 实机全部项、真实热键与输入法人工验收。

以上为规划预算。下一轮优先 B6 重扫后图标失效、D2 快速呼出与过期结果、C5 动作导航。推迟全量格式化、托盘及 M2。以下为历史顺序。

## 首批原计划

1. A1（安全缺口，影响面最大）→ A2 → A4 → A5 → A3
2. D1 → D5 → E8 → E1（都是短平快，先把测试面补齐）
3. B4 → B1 → B6（平台层可单测部分）
4. C5 → C8 → C7（运行时测试与兼容夹具）
5. E3 → E5 → E2（格式化与自动化报告，放在功能改动之后，避免大 diff 混淆）
6. 时间富余再挑 C1/C2、B5、D2/D3、F 组

## 明确不在本轮（需要人工或实机）

- 真实物理热键按压与真实口径 P95、跨应用呼出、输入法真实选词、Esc 还原到原应用、热键冲突与保存失败恢复的界面级验收。
- Windows 实机交互、NSIS/MSI 安装包产物、Acrylic 材质目视对照。
- 面板可见时 RSS、连续搜索、拖动/滚动/候选窗的动态观感录证。
- 真实 Raycast 商店插件的下载与验收（需要用户提供名单并审许可）。
- 任何会在 DELL 主屏显示窗口或抢焦点的操作；GUI 实测继续遵守 [BUILTIN_PREVIEW.md](BUILTIN_PREVIEW.md) 与 `scripts/display-guard.sh`。
