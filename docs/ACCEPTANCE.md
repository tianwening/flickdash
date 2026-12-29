# Flickdash 验收对照（M0 / M1）

当前双端验收矩阵见 [STATUS.md](STATUS.md#2026-12-29--双端验收第二批与设置窗口复验)。本页下方为此前各批次的历史记录。

M0/M1 架构复核见 [阶段审查](ARCHITECTURE_REVIEW.md)。以下功能的正常流程通过不代表失败恢复、并发或完整生命周期已验收。

环境：macOS 27.3（26C62）arm64 / Tauri 2.13.1 / React 19.3 / Rust 1.100.1。Windows 无实机。交叉目标检查使用 rustup 工具链，格式化使用 Homebrew rustfmt。

## 2026-12-28 验收 · Windows Job 容器、商店索引/签名收口、macOS 自动化复验

本节优先于下方历史记录。所有自动化验证均使用合成夹具与隔离目录；未实测项一律标为真机待验。

| 项目 | 代码 | 自动测试 | 真机 |
| --- | --- | --- | --- |
| Windows 插件运行时 Job Object 容器 | 完成 | 通过。`windows_sandbox.rs`（`KILL_ON_JOB_CLOSE`、`ACTIVE_PROCESS=1`、1 GiB 内存上限）、`sandbox.rs` 纯逻辑 `JobLimits`/`runtime_containment`、`host.rs` `HostConfig::containment` 与 `error.plugin.sandbox_unavailable`；core host 新增 2 项、platform 217 项；`flickdash-platform` Windows 目标 clippy 通过 | 待验（Windows-only `windows_job_containment_tracks_and_terminates_the_child`、真机 Node 在 Job 内运行、整仓 Windows 目标编译） |
| 商店索引发布、生产密钥与 Ed25519 签名 | 完成 | 通过。默认 URL 对齐 `main/dist/registry.json`；客户端内置生产公钥（私钥仅本机 Keychain）并默认强制签名；扩展仓库 `main = 4013a83` 已发布签名 `dist/registry.json` 与原生合约 `hello-flickdash-0.1.0.zip`，内置自包含签名器、纯内存轮换演练、审核/发布/回滚流程和手动签名发布工作流；当前 Keychain 私钥重签结果与已发布字节一致，扩展自测 5/5，扩展 CI `52282283298` / `52282852236` 通过；`store_interop` 3/3、CLI 10/10 | 待验（双端真机安装/更新/回滚、未签名/篡改索引的界面拒绝、真实密钥替换、配置 GitHub secret 后实跑签名发布） |
| macOS 自动化全量复验 | — | 通过。`cargo test --workspace` 924 项、workspace 与 Windows 目标 clippy 0 警告、`npm run check:all`（前端 557、i18n 1888 键、IPC 162、SDK 10、CLI 10）、`npm run build`、runtime 111/111、plugin-compat 11 entries、raycast-import-e2e 21/21、verify-windows-parity 72 passed / 1 warned、隔离 `HOME` 的隐藏自检 `SELFTEST OK`（exit 0，Seatbelt 插件链路真实跑通），无残留进程 | 待验（物理热键与 P95、输入法、Esc 还原焦点、热键冲突、Tauri Dev 窗体目视、真实 Keychain/粘贴/选区/OAuth/DeepL/GitHub） |
| Release 性能基线（无窗口） | — | 通过。`scripts/perf-report.sh --skip-build`：索引 1 万条 P95 4.58 ms、文件 1 万条 P95 2.55 ms（预算 ≤20 ms）、空查询 P95 2.08 ms；`latency-run.sh --self-test` 通过；本轮无 DMG，体积待验 | 待验（真实物理热键到可输入 P95、可见窗口交互、安装包体积） |
| Windows 真机验收 | — | — | 待验（当前 `192.168.1.0/24` 扫描未见可达 Windows 主机；构建产物、WebView2、热键与输入、窗口/多屏 DPI、剪贴板/凭证、Job Object、商店签名链路均待验；清单见 `docs/WINDOWS_CHECKLIST.md`） |

本轮未显示主面板、未抢焦点；GUI 项需用户在场时验收。Windows 无实机，全部 Windows 真机项保持待验。

## 2026-12-24 第二十三批验收 · 几何原语收口、偏好 manifest 独立 IPC、对比度审计面扩展

本节优先于下方历史记录。所有自动化验证均使用合成夹具与隔离目录；未实测项一律标为真机待验。

| 项目 | 代码 | 自动测试 | 真机 |
| --- | --- | --- | --- |
| 共享几何 crate `flickdash-geom` | 完成 | 通过。新增零第三方依赖、零 C 依赖的 `src-tauri/crates/geom`，提供 `RectBounds` / `clamp_i32` / `clamp_rect_origin` / `scale_round_i32` 等原语（10/10） | 不适用（纯计算） |
| `window_ops` / `window_layout` 几何收口 | 完成 | 通过。两 crate 共同依赖 `flickdash-geom`，重复的钳制 / DPI 取整 / 矩形判定改为统一原语；公开类型与序列化契约不变，`flickdash-platform` 149/149、`flickdash-core` 424/424 | 待验（真实多屏 DPI 与窗口移动） |
| 偏好 manifest 独立 IPC | 完成 | 通过。新增命令 `plugin_preferences_manifest`，稳定错误码 `error.plugin.not_found` / `error.plugin.manifest_invalid`；`PluginPreferences` 改为经 IPC 自取 manifest；`check:ipc` 76/76，`npm test` 321/321 | 待验（两端 GUI 真实扩展偏好读写） |
| 对比度审计面扩展 | 完成 | 通过。graded 色对 310 → 550，Tailwind utilities 60 → 270，新增 `hover-elevated` / `hover-selected` / `soft-sunken` / `overlay` 表面并支持逐层 alpha；`.kind-calculator` 改 `text-emerald-800`、`.kind-link` 深色改 `dark:text-blue-300` 后 0 below AA，D4 77/77 不退化 | 待验（Acrylic 材质与真实壁纸上的目视对照） |
| 跨平台回归与 Windows 自检 | 完成 | 通过。`launchCommand` 双夹具 3/3、隐私与文件页直接渲染 3/3、OAuth PKCE 离线伪授权夹具 5/5、Windows 原生用例 26 项（仅 Windows 编译）、`verify-windows-parity` 76 passed / 0 failed | 待验（Windows 原生探针需 `workflow_dispatch`） |
| 统一自动验收 | 完成 | 通过。`typecheck`、`build`（`index-x98yl2oy.js` 567.82 kB / gzip 169.00 kB）、`check:i18n`（809 keys）、`check:ipc`（76/76）、`check:contrast`（550 graded + 270 Tailwind）、`npm test` 321/321、runtime 100/100、`plugin-compat` 11 entries / 0 unexpected failures / 0 残留子进程、`geom` 10/10、`platform` 149/149、`core` 424 + 7 + 5、app `--lib` 89/89、双目标 Clippy 零警告 | 待验（Windows 真机与全部实机项） |

## 2026-12-24 第十五批验收 · Windows 平台层补齐、插件宿主能力、主搜索片段触发与开机自启

本节优先于下方历史记录。所有自动化验证均使用合成夹具与隔离目录；未实测项一律标为真机待验。

| 项目 | 代码 | 自动测试 | 真机 |
| --- | --- | --- | --- |
| Windows 平台层补齐（locale / 剪贴板 / Credential Manager） | 完成 | 通过。`locale.rs` 修复 `windows` 0.101 编译；`windows_clipboard.rs` 与 `windows_keyring.rs` 纯逻辑抽离并在 macOS 侧补齐单测（10 项）；`flickdash-platform` 118/118，Windows 目标 Clippy 零警告 | 待验（Windows 剪贴板、Credential Manager、`.lnk`） |
| 选区读取（`getSelectedText` / `getSelectedFinderItems`） | 完成 | 通过。`crates/platform/src/selection.rs` macOS 走辅助功能，其他平台返回 `error.selection.unsupported`；`flickdash-platform` 118/118 | 待验（macOS 辅助功能权限下实机读取） |
| 浏览器标签通信（`getFrontmostBrowserTab` / `BrowserExtension.getTabs`） | 完成 | 通过。打通 `browser-extension/background.js`、`src-tauri/src/browser_tabs.rs`、`src-tauri/src/plugin.rs`、`plugin-runtime/src/api.js`；运行时单测 89/89 | 待验（真实浏览器扩展加载与通信） |
| `WindowManagement` 最小可用实现 | 完成 | 通过。接通 `getWindowsOnActiveDesktop`、`getActiveWindow`、`setWindowBounds`，已同步 `docs/TINYCAST_COMPATIBILITY.md` | 待验（macOS AX / Windows 实机窗口移动） |
| 主搜索框直接触发文本片段 | 完成 | 通过。新增 `src/snippetSearch.ts`（按关键词/名称匹配，正文不参与）与 `src/snippetSearch.test.mjs`（13/13），回车走 `snippetExpand` | 待验（两端 GUI 实机交互） |
| `PluginView` 表单与安全防护 | 完成 | 通过。抽出 `formSubmission()`、补齐未知字段/不支持视图占位与 `PasswordField` 防护；`src/pluginViewForm.test.mjs`（9/9） | 待验（两端 GUI 实机交互） |
| 开机自启（macOS LaunchAgents / Windows `Run`） | 完成 | 通过。`crates/platform/src/autostart.rs`、`src-tauri/src/autostart.rs`、`autostart_status` / `autostart_set`、`GeneralPage.tsx` 与双语词典已接线；`agent_plist_contents` 等 5/5 通过 | 待验（macOS LaunchAgent 实际加载 / Windows `Run` 键） |
| 统一自动验收 | 完成 | 通过。`typecheck`、`build`（`index-Cv0PNJce.js` 565.99 kB）、`check:i18n`（807 keys）、`check:ipc`（75/75）、`flickdash-platform` 118/118、`flickdash-core` 422/422、`flickdash --lib` 85 passed / 1 已知沙箱回环限制、双端 Clippy 零警告 | 待验（`check:contrast` 存在 Tailwind 迁移后旧选择器 `.button.primary` 待修） |

## 2026-12-23 第四批补充验收 · Fake OAuth Server / 跨扩展 `launchCommand` 回归

| 项目 | 代码 | macOS 本地自动验收 | Windows |
| --- | --- | --- | --- |
| Fake Loopback OAuth Server | 完成 | 通过。`src-tauri/src/test_support.rs` 非阻塞回环服务器 + `oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server`（`oauth_host` 3/3） | 真实授权服务器往返待验 |
| 跨会话 `hostCall` 隔离（`AsyncLocalStorage`） | 完成 | 通过。修复并发 `launchCommand` 时 `currentSessionId` 被覆盖导致的超时；`runtime.cjs` 456.5 kB；`compat.test.mjs` 25/25 | 真机待验 |
| 跨扩展 `launchCommand` 回归 | 完成 | 通过。隔离自检同时安装 `hello-world` 与 `other-world`，确认 `cross extension launch verified`、`same extension launch refused`、`SELFTEST OK`（退出码 0） | 真机待验 |
| 统一验收 | 完成 | 通过。Rust 工作区串行 **554 passed, 0 failed**（app 68、core 396、fuzz 6、platform 84）、`typecheck`、`plugin-compat.mjs`（9 entries, `unexpectedFailures=0`, `activeChildCount=0`）、`git diff --check` | 真机待验 |

## 2026-12-23 第四批验收 · R1–R5（凭证库/密码偏好、OAuth 宿主、宿主查询 API、剪贴板隐私与目录授权、混沌压测、E4 图标）+ 共享文件接线

本节优先于下方历史记录。全部使用合成夹具与隔离目录，无联网、无显示窗口、无抢焦点、未监听真实剪贴板、未扫描用户目录、未读写本机 Keychain。

| 项目 | 代码 | macOS 本地自动验收 | Windows |
| --- | --- | --- | --- |
| R1 · 凭证库与密码偏好 | 完成 | 通过。`platform::keyring` 双端薄适配（默认内存后端，OS 后端报 `NotSupported`，绝不触碰 Keychain）+ `src-tauri/src/secret_backend.rs` 桥接 `core::secrets::SecretStore`；设置页只见布尔值、SQLite 无明文、卸载联动擦除；`preferences` 4 项 + `secret_backend` 1 项 | 平台层目标 Clippy 通过，真机 Keychain 待验 |
| R1 · OAuth 宿主 | 完成 | 通过。`OAuthHost` 走 `core::oauth` 状态机：授权请求 → 回调 → 令牌存取 → 撤销清理；`oauth_host` 2 项 + 自检 `preferences secret isolation and OAuthHost state machine verified` | 真实授权服务器往返待验 |
| R2 · `@raycast/utils` 与宿主查询 API | 完成 | 通过。运行时 shim 接入 `require("@raycast/utils")`；`api.js` 补齐 `OAuth.PKCEClient` 与 5 项宿主查询；运行时 83/83（新增 `host-api.test.mjs`）；C7 报告 9 entries、0 非预期失败、0 残留子进程 | 真机待验 |
| R3 · 剪贴板隐私与目录授权 | 完成 | 通过。`tools.rs` 接入隐私策略与授权目录增量合并（全程内存/合成目录）；9 个隐私与目录命令注册并被前端调用；前端 9 项纯逻辑回归 | 真实系统剪贴板与真实目录索引待验 |
| R3 · 平台窗口几何薄适配 | 完成 | 通过。`window_ops.rs` 默认门控关闭、只算不移动；4 项几何与参数校验单测 | Windows 目标 Clippy 通过，真机窗口移动待验 |
| R4 · 混沌压测 | 完成 | 通过。新增 `fuzz_and_chaos.rs` 6 项：协议畸形/截断/超长、树深嵌套与节点洪泛、能力与打开目标绕过载荷、恶意 JSON 与超长字段、归档炸弹与路径穿越、50 路并发 `HostResult` 隔离与取消 | 无平台差异 |
| R4 · 隐藏自检升级 | 完成 | 通过。隔离目录自检新增密码偏好隔离与 OAuth 状态机验证，并新增 `host capabilities verified: apps=129 front=… builtin=refused token=… cleared=true`（真实运行时 → 宿主链路） | 真机待验 |
| R5 · E4 原创多尺寸图标 | 完成 | 通过。32/64/128/256/512 PNG（均带透明通道）、`icon.icns` 544,739 B、`icon.ico` 45,832 B（6 档 32-bit RGBA） | Windows 图标实机待验 |
| R5 · Release 体积与性能 | 完成 | 通过。DMG 2.5 MB、`Flickdash.app` 4.5 MB、可执行文件 4.0 MB、运行时 456.3 kB，均 ≤15 MB；Release core 396 项，10k P95 全部 ≤20 ms | Windows 安装包待验 |
| 主控收口与统一验收 | 完成 | 通过。Rust 串行 553 项（app 67、core 396、fuzz 6、platform 84）、Release core 396 项、前端 250 项、运行时 83 项、IPC 56/56、对比度 310/310、双端 Clippy、rustfmt、隔离构建、`git diff --check`、隔离自检 `SELFTEST OK` | 平台层目标 Clippy 通过，真机待验 |

失败与复验：见 [STATUS.md 首条迭代记录](STATUS.md) 的「失败与复测」。其中隐藏自检首轮「保存失败」的根因是上一轮验收运行的是 `cargo test` 之前的旧二进制，已改为真实安装假扩展后复测通过。

待验：两端 GUI 与新增「隐私与文件」设置页实机交互、真实物理热键与输入法、焦点还原、真实系统剪贴板与跨应用粘贴、授权目录真实索引、真实系统 Keychain、Windows 真机与安装包、真实 Raycast 导出与 `.rayconfig` 解密、OAuth 真实往返、`launchCommand` 跨扩展真实调度。本轮无新增第三方依赖。

## 2026-12-22 第二批验收 · P0（C8/C7/C6/生命周期）+ P1（偏好/片段/布局预览）

本节优先于下方历史记录。全部使用合成夹具与隔离目录（`src-tauri/target/handoff.zRwBNcOl/`），无联网、无显示窗口、无抢焦点、未监听真实剪贴板或扫描用户目录。

| 项目 | 代码 | macOS 本地自动验收 | Windows |
| --- | --- | --- | --- |
| P0 · C8 运行时异常恢复 | 完成 | 通过。`host` 14/14（含代际隔离、错序会话、crash/EOF 自动重启、超时回收、关闭回收与 PID 退出校验）；修复 7 处真实缺陷 | 非 Unix PID 退出校验待验 |
| P0 · C7 插件兼容报告脚本 | 完成 | 通过。`scripts/plugin-compat.mjs` 输出 JSON/MD 报告至 `src-tauri/target/handoff.zRwBNcOl/plugin-compat/`，`ok: 3, partial: 1, unsupported: 1, failed: 0, activeChildCount=0`；非预期失败探测退出 1 | 模拟平台标记已验证，真机待验 |
| P0 · C6 注册表边界回归 | 完成 | 通过。`registry` 18/18（路径越界、软硬链接、重复/冲突条目、字节/数量/深度上限、失败回滚、重装与归档隔离）；修复 `tar -tvf` 与硬链接等 4 处缺陷 | 目录硬链接与 `tar.exe -tvf` 待验 |
| P0 · 生命周期联调 | 完成 | 通过。隐藏自检 `SELFTEST OK`（退出 0、无残留运行时），覆盖运行中禁用/卸载清理 `active_session`、旧命令拒绝、重扫一致性与重启用恢复 | 待验 |
| P1 · 插件偏好表单 | 完成 | 通过。前端 7/7 + app `preferences` 3/3；密码字段拒绝明文存储、扩展隔离、保存失败保留输入与重启读取已覆盖 | 待验 |
| P1 · 文本片段独立入口 | 完成 | 通过。前端 9/9；搜索、Unicode 光标预览、键盘导航与禁用剪贴板守卫已覆盖，并已接入主面板子视图 | 待验 |
| P1 · 窗口布局预览 | 完成 | 通过。前端 7/7；仅 `FLICKDASH_WINDOW_LAYOUT=preview` 开启模拟预览，含跨屏 DPI 与快捷键冲突检测，未注册热键或移动窗口 | 待验 |
| 统一验收 | 完成 | 通过。Rust 串行 466 项、Release core 331 项（空闲复测全部 ≤20 ms）、前端 237 项（空闲复测 ≤20 ms）、运行时 70 项、IPC 46/46、对比度 310/310、双端 Clippy、rustfmt、隔离构建、`git diff --check` | 平台层目标 Clippy 通过，真机待验 |

## 2026-12-21 第一批验收 · 剪贴板历史 / 文件搜索 / Raycast 插件兼容 / Raycast 数据导入

本节优先于下方历史记录。全部用合成数据与隔离目录，未监听真实剪贴板、未扫描用户目录、未联网、未显示窗口、未抢焦点、未启用托盘。

| 项目 | 代码 | macOS 本地自动验收 | Windows |
| --- | --- | --- | --- |
| P0-1 剪贴板历史 | 完成 | 通过。13 项前端回归 + 隐藏自检「clipboard 0 entries」。筛选、置顶保留、去重、空状态、关闭后清空查询均覆盖，Enter 恢复到内存剪贴板 | 待验 |
| P0-2 文件搜索 | 完成 | 通过。18 项前端回归 + 隐藏自检文件清单注入。名称/类型/路径副标题、无清单提示、空结果、同名文件、非法子项、旧结果丢弃均覆盖；万条 P95 9.7 ms ≤20 ms | 待验 |
| P0-3 Raycast 插件兼容 | 完成（最小兼容范围） | 通过。运行时 70 项（兼容 25、动作 40、表单 5）+ 前端树回归 33 项 + 隐藏自检「view 会话渲染 → 动作回传 → 剪贴板写入 → Toast → no-view → 存储 → 卸载」。未校验 HTML、脚本与外部资源不加载 | 待验；真实商店插件未测 |
| P0-4 Raycast 数据导入 | 完成（不含 `.rayconfig` 解密） | 通过。core 64 项 + app 7 项 + 前端 26 项 + 夹具脚本 19/19。预览、确认、冲突策略（跳过/覆盖/保留）、取消与回滚均覆盖；隐藏自检「10 previewed, 5 created」。`.rayconfig` 加密包即使口令正确也拒绝解密 | 待验 |
| 主控接线与统一验收 | 完成 | 通过。子视图模式切换、旧结果丢弃、Esc 返回后恢复选择；Rust 工作区 448 项、Release core 315 项、前端 214 项、运行时 70 项、IPC 46/46、对比度 310/310、类型检查、隔离构建、Clippy（含 Windows 目标平台层）、rustfmt、延迟自检、`git diff --check` 全部通过 | 平台层目标 Clippy 通过，真机待验 |

失败与复验：`rustfmt --check` 首轮在主控新增的 `src-tauri/src/import.rs`、`src-tauri/src/selftest.rs`、`src-tauri/src/lib.rs`、`src-tauri/crates/core/src/raycast_import.rs` 上报格式差异，已格式化后复检通过。运行时兼容测试有一条复选框必填文案断言与 `validation.js` 的刻意设计冲突，已改断言、保留其余全部断言。

待验：两端 GUI、真实物理热键与输入法、焦点还原、真实系统剪贴板与跨应用粘贴、授权目录索引、Windows 真机与安装包、真实 Raycast 导出文件、`.rayconfig` 解密、菜单栏与托盘实机行为、`PluginView.tsx` 的直接渲染测试（前端测试只覆盖纯逻辑，无 TSX 渲染夹具）、C7 兼容报告脚本。本轮无新增第三方依赖。

## 2026-12-21 夜批次后续验收

本节优先于下方历史记录。自动检查使用合成夹具，所有实机交互均待验。

| 项目 | 代码 | macOS 本地自动验收 | Windows |
| --- | --- | --- | --- |
| F1、F2 | 完成 | 通过。内存模式守卫、置顶保留、片段展开、光标和手动记录，隐藏自检退出 0 | 待验 |
| F3、F4 | 完成 | 通过。目录清单注入、非法子项过滤、预览开关和模拟几何，未操作真实文件或窗口 | 待验 |
| C6 | 完成 | 通过。v3→v4、校验、重名、压缩包、禁用过滤、归档，可信样例安装至卸载自检通过 | 系统 tar 及完整流程待验 |
| C1–C3 | 最小实现完成 | 通过。Form 值与提交、Grid、详情槽位、动作回传，文件名和基础文本展示限制见 STATUS | 待验 |
| C4 | 非凭证偏好完成 | 通过。默认、必填、类型、按扩展隔离、拒绝密码、卸载清理及运行时快照 | 待验 |
| D6、D3 | 完成 | 通过。原文位置、越界和设置拆分回归 | 待验 |
| E2、E3、E7 | 完成 | 通过。YAML、本地命令、rustfmt、IPC 43/43、文档核对 | 平台层普通及全目标 Clippy 通过，远端 CI 待验 |

Rust 工作区 372/372，Release core 251/251，前端 130/130，运行时 45/45 与冒烟通过。类型检查、隔离前端构建、运行时构建、对比度及延迟自检通过。Release 万条命令 P95 9.22 ms，文件搜索 11.23 ms。未重新制作安装包。

一分钟隐藏驻留复测使用 Debug 二进制。`residency.pB6Jsjhr/sample.tsv` 的两条 RSS 为启动瞬间 32 KiB 和 30 秒时 111.1 MiB，均无子进程。计数已排除时间戳头行，短采样只验证采集流程，不用于稳态评估。

## 状态图例

- 通过：本机按既定方法实测成功。
- 部分通过：核心路径可用，但其中一个子项因环境限制未完全验证。
- 待验：本机无实测条件（如 Windows 实机、真实物理按键、输入法选词）。
- 失败：实测未通过，且有修复记录。

## 1. M0 验收

| 验收项 | macOS | Windows | 验证方法 |
| --- | --- | --- | --- |
| 两端可构建最小包 | 通过（本机） | 待验 | macOS `npm run app:build` 产出 App+DMG；Windows 平台层源码在仓库内，但本机无 rustup/Windows 目标，未编译 |
| 热键呼出（跨应用） | 部分通过 | 待验 | 测试触发器 30 次可稳定显示；真实物理热键从其他应用按下需人工确认（合成按键无法触发系统全局热键） |
| 呼出后可立即输入 | 通过（测试触发器口径） | 待验 | 就绪测量要求 `document.hasFocus()` 且 `activeElement` 为输入框且非 disabled/readonly/隐藏 |
| 中文输入参与匹配 | 部分通过 | 待验 | 中文文本可输入并匹配；真实输入法组合选词需人工确认 |
| 打开应用并还原焦点 | 通过（打开）/ 部分（焦点还原） | 待验 | 搜索→回车启动应用、面板收起已实测；Esc 还原到「原应用」需人工确认 |
| 可信插件完成一次真实操作 | 通过 | 待验 | 自检：视图渲染、动作回传、剪贴板写入、Toast、no-view、存储持久化 |
| 后台常驻、关闭窗口不退出 | 部分通过 | 待验 | 短时隐藏后存活；100 次连续呼出/收起 100/100 有效（`latency.j9XPzn4t`）；30 分钟隐藏驻留通过（60 样本、无增长、无 Node 子进程）。真实点击关闭窗口与真实热键收起仍待人工确认 |
| 显式退出正常结束 | 通过 | 待验 | 自检 `app.exit(0)` 后 `exit=0` |

## 2. M1 功能验收

2026-12-20 夜补测（优先于下表旧记录）。macOS 合成测试通过常用中文应用标题和本地化关键词拼音搜索、精确命中排序、设置写入限制。51 个名称之外的通用拼音未覆盖。静态对比度 310/310，真实材质和输入法待验。Windows 仅平台层目标 Clippy 通过，本轮未打包。

2026-12-21 夜补测（优先于上表旧记录）：通用拼音已覆盖 GB2312 全部 6763 汉字（全拼+首字母+多音字前 3 读音，51 个精调名保持原输出）；设置白名单新增 `tray.enabled`（默认关闭）。图标缓存具备 rescan 代际失效，前端图标纪元同步。插件动作面板（⌘K/Ctrl+K、↑↓/Enter/Esc、会话与树代际防护）与运行时导航/动作 40 用例通过。`.lnk` 解析、Windows 图标/焦点为 Windows 目标 clippy 编译验证，实机待验。托盘代码默认双关闭（feature 未编译、设置默认 false），未产生菜单栏图标，实机待验。静态对比度 310/310 复测通过。

| 功能 | macOS | Windows | 说明 / 验证方法 |
| --- | --- | --- | --- |
| 设置界面（分组/侧边导航） | 通过 | 待验 | 通用/快捷键/应用别名/快捷链接/搜索历史/关于 六页实测 |
| 匹配灵敏度 | 通过 | 待验 | 设置项持久化，影响 `search` 参数 |
| 自定义快捷键 | 通过 | 待验 | 草稿+应用+恢复默认；核心 `HotkeyRegistry::switch` 先注册新键再释放旧键，失败保留旧键（单测覆盖） |
| 热键冲突后仍可进设置 | 部分通过 | 待验 | 冲突不致命、启动回退默认键、经通知/诊断暴露；真实冲突恢复需人工确认 |
| 应用索引与缓存 | 通过 | 待验 | 后台线程扫描，结束发 `launcher://index-updated`；本机 133 条命令（131 应用 + 2 插件） |
| 中文/中英关键词匹配 | 部分通过 | 待验 | 中文直接匹配可用；系统应用本地化中文名仍取不到（见已知问题） |
| 精确匹配优先、使用频率排序 | 通过 | 待验 | core 单测覆盖排序规则 |
| 应用别名（增改删、冲突、失效提示） | 部分通过 | 待验 | 添加后中文搜索命中。编辑已改为 `alias_apply` 单事务（冲突回滚保留旧项，core 单测覆盖）；界面层的增删改仍需人工确认 |
| 快捷链接（增改删、协议校验、保留别名） | 部分通过 | 待验 | 正常增改删通过。凭证、非法主机与越界端口一律拒绝（`core::link` 单测覆盖）；执行前用同一规则复验，非法目标零次调用系统。界面层保存流程仍需人工确认 |
| 计算器（四则/括号/乘方/取余/优先级） | 通过 | 待验 | 幂等右结合、`-2^2=-4`、输入长度 200、括号深度 32、超大数科学计数；`1+2*3=7` 实测 |
| 搜索历史（去重、排序、上限、单删、清空、开关） | 通过 | 待验 | 上限 200；清空后不把「清空」写回；计算器不记历史；清空后刷新 |
| SQLite 持久化与损坏恢复 | 部分通过 | 待验 | 打开错误已分级：锁定、权限、迁移失败原库不动，只有 `quick_check` 确认损坏才备份恢复（core 单测覆盖三种故障）。真实磁盘故障注入待验 |
| 深浅色/跟随系统、中文界面、平台快捷键符号 | 通过 | 待验 | 浅/深/跟随系统实测；macOS ⌃⌥Space、Windows `Ctrl + Alt + Space` 由 `formatShortcut` 渲染 |

## 3. 安装包体积

| 产物 | 大小 |
| --- | --- |
| `Flickdash.app` | 4.52 MiB（2026-12-21 并发批次最终构建；上一基线 4.45 MiB，增量来自 62 KB 拼音表与 F1–F4 模块） |
| `Flickdash_0.1.0_aarch64.dmg` | 2.50 MiB（2026-12-21 并发批次最终构建；上一基线 2.47 MiB） |
| 可执行文件 | 4,159,344 字节 |
| 插件运行时（随包） | 433,752 字节（424 kB），`Contents/Resources/plugin-runtime/runtime.cjs` 已确认在包内 |

单平台目标 ≤15 MB：**通过**（macOS arm64）。Windows 安装包体积待验。

## 4. 性能

### 4.1 呼出到可输入

测试触发器在主线程回调开始计时，直到收到前端焦点确认。文件轮询、主线程排队和系统热键派发均不在该口径内。真实物理按键未采集。

M1.1 收尾的窗口级实测（Release，内建屏 Space 169，`visible-guard.sh` 判 `visible-on-builtin`，窗口回读 `spaces=169`）：

| 轮次（最终版） | 有效样本 | 中位数 | P95 | max | 原始日志 |
| --- | --- | --- | --- | --- | --- |
| 第 1 轮 | 30/30 | 30.0 ms | 40.6 ms | 48.8 ms | `latency.zEnZZC9v` |
| 第 2 轮 | 30/30 | 27.1 ms | 34.6 ms | 36.5 ms | `latency.uE6F6U69` |
| 第 3 轮 | 30/30 | 29.2 ms | 46.2 ms | 50.1 ms | `latency.OwH12TdN` |
| 100 次连续呼出/收起 | 100/100 | 28.1 ms | 39.8 ms | 53.6 ms | `latency.j9XPzn4t` |

三轮预热均正常上报（87.5 / 88.8 / 82.3 ms）；无超时、无输入未就绪、无作废。**P95 ≤50 ms：通过（测试触发器口径）**。max 偶有单点略超 50 ms（50.1 / 53.6 ms）如实保留；100 次连呼全程约 22.5 秒（含启动与收尾），结束后无 flickdash / `runtime.cjs` 残留进程。

同一 Release 谱系的先行轮次（演进对照）：

| 轮次 | 有效样本 | 中位数 | P95 | max |
| --- | --- | --- | --- | --- |
| 修复激活顺序后、图标加载前 | 30/30 | 22.9 ms | 29.1 ms | 29.9 ms |
| 同上另一轮 | 30/30 | 23.2 ms | 29.2 ms | 33.4 ms |
| 图标 64×64 生效、请求未推迟 | 30/30 | 31.7 ms | 49.5 ms | 52.5 ms |
| 同上另一轮 | 30/30 | 26.7 ms | 37.2 ms | 42.2 ms |
| 图标请求推迟到就绪之后（build 5） | 30/30 | 27.0 ms | 41.6 ms | 43.2 ms |
| build 5 之后两轮 | 作废 | — | — | — |

作废轮是「请求 30 次却记录到 31 或 32 次显示」，脚本按计数规则整轮作废、不发布统计，此处不作样本。

冷启动首呼（在 WebView 尚未就绪时显示）：修复前 0 ms 触发 4/4 无上报；修复后（`shown_generation` 补查询）5/5 上报，73.7–141.4 ms，含 WebView 首次加载，单列、不计入稳态 P95。

M1.1 已重写采样脚本的计数（预热单列、触发前建立基线、按显示编号一一配对、超时与遗漏单列、请求数与收到数不符则整轮作废），并新增 `bash scripts/latency-run.sh --self-test`：用合成日志验证「正常轮 / 收到多余上报的作废轮 / 超时轮 / 输入未就绪轮」四种情形，自检退出码 0。

历史轮次（旧二进制 / 旧口径，仅作诊断）：

| 轮次 | 样本 | 中位数 | P95 | max |
| --- | --- | --- | --- | --- |
| 修复前（旧二进制） | 1/20 有效 | 122.9 | — | 卡死 |
| 修复图标阻塞后（旧就绪口径） | 30/30 | 47.7 | 69.6 | 70.5 |
| focus 事件就绪口径（异常轮） | 31 | 29.1 | 2172.9 | 3065.3 |
| focus 事件就绪口径 | 31 | 26.2 | 32.9 | 46.3 |
| focus 事件就绪口径（终版，另一次） | 32 | 28.1 | 56.4 | 68.0 |

这些旧轮次无法一一对应，不参与本次验收。

### 4.2 1 万条本地匹配

`cargo test --release -p flickdash-core search_latency_over_ten_thousand_entries`：

| 构建 | 中位数 | P95 |
| --- | --- | --- |
| Release（2026-12-21 并发批次，含通用拼音 6763 字表与 F1–F4 新模块） | 8.11 ms | 10.72 ms |
| Release（通用拼音混合 10k 用例） | 8.47 ms | 11.29 ms |
| Release（文件搜索 10k 用例） | 8.14 ms | 10.56 ms |
| Release（M1.1 收尾最终版） | 6.93 ms | 11.71 ms |
| Release（M1.1 重测） | 6.61 ms | 8.16 ms |
| Release（M1.1 另一轮） | 6.98 ms | 11.34 ms |
| Release（架构复核） | 6.98 ms | 12.68 ms |
| Release（第三轮） | 6.9 ms | 10.7 ms |
| Debug | 32.3 ms | 43.3 ms |

目标 P95 ≤20 ms：**通过**（Release），并已写入回归断言（Release ≤20、Debug ≤80）。

空查询路径（10k 条目全量克隆后排序截断）另加回归用例：最终版 Release 中位 3.17 ms、P95 3.65 ms（此前 3.12 / 3.42），**未触发优化**，保持“先测再决定”。

2026-12-21 复测：空查询中位 3.18 ms、P95 3.56 ms，与基线一致；万条主用例 P95 10.72 ms、通用拼音与文件搜索新用例均在 20 ms 预算内，全部**通过**。

## 5. 内存与进程树（通过，受限项见说明）

本轮用 `scripts/residency-run.sh` 对**隐藏实例**采样（`ps -o rss`，不显示窗口）：

| 采样段 | 样本 | 均值 | 峰值 | 末值 | 子进程 |
| --- | --- | --- | --- | --- | --- |
| 30 分钟整段 | 60 | 42.2 MiB | 79.3 MiB | 13.0 MiB | 全程 `children=none` |
| 9.5 分钟 | 20 | 67.4 MiB | 88.6 MiB | 58.0 MiB | 全程 `children=none` |
| 6 分钟 | 13 | 53.6 MiB | 78.9 MiB | 61.2 MiB（稳定后约 61.2 MiB） | 全程 `children=none` |

三段曲线都是启动后回落并保持平稳（30 分钟段：81 MiB → 约 58 MiB → 系统回收空闲页至约 13 MiB），没有持续增长；采样期间没有 Node 子进程，插件仍是按需启动。**30 分钟整段驻留已通过。**

历史异常记录保留：早前采样曾出现 5 秒时约 6.3 GiB、30 秒时约 356 MiB，以及另一个实例 10 GB 的 footprint。两种指标（RSS 与 footprint）不能直接相加，峰值仍作为异常调查项保留，尚无证据证明泄漏，也未排除真实峰值。

已确认（可信）：插件未启用时不启动 Node 子进程——隐藏与面板显示期间 `runtime.cjs` 进程数为 0。

## 6. M1.1 验收（架构整理 · 性能 · UI 解耦 · 毛玻璃）

三个级别分开登记：**代码完成**＝实现与回归用例已在仓库内；**构建通过**＝本机真实构建/测试通过；**实机通过**＝在本机看到或量到的运行结果。

| M1.1 项 | 代码完成 | macOS 构建通过 | macOS 实机通过 | Windows 构建通过 | Windows 实机通过 |
| --- | --- | --- | --- | --- | --- |
| SQLite 打开错误分级（锁定 / 权限 / 迁移失败 / 损坏） | 是 | 是（core 单测 4 例） | 否（未做磁盘故障注入） | 同 macOS 代码 | 否 |
| 损坏库备份恢复（WAL/SHM 一致备份） | 是 | 是（`recovery.rs` 单测） | 否 | 同 macOS 代码 | 否 |
| 链接统一校验（拒绝凭证 / 非法主机 / 越界端口，IPv6 支持） | 是 | 是（`link.rs` 单测 9 例） | 否 | 同 macOS 代码 | 否 |
| 别名单事务编辑（冲突回滚、保留旧项） | 是 | 是（`store.rs` 单测） | 否（界面层未人工确认） | 同 macOS 代码 | 否 |
| 索引发布合并（扫描期间编辑不丢） | 是 | 是（`state::merge_commands` 单测 4 例） | 否 | 同 macOS 代码 | 否 |
| 执行入口统一 + 历史判定收归 Rust | 是 | 是（core 5 例、前端 5 例） | 否 | 同 macOS 代码 | 否 |
| 会话与热键状态分离（持久化值 / 注册值 / 错误） | 是 | 是（`hotkey.rs` 单测 9 例） | 否（真实热键冲突未人工确认） | 同 macOS 代码 | 否 |
| 图标缓存与限流（容量 256、并发 4、64×64） | 是 | 是（`icons.rs` 单测 4 例、平台层 PNG 尺寸单测） | 是（窗口截图八个可见应用均为真实图标；`FLICKDASH_DEBUG` 日志 11 枚，64×64、约 11–19 KB） | 同 macOS 代码 | 否 |
| React 拆分（控制 hook + 视图组件 + 纯函数选择层） | 是 | 是（`npm test` 21 项、typecheck、build） | 否（未做视图替换对照） | 同 macOS 代码 | 否 |
| 主题与材质分离（浅色 / 深色 / 跟随系统 × 玻璃 / 实色） | 是 | 是（前端单测 + Rust 单测） | 是（四张窗口级截图：玻璃/实色 × 浅/深） | 同 macOS 代码 | 否 |
| 原生毛玻璃（macOS `NSVisualEffectView` / Windows Acrylic） | 是 | 是（macOS 编译通过） | 是（窗口级截图：玻璃半透明、实色不透明，圆角/细边框/阴影/选中底色正常；仅静态观感，拖动滚动与输入法候选未录证） | 部分（平台层 `--target x86_64-pc-windows-msvc` clippy 通过，Acrylic 效果未运行） | 否 |
| 实色回退（减少透明度 / 高对比度 / 材质失败） | 是 | 是（前端单测 4 项） | 部分（实色两种主题截图通过；减少透明度/高对比度/材质失败的回退由单测覆盖，未在系统设置下实拍） | 同 macOS 代码 | 否 |
| 延迟脚本计数修正 + 自检 | 是 | 是（`--self-test` 退出码 0） | 是（最终版 3 轮 30/30、100/100；build 5 后两轮计数不符被如实作废、不发布统计） | 同 macOS 代码 | 否 |
| 动态 Space 守卫（WindowServer 回读） | 是 | 是（内建屏 Space 169 / 主屏 Space 1 / 无全屏窗口，窗口实落内建屏 Space） | 是（回读确认） | 同 macOS 代码 | 否 |
| 显示/激活顺序（先 `show()` 再激活再 `set_focus`） | 是 | 是 | 是（修复前 30/30 无上报；修复后首轮 30/30 有效） | 同 macOS 代码 | 否 |
| 图标显示通路（subscribe 契约 + 64 px 重绘 + 请求队列） | 是 | 是（`icons.rs` 4 例、平台单测 3 例） | 是（截图图标全部显示；提取日志 11 枚） | 同 macOS 代码 | 否 |
| 冷启动漏接 `launcher://shown`（`shown_generation` 补查询） | 是 | 是（typecheck / clippy / 131 项 Rust 测试通过） | 是（修复前 4/4 无上报 → 修复后 5/5 上报，73.7–141.4 ms 单列） | 同 macOS 代码 | 否 |
| Release 自检与打包 | 是 | 是（`SELFTEST OK`、`exit=0`） | 是 | 否 | 否 |

毛玻璃在 macOS 上已有窗口级实拍：`src-tauri/target/m11-shots/final2-glass-light.png` / `final2-glass-dark.png` 与 `final2-solid-light.png` / `final2-solid-dark.png`。仍待验的是动态观感（拖动、滚动、输入法候选窗、首帧闪白）以及「减少透明度 / 高对比度 / 材质失败」在系统设置下的实机回退——后者目前只有单元测试。Windows Acrylic 未运行。

## 7. 已知问题

- 系统自带应用的本地化中文名（如「备忘录」）仍取不到，中文查询依赖别名或英文名。
- 真实物理热键按下、输入法真实选词、Esc 还原到原应用需人工验收。
- Windows 实机、NSIS/MSI 构建未执行（本机无 Windows 运行环境）；平台层 `--target x86_64-pc-windows-msvc` 的 clippy 通过。
- 远端 CI 的新增打包/体积/完整性校验步骤只在本地 YAML 层验证过，未推送运行。
- 真实物理热键口径的呼出延迟仍未采集（需人工按键）；测试触发器口径的稳态 P95 已达标。
- 面板可见时 RSS、连续搜索、插件运行及退出一分钟的连续 RSS / 进程树未采样（只确认自检结束后无残留进程）。
- 冷启动首呼耗时 73.7–141.4 ms（含 WebView 首次加载），单列，不属稳态 P95。
- `bundle identifier` 以 `.app` 结尾会触发 Tauri 警告（未改产品身份）。

## 8. 下一步建议

1. 人工按真实热键 10–30 次，采集端到端 P95（补齐系统派发口径），同时确认跨应用呼出、输入法选词与 Esc 还原。
2. 具备 Windows 环境时：跑平台层 clippy、构建 NSIS/MSI、做一次实机交互与 Acrylic 对照。
3. 视需要补测：面板可见时 RSS、连续搜索、插件运行→退出一分钟、拖动/滚动录证、减少透明度/高对比度系统设置下的实机回退。
4. 推送后在远端跑通新 CI 打包与体积预算步骤。
5. 收集 3～5 个可信 Raycast 插件做兼容验证（不进入 M2）。
