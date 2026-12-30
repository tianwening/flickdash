# 开发进度

最后更新于 2026-12-30。最新结论见首条迭代记录，历史包体和实机测量仅适用于对应旧版本。

## 下一步 TODO（新窗口可直接续接）

### 当前状态与环境约束

- **双端同步基线**：macOS `/Users/jerry/Project/flickdash` 与 Windows `D:\Project\flickdash` 基于 `origin/main`（`353be72`），正在提交并推送 `display_path` / `formatDisplayPath` 展示与复制层前缀剥离改动（7 个文件）及本轮 Windows `353be72` 验证记录。Windows 侧临时计划任务与测试进程已清理；原未提交内容备份在 `D:\Project\flickdash\.git\picker-acceptance-backup\pre-picker.patch`。Windows 仍保留历史临时诊断文件 `src-tauri/crates/platform/examples/icon_probe.rs`（勿提交）。
- **已通过的自动化基线**：macOS `npm run check:all`（560/560 前端、162/162 IPC、1915 键国际化、330/350 CSS、对比度、SDK 10/10、CLI 10/10、threads/native-safety）、`npm run build`（440 ms）、插件运行时 111/111 + smoke、`plugin-compat.mjs`（0 异常/0 残留）、`verify-windows-parity --static-only`（72/72）、`raycast-import-e2e.mjs`（21/21）、`home_bench --release`（万条匹配 P95 ≤ 20 ms）。macOS Rust 工作区 1040 通过 + 1 ignored（`598dcdb`），本次 2A 与 `display_path` 定向单测（`core` `display_path` 1/1 / `has_file_extension` 1/1、`platform` `file_contents` 8/8 / `drag_guides` 5/5、`flickdash` `file_content` 7/7 与 `pdf_presence_tests` 1/1）、Clippy `-D warnings`、`cargo fmt --check` 与 `check-native-safety` 通过。Windows（`windows-pc`，`353be72` + `display_path` 7 文件无头 SSH 复验通过）`npm run check:all`（560/560 前端、162/162 IPC、1915 键国际化、330/350 CSS、对比度、SDK 10/10、CLI 10/10、threads/native-safety）、`npm run build`（333 ms）、`cargo clippy --workspace --all-targets -- -D warnings`（`353be72` 全量 0 警告，`display_path` 复验 `-p flickdash-core --all-targets -- -D warnings` 0 警告）；Rust：`353be72` 全量 `flickdash` 203+1 ignored（含 2A 全部新单测）、`browser-bridge` 18、`core` 516、`geom` 10、`packages` 10、`platform` 241+9 ignored（仅余 4 项既有 SSH 会话 `windows_keyring` Win32 1312），`display_path_strips_windows_verbatim_prefixes_only`（1/1，含 Windows `entry.subtitle` 断言）；`flickdash.exe --flickdash-wsearch-helper` 实测 `AND System.FileExtension = '.pdf'` SQL 退出码 0、stderr 空。此前 `file_index = 0` 已定位为测试脚本手动写入不带 `\\?\` 前缀的 `D:\...` 导致与 Windows `canonicalize` 返回的 `\\?\D:\...` 不相等而被 `scan_authorized_dirs_with` 跳过，非 `.git` 隐藏属性问题。Mac 无头 Chrome `159.0.8154.113` 合成回归全项通过；Mac 内建屏真实 WKWebView 验收已通过文件分页、FSEvents 增量增删、EPUB/RTF/短词正文搜索与拼音输入法 `Enter` 提交（验收临时 PNG 已逐个删除）。2026-12-29 双端商店真实链路（`live_signed_registry` 单测 debug/release profile + 隐藏自检 `FLICKDASH_SELFTEST_STORE=1`）通过。
- **文件搜索性能（2026-12-30 优化收口）**：macOS 三项补齐（`getattrlistbulk` / FSEvents / `NSMetadataQuery`）+ 增量索引重建原地化（30,165 项单叶刷新 1.03–1.16 ms）+ 自建正文索引 v3（独立 `content_index.sqlite3`，FTS5 trigram + **`content_short` 全字符短词倒排**，`fn` 从 6.5–7.2 ms LIKE 降至 **0.043–0.045 ms P50 / 0.046–0.050 ms P95**；新增 **EPUB / RTF** 提取；256 MiB 正文预算、最新文件优先、批间自适应 5–50 ms 休眠、取消旧全量、`FLICKDASH_CONTENT_INDEX` / `FLICKDASH_CONTENT_INDEX_MAX_MB` 开关）+ 名称查询路径（字符 Bloom 预筛 / score-only + ASCII 栈上 DP / top-k / 1,024 候选粒度取消，100k 预览 P95 0.12–17.80 ms）+ 冷唤醒二进制快照（100k 32.7–33.9 ms）。验证见 `docs/FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md` 与 `docs/CONTENT_INDEX_AND_INCREMENTAL_VERIFY.md`。
- **文件搜索分页与扩容评估（2026-12-30 收口）**：核心新增 `search_slots_cancellable` / `recent_slots_cancellable` / 公开 `entry_at_slot` 及 **16,384+ 候选多线程并行槽位排名**（最多 8 线程 + `AtomicBool` 协作取消）；`file_paging.rs` 快照租约（页大小 100、上限 200、TTL 30s、最多 2 个 LRU 租约、游标 `v1.<id>.<offset>`）；`Footer` 已展示 `files.page.count`（已加载/总数）。100k 无干扰 Release 基准（R3/R4）：`report` 首屏 **7.66–8.23 / 9.18–9.43 ms**、`worker` **2.25–2.44 / 2.70–3.01 ms**、`a`（58,750 命中）**12.55–16.06 / 14.30–43.41 ms**（较并行前提速 2.5–4×），空查询 `12.78–12.83 / 12.98–13.24 ms`，续页 `0.03 / 0.03–0.04 ms`，载荷约 19 KB。**100k / 200k / 300k 扩容评估已完成**：维持 `DEFAULT_MAX_ENTRIES = 100_000`（200k 起空查询 60.3 ms / `a` 198.3 ms 超 50 ms，300k 冷唤醒 P50 159.5 ms / 快照 59.6 MB / RSS 325 MiB）。详情见 `docs/design/FILE_SEARCH_PAGINATION.md`。**待验**：真实 WKWebView/WebView2 端到端、Windows 主机构建与回归、真实 10 万目录与租约固定快照的真实应用 RSS、外置/网络/iCloud/FSEvents 风暴边界。
- **双机屏幕分工（全局约束）**：Mac 与 Windows 同时在线时，Dell U2720QM 外屏留给 Windows HDMI 直连，Mac 使用内建屏（`-1512,0,1512,982`，启动 Dev 必须加 `FLICKDASH_WINDOW_BUILTIN=1` 并通过 Ghostty 运行）。未从 Dell 实体菜单确认当前显示 Windows HDMI 前，不执行依赖外屏的 Windows 桌面操作；不擅自切换显示器输入、KVM、主屏或镜像设置。
- **环境与安全约束**：Windows 原生 SSH 别名为 `windows-pc`，PowerShell 用 `win-ps`（禁止走 WSL）；Scoop Git 需解析 `C:\Users\Jerry\scoop\apps\git\current` 的实际目标并 `.Trim()` 后运行 `cmd\git.exe`。禁止批量/递归/通配符删除（白名单构建缓存目录除外）。只使用合成数据与隔离配置（`FLICKDASH_CLIPBOARD=memory`、`FLICKDASH_SECRET_STORE=memory`），不放宽插件隔离或商店签名校验。

### 按顺序待办

1. **确认显示输入与设计决策**
   - 从 Dell U2720QM 实体菜单核对当前输入为 Windows HDMI 以及 `Auto Select` 设置，确认后恢复 Windows 实窗 UI 对照与原生 WebView2 复测。
   - 决定是否按 `docs/design/UI_PARITY_STANDARD.md` W1–W3 改造 `src/App.tsx:792` 的主面板高度（当前除设置/引导外固定为 460 px）。
2. **第 2 批剩余真机交互**
   - 双端物理键盘全局热键冲突（macOS `⌘Space` 与 Spotlight，Windows `Ctrl+Space` 与输入法）。
   - 真实中文输入法候选窗、选词 `Enter` / `Esc` 与焦点恢复。
3. **第 3 批系统剪贴板与自动粘贴**
   - 隔离桌面下使用合成文本和 PNG 验证真实采集、预览、恢复、暂停／排除策略，以及焦点变化取消自动粘贴。
4. **第 4 批 Mac 文件预览实窗与窗口管理搜索**
   - Mac 内建屏隔离 Dev 下授权合成目录 `.git/acceptance-files/mac/dev/fixture`，验证 A→B 复用预览窗口、`Esc` 关闭、撤权拒绝。
   - 实窗复核搜索「窗口管理」直达「窗口布局预览」及底部无外框裁切。
5. **第 5 批商店与 Windows 边界环境**
   - 已通过（2026-12-29，自动化）：双端真实签名索引 → 下载 → sha256 → 安装 → 启用 → 运行 `hello-flickdash` → 卸载（隐藏自检 `FLICKDASH_SELFTEST_STORE=1` 与 `live_signed_registry` 单测，debug + release profile）；篡改/截断/未签名拒绝与更新失败回滚由该单测与 `store_interop` 覆盖。
   - 仍需实窗：商店 UI 的安装/更新/卸载点击与未签名索引错误文案、`FLICKDASH_ALLOW_UNSIGNED_REGISTRY=1` 的实机豁免；带凭证扩展的凭证清理见第 11 批。
   - Windows 嵌套终端（Windows Terminal / VS Code）及多版本 Node 运行时隔离启动。
6. **第 6–9 批双端实窗全量对照**
   - 多缩放、深浅主题、玻璃／实色材质及滚动条静止／滚动／悬停／拖拽全状态截图对照。
   - 真实窗口移动与多显示器工作区、全部内置功能逐项实窗确认、开机自启与托盘生命周期。
7. **第 10 批性能与稳定性**
   - 物理热键呼出到可输入延迟（目标 P95 ≤ 50 ms）、长期运行内存与句柄稳定性。
   - 文件搜索分页真机验收：macOS WKWebView / Windows WebView2 的滚动与键盘跨页、stale 自动重放、后台增量并发（旧列表不跳行、新查询取新快照）、页尾计数展示；真实 10 万目录与租约固定旧快照的长期 RSS；扩容基准已完成，结论为维持 `DEFAULT_MAX_ENTRIES = 100_000`。
8. **第 11 批授权真实服务与原生凭证**
   - 获授权后验证真实 OAuth／外部服务与系统凭证库读写及按扩展清理。
   - ✅ 2026-12-29 已在 Windows 交互式桌面会话复跑 `windows_keyring` 原生用例（20/20 通过，含此前 SSH 下报 1312 的 4 项）；真实凭证库 UI 授权流程仍待用户在场。
10. **全局取色器（功能实窗通过，性能复核已做，十字准星待实窗复测）**
   - 已拆成可复用底层：`screen_capture`（按半径局部采样、设备像素坐标、跨屏切换、逐像素移动，以及 `freeze` / `resume` / `is_frozen` 与 `FrozenFrame` / `crop_frozen`）、`screen_overlay`（全屏透明事件层、视觉卡片、数据驱动场景、焦点交还）、`flickdash-core::color_picker`（格式、提交与最近颜色状态机）；helper 只组合这些能力，后续放大镜可直接复用底层。
   - 已完成隔离 helper、版本化 JSON 协议（v2）、重做 HUD、全屏键鼠接管（左键 / C / Enter 复制，右键 / Esc 取消，Shift 循环，1 / 2 / 3 直选，方向键移动 1 px）、上次格式持久化、复制回执与成功态、zh-CN / en-US 原生文案；第二期新增 `Space` 冻结 / 恢复当前显示器画面（冻结帧上继续用鼠标与方向键逐设备像素微调）、`Tab` 循环预览最近颜色、HUD 冻结徽标与最多 8 个最近颜色色块；仅在剪贴板真实写入成功后保存 `color_picker.recent`。父进程仍只做启动、超时、协议校验、写剪贴板 / 设置与错误恢复，冻结帧内存不跨进程。
   - 已实窗通过（2026-12-29，详见首条迭代记录）：macOS 内建 Retina 屏上的实时采样、冻结 / 恢复、逐设备像素移动、格式切换、复制成功态、Tab 历史预览、右键 / Esc / 失焦取消、helper 被 `SIGKILL` 后父进程存活并恢复面板、格式与最近颜色跨会话持久化、下层窗口零事件穿透；Windows 3840×2160@200% 主屏上的同一组交互（含中文输入法与物理像素移动修复）以及临时移除 WDA 截图后的 HUD 视觉复核。
   - 2026-12-29 用户反馈 macOS 日常取色明显卡顿；已修复覆盖层整屏重绘、主线程每 16 ms 同步检查、HUD 无条件重建、持续移动时采样坐标必须完全相等导致的更新饥饿，以及冻结整屏的逐像素拷贝；自动化与 Clippy 通过，仍需重启 Dev 后在 Mac 实窗复测手感、helper 与 WindowServer 占用。
   - 2026-12-30 复核：Release 采集探针 5.30 秒得到 137 帧，helper 进程 CPU 仅 0.08 秒（user 0.05 + sys 0.03，约单核 1.5%）、峰值 RSS 15.4 MB；Windows 侧仍只在轮询时 `BitBlt` 15×15 到复用 DIB。剩余主要空间是 macOS 实时阶段仍按 30 fps 输出整屏 SCK 帧：可在冻结期间暂停采集，或把实时流改为指针周边局部 `sourceRect`；后者需实测配置更新延迟与冻结切整屏的边界。
   - 2026-12-30 外观收口：HUD 删除坐标条、WASD 与斜杠键帽，快捷提示从 5 行压到 4 行（面板高度 403→329 / 有最近色 437→361），移动只保留方向键并移除 WASD 绑定；准星改为深色描边 + 白色内芯的圆头十字，系统光标和放大镜热点均使用同一双色语言。待双端实窗确认光标大小、焦点切换与退出恢复。
   - 仍需：真实系统剪贴板路径、屏幕录制权限拒绝 / 撤权、跨显示器与混合 DPI 组合、Windows 最终修改后的主机 `cargo test`、Release 安装包实测；第二期之后可再评估最近颜色管理（清空 / 收藏 / 搜索）与更大放大镜的复用 API 边界。
9. **第 12 批最终打包与交付**
   - 基于最新代码重打双端 Release 安装包（Mac 本地 DMG、Windows NSIS/MSI），完成干净安装、覆盖升级、卸载与磁盘占用测量。
   - 确认推送后让 Windows 仓库对齐提交 SHA，并清理临时诊断文件（若不再需要）。

## 迭代记录

### 2026-12-30 · 展示与复制层剥离 Windows `\\?\` / `\\?\UNC\` 前缀

- **改动范围（共 7 个文件，内部路径与安全校验保持不变）**：
  - `src-tauri/crates/core/src/files.rs`：新增 `display_path` 纯函数并在 `FileEntry::subtitle()` 中剥离 `\\?\` 与 `\\?\UNC\`（含小写 `\\?\unc\`），补正反单测 `display_path_strips_windows_verbatim_prefixes_only`（`entry.subtitle` 断言按 `#[cfg(target_os = "windows")]` 门控）。
  - `src/lib/fileSearchLogic.ts`：新增同构 `formatDisplayPath`，接入 `previewPath` 与 `rowSubtitle`。
  - `src/components/settings/FilesSettingsPage.tsx`（授权目录 `label`）、`src/components/FileSearch.tsx`（路径悬停 `title`）、`src/components/DesktopSearchView.tsx`（副标题 `row.path`）、`src/actions/registry.ts`（`app-copy-path` 与 `file-copy-path` 复制文本）统一走 `formatDisplayPath`；`key`、`onRevokeRoot`、`row.path`、`revealPath` 与后端 `AuthorizedRoots` / SQLite / IPC 均保留原值（不破坏 >260 字符长路径与严格 `canonicalize` 校验）。
  - `src/__tests__/fileSearch.test.mjs`：补齐 `\\?\D:\...`、`\\?\UNC\...`、`\\?\unc\...`、macOS 路径、`previewPath` 与 `rowSubtitle` 断言。
- **已通过（macOS）**：`flickdash-core` `display_path_strips_windows_verbatim_prefixes_only`（1/1）、Clippy `-D warnings`、`cargo fmt --all -- --check`、`npm run check:all`（560/560 前端、162/162 IPC、1915 i18n、330/350 CSS、threads/native-safety/contrast/SDK 10/10/CLI 10/10）与 `npm run build`（440 ms）。
- **已通过（Windows）**：`flickdash-core` `display_path_strips_windows_verbatim_prefixes_only`（1/1，含 Windows `entry.subtitle` 断言）、`cargo clippy -p flickdash-core --all-targets -- -D warnings`（0 警告）、`npm run check:all`（560/560）与 `npm run build`（333 ms）。
- **待验（Windows 实窗）**：后续有屏时在设置页、文件搜索预览与「复制路径」中目视确认不再出现 `\\?\`。

### 2026-12-30 · Windows `353be72` 无头全量验证、同口径 Release 基准与 `file_index = 0` 根因确认

- **验证范围（`windows-pc`，SSH 无头，未动外接屏）**：快进至 `353be72`（`D:` 剩余 1,846.9 GB，无残留 `flickdash.exe`）。
  - `npm run check:all`（560/560 前端、162/162 IPC、1915 i18n、330/350 CSS、contrast、SDK 10/10、CLI 10/10、threads/native-safety）与 `npm run build`（396 ms）通过。
  - `cargo clippy --workspace --all-targets -- -D warnings` 0 警告；`cargo test`：`flickdash` 203+1 ignored（含 `file_content_index`、`file_contents`、`pdf_presence_tests` 全过）、`browser-bridge` 18、`core` 516、`geom` 10、`packages` 10、`platform` 241+9 ignored（仅余 4 项既有 SSH `windows_keyring` 1312）。
  - `flickdash.exe --flickdash-wsearch-helper` 实测 `AND System.FileExtension = '.pdf'` SQL 语法：退出码 0、`stdout_len = 0`、`stderr = ''`。
- **`file_index = 0` 根因**：读取旧验收库 `dev-paging\data\flickdash.sqlite3` 确认种子 `file.authorized_roots` 为不带 `\\?\` 前缀的 `D:\Project\flickdash\.git\acceptance-files\win\dev-paging\fixture`；`load_roots` 使用 `add_canonical_root` 未重新 `canonicalize`，而 Windows 上 `scan_authorized_dirs_with` 的 `std::fs::canonicalize` 返回 `\\?\D:\...`，触发 `&canonical_root != root` 跳过。正常 UI 授权走 `add_root` 会自带 `\\?\` 前缀。
- **Windows Release 同口径基准（对比 Mac M1 Pro）**：
  - `file_paging_bench`（100k）：空查询 P50/P95 **7.01 / 7.13 ms**（Mac 12.78–12.83 / 12.98–13.24）、`report` **2.93 / 5.50 ms**（Mac 7.66–8.23 / 9.18–9.43）、`a` **5.89 / 6.45 ms**（Mac 12.55–16.06 / 14.30–43.41）、`worker` **1.13 / 1.54 ms**（Mac 2.25–2.44 / 2.70–3.01）、续页 **0.03 / 0.03 ms**（载荷 ~19 KB）。
  - `cold_wake_bench`（100k，`FDIX v1` 19.82 MB）：快照总耗时 **38.9 / 41.0 ms**（SQLite 回退 267.0 / 272.5 ms，约 6.9×；Mac 快照 32.7–32.9 / 33.2–33.9 ms）。
  - `incremental_refresh_bench`（30,165 项）：原地单叶刷新 **1.89 ms**（较旧 USN 79.9 ms 约 42×；Mac 1.03–1.16 ms），100k 单条增/删 **0.027 ms**。
  - `content_index_bench`（2,000 篇 / 7.14 MB）：库 `19.14 MB`（2.68×）、构建 `606.3 ms`（3,299 篇/s）、`fn` **0.034 / 0.036 ms**、`报告` **0.034 / 0.041 ms**、`revenue` **0.280 / 0.307 ms**、`季度报` **0.059 / 0.065 ms**、`search_files` **0.682 / 0.717 ms**、`document 1999` **0.672 / 0.713 ms**（查询全面快于或持平 Mac）。
- **仍待实窗/交互验证（无需此刻切屏）**：WebView2 分页与 `09c1ba7` 3 处 UI 打磨、2A 真实目录四场景端到端（无 PDF 不拉起 `WSearch`、有 PDF 合并去重、`WSearch` 停用保底、`FLICKDASH_CONTENT_INDEX=0` 回退）、取色器 MSB-first 准星、Store UI、热键与输入法、嵌套终端与多 DPI/主题对照。

### 2026-12-30 · Windows 复用本地正文索引 v3 + Windows Search PDF 补充（2A 方案）

- **改动范围（共 7 个文件）**：
  - `src-tauri/crates/core/src/files.rs`：`FileIndex` 新增 `has_file_extension`（跳过墓碑与目录、ASCII 大小写无关后缀匹配）与单测 `detects_live_file_extensions_ignoring_directories_and_tombstones`。
  - `src-tauri/crates/platform/src/file_contents.rs`：`windows_query` 支持 `pdf_only` 参数追加 `AND System.FileExtension = '.pdf'`，新增 `search_windows` 与公开 `search_pdfs`（非 Windows 返回空），并更新 `windows_search_limits_a_body_query_to_local_folders`。
  - `src-tauri/src/tools.rs`：新增按 `file_index_revision` 缓存的 `PdfPresenceProbe`（`#[cfg(any(target_os = "windows", test))]`，休眠或截断时保守返回 `true` 避免漏 PDF）与单测 `caches_pdf_presence_per_revision_and_invalidates_on_change`。
  - `src-tauri/src/file_content_index.rs`：移除 `target_os = "macos"` 门控，Windows 同步启用后台 `content_index.sqlite3` v3（沿用 256 MiB 预算、最新文件优先、自适应 5–50 ms 休眠及环境变量开关）；`indexable_entry` 在非 macOS 跳过 `SourceKind::Pdf`，避免写入空正文占位。
  - `src-tauri/src/file_contents.rs`：放开 `local_content_hits` 跨平台优先读取本地索引；Windows 在 `local_content_hits` 命中且 `pdf_probe.may_contain_pdfs()` 为真时，通过 `search_pdfs` 补充 PDF 命中并做授权/文本校验与路径大小写无关去重合并（`WSearch` 不可用/超时/过宽时优雅降级保留本地结果；取消则返回空）。
  - `src/locales/zh-CN.json`、`src/locales/en-US.json`：更新 `desktop.contents.hint` 文案说明本地正文索引优先与 Windows 下 PDF 由 Windows Search 补充。
- **已通过（macOS）**：
  - `flickdash-core` `detects_live_file_extensions_ignoring_directories_and_tombstones`（1/1）、`flickdash-platform` `file_contents::tests`（8/8）、`flickdash` `file_content`（7/7）与 `pdf_presence_tests`（1/1）；
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`（0 警告）、`cargo fmt --all -- --check` 通过；
  - `npm run check:all`（560/560 前端、162/162 IPC、1915 i18n、330/350 CSS、threads/native-safety/contrast/SDK 10/10/CLI 10/10）与 `npm run build`（381 ms）通过。
- **待验（Windows）**：未在本轮推送，也未在 Windows 主机编译或运行实窗验证；同步到 Windows 后需跑通 `cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace -- --test-threads=1`，并在真实目录中验证无 PDF 时不拉起 `WSearch`、有 PDF 时本地文本/EPUB/RTF 与 `WSearch` PDF 合并去重、`WSearch` 停用时仍返回本地命中、`FLICKDASH_CONTENT_INDEX=0` 回退完整 `WSearch`。
- **五项非阻塞复核**：`file_content_search` 保持 `pub async fn` + `spawn_blocking`；`PdfPresenceProbe` 与 `search_pdfs` 均在 `spawn_blocking` 内执行，不阻塞主线程；`WSearch` 保留取消立即 `kill()`、12 s 硬超时与 24 MB 输出上限；未新增主进程 `unsafe`；未提交、未推送。

### 2026-12-30 · Windows 实窗验收收口（圆角、图标兜底、双端拖动辅助线吸附与 Emoji 缓冲）

- **主面板圆角直角白边修复（`src-tauri/src/material.rs`）**：Solid 模式下仅对独立设置窗（`is_settings`）填充实色背景，主面板在 Windows 与 macOS 上统一保持透明背景（`set_background_color(None)`），消除 CSS 圆角外的直角白边。
- **Windows 图标提取通用兜底（`src-tauri/crates/platform/src/windows.rs`）**：`application_icon` 在原路径提取失败后，依次尝试 `canonicalize` 解析 junction/软链接真实路径（去除 `\\?\`）以及直接用原始 `.lnk` 路径走 `SHGetFileInfoW` 提取；`draw_icon_to_png` 增加全透明/全 0 像素检测（全 0 返回 `None` 触发兜底，有 RGB 但 alpha 全 0 时将非黑像素 alpha 设为 `0xff`）。实窗确认 `7-Zip File Manager` 图标正常渲染（其原生图标色浅，选中行浅蓝底色下可见 `7z` 轮廓）。
- **Windows 原生拖动辅助线与双端轻柔松手吸附（`src-tauri/crates/platform/src/drag_guides.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`）**：
  - Windows 端实现分层透明点击穿透覆盖层（`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `LWA_COLORKEY`），复用 `compute_guide_layout` / `guide_segments` 绘制四条虚线（居中高亮 `#0A84FF` / 未对齐 `#8E8E93`），并在 `commands.rs` 与 `lib.rs` 补齐 `#[cfg(target_os = "windows")]` 调用。
  - 双端新增 `SNAP_TOLERANCE_PT = 12.0` 与纯逻辑 `snap_origin_to_center`：仅在松手时且单轴/双轴偏移落入 `12 pt`（Windows 按 `GetDpiForWindow` 缩放）内才轻吸到精确中心坐标；macOS 同步调用 `remember_panel_position`。新增 `snap_origin_to_center_is_gentle_and_axis_independent` 单测。
- **Emoji 页面 Windows 渲染优化（`src/components/EmojiPickerView.tsx`）**：Windows WebView2 下将 `OVERSCAN_ROWS` 由 `20` 降为 `6`（减少离屏彩色字形光栅化开销），macOS WKWebView 保持 `20`。
- **验证**：Windows 侧 `09c1ba7` 基线 `npm run check:all`（560/560 前端、162/162 IPC、1915 键 i18n、330/350 CSS、对比度、SDK 10/10、CLI 10/10、threads/native-safety）、`npm run build`、`cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace -- --test-threads=1`（1011 通过 / 10 ignored）全部通过；本轮改动后 `cargo clippy -p flickdash-platform --all-targets -- -D warnings`（0 警告）与 `drag_guides`（5/5）通过，Windows 实窗确认圆角、7-Zip 图标、拖动辅助线与轻柔松手吸附效果达标。**待验**：macOS 实窗复测松手居中吸附手感。

### 2026-12-30 · 实窗 UI 3 处打磨、临时截图清理与推送准备

- **3 处 UI / 文案修复（`src/components/FileSearch.tsx`、`src/__tests__/fileSearch.test.mjs`、`src/components/DesktopSearchView.tsx`、`src/locales/zh-CN.json`、`src/locales/en-US.json`）**：
  - 文件子页右侧预览舞台固定高度由 `h-[180px]` 调为 `h-[148px]`，元数据间距由 `space-y-3` / `py-1.5` 收紧为 `space-y-2` / `py-1`，让「修改时间」行完全避让右下悬浮 `打开 / 操作` 胶囊（同步更新 `fileSearch.test.mjs` 固定高度断言）。
  - `desktop.contents.hint` 中英文文案补充 macOS 本地正文索引优先、不可用或禁用时回退 Spotlight，Windows 使用 Windows Search 正文索引。
  - `DesktopSearchView` 列表行标题增加 `shrink-0 max-w-[55%]`、副标题增加 `flex-1`，避免短文件名（如 `book-sample.epub`）在长路径旁过早截断成 `book-sample.ep...`。
- **验证与清理**：双端 `npm run build`（Mac 304 ms / Windows 306 ms）与 Mac `npm run check:all`（560 前端、162 IPC、1915 i18n、330/350 CSS）通过；已逐个删除 Mac `.git/acceptance-files/mac/dev-paging/` 下全部 17 张临时验收截图。
- **Windows 现场续接说明**：`windows-pc` 已编译包含上述修复的 debug `flickdash.exe` 并以隔离数据目录启动于 Session 1（PID `28172`，拉取代码重编译前请先退出该进程）；使用位于 `D:\Project\flickdash\.git\acceptance-files\win\dev-paging\fixture`（`.git` 具 `Hidden` 属性）的种子目录时，`file.index_generation` 升至 `2` 但 `file_index = 0`、`usn_cursors = {}`，建议直接在 Windows 侧用非隐藏路径与交互窗口排查 `bootstrap_files` / `list_dir_fast`，并同步复核 WebView2 分页、UI 修复与取色器十字准星。

### 2026-12-30 · Mac 内建屏 WKWebView 实窗验收与 Windows `598dcdb` 全量同步验证

- **Windows `598dcdb` 补齐同步与无头复验（`windows-pc`）**：
  - 同步 OCR / 视频缩略图 helper 隔离 6 个文件（`docs/NATIVE_SAFETY.md`、`docs/STATUS.md`、`scripts/check-native-safety.mjs`、`src-tauri/crates/platform/src/screenshot_ocr.rs`、`src-tauri/crates/platform/src/thumbnails.rs`、`src-tauri/src/lib.rs`）。
  - 通过：`check:native-safety`、`cargo clippy --workspace --all-targets -- -D warnings`（0 警告）、`flickdash` 199+1 ignored、`flickdash-platform` 240+9 ignored（含 `screenshot_ocr` / `thumbnails` 协议测试；仅余 4 项既有 SSH `windows_keyring` Win32 1312）。
- **Mac 内建 Retina 屏真实 WKWebView 验收（`.git/acceptance-files/mac/dev-paging/`，Ghostty 启动，`Built-in Retina Display` `(-1116, 341) 720x461`）**：
  - 预授权 264 项合成目录（260 `.txt` + `notes-alpha.md` + `memo-sample.rtf` + `book-sample.epub` + `pixel.png`），自动生成 `file.fsevent_cursors`、`file_index_snapshot.bin`（`FDIX v1`，77→81 KB）与 `content_index.sqlite3`（`schema=3`、`complete=1`、263 篇 / 22,337 B）。
  - 热唤起面板耗时 `25.9 ms`（聚焦 `9.6 ms`）。
  - **分页与预取**：首屏显示 `已加载 100 / 264 条` 与实时 EPUB 预览；`ArrowUp` 绕回第 99 行（`report-095.txt`）自动触发预取至 `已加载 200 / 264 条`；`ArrowDown` 跨页到第 100 行（`report-096.txt`）无跳行，悬浮滚动条贴线不压字。
  - **真实 FSEvents 增量刷新**：新增 `report-delta-live.txt` 后 `file_index` 264→265（`gen 2→3`）、`content_docs` 263→264、`deltauniq77` 0→1，界面实时命中 `已加载 1 / 1 条`；删除后回落 264 / 263（`gen 3→4`），快照同步更新至 `gen=4`。
  - **正文搜索 v3（含真实拼音 IME 提交）**：`epubneedle` 命中 `book-sample.epub`、`rtfneedle` 命中 `memo-sample.rtf`、`fn`（`content_short` 短词）即时命中 `epub` / `rtf` / `md` / `txt`。
- **实窗发现 3 处轻微视觉/文案待打磨**：
  - 文件子页右侧预览区底部的「修改时间」元数据行被右下悬浮 `打开 / 操作` 胶囊部分遮挡（需补底部安全内边距）。
  - `搜索文件正文` 空态提示文案仍仅写「结果取决于 Spotlight 或 Windows Search 的正文索引」，应补充本地正文索引 v3 与回退说明。
  - `搜索文件正文` 单行结果中 `book-sample.ep...` 标题在长路径旁截断偏早。
- **待验**：确认 Dell U2720QM 已切至 Windows HDMI 后，开展 Windows WebView2 分页、取色器十字准星 MSB-first 实窗与桌面收口验收。

### 2026-12-30 · 近期收口验收启动：无头 Chrome 159 分页验收与 2 个滚动/预取 Bug 修复

- **Windows 主机同步与无头回归（`windows-pc`）**：
  - 备份旧工作区到 `D:\Project\flickdash\.git\sync-backup-20261230\`（`head.txt` / `status.txt` / `working.patch`），同步本轮 59 个修改与新增文件（`COPYFILE_DISABLE=1`）。
  - 修复同步后暴露的 2 处 Windows 编译/Clippy 问题并回传复验通过：`src-tauri/crates/platform/src/screen_overlay/windows.rs`（`div_ceil(16) * 2` 修复 `clippy::manual_div_ceil`，测试 `size: usize` 修复 11 处类型不匹配）与 `src-tauri/src/file_content_index.rs`（按 `cfg(target_os = "macos")` / `cfg(any(target_os = "macos", test))` 收敛非 macOS `dead_code` 与 `full_and_delta_passes_keep_the_content_index_in_sync` 门禁）。
  - Windows 验证通过：`npm run check:all`、`npm run build`（313 ms）、`cargo clippy --workspace --all-targets -- -D warnings`（0 警告）；`cargo test --workspace -- --test-threads=1`：`flickdash` 199 + 1 ignored、`browser-bridge` 18、`core` 515 + 集成 7/5/3、`geom` 10、`packages` 10、`platform` 238 + 9 ignored（含 MSB-first 准星掩码、`file_text` 协议、`windows_usn`、`fs_scan`、`fs_watch`、`file_contents`、`file_paging`、`content_index` 全过；仅余 4 项既有 SSH `windows_keyring` Win32 1312）。
  - Mac 复验通过：`cargo fmt --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`flickdash::file_content_index` 3/3。
  - Mac 内建屏隔离 Dev 会话已在 Ghostty 启动（`.git/acceptance-files/mac/dev-paging/`，含 260 篇合成 `.txt`、`notes-alpha.md`、`memo-sample.rtf`、`book-sample.epub`、`pixel.png`），日志确认落点为 `Built-in Retina Display` `(-1116, 341) 720x461`。
- **待验**：Mac 实窗交互验收（文件分页、页尾计数、滚动预取、EPUB/RTF/短词正文搜索、冷唤醒首搜、预览窗 A→B、取色器十字准星）；确认 Dell U2720QM 实体输入为 Windows HDMI 后再推进 Windows 实窗/WebView2 与准星复核。

- **浏览器脚本对齐分页协议（`scripts/home-browser.mjs`、`scripts/scroll-perf/fixture.js`）**：将 `file_search` mock 升级为 `FileSearchPage`（按 `cursor`/`limit` 分片，`home=preview` 限 8 条），`file-types` 对齐后端非空查询过滤语义，`file-large` 校验页尾计数 `files.page.count`、键盘跨页（`99 -> 100`）与滚动预取。
- **修复 2 个真实分页 UX Bug**：
  - `src/components/FileSearch.tsx`、`src/components/ResultList.tsx`：`overscan = 44` 提前包含页尾行导致滚到底不改变 `virtualEnd`、`useEffect` 漏触发预取；已抽出 `maybePrefetch`，分别挂在 `FileSearch` 滚动容器 `onScroll` 与 `ResultList` 的 passive `scroll` 监听上（仅 `hasMore` 时启用）。
  - `src/App.tsx`：通用 `scrollIntoView` effect 依赖 `launcher.fileEntries`，追加新页时会把列表拉回选中行（`selected === 0` 时拉回顶部）；已在 `mode === "files"` 时跳过该 effect，交由 `useVirtualRows` 管理滚动。
- **实测（macOS / 无头 Chrome `159.0.8154.113` 对 `dist/`）**：
  - `file-types`、`check`（macOS 浅色与 Windows 深色双端）全部通过。
  - `file-large`（双端）通过：macOS 挂载 `top 51 / middle 99 / bottom 52 / atEnd 99`，Windows 挂载 `top 51 / middle 99 / bottom 98 / atEnd 99`，`scrollHeight 5026`。
  - `file-scroll` 通过：`openMs 343.1`、`warmOpenMs 19.6`、`navMs [33.3, 34.1]`、`selectedAfterKeys 110`、`peak 99`、3×601 帧 P95 `16.7 / 16.7 / 16.8 ms`、`slowFrames: 0`、`blank: 0`、`scrollHeight 14826`。
- **待验**：真实 WKWebView / WebView2 端到端交互与滚动不跳行、Windows 准星位序实窗复核。未提交、未推送。

### 2026-12-30 · 代码评审修整与原生解析 helper 进程隔离（PDFKit / Vision OCR / 视频缩略图）

- **稳定性与正确性修复**：
  - `src-tauri/crates/core/src/files.rs`：修复 `FileEntries`（`ExactSizeIterator`）含墓碑时 `size_hint()` 错报总槽位数而非剩余存活项数的问题，补充 `file_entries_exact_size_stays_accurate_across_tombstones`。
  - `src-tauri/crates/platform/src/screen_overlay/windows.rs`：修复 Win32 `CreateCursor` 单色 AND/XOR 掩码字节内位序从 LSB-first 改为规范 MSB-first（`0x80 >> (x % 8)`），同步更新掩码位测试与直接字节断言（Windows 主机实测待验）。
  - `src-tauri/crates/core/src/content_index.rs`：`ContentStore::open` 的首次建表与版本迁移改用快路径检查 + `BEGIN IMMEDIATE` 事务内双检，修复后台建索引线程与查询线程并发首开 `content_index.sqlite3` 报 `table content_docs already exists` 的竞态，补充 `concurrent_first_open_does_not_race_on_schema_init`。
- **休眠内存、租约生命周期与增量刷新竞态（`src-tauri/src/tools.rs`、`src-tauri/src/file_paging.rs`）**：
  - `snapshot_writer_loop` 发现索引已进入 `dozed` 时跳过落盘，防止空索引快照覆盖有效磁盘快照。
  - `FileIndexMemory::doze_with_pages` 在休眠时主动清空 `file_pages` 租约释放旧 `Arc<FileIndex>`；增量 `apply_diff` 前先 `pages.expire(Instant::now())`，避免过期租约触发 `Arc::make_mut` 深拷贝。
  - 休眠计时器改为单线程可复用 `FileIndexDozeTimer`（`Mutex + Condvar`，`Drop for Tools` 时 `stop()`），不再每次隐藏面板新建 5 分钟休眠线程。
  - `schedule_refresh_if_changed` 提前执行 `rescanning` CAS 再取 watcher 快照，并在空 `watch_cursors` 时保留已有 / 新采样的 FSEvents 游标，避免清空 `file.fsevent_cursors`。
  - 新增 `doze_clears_paging_leases_so_the_index_snapshot_is_released`、`snapshot_writer_skips_writing_an_empty_dozed_index`、`doze_timer_reuses_one_thread_and_clears_pages_on_expiry`。
- **原生解析 helper 隔离（`file_text.rs`、`screenshot_ocr.rs`、`thumbnails.rs`、`src-tauri/src/lib.rs`、`src-tauri/src/file_content_index.rs`、`scripts/check-native-safety.mjs`、`docs/NATIVE_SAFETY.md`）**：
  - **PDFKit 正文提取（macOS）**：移除进程内公开 `extract_pdf_text`，改为 `--flickdash-pdf-text-helper` 独立子进程 + 版本化二进制帧协议（v1）+ `PdfTextSession`（惰性拉起、单篇 10 秒超时、取消立杀、每 64 篇自动回收、连续 3 次异常熔断、退出清理）。
  - **Apple Vision OCR（macOS）**：移除主进程对 `Vision` / `CoreML` 的静态链接，改为 `--flickdash-ocr-helper` 子进程内按需 `NSBundle` 动态加载 + 版本化帧协议（v1）+ 独立读写线程防管道死锁 + 单图 20 秒超时 + 每 32 张自动回收 + 连续 3 次异常熔断 + 退出清理（Windows 侧保持独立 `tesseract.exe` 子进程）。
  - **视频封面抽帧（macOS AVFoundation / Windows COM `IShellItemImageFactory`）**：改为 `--flickdash-thumbnail-helper` 一次性隔离进程 + 版本化 RGBA 帧协议（v1，≤ 1024×1024 上限）+ 10 秒硬超时 + 退出清理，单次解码完立即归还内存且隔离第三方 Windows Shell 扩展崩溃。
  - 三类 helper 均在 `tauri::generate_context!` 之前早期退出并用 `scripts/check-native-safety.mjs` 自动守卫；新增协议往返、`SIGBUS` 崩溃熔断、超时/取消立杀与畸形帧拒绝共 9 项单测；真实 `flickdash` 二进制 `otool -L` 确认零静态链接 `PDFKit`/`Vision`/`CoreML` 且三类 helper 早期退出冒烟通过。
- **验证**：macOS `cargo fmt --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline -- --test-threads=1`（1040 通过 + 1 ignored）、`npm run check:all && npm run build` 全部通过。Windows 主机同步复跑缩略图/OCR helper 改动与准星实窗复核标为**待验**。未提交、未推送。

### 2026-12-30 · 文件搜索优化收口（并行排名、正文短词倒排 v3、EPUB/RTF、构建预算与扩容基准）

- **极宽短查询首屏并行排名（`src-tauri/crates/core/src/files.rs`、`src-tauri/src/tools.rs`）**：`Hit` 改为 `Copy` 并缓存 `depth: u32`；`search_slots_cancellable` 与 `paged_file_slots` 的回调增加 `+ Sync`；候选 `>= 16_384` 时按 `std::thread::scope`（最多 8 线程）分片扫描、局部排序并 `merge_sorted_hit_chunks` 归并，支持 `AtomicBool` 协作取消；扫描内先判 Bloom `char_filter` 再判 `is_live`，取消检查用 `is_multiple_of(1024)`。新增 `parallel_slot_ranking_matches_single_pass_search`。
- **正文索引 v3 短词倒排、格式扩展与构建控制（`src-tauri/crates/core/src/content_index.rs`、`src-tauri/src/file_content_index.rs`、`src-tauri/src/file_contents.rs`）**：`SCHEMA_VERSION` 升至 `"3"`，以 `content_short`（`ShortTokenScratch` 全字符 1–2 字字母数字 token）取代 `content_bigram` 与 ASCII 1–2 字符 `LIKE` 回退；`content_docs` 新增 `body_bytes` 与 `ContentStore::total_body_bytes()`；扩展 **EPUB**（ZIP `.xhtml/.html/.htm`）与 **RTF**（`parse_rtf_text`，含 cp1252 / `\uN` / 元信息过滤）；`ContentIndexPolicy` 默认 256 MiB 预算、批间 5 ms（>30 ms 加倍、>100 ms 拉到 50 ms）、`modified` 倒序优先、`full_generation` 取消旧全量、环境变量 `FLICKDASH_CONTENT_INDEX` / `FLICKDASH_CONTENT_INDEX_MAX_MB` 开关。
- **分页页尾计数（`src/App.tsx`、`src/locales/zh-CN.json`、`src/locales/en-US.json`）**：新增 `files.page.count`，文件子页非加载/非错误且 `total > 0` 时在 `Footer` 左下角展示「已加载 {loaded} / {total} 条」。
- **基准实测（Apple M1 Pro / macOS 27.3 / Release）**：
  - `file_paging_bench`（100k 无干扰 R3/R4）：`report` `7.66–8.23 / 9.18–9.43 ms`（并行前 `27.12–34.27 / 29.05–43.45`）、`worker` `2.25–2.44 / 2.70–3.01 ms`（并行前 `7.32–8.32 / 7.53–12.27`）、`a` `12.55–16.06 / 14.30–43.41 ms`（并行前 `31.46–47.21 / 39.44–90.25`），空查询 `12.78–12.83 / 12.98–13.24 ms`，续页 `0.03 / 0.03–0.04 ms`。
  - `content_index_bench`（2,000 篇无干扰 R3/R4）：库大小 `19.21 MB`（2.69×，旧 16.34 MB / 2.29×），构建 `508.4 / 610.7 ms`，**`fn` P50 `0.043–0.045 ms` / P95 `0.046–0.050 ms`**（旧 `LIKE` 回退 `6.52–7.21 / 7.23–27.43 ms`，约 150× 提速），中文 2 字 `0.042–0.044 ms`，trigram `0.071–0.992 ms`。
  - **100k / 200k / 300k 扩容基准**（详见 `docs/design/FILE_SEARCH_PAGINATION.md`）：100k RSS `89.4 MiB` / 快照 `19.82 MB` / 冷唤醒 `35.3 ms` / 首屏全项 ≤ 15 ms P95；200k RSS `190.0 MiB` / 冷唤醒 `73.6 ms` / 空查询 `60.3 ms` P95 / `a` `198.3 ms` P95；300k RSS `324.6 MiB` / 快照 `59.65 MB` / 冷唤醒 `159.5 ms` / 空查询 `85.5 ms` P95 / `a` `87.0 ms` P95；续页全程 `0.03–0.05 ms`。结论：**维持 `DEFAULT_MAX_ENTRIES = 100_000`**。
- **门禁**：`cargo test --workspace --offline -- --test-threads=1`（`flickdash` 200 + 1 ignored、`browser-bridge` 19、`core` 517 + 集成 7/5/3、`geom` 10、`packages` 10、`platform` 256）、`cargo fmt --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`check-native-safety`、`npm run check:all && npm run build`（560 前端、162 IPC、1915 i18n、330/350 CSS）全部通过。
- **待验**：真实 WKWebView / WebView2 分页交互与冷启动/休眠首搜、Windows 主机编译与回归、真实 10 万目录与租约固定快照 RSS、外置/网络卷/iCloud/FSEvents 风暴、未覆盖格式（旧 `.doc`、`.pages/.numbers/.key`、扫描 PDF、Live Text）取舍。未提交、未推送。

### 2026-12-30 · 文件搜索分页落地（槽位排名、快照租约与双入口接入）

- **核心槽位排名（`src-tauri/crates/core/src/files.rs`）**：
  - 公开 `FileIndex::entry_at_slot`；新增 `search_slots_cancellable`（完整过滤后按既有评分/排序规则排名，只返回 `Vec<u32>` 槽位，保留非连续模糊命中，不允许落入 `limit < total` 的 trigram 预览截断）与 `recent_slots_cancellable`（完整最近排序槽位）；两者沿用每 1,024 候选取消检查。
  - 新增回归锁定：槽位结果与旧完整搜索/最近排序逐项一致（空查询、查询词、各类型筛选）、非连续模糊命中、取消；`entry_at_slot` 只在单页物化时调用。
- **分页租约与 IPC（新增 `src-tauri/src/file_paging.rs`、`src-tauri/src/tools.rs`、`src/ipc.ts`）**：
  - 常量：`DEFAULT_PAGE_LIMIT = 100`、`MAX_PAGE_LIMIT = 200`、`MAX_ACTIVE_LEASES = 2`、`LEASE_TTL = 30s`；游标 `v1.<lease_id>.<offset>` 不透明；租约固定 `Arc<FileIndex>`、revision、`PageSpec`（query / sensitivity / scope / filter_key）与完整槽位；LRU 淘汰、TTL 过期、格式非法或条件不匹配统一返回 `stale`，释放租约即释放旧快照引用。
  - `file_search` 改为返回 `FileSearchPage { rows, total, nextCursor, revision, stale }`，新增 `cursor` / `limit`；`home=preview` 保持 8 条、`total=null`、不建租约；`home` 空查询返回空页；文件子页与 `home=all` 走分页；首屏一次排名后只建一份租约、续页仅切片并物化当前页。
  - 空查询与查询词两条路径都先应用 `RecentFileFilter` 再排名，`total` 为完整过滤后数量；保留 `file_search_generation` 取消与 `begin_use` / `cancel_doze`；直路径保留 `resolve_direct_path` 既有语义（文件/前缀/目录子项），返回解析结果、`total = rows.len()`、无游标且不建租约。
- **前端分页（新增 `src/lib/filePaging.ts`、`src/hooks/useLauncher.ts`、`src/components/FileSearch.tsx`、`src/components/ResultList.tsx`、`src/App.tsx`、`src/locales/*.json`）**：
  - `FILE_PAGE_SIZE = 100`、`FILE_PREFETCH_ROWS = 40`、`FILE_PREFETCH_PX = 480`；`acceptFileRows` 只接受可显示且未出现过的路径；`isStalePage` 兼容 `stale` 标记与 revision 变化；`shouldPrefetchFilePage` 统一按键位与距底距离预取。
  - 文件子页改为累积分页（`fileNextCursor` / `fileTotal` / `fileLoadingMore` / `fileLoadMoreError`），查询、筛选或视图切换废弃旧会话与旧页；`stale` 自动从第一页重试一次；续页失败保留已加载行并用同一游标重试；分页行跳过前端二次模糊匹配，只做 `partitionRows` / 安全路径 / 去重；筛选统一下发后端，切换保留查询词并回到首项。
  - 主页「查看全部文件」复用同一协议与预取规则；首次展开显示加载提示，失败保留已有行并可重试；追加页不重置滚动。新增双语文案 `files.page.loading` / `files.page.retry`，分页列表 `aria-setsize` 使用 `total`。
- **实测（Apple M1 Pro / macOS 27.3 / Release，100k 合成索引，`file_paging_bench` 三轮；不含 IPC/WebView，详见 `docs/design/FILE_SEARCH_PAGINATION.md`「实施结果」）**：
  - 100k 索引估算 `18,603,686 B`，槽位 `400,000 B`；单页 100 行序列化载荷 `19,440–19,762 B`（约 19 KB）。
  - 首屏 P50/P95（三轮）：空查询最近 `13.46/14.48`、`11.82/12.38`、`11.88/12.66 ms`；`report`（6,250 命中）`32.30/38.55`、`34.27/43.45`、`27.12/29.05 ms`；`worker`（6,250 命中）`8.32/12.27`、`8.28/11.05`、`7.32/7.53 ms`；`a`（58,750 命中）`38.87/42.43`、`47.21/90.25`、`31.46/39.44 ms`（极宽单字符完整排名仍有波动，一轮 P95 超 50 ms）。
  - 续页（槽位切片 + 100 行物化 + 序列化）P50/P95 均为 `0.03–0.04 ms`；连续 20 页（2,000 行）总计 `0.58–0.63 ms`，单页 P50/P95 均 `0.03 ms`。
- **已通过门禁**：`cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline -- --test-threads=1`（`flickdash` 199 + 1 ignored、`browser-bridge` 19、`core` 514 + 集成 7/5/3、`geom` 10、`packages` 10、`platform` 256；首轮 `oauth_host` 一处偶发失败，单测与全量复跑均通过）；`cargo clippy --workspace --all-targets --offline -- -D warnings`；`cargo fmt --all -- --check`；`node scripts/check-native-safety.mjs`；`npm run check:all && npm run build`（前端 560、IPC 162、i18n 1914、CSS 330/350、lint/typecheck/contrast/SDK/CLI 全通过）。新增 `filePaging` 单测、分页渲染/失败重试回归、后端槽位等价/租约/筛选分页测试。
- **文档**：`docs/design/FILE_SEARCH_PAGINATION.md` 更新为已实现，记录实际参数、实现差异（直路径保留既有语义、主页展开同批交付、首展加载提示）与实测/待验。
- **待验**：真实 WKWebView / Windows WebView2 端到端（滚动/键盘跨页、快速键入取消、stale 重放、增量刷新期间旧列表稳定性）；Windows 主机复跑构建与测试；真实 10 万目录、外置/网络卷/iCloud、租约固定旧索引的 RSS 观测；10 万 / 20 万 / 30 万扩容评估仍待执行，`DEFAULT_MAX_ENTRIES` 保持 100,000。未提交、未推送。

### 2026-12-30 · 名称查询路径优化、启动与冷唤醒快照收口

- **查询路径（`src-tauri/crates/core/src/fuzzy.rs`、`files.rs`、`src-tauri/src/tools.rs`）**：
  - `CompactEntry` 新增覆盖路径 + 名称的 64 位字符 Bloom 预筛，查询先做子集判断；`matches_prepared_score` 保持完整 `matches_prepared` 的分数 / exact / 敏感度语义，改用线程局部复用缓冲、ASCII 栈上 DP 与单字符边界最优先路径，扫描阶段不再逐候选分配字符表；`Hit` 去掉 `positions`，只对最终 top-N 回算高亮位置。
  - 预览用 `select_nth_unstable_by` 取前 `limit`；最近列表以 `(modified, slot)` 预收主排序键并按小结果集 select、近全量排序选择路径，结果物化前预留容量；初始 trigram 构建复用每线程 gram 缓冲。
  - `Tools.file_search_generation` 每次请求递增，阻塞线程内每 1,024 个候选检查取消，被新键入覆盖时停止扫描并返回空结果，由前端既有 requestId / sequence 丢弃；未引入 debounce，避免人为增加键入延迟。
- **启动与冷唤醒（`files.rs`、`store.rs`、`tools.rs`）**：
  - 新增 `FDIX` v1 二进制快照（32 字节头：magic / version / generation / payload 长度 / FNV-1a 校验 + 紧凑条目 / arena / trigram / delta / 状态），解码校验偏移、字符边界、槽位范围；SQLite 设置 `file.index_generation` 在全量或差分事务内递增，快照 generation 匹配才采用。
  - `bootstrap_files`、`wake_file_index` 与 worker 休眠恢复统一快照优先，缺失/损坏/旧版本/generation 不匹配回退 `load_file_index + FileIndex::new` 并重写快照；完整扫描后同步写快照，增量 diff 后由单后台线程 250 ms 防抖异步写（100k 快照 19,823,970 B / 写入约 39 ms，不占增量刷新延迟）。
- **实测（Apple M1 Pro / macOS 27.3 / Release，两轮；详见 `docs/FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md`）**：
  - 100k 查询预览 P50/P95：`a` 11.52/11.89、11.50/11.66 ms（上一轮基线 69.04/69.66）；`fn` 1.27/1.42、1.26/1.40 ms；`report` 5.21/5.62、5.17/5.51 ms；`doc` 17.05/17.80、17.09/17.25 ms（基线 36.51/36.81）；`search-worker` 0.10/0.12、0.10/0.14 ms。完整召回 P50 30.98–45.92 ms，仍会物化 6,250–58,750 条，作为分页输入依据；最近预览 3.32/3.41、3.33/3.45 ms；100k 索引估算 18,603,686 B。
  - 100k 冷唤醒（open + load）：SQLite 回退总耗时 250.5/258.0、249.2/254.0 ms；快照路径 **32.7/33.2、32.9/33.9 ms**（相对同轮 SQLite 约 7.6×，相对上一轮记录的 207.6/212.5 ms 约 6.3×）；快照读取本体 32.4–32.5 ms P50。增量 30,165 项单叶刷新 1.16 / 1.03 ms，100k 单条更新 0.019 ms；正文 2,000 篇构建 462.9/460.0 ms、查询 0.06–0.86 ms P50，无回归。
- **自动化门禁**：`cargo test --workspace --offline -- --test-threads=1`（`flickdash` 191 + 1 ignored、`browser-bridge` 19、`core` 511 + 集成 7/5/3、`geom` 10、`packages` 10、`platform` 256）；`cargo clippy --workspace --all-targets --offline -- -D warnings`；`node scripts/check-native-safety.mjs`；`npm run check:all`（554 前端、162 IPC、1912 键国际化、330/350 CSS、threads/native-safety/contrast/SDK 10/10/CLI 10/10）；`npm run build` 全部通过。新增 `fuzzy` 评分等价/单字符边界、快照往返/损坏/版本/代次、最近列表取消、后台快照写入与 generation 相关测试。
- **分页评估**：仍建议作为下一批优先项，目标限定在文件子页与主页「查看全部文件」的完整结果路径；核心需先补“只排名不物化”的槽位 API，沿用取消与快照租约，先文件子页再主页展开，维持 10 万上限，分页后再测 10 万/20 万/30 万。详见 `docs/design/FILE_SEARCH_PAGINATION.md`「实施前评估」。
- **待验**：真实 UI 端到端（冷启动、休眠后首搜、快速键入取消）、真实 10 万目录与快照磁盘/后台写入长期影响、Windows 编译与真机回归、外置/网络卷、iCloud 占位、FSEvents 风暴、快照损坏/只读数据目录实机恢复；应用在增量 diff 后 250 ms 内退出会回退 SQLite（预期取舍）。未提交、未推送。

### 2026-12-30 · 增量索引重建原地化与 macOS 自建正文索引

- **增量索引重建（`src-tauri/crates/core/src/files.rs`、`src-tauri/src/tools.rs`）**：`FileIndex` 改为墓碑槽位 + 追加写入，新槽位 trigram 进入 `delta_trigrams`，路径序 `order` 懒构建（墓碑 ≥2,048 且 ≥25% 槽位时 compaction）；`refresh_authorized_dirs` 改为 `RefreshView` 差分规划，不再克隆全量 `HashMap<PathBuf, FileEntry>` 或重建整库；`FileIndexMemory` 改存 `Arc<FileIndex>`，worker 用 `snapshot_arc` + 规划后释放快照 + `Arc::make_mut` 原地 `apply_incremental`。旧实现保留为 `refresh_authorized_dirs_reference` 做差分测试。
- **自建正文索引（新增 `src-tauri/crates/core/src/content_index.rs`、`src-tauri/crates/platform/src/file_text.rs`、`src-tauri/src/file_content_index.rs`）**：独立 `content_index.sqlite3`（WAL）：`content_docs` + `content_fts`（FTS5 `trigram`，≥3 字符子串）+ `content_bigram`（CJK 单字/二元组 token，1–2 字中文查询）+ `content_state`（范围指纹 / complete / schema 版本，版本变化自动清空重建）。`normalize_body` 统一空白折叠 + Unicode 小写 + 256 KiB 字符边界截断。提取覆盖纯文本/代码/配置（≤1 MiB，UTF-8 / UTF-16 BOM）、zip 容器的 `docx/xlsx/pptx/odt`（≤32 MiB，自实现 stored/deflate ZIP 读取与 XML 文本节点抽取）、macOS `pdf`（运行时 `NSBundle.load` PDFKit + `PDFDocument.string`，新增 `objc2-foundation` `NSBundle` feature，无新 crate）。`ContentIndexer` 单后台线程队列：启动/改权后全量对账（只重提取 `mtime/size` 变化者，删除陈旧行，64 文件/8 MiB 分批 + 2 ms 让出），文件索引增量提交后投递 removed/upserted delta；Windows 不调度本地索引，保留 Windows Search COM。
- **查询接入（`src-tauri/src/file_contents.rs`）**：`file_content_search` 仅 macOS，在 `state.complete && signature 匹配` 时走本地 FTS → `authorized_document_hits` → 与 `FileEntry.modified/size` 一致性守卫（变更未重索引的条目不返回，不回退整文件二次读取）；否则回退原 Spotlight / `mdfind` 路径。新增后台数据目录 `content_index.sqlite3`。
- **实测（Apple M1 Pro / macOS 27.3 / Release，两轮；详见 `docs/CONTENT_INDEX_AND_INCREMENTAL_VERIFY.md`）**：
  - 增量：30,165 项目录单叶新增 1 文件后的增量刷新 **71.2–72.9 → 1.03 / 1.03 ms**（约 69×；克隆包装 1.66 / 1.94 ms）；100k 纯内存索引单条 `apply_incremental` 0.019–0.020 ms，构建 92.9 / 98.6 ms。
  - 正文（2,000 篇 / 7.14 MB 合成文本）：提取+规范化+FTS 写入 484.8 / 464.1 ms（4,126–4,309 篇/s），索引库 16.34 MB（约 2.29× 源文本），全量元数据差集扫描 0.96–1.01 ms，重开库+查询 P50 0.48–0.59 / P95 0.68–0.80 ms；单次查询 P50/P95：ASCII 子串 0.26–0.27 / 0.29–0.31 ms、中文 3 字 0.072 / 0.09–0.13 ms、中文 2 字 0.062–0.063 / 0.07–0.11 ms、代码标识符 0.76–0.79 / 0.87–0.95 ms、跨词短语 0.88–0.89 / 1.07–1.08 ms、ASCII 1–2 字符 LIKE 回退 6.5–7.2 / 7.2–27.4 ms。
- **已通过**：`cargo test --workspace --offline -- --test-threads=1`（flickdash 190 + 1 ignored、browser-bridge 19、core 506 + 集成 7+5+3、geom 10、packages 10、platform 256）；`cargo clippy --workspace --all-targets --offline -- -D warnings`；`node scripts/check-native-safety.mjs`；`npm run check:all` 与 `npm run build`（无前端改动）。
- **待验 / 取舍**：本文件数据为合成语料下 FTS 查询本体与后台吞吐，**真实 UI 端到端延迟未测**；本地索引 complete 后不再调用 Spotlight，v1 未覆盖的格式（旧 `.doc`、`.rtf`、`.pages/.numbers/.key`、扫描版 PDF、Live Text 图片等）会失去正文命中能力，需产品确认或补提取器；Windows 真机构建/回归待跑；真实目录权限、Spotlight 关闭、iCloud 占位、同秒同尺寸改写的过期窗口、10 万级首次全量正文构建耗时与 CPU/IO 影响待实测。未提交、未推送。

### 2026-12-30 · 文件搜索分页与索引扩容设计文档

- **新增设计稿**：[docs/design/FILE_SEARCH_PAGINATION.md](design/FILE_SEARCH_PAGINATION.md)，并在 [docs/design/LARGE_LISTS.md](design/LARGE_LISTS.md) 第 5 节加入入口。范围是文件子页与主页「查看全部文件」的完整结果分页，以及分页落地后的 10 万上限评估；主页 8 条预览、正文搜索与截图搜索不改。
- **关键决策**：
  - `file_search` 改为带不透明 `cursor` 的分页协议，返回 `rows / total / nextCursor / revision / stale`；保留预览单次 8 条与直路径单行语义。
  - 同一轮浏览固定一份不可变 `Arc<FileIndex>` 快照，首次请求做完整过滤排名（等价旧 `limit = len` 的全量模糊召回，避免误用 trigram 预览路径），只缓存排序下标 `Vec<u32>`，后续页按 offset 切片；租约上限 2 个、TTL 30 秒，LRU 淘汰与过期即返回 `stale`，前端丢弃旧页并自动从第一页重试一次。
  - 类型筛选统一放后端并先于分页；分页行不再由前端二次模糊匹配，前端只做安全/可显示校验与去重；筛选切换保留查询词并回到首项，逻辑序列与动作共用已加载行。
  - 10 万上限在分页验收前不变；分页完成后再测 10 万 / 20 万 / 30 万合成目录的内存、冷唤醒、首屏与翻页耗时，再单独决定是否上调。
- **实测与验证**：本次仅文档，无代码改动；未运行构建/测试门禁。
- **待办顺序**：① 核心完整过滤排名拆分与等价性测试；② `Arc` 快照 + 租约/游标注册表 + `file_search` 分页协议与调用方迁移；③ 文件子页前端累积分页、后端筛选、单一匹配源、跨页键盘/滚动与 stale 重试；④ 主页「查看全部文件」接入与双端实测；⑤ 按实测决定 10 万上限。未提交、未推送。

### 2026-12-30 · macOS 文件搜索三项补齐（getattrlistbulk / FSEvents / NSMetadataQuery）

- **目录枚举**：`src-tauri/crates/platform/src/fs_scan.rs` 的 macOS 分支改用 `getattrlistbulk`：64 KiB 线程局部缓冲、RAII `open(O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW)`、一次请求 name / objtype / modtime / error / datalength；解析畸形或 syscall 错误逐目录回退 `read_dir + symlink_metadata`；新增文件/目录/符号链接/隐藏/中文条目测试。Windows 与其他 Unix 分支不变。
- **FSEvents 增量监听**：新增 `src-tauri/crates/platform/src/fs_watch/macos.rs`，每个授权根一条 `FSEventStreamCreate`（目录粒度、`NoDefer | WatchRoot`、0.2 s latency、独立 dispatch queue），CoreServices/CoreFoundation 薄 FFI 读取 volume history UUID 与 event ID 游标；`MustScanSubDirs` / `UserDropped` / `KernelDropped` / `IdsWrapped` / `RootChanged`、history UUID 变化或 event ID 倒退触发全量重扫；普通事件按 ignored 组件过滤映射回原授权根并去重（上限 256 目录，超限走全量重扫）；流启动失败的根自动回退 mtime 轮询。`FsWatcher` 保留原 API，新增 `start_with_cursors` / `take_snapshot`（dirty、changed_dirs、needs_rescan、cursors）。
- **游标持久化与闭环**：`src-tauri/src/tools.rs` 新增 `file.fsevent_cursors`（`SavedWatchCursor { event_id, history_id }`）；在扫描前捕获缺失根的当前游标并随快照写入 SQLite（避免扫描/新增授权后关闭期间的变化丢失）；暖缓存恢复把保存游标交给 watcher 重放，发现可追踪根缺游标则触发一次全量重扫；全量/增量/cursor-only worker 路径均同步游标；修正 macOS 无 USN 游标时误触发全量重扫的条件。
- **正文搜索**：新增 `src-tauri/crates/platform/src/file_contents/macos.rs`，进程内 `NSMetadataQuery` 在独立 `NSOperationQueue` 上配置/启动并监听 `NSMetadataQueryDidFinishGatheringNotification`；使用参数化 `NSPredicate`（`kMDItemTextContent CONTAINS[cd] %@`）不拼接用户输入；读取 `NSMetadataItemPathKey`（回退 `NSMetadataItemURLKey`）；保持 12 秒 deadline、约 15 ms 取消检查、24 MB 输出上限与 `TimedOut` / `Cancelled` / `TooBroad` 语义；仅构造或启动失败返回 `Unavailable` 时回退 `/usr/bin/mdfind`（兜底表达式改为可工作的 `kMDItemTextContent == "*lowercased-escaped*"`）。`objc2-foundation` 启用 `NSMetadata` / `NSMetadataAttributes` / `NSPredicate` / `NSDate`，无新增 crate，主进程无新增 unsafe。
- **顺带发现并修正**：本机 macOS 27.3 上原 `kMDItemTextContent ==[cd] "*query*"` 在 `mdfind` 与 `NSMetadataQuery` 字符串解析器下都返回 0 结果（`mdfind` 的 `[c]` 还会出现与查询词无关的固定结果）；`CONTAINS[cd] %@` 实测正确（workspace 查询 `the` 4592 条、`文档` 32 条，大小写/重音由谓词处理）。兜底 `mdfind` 保持可用的无修饰通配表达式并转小写。
- **实测（Apple M1 Pro / macOS 27.3 / Release）**：同一 workspace 查询 `flickdash`：native `NSMetadataQuery` 1.50–1.61 s（2199 条），`mdfind` 1.50–1.65 s（2136 条）；小目录/空结果 native 1.48–1.61 s vs `mdfind` 1.41–1.47 s。回调内收集 2199 条路径约 45–90 ms（debug 构建，warm 约 47 ms），耗时由 Spotlight/mds 查询本体主导（本测试会话中 content 查询约 1.4 s 固定延迟，即使 0 结果）。因此本轮去进程化未复现先前 0.31–0.52 s 的绝对数值，且当前环境下进程启动开销消除不足以量化收益；需在空闲且具备真实权限的桌面环境复测。
- **改造前后复测（`docs/MACOS_FILE_SEARCH_PERF_VERIFICATION.md`，Release，两轮）**：新增可复现基准 `src-tauri/crates/platform/examples/search_improvement_bench.rs`。30,165 项合成树：目录枚举 71.4–72.2 → 33.8–34.1 ms（**2.1×**），全量扫描/建索引 156.9–159.8 → 117.1–117.3 ms（**1.34–1.36×**），单叶增量 72.6–73.6 → 71.2–72.9 ms（基本持平，索引重建主导）；4,096 目录监听：6 s 本进程 CPU 348.7–358.0 → 0.1 ms，最坏变更延迟 2,102–2,117 → 199.2–200.6 ms（**10.5–10.6×**）；workspace 正文查询 1,532.5–1,566.5 vs `mdfind` 1,515.2–1,539.7 ms（持平，mds 固定延迟主导），空目录查询 0.6–0.7 vs 50.5–50.6 ms（**70–79×**），且旧 `==[cd]` 表达式只返回 3 条（错误）。完整口径、结论、原始 JSON 与复现命令见该文档。
- **已通过**：`cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline -- --test-threads=1`（993 通过 + 1 ignored：flickdash 187、browser-bridge 19、core 512、geom 10、packages 10、platform 255）；`cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`；`node scripts/check-native-safety.mjs`；`npm run check:all && npm run build`（前端 554、IPC 162、i18n 1912、CSS 330/350、SDK / CLI / threads / contrast 全通过）。回归覆盖 `getattrlistbulk` 类型/隐藏/中文、FSEvents 路径变更/保存游标重放/history UUID、游标 JSON 往返、`NSMetadataQuery` 完成/取消入口/过期 deadline/谓词格式与 `mdfind` 兜底。
- **待验/边界**：Windows 真机编译与运行（本轮仅 macOS 本机，Windows 分支未改）；真实大目录（>10 万条目）、中文/长路径/非 UTF-8 路径、外置卷/APFS 压缩/网络卷、Full Disk Access/TCC 弹窗与拒绝、FSEvents 丢事件全量重扫、Spotlight 关闭/未索引目录、真实 UI 端到端延迟与长期内存/流稳定性。未改 UI 文案、无新增 Rust 用户文案；未提交、未推送。

### 2026-12-30 · 文件索引阶段 4：紧凑内存结构、空闲休眠与 SQLite 冷唤醒

- **紧凑内存索引**：`FileIndex` 从分散的 `String` / `Vec` 改为连续 `CompactEntry` 元数据数组 + 路径、文件名与折叠文件名单块字符串池，trigram posting 改为单块内存的 delta-varint 压缩表示；保留稳定排序、筛选与既有查询语义，并新增 `iter()` / `entry_at()` / `entry_name()` / `estimated_memory_bytes()`。
- **空闲休眠与按需唤醒**：窗口隐藏 5 分钟后释放内存索引（`FLICKDASH_FILE_INDEX_DOZE_MS` 可调，`0` 禁用），只保留 SQLite 快照、条目数与截断标志；窗口显示、文件搜索、截图搜索、改权及后台 USN 追更都会取消计时或先从 SQLite 重建索引再继续，后台刷新在休眠状态下也能增量追平。计时器与搜索并发时由索引锁内 generation 复核兜底，并新增 `cancelled_file_doze_generation_cannot_reach_sleep` 回归。
- **10 万条上限决策**：仍保留 `DEFAULT_MAX_ENTRIES = 100_000`。空查询会返回全量行，直接提高上限可能让 WebView 一次接收约 19 MB IPC 数据；应先完成文件搜索 UI 分页/游标，再评估提高上限，本次不以内存优化掩盖该传输瓶颈。
- **Windows 实测（Release，100,000 条合成索引）**：建索引中位数 **91.4 ms**；紧凑结构估算 **27,150,403 B（约 25.9 MiB）**，旧结构估算 **78,109,792 B**，内存下降 **65.2% / 2.88×**；普通预览查询 P95 **1.32 ms**；每次冷唤醒总计中位数 **255.5 ms**、P95 **272.9 ms**（SQLite 读取中位数 101.0 ms，重建中位数 154.5 ms）。30,000 条建索引 **29.2 ms**，估算 **7.79 MiB**（旧结构约 21.0 MiB）。
- **macOS 实测（Release，同规模合成索引）**：100,000 条建索引 **159.8 ms**；紧凑结构估算同为 **27,150,403 B**，旧结构 **77,309,792 B**，内存下降 **64.9% / 2.85×**；普通预览查询 P95 **3.93 ms**；冷唤醒中位数 **214.9 ms**、P95 **250.4 ms**。
- **口径说明**：以上为索引结构自身的堆内存估算，不含分配器元数据与整个进程 RSS；属于合成目录、暖缓存结果，不应替代真实用户目录的长期内存观测。
- **已通过**：macOS `cargo test --workspace --offline -- --test-threads=1`（980 通过 + 1 ignored）、`cargo clippy --workspace --offline -- -D warnings`、`npm run check:all && npm run build`；Windows Clippy、`npm run check:all && npm run build`、`cargo test --workspace --offline -- --test-threads=1`（上述 4 项既有 SSH `windows_keyring` 环境限制除外，分 crate 数量见顶部基线）；Windows 同步后针对新增休眠 generation 回归与根 crate Clippy 复跑通过。
- **待验/边界**：本轮未操作双端 GUI 做休眠后唤醒的实窗计时；Windows 非 NTFS 卷仍退回目录变更轮询；临时基准示例与并行任务改动未纳入本次提交。未提交、未推送。

### 2026-12-30 · macOS 文件搜索/索引性能评估（对照 Windows 新方案）

- **环境与口径**：Apple M1 Pro（8 核 / 16 GB）、macOS 27.3、APFS、Release 构建、暖缓存；合成目录 30,000 个短名 `.txt` + 165 个目录（15 组 × 10 叶 × 200 文件，深度 3），全量扫描/枚举 3 轮、增量 5 轮取中位数。Windows 数字沿用同日 `windows-pc` 同规模基线（新扫描 159.9 ms、增量 79.9 ms、旧扫描 3420.9 ms）。未触碰真实用户目录。
- **全量扫描/建索引（含 trigram，`scan_authorized_dirs_with`）**：macOS 当前实现中位数 **171.7 ms**（三次 171.7 / 175.7 / 168.3），与 Windows 新方案 **159.9 ms** 同一档（约慢 7%，硬件/文件系统不同，不据此推断严格比值；Windows 旧方案 3420.9 ms 的 21× 收益来自共享 core 改造，macOS 已同样受益：普通文件不再逐个 `canonicalize`、只对符号链接解析、trigram 并行构建）。
- **目录枚举单独耗时**：macOS 当前 `read_dir + 每项 symlink_metadata` 约 **69 ms**；`getattrlistbulk` 原型约 **34 ms**（约 **2.0×**），整条扫描/建索引 **137.0 ms**（三次 124.7 / 137.0 / 142.7，约 **1.25×**），且 `FileIndex` 与当前实现逐项相等（`same_entries=true`）。原型位于 `src-tauri/crates/core/examples/macos_file_index_bench.rs`，仅示例进程使用 FFI，未进产品代码。
- **单目录增量刷新**：macOS 当前 **80.1 ms**（77.1 / 88.1 / 80.1），与 Windows 新 USN 方案 **79.9 ms** 基本持平；macOS 没有 FRN/USN，靠 `FsWatcher` 每 2 秒递归 `lstat` 最多 4096 个目录找变化——4096 目录合成树单次 snapshot **120.4 ms**，即最坏约每 2 秒 6% 单核（`src-tauri/crates/platform/examples/watch_poll_bench.rs`）；Windows 新 USN 读取约 0.1 ms。
- **内存查询**：共享 core 的 10k Release 用例中位 **2.78 ms** / P95 **3.05 ms**（预算 20 ms）。30k 唯一文件名查询约 12.8 ms（trigram 候选不足 limit 时回落全量扫描的共享逻辑），宽前缀 1–2 字符查询 P95 可到 ~88 ms；此成本双端相同，非 macOS 专属瓶颈。
- **100k 紧凑索引同口径对照（当前代码）**：macOS `compact_bytes=27,150,403`（**27.15 MB**，与 Windows 复测的 27.15 MB 完全一致）、预览检索 P50 **1.683 ms** / P95 **1.790 ms**、冷唤醒（SQLite load + `FileIndex` rebuild）P50 184.3 ms / P95 **196.9 ms**。Windows 复测为预览 P95 **1.32 ms**、冷唤醒 P95 **273 ms**：Windows 只在预览检索一项快约 1.36×（少 0.47 ms，且跨机 CPU 未控制），紧凑索引内存相同，冷唤醒反而是 macOS 快约 28%。因此截图“Windows 比 macOS 更快”只成立在预览检索单项，不成立为整体“远远更高”；真正差距大的仍是平台专属的 USN 轮询（0.1 ms vs macOS 每 2 秒 120 ms 扫 4096 目录）与正文搜索（COM helper 24.9 ms vs `mdfind` 0.31–0.52 s）。
- **正文搜索（独立于名称搜索）**：macOS 目前每次查询为每个授权根启动 `/usr/bin/mdfind`；本机暖 Spotlight 实测空结果 **0.31–0.36 s**、5757 条结果 **0.46–0.52 s**（进程启动与查询固定成本占主导），对比 Windows 新原生 COM helper **24.9 ms** 差距约 13–20×。名称搜索不应改用 Spotlight；正文搜索若在意延迟，应改为常驻 helper 内的 `NSMetadataQuery`/MDQuery，或保留 `mdfind` 兜底。
- **结论与优先级**：macOS 名称搜索/索引当前已与 Windows 新方案同档，不需要重写索引；平台层优先补两项——① `fs_scan` 的 macOS 分支改用 `getattrlistbulk`（失败回退 `read_dir`），可再降约 20–30% 全量扫描；② `fs_watch` 的 macOS 分支用 FSEvents 事件流替换 2 秒 mtime 轮询（持久化 event ID 追更，`MustScanSubDirs`/丢事件时全量重扫），消除 4096 目录轮询的固定 CPU 并接近实时。正文搜索再考虑去 `mdfind` 进程。
- **GitHub 参考（已核对 README/许可证）**：`noahdunnagan/fsearch`（MIT，Rust；`getattrlistbulk` + rayon 并行目录遍历 + FSEvents 持久 event ID，名称查询约 0.05–0.1 ms；最贴近本需求的架构参考）；`seedds/EverythingMac`（MIT，Rust 引擎 + Swift UI；5.83M 条目全盘扫描 13.2 s、`report` 查询 7.4 ms，并行文件系统遍历 + FSEvents，派生自 `cardisoft/cardinal`）；`WangWLab/mfind`（Rust，FST 索引 + FSEvents，MIT/Apache 声明，适合索引结构参考）；`PierrunoYT/Anything` 与 `FuzzyIdeas/Cling` 为 GPL-3.0，只可参考产品行为、勿复制代码；`Zeevstern/sift-file-search`（MIT）尚早期、无持久化快照，不宜作性能参考。
- **三项补齐方案的成熟度与可借点**：① `getattrlistbulk` 自 macOS 10.10 起公开稳定，本项目 `libc` 已导出；`fsearch/src/walk.rs` 可借 256 KB 缓冲、`RETURNED_ATTRS`/`ERROR`/`OBJTYPE`/`MODTIME`/`FLAGS`/`DATALENGTH` 解析、`openat` 相对遍历、挂载点跳过、空目录预判、按目录精确预分配与约 8 线程后内核不扩展的结论；② FSEvents 自 10.5 起稳定；`notify` 9.0.1 的 FSEvents 后端已成熟（`MustScanSubDirs`/`UserDropped`/`KernelDropped`/`IdsWrapped` 与流重启续接），但公开配置没有跨进程启动的 `sinceWhen`；要像 USN 一样跨重启追更需要直接用 `FSEventStreamCreate`（`objc2-core-services` 0.3.2 或薄 FFI，参考 `fsearch/src/fsevents.rs` 的 0.5 s latency + NoDefer + event ID 重放，及 `EverythingMac` 的按卷 history UUID + event ID 校验、历史被替换/事件丢失时全量重扫）；③ `NSMetadataQuery` 在 Foundation 内；在独立 runloop 工作线程发查询并监听 `NSMetadataQueryDidFinishGatheringNotification`，在 platform 的 `objc2-foundation` features 中启用 `NSMetadata`、`NSPredicate`、`NSRunLoop` 即可（0.3.2 均已提供，无需新 crate）；`mdfind` 保留兜底。三者都不需要 Full Disk Access 才能用于用户主动授权目录，但受保护目录仍会触发 TCC 提示。
- **后续**：三项补齐（`getattrlistbulk` / FSEvents / `NSMetadataQuery`）已于同日落地并通过自动化测试，详见首条迭代记录；100k+ 真实目录、外置卷、权限弹窗等仍需实机验收。

### 2026-12-30 · 取色 HUD 减重与双色十字准星

- **HUD 减重**：`color_picker_hud.rs` 移除设备像素坐标行与 WASD / 斜杠键帽；复制、格式、取消、方向键移动、Shift / Space / Tab 四行紧凑排布。卡片高度从无最近色 403pt / 有最近色 437pt 降到 329pt / 361pt（约 -18% / -17%），英文最宽提示行仍完整落在卡片内。内部仍保留像素坐标用于逐像素移动、历史预览退出与协议校验，只是不再展示。
- **移动键收口**：`color_picker_helper.rs` 只把方向键映射为像素移动，保留按住重复；W / A / S / D 不再触发移动，与 HUD 提示一致。
- **双色十字准星**：macOS 用 CoreGraphics 生成 28pt（2x 56px）圆头准星图，深色描边 + 白色内芯并保持中心留空；Windows 按 `SM_CXCURSOR`（32–96px）生成同构 AND/XOR 光标，隐藏时恢复箭头。放大镜热点从纯白中心框改为同款双色十字线，在纯白或纯黑背景上都可见。
- **原生文案**：`zh-CN` / `en-US` 新增 `colorPicker.hud.format`（格式 / Format），`build.rs`、`NativeStrings` 与 `color_picker_hud` 测试同步扩容至 13 项；`check:i18n` 通过（1912 键对齐）。
- **已通过（macOS）**：`cargo check -p flickdash-platform -p flickdash --offline`、`color_picker` 10/10、`screen_overlay` 4/4（含自定义准星热点与尺寸）、`flickdash-platform` / `flickdash` Clippy `-D warnings`、`npm run check:i18n`、`npm run check:native-safety`。
- **待验**：Windows 主机编译与 `crosshair_masks` 单测；双端实窗确认准星视觉与 200% DPI、HUD 行距与中英文换行、WASD 禁用后的操作手感。双机屏幕分工约束下本轮未弹出真实覆盖层。

### 2026-12-30 · 取色性能复核与系统十字准星光标

- **性能复核（macOS，Release，采集路径）**：直接运行 `color_picker_probe`，进程 5.30 秒内完成 5 秒采样并取得 137 帧（约 27 fps，30 fps 目标下的调度实测）；进程 CPU 为 `0.05 s user + 0.03 s sys`，峰值 RSS 15.4 MB。探针只覆盖 ScreenCaptureKit 采集与 15×15 裁剪，不含 HUD 绘制与 WindowServer 合成；结合上一轮已修复的覆盖层整屏重绘和主线程同步检查，当前正常使用性能已不再是 helper 的 CPU 瓶颈。
- **Windows 路径**：没有常驻全屏流；每次轮询仅 `BitBlt` 指针周围 15×15 到复用 DIB，冻结后改从内存帧裁剪，成本和复杂度都低。
- **仍可优化的空间（未在缺少实窗时贸然改动）**：
  1. macOS 实时阶段仍以 30 fps 持续输出整屏设备分辨率帧，建议下一轮优先在 `Space` 冻结后暂停 SCK 流、恢复时重启，直接省掉冻结微调期间的采集与合成成本。
  2. 实时模式把 `SCStreamConfiguration.sourceRect` 收到指针周边并在移动时更新，可把每帧传输从整屏降到十余像素量级；但要实测 `updateConfiguration` 延迟、跨屏以及冻结时切回整屏的等待，避免用卡顿换带宽。
  3. 不建议在未量化前盲目降帧率或停流等鼠标静止；这会牺牲手感，收益也不一定超过局部裁剪。
- **十字准星**：`screen_overlay` macOS 的输入 shield 增加 cursor rect 与 `NSCursor::crosshairCursor()`，展示时记录并切换光标、隐藏时恢复上一个光标；卡片窗口不启用准星。Windows shield 窗口类改用 `IDC_CROSS` 并在显示时立即 `SetCursor`，隐藏时恢复 `IDC_ARROW`，卡片仍为 `IDC_ARROW`。使用系统光标，不增加全屏视觉窗或逐帧绘制开销。
- **已通过（macOS）**：`cargo check -p flickdash-platform --offline`、`screen_overlay` 3/3、`flickdash` 的 `color_picker` 10/10、`flickdash-platform` 与 `flickdash` Clippy `-D warnings`、`npm run check:native-safety`；Release 探针 137 帧 / 5.30 秒 / 15.4 MB RSS。
- **待验**：本机未安装 `x86_64-pc-windows-msvc` 交叉 target，Windows 光标改动需在 Windows 主机编译；双端均需实窗确认十字光标外观、冻结 / 恢复期间的保持、跨屏与退出后光标恢复，以及 macOS helper / WindowServer 的完整取色占用。双机屏幕分工约束下本轮未弹出真实覆盖层。

### 2026-12-30 · Windows 搜索与文件索引迁移前后性能实测（基准）

- **测试环境与方法**
  - 主机：`windows-pc`（Windows 本机，release 构建，`cargo run --release`），OS 文件缓存未清空（无管理员权限清缓存，双方同等条件，属暖缓存结果）。
  - 合成目录：`30,000` 个短文件名 `.txt` 文件 + `165` 个目录（150 个叶子目录 × 200 文件 + 15 个分组目录，深度 3），位于 NTFS 临时目录；创建耗时约 5.1–5.6 s。
  - 扫描/索引基准 3 轮取中位数；Windows Search 先各跑 1 轮预热，再测 5 轮取中位数。
- **实测结果（30,000 文件，release 暖缓存）**
  - **目录扫描 / 内存索引构建**：旧实现（`std::fs::read_dir` + 每文件 `std::fs::canonicalize`）**3420.9 ms** → 新实现（`GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)` 批量枚举 + 免普通文件 `canonicalize` + 并行 trigram 构建）**159.9 ms**，**21.39× 加速**。
  - **单文件变更后的索引刷新**：
    - 原版行为（旧慢速全量扫描 3420.9 ms + 全量 SQLite 重写约 91.8 ms）≈ **3512.7 ms**；
    - 新行为（NTFS 非提权 USN 读取 + 目录级增量刷新 + SQLite 差量写入）**79.9 ms**，相对原版约 **44× 加速**；其中 USN 读取仅 **0.1 ms**，SQLite 差量写入 **0.2 ms**，其余约 76.3 ms 为内存 `FileIndex` 重建。
    - 对比“新高速扫描 + 仍全量重扫/全表重写”的 **251.7 ms**，USN 增量仍是 **3.15× 加速**。
  - **Windows 内容搜索（同一 SQL，暖搜索索引）**：
    - 旧方案：`powershell.exe` + `ADODB.Connection`（`Search.CollatorDSO` 脚本），5 次样本 `186.3 / 189.9 / 182.0 / 211.2 / 181.7 ms`，中位数 **186.3 ms**；
    - 新方案：`flickdash.exe --flickdash-wsearch-helper`（stdin 传入 SQL，COM/OLE DB 直查），5 次样本 `27.5 / 24.2 / 24.9 / 25.1 / 24.6 ms`，中位数 **24.9 ms**，**7.48× 加速**，且 stderr 为空、退出码 0、stdout 输出真实路径。
    - 额外实测（中文 Windows）：旧 SQL 的 `System.ItemPathDisplay` 返回本地化显示路径 `C:\用户\Jerry\文档\...`（磁盘上不存在），改为 `System.ItemUrl` 后返回真实路径 `C:\Users\Jerry\Documents\...`，修复了旧实现的实际不可用问题。
- **基准中发现并顺带修复的增量瓶颈**
  - 初版增量刷新实测为 349.7–353.2 ms（仅 1.15–1.16×），拆解确认 `usn_read=0.1 ms`、`sqlite_diff=0.2 ms`，几乎全部耗在 `refresh_authorized_dirs_with` 对全量条目的排序（约 126–139 ms）和 `build_trigram_index` 重建（约 171–173 ms）。
  - 已在 `src-tauri/crates/core/src/files.rs` 优化：增量刷新保留既有条目顺序、只排序新增条目（去掉全量排序）；`build_trigram_index` 增加 ASCII 快路径（避免逐路径 `Vec<char>` 分配）并在 `paths.len() >= 4096` 时按 CPU 分块并行构建后按 doc_id 顺序合并（保持原有排序与匹配语义不变）。优化后 `FileIndex` 30k 重建从 173.2 ms 降至 **41.9 ms**，增量刷新从约 350 ms 降至 **79.9 ms**。
- **结论与边界**
  - 本次迁移的收益明确且显著：首次/全量建索引 **~21×**、文件变更后的增量刷新相对原版 **~44×**（相对新扫描全量重建 **3.15×**）、Windows 内容搜索 **~7.5×** 并修复中文 Windows 本地化路径错误；这些是移除了 PowerShell 进程启动、逐文件 `canonicalize`、全量重扫+全表重写、全量排序与单线程 trigram 重建等确定性 O(N) 开销的结果。
  - 未覆盖项：应用内 `tools.rs` 后台 worker 锁内 `FileIndex::clone()` 的少量开销未计入本次基准；仅测了短文件名 30k 合成目录（真实路径更长或含大量中文时 trigram 构建耗时可能上升）；未做 UI 交互端到端延迟测量；非 NTFS 卷仍退化为 mtime 轮询。
- **本轮验证**：macOS `flickdash` 183/183（1 ignored）、`flickdash-core` 496/496（另集成测试 7+5+3 全通过）、子 crate Clippy `-D warnings` 通过；Windows `flickdash` 181/181（1 ignored）、`flickdash-core` 492/492（另集成测试 7+5+3 全通过）、`flickdash-core`/`flickdash-platform`/`flickdash` Clippy `-D warnings` 通过。

### 2026-12-30 · Windows 搜索与双端文件索引三阶段优化（原生 COM Helper / 高速目录列举 / 非提权 USN 增量追更）

- **阶段 1（Windows 内容搜索去 PowerShell + 修复非英文路径）**
  - `src-tauri/crates/platform/src/file_contents.rs` + `src-tauri/src/lib.rs`：启用 `windows` crate 的 `Win32_System_Search` feature；在 `tauri::generate_context!()` 之前注册早期 helper 入口 `--flickdash-wsearch-helper`（`run_windows_search_helper_if_requested()`），由隔离轻量子进程通过 stdin 接收 SQL、直接调用 COM/OLE DB（`CLSID_COLLATOR_DSO` / `IDBInitialize` / `ICommandText` / `IRowset`）并以 `\0` 分隔流式输出真实路径，彻底替换每次启动 `powershell.exe` + `ADODB.Connection` 的旧实现，并保留按键防抖立即 `kill()`、12 秒硬超时与 24 MB 输出上限；helper 外层包 `catch_unwind`，崩溃或异常退出统一降级为 `SearchError::Unavailable`（`error.file_content.unavailable`），主进程零新增 `unsafe`。
  - 查询列由 `System.ItemPathDisplay` 改为 `System.ItemUrl`，新增纯函数 `path_of_item_url` 还原真实本地/UNC 路径，修复中文及非英文 Windows 因系统本地化显示目录名导致路径校验或打开失败的隐患。
  - `scripts/check-native-safety.mjs` 新增校验，确保 `file_contents::run_windows_search_helper_if_requested()` 始终位于 `tauri::generate_context!()` 之前。
- **阶段 2（高速平台目录列举 + 消除普通文件逐个 `canonicalize` + Windows 避坑）**
  - 新增 `src-tauri/crates/platform/src/fs_scan.rs`：Windows 优先调用 `GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)` + 64 KB 线程局部缓冲一次批量拿到文件名、大小、修改时间、属性、ReparseTag 与 NTFS 64 位 File Reference Number（FRN），不支持的卷（如部分 FAT/SMB）自动回退 `FindFirstFileExW(FindExInfoBasic | FIND_FIRST_EX_LARGE_FETCH)`；新增 `directory_file_id`（`FileIdInfo` 获取根目录 FRN）、`incurs_seek_penalty`（`IOCTL_STORAGE_QUERY_PROPERTY` 检测机械硬盘）与 `BackgroundPriorityGuard`（SSD 降为 `THREAD_PRIORITY_BELOW_NORMAL`，机械硬盘降为 `THREAD_MODE_BACKGROUND_BEGIN`）。
  - 补齐 Windows 目录扫描防坑规则：精确识别 Cloud Files 占位符重解析点（`0x9000_001A` 族，允许遍历 OneDrive 等云盘目录）并排除 Windows Sandbox 镜像 tag（`0x9000_1018`）与普通 symlink/junction；跳过 `%ProgramData%\Microsoft\Windows\Containers` 防止 `wcifs.sys` 内核句柄泄漏。
  - `src-tauri/crates/core/src/files.rs` 引入可注入 `DirLister` 与 `scan_authorized_dirs_with`，普通非符号链接条目免除逐文件 `std::fs::canonicalize`（仅 symlink / 非云盘重解析点执行 `canonicalize` 越界校验），并仅在目录项存在 `.flickignore` 时才打开读取忽略文件。
- **阶段 3（双端目录级增量刷新 + Windows 非提权 USN Journal 增量追更 + SQLite 差量持久化）**
  - 新增 `src-tauri/crates/platform/src/windows_usn.rs`：使用无需管理员权限的 `FSCTL_QUERY_USN_JOURNAL` 与 `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`（Windows 10 1709+）读取变更目录的 `ParentFileReferenceNumber`，内置纯函数 `validate_journal_window` 与 `parse_usn_v2_buffer`（含 20 万目录阈值上限与日志回绕 `UsnGap::Lost` 降级）。
  - `src-tauri/crates/platform/src/fs_watch.rs`：Windows NTFS 授权根改走轻量 USN 游标轮询（不再每 2 秒遍历 4096 个目录 mtime），非 NTFS 卷与 macOS 保留 mtime 目录变更收集，新增原子读取 `take_dirty_and_changed_dirs()`。
  - `src-tauri/crates/core/src/files.rs` 新增 `refresh_authorized_dirs_with`：只重列变更目录，未变更且 FRN 一致的既有子目录整棵子树原样保留，仅遍历新增或被替换（FRN 变化）的子目录；`src-tauri/crates/core/src/store.rs` 新增 `file_dir_ids` 表与事务化差量写入 `apply_file_index_diff`；`src-tauri/src/tools.rs` 与 `src-tauri/src/tools/file_access.rs` 接入冷启动秒载缓存后后台 USN 追平、运行期增量刷新及目录增删同步。
- **主线程非阻塞复核**：`file_content_search`、`file_search`、`file_roots_add_canonical`、`file_roots_remove` 均保持 `pub async fn` + `spawn_blocking`；冷启动与脏刷新（含 USN 读取、目录重列与 SQLite diff）全在独立后台线程 `flickdash-file-rescan` 执行，不阻塞主线程与搜索键入；`npm run check:threads` 通过。
- **已通过（macOS，2026-12-30）**
  - Rust 工作区单测：`flickdash` 183/183（1 ignored）、`flickdash-browser-bridge` 19/19、`flickdash-core` 496/496（含新增目录级增量刷新与 SQLite diff 回归）、`flickdash-geom` 10/10、`flickdash-packages` 10/10、`flickdash-platform` 244/244（单线程，含新增 `file_contents`、`fs_scan`、`windows_usn` 回归）。
  - `cargo clippy -p flickdash-core -p flickdash-platform -p flickdash-browser-bridge -p flickdash-geom -p flickdash-packages --all-targets --offline -- -D warnings` 0 警告通过（注：`flickdash` 根 crate 有一条既有无关生成代码警告 `MAGNIFIER_NATIVE_CATALOG` 未使用，未改动）。
  - `npm run check:all` 全项通过（554/554 前端、162/162 IPC、1911 键国际化、330/350 CSS、`check:threads`、`check:native-safety`、`check:contrast`、`check:sdk`、`test:cli`）与 `npm run build` 通过。
- **已通过（Windows，2026-12-30，`windows-pc` SSH 无界面命令行）**
  - 源码同步到 `D:\Project\flickdash` 后，原生 `cargo test --workspace --offline -- --test-threads=1`：`flickdash` 181/181（1 ignored）、`flickdash-browser-bridge` 18/18、`flickdash-core` 492/492、`flickdash-geom` 10/10、`flickdash-packages` 10/10、`flickdash-platform` 236/236 通过（另 9 项忽略；4 项既有 SSH 会话 `windows_keyring` 用例报 Win32 1312，与本次改动无关，此前已在交互桌面复跑 20/20）。
  - Windows 原生 Clippy：`cargo clippy -p flickdash-core -p flickdash-platform -p flickdash-browser-bridge -p flickdash-geom -p flickdash-packages --all-targets --offline -- -D warnings` 与根 crate `cargo clippy -p flickdash --all-targets --offline -- -D warnings` 均零警告通过。
  - **Windows Search 真机验证**：`WSearch` 服务运行中；在 `C:\Users\Jerry\Documents` 写入唯一标记探测文本后，实测确认 `System.ItemPathDisplay` 返回本地化显示路径 `C:\用户\Jerry\文档\...`（不可打开），而 `System.ItemUrl` 返回真实路径 `file:C:/Users/Jerry/Documents/...`；随后构建 `flickdash.exe` 并直接用 stdin SQL 调用 `flickdash.exe --flickdash-wsearch-helper`，返回退出码 0、stderr 为空、stdout 输出 NUL 结尾的真实路径 `C:\Users\Jerry\Documents\flickdash-wsearch-probe-20261230.txt`（探测文件已删除）。
  - **高速目录列举/FRN 真机验证**：新增真机集成测试 `fs_scan::tests::fast_listing_directory_frn_matches_directory_file_id` 通过，确认 `FileIdExtdDirectoryInfo` 批量枚举得到的子目录 FRN 与 `FileIdInfo` 一致。
  - **非提权 USN Journal 真机验证**：新增真机集成测试 `windows_usn::tests::live_unprivileged_journal_reports_changed_parent_frn` 通过，确认普通权限 `FSCTL_QUERY_USN_JOURNAL` + `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL` 能检测新建文件的父目录 FRN。
  - **未做/待验**：本次 Windows 验证仅走 SSH 无界面命令行，未操作外接屏 GUI；`npm run check:all` / `npm run build` 未在 Windows 重复执行（前端文件未变，已在 macOS 通过）。后续可在 Windows 交互桌面运行 `npm run app:dev` 做 UI 实窗抽验。

### 2026-12-29 · 取色隐患复核：移动采样饥饿、冻结拷贝与剩余性能边界

- **复核结论**：不能称为“完全优化”。上一批解决的是全屏重绘与同步阻塞，本轮继续检查又发现两处实际问题，并列出仍未消除的架构成本。
- **已修隐患**
  - `color_picker_helper.rs` 原来只在 `sample.point == pointer` 时更新 HUD。30 fps 采帧与 16 ms 轮询之间，鼠标持续移动几乎必然改变设备像素，导致新帧被大量丢弃、HUD 停顿到鼠标停下才跳变。现按采样帧自己的坐标显示最新样本，用 `(captured_at, point)` 去重；实时帧超过 500 ms 视为失联并清空预览，冻结帧不受时效影响。
  - macOS `copy_frame_rgba` 原来对整屏逐像素 `Vec::extend_from_slice`。现按行切块、一次处理一个 4 字节像素，并拒绝 `row_bytes < width * 4` 的畸形缓冲；新增 BGRA 换序、行填充与不透明 alpha 回归。
- **已通过（macOS，2026-12-29）**：`cargo test -p flickdash-platform --offline screen_capture::macos` 4/4、`cargo test -p flickdash --offline color_picker` 10/10；`cargo clippy -p flickdash-platform -p flickdash --all-targets --offline -- -D warnings` 通过；`cargo build -p flickdash --offline` 通过；`npm run check:native-safety` 通过。
- **仍存在的风险（未改或待实窗测量）**
  - ScreenCaptureKit 仍按整块显示器、设备分辨率、30 fps 输出；内置 Retina 约 24 MB/帧，5K/6K 更高，WindowServer/GPU 成本可能仍是下一主要瓶颈。若重启后仍卡，优先改指针周边局部区域采集或自适应帧率。
  - 跨显示器时在采样工作线程同步停旧流、建新流；最坏边界是停止等 2 s、启动等 10 s，正常通常较短，但跨屏瞬间可能卡顿。
  - 冻结期间只是忽略实时帧，底层整屏 30 fps stream 仍在运行，冻结微调时不会节省采集成本。
  - 冻结整帧仍占用一份整屏 RGBA 内存（内置 Retina 约 24 MB，5K/6K 更大）；拷贝已加速但仍是 O(全屏像素)。
  - 全屏透明输入 shield 虽不再重绘，但 WindowServer 仍需长期合成一个全屏透明窗口；这是输入接管方式的固定成本。
- **待验**：当前正在运行的 Dev 进程若启动时间早于最新二进制，必须先重启；随后需在真实屏幕验证持续移动、动态背景、Space 冻结、多屏切换、混合 DPI 与 10 分钟长跑，并记录 helper / WindowServer CPU。未推送。

### 2026-12-29 · macOS 取色卡顿定位与覆盖层性能修复

- **用户反馈**：macOS 实际进入全局取色后“卡得要死”。此前双端功能验收只覆盖采样、键鼠和文案，未测持续绘制时的主线程与 WindowServer 开销。
- **根因**：
  - `screen_overlay/macos.rs` 把全屏输入层和 372 px 视觉卡片画在同一个全屏透明 `NSWindow` 中；每次 HUD 更新都对整屏 `setNeedsDisplay(true)`，并在主线程同步 `displayIfNeeded`，Retina 下反复失效并重绘整块显示器 backing store。多屏时还会给非当前屏反复清空内容并重绘。
  - helper 工作线程每 16 ms 调一次 `Overlay::poll`，macOS 实现通过 `DispatchQueue::main().exec_sync` 强制等待主线程；主线程一被重绘拖慢，工作线程也跟着阻塞，放大卡顿。
  - HUD 每帧 225 个网格单元逐格创建 `NSColor` / `NSBezierPath`，绘制前还多次深拷贝整张 `Scene`；helper 即便像素和状态没变，也每 16 ms 重新分配并构建一次场景。
- **修复**：
  - macOS 覆盖层拆成两个窗口：全屏透明输入 shield 只接管键鼠、不再绘制；独立无边框、点击穿透的小卡片窗口只承载 HUD，移动或刷新时只失效 372×N 的卡片区域。焦点丢失改用 `NSApplicationDidResignActiveNotification` 驱动，`Overlay::poll` 不再跨线程同步等主线程。
  - 像素网格与无圆角填充改走 `CGContext`，避免逐格创建 AppKit 对象；绘制路径直接借用当前 `Scene`，卡片更新不再克隆三次。
  - helper 增加 `hud_dirty`，只在格式、冻结、复制状态或 15×15 像素网格变化时重建 HUD；新增卡片定位纯函数回归，覆盖贴边翻转、负坐标外接屏和卡片大于屏幕时不 panic。
- **实测与验证（macOS，2026-12-29）**：
  - `color_picker_probe` 在当前环境连续采样 5.89 秒，136 个样本，进程 CPU 约 `0.05 s user + 0.04 s sys`，说明 ScreenCaptureKit 采样本体不是卡顿主因；同段观察 `WindowServer` 有波动，仅作为后续观察项，不作为正式性能基线。
  - `cargo test -p flickdash-platform --offline -- --test-threads=1`：231/231 通过（含本批 2 个卡片定位用例）；`flickdash` 的 `color_picker` 9/9、`flickdash-core` 的 `color_picker` 13/13 通过。
  - `cargo clippy -p flickdash-platform -p flickdash --all-targets --offline -- -D warnings` 通过；`npm run check:native-safety` 通过；`cargo check -p flickdash-platform -p flickdash --offline` 通过。
- **待验**：本轮没有在代理会话里弹出全屏覆盖层。需在 Mac Dev 实窗复测取色时鼠标跟随、动态背景、冻结与跨屏手感，并用活动监视器对比 helper 与 `WindowServer` CPU；若仍偏高，下一步把 ScreenCaptureKit 从整屏 30 fps 输出改为按指针周边局部输出或降低无效帧重采样。Windows 未改动。本轮未推送。

### 2026-12-29 · 全局取色器第一、二期双端实窗验收与平台修复

- **实窗结论**：macOS（内建 Retina 屏，1512×982 @2x，隔离 Dev 与 helper 直连）和 Windows（Dell U2720QM，3840×2160 @200%，交互式桌面会话）的第一、二期主要链路均已实测通过；验证使用合成色块与临时配置，未修改用户 Dev 实例。
- **macOS 修复与验证**
  - 捕获分辨率改为读取 `CGDisplayCopyDisplayMode` 的设备像素（失败回退旧路径），Retina 下从逻辑 1512×982 修正为设备 3024×1964；HUD 坐标实测由 `X 0712` 修正为 `X 1424`。
  - 为 `CGWarpMouseCursorPosition` 的整点吸附增加 `fine_anchor` / `fine_offset`：冻结帧上 `d` / `→` 实测 `X 1424 → 1425 → 1426`，每次严格 1 个设备像素，颜色仍来自冻结帧。
  - 最近颜色预览只在坐标变化时退出，动态背景刷新不清除预览；动态调色板下 Tab 依次稳定预览 `#101820` / `#F2C94C` / `#2D9CDB`，移动后恢复实时采样。
  - 截图确认 HUD 放大镜、大号当前格式、两行次级格式、设备像素坐标、快捷键、冻结徽标、最近颜色高亮、复制成功 `Copied` 徽标；左键 / C / Enter、右键 / Esc、失焦取消与剪贴板 ack 失败均得到预期事件；下层合成调色板日志 0 事件。
  - 隔离主应用端到端：首次以 RGB 确认后 `color_picker.format=rgb` 与 `color_picker.recent` 写入 SQLite；重启后 HUD 直接以 RGB 启动并带回最近颜色；启动 helper 后 `kill -9`，父进程存活、主面板恢复并记录 `error.color_picker.helper_failed`。
- **Windows 修复与验证**
  - 定位到中文输入法在覆盖层吞掉字母 / 方向键（`WM_KEYDOWN` 收到 `VK_PROCESSKEY`）：在覆盖层消息线程调用 `ImmDisableIME(GetCurrentThreadId())` 后，WASD 与 C 均正常送达。
  - 定位到 helper 在 Tauri 初始化前启动，缺少 Per-Monitor DPI 感知，200% 缩放下会把 1 个逻辑像素量化成 2 个设备像素并造成坐标偏移：在 `Session::start` / `Overlay::show` 幂等开启 `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`，并将指针移动改为 `SetPhysicalCursorPos`；实测相同时 `d` / `→` 为 `1350 → 1351 → 1352`，Y 保持不变。
  - 交互式桌面 A–F 矩阵全部通过：实时 / 冻结 / 恢复、冻结下 1 px 移动、格式直选与 Shift 循环、C / 左键复制、Tab 最近颜色、右键 / Esc 取消、失焦取消、剪贴板 ack 失败（`error.clipboard.write_failed`）；合成调色板日志仅启动记录，确认无键鼠穿透。
  - 为取得可见 HUD 截图，临时移除了 `WDA_EXCLUDEFROMCAPTURE` 后重建并复核（冻结徽标、RGB 大号值、最近颜色、Copied 状态、2x 字体清晰）；随后恢复 WDA 产品代码并重建最终 debug 二进制。最终代码保留 WDA 排除，Windows 侧临时计划任务与进程已清理。
- **已通过（自动化门禁，2026-12-29）**：macOS `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline -- --test-threads=1` 958 通过 + 1 ignored（app 181 + 1 ignored、browser-bridge 19、core 494+7+5+3、geom 10、packages 10、platform 229）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 0 警告；`cargo check --release -p flickdash --features tauri/custom-protocol --offline` 通过；`npm run check:all && npm run build` 全绿（554/554 前端、162 IPC、i18n 1911 键对齐、CSS 330/350、native-safety、对比度、SDK 10/10、CLI 10/10、Vite 构建）；`git diff --check` 通过。
- **待验 / 限制**：真实系统剪贴板路径（本轮使用 `FLICKDASH_CLIPBOARD=memory`）；屏幕录制权限拒绝 / 撤权 UI；跨显示器切换与混合 DPI（本轮两台机器各自只在单屏内实测）；Windows 主机最终修改后的完整 `cargo test`；Release 安装包与安装后占用。macOS 本机 `x86_64-pc-windows-msvc` 交叉 target 未安装，交叉 check 改由 Windows 主机最终编译与实窗验证覆盖。

### 2026-12-29 · 全局取色器第二期：Space 冻结微调与最近颜色历史

- **可复用底层扩展**
  - `flickdash-core::color_picker`：新增 `Rgb8::parse_hex`、`RecentColors`（`parse` / `encode` / `record`，去重、最新在前、最多 8 个）、`PickerState::with_recent` / `selected_color` / `frozen` / `recent` / `history_index`；手势新增 `ToggleFreeze` / `NextRecent`，结果新增 `Freeze(bool)` / `RecentChanged(Option<usize>)`。冻结与历史预览只存在于纯状态机，不接触屏幕或原生类型。
  - `flickdash-platform::screen_capture`：新增 `FrozenFrame` 与 `crop_frozen`。`Session::freeze` 捕获当前显示器整帧（macOS 在 ScreenCaptureKit 回调中按行将 BGRA 转 RGBA 并保留行填充；Windows 用临时 DIB `BitBlt` 当前显示器），帧只驻留 helper 内存；冻结后 `pointer` / `latest_sample` / `move_pointer` 改为在冻结帧内映射与裁决，并按调用方传入的半径裁剪样本；`resume` 清空冻结帧回到实时流，`stop` / 切屏 / 异代帧会清理冻结状态与等待者。macOS 冻结等待 3 秒超时返回 `CaptureFailed`，失败由 helper 转稳定错误码并恢复主界面。
  - `flickdash-platform::screen_overlay`：`PhysicalKey` 增加 `Space`（macOS 49 / `VK_SPACE`）与 `Tab`（macOS 48 / `VK_TAB`）；同时修复 macOS 场景更新在并发合并时可能丢掉最后一次场景的问题（改为互斥待处理场景 + 主线程循环排空，`clear` 与 `update` 保持调用顺序）。
- **交互与 HUD**：`Space` 冻结 / 恢复当前显示器画面，冻结期间鼠标与 WASD / 方向键每次移动 1 个设备像素并在冻结帧上取样；`Tab` 在最近颜色与实时采样间循环，移动或新采样回到实时；左键 / C / Enter 复制当前预览（画面网格不可用时忽略确认，避免复制旧值）；HUD 增加“已冻结 / Frozen”徽标、最近颜色标题与最多 8 个色块（当前预览高亮），大号色值与两种次级格式均跟随预览色，并增加 Space / Tab 提示。
- **协议与持久化**：协议升级为版本 2，`StartConfig` 校验 `recent`（最多 8 个合法 `#RRGGBB`）并下发给 helper；`HelperEvent::Commit` 解析同时校验颜色格式与 `#RRGGBB`。父进程仅在剪贴板写入成功后以 `color_picker.recent` 持久化最近颜色，失败不写历史；helper 不接触剪贴板、设置或跨进程像素。`zh-CN` / `en-US` 新增 `colorPicker.freeze` / `frozen` / `recent` / `unfreeze`，`build.rs` 与 `native_strings.rs` 的原生文案表同步到 12 项。
- **已通过（macOS，2026-12-29）**：`cargo test --workspace --offline -- --test-threads=1` 957 通过 + 1 ignored（app 181 + 1 ignored、browser-bridge 19、core 494+7+5+3、geom 10、packages 10、platform 228）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 0 警告；`cargo check --release -p flickdash --features tauri/custom-protocol --offline` 通过；`npm run check:all && npm run build` 全绿（前端 554/554、IPC 162/162、i18n 1911 键对齐、CSS 330/350、native-safety、对比度、SDK 10/10、CLI 10/10、Vite 构建）。
- **已通过（Windows 目标交叉检查）**：`cargo check -p flickdash-platform --target x86_64-pc-windows-msvc --offline` 与同目标 `cargo clippy --all-targets -- -D warnings` 通过；覆盖 Windows 冻结帧捕获、`Space` / `Tab` 键位与覆盖层代码编译，未在 Windows 主机链接运行。
- **待验（实窗，尚不能视为通过）**：macOS Dev（Ghostty，内建屏）与 Windows 实机：`Space` 首次冻结是否在静态 / 动态画面都能在超时内拿到整帧、冻结后放大镜与像素值准确（含 Retina / 混合 DPI）、边缘裁剪、冻结下鼠标移出 / 移回与 WASD 钳制、`Space` 恢复实时、`Tab` 最近颜色循环与高亮、复制成功后的 `color_picker.recent` 跨会话持久化与 8 项去重、失焦取消与会话清理；以及第一期已列出的权限、不穿透、焦点恢复、helper 被杀降级等实窗项。双机屏幕分工约束下未在代理会话里触发真实覆盖层。
- **下一步**：待用户确认后进行 macOS / Windows 实窗验收；若无界面问题，可再评估最近颜色管理（清空 / 收藏 / 搜索）以及更大放大镜复用的 API 边界。本轮未提交、未推送。

### 2026-12-29 · 全局取色器第一期：可复用底层、完整 HUD 与键鼠交互

- **可复用分层**
  - `flickdash-core::color_picker`：纯色彩转换、格式枚举、`PickerState` 状态机、方向 / 格式 / 确认 / 取消输入结果和剪贴板提交状态；不接触屏幕、窗口或原生类型。
  - `flickdash-platform::screen_capture`：提供 `Session::start(radius)`、`pointer`、`latest_sample(radius)`、`move_pointer` 与 `ScreenSample`。调用方按需传入采样半径，不再写死取色器的 7 px；macOS 通过 `SCShareableContent` 保存显示器列表，指针跨屏时停止旧流并为目标显示器重建 `SCStream`，回调按 stream id 与 generation 丢弃旧屏 / 停止后的迟到帧；Windows 继续按当前 monitor 使用复用 DIB 局部采样。
  - `flickdash-platform::screen_overlay`：提供全屏透明事件层、独立透明视觉卡片与数据驱动 `Scene`；平台实现独立消费真实鼠标 / 键盘事件并把失焦转成 `FocusLost`。macOS 支持从 worker 线程请求主线程建窗，并在捕获完成、激活覆盖层前记录当前前台应用；正常结束时只在实际由 helper 占前台时恢复，用户主动切走时不抢回。Windows 使用显示覆盖层前的前台窗口，退出时仍在 shield 占前台时恢复。该层不含取色业务，后续原生放大镜可直接复用。
  - `src-tauri/src/color_picker_hud.rs` 只把 `PickerState` 与像素网格组合成通用 `Scene`；`src-tauri/src/native_strings.rs` + `build.rs` 从 `src/locales/*.json` 生成原生文案目录，不维护第二份 Rust 文案表。
- **第一期交互**：HUD 含 15×15 放大镜与中心框、当前格式大号色值、其余两种格式、设备像素坐标、全部快捷键提示、状态徽标；全屏透明事件窗口接管取色期间的鼠标与键盘，不再穿透到下层应用。左键 / C / Enter 确认当前格式，右键 / Esc 取消，仅 Shift 循环 HEX → RGB → HSL，1 / 2 / 3 直选，WASD / 方向键每次移动 1 个设备像素；失焦取消会话。Windows 另对 shield / card 尝试设置 `WDA_EXCLUDEFROMCAPTURE`，避免自身进入 GDI 采样（旧系统调用失败时仍保留原有几何避让，实窗待验）。
- **格式记忆与复制回执**：默认 HEX，上次格式写入现有 SQLite 设置 `color_picker.format`；helper 只发送版本化 JSON 协议（`Start` / `Format` / `Commit` / `Ack` / `Cancelled` / `Error`），不接触剪贴板。主进程校验格式与 `#RRGGBB` 后写入系统剪贴板，只有真实写入成功并回执后 HUD 才显示“已复制 / Copied”，失败返回 `error.clipboard.write_failed`；helper 崩溃、超时或非法输出仍统一降级为 `error.color_picker.helper_failed`。
- **权限与焦点交接**：macOS 先启动屏幕捕获再显示覆盖层，避免首次屏幕录制授权弹窗抢占已经激活的取色窗口；父进程隐藏主面板并归还前台后，helper 才在激活覆盖层前记录当前前台应用，正常结束后仅在 helper 仍占前台时恢复，用户主动切走或系统接管焦点时不抢回。Windows 同样由覆盖层线程在显示前记录前台窗口，且只在 shield 仍占前台时恢复；原生窗口句柄不跨进程。
- **文案与配置**：`zh-CN.json` / `en-US.json` 同步内置命令说明、8 个原生 HUD 文案与全部取色 / 剪贴板错误码；`check:i18n` 通过。
- **已通过（macOS，2026-12-29）**：`cargo test --workspace --offline -- --test-threads=1` 951 通过 + 1 ignored（app 180 + 1 ignored、browser-bridge 19、core 491+7+5+3、geom 10、packages 10、platform 226）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 0 警告；`cargo check --release -p flickdash --features tauri/custom-protocol --offline` 通过；`npm run check:all && npm run build` 全绿（前端 554/554、IPC 162/162、i18n 1907 键对齐、CSS 330/350、native-safety、对比度、SDK 10/10、CLI、Vite 构建）。
- **已通过（Windows 目标交叉检查）**：`cargo check -p flickdash-platform --target x86_64-pc-windows-msvc --offline` 与同目标 `cargo clippy --all-targets -- -D warnings` 通过；覆盖 Windows 覆盖层、焦点目标解析与捕获代码编译。未在 Windows 主机链接运行。
- **待验（实窗，尚不能视为通过）**：macOS Dev（Ghostty，内建屏）：权限允许 / 拒绝 / 撤权、全屏事件层确实消费点击与键盘且不穿透、左键只确认、右键 / Esc 取消、Shift / 1 / 2 / 3 / WASD / 方向键、复制成功态、跨显示器切换重建流与 HUD 重定位、退出后焦点恢复、覆盖层不进入采样且无残留；Windows 实机：GDI 采样、全屏 shield 与卡片层级、不穿透、混合 DPI / 多屏、真实键盘与剪贴板、焦点恢复、helper 被杀后的面板恢复。双机屏幕分工约束下未在代理会话里触发真实覆盖层。
- **第二期**：`Space` 冻结画面微调与最近颜色历史尚未开始。本轮未提交、未推送。

### 2026-12-29 · 取色崩溃根因修复与原生能力进程隔离

- **Release 影响结论**：会。崩溃发生在新功能自带的原生取色代码里（ScreenCaptureKit / CoreMedia 手工桥接），不是 Dev 模式专属，正式版执行同一路径同样可能被系统信号直接结束；仅靠 `catch_unwind` 或全局 panic hook 接不住 `SIGBUS` / `SIGSEGV`。
- **已修根因**：`Session::start` 的 `SCShareableContent` 完成回调参数是 +0 借用对象，旧代码在回调外按自有对象释放导致 `objc_release` SIGBUS；现改为回调内 `Retained::retain` 后转移所有权。`CMSampleBufferGetImageBuffer` 是 +0，旧代码多调用一次 `CFRelease`；已去掉。两处均由真实 `DiagnosticReports` 与独立探针定位。
- **结构性兜底（`src-tauri/src/color_picker.rs`）**：主进程不再调用原生 `Session` / `Overlay`，而是启动同可执行文件的 `--flickdash-color-picker-helper` 子进程，stdout 只接受 `picked:#RRGGBB` / `cancelled` / 白名单 `error:error.color_picker.*`；480 秒超时强制结束并回收，主程序退出时也会清理仍存活的 helper；helper 启动失败、被信号杀死、超时、输出缺失或畸形都恢复主面板并发 `launcher://notice`（`error.color_picker.helper_failed`）。新增安全码同步 `zh-CN` / `en-US`。
- **隔离实现（`src-tauri/src/color_picker_helper.rs` + 平台层）**：helper 在 Tauri 启动前识别参数并直接走原生取色，`catch_unwind` 包住 worker；macOS helper 初始化 `NSApplication`（Accessory，无 Dock 图标）并运行自身事件循环，结束后 `terminate`；Windows 继续使用独立覆盖层消息线程。复制的颜色只由主进程写系统剪贴板。
- **防复发约束**：新增 [原生能力隔离与崩溃降级](NATIVE_SAFETY.md)；`AGENTS.md` 将屏幕捕获、覆盖层、全局输入钩子、无障碍自动化、OCR/编解码及 `unsafe` FFI 列入必须进程隔离的范围；新增 `scripts/check-native-safety.mjs` 并接入 `npm run check:all`，校验 Release 禁止 `panic = "abort"`、父侧零 `unsafe`、helper 参数与早期入口、helper `catch_unwind`、主进程 `unsafe` 白名单。`src-tauri/Cargo.toml` Release profile 改为 `panic = "unwind"`，后台 worker panic 只结束该任务。
- **已通过（macOS，2026-12-29）**：`cargo test --workspace --offline -- --test-threads=1` 941 通过 + 1 ignored（app 173、browser-bridge 19、core 488+7+5+3、geom 10、packages 10、platform 226；新增 `color_picker` 协议与 helper 被 `SIGBUS` 杀死后父进程存活的单测 2/2）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 0 警告；`cargo check --release -p flickdash --features tauri/custom-protocol --offline` 通过；`npm run check:all && npm run build` 全绿（554/554 前端、162 IPC、1899 键 i18n 对齐、330/350 CSS、对比度、SDK 10/10、CLI 10/10、native-safety OK、构建 371 ms）。Swift 最小探针确认独立 AppKit `finishLaunching` + `run` 可由 `terminate` 正常退出（`stop` 不会结束 run，故 helper 采用 `terminate`）。
- **已通过（Windows 目标交叉编译）**：`cargo check -p flickdash-platform --target x86_64-pc-windows-msvc --offline` 通过，覆盖 Windows helper 的 `prepare_helper` / `run_helper_loop` / `finish_helper` 与覆盖层代码编译。
- **失败（环境限制，非代码）**：macOS 上交叉 `cargo check -p flickdash --target x86_64-pc-windows-msvc --offline` 在 `ring` 构建脚本处失败（找不到 `assert.h`，本机缺 Windows C 工具链/头文件），未完成 Windows 主机侧整包交叉检查；需在 Windows 实机复跑。
- **待验（需用户在场/双端实机）**：macOS Dev 实窗点击取色：权限弹窗 / 已授权采样、覆盖层跟随、左键复制、右键取消、多屏、再点一次不残留；在取色会话中人为结束 helper 或让其启动失败时，主面板必须重新出现并显示「取色组件未能正常运行，主程序不受影响」且主进程存活；Windows 实机取色全流程、helper 隔离与混合 DPI；Release 安装包实测。因当前指针位于 Dell 外屏且双机屏幕分工约束，未在代理内触发实窗覆盖层。本轮未提交、未推送。

### 2026-12-29 · 全局取色器首版（内置命令 + 双端原生采样与覆盖层）

- **核心（`flickdash-core::color_picker`）**：`Rgb8` / `Hsl` / `ColorFormat` / `ColorGrid` / `OverlayModel`，HEX / RGB / HSL 三种输出与 sRGB↔HSL 往返；7 个单测覆盖主色、灰阶、色相环绕、RGBA 网格与热点像素。
- **平台（`flickdash-platform::color_picker`）**：macOS 用 ScreenCaptureKit 按显示器取设备分辨率 BGRA 帧（`showsCursor=false`，30 fps，单流，`CGBitmapContext` 不参与），从帧内切出 15×15 设备像素；覆盖层是无边框、忽略鼠标事件、置顶的 `NSWindow`，自绘放大格、中心框、色块与 HEX/RGB/HSL 文本，位置相对指针偏移 26 pt 并夹在屏幕工作区内，靠几何避让保证自身不出现在采样区。Windows 用 `BitBlt` 把指针周围 15×15 物理像素拷进复用 DIB（屏幕 DC 不绘制光标），覆盖层为独立线程上的 `WS_EX_TOPMOST|TOOLWINDOW|NOACTIVATE|TRANSPARENT` 窗口，`StretchDIBits` + `DrawTextW` 绘制。指针位置与左右键均用系统查询轮询，不安装钩子、不抢占焦点。
- **宿主（`src-tauri/src/color_picker.rs`）**：`builtin:color-picker` 在同一条激活入口启动；先校验能力再隐藏面板，采集与轮询在 worker 线程（16 ms），采样与当前指针偏差 >2 pt 时丢弃旧帧；左键把最新 HEX 写入系统剪贴板并停留 1.4 s，右键取消，5 分钟自动结束；迟到失败走 `launcher://notice` + 稳定码 `error.color_picker.*`。
- **界面与文案**：`src/locales/zh-CN.json` / `en-US.json` 新增 `builtin.color-picker.title/description` 与 3 个错误码；`Artwork.tsx` 新增 `color-picker` 图标与命令映射（`artwork.test.mjs` 通过）。
- **已通过（macOS 本机）**：`cargo test --workspace` 939 通过 0 失败（含新增 core 7 项、platform 2 项）、`cargo clippy --all-targets -- -D warnings` 0 警告；对 Windows 目标交叉 `cargo check -p flickdash-platform` 与 `cargo clippy -p flickdash-platform --all-targets -- -D warnings` 0 警告（整包因 `ring` 需目标 C 工具链未能交叉链接）；`npm run check:all`（含 i18n 1897 键对齐、IPC、CSS 预算）与 `npm run build` 通过。Swift 探针在本机验证过 SCK 帧率（4K@2x 30 fps）、`CGEvent` 与 `NSEvent` 坐标换算、覆盖窗口尺寸约束。
- **实窗反馈修复（2026-12-29 18:xx）**：dev 首次点击取色出现「弹了权限框后窗口直接消失」。根因：隐藏面板后 `Session::start()` 在等 `SCShareableContent` 回调，首次请求会弹屏幕录制授权框，旧 5 s 超时先返回 `CaptureFailed`，错误只发到已隐藏的面板，用户看不到。现在：授权等待放宽到 120 s（`startCapture` 10 s）；失败会 `eprintln` 具体 `NSError` 并把面板重新显示以呈现 `error.color_picker.permission_denied` 文案（含系统设置路径与重启提示）；`-3801` 或在失败后 `CGPreflightScreenCaptureAccess` 为 false 一律归为权限错误；同时在按钮从按下变松开后才开始接受「取色/取消」点击，避免打开取色的那一次点击被误判为确认。
- **崩溃排查与修复（18:22–18:35）**：dev 点击取色后进程直接消失（`DiagnosticReports/flickdash-2026-12-29-182005.ips`）。崩溃在 `Session::start` 释放 `Retained<SCShareableContent>` 时的 `objc_release`（SIGBUS）：`getShareableContentWithCompletionHandler` 回调参数是借用对象（+0），旧代码在回调外按自有对象释放，属过度释放。现改为在回调内 `Retained::retain` 后再把所有权交给等待线程。修复后用新增探针 `cargo run -p flickdash-platform --example color_picker_probe` 复测又发现第二处：`CMSampleBufferGetImageBuffer` 是 get 规则（+0），旧代码多调用了一次 `CFRelease`，导致 CoreMedia `sBufFinalize` 崩溃；已去掉。探针现可 5 s 稳定取到 15×15 采样（138 帧）并正常 `stop` 退出（exit 0）。
- **待验（未运行）**：macOS 实窗取色全流程（权限弹窗、放大镜跟随、边缘夹取、多屏、点击复制、右键取消、面板隐藏后首帧干净）；Windows 实机全部路径（GDI 采样、覆盖层窗口与点击穿透、混合 DPI、剪贴板）。首版**未实现**：会话内切换输出格式（三格式同屏显示，仅复制 HEX）、Esc 取消、颜色历史/收藏（P1）。本轮未提交、未推送。

### 2026-12-29 · 商店真实链路双端验证、代理环境变量与 Windows AppContainer 插件 ACL 修复

- **真实商店链路（客户端）**。`src-tauri/src/store_cmd.rs` 新增 `#[ignore]` 网络测试 `live_signed_registry_fetch_verify_install_and_uninstall`：从默认地址拉取已发布签名索引（内置生产公钥验签）→ 解析 → 下载 `hello-flickdash-0.1.0.zip` → 校验 sha256/size → 截断归档被拒、篡改索引 `error.store.signature_invalid`、去签名索引 `error.store.signature_required` → `Registry::stage_verified` + `commit_verified` 安装进临时数据目录 → 读取安装后的权限/域名元数据 → `uninstall` 后目录与记录均清空。手动触发：`cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib store_cmd::tests::live_signed_registry --offline -- --ignored --nocapture --test-threads=1`（debug 与 `--release` profile 均跑）。
- **隐藏自检（`FLICKDASH_SELFTEST_STORE=1`）**。`selftest.rs` 在隐藏自检中加入商店步骤（`store_cmd::selftest_live_store`）：真实拉取 → 验签 → `search_extensions` → `install_archive` → 启用 → 重建索引 → 以 no-view 会话运行 `plugin:hello-flickdash/hello` → 等待 `System.showHud` 标题 `Hello from Flickdash Store!` 与 `Finished` → 卸载并确认命令与插件目录消失。双端 `SELFTEST OK`，输出 `signed store live chain verified: hello-flickdash 0.1.0`。
- **代理环境变量**。`src-tauri/Cargo.toml` 为 `ureq` 打开 `proxy-from-env`（零额外依赖）：商店/图标/插件网络请求现在遵循 `ALL_PROXY`/`HTTPS_PROXY`/`HTTP_PROXY`（及小写）。原因：Windows 侧环境 `HTTPS_PROXY=http://127.0.0.1:3067`，PowerShell 走代理返回 200，而 ureq 直连 `raw.githubusercontent.com` 反复超时（10060 / timed out reading response）。限制：ureq 2.12 不处理 `NO_PROXY`，也不读取 macOS/Windows 系统代理设置（仅环境变量）。
- **Windows AppContainer 安装后授权修复**。隐藏自检在 Windows 暴露：商店安装的 `hello-flickdash` 运行时 `EPERM ... open '...\data\plugins\hello-flickdash\hello.js'`。根因：插件在 `plugin-staging` 解包后 `rename` 进 `data\plugins`，Windows 保留原处继承的 ACL（无容器 SID ACE），父目录已存在的同名 ACE 不会再传播到新目录；此前仅首次启动前已存在的插件（或重启后首次 spawn 传播）可用。新增 `windows_sandbox::grant_plugin_read_access`（插件根目录 + 整棵目录树逐项授予容器只读 ACE），`plugin::refresh_locked` 在 Windows 且沙箱开启、`enabled == Some(true)` 且可信根校验通过后调用，失败返回 `error.plugin.sandbox_unavailable`；`sandbox.rs` 重新导出。macOS 无此路径。
- **已通过（macOS）**：debug 与 `--release` 的 live 商店单测 1/1（2.29–2.37 s）；隐藏自检（含商店步骤）`SELFTEST OK` / `exit=0`；`cargo test --workspace --offline -- --test-threads=1` 930 通过 + 1 ignored；`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 Windows 目标 `flickdash-platform` clippy 0 警告；`npm run check:all && npm run build` 通过。
- **已通过（Windows，SSH 原生 PowerShell + 交互会话计划任务）**：live 商店单测 debug 与 `--release` 1/1；隐藏自检（交互桌面会话、`FLICKDASH_SELFTEST_STORE=1`）`SELFTEST OK` / `signed store live chain verified: hello-flickdash 0.1.0` / `exit=0`；workspace 测试与既有基线一致（app 171 + 1 ignored、core 477、platform 223 通过，4 项 `windows_keyring` 原生用例在 SSH 会话仍为 1312 已知失败）；workspace clippy `-D warnings` 0 警告。临时计划任务与脚本已清理。
- **Windows 交互式会话复跑**：通过计划任务在用户登录桌面会话运行 `cargo test -p flickdash-platform --offline windows_keyring -- --test-threads=1`，20/20 通过（含 `windows_keyring_logic` 与原生用例），退出码 0；此前 SSH 会话下 4 项报 Win32 1312 属会话环境限制。任务与临时脚本已清理。
- **待验（需用户在场/真实界面）**：Tauri 实窗商店 UI 的安装/更新/卸载点击、权限确认弹框与未签名索引的界面文案；`FLICKDASH_ALLOW_UNSIGNED_REGISTRY=1` 的实机豁免；更新失败（断网/截断）在商店 UI 的完整回滚展示（`store_interop` 3/3 已过）；Windows Terminal / VS Code 嵌套启动与多版本 Node。本轮未提交、未推送。

### 2026-12-29 · 双端全局取色器技术评估

- [完整评估与 PoC 计划](COLOR_PICKER_FEASIBILITY.md)。已核对本地 `e311821` 及工作树的命令、热键、剪贴板与窗口入口，实查 PowerToys 固定提交、xcap 发布源码和 Apple SDK 捕获 API 的版本标注。建议内置命令复用现有入口，用轻量原生覆盖层，先对比 Windows GDI 局部采样和 macOS ScreenCaptureKit 的移动区域与单屏局部读回。
- **macOS 与 Windows 构建、实窗及性能均待验**。本轮仅调研，无功能改动。下一步按报告做双端 PoC，重点验证合成像素颜色、混合 DPI、覆盖层排除、点击与焦点、TCC 与旧版部署兼容，再决定 MVP 支持范围。

### 2026-12-29 · 双端隐藏态内存实测、macOS 高刷开关与 Windows WebView2 挂起降内存

- **变更范围（双端源码已同步，未提交、未推送）**
  - `src-tauri/src/high_refresh.rs` 与 `src-tauri/crates/core/src/settings.rs` 新增 macOS 实验设置 `appearance.high_refresh`（`"true"` / `"false"`，默认关闭），非法值返回 `error.setting.invalid_high_refresh_flag`。开启时通过 `WKPreferences._features` 类方法与 `respondsToSelector:` 保护关闭私有偏好 `PreferPageRenderingUpdatesNear60FPSEnabled`，关闭时恢复默认上限，并支持 `FLICKDASH_HIGH_REFRESH` 环境变量覆盖诊断。设置变更后调用 `apply_all` 立即同步到全部已打开 WebView 窗口（主面板、设置、便签、预览）。
  - `src/settings/settings.ts`、`src/components/settings/GeneralPage.tsx`、`src/components/SettingsView.tsx`、`src/locales/zh-CN.json`、`src/locales/en-US.json` 在设置通用页增加仅 macOS 显示的开关「跟随显示器刷新率」，默认关闭，标注实验性并立即生效，同时接入设置搜索索引与重置默认值。
  - `src-tauri/src/webview_suspend.rs`、`src-tauri/Cargo.toml`、`src-tauri/src/lib.rs` 在 Windows 下主面板隐藏满 5 秒后依次执行 `SetIsVisible(false)`、`SetMemoryUsageTargetLevel(LOW)` 与 `TrySuspend`，显示前执行 `SetIsVisible(true)`、`SetMemoryUsageTargetLevel(NORMAL)` 与 `Resume`。支持 `FLICKDASH_WEBVIEW_SUSPEND=0` 关闭对照及 `FLICKDASH_WEBVIEW_SUSPEND_DELAY_MS` 调整宽限时间。非 macOS 之外通过 `#[cfg(not(target_os = "macos"))]` 裁剪 `on_show` 消除 clippy `dead_code` 告警。
  - 新增全进程内存采样脚本 `scripts/webview-memory.sh`（macOS，`footprint` + `rss`，含全部 `com.apple.WebKit.*` 辅助进程）与 `scripts/webview-memory.ps1`（Windows，进程树遍历全部 `msedgewebview2.exe` 的 WorkingSet 与 Private）。
  - 原生渲染评估结论已归档于 `docs/NATIVE_RENDERING_ASSESSMENT.md`（参考项，暂不实施）。

| 项目 | 预期 | macOS | Windows |
| --- | --- | --- | --- |
| 代码门禁与构建 | 零警告、全绿 | **已通过**。`cargo clippy --workspace --all-targets --offline -- -D warnings` 0 警告、`cargo test --workspace --offline` 全通过、`npm run check:all`（554/554 前端、162/162 IPC、1892/1892 i18n、330/350 CSS、对比度、SDK 10/10、CLI 10/10）、`npm run build`、Release（`--features tauri/custom-protocol`）1m11s | **已通过**。`npm run build` 297ms、`cargo clippy --workspace --all-targets --offline -- -D warnings` 0 警告（含 `webview_suspend.rs`）、Release（`--features tauri/custom-protocol`）2m12s |
| macOS 高刷 Release rAF 探针（内建屏 120 Hz，120 帧） | 开启后帧间隔跟随 120 Hz | **已通过**。默认 `mean=16.59 / p50=17 / p95=19 / min=6 / max=19 ms`；`FLICKDASH_HIGH_REFRESH=1` 为 `mean=8.34 / p50=8 / p95=10 / min=6 / max=11 ms`。新版 Release 启动日志打印 `high refresh enabled=true for the web view` 且无崩溃 | 不适用（WebView2 无 60 fps 上限） |
| Release 隐藏态全进程内存（基准） | 统计主进程与全部 WebView 辅助进程 | **已测**（`scripts/webview-memory.sh --seconds 20 --visible`）。hidden 20s 总 `phys_footprint` **79,729 KiB（约 77.9 MiB）**（主进程 26,624 KiB，3 个 WebKit 辅助进程 53,105 KiB），visible **84,192 KiB**，hidden-again **89,312 KiB**，退出后残留 `0 (of 3)` | **已测**（交互计划任务，同版 Release `FLICKDASH_WEBVIEW_SUSPEND=0` 对照）。20s 总 WS **376.48 MiB** / Private **222.44 MiB**（6 个 `msedgewebview2.exe` 占 WS 343.69 / Private 214.50 MiB，其中 `gpu-process` Private 120.32 MiB）；60s 总 WS **378.32 MiB** / Private **216.20 MiB** |
| Windows WebView2 挂起降内存 A/B（`webview_suspend.rs`） | 隐藏 5s 后进入低内存与挂起，不残留子进程 | 不适用 | **已通过**（交互计划任务，`FLICKDASH_DEBUG=1` 均返回 `memory target low ok=true` 与 `suspend done hr=Ok(()) ok=true`）。20s 总 WS **317.89 MiB**（-15.6%）/ Private **183.21 MiB**（-17.6%）；60s 总 WS **55.51 MiB**（wv2 仅 24.06 MiB，**-85.3%**）/ Private **181.52 MiB**（**-16.0%**，`gpu-process` Private 降至 84.77 MiB）；唤醒后 3s WS 154.42 / Private 255.96 MiB；二次隐藏 15s WS 140.68 / Private 192.95 MiB 且再次挂起成功；退出后残留子进程 `0` |
| Windows 挂起后热键唤醒首帧与输入就绪 | 物理热键下唤醒迅速且输入框立即可用 | 不适用 | **待验**。交互计划任务无前台焦点下，对照与开启两组均在测试触发器日志出现 `input did not become ready`，需用户在真实桌面用物理热键对比开启与 `FLICKDASH_WEBVIEW_SUSPEND=0` 的体感及 `ready in` 耗时 |
| macOS 高刷开关 UI 实时切换与外屏拖动 | 设置页开关立即生效、60 Hz 外屏兼容、功耗无异常 | **待验**。需用户在设置通用页实窗切换开关、观察滚动流畅度与功耗，并验证跨不同刷新率显示器表现 | 不适用 |

- **环境备忘**。CLI 回归 `cli/test/cli.test.mjs:199` 在与 `cargo test` 并行抢 CPU 时偶发超时，单独重跑 `npm run test:cli` 通过（10/10）。Windows 临时计划任务与 5 个临时脚本/结果文件已清理。

### 2026-12-29 · 离线可自动验证收口与窗口布局/国际化修复

- **双端代码修复与同步（Git 哈希一致，未提交、未推送）**。
  - `src/components/WindowLayoutView.tsx`：移除外层圆角边框与卡片底板，修复底部悬浮底栏处边框裁切；将 `window.preview.bounds` 改为传入 `{ frame, workArea }`。
  - `src/locales/zh-CN.json`、`src/locales/en-US.json`：修复 `window.preview.bounds` 末尾缺少 `{workArea}` 占位符的问题（扫描确认两者无其他同类遗漏）。
  - `src-tauri/src/state.rs`：为 `builtin:window-layout` 补充关键词「窗口管理」与「window management」。
  - 以上改动已按 CRLF 同步到 Windows `D:\Project\flickdash`，双端 `git hash-object` 一致（`WindowLayoutView.tsx` `fc8429a4`、`zh-CN.json` `28a084d6`、`en-US.json` `6a4c7a5e`、`state.rs` `15db6c95`）。

| 项目 | 预期 | macOS | Windows |
| --- | --- | --- | --- |
| 前端全量门禁与构建（`npm run check:all && npm run build`） | 零警告、全绿 | **已通过**。554/554 前端、162/162 IPC、1889/1889 i18n、330/350 CSS、550 graded / 980 preset 对比度、10/10 SDK、10/10 CLI，构建 305 ms | **已通过**。同量级全绿，构建 300 ms |
| Rust 工作区测试（`cargo test --workspace --offline -- --test-threads=1`） | 零失败 | **已通过** 930/930（`flickdash` 171、`browser-bridge` 19、`core` 481 + 7 + 5 + 3、`geom` 10、`packages` 10、`platform` 224，含此前环境异常的 `recognizes_synthetic_image_with_apple_vision` 已恢复通过） | **部分通过**。`flickdash` 171、`browser-bridge` 18、`core` 477 + 7 + 5 + 3、`geom` 10、`packages` 10、`platform` 207 + 独立复跑 `windows_keyring_logic` 10/10 通过；4 项原生 `windows_keyring` 用例在 SSH 会话返回 Win32 1312，9 项 `windows_sandbox::probe` 保持 ignored（桌面探针此前已通过） |
| Rust 静态检查（`cargo clippy -p flickdash --all-targets --offline -- -D warnings`） | 零警告 | 随此前工作区门禁通过，本轮仅改前端与文案 | **已通过**（原生 PowerShell） |
| 插件运行时、兼容矩阵与静态对等（`plugin-runtime/test`、`smoke.mjs`、`plugin-compat.mjs`、`verify-windows-parity --static-only`） | 零失败、0 残留子进程 | **已通过**。运行时 111/111、smoke、兼容 11 条（0 异常/0 残留）、静态对等 72/72 | **已通过**。运行时 111/111、smoke、兼容 10 条（0 异常/0 残留）、静态对等 72/72 |
| 导入端到端合成回归（`raycast-import-e2e.mjs`） | 预览无副作用、冲突跳过、加密拒绝 | **已通过** 21/21 | **已通过** 21/21（原生 PowerShell） |
| 合成浏览器回归（`scripts/home-browser.mjs dist`，Chromium 161） | 列表虚拟滚动、筛选、错误隔离、滚动条正常 | **已通过**。`check`、`link-filter`、`emoji`、`errors`、`scrollbar`、`clipboard`、`file-types`、`file-large`、`desktop`、`memory`（50 轮节点 397→397）、`quicklink`、`wake`（P95 0.5 ms）、`file-scroll`（3×601 帧 P95 16.7–16.8 ms、0 慢帧、0 空白） | 待外屏确认后补测原生 WebView2 |
| 窗口布局与子视图空态/错误态抽查（Chromium `dist/`，中文 locale） | 无外框裁切、`window.preview.bounds` 完整、零控制台错误与未处理 IPC | **已通过**。`WindowLayoutView` 浅深色 `borderTopWidth=0px`、`borderRadius=0px`、边界文本完整；`clipboard-disabled`、`clipboard-empty`、`snippets-empty`、`notes-empty`、`bookmarks-empty`、`packages-empty`、`uninstall-empty`、`store-404`、`store-empty`、`files-empty` 均零错误 | 待外屏确认后复测 |
| Mac 内建屏窗口定位（`visible-guard.sh` + `capture-panel.sh`） | 主面板落入内建屏且未触碰 Dell | **已通过定位**。Space 6 `(-1116, 278) 720×461`；因未带 Vite dev server 的裸 debug 二进制不含前端产物，画面为黑屏，视觉核对由上述 `dist/` Chromium 截图完成 | 不适用 |

- **待决策项（第 6 批）**。`src/App.tsx:792` 对除设置/引导外的主面板统一固定 460 px 高度，与 `docs/design/UI_PARITY_STANDARD.md` W1–W3（短结果自适应高度）存在差异，本轮保持现状待用户在场确认是否改造。
- **待用户回到电脑前处理**。① 从 Dell U2720QM 实体菜单确认当前输入为 Windows HDMI 及自动选源设置，随后补测 Windows 实窗 UI 对照与 WebView2。② 双端物理热键冲突、真实中文输入法候选窗与选词、焦点恢复。③ 隔离桌面真实系统剪贴板、图片采集、暂停/排除及焦点变化自动粘贴取消。④ Mac 实窗文件预览（A→B 复用、Esc、撤权拒绝）与「窗口管理」搜索实窗抽查。⑤ 第 5 批签名商店远端下载安装/更新回滚、Windows 嵌套终端与多版本 Node。⑥ 第 6–9 批多缩放/材质/滚动条全状态对照、真实窗口移动与多显示器工作区、开机自启与托盘生命周期。⑦ 第 10 批物理热键 P95 ≤50 ms 与长期运行稳定性。⑧ 第 11 批授权真实 OAuth/服务及 4 项 `windows_keyring` 原生用例。⑨ 第 12 批最终 Release 打包（需按最新修复重打双端安装包）、干净安装、覆盖升级、卸载与磁盘占用测量。

### 2026-12-29 · 第 4–11 批自动化补验与 Mac 内建屏真机复测

- **双端代码修复与同步**。`src-tauri/src/lib.rs` 在 `FLICKDASH_WINDOW_BUILTIN=1` 时跳过 `center_on_pointer`，避免指针位于 Dell 外屏时将主面板拉离内建屏。新增 `place_window_on_builtin_if_requested` 接入 `src-tauri/src/settings_window.rs`、`src-tauri/src/note_window.rs`、`src-tauri/src/preview_window.rs`，且置于 `hide_window` 之前，定位失败时保留主面板可见。`scripts/home-browser.mjs` 更新 `link-filter` 与 `emoji` 两处已过时的图标选择器断言，改按 `FilterGlyphs` 单色 SVG 校验。5 个文件已按 CRLF 同步至 Windows，`git hash-object` 双端一致。
- **双端自动化门禁（本轮新增实测）**。最终修订后双端 `npm run check:threads`、`cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib --offline -- --test-threads=1`（各 171/171）与 `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash --all-targets --offline -- -D warnings` 全部通过。

| 批次与项目 | 预期 | macOS | Windows |
| --- | --- | --- | --- |
| 4. 文件搜索、授权与预览回归（`tools::tests::` + 前端 3 个用例文件） | 空根目录拒绝、撤权隔离、文档与文本预览边界、键盘与隐私策略正确 | **已通过**。Rust 15/15，前端 56/56 | **已通过**。Rust 15/15，前端 56/56，原生 PowerShell |
| 4–6 / 10. 合成浏览器回归（`scripts/home-browser.mjs dist`，Chromium 161，`raw 1,410,841 B / gzip 446,005 B`） | 列表虚拟滚动无空白、筛选互斥、错误隔离、图标与滚动条拖拽正常 | **已通过**。`check`、`clipboard`、`file-types`、`file-large`（挂载 51/99/52/53）、`file-scroll`（3×601 帧 P95 16.7–16.8 ms，0 空白）、`errors`、`desktop`、`scrollbar`、`memory`（50 轮节点 397→397）、`quicklink`、`wake`（P95 0.6 ms）、`link-filter`、`emoji` 全部通过 | 本轮仅在 Mac Chromium 复跑合成构建；Windows 原生 WebView2 待按外屏确认后复测 |
| 5. 商店签名与更新回滚回归（`store_interop`） | CLI 打包与 Rust 验签一致，篡改与截断回滚保留旧版与撤权状态 | **已通过** 3/3 | **已通过** 3/3，原生 PowerShell |
| 7–9. 窗口布局、危险确认、动作、设置、托盘与生命周期回归 | 布局与确认纯逻辑、上下文动作、设置与托盘菜单模型正确 | **已通过**。前端 103/103，`tray::tests::` 7/7 | **已通过**。前端 103/103，`tray::tests::` 7/7，原生 PowerShell |
| 8. 导入端到端合成回归（`raycast-import-e2e.mjs`） | 预览无副作用、冲突跳过、加密归档拒绝 | **已通过** 21/21 | 未在 Windows 重跑 |
| 10. 万条匹配基准（`home_bench --release`） | 1 万条本地匹配 P95 ≤ 20 ms | **已通过**。`empty` 2.43/3.09 ms、`wide` 10.03/10.65 ms、`zh` 1.88/2.09 ms、`alias` 9.01/9.63 ms、`miss` 1.29/1.40 ms、`reorder` 2.81/3.41 ms | **已通过**。`empty` 2.33/2.51 ms、`wide` 8.01/8.24 ms、`zh` 1.64/1.74 ms、`alias` 7.14/15.36 ms、`miss` 1.47/1.70 ms、`reorder` 6.52/7.42 ms |
| 11. 离线 OAuth PKCE 回归（`oauth_offline_fixture`） | 校验 state、并发刷新折叠、吊销清理且不泄漏密钥 | **已通过** 5/5 | **已通过** 5/5，原生 PowerShell |
| 2 / 4 / 6 / 8. Mac 内建屏隔离 Dev 实窗抽查（Ghostty + `FLICKDASH_WINDOW_BUILTIN=1` + 内存剪贴板/凭证） | 全部窗口落在内建屏，核心视图无空白且关闭后主面板仍响应 | **部分通过**。已实拍并核对主面板 `(-1116, 278) 720×461`、计算器 `12*34=408`、悬浮便签 `(-946, 388) 380×241` 开关、设置 `(-1146, 218) 780×581` 浅深主题与 8 个分类切换、原生红色关闭按钮关闭并重开主面板、Emoji 网格、合并进程/监控卡片、窗口布局模拟预览（识别 2 块屏幕）。预览窗口实窗与物理热键/中文候选窗仍待验 | **待验**。需先确认 Dell 外屏显示 Windows HDMI 输入后再做实窗补验 |

- **UI 巡检新记录（留第 6 批统一评估）**。单条结果（如「打开设置」）时主面板仍保持 `src/App.tsx:792` 固定的 460 px 高度，下半区留白较大；`窗口布局模拟预览` 外层圆角边框在面板底端被悬浮底栏处裁切；主面板输入「窗口管理」未命中「窗口布局预览」而落入回退动作。
- **未动项与待验**。临时 Mac Dev 会话与 Ghostty 进程已退出。未提交、未推送。剩余需人工或外部条件的真机项集中为：确认 Dell 物理输入、双端物理热键冲突与真实中文输入法候选窗、隔离系统剪贴板与自动粘贴、Mac 预览窗口与真实目录授权/撤权、第 5 批签名商店远端下载安装与回滚、第 6 批双端多缩放/材质/滚动条全量对照、第 7–9 批真实窗口移动/开机自启/托盘生命周期、第 10 批物理热键延迟与长跑、第 11 批授权真实服务与 4 项 Windows 系统凭证用例、第 12 批最终打包升级卸载。

### 2026-12-29 · 第 3 批剪贴板、自动粘贴与隐私回归

| 项目与步骤 | 预期 | macOS | Windows |
| --- | --- | --- | --- |
| Rust 剪贴板回归。运行 `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib --offline tools::clipboard:: -- --test-threads=1` | 默认关闭，暂停和排除先于内容读取；来源或剪贴板版本变化时取消粘贴；合成 SQLite 中的图像预览和保留规则正确 | **已通过** 6/6 | **已通过** 6/6，原生 PowerShell |
| 前端剪贴板回归。运行 `node --test src/__tests__/clipboardHistory.test.mjs` | 过滤、去重、置顶、禁用态和图片尺寸正确 | **已通过** 18/18 | **已通过** 18/18，原生 PowerShell |
| 系统剪贴板与自动粘贴。使用隔离桌面和合成文本、PNG，分别验证采集、预览、恢复、暂停、排除及焦点变化时取消 | 只采集合成且允许的内容，粘贴仅送到原目标窗口 | **待验**。需要隔离的系统剪贴板，自动粘贴按本机辅助功能授权验证 | **待验**。需要隔离的登录桌面与系统剪贴板，实窗检查前须先核对 Dell 显示 Windows HDMI 输入 |

- 本轮无产品代码修复。SQLite 和 PNG 夹具留在各端仓库的 `.git/acceptance-clipboard/` 下。下一次桌面联调一起补验第 2 批真实热键与中文候选窗、第 3 批系统剪贴板和自动粘贴。

### 2026-12-29 · 双机显示链路排查

| 项目与步骤 | 预期 | macOS | Windows |
| --- | --- | --- | --- |
| 双机在线。查看系统显示报告，回查 WindowServer、Windows System 和 Kernel-PnP 事件 | Dell U2720QM 显示 Windows 的 HDMI 画面，Mac 测试窗口在内建屏 | **已确认显示链路**。内建屏在线，Dell 仍被枚举为主屏。约 08:40 有显示模式重新枚举记录 | **已确认显示链路**。系统识别 Dell 的活动 HDMI 链路。08:36–08:38 有会话解锁和输入事件，所查窗口没有匹配到显示器断连记录 |
| 显示器实际输入与自动选源 | 外屏持续显示 Windows | **待验**。系统报告无法读取 Dell 当前选源 | **待验**。需从 Dell 实体菜单核对当前输入和自动选源，才能继续定位切屏原因 |

- 全局协作规则已固定 Windows 使用外屏、Mac 使用内建屏，覆盖 UI 展示、截图、真机测试与桌面自动化。Mac 测试主面板可用现有 `FLICKDASH_WINDOW_BUILTIN=1`，其他窗口单独核对位置。确认物理输入后继续桌面验收。
- 本次仅检查显示链路和日志，补充验收记录。

### 2026-12-29 · 双端验收第二批与设置窗口复验

- 两端在阶段一的 \`b9deb64\` 未提交统一基线上增量修复。使用 Dev 模式，macOS 在 Ghostty 启动，Windows 在已登录桌面的 PowerShell 启动。临时配置留在仓库内，使用内存剪贴板、内存凭证、合成编辑器文字和两份合成预览文本。Windows 的 WebView 验证通过本机回环，窗口点击和前台焦点通过登录桌面会话验证。
- 目标仍为 \`main\`、\`settings\`、\`note\`、\`preview\`。设置与便签打开已有窗口时复用同一标签；预览必须有当前授权，撤权或授权版本变化时取消显示。未新增主面板命令类型、上下文动作或子视图。关闭只针对当前独立窗口，主面板继续常驻。

| 项目与步骤 | 预期 | 原表现及修复 | macOS | Windows |
| --- | --- | --- | --- | --- |
| 全局热键与焦点。聚焦合成编辑器，注入默认系统热键；主面板空查询按 Esc | 呼出并聚焦搜索，Esc 恢复原应用 | 无需改动热键注册。macOS 首次自动化后续按键让面板失焦，重新注入热键后核对就绪、收起和前台记录 | **已通过（注入键）**。⌘Space 触发全局事件，搜索已就绪，Esc 走焦点恢复，前台仍为测试 TextEdit | **已通过（注入键）**。Ctrl+Space 经系统热键呼出，Esc 恢复到同一合成编辑器窗口 |
| 搜索与键盘导航。输入 emoji、上下移动、回车进入；切换 K/P、Esc、空 Backspace；Mod+, 打开设置 | 同一目标 ID、浮层互斥，Esc 只处理一层 | 未改主面板分发；按现有默认返回模式复测 | **已通过**。搜索、Enter、⌘P→⌘K、Esc 关浮层、空 Backspace、⌘, 已在实窗观察。上下键具体 ID 未单独采样 | **已通过**。WebView 里观察上下键目标 ID、Enter、Ctrl+K/P 双向互斥、Esc 清查询及关浮层、空 Backspace、Ctrl+, |
| 中文输入法。组合态 Enter/Esc，旧式键码 229；设置搜索 Ctrl+F 后输入「隐私」 | 组合态保留给输入法，候选提交不执行命令或误关闭 | Windows WebView 复现设置搜索吃掉组合态 Enter。设置搜索接入共享组合态判断，同时拦住重复导航和长按 Esc 误关窗；增加纯逻辑回归 | **部分通过**。组合态回归通过；真实候选窗、选词及物理热键待验 | **部分通过**。WebView 注入组合态 Enter/Esc/229 已通过，普通 Esc 清查询；真实候选窗、选词及物理热键待验 |
| 设置窗口。由主面板打开，切换设置页，点原生关闭，重开 | 显示内容、复用窗口、关闭后主面板仍响应 | Windows 同步创建 WebView2 时，画面未加载且后续 IPC 超时。设置 IPC、主页命令、托盘和插件入口统一把构建交给后台 | **已通过**。快捷键打开、页面可见、实际点击红色原生关闭钮及 Esc 关闭 | **已通过**。5 次切页始终复用一个设置窗口；实际点击右上角 × 后窗口退出，主面板 IPC 正常 |
| 浮动便签。打开、再开、关闭 | 正常渲染、只保留一个浮窗 | Windows 同类同步调用复现无页面且 IPC 超时。构建移到后台，复用与原生显隐保留 | **待真机复测**。编译和门禁已通过 | **已通过**。合成空便签窗口显示、复用、关闭，主面板随后响应 |
| 文件预览。授权合成目录，从 A 切到 B，Esc 关闭 | 授权内读取，并在同一个窗口切换内容 | 原来在 UI 线程构建；另外已实际复现首份能渲染而第二份不更新。改为后台构建，显示前重核授权版本；预览窗口只补本地事件订阅与退订权限，卸载时退订 | **待真机复测**。编译和门禁已通过 | **已通过**。未授权文件拒绝；授权后 A→B 保持相同窗口 ID，B 正确显示，Esc 关闭 |
| 设置 UI 早巡。切深浅主题、设置导航、滚动窄视口 | 无空白、无整窗横溢，可正常滚动，搜索始终可见 | 深浅色截图已对照；主面板只有一个搜索结果时仍维持约 460 点高度，留白列为 UI 批次待处理 | **部分通过**。深浅主题和原生标题栏实拍。缩放切换、各种材质和滚动条状态待验 | **部分通过**。DPR 2 实窗验证 7 个设置入口、深浅色、鼠标滚动时搜索仍可见。700×500 为模拟视口；更多原生缩放、材质与滚动条全状态待验 |

- **门禁**。\`npm run check:all\`、\`npm run build\` 双端通过，前端 554 项，主线程门禁增加三个独立窗口 IPC 必须使用后台构建的回归。macOS 一次 CLI 文件监听未升到第二次修订，结束 Dev 会话后重跑完整前端门禁和构建通过。Rust 工作区 macOS 930 项通过、Windows 924 项通过，两端全目标 Clippy 通过。Windows 沿用阶段一口径，四项要求真实 Credential Manager 的既有用例先过滤，留授权批次。
- **线程与失败行为**。Tauri IPC 和界面回调只发起构建或执行短窗口操作。窗口构建依赖系统 WebView2/WKWebView，未人为设置启动超时；同标签串行只约束后台请求。设置及便签的失败通过既有稳定错误码返回或通知；预览显示前的授权版本比较、窗口显示和焦点切换留在主线程，只有后台工作项等待结果，失败沿用 \`error.preview.open_failed\` / \`error.files.access_changed\`。
- **集中待验**。用两端真实物理按键复核热键冲突、中文输入法候选窗和选词，再执行剪贴板、自动粘贴及隐私批次。全量 UI 巡检仍需覆盖其余页面、不同系统缩放、材料组合、多显示器及滚动条静止／滚动／悬停／拖拽。当前 Windows 复验以 Dev 构建为准，未重新打包或覆盖任何已安装版本。双端变更的 44 个代码、配置、夹具和文档文件按 Git 内容哈希核对一致，Windows 临时任务和调试连接均已撤销。

### 2026-12-29 · 双端真机验收第一阶段

- **基线**。macOS 27.3 arm64、Windows 26H2 x64（26300.10251），两端 HEAD 均为 \`b9deb64\`。Windows 通过原生 SSH 审查，Scoop 的 Git 使用 \`current\` 实际目标内的 \`cmd/git.exe\`。初始 Windows 共有 27 个已跟踪差异（含 7 个已暂存夹具）和 1 个未跟踪图标探针。两端已核对 28 个改动代码/夹具文件的 Git 内容哈希，清单 SHA-256 \`4066ab249d51ff3d8323f72a43f544b557259135154b87690f4ba42fd9524079\`。
- **原始成果**。两端仓库的 \`.git/acceptance-b9deb64-original/\` 保存 Windows 原始工作树补丁、暂存补丁、stash 引用及 \`icon_probe.rs\` 副本；Windows 同目录另保留旧 MSI / NSIS。原 stash \`9cb1a793\` 保留，包含 NSPanel 早期实现和历史记录；正式依赖与注册只在 macOS 的修复已吸收。图标探针仍在 Windows 原路径，作为一次性诊断，不计入统一源码。7 个例子与历史 Git 对象逐字一致，只用于兼容回归。未提交、未推送。
- **修复**。保留 Windows 隔离 \`LOCALAPPDATA\`、Node 主模块与路径拼写修复、AppContainer SID 竞争回退、归档本地化日期兼容、Windows 测试路径和 CRLF 修复。恢复生产启动器固定的零能力 AppContainer、显式句柄列表、挂入 Job 后恢复执行与最小环境，移除临时探针使用的通用开关和原始运行时日志拼接。剪贴板改动只修正 Win32 内存块测试断言。默认热键 macOS 为 ⌘Space、Windows 为 Ctrl+Space，设置还原与 Rust 默认值一致，旧偏好按既有逻辑处理。隐藏自检改用合成应用索引和前台应用，内存剪贴板及内存凭证。
- **主线程复核**。本批未新增 IPC 或窗口等待。Windows 的网络宿主调用由后台线程收取结果，取消标志的检查间隔为 50 ms，返回 \`error.cancelled\`；底层请求保留 100–30,000 ms 的原请求超时设置，外部 DNS、TLS 或 socket 可能仍在后台，迟到结果不会投递。Windows 隔离目录创建、ACL、进程启动走插件运行时路径，隔离启动失败仍走 \`error.plugin.sandbox_unavailable\`。NSPanel 注册与设置窗口 builder 是短初始化调用。合成 TLS 停顿/取消回归和主线程门禁双端通过。

| 项目与复现方法 | 预期 | macOS 复测 | Windows 复测 |
| --- | --- | --- | --- |
| 1. 前端与运行时。运行 \`npm run check:all\`、\`npm run build\`、\`npm run runtime:build\`、样例构建、运行时单测及 smoke、\`plugin-compat\`、\`verify-windows-parity --static-only\` | 零失败，兼容子进程归零 | **已通过**。前端 553、运行时 111、兼容 11 条、静态覆盖 72 | **已通过**。前端 553、运行时 111、兼容 10 条、静态覆盖 72；报告按平台选样 |
| 1. Rust。运行 \`cargo test --workspace --offline -- --test-threads=1\` 与全目标 Clippy \`-D warnings\` | 自动回归与编译通过 | **已通过**。930 项、Clippy、调试二进制；另行全仓格式检查仍报基线存量差异 | **部分通过**。924 项、Clippy、调试二进制；未过滤运行有 4 项既有 \`windows_keyring\` 原生用例在 SSH 会话返回 Win32 1312。仅过滤这 4 项复测通过，原生凭证场景留第 11 批 |
| 1. Windows 原生隔离。已登录桌面会话运行 \`cargo test -p flickdash-platform --offline windows_sandbox::probe -- --ignored --test-threads=1\` | 按授权读、拒绝未授权读写及本地网络、限制子进程、作业结束即回收、运行时正常退出 | Windows 专项不适用。Seatbelt 随 macOS Rust 回归与隐藏自检通过 | **已通过**。9/9，另有普通门禁中的原生 Job 用例通过；SSH 会话中的 Node 启动失败，改在登录桌面里复跑。探针要求实际输出或进程退出码，避免把提前退出误判为隔离通过 |
| 1. 隐藏自检。用独立数据目录、合成插件、内存剪贴板与凭证启动调试二进制 | 插件渲染、动作、存储、跨插件限制、运行中卸载与宿主退出均通过 | **已通过**。\`SELFTEST OK\`、退出 0，NSPanel 隐藏与 Space 属性检查通过 | **已通过**。原生 SSH 的 WebView2 初始化返回 \`0x80070578\`；改由已登录桌面会话执行，\`SELFTEST OK\`、退出 0。临时启动任务已撤销 |
| 1. Windows Release。原生执行 \`npm run app:build\` | 产出两种 x64 安装包且均 ≤15 MB | 本轮打包待第 12 批，已通过调试构建 | **已通过**。NSIS 3.52 MiB（3,696,068 字节）、MSI 4.58 MiB（4,804,608 字节）、EXE 7.97 MiB、打包运行时 0.46 MiB。首次下载、安装占用、安装升级待验 |
| 2. 主面板、热键、中文输入法、焦点、键盘 | 从合成编辑窗口呼出；选词 Enter 只提交候选；Esc 逐层关闭并回原窗口，空框 Backspace 和返回按钮一致；验证键位冲突及操作/筛选互斥 | **待验**。Ghostty 启动 Dev；测试 ⌘Space 和 Spotlight 冲突 | **待验**。登录桌面终端启动 Dev；测试 Ctrl+Space 和中文输入法冲突，Win+Space 继续由系统切换输入语言 |
| 3. 剪贴板、自动粘贴、隐私 | 合成文本/图像；暂停或排除时不采集；焦点改变时取消自动粘贴 | **待验**。内存回归已通过 | **待验**。Win32 内存块回归已通过 |
| 4. 文件搜索、授权、预览、撤权 | 合成目录授权后可搜且可预览，撤权后无法搜到或重开预览 | **待验** | **待验** |
| 5. 插件、商店与回滚 | 受信签名样包安装运行；篡改或更新中断保留旧版本与权限 | **部分通过**。隔离和本地合成插件已测；商店待验 | **部分通过**。交互式会话原生探针已测；Windows Terminal / VS Code 嵌套启动、其他 Node 安装路径和版本、商店待验 |
| 6. UI 对照 | 双主题、多缩放、截图及滚动交互 | **待验** | **待验** |
| 7. 窗口、多显示器、工作区 | 两个合成窗口，预览无副作用，显式应用后位置正确 | **待验** | **待验** |
| 8. 内置功能 | 按功能逐项验证，危险项确认后取消且无副作用 | **待验** | **待验** |
| 9. 设置、托盘、自启、生命周期 | 隔离设置重启后保留且关闭和退出各自正确 | **待验** | **待验** |
| 10. 性能、内存、长跑 | 物理热键 P95 ≤50 ms，1 万条匹配 P95 ≤20 ms，长跑无异常增长 | **待验** | **待验** |
| 11. 真实服务、OAuth、系统凭证 | 经授权后在隔离账户验证授权、撤销及清理 | **待验** | **待验**。4 项既有系统凭证用例同批复验 |
| 12. 最终安装、升级与交付 | 安装、覆盖升级、卸载及磁盘占用均符合验收要求 | **待验** | **待验**。安装包已重建 |

- **下一批**。集中验收第 2 批物理输入、输入法与焦点。保持现有插件隔离和商店签名准入，后续批次按表中顺序推进。

### 2026-12-28 · Windows 实机验收：AppContainer + Job 隔离通过，安装包达标

- **环境**。Windows 10/11 x64；`node v26.15.1`、`npm 11.21.3`、`cargo 1.100.1`、`rustc 1.100.1`、`clippy 0.1.100`、`rustup` 工具链 `stable-x86_64-pc-windows-msvc`（MSVC 14.44 + Windows SDK 可用）；系统已装 WebView2 `159.0.4402.78`。仓库 `D:\Project\flickdash`，基线 `b9deb64`（`git pull --ff-only origin main` 后）。
- **开工时的脏工作区**：初始 `git status` 非空（上次会话遗留的 nspanel 平台化改动 + `docs/STATUS.md`）。已先 `git stash push -m windows-nspanel-platforming` 保存并备份补丁，再在干净基线上 `pull --ff-only`，随后把 nspanel 平台化改动重新应用到工作区（未提交）。stash 仍在 `windows-nspanel-platforming`。
- **基础门禁（Windows 实机，全部通过）**。`npm ci`、`npm --prefix plugin-runtime ci`（esbuild postinstall 被 npm 拦截，手动执行 `node node_modules/esbuild/install.js`）、`npm run runtime:build`、`node scripts/build-example-plugin.mjs`、`npm run check:all`（前端 552 项 + IPC/i18n/对比度/CSS/SDK/CLI 全绿）、`npm run build`、`node scripts/verify-windows-parity.mjs`（74 passed / 2 warned / 0 failed；warn 为 `cmdkey` 不可用与无窗口句柄，属环境限制）、`node --test plugin-runtime/test/*.test.mjs`（111/111）、`node plugin-runtime/test/smoke.mjs`、`node scripts/plugin-compat.mjs`（unexpectedFailures=0，activeChildCount=0）。`cargo test --workspace --offline -- --test-threads=1` 全绿（app 171、core 477、browser-bridge 19、geom/packages 等，platform 236）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy -p flickdash-platform --all-targets --offline -- -D warnings` 通过；`cargo test -p flickdash-platform --offline` 236 项通过，**`windows_job_containment_tracks_and_terminates_the_child` 真机实际运行并通过**。
- **AppContainer + Job 隔离矩阵（真机探针，全部 PASS）**。新增 `windows_sandbox::probe` 10 项测试，使用真实 `spawn_in_container` 启动真实 Node 跑合成脚本：① 可读授权插件/运行时/Node 目录，`read_plugin`/`read_runtime`/`read_node`=1；② 用户临时目录文件不可读、插件/数据/用户目录不可写（写入必须回宿主）；③ 外网 `1.1.1.1:443`、保留网段 `192.0.2.1:80`、真实监听的 `127.0.0.1:<port>` 全部连接失败；④ 容器 + Job 下 `child_process.spawn` 无新 `node.exe`（Node 26 `--permission` 直接 `ERR_ACCESS_DENIED`）；⑤ 环境变量只有 `LOCALAPPDATA/SystemRoot/TEMP/TMP/WINDIR`，且都在隔离目录内；⑥ 结束/杀宿主后无残留 `node.exe`（ToolHelp 快照计数回到基线）；⑦ 无可见顶层窗口（`IsWindowVisible`=0）；⑧ `Program Files` Node 与 fnm 用户目录 Node 均可启动；⑨ 嵌套 Job 下仍可启动；⑩ `FLICKDASH_PLUGIN_SANDBOX=off` 跳过容器但保留 `--permission`/`--preserve-symlinks-main`（另有 `sandbox` 单元测试覆盖）。隐藏自检（隔离 `FLICKDASH_DATA_DIR`/`FLICKDASH_PLUGIN_DIR`/`HOME`/`USERPROFILE`，内存剪贴板，`FLICKDASH_NODE=C:\Program Files\nodejs\node.exe`，`FLICKDASH_SELFTEST_INSTALL` 指向仓库 `plugins/hello-world,plugins/other-world`）退出码 0，输出 `SELFTEST OK`，覆盖视图渲染/动作/剪贴板/Toast/no-view/存储/跨扩展限制/运行中卸载；结束后无残留 node/runtime.cjs。
- **真机暴露并修复的问题**：① `CreateProcessW` 在 AppContainer 缺少 `LOCALAPPDATA` 时返回 `0x800700CB`，环境块改为注入隔离目录 `LOCALAPPDATA`（Windows 重写为 `<隔离目录>\Packages\flickdash.pluginruntime\AC` 并生成 `TEMP/TMP`，不泄漏真实 profile）。② Node 主模块 realpath 会在盘根 `lstat` 得 `EPERM`，Windows 追加 `--preserve-symlinks-main`；未给祖先目录加 ACE（可继承 ACE 会触发 NTFS 继承遍历，已回退）。③ `canonicalize` 的 `\\?\` 前缀与 Node 权限模型允许列表不一致导致 `ERR_ACCESS_DENIED`，Windows 下去掉前缀。④ `CreateAppContainerProfile` 并发竞争 `0x8000FFFF`，改为先 `DeriveAppContainerSidFromAppContainerName`。⑤ 前一轮尝试遗留的两处 `AppData\Local`、`Temp` 容器 SID ACE 已用 `icacls /remove` 清除（仅保留 Node 安装目录的读取权限）。**偏差记录**：`C:\Windows\win.ini` 在 OS 容器层可读（Windows 默认给 `ALL APPLICATION PACKAGES` 系统目录读权限），由第二层 Node `--permission` 拒绝（探针 `read_win_ini=0`）；容器 + Job 下 `child_process.spawn` 表现为阻塞而非快速报错，生产路径由 Node 权限模型快速拒绝。
- **安装包（`npm run app:build`，release）**。`src-tauri\target\release\flickdash.exe` 7.98 MiB；`bundle\msi\Flickdash_0.1.0_x64_en-US.msi` **4.58 MiB**；`bundle\nsis\Flickdash_0.1.0_x64-setup.exe` **3.52 MiB**（均 ≤ 15 MiB 目标）；`plugin-runtime\dist\runtime.cjs` 0.46 MiB 作为资源 `plugin-runtime/runtime.cjs` 打包；`webviewInstallMode = downloadBootstrapper`，使用系统已装 WebView2（本机 159.0.4402.78）。安装后磁盘占用未实测（待验）。
- **修改文件与原因**：`src-tauri/Cargo.toml`（`tauri-nspanel` 仅 macOS 依赖）；`src-tauri/src/lib.rs`（nspanel 仅 macOS 注册、builder move 修正）；`src-tauri/src/state.rs`（`local_app_data` 隔离目录、`PANEL_POSITIONS_SETTING` 仅 macOS、传入 launcher）；`src-tauri/src/settings_window.rs`（cfg 重绑定消除 `unused_mut`）；`src-tauri/src/node.rs`（Windows 测试夹具/`set_modified`/`is_executable`）；`src-tauri/src/tools.rs`（测试用绝对临时路径）；`src-tauri/src/network.rs`（Windows 取消：工作线程 + 50ms 轮询取消标志，`shutdown` 不能中断跨线程 `recv`）；`src-tauri/src/selftest.rs`（超时报错附带 runtime stderr 日志，便于定位）；`src-tauri/crates/core/src/host.rs`（`RuntimeLauncher.local_app_data`）；`src-tauri/crates/core/src/registry.rs`（`tar.exe -tvf` 输出 lossy UTF-8 解码，Windows bsdtar 本地化月份）；`src-tauri/crates/platform/src/sandbox.rs`（Windows `canonical()` 去 `\\?\`、追加 `--preserve-symlinks-main`）；`src-tauri/crates/platform/src/windows_sandbox.rs`（LOCALAPPDATA 注入、profile 并发、`spawn_in_container`/`ContainerOptions`、探针 10 项）；`src-tauri/crates/platform/src/windows_clipboard.rs`（`GlobalFree` 返回 NULL 不算失败、`GlobalSize` 不对齐）；`src-tauri/crates/platform/src/browser_host.rs`（测试绝对路径）；`src-tauri/crates/platform/src/lib.rs`（`windows_sandbox` 公开给探针）；`src-tauri/crates/platform/Cargo.toml`（`Win32_System_Diagnostics_ToolHelp` 特性）；`examples/**`（恢复上游误删的 7 个 fixture，`build-example-plugin.mjs`/selftest 依赖）；`src/__tests__/clipboardHistory.test.mjs`、`scripts/contrast-check.mjs`（CRLF 归一化）；`docs/WINDOWS_CHECKLIST.md` 第 7、8 节。
- **待验（未实际运行，不写成通过）**：商店端到端（release 公钥构建拉签名索引、真实归档下载 → sha256 → 安装 → 运行、断网/截断回滚、卸载清理）；安装后磁盘占用；Node < 20 在容器内启动；真实 Windows Terminal / VS Code 里手工启动 Flickdash 的嵌套 Job 与失败提示 `error.plugin.sandbox_unavailable`；全部人工 GUI 项（热键、中文输入法、托盘、真实剪贴板/凭证/OAuth/DeepL/GitHub、窗口布局、粘贴）。
- **下一步**：用户在场时按 `WINDOWS_CHECKLIST.md` 第 1–6 节与第 8 节手工补齐 GUI 与商店项；确认后提交并推送本轮改动（本轮未提交、未推送）。

### 2026-12-28 · 进程与系统监控合并、Windows AppContainer 隔离落地（真机待验）

- **进程与系统监控合并**：`SUBVIEWS` 移除 `monitor`，只保留 `processes`；`KillProcessView` 顶部升级为 CPU / 内存 / 磁盘三张仪表，下方保留按应用聚合、可按 CPU / 内存排序并搜索的进程列表；旧 `system-monitor` 与 `kill-process` 内置搜索命令都进入同一页面。行点击、回车、底栏与动作面板继续统一打开确认，强制结束仍需确认，`killProcessAt()` 仍按 PID 与启动时间复核；动作面板保留复制 PID、复制名称并新增复制指标摘要。移除 `SystemMonitorView` 与 monitor 动作上下文/子视图引用，更新 `CONTEXT_ACTIONS.md` 及回归测试。
- **Windows 插件隔离代码（真机待验）**：`crates/platform/src/windows_sandbox.rs` 改为 `CreateProcessW` 原生启动：创建并复用 `Flickdash.PluginRuntime` AppContainer profile，`SECURITY_CAPABILITIES` 能力列表为空（无出站网络能力），通过容器 SID 为插件目录、插件数据目录、运行时目录添加只读 ACE，为 Node 安装目录添加读 + 执行 ACE；使用 `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 只继承 stdin/stdout/stderr 三个管道句柄；环境块只包含 `SystemRoot` / `WINDIR`；按 MSVC 规则生成 UTF-16 命令行并附加 `CREATE_NO_WINDOW`。进程先以 `CREATE_SUSPENDED` 创建，再 `AssignProcessToJobObject`（`KILL_ON_JOB_CLOSE`、单活动进程、1 GiB 内存上限），成功后才 `ResumeThread`；容器创建、属性设置、进程创建、Job 分配或恢复线程任一步失败立即终止并返回 `error.plugin.sandbox_unavailable`，不回退到无沙箱启动。目录 ACE 授权失败只会减少容器可读范围（例如 `Program Files` 等系统目录默认已给包读权限），不会放宽权限或回退到无沙箱启动。`crates/core/src/host.rs` 新增 `RuntimeChild` / `RuntimeSpawner` 平台启动抽象（保留原 `RuntimeContainment` 路径）；`src-tauri/src/state.rs` 在 Windows 且沙箱开启时注入该启动器。`FLICKDASH_PLUGIN_SANDBOX=off` 仍仅作诊断，关闭容器但保留 Node 20+ 权限参数。
- **已通过（本机 macOS）**：`cargo test --workspace --offline -- --test-threads=1` **930 项全部通过**（app 171、browser-bridge 19、core 481 + fuzz 7 + oauth 5 + store_interop 3、geom 10、packages 10、platform 224）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 通过；`npm run check:all` 通过（前端 552、IPC 162/162、i18n 2 语言 1889 键 / 379 后端键 / 26 运行时键、对比度 550 组、CSS 330/350、SDK 10、CLI 测试）；`npm run build` 通过。新增纯逻辑测试覆盖 Windows 命令行转义、环境块与宽字符串，host 测试覆盖平台 spawner 拒绝时稳定错误码。
- **待 Windows 真机 / CI 验证**：`windows_job_containment_tracks_and_terminates_the_child`、AppContainer 内 Node 与真实插件加载、无网络能力、宿主主目录与任意用户文件不可读、插件目录可读不可写、子进程被拒绝、Node <20 兼容、`Program Files` 与版本管理器 Node 的 ACL 行为、嵌套 Job 环境、`FLICKDASH_PLUGIN_SANDBOX=off` 诊断开关、整仓 Windows 目标构建与安装包。完成前第三方插件保持仅受信，商店不开放。
- **仍待真机**：macOS 面板 / 热键 / 输入法 / 真实剪贴板 / 凭证 / 粘贴 / OAuth / DeepL / GitHub 与 Windows 全链路；Windows 可用时按 [WINDOWS_CHECKLIST.md](WINDOWS_CHECKLIST.md) 第 7 节逐项回填。

### 2026-12-28 · 隐藏自检、Release 性能基线与扩展审核流程

- **扩展审核流程**。扩展仓库新增 `docs/REVIEW.md`（`main = 4013a83`），明确贡献者 / 审核者 / 发布者职责、提交证据、源码与产物一致性、权限与数据流、网络与凭证、取消与生命周期、双主题与双语验收、发布顺序、归档不可变、yank / 回滚 / 密钥泄露处理；`README` 与 `CONTRIBUTING` 已链接。CI run `52282852236` 成功。
- **macOS 隐藏自检（fresh debug，不显示主面板）**。隔离 `HOME` / `FLICKDASH_DATA_DIR` / `FLICKDASH_PLUGIN_DIR`，`FLICKDASH_CLIPBOARD=memory`，`FLICKDASH_SELFTEST_INSTALL="$PWD/plugins/hello-world,$PWD/plugins/other-world"`；输出 `SELFTEST OK`，验证隐藏面板全屏 Space 属性、片段展开与内存剪贴板、Seatbelt 沙箱内真实插件渲染 / 动作 / 剪贴板 / Toast / no-view / 存储、跨扩展启动限制、运行中卸载与重扫一致性、偏好与 OAuth 状态机；结束后 `pgrep` 无 Flickdash 或 `runtime.cjs` 残留。
- **Release 性能基线（无窗口）**。修复 `scripts/perf-report.sh` 在 macOS Bash 3.2 下把中文冒号并入 `$label` 变量名的问题，并让报告保留 grep 到的全部性能行。`--skip-build` 实测：索引 1 万条匹配 P95 **4.58 ms**、文件 1 万条匹配 P95 **2.55 ms**（预算均 ≤20 ms），空查询 P95 **2.08 ms**；`scripts/latency-run.sh --self-test` 通过。本轮未构建 DMG，安装包体积仍为待验。
- **待验不变**。面板真实热键到可输入 P95、可见窗口交互、真实剪贴板/凭证/OAuth/DeepL/GitHub、Windows 全量真机与安装包体积仍需人工或在场/可连接环境；本轮未显示任何窗口。

### 2026-12-28 · 商店自包含签名、轮换演练与签名发布工作流（扩展仓库 main = 90b5749）

- **自包含签名**。扩展仓库新增 `scripts/sign-registry.mjs`，不再依赖相邻的桌面仓库 CLI：只从 `FLICKDASH_REGISTRY_PRIVATE_KEY` 读取 32 字节 Ed25519 种子，拒绝落盘或输出私钥，签名前校验 keyId，签完立即用派生公钥复验。与桌面端 `canonical_registry_payload` / `verifyRegistrySignature` 保持一致。
- **轮换演练**。新增 `scripts/rotation-drill.mjs`：先在内存中验证当前索引与当前公钥，再用一次性新密钥重签，断言新公钥通过、旧公钥拒绝，全程不落盘、不持久化临时私钥。当前已发布索引运行该方法通过。
- **CI 发布工作流**。新增 `.github/workflows/publish-registry.yml`（手动 `workflow_dispatch`）：校验扩展与自测 → 重建索引 → 用 `FLICKDASH_REGISTRY_PRIVATE_KEY` secret 签名 → `verify-dist` → 仅在 `dist/` 有变化时提交并推送 `main`；不会打印密钥。CI 的只读校验工作流保持不变。
- **已通过**。扩展仓库自测 5/5、`validate-extensions`、`verify-dist`、`rotation-drill` 通过；使用本机 Keychain 生产私钥在临时文件上重签，结果与已提交 `dist/registry.json` 逐字节一致（执行后已删除单个临时文件）；工作流 YAML 解析通过；已推送 `90b5749`，远端 CI run `52282283298` 成功。
- **仍待**。GitHub 仓库尚未配置 `FLICKDASH_REGISTRY_PRIVATE_KEY` secret，因此手动发布工作流尚未实际端到端运行；真实生产密钥替换还需同步更新扩展仓库 `registry-public-key.txt` 与桌面端 `PRODUCTION_REGISTRY_PUBLIC_KEY`。私钥上传到 GitHub secret 需用户明确确认。
- **Windows 真机前提**。本轮重新检查 `192.168.1.0/24`：仅路由器（80/445/8080）、`192.168.1.89`（SSH/SMB）、NAS `192.168.1.223`、`192.168.1.15`（80/443）；无 3389 / 5985 / 5986 / 135 / 22 的 Windows 主机，mDNS 只见 NAS SSH。需要 Windows 开机并告知 IP/主机名及 SSH/RDP/WinRM 入口后才能连接实测。

### 2026-12-28 · P0–P2 审查修复与 Network.fetch 宿主侧取消收口

- **代码落地**。上一轮代码审查列出的 P0–P2 风险已全部落到代码与回归用例：剪贴板采集与隐私策略统一、文件授权世代与直输路径校验、锁顺序与主线程异步化、系统动作一次性确认票据、卸载与自动粘贴目标复核、商店安装绑定验签条目、凭证清理与卸载互斥、模块拆分，以及新增 `scripts/check-main-thread.mjs` 主线程门禁。详见下一条「审查项 P0–P2 全部落地」。
- **宿主侧取消**。新增 `src-tauri/src/network.rs`：按 `(sessionId, callId)` 管理在途请求，`Cancellation` 使用原子标记并在取消时关闭底层 `TcpStream`；运行时 `AbortSignal` 与会话结束都会发送 `cancelHostCall`。TLS 握手和响应读取阶段均可被立即打断，继续使用 `rustls` 与 `webpki-roots` 校验证书，不移除 HTTPS 校验。`Network.fetch` 现运行在独立线程，取消后不再向运行时发送迟到结果。修复了在途表重复登记同一调用 ID 时旧请求清理误删新请求的竞态。
- **门禁修复**。全量测试发现直输路径的词法前缀预检会误拒绝 macOS `/var`、`/tmp` 等经符号链接的合法路径；改为真实路径/父目录授权校验，并让回归测试走正式 `AuthorizedRoots::add_root` 流程。`oauth_host` 的本地假服务器用例曾在并行编译压力下偶发一次连接重置，单跑连续 20 次通过，全量重跑通过，未改业务逻辑。
- **已通过（本机 macOS）**。`cargo test --workspace --offline -- --test-threads=1` **924 项全部通过**（app 171、browser-bridge 19、core 480 + fuzz 7 + oauth 5 + store_interop 3、geom 10、packages 10、platform 219）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 通过；`npm run check:all` 通过（前端 557、IPC 162、i18n 2 语言 1888 键 / 379 后端键 / 26 运行时键、对比度 550 组、CSS 330/350、SDK 10、CLI 10、主线程门禁通过）；`npm run build` 通过；`npm run runtime:build` 与 `node --test --test-concurrency=1 plugin-runtime/test/*.test.mjs` **111/111** 通过。
- **仍待验**。macOS 真机交互（物理热键、中文输入法、Esc 焦点、真实剪贴板/凭证/粘贴/选区/OAuth/DeepL/GitHub）；Windows 真机安装包、WebView2、Job Object 与商店签名链路；局域网当前未发现可连接的 Windows 主机，Windows 真机检验继续保持「待验」。
- **下一步**。先固化本轮本地检查点；随后并行推进不依赖用户在场的 Windows AppContainer/受限令牌隔离设计实现、商店密钥轮换/CI 自动签名与审核流程、官网开发者中心文档；其余真机验收待用户在场或 Windows 主机可连接时执行。

### 2026-12-28 · 代码审查（基于 0ca2607，风险已在下一条迭代修复）

- **发布前优先处理剪贴板隐私**。核心策略默认关闭，模拟采集走策略，实际监听器却直接读取并入库（`src-tauri/src/tools.rs:879–943`）。设置只改内存，保留策略只处理内存历史。PNG 在入库前写盘，缓存允许 16 MiB，历史仅允许 2 MiB，拒收、清空未固定记录和自动淘汰均可能留下图片。验收时通过合成后端走实际监听器与临时 SQLite，覆盖关闭、暂停、排除来源、重启、超限、过期、清空及固定项保留，逐项核对库与缓存。
- **文件授权与并发**。首次启动自动登记 Home，缓存缺失时在初始化路径扫描。打开文件及媒体流会校验根目录，直输路径和文本、图片、文档预览缺少相同校验。后台重扫拿旧目录快照后可晚于撤权写回内存与 SQLite（`tools.rs:325–382`）。建议显式授权、统一读取校验，按授权版本决定是否提交扫描结果。以撤权发生在扫描完成前的受控时序验证，重启后也不能见到撤权内容。
- **响应与锁顺序**。同步 `commands_list` 持索引读锁等数据库锁（`commands.rs:151–169`），后台 `rebuild_index`、`refresh_plugin` 反向持锁，存在无超时互等风险，尚未动态复现。同步 `command_details` 还枚举卸载列表，Windows `execute_detached` 仍调用 `.status()`，均依赖外部耗时。先拆开临界区，再将枚举和进程等待移到后台，补并发与慢操作测试，迟到错误走稳定通知码。
- **操作目标与确认**。系统关机、重启、注销、清空废纸篓可从普通激活或已绑定热键直达 helper。应用卸载匹配会取第一个同名项，自动粘贴延时后未复核前台目标。建议在统一派发处校验确认与目标身份，歧义或焦点变化时取消。仅以替身验证，不执行破坏性操作。
- **扩展**。商店搜索验签与安装分离（`store_cmd.rs:62,169–190,301–329`），远端安装未把调用参数绑定到验签条目，本地接口校验字节后安装另传目录。应由 Rust 从验签条目确定安装对象并比对包内清单。显式启用 macOS Keychain 时按扩展清理返回不支持，卸载吞掉错误（`platform/src/keyring.rs:329`、`plugin.rs:491`）。补包与索引不一致、清理失败及同 ID 重装回归。Windows 隔离与双端验收完成前继续仅运行受信插件。
- **本轮验证**。macOS 下前端测试 553/553、TypeScript、ESLint、IPC 161/161、双语 1877 键、CSS 330/350、对比度 77/77 通过。仅审查与记录，未改运行逻辑。Rust 全量测试、双端构建、真机交互与上述风险的动态验证均未执行。本轮未访问真实剪贴板或凭证，未安装插件、触发系统动作、清理文件、提交或推送。

### 2026-12-28 · 审查项 P0–P2 全部落地（隐私、授权、锁顺序、危险动作、商店凭证、拆分与门禁）

- **剪贴板隐私（P0）**。真实监听器现在走同一条策略：先判断策略开关、暂停、来源规则与平台隐私标记（macOS 隐藏/瞬时标记，Windows `ExcludeClipboardContentFromMonitorProcessing` 与 `CanIncludeInClipboardHistory`），再读取内容，并在写入前复核内容与来源是否仍然一致（`src-tauri/src/tools/clipboard.rs`）。策略写入后世代号递增，暂停期间复制的内容不会被恢复后的第一次轮询捡走。PNG 与历史同事务入库（`clipboard_items.png`，schema v10），图片 2 MiB 上限，拒绝、清空、淘汰都不再留下新磁盘图片；旧 `clipboard_images` 目录只兼容读取，不批量删除，可在设置中用「打开数据目录」自行处理。保留条数上限统一为 200，前后端一致；内置敏感应用规则不可被用户规则替换，设置页显示为「默认保护」。
- **文件授权（P0）**。首次启动不再自动登记 Home，旧版本隐式授权会被剔除（用户需重新授权）。启动只读小偏好，扫描放到后台线程；后台扫描按授权世代提交，撤权后即使扫描最后完成也不能写回内存或重启后的数据库（`publish_scan` + `tools.rs` 回归测试）。打开、定位与文本/图片/文档预览统一走 `ensure_authorized_file`，预览前后复核授权世代。通用 `settings_set` 不能覆写授权目录、隐私策略与索引版本。
- **锁顺序与主线程（P0/P1）**。`commands_list` 先取收藏快照再取索引读锁，后台 `rebuild_index` 与 `refresh_plugin` 用独立连接并由插件生命周期锁串行，`refresh_locked` 不再持双锁做外部工作（`src-tauri/src/state.rs`）。`search`、`commands_list`、`command_details`、进程、卸载、文件与插件命令改为 `async` + `spawn_blocking`；`activate` 保持短分发，插件与窗口布局分支放后台线程，隐藏窗口前复核面板世代，避免旧会话隐藏新一代面板。Windows `execute_detached` 改为 spawn 后在后台等待。新增门禁 `scripts/check-main-thread.mjs`（已接入 `npm run check:all`），扫描同步命令与激活路径里的等待调用。
- **危险动作与目标确认（P0/P1）**。关机、重启、注销、清空废纸篓统一走一次性确认票据，绑定命令 ID、面板世代与 30 秒有效期；面板关闭、取消、重新打开或票据过期后都不能执行，迟到失败只发稳定码。系统动作在隐藏面板前复核窗口可见且聚焦。应用卸载不再按名称匹配：macOS 用安装路径 + inode + bundle 标识 + 版本构造身份，Windows 用注册表字段摘要构造身份，执行前复核，任一歧义返回 `error.uninstall.ambiguous`。自动粘贴绑定面板世代、目标进程、窗口 ID 与剪贴板版本，目标变化即取消。
- **商店与凭证（P1）**。安装请求必须携带已验签索引条目（ID、版本、sha256），Rust 重新验签并据此确定安装对象，不再由调用方指定目录；解包后的清单与索引条目逐项核对（ID、版本、SDK、权限、域名、平台、命令名/标题/模式/入口），平台比较忽略大小写与顺序；提交前复核包指纹，篡改直接拒绝。Release 构建不再允许「未签名豁免」开关。Windows 只允许经商店验签安装的受信插件，并记录包指纹，执行前复核；**AppContainer/受限令牌仍未实现，Windows 隔离强度没有提升**。macOS Keychain 按服务逐键清理并复查；Windows 凭据清理不再忽略单条失败，清理失败时保留已禁用的安装以便重试。凭证写入与 OAuth 令牌写入与卸载互斥，不再出现卸载后仍写入的窗口。
- **模块拆分与门禁（P2）**。`src-tauri/src/commands.rs` 拆为 `commands/{processes,layouts,integrations,shortcuts,notes}.rs`，`src-tauri/src/tools.rs` 拆为 `tools/{clipboard,file_access}.rs`，`core/src/store.rs` 拆出 `store/clipboard_items.rs`；前端 `useLauncher.ts` 拆出 `useLauncherToasts`、`useSystemActions`、`usePrivacySettings` 与 `launcher/systemConfirmation`。两套 Windows 工作流改为 `npm ci` + 与本地一致的 `npm run check:all` + `npm run build`，`scripts/verify-windows-parity.mjs` 增加前端门禁与锁文件检查。
- **本轮验证（macOS，本机实测）**。`cargo test --workspace --offline`：920 项全部通过（含新增的采集门禁、授权世代、锁序、确认票据与商店绑定用例）。`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；Windows 目标 `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 通过。前端 `npm run check:all` 全绿：单测 557、动作用例 72、TypeScript、ESLint 零警告、IPC 162/162、双语 1888 键与 378 个后端键、对比度 550 组、CSS 预算、SDK 与 CLI 测试；`npm run build` 输出到独立目录成功（未覆盖既有 `dist`）；新增主线程门禁通过。
- **待验**。真机剪贴板采集/暂停/恢复、Windows 凭据与 Keychain 实际清理、双端商店下载安装更新回滚、面板热键到可输入延迟、1 万条匹配延迟、安装包体积与首次下载量均未实测，保持「待验」。本轮未访问真实剪贴板内容、未读写真实凭证、未触发任何真实系统动作、未安装插件、未提交或推送。
- **下一步**。用户侧开始真机验收：Dev 模式逐项核对剪贴板与授权路径，再重测性能与包体；验收通过后固化本轮改动并进入新功能与插件生态扩展（Windows AppContainer 隔离排在扩展之前）。

### 2026-12-28 · 商店签名索引与原生示例插件发布（扩展仓库 main = 0533d8e）

- **生产密钥**。生成 Ed25519 密钥对（`keyId` `flickdash-store-2026`）；私钥种子只写入本机 macOS login Keychain（service `flickdash-registry-signing`，account `flickdash-store-2026`），未写入任何仓库或日志；公钥（base64 32 字节，SHA-256 指纹 `478817b868cb4c8423bce30f9125c44d974b601edb5a1e2adca19d775bd0b029`）写入扩展仓库 `registry-public-key.txt`，并作为 `PRODUCTION_REGISTRY_PUBLIC_KEY` 内置进 `src-tauri/src/store_cmd.rs`（`FLICKDASH_REGISTRY_PUBLIC_KEY` 仍可编译期 `option_env!` 或运行期覆盖）。所有构建因此默认要求有效签名。
- **扩展仓库重构**。`hello-flickdash` 重建为原生 SDK 合约：`name = id = hello-flickdash`、`title = Hello Flickdash`、`sdk = "@flickdash/api"`、`permissions`/`network` 显式 `[]`、根入口 `hello.js`（仅 `require("@flickdash/api")` 的 `showHUD`）。可读源码与合成测试放 `sources/hello-flickdash/`（`tsc --noEmit` 通过、CLI `test` 2/2、`npm run check:sdk` 同源 SDK 类型），`extensions/hello-flickdash/` 只含 `package.json` + `hello.js`；旧嵌套 `extensions/hello-flickdash/dist/hello.js` 删除。`validate-extensions.mjs` 强制原生合约（`name == id`、`sdk`、权限/域名数组、根目录 `<command>.js`、敏感文件与大小限制）；`build-registry.mjs` 的 registry entry 补 `sdk` / `permissions` / `network`，显示名取 `title`；新增 `verify-dist.mjs`（从 `extensions/` 重建归档对照 `dist/` 字节与哈希、校对 registry 字段、Ed25519 验签）并接入 CI；`.gitignore` 改为忽略 `sources/*/dist/`，`dist/` 纳入提交；扩展自测 4/4。
- **发布与远端核对**。`dist/registry.json`（带 `signature`）与 `dist/archives/hello-flickdash-0.1.0.zip`（1019 B，sha256 `349694497d623c1f…`）提交并推送 `main`（`0533d8e`）。推送后 `https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json` 与归档均 HTTP 200 且与提交字节一致；扩展仓库 GitHub Actions `CI` 成功（17s，含 `verify-dist` 签名校验，run `52235791530`）。
- **互通验证**。临时 Rust 集成测试（验证后已删除）读取远端同字节文件，在 `flickdash-core` 用 `parse_and_validate_registry` + 生产公钥 `verify_registry_signature`（`SignatureStatus::Verified`）+ `verify_archive_bytes` 全通过；`store_cmd` 新增「内置公钥为 32 字节」单测。
- **门禁与已知环境问题**。`npm run check:all`（前端 553、i18n 1877 键、IPC 161、SDK 10、CLI 10）与 `npm run build` 通过；`cargo test --workspace --offline -- --test-threads=1 --skip recognizes_synthetic_image_with_apple_vision` 908 项全通过（app 160、browser-bridge 19、core 478 + 7 + 5 + 3、geom 10、packages 10、platform 216）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。唯一失败项 `flickdash-platform screenshot_ocr::tests::recognizes_synthetic_image_with_apple_vision` 为 macOS 27 系统 Vision/E5RT 环境问题：系统日志 `Could not initialize orientation corrector! TextRecognition.CRImageReaderError 1` + `e5rt_e5_compiler_compile call failed (Code: 11)`，同一测试当天早些时候在同一代码上通过，本轮未改 `screenshot_ocr.rs`；期间磁盘一度 100%（`src-tauri/target` 89 GB），已按规则逐个删除旧测试目录中的少量明确构建产物文件腾出约 1.8 GB，但该测试仍失败，留待重启/系统恢复后复跑。
- **待验**。macOS/Windows 真机客户端打开商店拉取签名索引并安装/运行 `hello-flickdash`、未签名/篡改索引的界面报错展示、密钥轮换演练、把 Keychain 私钥导入 CI secret 后的自动签名、审核流程与双端隔离完成前的受信门禁。

### 2026-12-28 · 双端验收收口：macOS 自动化全量复验与剩余真机清单

- **已复验（本机 macOS，Windows 隔离与商店链路合并后的最终状态）**：
  - `cargo test --workspace --offline -- --test-threads=1` **908 项**全通过（app 159、browser-bridge 19、core 478 + fuzz 7 + oauth 5 + store_interop 3、geom 10、packages 10、platform 217）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` 零警告；`~/.cargo/bin/cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 通过。
  - `npm run check:all`：lint 0 警告、CSS 330/350、前端 **553/553**、typecheck、IPC 161/161、i18n 2 语言 1877 键 / 371 后端键 / 26 运行时键、对比度（D4 77/77）、SDK 10/10、CLI 10/10；`npm run build` 通过。
  - `npm run runtime:build` + `node --test --test-concurrency=1 plugin-runtime/test/*.test.mjs` **111/111**；官方插件 developer-tools 16/16、translate 10/10、github 10/10；`node scripts/plugin-compat.mjs` 11 entries / unexpectedFailures=0 / activeChildCount=0；`node scripts/raycast-import-e2e.mjs` 21/21；`node scripts/verify-windows-parity.mjs` 76 passed / 1 warned（Windows 原生探针需 Windows）/ 0 failed。
  - 隐藏自检（fresh debug 构建）：`FLICKDASH_SELFTEST=1 FLICKDASH_SELFTEST_INSTALL="$PWD/../plugins/hello-world,$PWD/../plugins/other-world"` 加独立 `FLICKDASH_DATA_DIR` / `FLICKDASH_PLUGIN_DIR` / `HOME` / `FLICKDASH_CLIPBOARD=memory`，输出 `SELFTEST OK`、`exit requested, code=Some(0)`；插件会话经 macOS Seatbelt 沙箱真实启动，渲染→动作→剪贴板→Toast→no-view→存储→跨扩展派发→本地安装/禁用/卸载/重扫→偏好与 OAuth 状态机全链路通过。
  - 发现（既有行为，非本轮回归）：仅隔离 `FLICKDASH_DATA_DIR` 而**不隔离 `HOME`** 时，自检会失败于 `file rows do not match the injected listing`——新数据目录默认把用户主目录登记为授权根并索引，与注入列表计数不一致。自检请同时设置隔离的 `HOME`。
- **仍未实测（不得视为通过）**：
  - macOS 真机人工交互：物理热键呼出与 P95、中文输入法组合/选词、Esc 还原焦点、热键冲突与保存失败恢复、Tauri Dev 窗体中插件 UI 目视、真实 Keychain / 粘贴 / 选区 / OAuth / DeepL / GitHub、剪贴板图片与授权目录。
  - Windows 真机全部：安装包、WebView2、热键与输入、窗口/多屏 DPI、剪贴板/凭证、Job Object 真机行为与商店签名链路。
  - 本轮**未显示主面板、未抢焦点**（遵守 `BUILTIN_PREVIEW.md`；用户当时已有 `tauri dev` 实例在运行）。GUI 验收需用户在场，清单见第 8 节与 `docs/WINDOWS_CHECKLIST.md`。

### 2026-12-28 · 商店链路收口：索引路径统一、Ed25519 签名工具与更新回滚互操作

- **索引路径**。`flickdash_core::store_registry::DEFAULT_REGISTRY_URL` 统一为扩展仓库实际构建输出 `main/dist/registry.json`；旧 `main/registry.json` 仅作默认 URL 404 时的唯一回退（`LEGACY_REGISTRY_URL`），自定义 URL 不替换路径；`ExtensionStoreView` 索引输入框占位 URL 同步。
- **签名**。`cli` 新增 `keygen` 与 `sign <registry.json> [--out] [--key-id]`（`cli/lib/sign.mjs`）：去掉顶层 `signature` 后按对象键 UTF-8 字节序递归排序的紧凑 JSON 与 Rust `canonical_registry_payload` 逐字节一致（仅接受安全整数）；私钥只从 `FLICKDASH_REGISTRY_PRIVATE_KEY` 读取，不落盘不入日志。客户端 `signature_required` 策略（`store_registry.rs`）：`FLICKDASH_ALLOW_UNSIGNED_REGISTRY` 显式豁免 → `FLICKDASH_REQUIRE_REGISTRY_SIGNATURE` / 编译期公钥 `FLICKDASH_REGISTRY_PUBLIC_KEY`（`option_env!`，运行期同名 env 可覆盖）/ release 构建默认强制；沿用既有 `error.store.signature_*` 稳定错误码。
- **回归**。`store_interop` 新增：Node 签 → Rust 验（篡改、错公钥、缺公钥均拒绝）；CLI 真打包 v1→v2 更新（已撤销权限保持撤销、新增权限未授权）、篡改摘要拒绝、截断归档更新失败时旧版本与权限完整保留、卸载清理。`store_registry` 与 `store_cmd` 新增策略矩阵与默认 URL 单测；`npm run test:cli` 10/10。
- **已通过**。见上一条的合并后全量门禁。
- **待办（本仓库无写权限，需用户在有权限环境执行）**：`tianwening/flickdash-extensions` 远端发布 `dist/registry.json` 与归档（当前 main 上两个索引路径均 404、`.gitignore` 忽略 `/dist/`、CI 只上传 artifact），并重建符合原生合约的 `hello-flickdash`；生成并托管生产 Ed25519 密钥（公钥编译进发布构建），在真实 release 包上验收签名通过与未签名拒绝；macOS/Windows 真机下载/安装/更新/回滚/卸载。
- **注意**。release 构建默认强制签名；远端发布签名索引前，release 包打开商店会得到 `error.store.signature_required`（门禁的预期行为；本地验收可用 `FLICKDASH_ALLOW_UNSIGNED_REGISTRY=1`）。

### 2026-12-28 · Windows 插件运行时：Job Object 强制容器落地

- **范围与取舍**。实现 **Job Object 强制容器**（不依赖 Node 版本的 OS 级进程树与资源边界）；AppContainer 或最小权限令牌隔离本轮未实现，未假装完成。本机 `~/.cargo/bin/rustup` 工具链带 `x86_64-pc-windows-msvc` 标准库，`flickdash-platform` 的 Windows 目标 `cargo check/clippy --all-targets` 真实通过；整仓 Windows 目标仍受 `libsqlite3-sys` 需 Windows C 头文件限制，交由 Windows CI。
- **改动**。新增 `crates/platform/src/windows_sandbox.rs`（`CreateJobObjectW` / `SetInformationJobObject` / `AssignProcessToJobObject` / `IsProcessInJob`）：`KILL_ON_JOB_CLOSE`、`ACTIVE_PROCESS=1`、`PROCESS_MEMORY` / `JOB_MEMORY` 各 1 GiB；句柄由 `JobContainment` 持有，Drop 关闭句柄即内核回收进程树。`sandbox.rs` 增跨平台纯逻辑 `JobLimits` / `runtime_job_limits()` / `runtime_containment()`（与 macOS 同一 `FLICKDASH_PLUGIN_SANDBOX` 诊断开关，`seatbelt_enabled` 更名 `sandbox_enabled`）。`crates/core/src/host.rs` 增 `HostConfig::containment` 与 `Process._containment`，在 `spawn()` 后立即挂接，失败则杀子进程并返回 `error.plugin.sandbox_unavailable: <detail>`（不静默降级）；Windows 派生 Node 追加 `CREATE_NO_WINDOW`；`src-tauri/src/state.rs` 生产路径接入；中英词典同步新增错误码。
- **能保证 / 不能保证**。保证：运行时进程树随宿主退出/崩溃/回收被内核终止；运行时不能派生额外活动进程（Node <20 也生效）；1 GiB 内存上限。不能保证：文件读取、注册表、网络套接字（Job 不限制，Node 权限模型在 Windows 也不限网络）；Node <20 时连文件/子进程权限模型也没有（只剩 Job 容器）。AppContainer 方案（无 `internetClient`、仅授权读取 Node/运行时/插件目录、`PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` 自建 `CreateProcessW`）已写入 `docs/PLUGIN_SECURITY.md`，留待下一阶段。
- **已通过**。core 新增 2 项 host 测试（挂接且随回收释放、拒绝时稳定错误码）；platform 纯逻辑单测；合并后全量门禁；Windows 目标 platform clippy 零警告。
- **待验**。`windows_job_containment_tracks_and_terminates_the_child`（Windows-only 未运行）；真机 Node 在 Job 内启动/通信/回收、`ActiveProcessLimit=1` 与 `CREATE_NO_WINDOW` 的实际表现、嵌套 Job 环境下的 `AssignProcessToJobObject`、`error.plugin.sandbox_unavailable` 的端到端展示；`crates/core` / `flickdash` 的 Windows 目标编译（由 Windows CI）。
- **门禁不变**。AppContainer/令牌隔离与 Windows 真机验收完成前，第三方插件仍仅限受信，商店不开放。

### 2026-12-28 · 规范补充：主线程不阻塞与异步命令

- **改动**。`AGENTS.md` 的「技术约定」新增「主线程不阻塞与异步命令（强约束）」：明确同步 `#[tauri::command]` 与 `activate` 跑在窗口主线程；禁止在同步命令或主线程回调里等待外部进程（`.output()` / `.status()` / `.wait()` / 轮询 / `osascript` / Finder / System Events / `launchctl` 等）、扫描目录、读大文件、网络与跨应用 AX；会阻塞的命令一律 `async` + `spawn_blocking`；清空废纸篓、系统动作、用户脚本、重扫等触发型操作采用「校验并启动 → 记录 → 立即隐藏 → 后台等待 / 迟到失败走 `launcher://notice`」的即发即走模式；并写明可保留同步的有界范围、错误码与文案约定、复核五项与测试边界。只改规范文档，未改代码。
- **已通过**。`git diff --check`。
- **待验**。无（文档改动）。未提交或推送。

### 2026-12-28 · 其余主线程阻塞操作排查与异步化

- **排查范围**。逐项核对全部 `#[tauri::command]` 的同步/异步标注与其等待点（子进程、AppleScript、窗口 AX、目录扫描、浏览器书签/Profile 读取、插件与商店文件操作），以及 `activate` 的每个动作分支、命令热键派发、托盘与启动重扫路径。确认除清空废纸篓外，还有多处同步命令在窗口主线程上等待落盘、外部进程或其他应用。
- **系统动作**。`flickdash-platform` 把上一轮的 `empty_trash_detached` 推广为 `execute_detached(action, on_finish)`：macOS 上全部 `SystemAction` 只启动 helper 就返回，退出码、自动化拒绝（`-1743`）与失败由工作线程回调；非 macOS 委托现有同步 `execute`，保留同步报错（Windows 的 `Unsupported` 行为不变）。`commands.rs` 的 `system.*` 分支统一使用它，因此切换外观、重启、关机、注销、锁屏、睡眠、屏保也不再在按回车等 `osascript` / `pmset` / `open` 退出；触发后立即隐藏面板，迟到的失败走 `launcher://notice`（复用 `error.system.*`）。
- **用户脚本**。`scripts.rs` 的 `run_script` 改为 `start_script`：脚本 ID 解析与进程启动同步报错（`error.script.not_found` / `error.script.failed`），等待退出与 15 秒超时放到工作线程；`script:*` 分支触发后立即记录并隐藏，超时或失败通过 `launcher://notice` 发出稳定错误码（详细退出状态只作为技术细节，不再冻结面板）。
- **索引重扫**。`activate` 的 `rescan` 内置动作与 `settings_set` 打开「包含系统设置面板」改为后台线程调用 `rebuild_index`，结果由原有的 `launcher://index-updated` 刷新；`rescan` 命令改为 async + `spawn_blocking`，设置页仍等它完成后提示。启动与托盘重扫原本就在线程里，保持一致。
- **其余同步命令改为 async + `spawn_blocking`**：`app_control`（`restart` 最多等 2 秒）、`process_list`（每 2 秒轮询的 `ps` / `tasklist`）、`process_kill`、`system_metrics`、`uninstall_list`（遍历应用包并解析 `Info.plist`）、`bookmarks_search` / `bookmark_browsers`（每次输入的浏览器书签读取）、`browser_status`（读取各浏览器 Preferences）、`file_roots_add_canonical` / `file_roots_remove`（授权目录全量扫描）、`clip_image_preview`、`file_preview_image`（读图与 base64）、`set_plugin_enabled` / `uninstall_plugin`、`store_search_extensions` / `store_verify_and_install_local` / `store_uninstall_extension`、`autostart_status` / `autostart_set`（`launchctl` / `reg.exe`）。IPC 名称与参数不变；`spawn_blocking` 的 join 失败映射到已有错误码，仅新增 `error.bookmarks.load_failed`、`error.browser.status_failed` 两条双语文案。
- **自检适配**。`selftest.rs` 原来直接调用同步的 `plugin::set_plugin_enabled` / `uninstall_plugin`，改调内部同步 `refresh_plugin`；`autostart.rs` 单测改用同步 `set_now`。
- **未改的有界路径**。窗口布局（`window.*`、`window_layout_apply`）的 AX 调用已对每个应用设置 `AXUIElementSetMessagingTimeout`（0.15 / 0.5 秒），且依赖 AppKit 主线程，本轮保持原样；`file_roots_pick` 是原生模态对话框；`file_preview_text` 有 128 KB 上限；`launch_application` / `open_target` 只是 `NSWorkspace` / `ShellExecute` 启动请求；插件 `start_session` 只启动 Node 进程并发送消息，不等待握手。这些路径的耗时上限均不随数据量或外部 app 状态无限增长。
- **已通过**。`cargo test --workspace --offline -- --test-threads=1` 900 项（`flickdash` 158、`flickdash-platform` 216、`core` 474 + 7 + 5 + 1、`browser-bridge` 19、`geom` 10、`packages` 10）；`cargo clippy --workspace --all-targets --offline -- -D warnings`；`npm run check:all`（lint 0 警告、前端 553/553、i18n 2 语言 1876 键 / 370 后端键、IPC、对比度、SDK 10/10、CLI 8/8）；`npm run build`；`git diff --check`。
- **待验**。macOS 真机 Dev/Release：脚本超时/失败通知、重启/关闭/切换外观的即时隐藏与失败通知、取消/授权文件目录时的界面响应、书签逐字搜索、进程监控轮询、卸载列表与浏览器设置页的流畅度；Windows 目标未安装（`cargo check --target x86_64-pc-windows-msvc` 因缺少标准库失败），Windows 分支本轮未编译验证，需实机复核系统动作与各异步命令。未打包、提交或推送。

### 2026-12-28 · 清空废纸篓改为后台交给 Finder

- **原因**。`activate` 是同步 Tauri 命令，跑在主线程；`system.empty-trash` 分支同步调用 `system::execute`，macOS 上用 `osascript` 让 Finder 清空废纸篓并以 `.output()` 等它退出。废纸篓越大，或 Finder 因锁定项目弹窗、等待自动化授权时，等待就越久；WKWebView 渲染与窗口事件都在主线程，面板因此整体冻结，而且 `hide_window` 在 `execute` 之后才执行，等待期间面板一直停在屏幕上。
- **改动**。`src-tauri/crates/platform/src/system.rs` 新增后台派发（随后推广为 `execute_detached`，见上一条）：macOS 启动 `osascript` 后立即返回，由工作线程 `wait_with_output` 收尾；删除进度和完成音效仍归 Finder。`src-tauri/src/commands.rs` 的 `system.empty-trash` 分支改走该函数，触发后立即记录使用并隐藏面板；脚本稍后失败（如自动化权限 `-1743` 或 Finder `-128`）时通过已有的 `launcher://notice` 发出 `failure_code`（复用 `error.system.*` 词条）。非 macOS 仍同步返回 `Unsupported`，不伪装成功。
- **测试**。`flickdash-platform` 新增 `detached_system_outcomes_match_execute_errors`（成功 / `AutomationDenied` / `LaunchFailed` 映射与 `execute` 一致）、`empty_trash_command_keeps_count_guard`（空废纸篓计数保护仍在脚本里）、非 macOS 的 `detached_empty_trash_is_unsupported_off_macos`。macOS 单测不实际调用清空，避免清掉开发机真实废纸篓。
- **已通过**。合入上一条后的最终结果：`cargo test --workspace --offline -- --test-threads=1` 900 项；`cargo clippy --workspace --all-targets --offline -- -D warnings`；`npm run check:all`（lint 0 警告、前端 553/553、i18n 2 语言 1876 键 / 370 后端键、IPC、对比度、SDK 10/10、CLI 8/8）；`npm run build`；`git diff --check`。
- **待验**。macOS 真机 Dev/Release 清空较大废纸篓：触发后主界面立即隐藏且不冻结、Finder 完成后的系统音效；缺少自动化权限时后台 `launcher://notice` 的提示（此时面板已隐藏，Toast 仅在仍可见时能看到）；Windows 目标检查未执行（本机未安装 `x86_64-pc-windows-msvc` 目标，`cargo check` 因缺少标准库失败），Windows 仍应返回 `error.system.unsupported`。未打包、提交或推送。

### 2026-12-28 · 片段长度提示去除裸 `{cursor}` 占位符

- **问题**。无光标片段的长度摘要直接显示“（无 {cursor}）”，把开发者占位符暴露给用户，含义不明。
- **改动**。`SnippetsView.tsx` 不再向 `lengthInfo` 传入假的光标值；`zh-CN` / `en-US` 改为“总长度：{length} 字符（未设置光标位置）” / “Length: {length} chars (no cursor position)”。`snippetsView.test.mjs` 新增回归，确认无光标片段不出现裸 `{cursor}`。
- **已通过**。定向 `snippetsView` / `i18n` / `viewsRender` 35/35；`npm run check:all`（lint 0 警告、CSS 330/350、前端 553/553、typecheck、IPC 161/161、i18n 1874 键、对比度、SDK 10/10、CLI 8/8）；`npm run build`；`git diff --check`。未改 Rust。
- **待验**。macOS Tauri Dev 与 Windows WebView2 真机目视：中文和英文下长度摘要的换行与截断；未打包、提交或推送。

### 2026-12-28 · 文本片段预览移除重复“展开”按钮并澄清动作文案

- **问题**。文本片段预览卡片底部另画了一颗绿色“展开”按钮，它与底栏“预览展开 ↵”、行点击、回车、⌘K 首项是同一个动作（展开占位符并复制到剪贴板）；预览内部多出第五个入口且名称不一致，看起来重复又费解。
- **改动**。`SnippetsView.tsx` 移除预览卡片内的动作按钮行及未被任何生产入口使用的 `onCopy` 死接口；主操作统一只由共享底栏、行点击、回车和 ⌘K 动作面板提供。`zh-CN` / `en-US` 将 `snippets.expand` 与 `footer.previewExpand` 统一改为“展开并复制” / “Expand & Copy”，同步 `docs/design/CONTEXT_ACTIONS.md` 登记表。更新 `snippetsView.test.mjs`：预览不再渲染按钮，禁用态仍阻止展开，空态/光标/剪贴板禁用提示保持；`emojis.test.mjs` 文案同步。
- **已通过**。定向 `snippetsView` / `viewsRender` / `emojis` / `contextActions` / `feedbackFlow` 107/107；`npm run check:all`（lint 0 警告、CSS 330/350、前端 552/552、typecheck、IPC 161/161、i18n 1874 键、对比度、SDK 10/10、CLI 8/8）；`npm run build`；`git diff --check`。仅前端与双语文案改动，未改 Rust。
- **待验**。macOS Tauri Dev（WKWebView）与 Windows WebView2 真机目视：文本片段预览卡片无按钮后的留白、底栏“展开并复制”文案宽度与深浅色；未打包、提交或推送。

### 2026-12-28 · 动作结果反馈统一走共享 ToastStack

- **统一路径**。按 `INTERACTION_SYSTEM.md` 第 4 节与交互验收的“统一成功/错误反馈”，把 `useLauncher.ts` 里片段展开/复制、剪贴板模拟恢复的瞬时成功提示，以及剪贴板/片段动作失败提示，全部从底栏 `status` / 行内 `subviewError` 改走共享 `notify(...)` → `ToastStack`（成功 `success`、失败 `error`），自动消失；底栏胶囊只保留文件路径/目录前缀这类持续选中状态。页面加载失败仍走内容区错误提示。
- **顺带修正**。`runClip` 改为返回真实成功布尔值，`restoreClipAt` 仅在恢复成功时提示「已复制到剪贴板」，避免动作失败仍误报成功。
- **回归**。新增 `src/__tests__/feedbackFlow.test.mjs` 3 项：瞬时动作结果不得写入底栏 `status`、必须走 `notify(..., "success")`；剪贴板与片段动作失败走共享 Toast、页面加载错误保持行内；持久选中状态仍留在底栏。
- **已通过**。定向 `feedbackFlow` / `emojis` / `snippetsView` / `clipboardHistory` 44/44；`npm run check:all`（lint 0 警告、CSS 330/350、前端 551/551、typecheck、IPC 161/161、i18n 1874 键、对比度、SDK 10/10、CLI 8/8）；`npm run build`；`git diff --check`。未改 Rust、未新增文案或 i18n 键。
- **待验**。macOS Tauri Dev（WKWebView）与 Windows WebView2 真机目视：片段展开/复制、剪贴板模拟恢复、失败 Toast 的右上浮出位置、自动消失与深浅色观感。未打包、提交或推送。

### 2026-12-28 · 底栏状态文字与列表重影修正

- **原因**。`Footer` 左下角的 `status` 一直是无底板裸文字，和悬浮胶囊不同；在文本片段等全出血滚动列表里，数据行会滚动到悬浮底栏下方，状态文字直接叠在列表行上，出现“已复制片段 … / 末行片段”重影。
- **改动**。`src/components/Footer.tsx` 新增 `statusPillClass`，把 `status` 包进与 `leftContent` / 右下角操作胶囊同款的 34px 磨砂玻璃胶囊（`backdrop-blur-2xl`、圆角、截断），不再以裸文字压在列表上。`src/__tests__/emojis.test.mjs` 新增 1 项回归，断言状态位于独立磨砂胶囊内。
- **已通过**。`node --test src/__tests__/emojis.test.mjs` 13/13；`npm run check:all`（lint 0 警告、CSS 330/350、前端 548/548、typecheck、IPC 161/161、i18n 1874 键、对比度、SDK 10/10、CLI 8/8）；`npm run build`；`git diff --check`。仅前端界面样式改动，未改 Rust、未新增文案或 i18n 键。
- **待验**。macOS Tauri Dev（WKWebView）与 Windows WebView2 真机目视：文本片段页复制/展开后状态胶囊与列表末行、左右胶囊对齐及深浅色磨砂效果。未打包、提交或推送。

### 2026-12-28 · 商店索引 404 诊断与错误提示细分

- **诊断**。远端 `tianwening/flickdash-extensions` 的 `main` 分支可访问，但没有发布索引文件：`main/registry.json` 与 `main/dist/registry.json` 均返回 HTTP 404。仓库 `.gitignore` 忽略 `/dist/`，CI 仅上传 `flickdash-registry` artifact，不提交或部署索引；客户端此前把 404 与网络错误统一显示为“拉取扩展索引失败”。本地 `extensions/hello-flickdash` 仍不符合原生宿主合约：`name` 含空格（应为插件 id）、入口声明在 `dist/hello.js`（宿主只认根目录 `<command>.js`），归档内也只有 `dist/hello.js`。
- **改动**。`src-tauri/src/store_cmd.rs` 在所有索引候选均返回 404 时返回稳定错误码 `error.store.registry_not_found`（界面文案“商店索引尚未发布（404）”），其他失败保留 `error.store.fetch_failed: <detail>`；新增 `registry_fetch_reports_not_found_only_when_every_candidate_returned_404` 单测。同步 `zh-CN`/`en-US` 词典（1874 键）与 `docs/STORE_RELEASE.md` 的远端发布缺口记录。客户端商店 UI、索引/归档校验、安装/更新/回滚与本地模拟流程均已实现，缺的是远端商店索引与归档的实际发布。
- **已通过**：`cargo test -p flickdash store_cmd::tests` 7/7、完整 `cargo test --workspace --offline -- --test-threads=1` 896 项、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`npm run check:all`（前端 547、i18n 1874 键）、`npm run build`、`git diff --check`。
- **待办（需扩展仓库写入授权）**：在商店仓库提交/部署可访问的 `registry.json` 与归档（根目录索引或 GitHub Pages/Releases），统一客户端默认 URL；按原生 SDK 合约重建 `hello-flickdash`。本轮未修改或推送商店仓库。

### 2026-12-28 · 卸载确认弹窗与真实卸载结果修正

- **确认弹窗可读性**。定位到玻璃材质下 `bg-background/95` 仍继承了半透明底色，文字像浮在背景上。确认框改为不透明 `--c-elevated` 表面，标题 15px、正文 13px 并提高行距，补充 `aria-labelledby` / `aria-describedby`。破坏性确认的警示三角改为琥珀警告色，主操作按钮保留红色，区分「有风险」与「破坏性动作」。
- **键盘操作**。原捕获阶段监听到 Enter 后直接 `stopPropagation`，连已聚焦按钮的原生激活也被截断，表现为按回车无反应。现在初始焦点仍在安全的「取消」；Enter 只激活当前聚焦的按钮，Tab 在两按钮间循环，方向键左右切换，Esc 取消，打开与关闭时恢复原焦点；同一请求仍最多回应一次。新增 `src/lib/confirmDialogKeys.ts` 与 3 项纯逻辑回归，并扩充渲染断言。
- **macOS 真实退出与验证**。移入废纸篓前按精确应用包路径匹配运行中的实例并请求正常退出，最多等待 3 秒；应用未退出则返回 `error.uninstall.running` 且不移动应用包。移入后验证原路径已不存在，再通知文件系统刷新。后端同时返回是否已经验证完成；Windows 厂商卸载程序仅启动时返回未验证，前端显示「已启动卸载程序」，不再误报已卸载。卸载请求按应用 ID 去重，避免等待期间重复派发。
- **深度卸载方案**。新增 [UNINSTALL.md](design/UNINSTALL.md)：扫描、复核、最终确认、逐步执行和重新扫描五段流程；macOS Bundle ID/固定目录证据与共享容器边界；Windows 以厂商卸载程序为准、完成后再验证注册表；默认不勾选用户数据与共享数据，管理员级系统项单列。
- **已通过**。目标回归 14 项与前端全量 546 项通过；`npm run check:all`（lint 0 警告、CSS 330/350、typecheck、`check:ipc` 161/161、`check:i18n` 2 语言 1873 键 / 367 后端键 / 26 运行时键、`check:contrast` 550 组分级对比度全过、`check:sdk` 10 项、`test:cli` 8 项）、`npm run build`、`git diff --check`；Rust 工作区串行 895 项、`cargo clippy --workspace --all-targets --offline -- -D warnings`。
- **浏览器实测**。Google Chrome 159.0.8154.113，720×500、玻璃材质、浅色与深色：确认框表面计算值分别为不透明 `rgb(255, 255, 255)` / `rgb(28, 30, 35)`；标题 15px、正文 13px；警示图标为 `rgb(158, 107, 23)` / `rgb(229, 183, 90)`。实测初始焦点在取消，Enter 回应取消且焦点恢复；Tab 循环、右方向键移向卸载、Enter 回应确认一次、Esc 取消均通过。
- **待验**。真实 macOS Dev 中卸载一个正在运行的合成/测试应用，确认退出等待、Dock 图标消失、废纸篓与列表移除；用户手动固定在 Dock 的非运行图标属于 macOS Dock 行为，需真机区分 `noteFileSystemChanged_` 后是否自动清理；Windows 真机厂商卸载流程与「已启动/已验证」提示；Windows 完整构建。未提交或推送。

### 2026-12-28 · 插件运行时沙箱加固与回归（Node 权限模型、环境清空）

- **改动**。`src-tauri/crates/platform/src/sandbox.rs` 为 Node 20+ 附加 Node 权限模型：Node 22.13+/23.5+/24+ 使用 `--permission`，Node 20–23 旧版使用 `--experimental-permission`；`--allow-fs-read` 仅放行运行时脚本、运行时父目录、插件根目录与插件数据目录，默认拒绝写入、`child_process`、`worker_threads`、原生 addon 与 WASI。macOS 默认继续使用 Seatbelt 并在同一命令追加权限参数；显式 `FLICKDASH_PLUGIN_SANDBOX=off` 或 `sandbox-exec` 缺失时，Node 20+ 退回仅权限模型，Node <20 不包装。`src-tauri/crates/core/src/host.rs` 启动运行时前 `env_clear()` 清空宿主环境，Windows 仅补回 `SystemRoot`、`WINDIR`；`state.rs` 把 `plugin_dir`、`data_dir/plugins`、运行时父目录作为只读根传给沙箱。商店更新确认收敛到 `src/lib/pluginPermissions.ts` 的 `extensionUpdateConfirmation`，商店列表与扩展详情页共享同一权限差异、域名差异和新增授权集合（仅授权新增项，已撤销权限保持撤销）；详情页优先使用宿主读取的已安装清单权限元数据，并在本地清单尚未加载且无已安装元数据时禁用更新按钮，避免把已撤销权限误判为新增并重新授权。
- **测试**。`sandbox.rs` 4 项：权限参数版本映射、Seatbelt 默认/关闭策略、Seatbelt 配置静态断言、真实 Node 探测（读取允许的插件文件成功；写入、插件目录外读取、HOME 读取/列目录、`child_process`、`worker_threads`、本机 TCP 回环连接均被拒绝）。`host.rs` 新增哨兵环境变量测试验证宿主环境不泄漏（macOS 只允许 Node 启动时生成的 `__CF_USER_TEXT_ENCODING`，Windows 仅允许 `SystemRoot`/`WINDIR`）。新增 `src/__tests__/extensionUpdateUi.test.mjs` 与 `pluginPermissions.test.mjs` 断言：更新确认只包含新增权限/域名、未声明清单不授权、已安装权限不重复列为新增、详情页更新卡片展示权限差异、缺少已安装元数据时更新按钮禁用且不显示误导性结论、商店更新行主动作使用升级图标而非安装/卸载。顺带补 `src-tauri/src/packages.rs` 对并行新增 `PlatformError::ApplicationStillRunning` 的错误码匹配，恢复工作区编译。
- **已通过（本机 macOS 自动化）**：`cargo test --workspace --offline -- --test-threads=1` 895 项（app 155、browser-bridge 19、core 474 + fuzz 7 + oauth 5 + store_interop 1、geom 10、packages 10、platform 214）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 零警告；`npm run check:all`（lint 0 warnings、CSS 330/350、前端 547、typecheck、IPC、i18n 1872 键、对比度、SDK 10、CLI 8）；`npm run runtime:build` 与运行时测试 111/111；CLI 8/8；官方插件 developer-tools 16/16、translate 10/10、github 10/10，三插件 `validate`/`package` 通过；Raycast 合成导入 E2E 21/21；`npm run build`；`git diff --check`。
- **待验（未实际运行，不得视为通过）**：Windows 无 AppContainer/受限令牌/Job Object 强制隔离，Node 权限模型不限制网络且 Node <20 时 Windows 无进程级权限模型，Windows 真机全部安全项未跑；macOS Tauri Dev 真机中插件启动的实际 Seatbelt 路径与应用资源加载未跑；真实 Keychain/Credential Manager、真实粘贴/选区、DeepL/GitHub 外部服务、商店生产发布与签名未跑。
- **下一步**：Windows 强制隔离与双端真机验证；`Network.fetch` 宿主侧取消令牌；商店索引路径统一与生产公钥/签名流程（需独立写权限）；官网开发者中心 TODO。

### 2026-12-28 · 双栏视图首次加载居中修正

- **原因**。剪贴板、文件搜索、文本片段是双栏全出血布局，`.body` 不预留底部内边距，而 `Footer` 以绝对定位悬浮在底部。初始 `LoadingState` 作为 `.clip-history` / `.file-search` 的 `flex-1` 子项按整个 `.body` 居中，视觉中心落在悬浮底栏占用范围内。720×500 WKWebView 实测根面板中心 y=250，加载点中心 y=278，偏下 28 px；单栏列表的 `.body` 已有底部内边距，因此不受影响。
- **改动**。`LoadingState` 新增 `reserveFooter`，开启时使用 `pt-12 pb-[104px]`（原有 48 px 底部留白 + 56 px 悬浮底栏高度），只在四类双栏视图的整页初次加载状态和对应 Suspense 回退中启用；列表滚动的全出血、底部渐隐与 `pb-[52px]`、`data-scrollbar-inset-bottom` 均未改。`src/__tests__/loadingState.test.mjs` 增加该模式的回归断言。
- **实测**。同条件延迟 `clip_history` 触发首次加载，WKWebView 720×500 下加载点中心由 y=278 移到 y=250，与根面板中心一致，不再压向底栏；`npm run check:all`（539/539）、`npm run build` 与 `git diff --check` 通过。未改 Rust，未提交或推送。

### 2026-12-28 · 原生插件平台第二阶段（SDK、CLI、官方插件、安全与商店链路）

- **SDK 与运行时**。核对 `sdk/api/index.d.ts`、`plugin-runtime/src/{flickdash,api,host,loader,main}.js`、Rust `capabilities.rs`/`permissions.rs`/`plugin.rs`/`state.rs` 的调用链；`environment` 改为每会话隔离快照（含 `extensionVersion`，并发会话互不覆盖）；`Action.Paste`/`pasteText` 统一走 `Clipboard.paste`；补齐 `Network.fetch`、`Secrets`、`OAuth.PKCEClient` 运行时—宿主协议测试与取消/错误码/旧回调失效验证；新增 `SDK_API_MATRIX.md` 与版本/废弃策略。
- **权限与安全**。默认拒绝未声明/未授权能力；宿主逐条校验会话、参数、清单与安装授权；升级保留既有授权并默认拒绝新增权限；撤销权限立即停会话。新增 macOS Seatbelt 包装（`crates/platform/src/sandbox.rs`，默认开启，可用 `FLICKDASH_PLUGIN_SANDBOX=off` 诊断关闭）：限制文件读取到 Node 安装/运行时/插件根目录、禁止写入与网络；新增实际 Node 探测测试。Windows 强制隔离（AppContainer/受限令牌/Job Object）尚未实现，继续只允许受信插件。新增 `PLUGIN_SECURITY.md`。
- **CLI（`@flickdash/cli` 预览，不发布 npm）**。`create/build/validate/test/dev/package` 完整可用；三模板；CommonJS + external 合约；源码→产物清单转换；`validate` 检查源码/产物清单一致性、敏感文件、符号链接、禁止导入；`dev` 改为逐目录非递归监听并支持源码改动重建，`.flickdash/dev` 与正式安装隔离；`--launch` 必须显式 `--app-dir`/`FLICKDASH_APP_DIR`；`package` 输出确定性 ZIP、sha256、sizeBytes、registry entry 与 metadata；新增 `PLUGIN_CLI.md`。
- **官方插件（`official-plugins/`）**。Developer Tools（5 命令本地工具）重新同步类型并重跑 16 项测试；新增 Translate（表单/选区翻译、源/目标语言、偏好、Secrets 凭证、固定 DeepL 域名、加载/错误/取消、复制、双语，10 项测试）；新增 GitHub（PKCE OAuth 授权/换票/令牌存储、退出授权、仓库搜索、Issues/PR、分页、打开浏览器/复制 URL、双语，10 项测试）。全部使用 `@flickdash/api`，无 `@raycast/api`/宿主私有接口；模拟宿主验证，真实服务待验。新增 `PLUGIN_DEVELOPMENT.md`。
- **商店链路**。搜索结果补充安装版本权限与域名；安装/更新确认框展示完整权限与新增权限/域名；更新确认后仅授予本次新增权限（已撤销权限保持撤销）；本地安装/远程安装统一走 `install_or_update`；新增 CLI 归档 → Rust registry 解析 → sha256 校验/篡改拒绝 → 归档安装互操作测试；记录索引签名、路径差异、下架与回滚规则到 `STORE_RELEASE.md`。扩展仓库本轮只读核对，未修改。
- **Raycast 导入**。继续使用合成夹具与模拟注册器；`node scripts/raycast-import-e2e.mjs` 21/21 通过（夹具、加密归档拒绝、预览/报告隐私、冲突默认 skip、回滚区分、UI 渲染）；未读取个人 Raycast 数据、未改动真实系统注册。
- **已通过（本机 macOS 自动化）**：
  - `npm run check:all`：lint 0 warnings、CSS 330/350、前端 538 项、typecheck、IPC、i18n 1871 键、对比度、`check:sdk` 10 项、`test:cli` 8 项全部通过。
  - `npm run build`：通过（`vite build` 469ms）。
  - `node --test --test-concurrency=1 plugin-runtime/test/*.test.mjs`：111/111 通过。
  - `cargo test --workspace --offline -- --test-threads=1`：892 项全部通过（app 155、browser-bridge 19、core 473 + fuzz 7 + oauth 5 + store_interop 1、geom 10、packages 10、platform 212；含新增 Seatbelt、更新回滚、商店互操作测试）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：通过（修正 2 处 Strict lint：`sandbox.rs` 切片借用与 `plugin.rs` 无意义 `drop(state)` 后重跑）。
  - 官方插件 CLI 测试：developer-tools 16/16、translate 10/10、github 10/10；三插件 `build/validate/package` 通过，归档输出到 `src-tauri/target/*-release/`（非发布制品）。
  - `node scripts/raycast-import-e2e.mjs`：21/21 通过。
  - `git diff --check`：通过。
- **待验（未在真实环境运行，不得视为通过）**：
  - macOS Tauri Dev 真机启动插件时的 Seatbelt 实际路径/应用资源加载与真实粘贴；Windows 真机全部插件与安全项。
  - Windows 强制隔离方案实现与双端验证；真实 Keychain/Credential Manager；真实 DeepL/GitHub OAuth/网络服务与真实商店下载/发布/生产签名密钥。
  - 原生 Tauri 窗体的深浅色视觉与键盘/滚动人工验收；所有真实平台数据迁移。
- **未完成/下一步**：Windows 强制隔离与双端实机验收；Network.fetch 宿主侧取消令牌；商店索引路径统一与生产公钥/签名流程（在获授权的扩展仓库任务中进行）；商店更新 UI 组件级回归补测；官网开发者中心七项内容（已记入 EXTENSIONS.md TODO）。

### 2026-12-28 · Emoji 内存预热 A/B（未采用）

- **试验方案**。进入 Emoji 后等待 80 ms，以 3 ms/帧的预算在空闲帧把接下来 128 个 Emoji（约 2–3 屏）绘制到一张按设备像素比放大的 2D Canvas，使用与列表相同的 `Apple Color Emoji` / `Segoe UI Emoji` / `system-ui` 字体与当前肤色；用户一滚动立即取消。只驻留内存，不写数据库或磁盘。
- **对照方法**。保留试验前 `dist` 与试验后独立构建，在 720×500 原生 WKWebView 中以 ABBA 顺序交替测量，均为全新进程；120 Hz 解锁与默认约 60 fps 各测 4 / 4 与 2 / 2 轮。预热在进入页面后 243–254 ms 内完成，滚动开始前已结束，`openMs` 未增加。
- **结果（无收益）**。120 Hz 解锁下冷态首次下滚 P95 中位数均为 18.5 ms（四轮区间都 18–19 ms），P99 中位数基线 25 ms、候选 23 ms，>16.7 ms 帧中位数基线 21、候选 22.5，>33.3 ms 基线 0、候选有一轮 1 帧；默认 60 fps 下冷态首次下滚 P95 基线 23–24 ms、候选 24–25 ms，候选还出现一次拖动/跳转长帧。两组均无空白，挂载保持 376–378 项。
- **结论与处理**。轻量 Canvas 字形预热没有带来可复现收益，说明它未命中 DOM 行的主要光栅路径，或高速甩动时的新增字形成本贯穿整段滚动，预热两三屏无法覆盖。按“没效果就舍掉”的约定，已移除全部试验代码与临时探针字段；不保留磁盘缓存。保留原共享缓冲与 44 行 overscan 方案，不把未验证的预热写进产品。

### 2026-12-28 · 长列表 120 Hz 滚动实测与共享滚动缓冲加固

- **120 Hz 测试宿主**。新增 `scripts/scroll-perf/`（`wk-scroll.swift`、`fixture.js`、`probe.js`）与 `scripts/scroll-perf.mjs`、`npm run perf:scroll`。用隔离生产构建和合成 Tauri IPC、720×500 无边框 WKWebView，合成真实像素滚轮。夹具覆盖 10,000 首页结果、10,000 文件、完整 Emoji、5,000 书签、2,000 标签页、5,000 窗口、2,000 工作区、5,000 文件正文与 3,000 截图。滚轮按 8,000 px/s 各方向 3 秒，另有 0.75 秒拖动与半程跳转；输出 P50/P95/P99、最长帧、超过 8.33/16.7/33.3/50 ms 的帧数、空白帧和挂载峰值，并断言空白为 0、挂载不超上限。`--unlock-120` 仅在测试宿主中解除 WebKit 默认近 60 fps 的页面更新偏好（私有 `PreferPageRenderingUpdatesNear60FPSEnabled` 开关，不影响产品构建）；机器内置 Liquid Retina XDR 屏为 1512×982 点、120 Hz，外接屏 60 Hz。解锁前基线 rAF 平均约 16.6 ms，解锁后约 8.3–8.5 ms；未解锁的 Tauri WKWebView 仍按约 60 fps 更新页面。
- **120 Hz 复现（改前）**。共享 `useVirtualRows` 默认上下各 12 行（38 px 行约 456 px）时，八个短行列表均有单帧空白：首页 5/5（下行/上行），文件 3/4，书签 5–7/6，标签页 5/5，窗口 7/6，工作区 6/6，文件正文 7/5，截图 6/7；Emoji 因单独 20 行（约 1.68K px）为 0/0。20 行试验仍让首页、书签、文件正文出现 1–2 帧空白。帧间隔本身多在 P95 10–11 ms，说明主要是挂载窗口追不上异步滚动，不是整页主线程持续卡死。
- **改动**。`src/hooks/useVirtualRows.ts` 默认 `overscan` 12→44 行，短行约 1.7K px，与 Emoji 的 20 行像素缓冲对齐；`ResultList`、`FileSearch`、`BookmarksView`、`BrowserTabsView`、`DesktopSearchView` 自动继承。Emoji 继续用 20 行（84 px 行高约 1.68K px）。`src/__tests__/virtualLists.test.mjs` 增加共享 Hook 默认缓冲回归（38 px 行 ≥ 1344 px 且 ≤ 48 行），并把列表有界挂载阈值从 <40/<60 调到 <80。`scripts/home-browser.mjs` 主页挂载上界改为 `ceil(height/39)+88+1`，文件搜索有界断言调到 <140。`docs/design/LARGE_LISTS.md` 记录默认缓冲与 120 Hz 验收命令。
- **已通过（本机 macOS，最终 dist）**。120 Hz 解锁下的完整 36 项测量（9 个长列表 × 滚轮上行/下行、0.75 秒拖动、半程跳转）空白全部为 0；挂载峰值 Emoji 376–378 项、其余 99–102 行。短行列表 P50 8–9 ms、P95 10–12 ms、P99 11–17 ms，绝大多数帧 ≤16.7 ms。默认 WKWebView（60 fps 上限）下 9 个长列表上下行均 0 空白；短行列表 P95 18–19 ms、最长帧 ≤31 ms、无 >33.3 ms 帧；Emoji 冷滚 P95 24 ms、P99 34 ms、最长 34 ms、2 帧 >33.3 ms，暖回滚与拖动 P95 ≤19 ms。Chromium 159 `node scripts/home-browser.mjs dist emoji-scroll`：3 轮各 601 帧、P95 16.7 ms、慢帧 0、空白 0、峰值 376 项；DOM 490→490、JS 堆 7,696→8,040 KiB 无持续增长；`file-large` 通过，挂载首/中/尾 51/99/52 行；`npm run check:all` 534/534、`npm run build`、`git diff --check` 通过。
- **未达到或无保证**。Emoji 冷态首次全速下滚在 120 Hz 解锁下仍有约 24–37 帧 >16.7 ms、0–8 帧 >33.3 ms、P95 20–28 ms、最长 33–39 ms；暖回滚/拖动/跳转 P95 10–13 ms。其余列表个别冷滚长帧受机器负载影响（同一轮 `file-contents` 出现 60–64 ms，复测两轮 P95 10–12 ms、最长 ≤20 ms）。本轮测试期间系统负载均值约 7–8（mds/WindowServer/Chrome）；也曾在高负载下测到 Emoji 冷滚 P95 53 ms、最长 98 ms。不能据此承诺所有冷态、任意负载下 120 Hz 满帧；Windows WebView2 与原生 Tauri 窗体未测。
- **待验与下一步**。原生 Tauri Dev 窗口（macOS 真实玻璃/触控板与 Windows WebView2）仍需用户实机确认；本轮未打包、提交或推送。若要继续压低 Emoji 冷滚长帧，下一步需优化单行挂载/字形光栅或增加预热，而不是继续加 overscan；`--unlock-120` 私有开关只用于压测，不建议进入产品代码。

### 2026-12-28 · Raycast 剪贴板历史、便签和窗口布局导入

- **改动**。首次引导和「设置 → 隐私与数据 → 导入数据」可预览八类数据。剪贴板和全局快捷键默认不选，便签和布局有可写记录时默认选中。选择文件、预览及完成页提示用户去 Flickdash 扩展商店查找并安装替代扩展。扩展清单只读，新增 nodeExtensions 名称识别。同步[迁移规范](RAYCAST_IMPORT.md)、[平台优先级](EXTENSIONS.md)和 README。
- **边界**。加密 .rayconfig 文件读取上限调到 64 MiB，独立 JSON 仍为 8 MiB。仅追加剪贴板文本，按来源排除、保留期、剩余条数和字节数过滤，不挤掉本地记录。手动导入不更改或启动后台捕获。便签保留文字、标题和置顶。两类正文不进入预览或报告。布局保存为工作区，只在用户主动恢复时根据唯一的已打开窗口和当前屏幕定位。旧快照继续按原有规则匹配。无法识别的布局整组跳过。
- **已通过（本机 macOS）**。cargo test --workspace --offline -- --test-threads=1 共 870 项，cargo clippy --workspace --all-targets --offline -- -D warnings。npm run check:all（前端 533 项、SDK 2 项、双语 1818 键、CSS 330/350、IPC 与对比度等），npm run build 输出到独立 .tmp-ui-preview/migration-1798422178。node scripts/raycast-import-e2e.mjs 21/21，含合成加密归档真实 Rust 预览与 React 联测。git diff --check 通过。旧测试中作非法类别的 notes 已改为 unknown，补了正例和跨类别选择验证。
- **模拟实测**。非持久 WKWebView 760×540，首次引导浅色、设置深色，模拟 IPC 载入 Rust 合成归档的八类结果。确认敏感正文不出现在 React 根节点、快捷键未匹配时禁用、剪贴板默认不选、取消零写入、再选并勾选剪贴板后仅提交指定五类一次、完成页显示商店提示。内存 SQLite 覆盖去重、保留本地数据、逆序恢复和写入失败撤销。工作区测试模拟两倍缩放、无标题唯一匹配和多窗口跳过，未实际移动窗口。
- **待验与下一步**。用隔离配置在真实 Raycast 各版本导出合成内容，核对字段、未标记敏感文本风险、富文本及多显示器降级。macOS Tauri Dev 真机、Windows 构建及 WebView2、真实系统注册和工作区恢复仍待验。未使用个人导出、未打包、未提交或推送。

### 2026-12-28 · Emoji 快速滚动卡顿与整屏空白复发修复

- **复发原因**。上一轮只移除了缓冲行的 `content-visibility: auto`，把最长连续未命中从 22 帧降到 1 帧，没有归零，也没有零空白的回归断言。本轮同条件复测发现 Emoji 只沿用共享虚拟列表的 6 行缓冲（每侧约 504 px）。WKWebView 连续快速滚动时，React 虚拟窗口的异步提交约落后 4 帧，全速甩动一次跨过约 10 行（844 px），滚动区周期性露出尚未挂载的空白，底栏仍保留旧选中项，与截图一致。全速往返每轮 5–10 个空白帧；4 帧内拖到 3709 px 时连续 4 帧空白。
- **改动**。保留异步提交（强制同步 `flushSync` 虽能把空白降到 0，但冷滚 P95 升到 28–37 ms、部分帧超过 33 ms，不予采用）。`src/components/EmojiPickerView.tsx` 将 Emoji 自己的 `overscan` 从 6 行提高到 20 行（约 1680 px），共享 `useVirtualRows` 不改，挂载量仍有界。
- **回归保护**。`src/__tests__/virtualLists.test.mjs` 新增缓冲断言（≥ 1344 px 且 ≤ 24 行）并同步挂载上界；`scripts/home-browser.mjs` 的 `emoji-scroll` 对每轮增加 `blank === 0` 与挂载上限断言，端点 Emoji 挂载上界同步调整。
- **已通过（本机 macOS）**。最终 `dist` 的独立 WKWebView（720×500、完整 2,150 项、合成系统滚轮）：全速往返 3 轮全部 0 空白帧；冷滚向下 P95 22–25 ms、回滚 19 ms，3 秒内超过 33.3 ms 的帧 0–3 个；40/80/160 px/帧均 0 空白、P95 19–22 ms；4 帧拖到 3709 px 的空白帧由 4 降为 0，稳定后挂载 47 行。Chrome 159 `node scripts/home-browser.mjs dist emoji-scroll`：3 轮各 601 帧、P95 16.7 ms、慢帧 0、空白 0、峰值挂载 376 项；DOM 490→490、JS 堆 7,637→8,005 KiB，无持续增长（改前峰值 160 项）。`npm run check:all` 532/532（lint 零警告、CSS 330/350、IPC 159/159、i18n 1807 键等）、`npm run build`、`git diff --check`。
- **失败（既有，与本次无关）**。`node scripts/home-browser.mjs dist emoji` 的 `.lucide-layout-grid` 数量断言失败（实际 0），因筛选图标早先已改用 `FilterGlyphs`，脚本未同步；未改动无关代码。
- **待验**。原生 Tauri Dev 的 macOS 玻璃窗体、Retina 与真实触控板惯性滚动；Windows WebView2 真机。上述为独立 WKWebView 与 Chromium 对照，不等同于原生窗体实测。未改 Rust，未打包、提交或推送。

### 2026-12-28 · Raycast 用户数据迁移与 Flickdash 原生 SDK 预览

- **方向与规范**。按[平台路线](EXTENSIONS.md)冻结扩大旧兼容层的投入。更新主仓协作规则、计划、README 和[数据迁移规范](RAYCAST_IMPORT.md)，[SDK 文档](SDK.md)与官网开发者中心 TODO。按用户要求同步独立商店仓库的 AGENTS、README、贡献说明、作者合约及清单互操作要求，仅改该仓文档。
- **导入**。首次引导与设置共用只读预览、显式勾选和单次确认。片段、快捷链接、别名之外新增顺序收藏和默认不选的全局快捷键，扩展清单只读。校验源内容及目标 ID，冲突跳过，系统预留成功后写入，提交前回调无效，失败释放并逆序撤销。仅用合成数据，未触碰真实配置。预览明细 200 条上限，快捷键优先，未展示完整时禁用整类。未识别字段、链接内嵌别名、多参数语义与未安装扩展命令见迁移规范。
- **SDK**。新增私有 @flickdash/api 类型、本地会话模块、view / no-view 样例和 check:sdk 门禁。现有 Rust 读取器识别商店小写平台值，回归覆盖包 ID、命令名与实际根目录入口。未发布 npm 包或新增依赖，普通 Node 仍限可信插件。商店原有 hello-flickdash 展示名和嵌套入口与客户端约定不符，样例仅验证打包。生成索引与客户端默认 URL 路径也待统一。
- **已通过（本机 macOS）**。cargo test --workspace --offline -- --test-threads=1 共 864 项，cargo clippy --workspace --all-targets --offline -- -D warnings。npm run check:all（前端 532 项、SDK 2 项、i18n 双语 1807 键、CSS 330/350、IPC 等），npm run build 输出到全新 .tmp-ui-preview/sdk-import-1798421081。npm run runtime:build 和运行时全量 103 项通过（含上述 SDK 2 项）。商店验证器分别读取原例与原生 SDK 测试包，商店自测 2/2。修复最低 Rust 版本不支持的调用、旧导入脚本的 TSX 加载及过时错误断言，node scripts/raycast-import-e2e.mjs 20/20 通过。两仓 git diff --check 通过。
- **模拟实测**。本机非持久 WKWebView，760×540，浅色首次引导与深色设置页，真实 React 组件配合模拟 IPC 和合成 Rust 预览。验证输入归档密码、预览零写入、取消、再选、勾选快捷键、提交一次及报告。未运行真实 Tauri Dev 或系统级注册。工作区同期存在 Emoji、虚拟列表及浏览器脚本的独立改动，本轮未修改这些文件。
- **待验与下一步**。两个平台均需核对 Raycast 实际生成的合成导出与字段覆盖、系统抢占及重启持久化、Tauri 键盘和焦点。Windows 完整构建及 WebView2 待验。下一步按顺序用开发者工具、翻译、GitHub 验证原生 SDK，再补审核发布、隔离与官网。未打包、提交、发布或推送。

### 2026-12-28 · 阶段性提交前门禁复核

- **范围**。把近期累积的未提交改动固化为本地检查点：上下文动作面板优化阶段 A–C、长列表虚拟化与筛选菜单统一、桌面搜索（窗口 / 工作区 / 文件正文 / 截图 OCR）、视频封面缓存、文档预览与窗口操作等；含 110 个已跟踪文件修改与 44 个新增文件（源码、测试、设计文档与对照图）。各条目详述见下方同名记录。
- **门禁（本次实跑）**。
  - `npm run check:all`：已通过（lint 零警告、`check:css`、`test` 528/528、`typecheck`、`check:ipc` 159/159、`check:i18n` 1788 键、`check:contrast` 全部通过）。
  - `npm run build`：已通过（`vite build` 401ms）。
  - `cargo test --workspace`：已通过 856 项（`flickdash` 146、`flickdash-core` 450 + 集成 12、`flickdash-platform` 209、`flickdash-browser-bridge` 19、`flickdash-geom` 10、`flickdash-packages` 10），0 失败。
  - `cargo clippy --workspace --all-targets -- -D warnings`：已通过，零警告。
  - `git diff --check`：无空白错误。
- **待验**。各条目中已列的 macOS 实机与 Windows 实机场景仍为待验；本次只重跑自动门禁，未打包、未推送。
- **下一步**。继续按各条目待验清单做实机确认；本提交仅为本地检查点。

### 2026-12-28 · 搜索匹配高亮改为纯文字色

- **改动**。主结果列表 `src/components/ResultRow.tsx` 的命中字符去掉 `bg-primary/15`、`rounded-sm`、`px-0.5`，改为 `bg-transparent text-primary`；设置侧栏搜索共用常量 `SET_MARK`（`src/components/settings/styles.ts`）由 30% 强调色底改为 `bg-transparent text-primary`。`bg-transparent` 用于清除浏览器 `<mark>` 默认黄底。`src/components/Highlighted.tsx` 的 `<mark>` 输出结构不变，仅样式收敛为纯文字强调色，命中字符之间不再有独立底色小方块。
- **规范**。`docs/design/RAYCAST_UI_REDESIGN.md` 主搜索视图条款改为「匹配关键词高亮只改变文字颜色为强调色，禁止底色块、内边距、圆角与边框」；`docs/design/UI_PARITY_STANDARD.md` C5 补充同一判据；`AGENTS.md` UI 强约定新增「搜索匹配高亮只用文字色」。
- **已通过**。`node --test src/__tests__/highlighted.test.mjs` 4/4（新增回归：主列表 `mark` 与 `SET_MARK` 均为 `bg-transparent text-primary`，且无其他底色、内边距、圆角、边框）；`npm run check:all`（528/528，lint 零警告、`check:css` 330/350、typecheck、`check:ipc` 159/159、`check:i18n` 1788 键、`check:contrast`）、`npm run build`。仅前端样式与文档改动，未改 Rust，未新增文案与 i18n 键。
- **待验**。macOS Dev（WKWebView）与 Windows WebView2 真实面板：主结果列表（选中/未选中、别名、浅深色与不同主题强调色）和设置侧栏搜索的目视，确认无底色块、无浏览器默认黄底。未打包、提交或推送。

### 2026-12-28 · 视频封面首屏空闲预热

- **实现**。`src/lib/fileSearchLogic.ts` 新增纯函数 `onScreenVideoPaths`：按虚拟列表窗口筛出真正在视口内的视频行（跳过表头、非视频与屏外 overscan），按显示顺序最多返回 `limit` 条。`src/lib/videoPreview.ts` 新增 `VIDEO_POSTER_WARM_DELAY_MS = 250` 与 `VIDEO_POSTER_WARM_LIMIT = 4`。`FileSearch.tsx` 在列表与滚动停止 250 ms 后于空闲时逐个调用既有 `file_video_poster` 预热首屏最多 4 条视频封面：请求前等待当前选中项的封面请求结束，每条之间留 60 ms 间隔让选中项优先拿到后端单生成槽；每条路径每次会话只请求一次（记录上限 400 条后清空），列表/搜索/滚动变化会取消未完成的预热循环。仅前端改动，未新增 IPC 命令、文案或 Rust 代码；封面仍走后端同一份内存与磁盘缓存，已缓存文件命中为毫秒级。
- **已通过**。`node --test src/__tests__/fileSearch.test.mjs` 30/30（新增 `onScreenVideoPaths` 视口/上限/滚动/零高度与预热接线断言）；`npm run check:all`（527/527，lint 零警告、typecheck、`check:ipc` 159/159、`check:i18n`、`check:css`、`check:contrast`）、`npm run build`、`git diff --check`。未改 Rust，未重跑 Rust 测试。
- **待验**。macOS Dev 真实面板：列表打开后首屏视频封面出现速度、按住方向键时选中项封面不被预热拖慢、滚动时逐屏预热；Windows WebView2 真机。未打包、提交或推送。

### 2026-12-28 · 视频封面缩略图本机缓存

- **平台抽帧**。新增 `src-tauri/crates/platform/src/thumbnails.rs`，`video_thumbnail(path, max_edge)` 等比缩放、不放大。macOS 用 `AVURLAsset` + `AVAssetImageGenerator`（0.1 s 处取帧、应用 preferred transform、`maximumSize` 限最长边、`CGBitmapContext` 转 RGBA）；Windows 用 Shell `IShellItemImageFactory::GetImage`（`SIIGBF_THUMBNAILONLY`）+ `GetDIBits` 读 32 位像素；其余平台返回 `None`，由前端回退到视频首帧。`docs/THIRD_PARTY.md` 已登记新增的 objc2 四个 crate 与 `windows` 的 `Win32_System_Com` feature，均已在锁文件中，未新增 crate。
- **本机缓存**。新增 `src-tauri/src/video_posters.rs` 与命令 `file_video_poster`（校验绝对路径、无 `..`、视频扩展名，且必须在文件搜索已授权根内，否则返回 `None`）。最长边 480 px、JPEG 质量 78、单张上限 512 KB；缓存键为 `v1` + 规范化路径 + 文件大小 + mtime（纳秒），文件被替换或修改后自动换键重生成，未变化文件不再调用解码。内存 LRU 128 条 / 8 MB，磁盘 LRU `<data_dir>/video-posters/` 2000 条 / 64 MB（按 mtime 淘汰并保留刚写入项，临时文件写完后原子改名）；抽取失败负缓存 256 条 / 5 分钟，文件变化后会重试。单生成槽并在等待后复查缓存，避免连按方向键堆积重复解码。
- **前端复用**。`src/lib/videoPreview.ts` 增加 `VIDEO_POSTER_DELAY_MS = 120`；`FileSearch.tsx` 右侧预览在视频稳定 120 ms 后才请求封面，切走后丢弃过期响应；`PreviewWindowApp.tsx` 的 `⌘Y` 独立预览窗直接请求同一命令并共享同一份内存/磁盘缓存；两处都保留 `preload="auto"` + `primeVideoCover` 首帧兜底，返回 `null` 时无感回退。未新增用户可见文案。
- **已通过**。Rust：`cargo test --workspace --offline -- --test-threads=1` 856 项全通过（`flickdash` 146、`flickdash-core` 450 + 集成 12、`flickdash-platform` 209、`flickdash-browser-bridge` 19、`flickdash-geom` 10、`flickdash-packages` 10）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 零警告。实测 1920×1080 MP4：首次生成 175–223 ms，输出 480×270 JPEG 约 6.1 KB 且方向正确；WKWebView 探针确认 CSP `img-src 'self' data:` 下 `poster="data:image/jpeg;base64,…"` 正常显示。前端最终 `npm run check:all`（519/519，lint 零警告、`check:css` 330/350、`typecheck`、`check:ipc` 159/159 含 `file_video_poster`、`check:i18n` 1777 键、`check:contrast`）、`npm run build`、`git diff --check` 全通过；文件预览相关 `fileSearch` / `virtualLists` / `subviewFlow` 45/45 通过。期间遇到的两处报错均来自并行进行中的上下文动作改动，待其提交后复跑已恢复全绿，本轮未触碰那些文件。
- **待验**。macOS Dev 真实面板与 `⌘Y` 独立预览窗的封面出现速度、深浅色与不同 DPI 观感；Windows 真机 Shell 缩略图（含无系统解码器的编码返回 `null` 走首帧回退）与完整构建；主程序 crate 的 Windows 目标本机无法交叉检查（`ring` 需要 Windows SDK 头文件），只验证了平台 crate。临时探针示例 `src-tauri/examples/poster_probe.rs` 已删除。未打包、提交或推送。

### 2026-12-28 · 右侧预览切换防抖动

- **复现与根因**。文件搜索右侧预览舞台高度随状态变化：加载占位 108 px，图片随固有比例在 108–180 px 间变化，视频未拿到元数据前按默认 2:1 渲染（宽约 330 px 时高 165 px），加载 16:9 元数据后变成 180 px，文字/音频与占位高度也各不相同，切换选中项时右侧整块与下方元数据一起上下跳动。
- **改动**。`FileSearch.tsx` 的 `FilePreviewBody` 统一使用 180 px 固定预览舞台（`PREVIEW_STAGE_CLASS`）：目录/不支持占位、加载态、图片、文本/文档（内部滚动，截断提示固定在舞台底部）、PDF、视频、音频全部占用同一高度；视频与图片在舞台内使用 `h-full w-full object-contain`，视频盒不再因元数据到达改变尺寸。`PreviewWindowApp.tsx` 的独立预览窗视频同步改为 `h-full w-full object-contain`。同类排查中，`ClipboardHistory.tsx` 右侧信息区由 `max-h-[46%]` 改为固定 `h-[46%]`，避免不同条目的信息行数变化带动上方预览区伸缩；`SnippetsView.tsx` 右侧代码预览框由 `max-h-[180px]` 改为固定 `h-[180px]`，切换不同长度片段时不再跳动。未改 Rust、IPC、文案与键盘逻辑。
- **已通过**。`node --test` 定向回归 `fileSearch.test.mjs`、`clipboardHistory.test.mjs`、`snippetsView.test.mjs` 共 56/56（新增固定舞台高度、视频/图片 `object-contain`、独立预览窗视频尺寸、剪贴板信息区与片段预览固定高度用例）；`npm run typecheck`；改动文件的 `eslint --max-warnings=0`；`npm run check:css`（330/350）、`check:i18n`（1777 键）、`check:ipc`（159/159）、`check:contrast`；`npm run build`；`git diff --check`。
- **失败（既有、非本次改动）**。全仓 `npm run lint` 在 `src/hooks/useLauncher.ts:3322` 报 `react-hooks/exhaustive-deps`（多余依赖 `clearQuickLink`、`quickLinkArg`、`refreshHistory`、`searching`、`stale`）；全量 `npm test` 为 518/519，`actionRegistry.test.mjs` 的 root link 动作顺序断言与当前工作区 `src/actions/registry.ts` 不一致。两者均未触碰。
- **待验**。macOS Tauri Dev（WKWebView）与 Windows WebView2 真机目视：文件搜索在视频/图片/文本/文档/音频/目录间快速切换、连续方向键切换多个视频、`⌘Y` 预览窗视频加载、剪贴板文本/图片切换、文本片段长短切换。未运行 `cargo test`/Clippy（未改 Rust），未打包、提交或推送。

### 2026-12-28 · 筛选图标 15px 与文件分类 A 版

- **实现**。55 枚 FilterGlyph 默认尺寸从 13px 调到 15px，沿用 16px 图标槽。菜单触发按钮、选项、文件与剪贴板列表共用新尺寸，文件预览显式 24px 保持不变。重绘或微调 20 枚，包括播放屏、折角文档、图片、音符、压缩盒、分屏、键盘、分类和指标。共用 MetricGlyphs 的 CPU 和内存同步精简，指标行本身尺寸不变。未调整文字、间距、列表或键盘逻辑。同步[筛选规范](design/FILTER_MENUS.md)和尺寸回归。
- **验证**。用实际组件 SVG 在合成菜单中对照深浅色、选中和高亮，见[前后对比](design/FILTER_GLYPHS_V2.png)。筛选、文件、剪贴板和系统监控相关测试 54/54。全量检查初次遇到并行修改中的 Hook 依赖和进程确认测试失败，清理 useLauncher 中多余的模块级 t 依赖，未改进程测试。最终 npm run check:all（509/509）和 npm run build（仓库内新输出目录 .tmp-ui-preview/glyphs-1798416063）通过。
- **待验**。macOS WKWebView 与 Windows WebView2 原生磨砂、不同 DPI 下的文字对齐、图标清晰度和选中态，Windows 完整构建。未执行 Rust 测试、打包、提交或推送。

### 2026-12-28 · 上下文动作规范与自动检查

- **规程**。AGENTS.md 和交互规范要求新增类型、子页和状态先设计动作并补回归。[上下文动作规范](design/CONTEXT_ACTIONS.md)第 0、4 节为约束，登记 7 类主页结果和 19 个子页。另提供[后续实施提示词](design/CONTEXT_ACTIONS_PROMPT.md)。
- **代码**。主页提供器改为非空元组，文件使用真实提供器，动作上下文穷尽检查。快速预览与定位归当前项，保留原顺序与键位。提取面板默认选中函数和商店动作计划，商店面板卸载独立 ID 并移至危险组。专项测试覆盖真实动作构建、文档登记、键位和 ID 冲突、组序、危险默认项和主页派发，随 npm test 进入完整检查。
- **已通过**。本机 npm run check:actions 54/54，npm run check:all 503/503，npm run build 使用仓库内全新输出目录 .tmp-ui-preview/actions-1798415305，避免清空既有构建目录。仅合成数据与前端构建，未运行 Rust 测试或打包。
- **待验及下一步**。macOS 与 Windows 原生深浅色、键盘焦点、四入口和 Windows 构建均待验。自动检查不证明每个 UI 入口已接线。商店列表、底栏直接卸载及监控共用进程操作仍待处理，先执行提示词 A，再按 B、C 优化文件、应用、快捷链接及其他对象。未提交或推送。

### 2026-12-28 · 视频预览首帧封面修复

- **复现与根因**。文件搜索右侧预览与 `⌘Y` 独立预览窗的 `<video>` 使用 `preload="metadata"`，WKWebView 只加载元数据（`readyState=1`），不解码首帧，预览区整块黑底只有原生播放按钮。用独立 WKWebView 探针（模拟 `flickdash-media` 自定义协议、Range 206 与 4 MiB 分块）对 1920×1080 MP4 复现：`metadata` 方案 `readyState=1` 且非黑像素为 0；`preload="auto"` 或 `loadedmetadata` 时设 `currentTime=0.01` 均达到 `readyState=4` 并绘制出首帧，首帧方案请求量约 78 KB（元数据方案约 44 KB），不会整文件预读。
- **改动**。新增 `src/lib/videoPreview.ts`：`VIDEO_PRELOAD = "auto"` 与 `primeVideoCover`（仅在 `currentTime === 0` 且 `readyState < 2` 时把时间推到 0.01s，不打断已可绘制或已播放的视频）。`FileSearch.tsx` 与 `PreviewWindowApp.tsx` 的视频元素改用 `preload={VIDEO_PRELOAD}` 并挂 `onLoadedMetadata={primeVideoCover}`；音频保持 `preload="metadata"`。未改 Rust、媒体协议或 CSP。
- **已通过**。`npm run check:all`（449/449，lint 零警告、CSS 预算、typecheck、`check:ipc` 158/158、`check:i18n` 1750 键、550 组对比度）、`npm run build`、`git diff --check`。新增回归：`FilePreviewBody` 的视频元素输出 `preload="auto"`；`primeVideoCover` 在仅有元数据时推进到 0.01s、已可绘制或已播放时不改时间；`PreviewWindowApp.tsx` 同样接入共享常量与处理函数。WKWebView 探针截图可见 SayMint 视频首帧（`target/fd-media-probe/scheme-auto-seek.png`，位于忽略目录）。
- **待验**。macOS Dev 真实 Tauri 面板与独立预览窗中的点击播放、拖动进度、连续切换视频；MKV/AVI/WMV 等 WKWebView/WebView2 不支持编码的回退提示；Windows WebView2 与完整构建。未打包、提交或推送。

### 2026-12-28 · 上下文操作面板规划复核（仅文档）

- 更新[上下文动作规划](design/CONTEXT_ACTIONS.md)，按文件类型、应用状态、快捷链接参数阶段与网址来源列出推荐顺序，修正旧提案里已实现的事项。
- 已静态核对动作注册表、主面板、参数替换和操作面板。未改运行代码，未运行构建或测试。macOS、Windows 新方案交互与深浅色实测均待实施后验证。
- 下一步用合成视频、文件夹、应用和参数链接验证首屏顺序、四入口一致性、复制目标与危险操作隔离。

### 2026-12-28 · 进程身份校验、窗口移到显示器、面板位置持久化与门禁收尾

- **门禁与临时产物**。`package.json` 的 `npm test` 改为 `node --test --test-concurrency=1 ...`，消除 1 万条文件搜索性能用例在并发跑测时与其它用例抢 CPU 导致的假红（规模与 20 ms 预算未改）；`.gitignore` 新增 `.tmp-ui-preview/` 与 `.codex-attachments/`。`scripts/home-browser.mjs` 的主页虚拟列表挂载上限由 `ceil(height / 39) + 12` 调整为 `ceil(height / 39) + 24 + 1`，与共享 `useVirtualRows` 默认上下各 12 行 overscan 及必要保留行对齐，仍保留有界断言。
- **跨平台进程身份与 Windows CPU**。`ProcessEntry` / `ProcessRow` 新增可选 `start_time` / `startTime`：macOS 用 `proc_pidinfo(PROC_PIDTBSDINFO)` 读取 `pbi_start_tvsec` + `pbi_start_tvusec`，Windows 用 `GetProcessTimes` 读取进程创建时间。新增 `kill_process_checked`：结束进程前重查启动身份，PID 被复用或进程已退出时返回 `error.process.target_unavailable`（中英文词典已补齐）；`ProcessGroup` 携带 `startTimes`，前端 `process_kill` 按 PID 对应传回 `startTime`。Windows 进程列表用 `GetProcessTimes` 的 kernel + user 时间补充 `cpu_value` / `cpu_percent` 供显示与排序（当前为自创建以来的生命周期均值，单核 100% 封顶为逻辑核数 × 100，四舍五入到 0.1%），并非两次采样间的瞬时占用。新增 Rust 单测：Windows CPU 百分比边界、macOS 当前进程启动身份稳定、进程分组保留 `startTimes`。
- **窗口移动到指定显示器**。`Displays::of` 修正主屏判断、显示器 ID 统一从 1 开始，并新增供真实执行路径使用的 native 坐标显示器集合。新增 `window_move(id, screen_id)`：按稳定身份重新定位窗口，用 `scale_between_displays` 保留跨屏相对位置并换算 DPI，经既有平台薄适配 `set_desktop_window_bounds` 执行；目标不存在或窗口身份已变化返回目标不可用。窗口搜索页同时拉取真实窗口与显示器，动作面板为当前窗口列出「移动到 {显示器}」（不含当前所在屏）；新增 `DesktopOperation = "move"`、`DesktopScreen`、动作图标 `move` 与中英文 `desktop.windows.moveTo` / `desktop.windows.movedNotice`。同时修正窗口布局真实执行的坐标口径：dry-run 继续输出逻辑坐标，真实移动改用 native 坐标与 DPI 换算。
- **macOS 面板位置持久化**。面板手动拖动位置由进程内 `thread_local` 升级为落本机 SQLite 设置 `window.panel_positions`：启动时在首次定位前从设置恢复屏幕锚点（只接受有限数值且宽高为正），隐藏窗口与拖动结束时异步快照保存。`macos.rs` 增加 `restore_panel_positions` / `snapshot_panel_positions` 与 round-trip 单测；手动拖动优先、无记录才居中的规则不变。
- **已通过**。`npm run check:all`（448/448，lint 零警告、CSS 预算、typecheck、`check:ipc` 158/158、`check:i18n` 1750 键、550 组对比度）、`npm run build`、`git diff --check`。Rust：`cargo test --workspace --offline -- --test-threads=1` 共 846 项全通过（`flickdash-core` 450 + 集成 12、`flickdash-platform` 207、主程序 138、`flickdash-browser-bridge` 19、`flickdash-geom` 10、`flickdash-packages` 10）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 均零警告。本机 `cargo-fmt` 组件未安装，改用 `/opt/homebrew/bin/rustfmt --edition 2021 --check` 核对了本轮新增代码；仓库既有部分文件本就不符合 rustfmt，本轮未整体重排。
- **待验**。Windows 真机：进程 CPU 数值与资源管理器对照、结束进程的身份校验、窗口枚举与「移动到显示器」/跨屏 DPI、完整 Windows 构建与 WebView2。macOS 真机（Dev）：窗口搜索与移到另一台显示器（需辅助功能授权）、拖动面板后隐藏并重启应用恢复位置、不同 DPI 多屏与全屏 Space。`scripts/home-browser.mjs` 依赖 Playwright，本机无该模块，本轮未重跑其 `check` 挂载断言。Windows 原生拖动虚线覆盖层（`drag_guides.rs` 仍为 no-op 桩）与 Windows 选区读取仍未实现。未打包、提交或推送。

### 2026-12-28 · 文件搜索行图标与右侧预览（文本 / 文档 / 图片 / 视频）

- **行图标**。`FileSearch.tsx` 的行图标由通用 Lucide `FileText` / `Folder` 改为复用 `FileKindIcon` / `FilterGlyphs`：`fileSearchLogic.ts` 新增 `kindIdOf`（区分文本、代码、文档、图片、视频、音频、压缩包、目录，以及字体、磁盘映像、可执行文件）与 `filterKindOf`（仍把后三者折叠到筛选菜单的「文件」类）。`FilterGlyphs.tsx` 新增 `font`、`diskImage`、`executable` 三个同网格字标；行图标、筛选菜单与右侧占位图标现在使用同一套字标。未改筛选菜单选项与键盘动作。
- **右侧预览**。`FileSearch.tsx` 右侧按 `previewKindOf(row)` 分流：文本 / 代码调用已有 `file_preview_text` 显示原文（代码等宽字体，空文件与 128 KB 截断各有提示）；文档调用新增 `file_preview_document` 提取文字（`docx` / `xlsx` / `pptx` / `epub`，含行、表格单元格与分页顺序，最长 40,000 字符并截断提示）；图片沿用 `file_preview_image`；PDF 使用 `<iframe>`、视频使用 `<video controls>`、音频使用 `<audio controls>`；目录保持文件夹占位，不支持或加载失败的类型显示「暂不支持预览此文件」而不是空白。
- **文档提取与媒体流**。`src-tauri/crates/core/src/document_preview.rs` 新增纯逻辑 ZIP/XML 文本提取（无新依赖，复用 `flate2`，限制条目数、解压体积与输出长度，跳过脚本 / 样式 / 域代码并解码实体），随工作区单测覆盖 docx / xlsx / pptx / epub 与损坏包。`src-tauri/src/preview_media.rs` 新增私有 `flickdash-media` URI 协议：只允许已授权目录内白名单视频 / 音频 / PDF，支持 `Range`（206、`Content-Range`、4 MiB 分块、416）、`HEAD` 与整文件上限；`tools.rs` 新增异步 `file_preview_document`；`lib.rs` 注册协议与命令，`tauri.conf.json` 的 CSP 增加 `media-src` / `frame-src`。`src/ipc.ts` 新增 `filePreviewDocument` 与 `fileMediaUrl`。`PreviewWindowApp.tsx`（`⌘Y` 独立预览窗）接入同一套类型分类、文档提取与媒体播放。
- **文案**。`src/locales/zh-CN.json` / `en-US.json` 新增 `files.preview.documentTruncated`、`files.preview.empty`，两语言键集合保持一致；未新增 Rust 错误码（沿用 `error.target.not_absolute`、`error.read_failed`）。
- **已通过**。`npm run check:all`（447/447，lint 零警告、CSS 预算通过、typecheck、`check:ipc` 157/157、`check:i18n` 1747 键、550 组对比度）、`npm run build`、`git diff --check`。Rust：`cargo clippy --workspace --all-targets --offline -- -D warnings` 零警告；`cargo test --workspace --offline -- --test-threads=1` 全通过（`flickdash-core` 450 项，其中新增文档提取 6 项；主程序 137 项，其中新增媒体协议 5 项、文档命令 1 项）。前端新增回归覆盖：行图标逐个匹配 `FileKindIcon`、预览类型分类、文本 / 文档截断与空文件、图片 / 视频 / PDF 元素、失败与不支持回退。
- **待验**。macOS Dev（WKWebView）与 Windows WebView2 真机：实际 Tauri 窗口中的 `flickdash-media` 视频/音频播放与拖动、PDF `<iframe>` 内嵌显示、CSP 是否放行自定义协议（尤其 Windows 的 `http://flickdash-media.localhost` 形式）、授权目录校验与真实 office / epub 文件；Windows 完整构建。当前仅验证了合成 ZIP / 媒体字节与 Chromium/SSR 层，不是原生实测。`.doc` / `.xls` / `.ppt` / `.pages` / `.numbers` / `.key`、`tiff` / `heic` / `avif` 等暂走不支持回退提示。未打包、提交或推送。

### 2026-12-28 · 外观设置主题预览与配色下拉

- **改动**。设置 → 外观的「主题」与「窗口材质」缩略图不再使用固定的紫蓝渐变与色条，改为按当前选择的预设令牌绘制迷你窗口：跟随系统展示浅 / 深两扇窗；浅色、深色各使用对应模式的真实背景、浮层、文字与强调色；毛玻璃以半透明面板叠背景光斑与模糊，实色用不透明浮层；选中态沿用主题强调色描边。新增 `src/settings/themePreview.ts` 统一解析预设取色（默认预设回退 `src/styles.css` 基线）；新增 `src/components/settings/ThemeThumbs.tsx` 承载 `ThemeThumb`、`MaterialThumb`、`ThemeSwatch`；`ThumbOption` 改由调用方传入预览内容，`SettingsSelect` 支持前置色块。
- **下拉框**。「白天配色」「夜间配色」由一排 24px 圆形色点改为带当前色块的标准下拉选择器（沿用设置页既有的 `SettingsSelect`），各 7 套预设，保留原 aria 标签与选项文案；未提供回调时仍隐藏这两行。
- **规范**。`docs/design/UI_PARITY_STANDARD.md` 新增 S5：主题与材质缩略图必须按真实预设令牌绘制迷你窗口，禁止固定装饰渐变；白天 / 夜间配色使用带色块的紧凑下拉，不得平铺圆点按钮行；毛玻璃与实色必须能直观看出半透明与不透明差异。
- **已通过**。`npm run check:all`（442/442，lint 零警告、CSS 预算 330/350、`check:ipc` 157/157、`check:i18n` 1747 键、550 组对比度检查）、`npm run build`、`git diff --check`。新增回归：`GeneralPage` 的两组配色下拉各含 7 个预设且选中值与缩略图 `aria-pressed` 一致；`themePreviewColors` 返回真实预设颜色与默认回退。顺带补齐 3 个既有文件页测试桩缺失的 `FileKindIcon` 与 `fileMediaUrl` 等 mock（不改生产代码），使全量测试恢复通过。
- **对照**。用 SSR 渲染真实 `GeneralPage` 并加载最新生产 CSS，在无头 Chrome 2× 下核对中文 / 英文、浅色 / 深色及不同选中项共 6 组外观区块：缩略图取色随预设变化，毛玻璃与实色可辨，下拉色块与选中值一致，英文长标签不溢出。以上为 Chromium 合成数据核对，不是 WKWebView 或 WebView2 原生实测。
- **待验**。macOS Dev（WKWebView）与 Windows WebView2 真实设置窗口中的目视、原生下拉弹出菜单、玻璃材质及系统浅深切换；Windows 完整构建。本轮未改 Rust，未重跑 `cargo test` 与 Clippy。未打包、提交或推送。

### 2026-12-27 · 筛选字标确认稿落地（文本 / 文档 / 图片 / 视频 / 压缩包）

- **改动**。按确认稿替换 `src/components/icons/FilterGlyphs.tsx` 的五个文件分类字标：文本取方案 A（带底座的大写 T 线形）；文档、图片取方案 B（软底 + 实心折角/横条、软底画框 + 实心太阳与山形）；视频、压缩包取方案 C（实心圆角屏 + `evenodd` 镂空播放三角；实心收纳盒 + 镂空盒盖缝与提槽）。其余字标与筛选交互、文案不变。
- **规范**。`docs/design/FILTER_MENUS.md` 的 G2 由「单一描边风格」改为允许线稿、双色实心、实心负形三种统一画法，并新增 G8 记录五类文件字标的确认形态与「先出预览图确认再改代码」的要求。
- **已通过**。`npm run check:all`（439/439，零 lint 警告、CSS 预算 330/350、typecheck、`check:ipc` 156/156、`check:i18n` 1745 键、550 组对比度）、`npm run build`、`git diff --check`。用 SSR 渲染真实 `FilterGlyph` 在 13px 深浅菜单与 52px 放大下核对，与确认的 A/B/C 组合一致。
- **待验**。macOS WKWebView 与 Windows WebView2 实际深浅色及玻璃材质下的 13px 观感、Windows 完整构建。未打包、提交或推送。

### 2026-12-27 · 书签与标签页兜底图标升级

- **改动**。无 favicon 时的兜底图标原先由 `row-icon kind-link` 暗底加 13px 蓝色 Lucide 地球组成，在 24px 站点头像旁显得又小又灰。现统一改用 `Artwork` 的 `browser` 功能图标（蓝色渐变圆角底 + 白色地球，24px），与其余功能图标共用单一真源，尺寸和视觉重量与规范后的站点 favicon 一致。`BookmarksView` 与同类的 `BrowserTabsView` 均已替换并移除 Lucide `Globe` 引用。
- **已通过**。`node --test src/__tests__/bookmarksView.test.mjs src/__tests__/virtualLists.test.mjs`（8/8），`npm run check:all`（439/439、CSS 330/350、i18n 1745 键、IPC 156/156、对比度全过）、`npm run build`、`git diff --check`。新增回归断言 favicon 存在时渲染 `<img>`、缺失时渲染 24px `<svg>` 的 `Artwork` 而非旧 `row-icon kind-link`。以无头 Chrome 3x 在深色行背景上对比当前小地球与 `browser` / `bookmarks` / `quicklinks` 三套 24px 候选，选定蓝底白地球 `browser`。
- **待验**。实际 macOS Dev（WKWebView）选中行与深浅色主题目视、Windows WebView2 与完整构建。本轮未改 Rust，沿用上一轮 830 项测试与 Clippy 结果。未打包、提交或推送。

### 2026-12-27 · 书签 favicon 统一尺寸与缓存规范化

- **定位**。截图里图标大小不一并非行内尺寸未限制：`BookmarksView` 已将每行固定为 24×24 `object-contain`，但各站图标自带的透明留白差异很大。抽样缓存：`hxlm.org` 的 256×256 图标有效内容仅 142×213（左右各 57 px 留白，占宽 55%，显示时实际只有约 13×20 px），`jestjs.io` 的 48×48 图标内容 38×42，`docusaurus.io` 为 32×27 非方形。单纯 CSS 无法裁掉这些不同的透明边距。
- **改动**。`src-tauri/src/favicon.rs` 新增 `prepare_icon`：对 PNG / ICO / JPEG 图标按 alpha 边界裁掉透明留白，保持比例缩放后居中放入统一的 48×48 透明方形画布（PNG），使内容最大边稳定填满 24 px 图标槽；已经铺满自身的方形图标原样返回，SVG 等未解码格式原样透传，全透明图标视为无图标。抓取与读取缓存的入口都经过规范化；旧缓存首次读取时会原地重写为 48×48 PNG，无需手动清缓存。`src-tauri/Cargo.toml` 将已在 `Cargo.lock` 中随剪贴板插件引入的 `image` 0.25 升为直接依赖（features：`ico`、`jpeg`、`png`，未新增 crate），已登记到 `docs/THIRD_PARTY.md`。前端渲染尺寸不变。
- **缓存机制**。Rust 侧有内存缓存（256 条上限，失败结果 5 分钟过期）与磁盘缓存 `<data_dir>/favicons/<host>.icon`（macOS 实测位于 `~/Library/Application Support/dev.flickdash.app/favicons/`）；抓取成功后写盘，后续请求及重启后优先读盘。前端 `src/lib/favicon.ts` 另有会话内内存缓存与并发去重，失败结果 5 分钟后允许重试；成功图标不再重复请求。
- **已通过**。`cargo test --workspace --offline` 830 项、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`rustfmt --check src-tauri/src/favicon.rs`、`npm run check:all`（435/435、CSS 330/350、i18n 1745 键、IPC 156/156、对比度全过）、`npm run build`、`git diff --check`。新增 Rust 回归覆盖透明留白裁剪、竖图等比缩放、48×48 输出、重复规范化幂等、ICO 内嵌 PNG 解码、全透明拒绝、SVG/损坏数据透传。
- **真实样本验证**。以临时探针（验证后已移除）把本机旧缓存复制到临时目录读取并规范化：`hxlm.org` 输出 48×48 PNG，可见边界 32×48（显示约 16×24，原约 13×20）；`jestjs.io` 42×48；`docusaurus.io` 48×41；`wproxy.org` 等已满铺方形图标保持原样。在线重新抓取 `hxlm.org` / `jestjs.io` / `docusaurus.io` 同样返回 48×48 PNG。
- **待验**。实际 macOS Dev（WKWebView）书签列表视觉一致性、旧缓存首次打开后的刷新效果；Windows WebView2 与完整构建。非方形 SVG 图标仍按原比例透传，可能略窄。未打包、提交或推送。

### 2026-12-27 · 文件搜索移除 50 条截断并核对虚拟滚动

- **复现与修复**。`file_search` 在文件页（`home` 为 `None`）空查询仍硬编码取最近 50 条，因此索引超过 50 条时只能看见前 50 项，换成图片等分类后也会漏掉更早的匹配。现在文件页空查询返回当前索引的全部最近记录，类型筛选仍先应用再取该分类的全集；首页的 8 条文件预览预算与 `home=all` 展开后的全量保持不变。`tools::search_rows` 同步改为完整索引，`selftest` 的行数断言由 `status.files().min(50)` 改为 `status.files()`。
- **同类截断排查**。主页 `search` → `index.home` 返回全部匹配（`SUGGESTION_LIMIT` 只限制建议标签）；`bookmarks_search`、`browser_tabs_search` 缺省 `limit` 时均返回全部（显式传 `limit` 仍按调用方预算生效）；`commands_list`、`window_search`、`screenshots_search`、`file_content_search`、便签/文本片段/别名/快捷链接列表都没有固定条数截断。其余是有意保留的局部预算或数据边界：首页文件预览 8 条、Emoji 常用区 16 条与置顶/最近记录存储上限、计算器历史保留 15 条并在算式页显示最多 5 条、剪贴板保留策略默认最多 200 条（返回全部已保留项）、扩展商店每批 20 条并带“加载更多”与已展示/总数、设置侧栏搜索的应用快捷项最多 8 条、Raycast 导入预览 200 条并带 `truncated` 提示（实际候选与导入计数完整）、工作区/脚本/索引的容量上限（文件索引扫描上限 100,000 条与深度 6）。未发现其他把完整列表静默截成固定 50 条的位置。
- **虚拟滚动核对与加固**。文件搜索已经接入共享 `useVirtualRows`（TanStack Virtual），逻辑序列仍由 `visibleRows` 给出，渲染只取可视窗口加缓冲，并用 `rowByFileIndex` 把选中文件映射到虚拟行、在 `navigation` 变化时 `scrollToIndex`，屏幕外选中项通过 `retain` 保留。本次把 `visibleRows`、重名消歧与分组布局用 `useMemo` 记忆化，避免方向键移动时对整个列表重复计算；虚拟行把真实高度交给 `measureElement` 测量，防止估算高度与实际行高偏差累积。
- **已通过**。`npm run check:all`（439/439，含 typecheck、lint、CSS 预算、i18n 1,745 键、IPC 156/156、对比度）、`npm run build`、`git diff --check`；Rust `cargo test --workspace -- --test-threads=1`（828 项，其中 `tools` 15 项，含 120 条空查询全量、65 条完整最近列表与图片/目录/其他分类的全量筛选、只有首页预览保留行预算）与 `cargo clippy --workspace --all-targets -- -D warnings`。新增前端 10,000 条 SSR 断言确认 `aria-setsize="10000"`、末项保留且挂载行数有界。
- **Chromium 实测**。720×500、Chromium 159、合成 IPC、浅色 macOS 与深色 Windows 键位两套配置。10,000 条空查询显示 `aria-setsize=10000`，挂载行数首屏 21、中段 35、末屏 20–22、滚到底 21（均少于 80），滚动高度 490,130 px；从首项按 `ArrowUp` 回绕到第 10,000 项并滚入视口，`ArrowDown` 回到第 1 项且 `scrollTop` 归零，连按 55 次到第 56 项（`data-index=55`）后回车派发一次正确的 `file_open`，滚到 50% 与底部都能看到对应行，视口内相邻挂载行间距 0–2 px。真实步进滚动 3×10 秒（1,800 px/s，首/中/尾各一轮）：每轮 601 帧，帧间隔 P95 16.7–16.8 ms，超过 33.3 ms 的帧 0，空白采样 0，峰值挂载 35 行；往返首尾 10 轮前后 DOM 371→384、JS 堆 9,986→10,788 KiB，三轮结束后 551 节点 / 11,313 KiB（中段双侧缓冲行同时挂载）。方向键 110 次（含两次 rAF 等待）P50/P95 为 33.3/34.1 ms；首次打开含懒加载块 329.5 ms，回到主页后再次进入 19.8 ms。`file-types` 回归同时确认 65 条文本加较早 PNG 的完整最近列表下，图片分类、四入口派发、空查询第 65 项以及筛选切换不闪现仍通过。
- **Rust 侧代价**。Release 合成 50 / 1,000 / 10,000 / 100,000 条完整最近列表，`FileIndex::recent` P50/P95 为 0.02/0.02、1.04/2.12、9.29/15.22、114.95/127.49 ms，对应轻量行 JSON 编码 0.03/0.44/3.70/44.09 ms，载荷 9,441 / 189,891 / 1,909,915 / 19,280,939 B。10,000 条时排序加编码约 20 ms、约 1.9 MB；接近索引上限 100,000 条时一次返回约 19 MB、约 170 ms。本次沿用主页“完整轻量 JSON + 共享虚拟列表”的选择，尚未分批。
- **待验**。macOS WKWebView 与 Windows WebView2 的真实 Tauri 窗口、真实目录索引与系统主题；Windows 完整构建。接近 100,000 条索引上限时的 IPC 传输、解码和首帧时间需真机实测，若不可接受再评估保持完整序列的分批方案。当前工作区另有并行的未提交改动，生产构建 JS 总量 1,369,193 B，逐块 gzip 433,142 B，`FileSearch` 懒加载块 8,019 B，总量不能单独归因于本条。未打包、提交或推送。

### 2026-12-27 · 筛选菜单统一字标与「全部」文案

- **问题**。文件搜索筛选下拉的「全部 / 图片 / 文本 / 视频」等 Lucide 细线图标在 13px 下发虚、辨识度低；同时多个视图的「不限」选项写成「全部类型 / 全部便签 / 全部浏览器 / 全部文件夹 / 全部分组 / 全部窗口 / 全部分类 / 全部平台」，撑宽筛选按钮且口径不一；便签、布局、书签、包管理、商店、快捷指令、窗口范围、设置与进程排序的筛选选项没有图标。
- **改动**。新增 `src/components/icons/FilterGlyphs.tsx`（唯一直源），自绘 52 个 16×16 单色字标，统一 1.5px 圆头描边与最多 20% 同色软填充；覆盖文件 10 类、剪贴板 8 类、Emoji 18 类、布局分组、窗口范围、包管理器、浏览器、快捷指令文件夹、商店分类、设置筛选与进程排序（CPU/内存经 `FilterGlyph` 委托 `MetricGlyphs`）。`FileKindIcon`、`ClipboardTypeIcon` 改为委托 `FilterGlyph`；`FilterOption.iconNode` 改为必填，`FilterDropdown` 的触发按钮与选项行统一使用固定 16px 图标槽，App.tsx 与 SettingsView.tsx 全部筛选选项补齐 `iconNode`。
- **文案**。`files.filter.all`、`notes.filter.all`、`window.filter.all`、`bookmarks.filter.all`、`appleShortcuts.filterAll`、`desktop.windows.filterAll`、`store.allCategories`、`store.allPlatforms` 的中英文统一为「全部」/“All”；其余筛选原本已是「全部」。`scripts/home-browser.mjs` 中两处旧文案选择器同步更新。
- **规范**。新增 `docs/design/FILTER_MENUS.md`（A1–A4 文案、G1–G7 图标、L1–L4 布局与可访问性、回归门禁）；`AGENTS.md` 的 UI 强约定、`docs/design/INTERACTION_SYSTEM.md` 第 4 节与 `docs/design/UI_PARITY_STANDARD.md` 第 9 节 IC9 均已加入约束与链接。
- **已通过**。`npm run check:all`（439/439，零 lint 警告、CSS 预算、typecheck、`check:ipc` 156/156、`check:i18n` 1745 键、550 组对比度）、`npm run build`、`git diff --check`。新增 `src/__tests__/filterMenus.test.mjs` 4 项回归：52 个字标渲染唯一、文件与剪贴板同义字标完全一致、`FilterOption.iconNode` 必填、12 个「全部」筛选条目双语为「全部」/“All”。
- **对照**。用 SSR 渲染真实 `FilterDropdown` 并加载生产 CSS，在无头 Chrome 2x 下核对深/浅两套主题的四组筛选菜单：13px 字标清晰可辨，图标槽与文字对齐，「全部」按钮不再被旧后缀撑宽。本次生产构建 JS 合计 1,369,193 B，逐块 gzip 433,142 B（含并行合入的书签 favicon 改动，上一份构建基线未在本轮重测）。
- **待验**。macOS WKWebView 与 Windows WebView2 实际深浅色及玻璃材质下的 13px 观感、各筛选下拉滚动到末项、Windows 完整构建。未打包、提交或推送。

### 2026-12-27 · 书签 favicon 与图标抓取容错

- **定位**。书签页 `src/components/BookmarksView.tsx` 的每行图标固定写死为 `<Globe />`，没有像快捷链接一样调用 favicon。站点直连抓取、磁盘缓存与兜底链路原本只接入了主搜索快捷链接、搜索栏和快捷链接设置。
- **前端改动**。`BookmarksView` 新增顶层 `BookmarkIcon`，用 `useFavicon(normalizeHost(bookmark.url))` 取站点图标，按 24 px `object-contain` 渲染；只有抓取结果为空（站点不可达、没有可用图标或地址不合法）时才回退到原有地球图标与 `row-icon kind-link` 底色。`src/lib/favicon.ts` 的失败结果改为 5 分钟后过期重试，成功结果在会话内保持缓存，避免一次瞬时断网让图标整场会话都无法恢复。
- **抓取容错**。`src-tauri/src/favicon.rs` 仍优先直连站点：先试 `/favicon.ico` 与 `/apple-touch-icon.png`，再读取首页 `<link rel="icon">` / `apple-touch-icon` 声明并解析相对路径与 HTML 实体，最后才回退父域名与 Google s2。修正 MIME 判断（PNG、ICO、GIF、JPEG、WebP、AVIF、SVG），拒绝把 HTML 错误页误当图片返回；单主机连接级失败后不再重复尝试同主机路径；新增主机名校验，防止异常 host 拼出目录穿越的缓存路径；内存负缓存 5 分钟过期。
- **已通过**。`npm run check:all`（435/435，零 lint 警告、CSS 预算 330/350、typecheck、`check:ipc` 156/156、`check:i18n` 1745 键、550 组对比度）、`npm run build`、`git diff --check`、`rustfmt --check src-tauri/src/favicon.rs`；Rust 工作区串行测试 828 项与 `cargo clippy --workspace --all-targets -- -D warnings`。新增 `src/__tests__/favicon.test.mjs`（主机名归一化、失败缓存 5 分钟重试）与 `bookmarksView.test.mjs` 的 favicon/兜底渲染回归；Rust 侧 7 条 favicon 单测覆盖 MIME、声明解析与相对路径、拒绝不安全地址、主机校验、父域回退和负缓存过期。
- **联网探针**。以临时测试（验证后已移除）直接调用 `resolve`：`svgviewer.dev` 与 `checkout.expressvpn.com` 返回 `image/x-icon` data URL；`dg.tianweneng.ccwu.cc` 在当前环境 TLS 连接失败，返回 `None` 并走地球兜底。
- **待验**。实际 macOS Dev（WKWebView）书签页目视各站点图标与兜底切换；Windows WebView2 与完整构建。截图中的 `*.tianweneng.ccwu.cc` 域名在当前环境不可达，若本机可访问且站点提供图标才会显示站点图标。未打包、提交或推送。

### 2026-12-27 · 文件搜索类型筛选补图标

- **改动**。文件搜索右上角 `⌘P` / `Ctrl+P` 的类型筛选此前只有文字，没有像剪贴板分类那样带图标。新增 `src/components/icons/FileKindIcon.tsx`，按 `FileKindFilter` 统一映射 13px Lucide 字标：全部类型 `LayoutGrid`、目录 `Folder`、代码 `Code2`、文本 `FileText`、文档 `FileType`、图片 `Image`、视频 `Video`、音频 `Music`、压缩包 `Archive`、文件 `File`，线宽 1.9，与 `ClipboardTypeIcon` 同规格。`App.tsx` 的 `fileFilterOptions` 每项附带 `iconNode`，筛选按钮与下拉每一行都显示对应当前分类的图标。未新增用户文案，词典未改。
- **已通过**。`npm run check:all`（431/431，零 lint 警告、CSS 预算、typecheck、`check:ipc` 156/156、`check:i18n` 1745 键、550 组对比度）、`npm run build`、`git diff --check`。`fileSearch.test.mjs` 新增回归：十个分类各自渲染出不同 SVG，`App.tsx` 的选项表覆盖全部分类并挂上 `FileKindIcon`。
- **对照**。以无头 Chrome 3x 比例渲染 220px 下拉，深色背景下 13px 字标清晰可辨，与既有剪贴板筛选菜单风格一致。相对上一份生产构建，JS 1,362,083→1,363,384 B（+1,301），逐块 gzip 431,416→431,937 B（+521）。
- **待验**。实际 macOS WKWebView 与 Windows WebView2 深浅色主题下的显示效果、筛选按钮切换分类时的图标联动，以及 Windows 完整构建。未打包、提交或推送。

### 2026-12-27 · 主搜索占位文案优化

- **改动**。主搜索占位符由「搜索应用、命令或输入计算式」改为「搜索应用、命令，或直接输入算式…」，英文由 “Search apps, commands, or expressions” 改为 “Search apps, commands, or type an expression…”。原句把「搜索…」和「输入…」两种动宾结构混在一句里，且「计算式」不如应用内已用的「算式」自然；现在与空状态提示的「或直接输入算式」保持一致，并补上单字符省略号 `…`，与「搜索包名…」「搜索设置…」等输入提示同一写法。仅修改 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 的 `launcher.placeholder.root`，未增删键、未改组件；720×460 固定面板下原占位文字本就完整显示，本次不涉及裁切或截断。
- **已通过**。macOS `npm run check:all`（430/430，含 `check:i18n` 1745 键对齐与 550 组对比度）、`npm run build`、`git diff --check`。
- **对照**。相对上次生产构建，JS 1,362,064→1,362,083 B，逐块 gzip 431,445→431,416 B。
- **待验**。实际 macOS WKWebView 与 Windows WebView2 的占位文案显示宽度与观感，Windows 完整构建待验。下一步可把其余搜索占位符混用的 `…` 与 `...` 统一。未打包、提交或推送。

### 2026-12-27 · 文件搜索按类型筛选完整最近记录

- **复现与修复**。文件搜索空查询默认先取最近 50 项，图片分类此前只在这 50 项中筛选，因此即使索引中有图片，只要前面有 50 个更新的文件，「图片」就会为空。现在前端把分类条件传给 `file_search`，后端先按分类筛选再取该分类的最近 50 项，并沿用相同扩展名映射、大小写不敏感与目录排除规则。输入文件名时仍搜索完整匹配集后按类型筛选；分类与查询并存时不会漏项。切换筛选或查询后，迟到的旧响应不会覆盖或闪现到新结果中。
- **对照复现**。合成 65 条较新的文本和 1 条较早的 PNG，旧版生产构建在图片分类中 5 秒内未出现该图片；修复版在 macOS 浅色、Windows 深色键位配置中均立即显示较早 PNG，预览正常，回车、点击、底栏、动作面板四入口各派发一次正确路径的 `file_open`。无匹配时回车零派发，恢复全部类型后第 51 项与第 65 项可达；筛选切换期间的旧响应不闪现。以上为 Chromium 159 合成 IPC 回归，不是 WKWebView 或 WebView2 原生实测。
- **已通过**。macOS 前端全量门禁（430/430）、生产构建、Rust 工作区串行测试（824 项）、Clippy 与 `git diff --check`。Rust 回归验证先筛后限、大小写、未知扩展名和字体文件、「其他文件」排除及目录分类。相对上次生产构建，JS 1,362,058→1,362,064 B，逐块 gzip 431,425→431,445 B。
- **待验**。macOS WKWebView 与 Windows WebView2 的真实 Tauri 窗口、系统索引和实际图片文件，以及 Windows 完整构建。本次只修正文件搜索的最近列表筛选，不改剪贴板历史。

### 2026-12-27 · 调整快捷链接参数框默认宽度

- **改动**。空参数框的最小宽度设为 128 px，保留随输入伸展、清空后缩回和在框内横向滚动的行为。默认宽度不再等于占位文字本身的宽度。
- **已通过**。720×500 Chromium 159 的浅色 macOS 与深色 Windows 键位配置均测得空框聚焦前后为 128 px，八字短词为 141 px，长文本为 569 px 且可滚动到末端。回归同时验证清空、Tab 与点击聚焦、空框退格和回车只派发一次完整参数 URL。macOS 前端全量门禁（429/429）、生产构建和 `git diff --check` 通过。生产 JS 1,361,755→1,362,058 B，逐块 gzip 431,362→431,425 B。
- **待验**。macOS WKWebView 和 Windows WebView2 实际外观及 Windows 完整构建。

### 2026-12-27 · 快捷链接参数输入框

- **改动**。参数框按占位符或实际输入内容调整宽度，空框聚焦时不跳宽，长文本到达搜索栏右缘后在框内横向滚动。使用 28 px 高的圆角淡底，聚焦时显示单层中性细描边。
- **已通过**。720×500 Chromium 159，浅色 macOS 与深色 Windows 键位配置均通过参数框回归。空框在聚焦前后为 61→61 px，旧版为 62→567 px。八字输入为 139 px，长文本为 567 px 并可滚动到末端。验证了清空后缩回、Tab 和点击聚焦、空框退格、模拟输入法组合时回车不触发，以及回车只派发一次含完整编码参数的 URL。macOS 前端全量门禁（429/429）复跑、生产构建和 `git diff --check` 通过。首次运行既有万条文件搜索性能用例为 23.28 ms，超出 20 ms 预算，复跑通过。生产 JS 1,361,883→1,361,755 B，逐块 gzip 431,383→431,362 B。
- **待验**。下一步在 macOS WKWebView 和 Windows WebView2 验证系统输入法及主题效果，Windows 完整构建待验。

### 2026-12-27 · 剪贴板图片搜索与预览

- **复现与修复**。图片记录没有文本，原有搜索会将其排除，即使输入了列表所显示的「图片」或像素尺寸。图片标题与搜索现在共用同一份元数据，尺寸兼容 `×` 和 `x`。重新进入剪贴板时恢复「全部」分类，避免沿用上次会隐藏图片的筛选。预览读取遇到临时错误时，后续重新筛选可重试。
- **已通过**。Chromium 159 浅色 macOS 与深色 Windows 键位配置用合成记录验证图片分类、尺寸搜索、失败后重试、缩略图延迟、重新打开、迟到响应隔离，以及从第 51 项之后找到图片并按正确 ID 恢复一次。双配置链接筛选回归通过。独立 macOS WKWebView 深浅色下，用模拟 IPC 验证 PNG 解码、尺寸搜索与恢复派发。Rust 回归从 SQLite 读回合成图片记录并验证缓存和 IPC 返回形状。
- **门禁**。macOS 前端全量门禁（429/429）、生产前端构建、Rust 工作区串行测试（823 项）、Clippy 与 `git diff --check` 通过。首轮并发运行时既有万条文件搜索性能用例超时，独立复跑通过。相对上次构建，生产 JS 1,361,730→1,361,883 B，逐块 gzip 431,270→431,383 B。
- **待验**。下一步核对真正 Tauri 窗口中的系统剪贴板采集与回贴，以及 Windows 完整构建和 WebView2。

### 2026-12-27 · 剪贴板图片标题首帧稳定

- **复现与修复**。延迟两张合成图片的预览响应，旧版首帧显示「图片占位 · 2048 B」，之后通过缩略图加载事件替换为像素尺寸并插入详情行。历史接口现在从本机缓存 PNG 的 33 字节头部读取尺寸，列表标题与详情在首次绘制时共用该值。旧缓存也适用，缓存丢失或头部无效时保留原有占位文案。图片预览仍独立加载，同一次访问内按 ID 去重；退出后迟到的历史响应会被忽略。
- **已通过**。720×500 Chromium 159 浅色 macOS 与深色 Windows 键位配置验证首帧标题、预览延迟与缺失、详情位置不变、退出重进后的旧响应隔离，以及方向键选择和回车恢复的 ID 与次数。双配置剪贴板链接筛选回归通过。macOS 前端全量门禁（429/429）、生产构建、Rust 工作区串行测试（822 项）、Clippy 与 `git diff --check` 通过。Rust 首轮并发测试中的 OAuth 模拟服务器用例失败，串行重跑通过。相比修复前的生产构建，JS 1,361,945→1,361,730 B，逐块 gzip 431,425→431,270 B。
- **待验**。下一步在 macOS WKWebView 和 Windows WebView2 用合成图片验证初次打开及快速返回重进的实际绘制。Windows 完整构建待验。

### 2026-12-27 · 搜索栏与筛选菜单简化

- **改动**。共享搜索栏移除二级页返回箭头后的重复功能图标。右侧共享筛选按钮以淡底圆角显示当前分类、图标和展开方向。快捷键保留在悬停提示和辅助技术属性，按钮内省去键帽。下拉采用半透明浮层、独立搜索区和统一行距，沿用分类名称、搜索规则和共享滚动条。筛选与操作互切后关闭时，如果旧焦点已卸载，将焦点交还搜索框。
- **已通过**。macOS `npm run check:all`（428/428）、生产构建与 `git diff --check`。首轮既有万条文件搜索性能用例超时，独立复跑通过。Chromium 159 浅色 macOS、深色 Windows 键位验证了返回键、点击筛选、同键关闭、操作与筛选双向切换、焦点恢复、跨屏及末项、分类筛选和四入口 IPC 参数。另复测剪贴板链接分类派发与桌面搜索，并核对浅深色截图。
- **对照**。720×500 Chromium，从发送筛选键到后续两次绘制回调，每种主题预热 10 次、采样 30 次。打开 P95 浅色 34.0→33.7 ms，深色 34.1→34.3 ms。Emoji 首屏 88 项、末屏 77 项。生产 JS 1,363,606→1,361,945 B，逐块 gzip 431,469→431,425 B。
- **待验**。实际 macOS WKWebView 与 Windows WebView2 的半透明效果和系统键位，Windows 完整构建。未打包、提交或推送。

### 2026-12-27 · 统一加载提示

- **改动**。共享 `LoadingState` 的普通等待只显示三点，可访问状态保留具体的双语说明。沿用 150 ms 延迟和减少动态效果设置。首页搜索、文件名和正文搜索、文件预览、设置及其他子页复用该规则。包管理器首次读取额外显示一行具体说明。进度、错误、重试和授权提示各自保留原有语义。
- **已通过**。macOS `npm run check:all` 复跑通过（428/428），生产前端构建与 `git diff --check` 通过。既有万条文件搜索性能用例在个别运行中超出 20 ms，复跑通过。Chromium 浅色 macOS 与深色 Windows 键位配置均验证首页等待期无动作派发、结果返回后可正常激活、正文输入法组合期无搜索请求、包管理加载说明显示并在读取完成后消失。Emoji 键盘、筛选和滚轮浏览回归通过，慢加载覆盖三点波形、辅助技术文案、减少动态效果和返回后重新进入。
- **扩展验证与待验**。主页大列表浏览器脚本在改动前后的构建均于千条数据第 51 项处报告 37 个挂载行，高于脚本的 24 行断言。macOS WKWebView、完整 Windows 构建及 WebView2 实机待验。下一步在原生环境核对加载状态和系统减少动态效果设置。

### 2026-12-27 · Emoji 快速滚动时缓冲行延迟绘制

- **复现与定位**。放大后的匀速脚本测试没有覆盖 macOS 滚轮事件的异步滚动。独立 WKWebView 使用合成 IPC 和 macOS 合成像素滚轮事件，可复现长帧和视口采样落在空区。同一构建将字号从 36 降至 24 px 能缩短帧间隔，但连续采不到格子的情况仍存在。仅关闭缓冲行的 `content-visibility: auto` 后，连续未命中明显减少。虚拟列表已限制挂载范围，额外的延后绘制会让滚进视口的部分缓冲行晚于滚动更新。
- **修复**。Emoji 缓冲行交给现有虚拟列表控制，移除额外的延后绘制样式。保留 36 px 字形、76 px 高格子、八列布局、词库字体修复和 10 px 悬停滚动条。
- **macOS WKWebView 对照**。720×500，同一 36 px 网格和完整 2,150 项词库。浅色两组、深色一组，每组在独立进程中用相同的系统滚轮输入从顶部到底部再返回。向下三次的帧间隔 P95 从 25–40 ms 降至 22 ms，六段合计超过 33.3 ms 的帧从 19 降至 3，最长帧从 102 降至 39 ms。五点命中采样连续未命中格子的最长区间从 22 帧降至 1 帧。首个格子出现时间为 42–61→55–73 ms（单组样本，两次变慢、一次变快）。
- **已通过**。macOS `npm run check:all`（428/428）、生产前端构建和 `git diff --check`。Chromium 浅色 macOS、深色 Windows 键位配置均验证实际滚轮到达目录末项、跨屏方向键、四入口派发和滚动条拖拽；首屏 88 项、末屏 77 项。相对上一份生产构建记录，JS 总量 1,363,632→1,363,606 B，逐块 gzip 431,477→431,469 B。
- **待验**。用户实际触控板的惯性滚动、Windows 完整构建与 WebView2 真机。以上对照为系统合成滚轮输入，触控板手势和 Tauri 窗体合成未纳入。未打包、提交或推送。

### 2026-12-27 · 文件正文搜索误命中与加载提示

- **复现与修复**。用应用实际的 Spotlight 正文条件复现了系统索引返回当前正文不含查询词的源码文件。正文搜索改为在原有授权、忽略及去重检查后，复核常见纯文本格式中不超过 1 MiB、可完整读取的 UTF-8 文件。以忽略大小写的字面匹配复核，空白按查询规则折叠。PDF、Office 文件和无法完整复核的候选由系统索引判断。复核循环检查新查询和 2 秒预算，超时返回现有错误。正文只在本地参与匹配，结果仍只返回文件信息。
- **界面**。文件正文页空查询显示输入提示，输入法选字期间暂停搜索和加载状态。实际等待搜索时显示三点动效，加载文案仅供辅助技术使用。列表渲染、键盘目标和文件打开路径沿用原实现。
- **已通过**。macOS 前端 `npm run check:all` 复跑通过（428/428），生产构建、Rust 工作区测试（821 项）、Clippy 与 `git diff --check` 通过。首轮与 Rust 构建并发时，既有万条文件搜索前端性能用例超出 20 ms，独立复跑通过。Chromium 159 用浅色 macOS 与深色 Windows 键位验证输入法组合时无搜索请求、提交后只搜索一次、三点与读屏文案、回车打开对应文件。生产 JS 为 1,363,460 → 1,363,632 B，逐块 gzip 为 431,409 → 431,477 B。
- **待验**。macOS 已复现原生 Spotlight 的误命中，修复后的原生搜索界面与 WKWebView 输入法联动待验。Windows 平台 crate 的 MSVC 目标检查通过，完整 Windows 构建、Windows Search 与 WebView2 实机待验。下一步用两端系统索引验证新建、改写后尚未更新索引、以及依赖解析器的文档样本。

### 2026-12-27 · 悬浮滚动条移入即加宽

- **改动**。指针移入已显示的全局滚动条时，滑块立即从 3.5 px 加宽至 10 px，按下与拖拽共用展开样式。12 px 槽轨加 2 px 右边距，完整落在现有 14 px 安全槽。鼠标移开且未拖动时，滑块收细后按原节奏淡出。沿用共享样式和指针捕获，CSS 为 330/350 行。
- **已通过**。macOS `npm run check:all`（427/427）、前端生产构建和 `git diff --check`。浅色 macOS 配置、深色 Windows 配置的 Chromium 测试均断言移入后未按下时已达 10 px、拖出槽轨时仍达 10 px、松手在槽轨内保持展开，且能拖到 Emoji 末项并移开淡出。完整 macOS Dev、Windows 构建和 WebView2 实机待验。

### 2026-12-27 · 悬浮滚动条拖拽加宽

- **改动**。全局滚动条悬停时滑块为 5 px，按下立即在同一条 9 px 槽轨内加宽到 8 px。指针在槽轨外继续拖动时保持该宽度。松手停在槽轨内恢复至 5 px，槽轨外恢复至 3.5 px 并淡出。保留 14 px 内容安全槽和现有底栏避让。拖拽视觉状态由全局单例维护，需要在现有 `.fd-sb` 全局规则中按指针捕获状态切换同一滑块的样式，CSS 为 331/350 行。
- **已通过**。macOS `npm run check:all`（427/427）、前端生产构建和 `git diff --check`。720×500 Chromium 合成测试覆盖浅色 macOS、深色 Windows 配置，实测普通滚动、悬停、按下加宽、移出轨道持续拖至 Emoji 目录末项、松手复位、自动淡出及搜索框焦点。
- **待验**。完整 macOS Dev、Windows 构建和 WebView2 实机。未打包、提交或推送。

### 2026-12-27 · 放大 Emoji 网格

- **改动**。沿用主面板宽度和八列布局，将 Emoji 从 24 放大到 36 px，常用符号从 19 放大到 28 px。点击格高从 44 增至 76 px，间距从 4 增至 8 px。普通格使用主题浅底填充，当前格沿用无边框选中底色。共享虚拟列表的缓冲从 10 行改为 6 行，保持接近 500 px 的缓冲距离。分组顺序、悬浮底栏、安全槽和字体回退修复沿用现有实现。
- **已通过**。macOS `npm run check:all`（427/427）和前端生产构建。720×500 Chromium 合成测试覆盖浅色 macOS、深色 Windows 键位，断言八列、76 px 格高、36 px 字号与 84 px 行距。通过方向键到第 51 项之后并核对当前格在底栏上方，分类和四入口实际派发参数一致，末项可达。首屏挂载项目由 152 降至 88。另用浅深色旗帜截图核对点击格和悬浮底栏。两次对照构建的 JS 总量 1,363,057→1,363,097 B，逐块 gzip 431,350→431,322 B。
- **macOS WKWebView 滚动**。同机、同视口、合成 IPC，浅深色各连续浏览全库 3 × 10 秒。前后帧间隔 P95 均为 17–18 ms，峰值挂载 256→160 项，采样均未见白屏。改动后 60 秒合计两帧超过 33.3 ms（浅色 55 ms、深色 66 ms），旧版六轮合计五帧超过 33.3 ms。
- **Chromium 滚动与内存**。同一视口滚动 3 × 10 秒，P95 为 16.7–16.8 ms，一帧超过 33.3 ms，采样未见白屏。往返首尾十次前后均为 281 个 DOM 节点，回收后 JS 堆 7,461→7,829 KiB。旧版同口径为 425 个节点、7,498→7,876 KiB。
- **待验**。完整 macOS Dev 的触控板惯性滚动，Windows 构建和 WebView2 实机。未打包、提交或推送。

### 2026-12-27 · 应用错误反馈与系统命令文案

- **排查结果**。检查主面板的命令启动、搜索与内容加载，子视图的文件、剪贴板、窗口、书签和扩展，以及内嵌设置、独立设置与表单。原「执行系统命令失败」由八条系统命令共用。文件、插件、导入、快捷键等模块已有各自的错误码，主面板的部分失败仍绕过共享通知直接写到底栏。
- **展示改动**。主面板动作失败复用共享通知，主面板和独立设置的错误通知采用可换行的卡片样式，停留 6.4 秒。底栏状态恢复为中性色。首页搜索失败在结果区显示并提供重试，保留原查询和搜索框焦点。常见页级错误复用行内提示，字段校验保留在相关表单控件附近。
- **文案改动**。八条系统命令各自返回双语失败提示，另区分平台不支持和 macOS 自动化权限拒绝。清空失败提示到访达检查占用或锁定项目。应用启动失败、索引不可用和结果已失效各自有提示，未知异常用通用提示，界面和错误翻译器不输出原始异常内容。
- **已通过**。macOS 开发构建包含更新。前端 `npm run check:all`（427 项，双语 1,747 键）及生产构建通过，Rust 工作区 821 项测试和 Clippy 通过，Windows 平台 crate 的 `x86_64-pc-windows-msvc` 交叉检查通过，`git diff --check` 通过。Chromium 合成 IPC 以浅色 macOS 和深色 Windows 键位验证四个失败入口各向同一 ID 派发一次、错误换行、搜索失败时不误触发、重试保留查询和焦点，并复测链接、剪贴板筛选与桌面搜索。独立 macOS WKWebView 使用合成 IPC 验证深浅色错误卡片和搜索重试。
- **待验**。使用测试账号验证真实 Finder 权限拒绝与废纸篓清空。Windows 完整构建和 WebView2 实机待验。

### 2026-12-27 · Emoji 首次滚动时的缺字回退

- **定位**。在独立 macOS WKWebView 中加载完整主面板和合成 IPC。反向覆盖为原通用字体栈后，最慢帧间隔达 6.6 秒。当前工作区的 Emoji 专用字体栈已避开大部分开销，但首次滚到食物区附近仍可稳定复现 62–79 ms 帧。CoreText 核对发现 Apple Color Emoji 缺少词库中的 6 个新字符（腌黄瓜、帝王蝶、灯塔、流星、橡皮擦、带柄网）。已有采样栈显示 WebKit 在字形缺失时会逐个扫描系统字体。
- **修复**。将字符清单固定到 [Unicode Emoji 17.0 发布版](https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt)，既有 4 个兼容性排除项移到生成阶段。词库从 2,156 项变为 2,150 项，其中 Emoji 1,910 项、常用符号 240 项。对照生成文件仅去掉 6 个新增字符，其他条目的顺序、搜索词与肤色标记一致。保留共享虚拟网格、键盘和动作路径。生成校验时一个 CLDR 源文件返回 HTTP 503，临时通过同一上游仓库的镜像读取，重新生成的词库与仓库内容逐字节一致。
- **macOS WKWebView 已测**。MacBookPro18,3、macOS 27.3、720×500、合成 IPC，浅色和深色各滚动首尾 3 轮，每轮 10 秒。首轮最慢帧浅色 118→46 ms（发生在顶部），深色 79→32 ms。首轮食物区的可重复停顿未再出现。所有轮次帧间隔 P95 为 17–18 ms，峰值挂载 256 项，采样未见白屏。修复后仍偶发 42–53 ms 的长帧。生产前端 JS 总量 1,363,943→1,363,057 B，逐块 gzip 431,767→431,350 B。
- **食物区定点复测**。浅色 WKWebView 每次重新打开完整面板，从相同位置按每帧 20 px 滚动。三组对照中，最慢帧分别从 62 / 62 / 56 ms 降至 36 / 31 / 28 ms。修复前每次最大停顿都出现在滚动偏移 3,730 px。
- **已通过**。macOS `npm run check:all`（427/427）、前端生产构建和 `git diff --check`。新增回归覆盖按编码搜索已排除项、读取旧置顶记录和正常食物 Emoji。Chromium 合成环境覆盖 macOS 和 Windows 键位下的跨屏选择、分类、四入口派发、目录末项、目录慢加载与退格返回。
- **Chromium 滚动与内存**。同一视口，前后各 3 × 10 秒，P95 均为 16.7 ms，未出现超过 33.3 ms 的帧或采样空白。往返首尾 10 次前后均为 425 个 DOM 节点，回收后 JS 堆由基线 7,504→7,881 KiB、修复后 7,498→7,876 KiB。
- **待验**。完整 macOS Dev 的触控板惯性滚动、Windows 构建与 WebView2 实机。下一步优先对照真实触控板滚动的帧间隔。未打包、提交或推送。

### 2026-12-27 · Emoji 冷滚卡死：WebKit 系统回退字体扫描修复

- **现象**。Emoji 网格冷滚（首次滚动经过尚未挂载的行）每帧卡顿数百毫秒到 1 秒，“滑一下就卡死”，回滚已看过的区域则流畅；旧的自研虚拟实现同样存在。独立 WKWebView（900×700，离屏，dev 源码 harness，60 帧 × 40 px）实测 top-cold 帧间隔 p50 17 ms / p95 557 ms / max 818 ms，超过 33.3 ms 的帧 15 个。
- **根因**。`sample` 采样 WebContent 进程的主线程（`.tmp-ui-preview/sample-57026.txt`，临时文件未入库）显示卡顿帧全部在布局：`LocalFrameViewLayoutContext::layout` → Grid/Flex 布局 → `LineLayout` → `SystemFallbackFontCache::systemFallbackFontForCharacterCluster` → `CTFontCreateForCharactersWithLanguageAndOption` → 遍历系统字体 cmap。对全部 2,156 个目录字符逐个强制首次布局探测：根字体栈（`-apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif`）总耗时 33.2 s，72 个簇 ≥ 50 ms（ZWJ 序列 560–690 ms、国旗二元组约 275 ms、🫬 / 🛙 / 🪋 等较新 Unicode 55–615 ms）；仅当字体栈**不含**无法覆盖该簇的族时（`system-ui`、`-apple-system`、`"Apple Color Emoji"` 单独，或它们互相组合）总耗时 1.4 s、0 个簇 ≥ 50 ms；追加 `sans-serif` 或 `"PingFang SC"` 立刻回到 33 s。`content-visibility`、ARIA/title、`contain`、字号、`text-rendering`、`lang` 均无影响（前轮已逐一排除）。
- **改动**。`src/components/EmojiPickerView.tsx` 导出 `EMOJI_GLYPH_FONT_CLASS`（Tailwind 任意属性 `[font-family:'Apple_Color_Emoji','Segoe_UI_Emoji',system-ui]`），只加在字形内层 `<span>` 上：`button { font-family: inherit }` 是未分层规则，会盖过 Tailwind 工具类，放在按钮上不生效。`src/App.tsx` 底栏选中项预览字形（`footerLeftContent`）复用同一常量，避免选中 ZWJ emoji 时底栏首次布局再次卡顿。`src/__tests__/emojis.test.mjs` 新增回归断言（常量不得含通用族，渲染字形 span 带该类）。`docs/design/LARGE_LISTS.md` 第 3 节补一条防复发说明。未改虚拟化结构，也保留了其他会话新增的 `content-visibility:auto` 行包裹。
- **已通过**。同一 WKWebView 复测三轮：top-cold 帧间隔 p50 17 ms / p95 19 ms / max 21–32 ms / 超过 33.3 ms 的帧 0（`sum ≈ 1000 ms`）；mid-cold p50 17 ms / p95 19 ms，仅食物区第 97 行（🥭…🫐）首次挂载剩 1 帧 67–69 ms（单个较新 Unicode 字符的首次回退，不再卡死）。截图核对表情、ZWJ 职业、国旗、键帽方块、希腊字母/符号渲染正常。`node --test src/__tests__/emojis.test.mjs` 11/11；`npm run check:all`（426 项测试、lint 0 警告、CSS 预算、IPC 157/157、i18n 1747 键、对比度全过）与 `npm run build` 通过；默认并发下既有 `fileSearch` 万条性能用例偶发 p95 22.24 ms 假红，`--test-concurrency=1` 复测 26/26、p95 3.31 ms。
- **待验**。真实 Flickdash Dev 窗口（热键唤起 + 真实鼠标滚轮/拖动悬浮滚动条，含底栏选中项切换）目视与手感需在本机实机确认；Windows WebView2 未实机（字体栈含 `Segoe UI Emoji` + `system-ui`，Chromium 不走该回退扫描）。本轮临时复现脚本与截图在 `.tmp-ui-preview/`（按删除规则未清理，需手动删除）。未提交或推送。

### 2026-12-27 · 结束进程：指标图标自绘与顶部摘要胶囊

- **改动**。新增 `src/components/icons/MetricGlyphs.tsx`：`CpuGlyph`（圆角芯片 + 引脚 + 实心核心）、`MemoryGlyph`（横向内存条 + 内核 + 触点齿）、`DiskGlyph`（盘体 + 槽线 + 指示灯），均为 16 视框、`currentColor` 单色字标，13px 下笔画约 1.2px。`KillProcessView` 顶部原先的纯文本「CPU / 内存 / 磁盘」摘要改为带对应字标的轻量无边框胶囊（`bg-foreground/[0.055] dark:bg-white/[0.08]`）；每行右侧两列指标图标由 Lucide `Cpu` / `MemoryStick` 换为同一套自绘字标（`opacity-60`），数值字号 11.5px → 12px 并加 `font-medium`，列宽 66px / 80px。未改文案键，词典无需新增条目。
- **已通过**。`npm run check:all`（425 项测试、CSS 预算、IPC 156/156、i18n 1747 键、对比度全过）、`npm run build`；用无头 Chrome 以 2x 渲染深色面板预览（`.tmp-ui-preview/shots/metrics-new.png`），13px 下 CPU 芯片、内存条、磁盘三枚字标均可辨识。
- **待验**。Dev 实机目视（深浅色主题、选中行、长数值列对齐）；浅色主题仅靠令牌推断未截图；Windows 未验。未提交或推送。

### 2026-12-27 · 结束进程：按应用聚合、两列指标与可搜索排序

- **按应用聚合**。`src/lib/processSort.ts` 新增 `groupProcesses`：按 `iconPath` 把同一应用的进程折叠为一行，显示应用名（bundle 文件名去掉 `.app` / `.exe`）与 `{count} processes`（仅 count > 1 时显示），CPU 与内存取组内合计并重新格式化；无 `iconPath` 的系统进程保持单行。搜索同时匹配进程名、PID 与应用名，先筛选再分组、排序；结束进程页按聚合值排序（默认 CPU，切换后选中首项），系统监控页仍用逐进程的内存次序。
- **行样式对齐参考**。结束进程行改为：应用图标 + 名称 + 进程数，右侧两列分别为芯片图标 + CPU%、内存图标 + 内存值；移除行内 PID 子文案（PID 仍用于确认弹窗与执行）。`Cpu` / `MemoryStick` 来自 Lucide，仅作指标图标。
- **排序菜单**。`FilterDropdown` 新增可选 `heading`（显示「排序方式 / Sort By」）与 `searchable` 搜索框；结束进程页搜索栏右侧的排序菜单可搜索「CPU 占用 / 内存占用」，仍由 `⌘P` / `Ctrl+P` 打开。
- **分组执行与确认**。`killProcessAt` 改为接收 `ProcessGroup`，逐个结束组内 PID（`Promise.allSettled`），全部失败报错、部分失败先汇总成功再报错；成功后移除已结束 PID。强制结束确认在 N > 1 时使用 `process.action.forceKillGroupConfirm` 标明应用名与进程数；动作面板上下文与系统监控行统一包装为单进程组。新增 `process.group.count`、`process.killedGroup`、`process.killedGroupForce`、`process.action.forceKillGroupConfirm`、`process.sort.heading`、`process.sort.searchPlaceholder`（双语）。
- **已通过**。`npm run check:all` 全通过（425 项测试、IPC 156/156、i18n 1747 键、对比度全过）、`npm run build` 通过；用真实组件 + 构建后 CSS 做了 4 行合成预览核对行布局与列对齐。Rust 本轮未改，上轮 821 项测试与 Clippy 结果沿用。
- **待验**。Dev 实机目视：应用图标加载、40 进程聚合行、排序菜单搜索与键盘操作、整组结束与部分失败提示；Windows 图标路径与 CPU 排序（无 CPU 数据时退化为内存次序）仍未实机。未提交或推送。

### 2026-12-27 · 结束进程：应用图标与 CPU / 内存排序

- **差距**。对照 Raycast Kill Process：进程行显示对应应用图标而不是统一占位图形；支持按 CPU 占用 / 内存占用排序。
- **后端**。`ProcessEntry` / `ProcessRow` 增加数值字段 `cpuValue`、`memoryKb` 与 `iconPath`。macOS 由 `ps` 的 `comm` 提取最外层 `.app` 包（Chrome / Electron 助手进程归到主应用）；Windows 通过已有 `QueryFullProcessImageNameW` 填进程映像路径（`tasklist` 仍无 CPU 百分比）。新增 `process_icon(path)` 命令，复用有界 `IconCache` 与提取并发限制，同路径请求合并去重。
- **前端**。新增 `ProcessIcon`（按路径缓存、进入视口附近才请求、无路径或读取失败回退原 `Activity` / `Cpu` 图标），接入结束进程与系统监控两张列表；新增 `src/lib/processSort.ts` 纯函数排序（主指标降序 → 次指标 → 名称 / PID）。结束进程页状态 `processSort` 默认 `cpu`，搜索栏右侧通过共享 `FilterDropdown` 提供「CPU 占用 / 内存占用」（`⌘P` / `Ctrl+P`），切换后选中首项；先筛选再排序，仍按可见序列的 PID 执行操作。`processes` 纳入 `FILTERABLE_VIEWS` 并更新对应契约断言；双语补齐 `process.sort.aria` / `process.sort.cpu` / `process.sort.memory`。
- **已通过**。`cargo test --workspace` 821 项、Clippy 无警告；`npm run lint`、`typecheck`、`check:i18n`（1741 键）、`check:ipc`（156/156）、`check:css`（330/350）、相关单元测试 16 项、`npm run build`。`npm run check:all` 首轮 424/425，仅既有 `fileSearch` 万条性能用例在并发下 p95 20.92 ms 假红，串行复测 19/19 通过。
- **待验与剩余差距**。macOS Dev 实机目视应用图标与 450 行进场加载；Windows 图标路径与进程 CPU 数值未实机，CPU 排序在 Windows 因无 CPU 数据会退化为内存次序；尚未按应用分组（Raycast 会把同一应用的多个进程折叠为一行并汇总占用）。未提交或推送。

### 2026-12-27 · 结束进程图标改名与重绘（kill-process）

- **改动**。图标键 `processes` 改名为 `kill-process`，与内置命令 ID、标题键 `builtin.kill-process.title` 对齐；语义由「进程列表」改为「结束进程」。字形改为红色渐变底板上的白色骷髅剪影（深红眼窝、鼻孔与三枚牙缝，单层剪影无徽标），在 16–20px 仍能读出轮廓；首版「进程列表 + 圆形 ✕ 徽标」因视觉杂乱被否，已替换。同步修改 `Artwork.tsx`、`KillProcessView.tsx` 空状态、`scripts/make-icon-preview.mjs` 列表和 `docs/design/mockups/flickdash-icons.html` 条目（id `kill-process`、中文名「结束进程」），并重出 `docs/design/ICON_PREVIEW.png`。子视图 / 模式 ID `processes` 属内部名称，未改动。
- **已通过**。`node --test src/__tests__/artwork.test.mjs` 9/9；`npm run check:all` 全通过（424 项测试、CSS 330/350、IPC 155/155、i18n 1738 键、对比度全过）；`npm run build` 通过。
- **待验**。Dev 模式下 20 / 16px 实机目视（主搜索列表、结束进程空状态、快捷键总览）；Windows 端未验。未提交或推送。

### 2026-12-27 · Dev 启动编译修复

- 包管理的错误映射补齐 `PlatformError::AutomationDenied` 分支，复用现有双语自动化权限提示。macOS 的 Dev 会话已重新编译并启动 Flickdash 进程。Rust 工作区测试 820 项、Clippy、国际化检查和 `git diff --check` 均通过。Windows 构建与实机待验。

### 2026-12-27 · Emoji 首屏与三点加载动效

- **改动**。Emoji 网格随主面板组件加载，约 243 KB 的完整目录仍保留独立分块，主面板空闲时预载，直接打开 Emoji 时立即开始读取。网格继续使用共享虚拟列表，固定行高不变，视口外的缓冲行使用 `content-visibility: auto` 延后字形布局。共享加载组件的面板圆点从 6 px 增至 10 px，依次错开 220 ms 上升 7 px，周期 1.6 s。保留 150 ms 防闪烁延迟，系统启用「减少动态效果」时显示静态圆点。波形由 Tailwind 主题中的关键帧定义，原有独立 CSS 类已移除。
- **macOS 独立 WKWebView 已通过**。同一台 Mac、720×500 视口、生产前端、合成 IPC，页面就绪后等待 400 ms 打开 Emoji。浅色和深色各测一次，计时至首个 Emoji 按钮具有布局盒，旧版 1428 / 1451 ms，新版 35 / 28 ms。两版首屏均挂载 152 项。仅验证独立 WebView，实际桌面热键和输入法待验。
- **Chromium 回归已通过**。浅色 macOS 键位、深色 Windows 键位均覆盖键盘跨屏至第 51 项之后、分类切换、四入口向同一 Emoji 各派发一次、滚动到目录末项。人为延迟目录响应，验证三个点分时到达最高点、减少动态效果时静止，以及空搜索框退格先返回主页、目录到达后可再次打开。完整 macOS Dev 和 Windows WebView2 真机、Windows 构建待验。未打包、提交或推送。
- **Chromium 滚动复测**。同一视口，2,156 个原目录条目，首尾往返 10 次后 DOM 节点数分别保持在旧版 427、新版 425。回收后 JS 堆分别为 7,571→7,945 KiB、7,097→7,520 KiB。前后各连续滚动 3 × 10 秒，每轮 601 帧、挂载峰值 256 项，帧间隔 P95 16.7–16.8 ms，未采到超过 33.3 ms 的帧或视口采样空白。对应对照构建的 JS 原始字节数 1,354,963→1,355,169（+206），逐块 gzip 429,672→428,695（−977）。
- **构建和门禁已通过**。最终 `npm run check:all`（423/423、CSS 330/350、双语 1,737 键）和 `npm run build` 通过。中途并发运行时既有万条文件搜索用例一度报告 P95 21.62 ms，最终全量复跑通过；为同期引入的 `InlineError` 补齐子视图测试的组件替身后，子视图回归通过。

### 2026-12-27 · 应用内图标 P0 修订与预览图重出

- **复核方法**：用 `Artwork.tsx` 直接做单树 SSR，把 45 枚图形、22 个窗口预设和 18 个面板操作按 44 / 28 / 20 / 16 四档渲染成浅色与深色总览。确认 4 项 P0：`browser` / `install-browser-extension` / `bookmarks` 三枚蓝底地球在 20px 分不出（前两枚渐变同为 `#0ca8ff→#1a68e8`）；便签四条横线 `stroke=1`（20px 下 0.5px）、剪贴板文字行 `strokeWidth=1.65`（0.83px）跌破 1px；`generic` 兜底与 `about` 都是银白底黑 F；`docs/design/ICON_PREVIEW.png` 仍是 22a6745 改写前（12-26 17:37）的旧图。
- **改动**：`bookmarks` 由窗口地球改为蓝色底白色书签缎带（后叠一条浅蓝缎带）；`install-browser-extension` 底板改绿 `#3ad77f→#12985a`、地球缩至 r 10.2、右下徽标放大到 r 9.4 并改白底深绿＋；`generic` 改为灰底圆环问号；`notes` / `create-note` / `search-notes` 四条横线 1→2.2、上沿接缝 1→1.6；`clipboard` 文字行 1.65→2.3、白色高光线补 1.6、金属夹描边 0.6→1。`browser` 保持蓝色地球，与绿底徽标和书签缎带区分。
- **预览图**：新增 `scripts/make-icon-preview.mjs`（加载 `Artwork.tsx` 与 `ActionIcon.tsx` 做单树 SSR，用本机 Chrome 无头截图，macOS 上经 `sips` 缩到 1760 宽；`CHROME_BIN` 可覆盖路径）。重出 `docs/design/ICON_PREVIEW.png`（1760×918，24 功能 + 21 系统 + 22 布局预设 + 18 操作，共 85 枚），`daily-note` 为当天日期，与 IC7「由实际组件渲染」一致。
- **已通过**：`node --test src/__tests__/artwork.test.mjs` 9/9；`npm run lint`（0 警告）、`check:css`（331/350）、串行全量 `node --test --test-concurrency=1`（423/423，`fileSearch` 万条 p95 1.89 ms）、`typecheck`、`check:ipc`（155/155）、`check:i18n`（1726 键）、`check:contrast`、`npm run build`、`cargo test --manifest-path src-tauri/Cargo.toml`（122 项）、`cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings`。默认并发 `npm test` 下 `fileSearch` 万条性能用例仍会假红（本轮未改动搜索与预算）。
- **待验和下一步**：Dev 模式（`npm run app:dev`）下 20px 实机目视（主搜索列表、剪贴板 / 文件 / 书签子页、设置侧栏）待你确认；P1（炭黑底板深色勾边、`apps` 白条、高光一致性）与 P2 未处理。未提交或推送。

### 2026-12-27 · macOS 清空废纸篓报错

- **现象与改动**。Ghostty 的 Dev 日志显示 Finder 两次返回 `-128`，界面统一显示「执行系统命令失败」。Finder 在废纸篓为空时也可能返回该错误。现在由 Finder 先检查废纸篓项目数，仅在有项目时执行清空。其他 Finder 错误仍按原有路径上报。
- **已通过**。macOS Dev 已重编译并重启，确认运行的构建包含检查。AppleScript 编译检查及合成空列表、非空列表分支验证通过。`cargo test --workspace --offline -- --test-threads=1`（818 项）、`cargo clippy --workspace --all-targets --offline -- -D warnings` 和 `git diff --check` 已通过。
- **待验**。macOS 真机的空废纸篓界面反馈与非空废纸篓的实际清空，留待使用测试账号和合成文件验收。Windows 构建与实机本轮待验。

### 2026-12-27 · Dev 启动白屏排查：残留的登录自启开发版实例

- **根因**。此前在 Dev 设置中开启「登录时启动」写入了 `~/Library/LaunchAgents/dev.flickdash.flickdash.plist`，ProgramArguments 指向 `src-tauri/target/debug/flickdash`。13:04 登录/唤醒时 launchd 启动了这个实例（PID 862）；当时 Vite（1421）尚未启动，主文档加载失败 `NSURLErrorCannotConnectToHost`（-1004），WebView 停在白页。13:08 新开的 `npm run tauri dev` 实例本身正常（DOM、搜索栏、结果都在，`report_ready` 也成立），但旧实例还在响应同一个全局快捷键，所以呼出时看到的仍是它的白页。系统日志确认旧实例主文档加载失败，之后未再重试。
- **已处理**。`launchctl bootout gui/<uid>/dev.flickdash.flickdash`、终止残留实例并删除该 plist。没有改其它文件。
- **防复发**。`autostart_set(true)` 在 `cfg!(debug_assertions)` 下返回 `error.autostart.dev_build`（关闭仍允许），中英文词典各补一条；`src-tauri/src/autostart.rs` 增加对应的 debug 测试。Release 包的开机自启路径未改。
- **已通过**。`npm run check:all`、`npm run build`、`cargo test --workspace --offline -- --test-threads=1`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`git diff --check`。
- **待验**。Dev 设置页点开「登录时启动」应看到错误提示且开关保持关闭；Release 安装包的开机自启仍待实机复核。未打包、提交或推送。

### 2026-12-27 · 窗口搜索与工作区、文件正文与截图搜索

- **窗口搜索**。新增「搜索窗口」子页：按标题与应用名枚举当前打开的窗口，模糊排序后回车聚焦。macOS 走辅助功能（AX）枚举与激活，Windows 走窗口枚举与置前；权限不足时给出前往系统授权的入口。窗口以稳定 ID 标识，关闭后激活失败返回 `error.window.target_unavailable`，不按应用名猜测目标。
- **工作区**。新增「工作区」子页，可把当前窗口布局保存为具名工作区并一键恢复。主动作是**模拟预览**（`workspace_restore` 带 `dryRun=true`，只回报命中/缺失数量），真实恢复放在操作面板里显式的「恢复工作区」动作；删除工作区走破坏性确认。布局类改动一律先模拟，避免预览产生真实副作用。
- **文件正文搜索**。新增「搜索文件正文」子页，在已授权目录内按正文内容检索，macOS 走 Spotlight，Windows 走 Windows Search 索引；未授权目录返回 `files.error.permissionDenied` 并在操作面板提供授权入口。正文索引缺失时结果为空，不做猜测。
- **截图搜索**。新增「截图搜索」子页，按文件名匹配，并可对截图做 OCR 后按识别文字检索。macOS 用系统 Vision 框架本地识别，Windows 需要 Tesseract，缺失时界面提示 `desktop.screenshots.ocrUnavailableWindows`。OCR 在后台线程批量执行，索引未完成时底栏显示进度。
- **前端**。新增 `src/launcher/desktopSearch.ts`（视图配置与行映射）、`src/hooks/useDesktopSearch.ts`（按模式轮询、稳定游标、激活守卫）、`src/components/DesktopSearchView.tsx`（接入共享虚拟列表的 `role=listbox` 列表）、`src/components/WorkspaceSaveDialog.tsx`（保存命名弹窗）。`src/launcher/subviews.ts` 把 `search-windows`、`workspaces`、`file-contents`、`screenshots` 纳入 `SUBVIEWS` 单一真源，Esc / 空搜索框退格 / 左上角返回均按统一规则回主页。`src/actions/registry.ts` 新增 `desktop-search` 上下文；`src/components/icons/Artwork.tsx` 新增四个 `ArtName`（`file-contents`、`screenshots`、`search-windows`、`workspaces`），主列表与设置侧栏复用同一图形。
- **本轮修复**。保存工作区弹窗原先依赖表单的原生提交，而 Chromium 对 ⌘/Ctrl+Enter 不触发隐式提交，改为显式监听该组合键并复用既有 `submit` 逻辑，与快捷链接表单行为一致。浏览器回归脚本同步修正两处与实际交互不符的断言：进入子视图会清空共享搜索词（回到主页需要连按两次 Esc），文件正文视图需要在该视图内重新输入关键词。
- **已通过**。macOS 本机 `npm run check:all`（`421/421` 测试、零 lint 警告、CSS `346/350` 行、IPC `154/154` 命令、双语 `1,718` 键对齐、对比度全通过）与 `npm run build`。`cargo test --workspace --offline -- --test-threads=1`（816 项：`flickdash` 120、`flickdash-core` 444、`flickdash-platform` 201、其余 51）与 `cargo clippy --workspace --all-targets --offline -- -D warnings` 全部通过。
- **浏览器模拟已通过**。Chromium 159 使用合成 IPC，覆盖浅色 macOS 键位与深色 Windows 键位：窗口行回车与点击各派发一次聚焦、工作区列表与模拟预览、显式恢复、命名保存后弹窗关闭、文件正文结果回车打开文件。通过 `scripts/home-browser.mjs <构建目录> desktop` 复测；上一轮的 `link-filter` 用例同批复测通过，互不影响。独立生产构建的 JS 合计 `1,351,202` B（较上一轮 `1,286,057` B 增 `65,145` B），逐块 gzip `428,803` B（增 `21,689` B）。
- **失败与待验**。整包 `x86_64-pc-windows-msvc` 交叉检查在本机失败于 `ring` 的 C 依赖（需要 Windows 目标 C 交叉编译器），与本次改动无关；平台 crate 的 Windows 目标检查单独通过。macOS WKWebView 真机、Windows WebView2 真机、Spotlight 与 Windows Search 的正文索引命中率、Windows 上的 Tesseract OCR 均待验。既有主页浏览器 `check` 在千条数据第 51 项处报告挂载 37 行、超过脚本的 24 行断言，改动前基线同条件复现，本轮未调整。未打包、提交或推送。

### 2026-12-27 · 窗口页的按应用/屏幕筛选与最小化

- **窗口筛选**。「搜索窗口」子页接入统一的 ⌘P / Ctrl+P 筛选下拉（`FILTERABLE_VIEWS` 增加 `search-windows`）。下拉按当前窗口列表给出「全部窗口」、每个应用和每个屏幕三种范围，选项来自屏幕上真实存在的窗口，不会指向不存在的范围。选中范围后列表、底栏与操作面板共用同一批筛选后的稳定 ID，范围在离开该页时复位。窗口行副标题补充所在屏幕（「应用名 · 屏幕 2」，主屏显示「主屏幕」）。
- **屏幕归属**。`window_search` 返回每个窗口所在屏幕（ID、序号、是否主屏）。macOS 用窗口几何与 `NSScreen` 求交集判定，Windows 用窗口矩形与显示器求交集；重叠为零时按中心距离取最近的屏幕，没有屏幕信息时留空而不是猜测。
- **最小化**。窗口行新增「最小化窗口」动作（操作面板次级项，不破坏数据，因此不进确认弹窗）。macOS 通过辅助功能设置窗口的最小化属性，Windows 用 `ShowWindow(SW_MINIMIZE)`；最小化后列表刷新，该行显示「已最小化」。聚焦一个已最小化的窗口时会先把它还原，避免「切过去了但看不到」。
- **本轮修复**。筛选范围变化后游标仍指向筛选前的首行，导致选中项丢失、操作面板只剩页面级动作；现在游标跟随可见行的首行。
- **已通过**。macOS 本机 `npm run check:all`（`423/423` 测试、零 lint 警告、CSS `346/350` 行、IPC 对齐、双语 `1,725` 键对齐、对比度全通过）与 `npm run build`。`cargo test --workspace --offline -- --test-threads=1`（817 项）与 `cargo clippy --workspace --all-targets --offline -- -D warnings` 全部通过；平台 crate 的 `x86_64-pc-windows-msvc` 交叉检查通过（首次因 `ShowWindow` 返回值未消费报错，已改为 `let _ =`）。
- **浏览器模拟已通过**。Chromium 159 使用合成 IPC，覆盖浅色 macOS 键位与深色 Windows 键位：窗口列表按 ⌘P 打开筛选下拉（5 个范围）、按屏幕收窄到 2 行、操作面板出现「最小化窗口」并派发 `window_minimize`、切回「全部窗口」恢复 3 行。通过 `scripts/home-browser.mjs <构建目录> desktop` 复测，`link-filter` 同批复测通过。
- **失败与待验**。一次并行 `npm run check:all` 中，文件搜索的万条前端预算用例 P95 为 `20.89 ms`（预算 20 ms），单独复测与随后全量复测均通过，与既有记录中的同项偶发一致，本轮未改动该用例与预算。macOS 实机的辅助功能最小化、真实多屏归属与 Windows 的最小化与显示器归属均待验。未打包、提交或推送。

### 2026-12-27 · 主搜索框网址操作与剪贴板筛选图标

- **网址操作**。主搜索框里的临时网址以「在默认浏览器中打开」为主动作。操作面板增加「复制链接」和「存为快捷链接」。选中临时网址时可用 ⌘⇧C / Ctrl+Shift+C 直接复制打开时使用的完整目标，包括查询参数与锚点。保存复用快捷链接表单，预填网址，由用户命名并确认。
- **筛选图标**。剪贴板 ⌘P / Ctrl+P 下拉的七个现有分类均有图标。文本、链接、邮箱、代码和图片复用历史行的图形，颜色选项用调色盘，历史行仍显示实际色块。分类、筛选结果与入口保持现有行为。
- **已通过**。macOS 本机 `npm run check:all`（416/416，零 lint 警告，CSS 346/350 行，双语 1,670 键）和 `npm run build`。前端 JS 合计 1,284,486→1,286,057 B（+1,571 B），逐块 gzip 406,674→407,114 B（+440 B）。
- **浏览器模拟已通过**。Chromium 159 使用合成 IPC，覆盖浅色 macOS 键位、深色 Windows 键位、网址四入口各派发一次、菜单和快捷键复制完整网址、搜索不到动作时不复制、输入法组合和重复按键不触发、保存确认及取消、七个筛选图标和链接筛选后的实际恢复 ID。通过 `scripts/home-browser.mjs <构建目录> link-filter` 复测。
- **失败与待验**。既有主页浏览器 `check` 在千条数据第 51 项处报告挂载 37 行，超过脚本的 24 行断言。改动前基线同条件复现同一结果，共享窗口缓冲和该断言本轮未调整。macOS WKWebView、Windows WebView2 真机以及 Windows 构建待验，下一步在 Dev 模式确认系统剪贴板和浅深色显示。未打包、提交或推送。

### 2026-12-27 · macOS 全屏视频时的主面板唤醒

- **定位与改动**。主面板已有非激活浮窗和键盘焦点交接，初始化时缺少加入其他 Space 和作为全屏辅助窗的 AppKit 配置。普通启动时为主面板启用这两项，macOS 13 及以上另启用加入其他应用全屏空间的选项。专用内建屏预览和测量保留原有 Space 隔离条件。焦点交接继续走既有路径。
- **已通过**。macOS `cargo test --workspace --offline -- --test-threads=1`（800 项）、`cargo clippy --workspace --all-targets --offline -- -D warnings`、Debug 构建和 `git diff --check`。隐藏应用自检在 AppKit 主线程回读实际 `NSPanel`，确认全屏配置、非激活样式和启动时隐藏。Windows `x86_64-pc-windows-msvc` 平台 crate 交叉检查通过。
- **失败与复测**。首次隐藏自检未预置文件授权范围，旧启动逻辑将主目录文件元数据索引到隔离测试库，随后在原有文件夹具检查中失败。已清除该临时索引和应用缓存。以空授权范围及合成文件重跑后，隐藏自检通过。
- **待验**。现有 macOS Dev 会话已自动重启。浏览器视频全屏、应用原生全屏下真实按热键、输入、Esc 后留在同一 Space，以及多屏切换仍待实机验收。Windows 完整构建与实机待验。本轮只修改 Rust 和记录，未打包或推送。

### 2026-12-27 · 主面板唤醒优先恢复手动位置

- **需求澄清与定位**：用户明确要求手动设置的位置优先，撤回本轮最初的「每次强制居中」方案。旧 macOS 逻辑只要面板中心仍在当前屏可见区域就沿用当前位置，没有区分手动拖动与自动布局产生的坐标，因此自动偏移也会一直保留。截图中首次向下偏移的具体触发过程尚未实机复现，不能仅凭旧坐标保留逻辑确定起因。
- **最终改动**：macOS 复用原生拖动追踪，仅超过拖动阈值后记录所在屏与面板左上角锚点；同一进程内按屏幕分别记忆，唤醒时优先恢复手动位置，没有手动位置才按当前实际窗口尺寸居中。恢复时避让屏幕边缘，自动移动、窗口高度变化和边界钳制不会覆盖手动锚点。Windows 恢复原行为（首次居中、后续保留位置）。显式测试坐标入口保持原样。
- **已通过（修订后）**：4 项定位回归覆盖无手动位置居中、重复定位、负坐标屏幕、小屏拒绝、手动位置优先、自动偏移与多次高度变化后恢复、边界钳制不污染保存位置；`cargo test --workspace --offline -- --test-threads=1`（800 项）、`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 `git diff --check` 全部通过。
- **已通过（本轮前段，前端未再修改）**：`cargo test --workspace --offline -- --test-threads=1`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`git diff --check`。前端 lint、CSS 预算、typecheck、IPC、i18n、contrast 与 `npm run build` 均通过；前端串行全量测试 `415/415` 通过。
- **失败记录**：默认并发的 `npm run check:all` 两次均为 `414/415`，已有文件搜索万条数据性能用例 P95 为 27.88ms / 24.04ms（预算 20ms），其余通过。该用例单独复测 P95 为 4.29ms，串行全量通过；本轮未修改搜索代码或测试预算，不能将默认门禁记为通过。
- **待验与下一步**：macOS Dev 随源码变更自动重编译，真实热键多次唤醒、拖动后重开、多屏切换与设置返回的目视验收仍待验；手动位置目前仅在进程内记忆，重启应用后的持久化未实现。Windows 构建、DPI 与实机唤醒待验。未构建 Release 安装包，未提交或推送。

### 2026-12-27 · 应用图标接入 macOS 分层图标与 16–64px 小尺寸母版

**改动前实测**（1024 画布，取中心行 y=512 量「断开的短横」与竖笔之间的空隙）：1024→38px、512→19、256→9、128→5、64→2、32→1，16px 按几何约 0.6px。断口是这套图形的识别特征，32px 以下基本消失。圆角、砖宽和字形占比本轮按约定不动。

- **小尺寸母版**：新增 `src-tauri/icons/app-icon-small.svg`，供 16–64px 使用。笔画 96→112、断口 38→64，字形放大到 433×464（标准母版 387×424）。`icon.icns` 的 16/32/64 档与 `icon.ico` 的 16/24/32/48/64 档改用小尺寸母版，128 及以上仍用标准母版。
- **分层图标**：新增 `src-tauri/icons/icon.icon/`（`icon.json` + `Assets/art-light.png`、`art-dark.png`、`mono.png`，均 1024×1024 RGBA）与源文件 `src-tauri/icons/layers/*.svg`。图层满铺方角、无圆角无阴影，字形按 `1024 / 824` 放大；实测字形高 528px（占画布 51.6%）、中心 (511.5, 511.5)、四边无像素。外观为浅色白底黑 F、深色 `#35363B` 底白 F、着色用 `mono.png`；`specular`、`translucency`、`shadow` 全关，保持扁平。
- **生成流程**：新增 `scripts/make-app-icons.mjs` 与 `npm run icon:app`，用 `tauri icon -p` 光栅化两个母版、`iconutil` 组装 icns，并写出 ico 与分层图层。`bundle.icon` 增加 `icons/icon.icon`。
- **实测结果**：64px 断口 2→4px、32px 断口 1→2px，128px 及以上不变（38 / 19 / 9 / 5）。`icon.icns` 77,256→133,845 B（16px 档为 iconutil 的无损 ARGB），`icon.ico` 12,313→10,812 B（16/24/32/48/64/256 六档、32bpp）。
- **已通过**：`actool` 单独编译分层包成功（`Assets.car` 1,070,440 B，assetutil 显示 Aqua / DarkAqua / Tintable 三类外观）。调试打包 `npx tauri build --debug --bundles app` 成功，`src-tauri/target/debug/bundle/macos/Flickdash.app` 内 `Contents/Resources/Assets.car` 1,070,440 B、`CFBundleIconName=Icon`、`CFBundleIconFile=icon.icns`（133,845 B，仍是全分辨率而非 actool 的 256px 兜底）。
- **已通过（深色与着色外观）**：临时用 `lsregister` 注册调试包，再用 Swift 调 `NSWorkspace` 渲染系统图标。默认样式为均匀 `#F8F8F8` 底黑 F；深色样式为 `#343539` 底白 F；色调样式为近黑底加系统强调色 F（来自 `mono.png`）。三种样式的砖框（412/512）、圆角曲线与系统阴影完全一致，与系统计算器逐点相差 1–2px；字形占砖 11.6%，与扁平版 11.4% 持平，说明按 `1024 / 824` 放大字形的换算正确。背景是均匀色而非 `icon.icns` 的 255→233 渐变，确认系统走的是分层图标。样式已恢复为「默认」，调试包已从 LaunchServices 注销。
- **待验和下一步**：Release 包与 DMG 卷标图标、Windows CI 在 `bundle.icon` 多出 `.icon` 条目后是否受影响、「透明」样式（未提供 clear 变体，由系统推导）均未实测。**Release 打包必须带 `DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`**：当前 `xcode-select` 指向 CommandLineTools，actool 找不到时 Tauri 只记一条日志就退回纯 icns，不会报错。提交前门禁：`npm run lint`、`check:css`（346/350）、串行全量 `node --test --test-concurrency=1`（423/423，`fileSearch` 万条 p95 1.76 ms）、`typecheck`、`check:ipc`（155/155）、`check:i18n`（1726 键）、`check:contrast`、`npm run build`、`cargo test`（122 项）、`cargo clippy -- -D warnings` 全部通过。默认并发的 `npm test` 下 `fileSearch` 万条性能用例会因并发抢占假红（22.58 / 29.93 ms，预算 20 ms），单独复测 2.17–4.34 ms，未改规模与预算。未提交或推送。

### 2026-12-26 · 文件搜索、书签、标签页与 Emoji 统一接入共享虚拟列表

- **本轮改动**：共享 Hook `src/hooks/useVirtualRows.ts` 新增可选 `initialHeight`（用于首帧与 SSR 初始视口估算）并补充 `rows[index]` 空值保护。独立文件搜索（`src/components/FileSearch.tsx`）、书签（`src/components/BookmarksView.tsx`）、浏览器标签页（`src/components/BrowserTabsView.tsx`）和 Emoji 选择器（`src/components/EmojiPickerView.tsx`）全部接入 `useVirtualRows`（`@tanstack/react-virtual`），移除 `EmojiPickerView` 自研的 `buildVirtualLayout` / `findFirstVisibleIndex` / 手动 `scroll` 与 `ResizeObserver` 引擎。`src/hooks/useLauncher.ts` 在子视图方向键移动及 Emoji 网格上下左右导航时递增 `navigation` 计数，确保键盘跟随滚动且不干扰普通鼠标滚动。
- **数据上限放开**：独立 `file_search`（`home` 为 `None`）非空查询改为返回全部索引匹配，空词保留 50 条最近文件；`bookmarks_search` 与 `browser_tabs_search` 在 `limit` 缺省时返回全部匹配条目，`src/ipc.ts` 与 `src/hooks/useLauncher.ts` 移除前端硬传的 `50` / `100` 上限。保留 `tools::search_rows` 原有 50 条语义供自检与历史调用方使用。
- **测试与回归**：更新 `bookmarksView.test.mjs`、`fileSearch.test.mjs`、`subviewFlow.test.mjs` 的自定义加载器接入真实 `useVirtualRows`；新增 `src/__tests__/virtualLists.test.mjs` 校验 4 个视图的长列表分片挂载（非全量渲染）与屏外选中项保留（含完整 Emoji 词表末尾项）。
- **已通过**：macOS 本机 `npm run check:all`（`eslint` 0 警告、`check:css` 346/350 行、`npm test` 415/415、`typecheck`、`check:ipc`、`check:i18n` 1,669 键、`check:contrast`）、`npm run build`（`FileSearch` 7.93 kB / `EmojiPickerView` 3.55 kB / `BrowserTabsView` 2.56 kB / `BookmarksView` 1.94 kB，构建耗时 368 ms）、`cargo test --manifest-path src-tauri/Cargo.toml`（112 项）、`cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings`。
- **待验和下一步**：macOS WKWebView 与 Windows WebView2 深浅色下的 4 个视图真机滚动帧率、内存与长列表键盘跨屏定位仍待实测（本次仅完成 SSR/单元与构建校验）。后续按实测表现和上限调整情况再评估剪贴板历史、进程列表和商店是否接入 `useVirtualRows`。未提交或推送。
- **滚动卡顿与白屏修复（同轮补充）**：排查发现 `useVirtualRows` 存在多项问题——默认 `useFlushSync: true` 会在滚动事件内同步阻塞提交、挂载首帧无条件调用 `virtual.measure()` 清空缓存并强制二次重渲染、`resetKey` 未变化且已在顶部时仍调 `scrollToOffset(0)`、默认 `overscan: 5`（约 210–240 px）在快速拖动滑块时容易跳出已挂载区；同时 `BookmarksView` / `BrowserTabsView` / `FileSearch` 给固定高度行挂了 `ref={measure}` 且估算高度偏差（`42` vs 实际 `38 px`），`EmojiPickerView` 网格按钮带 `transition-colors` 且缺少 `[contain:layout_style]` 与 `translate3d`。已统一改为 `useFlushSync: false`、`useAnimationFrameWithResizeObserver: true`、默认 `overscan = 12`（Emoji `10`）、跳过首帧冗余 `measure()`、以 `retainKey` 稳定 `rangeExtractor`、移除固定行 `ref={measure}` 并修正高度估算，容器加 `[contain:layout_style]` 且改用 `translate3d`。`npm run check:all`（415/415、0 警告）与 `npm run build`（323 ms）已通过，待你在 Dev 模式真机复测拖动与首进体感。

### 2026-12-26 · 首页搜索栏去掉计数和分类筛选

- 首页空词、输入中和快捷链接参数态均不显示结果计数或「全部」下拉，不接管 ⌘P / Ctrl+P。移除前端首页分类状态与对应词条。保留完整混合结果、读屏位置与总数、⌘K 操作和各子页筛选。选中文件后可从操作面板展开当前查询的所有匹配文件，保留其他结果和选中 ID，换词恢复 8 条预览。更新规划、交互和长列表规范。
- **已通过**。macOS 本机 `npm run check:all`（411 项、双语 1,669 键）、`npm run build`（独立输出目录）、`cargo test`（112 项）、`cargo clippy -- -D warnings`、`git diff --check`。新增首页无筛选断言在改动前失败、改动后通过。首次全量检查的万条文件搜索性能用例 P95 32.15 ms 超过 20 ms，单项复测通过，全量重跑 15.47 ms，阈值与规模未改。
- **界面回归**。按下条记录的方法运行 scripts/home-browser.mjs。Chromium 深浅色合成 188 条结果和 Query 参数框，验证主搜索栏无计数和筛选、两平台按键未被拦截、操作面板不切换至筛选、文件子页 K/P 双向切换正常。另测第 51 条、末项、跨屏拖拽、旧请求、重新显示、混合结果中第 81 条链接与展开后第 100 个文件的四入口派发。macOS 独立 WKWebView 深浅色使用合成数据，万条末项按 ⌘P 后筛选按钮和选项均为零，仍选中第 10,000 条，滚动偏移保持 389,607 px。
- **生产前端复测**。同下条基线，JS 1,283,480 → 1,281,609 B（−1,871），gzip 405,858 → 405,439 B（−419）。50 / 1,000 / 10,000 条各测 100 次，输入至可见 P50/P95 依次为 33.3/33.5、33.3/33.5、33.3/34.2 ms（上轮 P95 34、34.1、34.1）。三档首次/峰值仍挂载 17/24 行，首次及首尾往返 10 轮后 DOM 均由 174 降至 160，JS 堆分别 5,403→6,637、5,987→7,517、10,797→15,649 KiB，图标请求均 17→33。每档 3 × 10 秒滚动，每轮 601 帧，帧间隔 P95 16.7–16.8 ms，未采到超 33.3 ms 帧、空白或跳动。
- **模拟时延**。万条页面首次 ready 单次 134.9 ms，模拟唤醒 100 次 P50/P95 0.2/0.4 ms。Rust Release 与浏览器串联，三档各 100 次，空词 P50/P95 50/50.3、50/50.6、66.7/83.3 ms，宽匹配 50/50.3、50/50.8、83.3/84.2 ms。Rust 排名与返回结构未改，单独匹配与字节数沿用下条测量。
- **待验和下一步**。完整 macOS Tauri、Windows 构建与 WebView2、原生热键和输入法仍待真机复核。未打包、提交或推送。

### 2026-12-26 · 首页完整搜索、⌘P 分类和共享虚拟列表

**本轮范围**。首页空词与有词查询都能到达全部启用且可见的匹配命令。未启用命令、分类之外的项不参与排名。没有给结果、键盘序列或 DOM 挂载量另设固定总上限。其他页面暂不迁移，Emoji 保留原网格。

- 旧链路在 Rust 排序后取 50 条，再过滤禁用应用、补收藏，React 逐条渲染，键盘依赖已挂载行，图标按行观察。新链路在核心索引按 ID 去重，缓存 ID 位置与折叠标题，先过滤、借用命令评分、同分同名以 ID 决胜。ASCII 快径和分配前的未命中检查减少模糊匹配开销。独立调用方仍可指定预算。
- 首页异步返回完整轻量快照，仅携带显示字段、匹配位置和必要标志。省去使用次数、为假的标志、图标与详情。空词按用户顺序排收藏，最多 6 条智能建议后接完整余项。⌘P / Ctrl+P 提供全部、应用、文件、快捷链接、文本片段、内置命令、插件命令七个范围。切换保留词并回首项，关闭重开回全部。混合文件独立预览 8 条，支持查看全部匹配文件。纯文件范围对非空查询返回完整索引匹配或直接路径结果，空词不扫盘。文件子页原查询预算不变。
- 搜索词、范围、索引版本、请求序号与窗口代次隔离迟到请求。文件与片段异步合并，按 ID 维持选择，失效后不顺延。面板动作按 ID 高亮，过滤掉的快捷键失效，⌘K 与 ⌘P 互斥。文件四入口改为直接打开，⌘K 保留按路径进入文件搜索子页的次动作，并与子页共用预览、定位及复制路径。
- 先登记 [TanStack Virtual 依赖](THIRD_PARTY.md)再锁定 React 适配器 3.15.4、核心 3.22.2（MIT）。[共享 Hook](../src/hooks/useVirtualRows.ts) 复用外层 .body、全局滑块、14 px 右槽、底部渐隐和悬浮底栏。上下各缓冲 5 行，额外保留活动行及拖拽源、目标。普通行 38 px，间距 1 px，标题、计算器和历史动态测量，响应尺寸及语言变化。[首页映射](../src/launcher/home.ts) 分开逻辑序号与标题，提供可访问位置与总数。方向键、翻页及空词 Home / End 主动定位，普通滚动不回拉。分类内拖动只改可见收藏槽。
- 图标按近视口停留时间调度，跳过快速甩过的行，撤销已离屏队列。应用图标并发 4、正负缓存合计 256、按帧刷新并沿用索引失效机制。站点图标延迟加载，限制前后端内存缓存。未新增样式表或第二套滚动条。

#### Rust 搜索与返回量

macOS 27.3 / Apple M1 Pro arm64，Rust Release 核心示例，固定排列 (i × 7919 + 42) mod N，每十条一条含中文，均有别名。每格预热 10 次、采样 100 次，计时为 P50/P95 毫秒。旧版测原索引匹配排序及截断，按旧字段模拟 JSON（重排时建议标志按 false 估算）。新版含完整结果组装，单列 serde_json 编码。字节为最后一次 JSON 正文，不含 Tauri 封装和额外文件流量。未使用个人索引。

| 规模 | 场景 | 旧搜索 | 新搜索 | 行数 旧→新 | JSON B 旧→新 | 新编码 |
|---:|---|---:|---:|---:|---:|---:|
| 50 | 空词 | 0.027/0.034 | 0.015/0.019 | 50→50 | 6871→4471 | 0.031/0.039 |
| 50 | 宽匹配 | 0.077/0.085 | 0.043/0.092 | 50→50 | 7221→4821 | 0.015/0.031 |
| 50 | 中文 | 0.034/0.037 | 0.017/0.018 | 5→5 | 730→490 | 0.003/0.003 |
| 50 | 别名 | 0.069/0.072 | 0.061/0.073 | 50→50 | 6871→4471 | 0.020/0.023 |
| 50 | 无结果 | 0.030/0.031 | 0.011/0.011 | 0→0 | 2→2 | 0.000/0.000 |
| 50 | 重排 | 0.024/0.030 | 0.010/0.012 | 50→50 | 6932→4573 | 0.019/0.021 |
| 1000 | 空词 | 0.821/0.928 | 0.184/0.221 | 50→1000 | 6842→90491 | 0.257/0.318 |
| 1000 | 宽匹配 | 1.757/1.863 | 0.880/0.955 | 50→1000 | 7192→97491 | 0.293/0.327 |
| 1000 | 中文 | 0.726/0.810 | 0.186/0.216 | 50→100 | 7340→9890 | 0.028/0.031 |
| 1000 | 别名 | 1.705/1.843 | 0.792/0.857 | 50→1000 | 6842→90491 | 0.246/0.260 |
| 1000 | 无结果 | 0.596/0.648 | 0.137/0.144 | 0→0 | 2→2 | 0.000/0.000 |
| 1000 | 重排 | 0.855/0.956 | 0.204/0.244 | 50→1000 | 6986→90593 | 0.248/0.265 |
| 10000 | 空词 | 11.023/11.570 | 2.379/2.965 | 50→10000 | 6842→914891 | 2.458/2.543 |
| 10000 | 宽匹配 | 20.472/21.013 | 9.539/10.429 | 50→10000 | 7192→984891 | 2.925/3.171 |
| 10000 | 中文 | 7.836/8.167 | 1.905/2.052 | 50→1000 | 7340→99890 | 0.271/0.291 |
| 10000 | 别名 | 19.909/20.433 | 8.924/12.335 | 50→10000 | 6842→914891 | 2.481/3.179 |
| 10000 | 无结果 | 6.026/6.378 | 1.470/2.330 | 0→0 | 2→2 | 0.000/0.000 |
| 10000 | 重排 | 11.416/11.846 | 3.021/4.319 | 50→10000 | 7037→914993 | 2.537/3.371 |

**搜索达标**。中间版万条别名曾到 22.741 ms、宽匹配到 20.539 ms。针对重复字符分配、排序中反复转小写调整后，最终六类 P95 最大值 12.335 ms，均低于 20 ms。宽匹配 50 行正文缩小约 33%，万条全量则要 984,891 B，较旧截断版明显增加。当前选择一次传完整轻量集，仍有随结果数线性增长的编码、传输和常驻数据成本。

#### 前端对照与滚动

Node 24.14.1，Vite 生产构建，Chromium 161.0.8219.4 无头模式，720×500、60 Hz。用模拟 Tauri 给旧版逐行列表和新版虚拟列表注入相同完整数据，旧版 1,000 / 10,000 行仅用于隔离渲染成本，旧产品搜索实际只取 50 条。首屏后交替输入宽词和空词，10 次预热、100 次计时，等待解码、双帧和目标文字。解码统计取本轮全部解析样本。延迟均为 P50/P95 毫秒。随后首尾往返 10 轮，再连续全程往返滚动 3 × 10 秒。

| 规模 | 挂载行 首次/峰值 旧→新 | 解码 旧→新 | 输入到可见 旧→新 | 每轮帧间隔 P95 旧→新 | 每轮 >33.3 ms 帧数 旧→新 |
|---:|---|---|---|---|---|
| 50 | 50/50→17/24 | 0/0.1→0/0.1 | 33.3/34→33.3/34 | 16.7/16.7/16.8→16.8/16.8/16.7 | 0/0/0→0/0/0 |
| 1000 | 1000/1000→17/24 | 0.1/0.2→0.1/0.2 | 33.3/33.5→33.3/34.1 | 16.8/16.7/16.8→16.8/16.7/16.8 | 1/0/0→0/0/0 |
| 10000 | 10000/10000→17/24 | 1.2/1.4→1.2/1.4 | 229/256.6→33.3/34.1 | 116.7/100/83.3→16.7/16.7/16.7 | 91/68/28→0/0/0 |

旧版三档各轮帧数依次为 601/601/601、593/601/601、162/283/476。新版每轮均 601 帧，接近 60 FPS。两版各轮采样均为 0 空白、0 跳动（视口内固定点附近命中检查、滚动偏移误差 >2 px 计跳动），不能排除采样点之外的视觉问题。

每格为整页 DOM 元素数 / 强制 GC 后 JS 堆 KiB（含测试夹具）/ 累计模拟图标请求数。未测进程 RSS、原生图像解码或真实网络。

| 规模 | 首次 旧→新 | 输入及首尾 10 轮后 旧→新 | 三轮滚动后 旧→新 |
|---:|---|---|---|
| 50 | 309/5388/15→174/5493/17 | 309/6270/29→174/6792/33 | 309/6445/50→174/7124/50 |
| 1000 | 5059/10989/15→174/6077/17 | 5059/11923/29→174/7670/33 | 5059/12376/1000→174/8056/33 |
| 10000 | 50059/61359/15→174/10893/17 | 50059/64522/29→174/15806/33 | 50059/65089/1505→198/16267/33 |

千条快速滚动中间版累计 5,884 次图标请求。加入 32 ms 停留判定并淘汰过期队列后同条件降至 33 次。慢滚与停留仍会载入新图标。小列表存在虚拟引擎固定开销，万条 JS 堆在首尾往返后仍比首次高约 4.8 MiB。未观察到 DOM 随列表规模持续扩张，长期堆趋势需另外跟踪。

**前端包体**。按 assets 内全部 JS 分块逐个 gzip 后求和。原始 1,229,690→1,283,480 B（+53,790 B），gzip 389,811→405,858 B（+16,047 B）。含本轮全部功能。未构建安装包，主包大小、首次下载、安装占用、Node 与插件增量待发版验收。

#### 端到端模拟与原生边界

- 单独用万条全量数据只往返首尾，不交替输入。0、10、20、30、40、50 轮的 DOM 均 174 个，JS 堆依次 10,881、11,211、11,342、11,361、11,369、11,393 KiB。图标请求从首次 17 次增至 33 次，后 40 轮无新增。第 20 到 50 轮堆仍增长 51 KiB，短测未见按每轮加载量累积。
- 串联真实 Rust Release 匹配与编码、标准输入输出、Playwright 桥、JSON 解析、React 和双帧确认。空词、宽匹配分别预热 10 次再各测 100 次。按规模 50 / 1,000 / 10,000，空词 P50/P95 为 50/50.9、50/50.2、66.7/83.3 ms，宽匹配为 49.9/50.9、50/50.1、83.3/83.4 ms。包含跨进程测试桥与等待帧，不能当作原生 Tauri IPC 时延；20 ms 目标仅适用于本地匹配与排名。
- Chromium 万条模拟唤醒。旧、新各 100 次隐藏后重新显示，主动失焦再从 shown 计到输入框报告 ready，P50/P95 为 0.2/0.3→0.3/0.5 ms。页面首次导航至 ready 单次 77.2→74.6 ms，旧版另一次冷页 219.2 ms，冷页波动大。未计操作系统启动、热键注册、窗口显示及真实焦点切换，不能判定原生热唤醒 P95 ≤50 ms。
- macOS **独立 WKWebView 已测**。非持久、隐藏且不激活的 720×500 容器，生产前端、合成 IPC。分别确认浅色与深色，万条视口高 446、总高 390,053 px，End 至逻辑序号 10,000、偏移 389,607 px、挂载 16 行。⌘P 显示 7 个范围，选应用后首项、偏移 0。未启动会读取本机应用索引的完整桌面程序，未触发系统热键或真实文件动作。

#### 回归、门禁与复测

- **已通过**。macOS 本机在 src-tauri 运行 cargo test（112 项）、cargo clippy -- -D warnings、cargo test --workspace --offline（796 项，含前述 112 项）、cargo clippy --workspace --all-targets --offline -- -D warnings。前端 npm run check:all（零 lint 警告、CSS 346/350、411 项通过、类型检查、IPC 146/146、双语 1,678 键、对比度），npm run build 指向全新独立产物目录，git diff --check 通过。未打包、提交或推送。
- **已修复或复测通过**。新增完整性用例在旧接口上先失败。工作区示例的 Clippy 取模警告已修复。首次前端检查与旧版万行渲染并跑时，原文件搜索性能用例 P95 为 30.12 ms，单独复测 2.53 ms，最终完整检查 18.31 ms。未改规模、阈值或跳过测试。
- **自动回归**。Rust 覆盖第 51 条、末项、100 个同名链接后按类别找到应用、禁用应用、稳定排序、收藏及建议去重、计算器范围和 120 个文件的独立预算。Chromium 真实滚动容器测浅色三档、深色万条，复核活动行与总数、底栏及全局滑块末端、普通滚动不回拉、跨分组导航、拖拽源跨屏保留及落点、卡片变高、旧响应、索引重排保留 ID、目标消失、零结果、重开复位、键盘互斥、外部点击、焦点恢复及隐藏动作热键。链接和第 100 个文件分别校验回车、行点击、底栏、操作首项的实际调用参数和次数，含重复回车拦截。浏览器均使用合成事件与模拟系统调用。
- **复测方法**。在 src-tauri 运行 `cargo run -p flickdash-core --release --example home_bench`。仓库根目录用 `npm run build -- --outDir src-tauri/target/home-bench/<新目录>`，再运行 `node scripts/home-browser.mjs <构建目录> check`。同一脚本的 after、pipeline、wake、memory 模式分别测完整渲染及滚动、Rust 串联、模拟唤醒和单独首尾往返。before 与 wake-before 需指向旧版独立产物。使用现成 Playwright，可用 PLAYWRIGHT_MODULE 指定模块入口、CHROME_BIN 指定 Chromium。测试日志留在忽略目录，未带入个人数据。
- **待验和下一步**。macOS 完整 Tauri 与 Windows WebView2 的深浅色真机、Windows 构建及原生回归、两端冷启动和 100 次真实热键唤醒、120 Hz、输入法与读屏、真实拖放和多屏缩放、原生 IPC 及进程内存均待验。优先复核万条传输与大文件索引宽匹配。若原生传输成为瓶颈，评估同一快照的连续分页并保留全量导航。后续按页评估文件搜索、剪贴板、浏览器标签和书签。安装包目标 ≤15 MB 留待发版流程。

### 2026-12-26 · 主页完整搜索与长列表规范（文档）

- 新增[强约定](design/LARGE_LISTS.md)和[执行提示词](design/LARGE_LISTS_PROMPT.md)，接入 AGENTS.md、规划、动作方案及交互验收清单。取消主页命令固定总量上限列为实施要求，区分建议数量、文件预览和渲染缓冲。
- **已核对**：Emoji 自研虚拟网格，主页逐项渲染。当前前端清单和锁文件没有 TanStack Virtual。候选 React 适配器 3.15.4，核心 3.22.2，安装时复核。文档链接及差异检查通过。
- **待验**：未安装依赖或修改运行代码，未执行构建和性能测试。下一步按提示词先建立合成基线，再实施首页并分别验收 macOS 和 Windows。

### 2026-12-26 · 按对象设计操作与按页面筛选（规划）

- 新增[动作与筛选方案](design/CONTEXT_ACTIONS.md)，覆盖主页、15 个子视图、插件和设置。区分窗口布局预设与未来的真实窗口搜索。
- **已核对**：现有动作来源、分组、面板键位、筛选入口、搜索截断及文档本地链接。仅修改文档，未改变运行行为。
- **待验**：方案尚未实施，macOS 和 Windows 构建、回归与深浅色原生实测均未运行。下一步先修复隐藏动作快捷键与动态选择，再打通主页应用、文件和快捷链接。

### 2026-12-26 · Browser 浏览器桥接、标签页搜索与设置页落地

- **Rust 桥接层**：新增共享协议 crate `src-tauri/crates/browser-bridge/`（Native Messaging 长度前缀帧编解码、消息协议、域名屏蔽规则、描述符读写与随机令牌）；新增 Native Messaging 代理二进制 `src-tauri/src/bin/flickdash-host.rs`；新增应用侧回环桥接服务 `src-tauri/src/browser_bridge.rs` 与 10 个 Tauri IPC 命令（`browser_status`、`browser_tabs_search`、`browser_tab_activate`、`browser_tab_close`、`browser_host_install`、`browser_host_uninstall`、`browser_forget`、`browser_allow`、`browser_set_nickname`、`browser_set_blocked_sites`）。标签页数据仅驻留内存，不写入历史或日志。
- **平台与扩展**：扩展 `src-tauri/crates/platform/src/browser_host.rs`（固定 Chromium 扩展 ID `pjabegefgdeklkjdmikjhlickmgajfeg`、安装检测、清单安装/卸载、已安装扩展配置文件扫描）；更新 `browser-extension/manifest.json` 固定公钥与 `browser-extension/background.js`（握手 `hello`、请求/响应封装、断开重连及聚焦标签页自动连接）。
- **前端与设置**：新增 `src/components/BrowserTabsView.tsx` 与 `src/components/settings/BrowserSettingsPage.tsx`（含扩展连接状态灯、已配对浏览器、本机浏览器桥接清单安装/卸载、昵称、忽略/重新允许、屏蔽网站管理及 `builtin:browser` / `builtin:install-browser-extension` 命令入口）；更新 `src/launcher/subviews.ts`、`src/hooks/useLauncher.ts`、`src/App.tsx`、`src/actions/registry.ts`、`src/components/SettingsView.tsx`、`src/components/settings/ShortcutsOverviewPage.tsx`、`src/components/icons/Artwork.tsx`、`src/ipc.ts` 与双语词典 `src/locales/zh-CN.json`、`src/locales/en-US.json`。
- **已通过**：本机前端 `npm run check:all`（含 404/404 单测、`typecheck`、`check:ipc` 145/145、`check:i18n` 1666 键、`check:contrast` WCAG AA）与 `npm run build`（352ms）；Rust `cargo test -p flickdash-browser-bridge`（19/19）、`cargo test --lib browser_`（9/9）、`cargo clippy -p flickdash-browser-bridge -- -D warnings`、`cargo clippy -p flickdash --bin flickdash-host -- -D warnings`。
- **待验**：macOS 原生 WebView 与真实 Chrome/Edge/Brave/Arc/Vivaldi/Firefox 扩展联调、Windows 构建与实机 Native Messaging 路径验证。未打包、未提交推送。

### 2026-12-26 · 交互系统 P0/P1/P2 统一与回归测试

- **P0 修复**：
  - 剪贴板：`clipTypeFilter` 收敛至 `useLauncher.ts`，`clipList` 与 `clipListRef` 统一按 `clipRows(clips, query, clipTypeFilter)` 筛选。筛选后 `Enter`、行点击、底栏、`Mod+K` 首项、置顶（`Mod+Shift+P`）、移除（`Mod+Backspace`）均作用于同一可见目标；空结果不触碰隐藏项。修复 `ClipboardHistory.tsx` 中 `activeRow === null` 时 `clear-unpinned` / `clear-all` 无法触发的问题，并改为按平台显示键帽。
  - 浮层与键位：`src/App.tsx` 将 8 个独立布尔状态（6 个 `*FilterOpen`、`rootActionsOpen`、`rootMenuOpen`）合并为单一互斥状态 `overlay: "none" | "actions" | "filter" | "menu"`，通过 `nextOverlayState` 原子切换 `K ↔ P`，弹窗（`confirmRequest` / `localConfirm` / `quicklinkDialog`）打开时自动关闭浮层并拦截 `K`/`P`/`Y`。`ActionPanel.tsx` 与 `FilterDropdown.tsx` 支持 `onSwitchToFilter` / `onSwitchToActions` 与 `skipRestoreFocus`，避免原子切换时焦点回跳。
  - 精确修饰键与 IME：`src/interaction/contract.ts` 从 `SUBVIEWS` 派生 `VIEW_IDS` 与 `ViewId`，为 `isActionShortcut`、`isFilterShortcut`、`isPinShortcut`、`isRemoveShortcut`、`isPreviewShortcut`、`isModEnterShortcut`、`isCopyPathShortcut`、`isSettingsShortcut`、`isFindShortcut` 补齐精确修饰键、`keyCode !== 229`、`isComposing`、`repeat` 防护。`src/launcher/keyboard.ts` 防止 `Mod+Enter` 或连按 `Enter` 被误判为普通执行。
  - 窗口布局：`useLauncher.ts` 中 `applyLayoutCommand` 默认 `dryRun: true`（`previewLayoutCommand` 强制只模拟，禁用态不派发），单独提供明确命名的 `applyLayoutRealCommand`（`dryRun: false`）。`src/actions/registry.ts` 新增 `window-layout` 上下文，补齐模拟预览、应用到当前窗口、复制预设 ID、设置入口。
  - 文件搜索与危险操作：统一 `files` 四入口（`Enter`、行点击、底栏、`Mod+K` 首项）为 `openFileAt`（`fileOpen`），`Footer.tsx` 修正为 `files.action.open`；补齐 `Mod+Enter`（定位）、`Mod+Shift+C`（复制路径）、`Mod+Y`（快速预览）。`uninstall`、`process-force-kill`、`note.delete` 均置入 `destructive` 分组并经 `confirm` 二次确认。
- **P1 统一**：
  - `notes` 动作从 `App.tsx` 内联迁移至 `src/actions/registry.ts`；`PluginView.tsx` 与 `SettingsView.tsx` 复用 `isActionShortcut`、`isSettingsShortcut`、`isFindShortcut`、`isShortcutComposing`，并在设置页接通 `K ↔ P` 原子切换。
  - 保留 `clipboard`、`files`、`packages`、`emoji`、`apple-shortcuts`、`store`、`settings` 既有筛选，补齐 `notes`（全部/已置顶/每日/普通）、`window-layout`（分组）、`bookmarks`（浏览器，有数据时显示）；无可靠维度的页面不显示也不拦截 `Mod+P`。
  - 同步补充 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 共 21 个新键。
- **逐页核对表**：
  - `root`：主动作打开/运行/展开/复制 · `Mod+K` 有 · `Mod+P` 无 · 已测：单测
  - `clipboard`：主动作恢复/粘贴 · `Mod+K` 有 · `Mod+P` 类型筛选 · 已测：单测 + 回归
  - `files`：主动作打开文件 · `Mod+K` 有 · `Mod+P` 文件类型 · 已测：单测 + 回归
  - `snippets`：主动作展开 · `Mod+K` 有 · `Mod+P` 无 · 已测：单测
  - `notes`：主动作打开 · `Mod+K` 有 · `Mod+P` 置顶/每日/普通 · 已测：单测 + 回归
  - `window-layout`：主动作模拟预览（`dryRun: true`） · `Mod+K` 有 · `Mod+P` 分组 · 已测：单测 + 回归
  - `bookmarks`：主动作打开 URL · `Mod+K` 有 · `Mod+P` 浏览器（按需） · 已测：单测 + 回归
  - `emoji`：主动作复制/粘贴 · `Mod+K` 有 · `Mod+P` 分类搜索 · 已测：单测
  - `apple-shortcuts`：主动作运行 · `Mod+K` 有 · `Mod+P` 文件夹 · 已测：单测
  - `powertoys`：主动作页内操作 · `Mod+K` 刷新/设置 · `Mod+P` 无 · 已测：单测
  - `processes` / `monitor`：主动作结束进程，强退需确认 · `Mod+K` 有 · `Mod+P` 无 · 已测：单测 + 回归
  - `uninstall`：卸载需确认 · `Mod+K` 有 · `Mod+P` 无 · 已测：单测 + 回归
  - `packages`：主动作升级 · `Mod+K` 有 · `Mod+P` 提供商/重复 · 已测：单测
  - `store`：主动作安装/详情 · `Mod+K` 有 · `Mod+P` 分类 · 已测：单测
  - `plugin`：主动作由插件决定 · `Mod+K` 快照面板 · `Mod+P` 无 · 已测：单测
  - `settings`：工具栏 + `Mod+F` 搜索 · `Mod+K` 有 · `Mod+P` 应用/快捷键页筛选 · 已测：单测
- **门禁与测试结果**：
  - 前端 `npm run lint`（`eslint src --max-warnings=0`）：已通过
  - 前端 `npm run check:css`：已通过（`src/styles.css` `346/350` 行）
  - 前端 `npm test`：已通过（`404/404`，含新增 `src/__tests__/interactionSystem.test.mjs` 7 项回归）
  - 前端 `npm run typecheck`：已通过
  - 前端 `npm run check:ipc`：已通过（`135/135` 命令）
  - 前端 `npm run check:i18n`：已通过（`2` 语言、`1612` 键对齐）
  - 前端 `npm run check:contrast`：已通过（`550` graded、`270` Tailwind、`980` presets、`70` tokens、`77/77` D4）
  - 前端 `npm run build`：已通过（`344ms`）
  - Rust `cargo test --workspace`：已通过（`flickdash` 111、`flickdash-browser-bridge` 19、`flickdash-core` 438、`oauth_offline_fixture` 5、`flickdash-geom` 10、`flickdash-packages` 10、`flickdash-platform` 192，共 785 项 0 失败）
  - Rust `cargo clippy --workspace --all-targets -- -D warnings`：失败（仅在未触动的既有未提交文件 `src-tauri/src/browser_bridge.rs` 第 176/204 行报 `unused_mut` 与 `clippy::while_let_loop`）
- **待验项**：
  - macOS 原生 Dev 窗口（Ghostty `npm run app:dev`）下目视与真机快捷键手感验收（`K ↔ P` 切换焦点、中文 IME 组合、文件打开/预览/定位、浅/深主题）。
  - Windows 构建与 Ctrl 键帽/快捷键实机验收。
  - 既有 `src-tauri/src/browser_bridge.rs` clippy 告警留待对应任务处理。

### 2026-12-26 · 品牌图标还原为简约版

- 撤销曲面渲染版本，`Artwork` 内的 `brandMark` 回到最初的白底黑 F：单层明度渐变底板、一条极淡描边、三个矩形拼出的前倾 F 和断开的短横。浅色黑 F 白底，深色白 F 深灰底。32px 及以下仍把 F 放大 10%。立体渲染的素材与脚本移到 `docs/design/mockups/relief/` 作为存档，不再进入构建。
- 主搜索 28px、设置侧栏「关于」22px、关于页 84px 规则不变，只有主搜索框传入 `brandPlacement="search"`。新增测试比对 `Artwork` 与 `src/assets/flickdash-mark.svg` 的字形，确认两者一致且不含位图、滤镜和投影。
- 已通过本机前端 `npm run check:all`（396/396）、`npm run build`（独立输出目录）和 `git diff --check`。Chromium 2× 合成数据检查浅色、深色与来回切换，搜索文字起点始终为 51px，输入内容与焦点不变；设置窗口两处标志均为白底黑 F。
- 未改 Dock、安装资源、引导页及 Rust，未打包。macOS 原生 WebView 与 Windows 构建及实机显示待验。

### 2026-12-26 · 品牌图标立体渲染与小尺寸校准

- `scripts/render-brand.mjs` 离线计算底板和 F 的曲面光照、反射与投影，输出白瓷、石墨各两种尺寸至 `public/brand/`，共 201045 字节。由 `Artwork` 统一选择，32px 及以下单独放大字形、收短阴影。仅主搜索跟随主题。[尺寸与效果](design/APP_ICON.md)
- 本机前端 `npm run check:all`（396/396）、`npm run build`（独立输出目录）及 `git diff --check` 通过。构建输出含 4 张图标。Chromium 2× 合成数据检查手动和跟随系统切换、搜索焦点与文字位置、二级页返回，侧栏和关于大图在深浅模式均为白瓷。
- 未改 Dock、安装资源、引导页及 Rust，未打包。macOS 原生 WebView 和 Windows 构建与实机显示待验，下一步复核非整数缩放下的清晰度。

### 2026-12-26 · 仅主搜索框品牌图标随主题切换

- 调整两套图标的边缘高光、金属反射和 F 的厚度，大图柔化投影。主搜索保留 28px 和主题切换，设置侧栏「关于」22px、关于页 84px 均固定白瓷黑钛。更新 [预览与规则](design/APP_ICON.md) 和 IC8。
- 已通过本机前端 `npm run check:all`（395/395）、`npm run build`（独立输出目录）和 `git diff --check`。Chromium 2× 合成数据验证主搜索手动主题、跟随系统双向切换、焦点、文字位置和返回行为。暖杏切换至石墨后，侧栏和关于页两处图标渐变色值保持一致。
- 未改系统外观设置、引导页、Dock 或安装资源。未打包。macOS 原生 WebView 与 Windows 构建和缩放仍待验，下一步复核原生显示下的细边缘。

### 2026-12-26 · 统一关于图标，放大主搜索标志

- 主搜索、设置侧栏「关于」和关于页复用 `Artwork name="about"`，尺寸分别为 28、22 和 84px，移除侧栏旧 F 的速度线。小尺寸 F 放大 10%，主搜索图标两侧各收回 2px。结果行、引导页与安装资源未变。[暖杏、石墨预览](design/APP_ICON.md)
- 本机前端已通过 `npm run check:all`（395/395）、`npm run build`（独立输出目录）、`git diff --check`。Chromium 2× 合成数据检查主搜索手动与跟随系统切换、返回行为，文字起点改动前后均为 51px。设置预览初次用例因模拟快捷键类型不符失败，改用合成字符串后，从通用切换至深色并返回关于页，侧栏及页内图标均已切换。
- macOS 原生 WebView、Windows 构建与实机缩放仍待验。未改 Rust，未构建安装包。下一步在原生窗口复核不同缩放比例下的短横间距。

### 2026-12-26 · 主搜索框图标跟随外观

- 主搜索框使用 `Artwork.tsx` 的 `FlickdashMark`，24px 槽位，浅色白瓷黑钛、深色石墨亮银。沿用现有主题设置和跟随系统逻辑。保留二级页返回按钮、引导页、关于页与安装图标。[效果对比](design/APP_ICON.md)
- 已通过本机前端 `npm run check:all`（394/394）、`npm run build`（独立输出目录）、`git diff --check`。Chromium 合成数据验证手动主题覆盖相反的系统外观、跟随系统双向切换、输入值与焦点和文字起点不变，以及二级页进入和返回。
- macOS 原生 WebView 与 Windows 构建及实机切换待验。未改 Rust 或打包资源，下一步在原生窗口复核缩放和透明背景效果。

### 2026-12-26 · A 轻拟物落地、窗口布局重绘与应用图标选型

- 主搜索与快捷键总览保留 24px 槽位，内置主体缩至 20px，应用原图保持不变。更新剪贴板、文件、片段、便签系列和共用底板。每日便签显示本地日期。[图标总览](design/ICON_PREVIEW.png)
- 窗口入口换成银灰分栏窗，[22 个预设](design/WINDOW_ICONS.png) 共用横向灰阶示意图，更新 IC6、IC7。保留原命令和交互。
- [应用图标两版候选与替换计划](design/APP_ICON.md) 仅供选型。保留现版安装图标、面板标记与打包资源。
- 已通过本机前端 `npm run check:all`（393/393，含 6 项图标测试）、`npm run build`（独立输出目录）和 `git diff --check`。Chromium 合成数据检查浅深主搜索与窗口列表，实测 9 行均为 24px 槽内 20px 主体，22 个预设均已渲染。模拟跨午夜，日历从 29 更新到 30。两套应用图标已在浅深背景对照 16、24、32、64px。
- 本轮未改 Rust，未构建安装包。macOS 原生 WebView 与 Windows 构建、实际缩放均待验。下一步待品牌选型后统一母版与打包生成路径。

### 2026-12-26 · 主搜索混排图标对比稿（未接入应用）

- 截图校准：24px 槽位内，现版近似最大化和片段主体约 24px，示例应用主体约 20px。两份草稿保留槽位与文字起点，标称可见尺寸约 20px。设置侧栏继续单独评估。
- 设计样张：[A 轻拟物](design/mockups/icon-study-a.svg) 与 [B 实体拟物](design/mockups/icon-study-b.svg) 各 6 枚。日历数字仅作示意。已检查 SVG 结构和 Chromium 混排预览。截图中的应用只作本机对照，未嵌入 SVG。
- 待选方向后再改正式图标，macOS、Windows 运行时均待验。本轮未改产品代码，未重新构建。

### 2026-12-26 · 参考设置侧栏重新调整图标

- **改动**：按用户提供的 Raycast 侧栏参考重绘 Artwork，移除高光内框、蓝灰厚底和投影，系统图形使用中性银灰和炭黑双色，功能图形简化轮廓，分屏改用白色目标区域。设置导航图标调整至 22px。保留系统提供的应用原图和原有交互。更新 [图标总览](design/ICON_PREVIEW.png) 与 UI 验收规范 IC7。
- **已通过**：本机前端 `npm run check:all`（391/391，含 4 项图标回归），`npm run build`（新临时输出目录），`git diff --check`。以合成数据在 Chromium 中检查 2 倍像素密度下的深浅侧栏，以及浅色主搜索和布局预设列表。未使用个人账号或真实应用数据。
- **波动**：首轮文件搜索万行 P95 为 23.32 ms，超过 20 ms。该测试文件单跑 19/19，随后完整门禁通过，未更改阈值。
- **待验与下一步**：macOS 原生窗口及 Windows 构建和实机 DPI 缩放待验。未修改 Rust，未打包。交互 P0 仍按上轮任务单处理。

### 2026-12-26 · 内置图标重绘与交互规范

- **已完成**：在 AGENTS.md 接入 [交互强约束](design/INTERACTION_SYSTEM.md)，明确精确键位、浮层互斥、稳定目标、主动作四入口、返回和预览安全。P0 至 P2 另列 [执行提示词](design/INTERACTION_AGENT_PROMPT.md)，交互逻辑修复留给后续迭代。
- **图标**：Artwork 统一彩色轻拟物功能图标、银灰系统命令与布局示意，按命令 ID 精确映射。主搜索、搜索栏、设置、快捷键总览和布局预设复用。内置操作面板统一使用 ActionIcon 单色线性图标，应用自身图标仍优先。无新增依赖。见 [组件实绘图](design/ICON_PREVIEW.png)。
- **已通过**：macOS 本机前端 `npm run check:all`（391/391，CSS 346/350，IPC 135/135，双语 1593 键，分级对比度校验通过）及 `npm run build`（输出至仓库内全新临时目录，保留原 dist）。新增 4 项回归，覆盖 Rust 注册的 31 个内置命令、22 个分屏预设、重复图标渐变隔离和应用原图优先。Chromium 用合成数据核对浅色主搜索与文件操作、深色系统命令与分屏列表、剪贴板操作，以及图标合集。
- **波动**：一次全量校验中文件搜索 1 万行 P95 达到 20.94 ms，超过 20 ms。单独重跑 19/19，通过后重新运行全量检查及构建通过，未调整阈值。
- **待验**：macOS 原生 WKWebView、Windows 构建与 WebView2 真机图标、缩放及高对比度。未改 Rust、未打包、未提交推送。
- **下一步**：执行提示词中的 P0。剪贴板类型筛选后回车与移除可能命中其他 ID，主面板 K/P 可叠开，文件回车与面板不一致，布局预览曾发出真实应用请求。上述问题在本次图标迭代中未修复。

### 2026-12-26 · macOS Apple 快捷指令与 Windows Microsoft PowerToys 集成

**目标**：按平台边界补齐 macOS 原生 Apple 快捷指令与 Windows Microsoft PowerToys（含 Light Switch 自动深浅色切换与模块开关）集成，并在设置页提供显式开关与未安装安装引导。

- **已完成**
  - **平台适配层（`src-tauri/crates/platform/src/apple_shortcuts.rs`、`src-tauri/crates/platform/src/powertoys.rs`、`src-tauri/crates/platform/src/lib.rs`）**：
    - macOS 通过固定参数直接调用 `/usr/bin/shortcuts`（`list`、`list --folders`、`list --folder-name`、`run`、`view`），带 10s 超时与名称校验，不拼接 Shell 字符串。
    - Windows 检测 `%LOCALAPPDATA%\PowerToys\bin`、`%ProgramFiles%\PowerToys\bin` 及 `PATH` 下的 `PowerToys.Settings.CLI.exe`、`PowerToys.LightSwitch.CLI.exe`、`PowerToys.Awake.exe`，校验模块 ID 与 Light Switch 模式（`Off` / `FixedHours` / `SunsetToSunrise` / `FollowNightLight`）。
  - **设置校验与 Tauri 命令（`src-tauri/crates/core/src/settings.rs`、`src-tauri/src/state.rs`、`src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`、`src/ipc.ts`）**：
    - 新增 `apple_shortcuts.enabled` / `powertoys.enabled` 校验；`platform` 保持零 `serde` 依赖，由 `commands.rs` 输出 camelCase DTO。
    - 按平台条件注册内置命令 `apple-shortcuts`（macOS）与 `powertoys`（Windows），并暴露 10 个 IPC 命令（已通过 `check:ipc` 135/135 校验）。
  - **前端视图、设置页与单一图标真源（`src/components/icons/Artwork.tsx`、`src/components/icons/BuiltinIcons.tsx`、`src/launcher/subviews.ts`、`src/lib/integrationsLogic.ts`、`src/components/AppleShortcutsView.tsx`、`src/components/PowerToysView.tsx`、`src/components/settings/AppleShortcutsSettingsPage.tsx`、`src/components/settings/PowerToysSettingsPage.tsx`、`src/components/SettingsView.tsx`、`src/hooks/useLauncher.ts`、`src/App.tsx`、`src/actions/registry.ts`）**：
    - 在 `Artwork.tsx` 中扩展 `apple-shortcuts` 与 `powertoys` 图标；Apple 快捷指令支持 `⌘P` 文件夹筛选、回车运行及 `⌘K` 打开/复制名称。
    - PowerToys 在 Windows 设置页始终可见（不隐藏）：已安装时可直接启用并控制 Light Switch 与模块开关；未安装时显示安装引导、官方下载入口与「重新检测」按钮。
    - 补齐 `zh-CN` / `en-US` 双语文案与纯逻辑单测（`src/__tests__/integrations.test.mjs`）。
- **验证结果**
  - **已通过**：
    - `cargo test --workspace --offline`：`768/768` 通过（`flickdash` 106、`core` 438、`fuzz_and_chaos` 7、`oauth_offline_fixture` 5、`geom` 10、`packages` 10、`platform` 192）。
    - `cargo clippy --workspace -- -D warnings`：0 警告通过。
    - `npm run lint`：0 警告。
    - `npm run check:css`：`src/styles.css` `346/350` 行。
    - `node --test src/__tests__/integrations.test.mjs`：`4/4` 通过。
    - `npm run typecheck`：0 错误。
    - `npm run check:ipc`：`135/135` 一致。
    - `npm run check:i18n`：`2 locales, 1591 keys aligned, 307 backend keys`。
    - `npm run check:contrast`：全部 graded pair 通过 WCAG AA。
    - `npm run build`：`vite build` `460ms` 通过。
  - **待验（需实机）**：
    - macOS 真机 dev 模式打开「Apple 快捷指令」核对真实列表读取、文件夹筛选、`run` 与 `view`。
    - Windows 真机在未安装与已安装 PowerToys 两种状态下核对设置页开关、安装引导、重新检测、Light Switch 即时切换/模式切换与模块开关。
  - **未纳入本轮改动说明**：`npm run test` 中既有 `src/__tests__/fileSearch.test.mjs` 的 10k 合成行耗时门禁本次跑出 `22.07 ms`（阈值 `20 ms`），属既有性能波动，未修改。

### 2026-12-26 · 扩展商店布局修复、交互并轨与二级页面返回主页强约束入档

**目标**：修复扩展商店进入后布局错乱（失效的旧 `store-*` 类名、重复底栏、原生下拉框、主搜索栏占位符错误与拉取失败文案重复）以及按 `Esc` 直接隐藏/退出软件的问题，并将「所有二级页面通过 `Esc` / 空搜索框 `Backspace` / 左上角 `<` 返回主页」落地为项目强约束与全量单测门禁。

- **定位到的根因**
  - `src/launcher/keyboard.ts` 维护了一份手写的 `SUBVIEW_MODES` 集合并遗漏 `"store"`，导致商店内按 `Esc` 直接落到 `hide-window`；且 `ExtensionStoreView` 内部 `onKeyDown` 也在捕获 `Escape` 时未阻止冒泡。
  - `src/components/ExtensionStoreView.tsx` 仍引用已从 `src/styles.css` 清理掉的 `.store-shell` / `.store-header` / `.store-footer` 等私有类名，并自带原生 `<select>` 与重复 `<footer>`，同时未接入主搜索栏占位符、右上角 `⌘P` 筛选下拉、方向键/回车与 `⌘K` 动作面板；拉取失败时对 `errorMessage(err)` 二次拼接 `store.error.fetchFailed` 产生「拉取失败：拉取扩展索引失败」。
- **已完成**
  - **二级视图返回单一真源与全量防漏（`src/launcher/subviews.ts`、`src/launcher/keyboard.ts`、`src/hooks/useLauncher.ts`、`src/App.tsx`）**：
    - 将 `SUBVIEWS` 与 `isSubview()` 固化为唯一真源；`keyboard.ts` 复用 `isSubview()` 并新增 `resolveEmptyBackspaceAction()`（统一覆盖全部 `SUBVIEWS` 与插件视图 `plugin`）；`useLauncher.ts` 与 `App.tsx` 移除手写模式列表并补齐 `navigateBack()` 供搜索栏左上角 `<` 按钮调用（始终返回上一级/主页，不受 `escapeBehavior` 影响）。
    - `SnippetsView.tsx`、`WindowLayoutView.tsx` 与 `ExtensionStoreView.tsx` 处理 `Escape` 时补齐 `event.stopPropagation?.()`，杜绝双次触发返回。
  - **扩展商店布局与交互并轨（`src/components/ExtensionStoreView.tsx`、`src/lib/storeCategories.ts`、`src/App.tsx`、`src/components/Footer.tsx`、`src/locales/*.json`）**：
    - 清除全部失效的 `store-*` 类名、嵌入态 `<header>`/`<select>` 与重复 `<footer>`，改为纯 Tailwind 单栏全出血通透列表，由外层 `.body` 承担滚动与底部渐隐遮罩；设置页非嵌入态同步重构为统一卡片与控件风格。
    - 接通主搜索栏商店占位符（`launcher.placeholder.store`）、右上角 `⌘P` 分类筛选下拉（`FilterDropdown`）、方向键/回车选中与执行、`⌘K` 动作面板（安装/更新/卸载、复制 ID/链接、重新拉取索引、打开商店设置）以及 `Footer` 主动作文案。
    - 修正拉取失败文案重复，并在无结果失败态展示居中错误提示、引导说明与「重试 / 打开商店设置」按钮，不再叠加「暂无匹配的扩展。」空状态图。
  - **强约束入档与回归单测**：在 `AGENTS.md`、`docs/design/INTERACTION_SYSTEM.md`、`docs/design/UI_PARITY_STANDARD.md`（第 11 节 `N1`–`N4`）写入二级页面返回主页强约束；`src/__tests__/keyboard.test.mjs` 遍历全量 `SUBVIEWS`（含 `"store"`）及 `plugin` 校验 `Esc` 与空搜索框 `Backspace`；`src/__tests__/viewsEmptyAndAutostart.test.mjs` 补齐商店嵌入态布局与错误重试态渲染断言。
- **验证结果**
  - 已通过：`npm run check:all`（`eslint` 0 警告、`check:css` `346/350` 行、`npm test` `383/383`、`typecheck`、`check:ipc` `125/125`、`check:i18n` `2 locales / 1516 keys`、`check:contrast` 全通过）与 `npm run build`（`vite build`）。
  - 待验：macOS（`npm run app:dev`）与 Windows 实机点验扩展商店页面布局、右上角 `⌘P` 分类下拉、`Esc` / 空搜索框 `Backspace` / `<` 返回主页，以及网络异常时的重试与跳转商店设置流程。

### 2026-12-26 · 完整 Emoji & Symbols 升级（CLDR 词库、符号分组、粘贴/置顶、肤色与设置页）

**目标**：将内置 Emoji 选择器升级为完整的 **Emoji & Symbols** 工具，补齐完整 Unicode CLDR 中英文词库与常用排版/按键/数学/几何/希腊符号、分类筛选（`⌘P`）、置顶与最近使用、2D 分组网格导航、默认粘贴到当前应用与 `⌘K` 操作面板，以及独立设置页。

- **已完成**
  - **官方 Unicode CLDR 数据与常用符号（`scripts/generate-emoji-data.mjs`、`src/lib/emojiCatalog.ts`、`src/lib/emojis.ts`、`docs/THIRD_PARTY.md`）**：
    - 生成并内置 **1,923 条 Emoji**（含 310 条支持肤色修饰符）+ **240 条排版/箭头/按键技术/数学货币/标点/几何/希腊符号**，总计 **2,163 条**中英文双语检索数据（支持按字符、中英文名称、关键词与 `U+XXXX` 编码搜索），并在 `docs/THIRD_PARTY.md` 登记 Unicode Data License 来源。
    - 保持 `src/lib/emojis.ts` 仅通过动态 `import("../lib/emojis")` 懒加载，独立拆分为 `emojis` chunk（`243.81 kB` / gzip `83.28 kB`），不增加主包体积。
  - **后端设置校验与直接粘贴 IPC（`src-tauri/crates/core/src/settings.rs`、`src-tauri/src/tools.rs`、`src-tauri/src/lib.rs`、`src-tauri/src/state.rs`、`src/ipc.ts`）**：
    - 新增并校验 `emoji.skin_tone`（`default|light|medium-light|medium|medium-dark|dark`）、`emoji.primary_action`（`paste|copy`）、`emoji.pinned`（≤ 64 项 JSON 数组）与 `emoji.recent`（≤ 48 项 JSON 数组）。
    - 新增并注册 `clip_write_and_paste` / `clipWriteAndPaste`（写入剪贴板、隐藏面板并粘贴到前一个前台应用），内置 `emoji` 命令补充 `symbol` / `symbols` / `符号` / `特殊字符` 检索关键词。
  - **分组 2D 网格、筛选、底栏与 `⌘K` 操作（`src/lib/emojiLogic.ts`、`src/hooks/useLauncher.ts`、`src/components/EmojiPickerView.tsx`、`src/App.tsx`、`src/actions/registry.ts`）**：
    - 支持按「已置顶 / 最近常用 / 9 类 Emoji / 6 类符号」分组渲染，8 列 2D 方向键跨分组自然移动（上下保持列对齐并钳制到短行末尾，左右跨全表循环）。
    - 接入搜索栏右上角 `⌘P` `FilterDropdown` 分类筛选；保持全出血通透滚动与悬浮底栏，左下角胶囊展示实时肤色预览、本地化名称、无边框置顶徽章及次级信息（符号展示 `U+XXXX` 编码），右侧主按钮随默认动作和前一个应用动态显示「粘贴到 {name} / 粘贴 / 复制」。
    - 新增 `"emoji"` 动作上下文（`⌘K`）：主/次动作切换（粘贴 / 复制 `⌘↵`）、置顶/取消置顶（`⌘⇧P`）、复制 Unicode 编码、复制 HTML 实体、复制名称、直达 Emoji 设置页。
  - **独立设置页与国际化（`src/components/settings/EmojiSettingsPage.tsx`、`src/components/SettingsView.tsx`、`src/settings/settings.ts`、`src/locales/zh-CN.json`、`src/locales/en-US.json`）**：
    - 在设置「功能」区新增「Emoji 与符号」页（复用单一真源 `<SettingsArtTile name="emoji" />`），支持命令别名/快捷键、默认回车动作（粘贴/复制）、6 档肤色切换以及清空最近使用/清空置顶，并与主面板通过 `settings://changed` 实时同步。
    - 双语词典同步补齐 `emoji.*`、`settings.nav.emoji`、`settings.page.emoji.*` 及 `error.setting.invalid_emoji_*` 错误码，更新 `src/__tests__/emojis.test.mjs`、`src/__tests__/settings.test.mjs`、`src/__tests__/actionRegistry.test.mjs`。
- **验证结果**
  - 已通过：`npm run check:all`（`eslint` 0 警告、`check:css` `346/350` 行、`npm test` `380/380`、`typecheck`、`check:ipc` `125/125`、`check:i18n` `2 locales / 1503 keys / 290 backend keys`、`check:contrast` 全通过）、`npm run build`（`vite build`，`328 ms`，`emojis` 独立懒加载 chunk）、`cargo test --workspace --offline`（`764/764` 通过）与 `cargo clippy --workspace -- -D warnings`（0 警告）。
  - 待验：macOS（`npm run app:dev`）与 Windows 实机点验 Emoji & Symbols 懒加载首开速度、`⌘P` 分类切换、2D 方向键跨分组导航、`⌘K` 置顶/编码复制、回车粘贴到目标应用以及设置页肤色与默认动作实时同步。
  - 下一步：待实机验收通过后，按需推进 Apple Shortcuts 集成。

### 2026-12-26 · 表情选择器与主面板子视图全出血通透滚动、悬浮底栏收口及规范入档

**目标**：修复 Emoji 选择器左下角详情条浮在底栏上方、网格被截断在底栏之上未能透到底部的问题，顺带收口其余存在同类内层滚动截断的子视图，并将「主面板全出血通透滚动与悬浮底栏」写入项目强约定与验收标准。

- **已完成**
  - **悬浮底栏左下角插槽（`src/components/Footer.tsx`、`src/App.tsx`）**：为 `Footer` 新增 `leftContent` 插槽（与右侧 `复制 ↵ 操作 ⌘K` 胶囊同为 `h-[34px]` 磨砂圆角胶囊、底端齐平对齐，`pointer-events-none` 不拦截滚轮，右侧胶囊加 `shrink-0` 防止挤压）；在 `mode === "emoji"` 时将当前选中表情的图标、名称与关键词渲染至最底栏左下角。
  - **消除子视图多余内层滚动，恢复全出血透底渐隐**：
    - `src/components/EmojiPickerView.tsx`、`src/components/KillProcessView.tsx`、`src/components/UninstallView.tsx`、`src/components/SystemMonitorView.tsx`、`src/components/PackagesView.tsx`：移除内部 `min-h-0 flex-1 overflow-y-auto` 包裹层，交由 `src/App.tsx` 的 `.body` 统一滚动并应用底部渐隐遮罩、`pb-[50px]`、`scroll-pb-[56px]` 与 `data-scrollbar-inset-bottom="52"`；补齐 `App.tsx` 方向键 `scrollIntoView` 对 `emoji` / `processes` / `uninstall` / `packages` 的依赖。
    - `src/App.tsx`、`src/components/NotesView.tsx`、`src/components/SnippetsView.tsx`：将 `notes`、`snippets` 归入双栏分屏子视图分支（外层 `.body` 设为 `overflow-hidden pb-0`），由左栏列表自行承接底部渐隐遮罩、`pb-[52px]`、`scroll-pb-[56px]` 与 `data-scrollbar-inset-bottom="52"`，右栏底部避让悬浮 `Footer`。
  - **规范入档与单测补齐**：在 `AGENTS.md`（UI 强约定）与 `docs/design/UI_PARITY_STANDARD.md`（第 10 节 `B1`–`B4`）补充「主面板全出血通透滚动与悬浮底栏」规范；`src/__tests__/emojis.test.mjs` 新增 2 条渲染单测校验 `EmojiPickerView` 无内层滚动截断与 `Footer` 左下角 `leftContent` 展示。
- **验证结果**
  - 已通过：`npm run check:all`（`eslint` 0 警告、`check:css` `346/350` 行、`npm test` `372/372`、`typecheck`、`check:ipc` `124/124`、`check:i18n` `2 locales / 1438 keys`、`check:contrast` 全通过）与 `npm run build`（`vite build`，`261 ms`）。
  - 待验：macOS（`npm run app:dev` 刷新后）与 Windows 实机点验 Emoji 选择器及进程/卸载/系统监控/包管理/便签/文本片段子视图的底部透出渐隐观感、左下角胶囊对齐及键盘滚动避让效果。

### 2026-12-26 · 全局悬浮滚动条根因排查与单源收口（对齐 Raycast 三态）

**目标**：对齐 Raycast 参考图效果，统一应用内所有滚动区域（首页、文件搜索、剪贴板、设置页等）的滚动条规范：静止时完全隐藏、滚动时浮现细圆角胶囊滑块并在停止后自动淡出、悬停/拖拽时显示半透明圆角轨道并突出深色圆角滑块。

- **定位到的根因**
  - **双套自定义滚动条并存叠加**：`src/App.tsx` 与 `src/components/ClipboardHistory.tsx` 仍挂载旧 React 组件 `src/components/OverlayScrollbar.tsx`（含全子树 `MutationObserver`），同时 `src/main.tsx` 又启动全局单例 `src/lib/overlayScrollbar.ts`，两套在同侧重叠绘制。
  - **近右缘误触发与自我锁死**：旧版 `.fd-sb` 的 `EDGE_REVEAL_PX = 20` 会在鼠标划过右侧标签时呼出并开启 `pointer-events: auto`，随即触发自身 `pointerenter` 清除淡出定时器导致常显；旧组件 `OverlayScrollbar.tsx` 隐藏态未关 `pointer-events` 也会误触发 `hovered`。
  - **轨道默认常显与程序滚动误呼出**：`.fd-sb` 基础态直接画出了灰色轨道与描边；切词/切视图时的 `scrollTop = 0` 程序滚动也被捕获监听唤出。
- **已完成**
  - **文件搜索上限提示归位设置页**：移除 `src/components/FileSearch.tsx` 搜索列表底部的「索引已达到数量或深度上限，仅展示部分结果」常驻文字，保持文件搜索列表纯净；在 `src/components/SettingsView.tsx` 接入 `toolsStatus().truncated`（含增删授权目录后的实时刷新），并在 `src/components/settings/FilesSettingsPage.tsx` 授权目录脚注下方按需展示，同步更新 `src/__tests__/fileSearch.test.mjs` 与 `src/__tests__/viewsEmptyAndAutostart.test.mjs`。
  - **彻底收口为单一全局浮层滚动条**：删除 `src/components/OverlayScrollbar.tsx` 及其在 `src/App.tsx`、`src/components/ClipboardHistory.tsx`、`src/__tests__/subviewFlow.test.mjs` 中的引用，消除双轨叠加与每帧 React 重渲染/全子树 `MutationObserver`。
  - **重构 `src/lib/overlayScrollbar.ts` 与 `src/styles.css`（`346/350` 行）**：
    - 严格三态与安全槽收口：静止隐藏且 `pointer-events: none`；真实用户滚动（`wheel` / `touchmove` / 方向与翻页键，支持 macOS 惯性滚动态延续）时仅浮现 `3.5px` 透明轨道细圆角胶囊滑块并在 `750ms` 后淡出；悬停可见滑块或拖拽时展开 `9px` 距右缘 `2px` 无硬边框浅半透明槽轨与 `5px` 加深滑块（总横向占位 `11px`，附加 `data-no-drag` 防止误拖窗口）。同步统一全应用滚动安全槽 `pr-3.5`（`14px`）：主壳 `src/App.tsx` `.body` 改为 `pl-2 pr-3.5`（一次覆盖首页、Emoji、包管理、商店等全部单栏/网格视图），双栏 `ClipboardHistory` / `FileSearch` 改 `gap-0` + 左栏 `pr-3.5` 消除滚动条与中线空缝且不压文字，`NotesView` / `SnippetsView` / `ActionPanel` / 设置侧栏 / `NoteWindowApp` 与各右侧预览区一并补齐 `pr-3.5`。
    - 性能优化：移除空闲全页面 `pointermove` 探测（仅拖拽期监听），对当前滚动容器缓存几何尺寸（滚动突增与拖拽热路径零 `getComputedStyle` / 零 `getBoundingClientRect` / 零重复写 `transform`，容器尺寸变化或 `resize` / 淡出后自动失效重测），搭配 `contain: layout style`、`requestAnimationFrame` 合帧与 `transform: translate3d(0, y, 0)` 纯合成层位移，在 `blur` / `visibilitychange` 时强制复位并隐藏。
    - 避让底栏与滑块比例：支持 `data-scrollbar-inset-top` / `data-scrollbar-inset-bottom`，为 `src/App.tsx`、`src/components/FileSearch.tsx`、`src/components/ClipboardHistory.tsx` 声明底部 `52px` 避让悬浮 `Footer` 胶囊；新增 `computeScrollbarMetrics()` / `computeThumbOffset()`（`20px` 下限、`32px` 上限，贴近 Raycast 短胶囊视觉比例，含 macOS 回弹越界钳制）及 `src/__tests__/overlayScrollbar.test.mjs` 单测。
  - **复盘与规范沉淀**：新增 `docs/OVERLAY_SCROLLBAR.md` 完整记录历史踩坑、定位路径、最终架构与双端兼容/性能设计，并在 `AGENTS.md` 写入全局悬浮滚动条单一真源与防复发红线。
- **验证结果**
  - 已通过（最新）：`npm run lint`（0 警告）、`npm run check:css`（`346/350` 行）、`npm test`（`373/373`，含文件搜索无内联提示与 `FilesSettingsPage` 脚注单测）、`npm run check:ipc`（`125/125`）、`npm run check:contrast` 与 `npx vite build`；`tsc --noEmit` 在本次改动文件无报错（工作区另有未完成的 Emoji 并发改动导致 `src/lib/emojiLogic.ts` 类型报错与 `check:i18n` 缺少 3 条 `error.setting.invalid_emoji_*` 键，未触碰）。
  - macOS 实机（`npm run app:dev`）：滚动条与安全槽**已通过**（用户实测确认无重复叠加、静止不误触、短胶囊比例与底栏避让观感自然）；文件搜索上限提示归位「设置 → 文件」**待验**（刷新 Dev 后点验）。
  - Windows 实机：**待验**（待后续 Windows 构建实测核对 WebView2 下滚动/拖拽观感）。

### 2026-12-26 · 窗口管理核心项补齐（窗口间隙、多步还原、预设对齐）

**目标**：按效率启动器定位补齐窗口管理最实用的核心能力（不追求全量复刻 Rectangle 的拖边吸附与细分比例）。

- **已完成**
  - **接通窗口间隙（`window.gap`）**：
    - `src-tauri/crates/core/src/settings.rs` 新增 `window.gap` 校验（允许 `0 / 4 / 8 / 12 / 16`，错误码 `error.setting.invalid_window_gap`）及单测覆盖。
    - `src-tauri/src/state.rs` 新增 `WINDOW_GAP_SETTING`；`src-tauri/src/commands.rs` 在 `activate()` 与 `window_layout_apply()` 中读取 `window.gap` 并转换为 `Insets`，替代原先写死的 `Insets::zero()`。
    - `src/settings/settings.ts`、`src/components/settings/WindowLayoutSettingsPage.tsx`、`src/components/SettingsView.tsx` 接入 `0 / 4 / 8 / 12 / 16 px` 分段选择控件及读取、保存、重置逻辑。
  - **多步还原历史（每窗口最多 5 步）**：`src-tauri/src/state.rs` 将 `last_window_rects` 改为 `HashMap<u64, Vec<WindowRect>>`（`MAX_WINDOW_RESTORE_HISTORY = 5`）；`src-tauri/src/commands.rs` 新增 `push_window_rect` / `peek_window_rect` / `pop_window_rect`，跳过连续重复位置，支持逐步 `window.restore`。
  - **对齐全部 22 个预设**：`src/lib/windowLayout.ts` 与 `src/components/WindowLayoutView.tsx` 补齐 `almost-maximize`、`maximize-height`、`larger`、`smaller`、`restore`、`first-two-thirds`、`last-two-thirds` 列表与预览计算；`src/__tests__/windowLayoutView.test.mjs` 更新断言为 22 个预设并覆盖新增动作。
  - **上下半屏重复按键循环**：`src-tauri/src/window_bridge.rs` 新增 `resolve_vertical_cycle_target()`，连续触发 `window.top-half` / `window.bottom-half` 时在 `1/2 → 2/3 → 1/3` 高度之间循环（保持 22 个命令列表精简），并补充单测。
  - **辅助功能权限一键跳转**：新增 `window_open_accessibility_settings`（macOS 打开系统辅助功能页，其余平台返回 `error.window.unsupported`），在 `src/components/settings/WindowLayoutSettingsPage.tsx` 接入按钮（仅 macOS 展示）。
  - **词典同步**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 补齐 `error.setting.invalid_window_gap`、`settings.window.gap.*` 及缺失的动作描述键。
- **验证结果**
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` `345/350` 行、`npm test` `365/365`、`typecheck`、`check:ipc` `124/124`、`check:i18n` `2 locales / 1436 keys`、`check:contrast` 全通过）。
  - `npm run build`：已通过（`vite build`，`251 ms`）。
  - `cargo test -p flickdash-core settings`：`6/6` 通过。
  - `cargo test -p flickdash --lib window_bridge`：`10/10` 通过（含上下半屏高度循环单测）。
  - `cargo test -p flickdash --lib`：`103/104` 首次通过（含全部 `window_bridge::tests::*`）；`oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server` 偶发 `Connection reset by peer`，单独重跑 `1/1` 通过。
  - `cargo clippy --workspace -- -D warnings`：已通过，0 警告。
- **待验项**
  - macOS 实机（`npm run app:dev`）：切换 `window.gap` 后连续分屏与多步 `还原` 的实际视觉与位置表现。
  - Windows 实机：`SetWindowPos` 分屏、间隙及多屏 DPI 表现。

### 2026-12-26 · 首页「建议」排序算法与展示约束优化

**目标**：解决首页空查询「建议」区块排序变化不明显、长期被早期高频或一次性维护命令占据，以及无时间窗口和数量上限的问题，同时不增加数据库查询或影响搜索性能。

- **已完成**
  - **24 小时指数半衰期 Frecency（`src-tauri/crates/core/src/rank.rs`）**：将 `frecency()` 从 `ln(1 + use_count) / (1 + age_hours / 24)` 改为 `(1 + ln(1 + use_count)) * exp(-age_hours * LN_2 / 24)`（`age_hours == 0` 走快速返回分支），并用 `exp()` 替代 `powf()` 保证热路径开销极低。
  - **建议准入规则与单次分流（`src-tauri/crates/core/src/rank.rs`、`src-tauri/src/commands.rs`）**：新增 `is_suggestion_eligible()`、`SUGGESTION_MAX_AGE_SECONDS = 14 天`、`SUGGESTION_LIMIT = 6`，排除一次性维护命令（`builtin:import`、`builtin:clear-history`、`builtin:rescan`、`builtin:quit`）；`search` 仅取一次 `now_seconds()`，空查询下在已截断结果（最多 50 条）上单次遍历分流 `suggested_items` 与 `other_items`，保证「建议」连续紧跟收藏且不改变表结构。
  - **前端分组边界对齐（`src/types.ts`、`src/components/ResultList.tsx`）**：`SearchResult` 新增 `suggested?: boolean`，`ResultList` 改用 `item.suggested !== true` 划分「建议」与「结果」分组边界。
- **验证结果**
  - `cargo test -p flickdash-core rank`：8/8 通过（含半衰期比例、近期单次胜过老高频、14 天窗口与维护命令过滤测试）。
  - `cargo clippy -p flickdash-core -p flickdash -- -D warnings`：通过，0 警告。
  - `npm run check:all`：全部通过（`eslint` 0 warnings、`check:css` `343/350` 行、`npm test` `365/365`、`typecheck`、`check:ipc` `123/123`、`check:i18n` `2 locales / 1416 keys`、`check:contrast` 全通过）。
  - `npm run build`：零警告通过（`vite build`，`279 ms`）。
- **待验项**
  - macOS / Windows 实机（`npm run app:dev`）：连续使用不同应用/命令后，核对首页「建议」区顺序响应速度、最多 6 条上限与一次性维护命令排除效果。
  - `bookmarks` 与 `store` 内置命令目前未调用 `record_use`，是否纳入「建议」待按需确认。

### 2026-12-26 · 全应用功能图标统一收口（单一真源 `Artwork`）

**目标**：解决设置导航栏、导入页、各设置子页、快捷键总览、主搜索列表与搜索栏之间同一功能出现多种不同颜色/造型图标，以及「通用」与「隐私与数据」导航撞图的问题。

- **已完成**
  - **单一图标真源（`src/components/icons/Artwork.tsx`、`src/components/icons/BuiltinIcons.tsx`）**：新增系统风格银灰盾牌锁图标 `"privacy"` 与别名图标 `"aliases"`；`BuiltinIcon` 改为直接委托 `<Artwork name={artOfBuiltin(name)} />`，移除重复 SVG 定义并消除主列表与设置页双套图标及 gradient ID 冲突。
  - **设置页与导入页对齐**：
    - `src/components/SettingsView.tsx`：`privacy` 导航改用专属 `"privacy"` 图标，不再与 `general` 撞齿轮。
    - `src/components/settings/ImportPage.tsx`：导入分类（文本片段 / 快捷链接 / 应用别名）改用 `<Artwork name="snippets" | "quicklinks" | "aliases" size={24} />`，不再手写橙色 `{}` 与天蓝链条。
    - `src/components/settings/QuicklinksSettingsPage.tsx`、`src/components/settings/AppsSettingsPage.tsx`、`src/components/settings/ShortcutsOverviewPage.tsx`：Hero 与列表行回退图标统一改用 `<Artwork />`（快捷键总览的内置命令按命令 ID 映射对应 `Artwork`）。
  - **主搜索栏与结果列表对齐（`src/components/ResultRow.tsx`、`src/components/SearchBar.tsx`）**：快捷链接无 favicon 回退、文本片段、计算器、插件结果图标统一改用 `<Artwork />`，与设置侧边栏和各子页完全一致。
- **验证结果**
  - `npm run check:all`：全部通过（`eslint` 0 warnings、`check:css` `343/350` 行、`npm test` `365/365`、`typecheck`、`check:ipc` `122/122`、`check:i18n` `2 locales / 1413 keys`、`check:contrast` 全通过）。
  - `npm run build`：零警告通过（`vite build`）。
- **待验项**
  - macOS / Windows 实机在设置侧边栏、导入页、快捷链接/应用/快捷键总览页及主面板搜索列表中目视核对图标一致性。

### 2026-12-26 · 多语言词典按需动态加载与零闪烁切换

**目标**：将各语言词典拆分为独立异步 chunk 按需加载，避免未来扩展更多语言时首屏体积线性膨胀；同时确保冷启动、运行期切语言、快速连续切换以及多窗口同步全程无生键闪烁或跳变。

- **已完成**
  - **语言注册表按需动态加载（`src/locales/index.ts`、`vite.config.ts`）**：移除 `src/locales/index.ts` 对各语言 JSON 的静态导入，保留 `import type zhCN from "./zh-CN.json"` 推导 `MessageKey`，将 `SUPPORTED_LOCALES` 改为 `load: () => import("./<code>.json", { with: { type: "json" } })` 并导出 `loadLocaleMessages()`；同步移除 `vite.config.ts` 中合并语言包的 `locales` chunk 组，让每种语言独立产出异步 chunk，且 `dist/index.html` 不预加载未启用语言。同时在 `vite.config.ts` 增加仅 Dev 生效的 `stripDevJsonImportAttributes` 前置插件，解决 Vite Dev 将 `.json` 转为 `text/javascript` 模块但保留 `{ with: { type: "json" } }` 导致 WKWebView / Chromium 拒载词典的问题（与生产构建 Rolldown 行为一致）。新增语言仍保持两步完成（已同步更新 `AGENTS.md`）。
  - **零闪烁切换与竞态保护（`src/i18n/i18n.ts`、`src/i18n/locale.ts`、`src/main.tsx`）**：
    - 新增内存词典缓存、并发去重 `ensureLocaleLoaded()` 与先加载后原子提交的 `loadLocale()`：加载新语言期间界面保持旧语言渲染、不暴露 raw key，加载完成后一次性更新 `currentPreference` / `currentLocale` / `document.documentElement.{lang,dir}` 并单次通知订阅者；通过自增 `activeLoadId` 防止快速连切时慢响应覆盖新选择。
    - `initLocale()` 将 `settingsGet` 超时收敛在后端 IPC 读取内部（600 ms），始终等待目标语言（失败则沿回退链加载）就绪后再完成 `src/main.tsx` 首次渲染，杜绝冷启动首帧闪烁。
    - `watchLocale()` 补充监听跨窗口 `settings://changed`（`appearance.locale`），其他已打开窗口先异步加载新语言词典再原子提交；`NoteWindowApp` 与 `PreviewWindowApp` 接入 `useI18n()`，`SettingsView` 改为直接调用 `changeLocale()`（不再硬编码 `zh-CN`/`en-US` 或在词典加载前同步切换）。
  - **消除启动期模块顶层 `t()` 求值（`src/lib/fileSearchLogic.ts`、`src/lib/clipboardLogic.ts`、`src/components/ClipboardHistory.tsx`、`src/components/PluginView.tsx`）**：将 `KIND_BY_EXTENSION`、`REJECTION_MESSAGE` 改为 `MessageKey` 映射，`CONTENT_TYPE_LABELS` 改为动态 getter，`clipRows()` 实时调用 `pinnedBadge()`，既避免并行初始化竞态，又确保运行期切语言立即刷新文案。
  - **单元测试补齐（`src/__tests__/i18n.test.mjs` 及 19 个关联测试文件）**：全部测试改为通过 `await loadLocale(...)` 走真实按需加载路径，并在 `i18n.test.mjs` 新增按需加载校验、慢加载期间零闪烁断言、快速连切竞态保护与 `isLocalePreference` 用例。
- **验证结果**
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` `343/350` 行、`npm test` `365/365`、`typecheck`、`check:ipc` `122/122`、`check:i18n` `2 locales / 1413 keys`、`check:contrast` 全通过）。
  - `npm run build`：零警告通过（`vite build`）；原 `152.80 kB` 单体 `locales` chunk 拆分为独立异步块 `zh-CN` `75.15 kB`（gzip `22.21 kB`）与 `en-US` `77.33 kB`（gzip `20.20 kB`），公共 `i18n` 运行时仅 `5.40 kB`（gzip `2.41 kB`），入口 `index` 降至 `15.15 kB`，`dist/index.html` 无未用语言 `modulepreload`。
- **待验项**
  - macOS / Windows 实机（`npm run app:dev`）：验证首次启动、在设置页切换中/英文（含连续快速切换）以及同时打开主面板/独立设置窗/便签窗/预览窗时的无闪烁与托盘同步表现。

### 2026-12-26 · 前端分层拆包与主列表渲染热路径优化（附 `e5a47c3` 全量基线复核）

**目标**：消除生产构建的单包 `845 kB`（>500 kB 告警）问题，按窗口入口、主面板子视图、设置子页、表情数据集和基础依赖分层拆包以缩短冷启动解析耗时，同时优化主搜索结果列表方向键导航时的重绘开销。

- **已完成**
  - **纯逻辑抽离与解耦（消除静态回拉）**：新增 `src/lib/packagesLabels.ts`、`src/lib/clipboardLogic.ts`、`src/lib/fileSearchLogic.ts`、`src/lib/snippetsLogic.ts`，并补齐 `src/lib/notes.ts`（`noteRows`）与 `src/lib/windowLayout.ts`（`layoutPresets` 与几何类型）；原视图组件保持全部命名重导出，同步更新 `src/hooks/useLauncher.ts`、`src/components/settings/PackagesSettingsPage.tsx` 及 `src/__tests__/fileSearch.test.mjs`、`src/__tests__/subviewFlow.test.mjs`。
  - **四窗口入口并行按需拆包（`src/main.tsx`）**：将 `App`、`SettingsWindowApp`、`NoteWindowApp`、`PreviewWindowApp` 改为动态 `import()` 并与 `initLocale()` 并行加载，避免窗口间互相打包且不增加首屏串行等待。
  - **主面板子视图、弹窗与表情库懒加载（`src/App.tsx`、`src/hooks/useLauncher.ts`）**：根搜索热路径保持同步；14 个子视图、`SettingsView`、`OnboardingView` 及按条件挂载的 `QuicklinkFormDialog` 全部改为模块顶层 `lazy()` 并包裹 150 ms 防闪烁 `Suspense`（`LoadingState`）；`src/App.tsx` 的剪贴板筛选标签改为通过 `t()` 响应语言切换；`src/lib/emojis.ts` 仅在进入 `emoji` 模式时动态加载并缓存。
  - **设置页子页懒加载（`src/components/SettingsView.tsx`）**：保留默认首页 `GeneralPage` 同步加载，其余 14 个设置子页与 `ExtensionStoreView` 改为模块顶层 `lazy()` + `Suspense`。
  - **Vite 8 Rolldown 基础分包（`vite.config.ts`）**：配置 `build.rolldownOptions.output.codeSplitting.groups`，拆分共享的 `vendor-react`、`vendor-ui`、`vendor-tauri`、`locales`。
  - **主列表热路径渲染优化（`src/components/ResultRow.tsx`、`src/components/ResultList.tsx`、`src/App.tsx`）**：`ResultRow` 使用 `memo()` 并接入 `useI18n()`；`ResultList` 将分组/收藏元数据计算收敛到 `useMemo`，并用 `useCallback` + ref 稳定指针与拖拽回调；`App.tsx` 稳定 `onSelect` / `onRun` / `onCopyCalcInsight` 回调引用，方向键切换选中行时不再触发整表重绘。
- **验证结果**
  - `e5a47c3` 全量基线复核（停掉后台 Dev 后）：`cargo test --workspace --offline --no-fail-fast -- --test-threads=1` 通过（`757/757`）、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过（0 warnings）、插件运行时单测通过（`103/103`）。
  - 本次拆包改动后验证（未修改 Rust 代码）：
    - `npm run check:all`：全部通过（`eslint` 0 warnings、`check:css` `343/350` 行、`npm test` `360/360`、`typecheck`、`check:ipc` `122/122`、`check:i18n` `1413` keys 对齐、`check:contrast` 全通过）。
    - `npm run build`：零警告通过（`300 ms`），产物分布：`index` `16.43 kB`（gzip `6.53 kB`）、`App` `130.56 kB`（gzip `39.04 kB`）、`SettingsView` `60.87 kB`、`NoteWindowApp` `9.86 kB`、`PreviewWindowApp` `5.24 kB`、各子视图与设置子页 `1.17–21.46 kB`、`emojis` `10.65 kB`；共享基础块 `vendor-react` `217.83 kB`、`locales` `152.80 kB`、`vendor-ui` `55.44 kB`、`vendor-tauri` `15.59 kB`。主面板/预览窗/便签窗/设置窗首屏 JS 原始体积较单包 `845.04 kB` 分别下降约 `30%` / `45%` / `44%` / `38%`。
- **待验项**
  - macOS / Windows 实机（`npm run app:dev` 与 `npm run app:build`）：主面板快速切换各子视图（剪贴板/文件/片段/插件/表情/包管理）、独立设置窗切页、独立预览窗与便签窗冷启动体感及无闪烁验证。

### 2026-12-25 · 白天 / 夜间多套配色预设（5 浅 + 5 深，含淡绿主题）

**目标**：参考 Raycast 的「白天/夜间独立配色」思路，为 Flickdash 提供可独立配置、同时兼容毛玻璃与纯色材质的自创配色预设，并加入用户偏爱的淡绿色主题。

- **已完成**
  - `src/settings/themes.ts`：新增 5 套浅色预设（纸白默认 / 浅苔淡绿 / 晨曦 / 薄雾 / 暖砂）与 5 套深色预设（岩灰默认 / 午夜紫 / 林雾深绿 / 深海 / 余烬）；运行时直接覆盖 `:root` 上的 `--c-*` 变量，不新增 CSS 行数（`src/styles.css` 保持 333/350 行），`"default"` 预设自动回退到样式表默认值。
  - `src-tauri/crates/core/src/settings.rs`：新增 `appearance.light_theme` 与 `appearance.dark_theme` 校验规则及单元测试。
  - `src/hooks/useLauncher.ts`、`src/SettingsWindowApp.tsx`：启动读取、监听 `settings://changed` 跨窗实时同步，并将当前预设底色传给 `panelMaterialApply` / `panelMaterialSet` 以保持纯色模式圆角背景一致。
  - `src/components/SettingsView.tsx`、`src/components/settings/GeneralPage.tsx`：在「设置 → 通用 → 外观」下新增「白天配色」和「夜间配色」两个带色块预览的下拉选择器；重置设置时同步还原为默认预设。
  - `src/locales/zh-CN.json`、`src/locales/en-US.json`：补齐预设名称与 Rust 错误码 `error.setting.invalid_theme_preset` 双语条目。
- **验证结果**
  - `cargo test -p flickdash-core --lib settings::`：已通过（4/4）。
  - `cargo clippy -p flickdash-core --all-targets -- -D warnings`：已通过（0 warnings）。
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` 333/350 行、`npm test` 356/356、`typecheck`、`check:ipc` 118/118、`check:i18n` 1374 keys / 281 backend / 16 runtime、`check:contrast` 550 graded + 270 Tailwind utilities）。
  - `npm run build`：已通过。
- **待验项**
  - macOS / Windows 实机在「设置 → 通用 → 外观」逐一预览 5 浅 + 5 深预设在 `glass` 与 `solid` 材质下的观感（重点关注「浅苔」与「林雾」「午夜」）。
  - 独立设置窗与主面板切换配色时的实时同步表现。

### 2026-12-25 · 毛玻璃材质与通透度调优（macOS `Effect::Popover` + 轻遮罩 + 内高光）

**目标**：改善主面板在毛玻璃模式（`glass`）下偏闷、透光感弱的问题，让系统底层模糊画面更自然透出，并补上玻璃边缘高光层次。

- **已完成**
  - `src-tauri/src/material.rs`：主面板 macOS 原生材质从 `Effect::HudWindow` 调整为更通透、雾面更轻的 `Effect::Popover`。
  - `src/styles.css`：在 `:root[data-material="glass"]` 中降低遮罩不透明度（`--bg` `68% → 36%`、`--bg-elevated` `62% → 40%`、`--bg-sunken` `52% → 34%`、`--selected` `82% → 62%`、`--border` `58% → 48%`、`--border-strong` `76% → 64%`）。
  - `src/App.tsx`：主面板外框补充微弱内高光描边（亮色 `rgba(255,255,255,0.45)` / 暗色 `rgba(255,255,255,0.16)`），保持纯 Tailwind 实现且不增加 CSS 预算行数。
- **验证结果**
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` 333/350 行、`npm test` 356/356、`typecheck`、`check:ipc` 117/117、`check:i18n` 1354 keys、`check:contrast` 550 graded + 270 Tailwind utilities）。
  - `npm run build`：已通过。
  - `cargo check --tests` 与 `cargo clippy -- -D warnings`：已通过（0 warnings）。
- **实测记录**
  - macOS 实机（`npm run app:dev`）：排查确认本机 `flickdash.sqlite3` 中原先存的是 `appearance.material = solid`；切换为 `glass` 后新效果已通过用户确认好看。
- **待验项**
  - Windows 实机（Acrylic 材质下降低 CSS 遮罩后的通透度与可读性）。
  - 浅色主题 `glass` 模式在深色/彩色壁纸上的实机可读性复核。

### 2026-12-25 · 文件搜索全自建链路 P0–P3（状态门禁、Home 默认作用域、跨平台监控、trigram 索引与 SQLite 缓存）

**目标**：按全自建跨平台 Rust 路线打通文件搜索：先修复状态计数与三态空态、默认忽略规则与越权口子（P0），再补齐 Home 默认作用域与 `.flickignore`（P1）、递归目录变更监控（P2）、trigram 倒排索引与 SQLite 索引持久化（P3）。

- **已完成**
  - **真机反馈根因修复（BFS、隐藏文件过滤、后台非阻塞重扫与直接路径解析）**
    - `src-tauri/crates/core/src/files.rs`：扫描器从 DFS 改为 BFS、尊重 `include_hidden: false` 跳过点文件/点目录、不再递归进 `.app` / `.photoslibrary` / `.framework` 等不透明包、`DEFAULT_MAX_ENTRIES` 提至 `100,000`；新增跨平台通用 `resolve_direct_path()`（支持 `/`、`~/`、Windows 盘符与 UNC 路径，支持精确文件、目录子项与父目录前缀匹配，拒绝 `..` 穿越）。
    - `src-tauri/src/tools.rs`：`file_search` 优先走 `resolve_direct_path()`；空查询改走 `index.recent(50)` 展示最近修改文件；watcher 触发的重扫改为后台线程非阻塞执行；新增 `file.index_version = "2"` 自动重建旧脏缓存。
    - `src/components/FileSearch.tsx`：`~/` 路径查询透传后端解析结果；截断提示条改为列表底部的低调次要文字。
  - **Raycast 对齐体验升级（主搜索直达 Files 分组、图片预览与无边框信息栏）**
    - `src-tauri/crates/core/src/files.rs`：`resolve_direct_path()` 在精确命中文件后同步返回同目录前缀匹配的相邻文件（精确命中置顶）。
    - `src-tauri/src/tools.rs`、`src-tauri/src/lib.rs`、`src/ipc.ts`：新增并注册 `file_preview_image` 命令，返回有上限（8 MB）的 base64 图片预览 data URL（支持 png/jpg/jpeg/gif/webp/svg/bmp/ico）。
    - `src/components/FileSearch.tsx`：接入图片缩略图预览与右侧无边框信息栏（`border-l` 分隔，展示 Name / Where / Kind / Size / Modified）；直接路径查询时隐藏截断提示条。
    - `src/types.ts`、`src/components/ResultRow.tsx`、`src/components/ResultList.tsx`、`src/hooks/useLauncher.ts`、`src/actions/registry.ts`：新增 `"file"` 结果类型与 `Files` / `Results` 分区标题；主搜索输入直接路径时自动在顶部展示最多 8 条文件结果，回车直达 `files` 子视图并保留路径查询；`ROOT_PROVIDER_REGISTRY` 补齐 `file: []`。
    - `src/locales/zh-CN.json`、`src/locales/en-US.json`、`src/__tests__/fileSearch.test.mjs`：补齐预览与分区文案键并更新测试 mock。
  - **应用内快速预览浮层（`⌘Y` / `Ctrl+Y`，支持图片与文本文件）**
    - `src-tauri/src/tools.rs`、`src-tauri/src/lib.rs`、`src/ipc.ts`：新增并注册 `file_preview_text` 命令（上限 128 KB，检测并拒绝含 NUL 字节的二进制文件与 `..` 路径穿越，超长返回 `truncated: true`）。
    - `src/components/FilePreviewOverlay.tsx`：新增 Tailwind 快速预览浮层，图片复用 `filePreviewImage`（`object-contain` 无多余滚动条）、文本/代码复用 `filePreviewText`；浮层扩大至 `h-[96vh] max-w-[96vw]`，支持 `↑`/`↓`/`PageUp`/`PageDown`/`Home`/`End` 键盘滚动、`Space`/`Esc`/`⌘Y` 关闭、`Enter` 打开、`⌘↩` 在访达中显示。
    - `src/App.tsx`、`src/actions/registry.ts`：在 `files` 子视图与主搜索 `Files` 行接入 `⌘Y` / `Ctrl+Y` 全局触发，并在 `⌘K` 动作面板挂载「快速预览」；所有文案同步至 `src/locales/zh-CN.json` 与 `src/locales/en-US.json`。
  - **失焦隐藏后短期保留当前视图（对齐 Raycast 90 秒记忆）**
    - `src/hooks/useLauncher.ts`：`launcher://hidden` 不再无条件 `backToRoot()`；对非敏感视图（`files`、书签、片段、包管理等及带查询的主搜索）保留 90 秒状态，重新唤醒时恢复光标焦点与原列表，可直接继续操作或按 `Esc` 返回；`clipboard` 内容与 `plugin` 会话仍立即清空。
  - **跨平台独立预览窗（`⌘Y` / `Ctrl+Y` 打开可缩放大窗）**
    - `src-tauri/src/preview_window.rs`：新增独立预览窗口模块，沿用便签/设置窗口的既有范式（`WebviewWindowBuilder` + `index.html?window=preview&path=…`），默认 `960×720`、最小 `480×360`、可缩放、带原生标题栏（macOS 为 Overlay 隐藏标题）；窗口已存在时复用并通过 `preview://open` 事件推送新路径。
    - `src-tauri/src/preview_window.rs`、`src/PreviewWindowApp.tsx`：修复预览窗键盘失焦——打开前先 `hide_window(app, false, true)` 收起启动器面板（与便签/设置窗一致），让预览窗真正成为 key 窗口并置顶常驻；前端挂载时主动 `window.focus()`，确保 `Esc` 等按键能被 WebView 接收。
    - `src-tauri/src/preview_window.rs`、`src/PreviewWindowApp.tsx`：进一步修复 macOS 下预览窗未切到前台（`activate_self()` 需主线程调用，`on_page_load` 之前未重新激活进程）的问题——将 `show`/`unminimize`/`set_always_on_top`/`activate_self`/`set_focus` 统一放进 `run_on_main_thread` 并在 `on_page_load` 完成后重跑；同时补齐 `Space` / `⌘Y` / `Ctrl+Y` 关闭预览窗快捷键。
    - `src-tauri/src/commands.rs`、`src-tauri/src/lib.rs`、`src/ipc.ts`：新增并注册 `preview_open` / `preview_close` 命令与前端绑定。
    - `src/PreviewWindowApp.tsx`、`src/main.tsx`：新增独立预览窗前端（图片 `object-contain` 自适应、文本等宽只读预览、顶部文件名与路径、打开/在访达中显示按钮）；支持 `↑`/`↓`/`PageUp`/`PageDown`/`Home`/`End` 滚动、`Enter` 打开、`Esc` 关窗。
    - `src/App.tsx`、`src/actions/registry.ts`：`⌘Y` 与 `⌘K` 动作面板的「快速预览」统一改为拉起独立预览窗，移除面板内的浮层预览实现。
    - `src/locales/zh-CN.json`、`src/locales/en-US.json`：新增 `error.preview.open_failed` 错误码文案。
  - **P0（状态门禁 / 三态空态 / 安全与截断提示）**
    - `src-tauri/crates/core/src/files.rs`：`FileIndex` 新增 `truncated: bool` 标记；`scan_authorized_dirs` 在命中 `max_entries` 或 `max_depth` 时显式置位，不再静默截断。
    - `src-tauri/src/tools.rs`：`tools_status` 返回真实索引条数、授权目录数与 `truncated`；`ensure_authorized_file` 修复授权目录为空时放行任意绝对路径的漏洞。
    - `src/types.ts`、`src/hooks/useLauncher.ts`、`src/components/FileSearch.tsx`、`src/App.tsx`、`src/locales/zh-CN.json`、`src/locales/en-US.json`、`src/__tests__/fileSearch.test.mjs`：接入 `authorizedRoots` / `truncated`，空态拆分为未授权目录 / 索引为空 / 暂无文件索引三态，并展示截断提示。
  - **P1（Home 默认作用域与 `.flickignore`）**
    - `src-tauri/crates/core/src/files.rs`：新增 `default_home_dir()`、`IGNORE_FILE_NAME`（`.flickignore`）、`parse_flickignore()`、`IgnoreRules::merged_with()`；扫描时按目录深度累加优先级合并 `.flickignore`（支持 `#` 注释、`!` 取反、末尾 `/` 仅目录）。
    - `src-tauri/src/tools.rs`：`Tools` 实现手动 `Default`，默认启用 `IgnoreRules::default_rules()`；首次无配置（`Ok(None)`）时默认索引并持久化 Home 目录，用户显式清空后（`Ok(Some("[]"))`）尊重空列表。
  - **P2（跨平台递归目录变更监控）**
    - `src-tauri/crates/platform/src/fs_watch.rs`、`lib.rs`：新增零外部依赖 `FsWatcher`（后台线程递归追踪非忽略目录 `mtime`，提供 `is_ready` / `take_dirty` / `drain_changed_dirs` / `stop` 接口，后续可无缝替换为 FSEvents / ReadDirectoryChangesW）。
    - `src-tauri/src/tools.rs`：替换原本仅比对根目录 `mtime` 的 `root_mtimes`，改为由 `FsWatcher` 检测深层目录变更并按需重建索引。
  - **P3（trigram 倒排索引与 SQLite 持久化）**
    - `src-tauri/crates/core/src/files.rs`：`FileIndex` 构建小写 3 字符 trigram 倒排表，长度 ≥ 3 查询先走倒排交集（小/中规模或命中不足时回退模糊扫描保留召回率）。
    - `src-tauri/crates/core/src/store.rs`：新增 `file_index` 懒建表及 `save_file_index` / `load_file_index`（事务批量写入）。
    - `src-tauri/src/tools.rs`：启动优先加载 SQLite 缓存实现秒开，重建索引后同步回写 SQLite。
- **验证结果**
  - 快速预览浮层复测：
    - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib tools::tests --offline`：已通过（10/10，含文本读取、128 KB 截断、二进制拒绝与路径穿越拒绝）。
    - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）。
    - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` 333/350 行、`npm test` 356/356、`fileSearch` 10k 前端 p50 `1.79 ms` / p95 `15.81 ms`、`typecheck`、`check:ipc` 118/118、`check:i18n` 1361 keys / 280 backend / 16 runtime、`check:contrast` 550 graded + 270 Tailwind utilities）。
    - `npm run build`：已通过（280 ms）。
  - 最新批次（主搜索 `Files` 分组 + 图片预览 + 无边框信息栏）复测：
    - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --lib files:: --offline`：已通过（29/29）。
    - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib tools::tests --offline`：已通过（9/9）。
    - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）。
    - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` 333/350 行、`npm test` 356/356、`fileSearch` 10k 前端 p50 `1.28 ms` / p95 `7.21 ms`、`typecheck`、`check:ipc` 117/117、`check:i18n` 1354 keys / 280 backend / 16 runtime、`check:contrast` 550 graded + 270 Tailwind utilities）。
    - `npm run build`：已通过（270 ms）。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --lib files:: --offline`：已通过（28/28，含 `.flickignore`、截断标记与 10k 延迟预算）。
  - 追加直接路径与 BFS 修复后复测：`files::` `29/29`、`tools::tests` `9/9`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 零警告、`npm run check:all` 全绿（`356/356`，`fileSearch` 10k p50 `1.18 ms` / p95 `5.03 ms`）。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --lib store::tests::file_index_round_trips_through_sqlite --offline`：已通过（1/1）。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform --lib fs_watch:: --offline`：已通过（2/2）。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib tools::tests --offline`：已通过（9/9，含空授权拒绝用例）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）。
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css` 333/350 行、`npm test` 356/356、`fileSearch` 10k 前端 p50 `1.19 ms` / p95 `4.06 ms`、`typecheck`、`check:ipc` 116/116、`check:i18n` 1349 keys / 280 backend / 16 runtime、`check:contrast` 550 graded + 270 Tailwind utilities）。
  - `npm run build`：已通过（335 ms）。
  - 合成基准对比（Release，`fd-searchbench`）：
    - 10k：`3.1–3.5 ms` → `0.09–0.73 ms`（`screenshot-9` p50 `0.09 ms` / p95 `0.10 ms`）。
    - 100k：`30–34 ms` → `0.93–5.63 ms`（`screenshot-9` p50 `0.93 ms` / p95 `1.01 ms`）。
    - 500k：`150–165 ms` → `1.25–28.72 ms`（`screenshot-9` p50 `1.25 ms` / p95 `1.38 ms`，132× 加速；10% 高命中词 `report`/`invoice` 为 `22–29 ms`）。
- **待验项**
  - macOS / Windows 实机（`npm run app:dev`）：首次无配置启动默认索引 Home 目录、SQLite 缓存二次冷启动、设置页手动移除/添加目录、深层目录增删文件自动刷新与截断提示条视觉效果。
  - 后续演进：若需要在 Windows/macOS 实现毫秒级原生事件通知，可将 `FsWatcher` 内部实现替换为 `FSEvents` / `ReadDirectoryChangesW`（外部 API 保持不变）。

### 2026-12-25 · 主搜索栏硬分割线移除

**目标**：实机截屏显示玻璃材质下搜索栏底部的 1px 实线（`border-b border-border/80`）在透明面板中显得突兀，与「搜索区 / 列表 / 底部融为一体」的既定方向相悖，去掉这条面板内最后一条硬分割线。

- **已完成**
  - `src/components/SearchBar.tsx`：移除主搜索栏容器的 `border-b border-border/80`。层级改由搜索栏自身 52px 高度与 Logo + 占位文字承担，列表内部层级仍由「收藏 / 建议」分组标题承担；底栏此前已是右下角悬浮胶囊，无其他硬分割线残留。
- **验证结果**
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css`、`npm test` `355/355`、`typecheck`、`check:ipc` `116/116`、`check:i18n` `1346` keys、`check:contrast` `550/550`）。
  - `npm run build`：已通过。
- **待验项**
  - macOS / Windows 实机（`npm run app:dev`）目视确认浅色/深色与玻璃/实色四种组合下，移除分割线后搜索栏与列表是否仍层次清晰。

### 2026-12-25 · 主面板失焦收起状态机重构（对齐 Raycast）与系统/三方截屏保活

**目标**：根治主搜索框在点击外部、桌面、菜单栏工具或独立设置窗后偶发卡死不消失、快捷键在半失焦状态下关不掉、失焦隐藏误抢回旧应用焦点等问题，同时保证系统自带截屏与各类第三方截屏工具唤起期间主面板稳稳留在前台不消失，且截屏完成后不卡死在屏幕上。

- **已完成**
  - **平台层精准识别截屏遮罩与专用截屏工具（`src-tauri/crates/platform/src/blur.rs`、`macos.rs`、`windows.rs`、`unsupported.rs`、`Cargo.toml`、`lib.rs`）**：
    - 抽出跨平台纯函数模块 `blur.rs` 并新增 5 组单测覆盖双端场景：macOS 经 `CGGetActiveDisplayList` + `CGDisplayBounds` + `CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements)` 在同一 Quartz 坐标系下识别高屏层（`layer >= 24`）覆盖任一显示器面积 ≥ 80% 的全屏截屏遮罩（自动覆盖微信、飞书、QQ、Bob 及未知三方截屏工具，同时排除本进程窗口与 `Window Server` / `Dock` / `Finder` / `Wallpaper` / `ControlCenter` / `NotificationCenter` / `Spotlight` 等系统元素），并辅以专用截屏工具清单（`screencaptureui`、PixPin、Snipaste、CleanShot X、Shottr、Xnip、iShot、Flameshot、Lightshot、Kap、Screen Studio 等，严格不将聊天软件加入进程白名单；忽略菜单栏小图标与已贴图小窗）；Windows 识别专用截屏进程（`ScreenClippingHost.exe`、`SnippingTool.exe`、`Snipaste.exe`、`PixPin.exe`、`ShareX.exe` 等）与覆盖显示器 ≥ 80% 的 `WS_EX_TOPMOST` 全屏遮罩。
    - 新增轻量化「截屏保活后收尾监听」`start_outside_dismiss_monitor` / `stop_outside_dismiss_monitor`：macOS 仅在因截屏/宽限期保留主面板时临时挂载 `NSEvent` 全局鼠标按下监听（无需辅助功能权限）与 `NSWorkspaceDidActivateApplicationNotification`（忽略截屏结束后系统自动切回旧应用，仅响应手动切去其他应用），点击面板外且截屏已结束时立即收起；Windows 同步提供同语义轻量监听线程；隐藏或重新聚焦时立即卸载、零常驻开销。
  - **主窗口状态机与原生弹窗保活（`src-tauri/src/lib.rs`、`state.rs`、`plugin.rs`、`import.rs`、`tools.rs`）**：
    - 修复 `focused_since_show` 在宽限期或截屏保活分支被提前清零导致后续永久“失聪”的根因，仅在真正 `hide_window`（及下一次 `show_window` 起始）重置。
    - `WindowEvent::Focused(false)` 触发的失焦收起改用 `hide_window(app, false, true)`，不再把焦点抢回旧应用；`Esc` 与有焦点时的热键收起保持归还焦点。
    - `toggle_window` 改为面板只要可见即隐藏（`hide_window(app, focused, true)`），修复半失焦状态下按快捷键关不掉的问题；缩短 `BLUR_GRACE` 至 `150ms` 并在宽限期保活时挂接外部收尾监听。
    - 独立设置窗 / 便签窗获得焦点时若无原生文件弹窗则自动收起主面板；移除 `lib.rs` 对 `plugin::session_active` 的无条件失焦拦截（使插件视图与主面板一致支持点外部收起）；新增 `AppState::native_dialog_depth` + `NativeDialogGuard` RAII 守卫包住 `pick_plugin_source`、`raycast_import_pick_file`、`file_roots_pick` 三处原生 `rfd` 选择框。
    - 收紧 macOS `focus_webview_with_retry`，重试前校验 `show_generation` 与窗口可见/键窗状态，避免隐藏或截屏后误抢回第一响应者。
- **已通过（自动化）**
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：全部通过（`737` 项：主包 `99/99`、`flickdash-core` `430/430` + 集成测试 `12/12`、`flickdash-geom` `10/10`、`flickdash-packages` `10/10`、`flickdash-platform` `186/186` 含 `blur::tests` `5/5`）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：通过（0 warnings）。
  - `npm run check:all && npm run build`：全绿（`eslint` 0 warnings、`check:css` `333/350`、`npm test` `355/355`、`typecheck`、`check:ipc` `116/116`、`check:i18n` `1346` keys 对齐、`check:contrast` `550/550` 通过）。
- **待验（真机）**
  - macOS（含 Rust 变更需重启外部终端 `npm run app:dev`）与 Windows：
    1. 唤起主面板后分别点击桌面、其他应用（Chrome/微信聊天窗）、菜单栏工具（如控制中心/Bob）、独立设置窗，确认主面板立刻收起且不把焦点抢回旧应用；
    2. 唤起主面板（及插件子视图）后分别触发系统截屏（`⌘⇧4`/`⌘⇧5`、`Win+Shift+S`）与第三方截屏（PixPin / Snipaste / CleanShot / 微信截屏等），确认主面板稳稳留在前台不消失；
    3. 截屏完成后，点击主面板外任意位置、按 `⌘Tab` 切去其他应用、或直接按唤起快捷键，确认主面板立刻收起不卡死；点击主面板内部则恢复正常聚焦交互；
    4. 在导入页/文件搜索根路径/本地插件选择时打开系统原生文件选择框，确认弹窗期间主面板不误消失。

### 2026-12-25 · 轻提示自适应磨砂改版、计算器智能自动填入与主面板细节打磨

**目标**：优化全局轻提示在浅色/深色主题下的自然质感与成功语义，支持计算器回车按当前焦点自动填入目标输入框（无焦点则复制），并同步完成主面板子视图间距统一、返回按钮重做、设置搜索自动选中、计算器卡片/历史与空状态升级。

- **已完成**
  - **轻提示视觉与动效（`ToastStack`）**：`src/components/ToastStack.tsx` 改为随主题自适应的清透磨砂胶囊（浅色模式浅色磨砂玻璃配细高光描边与深色文字、深色模式深灰磨砂；单行 32px 圆胶囊呼应底栏、带副标题自适应圆角卡片；与底栏右侧 16px 严格对齐；线性语义图标替代厚重底块）。独立设置窗 `src/SettingsWindowApp.tsx` 增加相对定位、`corner` 落位并修复文案重复写入标题与副标题的问题。
  - **样式预算说明**：`src/styles.css` 仅新增 `@keyframes toast-in`（9 行，总计 `333/350` 行，仍在预算内）；原因：Tailwind 内置工具类无法直接声明自定义关键帧入场曲线，组件侧配合 `motion-reduce:animate-none` 尊重系统减弱动效偏好。
  - **提示语义校准**：`src/launcher/toasts.ts` 导出 `ToastStyle`（含 `success`），并在 `src/hooks/useLauncher.ts`、`src/App.tsx`、`src/SettingsWindowApp.tsx`、`src/components/SettingsView.tsx`、`src/components/ExtensionStoreView.tsx`、`src/components/OnboardingView.tsx`、`src/components/settings/ImportPage.tsx`、`src/components/settings/ExtensionDetailPage.tsx` 中将「已复制 / 已保存 / 已添加 / 已删除 / 已安装 / 已卸载」等完成反馈统一改为 `"success"`（绿色微勾）。
  - **计算器智能填入聚焦输入框**：`src-tauri/crates/platform/src/lib.rs` / `macos.rs` / `windows.rs` 新增 `frontmost_application_pid()`，`src-tauri/crates/platform/src/selection.rs` 新增 `has_focused_text_input_for_pid()`（macOS 直接以目标外部应用 PID 调用 `AXUIElementCreateApplication(pid)`，避免后台线程访问系统级 `AXFocusedApplication` 时反调本进程 WebView 触发 macOS 主线程断言闪退，并顺手将 `selection.rs` 与 `window_ops.rs` 中 `AXUIElementSetMessagingTimeout` 签名统一修正为 `f32`；Windows 经 `GetGUIThreadInfo` 识别活动光标与编辑控件类）及纯函数单测；`src-tauri/src/state.rs` 与 `src-tauri/src/lib.rs` 在唤起面板时记录焦点状态（macOS 走后台线程探测并推送 `launcher://input-focus`，不增加唤起延迟）；`src-tauri/src/commands.rs`（主计算结果）与 `src-tauri/src/tools.rs`（新增 `clip_write_and_paste_if_focused`，供最近计算历史复用）在存在聚焦输入框时写入剪贴板、隐藏面板并自动粘贴填入，无聚焦输入框时留在面板并提示「已复制结果」；`src/components/Footer.tsx` 与 `src/App.tsx` 按焦点状态动态显示「粘贴结果 ↵ / 复制结果 ↵」，并同步补充中英文文案。
  - **剪贴板历史右侧「信息」属性栏与双栏高度修复**：`src/App.tsx` 在剪贴板视图锁定容器为一屏高度并交给左右双栏独立滚动，彻底修复右侧属性区被左侧长列表撑出窗口底边看不见的问题；`src/components/ClipboardHistory.tsx` 去掉右侧冗余内联操作按钮，重构底部「信息」交替底纹属性表（来源、类型、字符数、词数、多行时的行数、文件条目的文件数、图片条目的尺寸与大小、复制时间），并同步补齐中英文文案（1328 键对齐）。
  - **剪贴板历史预览区自适应与滚动条收口**：`src/components/ClipboardHistory.tsx` 与 `src/components/OverlayScrollbar.tsx` 隐藏左侧列表、右侧长文本预览与底部「信息」区的原生粗灰滚动条并统一改用悬停/滚动时浮现的 `OverlayScrollbar`；右侧图片预览区取消滚动条并改为绝对定位居中 + `max-h-full max-w-full object-contain` 自适应完整显示；右侧文本预览仅在长文本溢出时滚动并呈现底部渐隐遮罩；底部「信息」区限制 `max-h-[46%]` 并在溢出时支持独立滚动，切换条目时自动回顶；同步补齐 `src/__tests__/subviewFlow.test.mjs` 的 `OverlayScrollbar` 测试桩。
  - **主搜索框随选中快捷链接实时联动（Raycast 风格内联参数栏）**：`src/App.tsx`、`src/components/SearchBar.tsx`、`src/hooks/useLauncher.ts` 在主列表选中带参数的快捷链接时即时在顶栏联动展示「快捷链接标题占位 + 网站图标 + 内联参数框」，无需先按回车，且保持主输入框不卸载、无布局跳动；支持按 `Tab`、回车或直接点击参数框切入输入，空框按 `Backspace` / `Shift+Tab` / `Esc` 或空框按上下键平滑退回主列表，输入参数期间锁定列表悬停避免误切；`src/lib/quicklink.ts` 与 `src/__tests__/quicklink.test.mjs` 同步兼容 `{argument name="..."}` 与 `percent-encoded="false"` 占位符语法。
  - **同轮前期界面打磨**：统一剪贴板/文件/进程/卸载/监控/包管理/表情/笔记等子视图左右内边距对齐主列表；重做 `src/components/SearchBar.tsx` 次级页返回按钮；`src/components/SettingsView.tsx` 侧栏搜索自动切换并高亮首条匹配；新增 `src/components/CalculatorCard.tsx`、`src/lib/calculatorDisplay.ts`、`src/lib/calculatorHistory.ts` 支持双栏渐变计算卡片、可点击复制的数值速览芯片、键盘可选最近计算历史与 `⌘K` 等式复制/继续计算；新增 `src/components/ui/EmptyState.tsx` 统一主搜索空状态图标与诗意文案。
- **已通过（自动化）**
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform selection::tests`（9/9）与 `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings` 通过（0 warnings）。
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（333/350 行）、`npm test`（355/355，10k 文件搜索 P95 `8.02 ms`）、`typecheck`、`check:ipc`（112/112）、`check:i18n`（1328 keys 对齐 / 278 backend / 16 runtime）、`check:contrast`（550 graded pairs + 270 Tailwind utilities 通过）。
  - `npm run build` 成功。
- **待验（真机）**
  - macOS Dev 模式与 Windows（含 Rust 变更需重启 `npm run app:dev`）：
    1. 浅色与深色模式下分别触发提示，确认浅色下为清透浅色磨砂胶囊、深色下为深灰磨砂；
    2. 先把光标点进备忘录/浏览器/聊天输入框再唤起计算器，确认底栏显示「粘贴结果 ↵」且按回车直接填入输入框（macOS 需已授予「辅助功能」权限）；再点桌面/空白处唤起计算器，确认底栏显示「复制结果 ↵」且按回车仅复制并弹出「已复制结果」。
    3. 打开剪贴板历史分别选中图片、短文本、长文本条目，确认图片自适应完整显示且无滚动条、长文本底部有柔和渐隐且可滚动、底部「信息」区在溢出时可轻盈滚动、原生粗灰滚动条已全部隐藏。
    4. 主列表上下切换不同带参数快捷链接与应用，确认顶栏即时跟随显示「标题占位 + 网站图标 + 内联参数框」，且 `Tab`/回车/点击切入输入、`Backspace`/`Shift+Tab`/`Esc` 退回流畅。

### 2026-12-25 · 修复剪贴板历史回车未自动粘贴到目标输入框

**目标**：修复在剪贴板历史视图按回车（或点击条目、`⌘K` 主操作）时，只写回剪贴板并提示「已复制到剪贴板」、未隐藏面板并粘贴进当前目标输入框的问题。

- **已完成**
  - **前端主操作**：`src/hooks/useLauncher.ts` 的 `restoreClipAt` 在非内存模拟模式下改为调用 `clipRestoreAndPaste(clip.id)`，内存模拟模式（`tools?.memory`）保持仅调用 `clip_history({ op: "restore" })` 并提示 `launcher.clipRestored`；捕获异常并通过 `setSubviewError(errorMessage(error))` 反馈。
  - **后端隐藏与粘贴时序**：`src-tauri/src/tools.rs` 的 `clip_restore_and_paste` 在 `simulated_clipboard` 下直接返回 `error.clipboard.memory_only`；写回剪贴板后改用 `crate::hide_window(&app, true, true)`（正确隐藏 macOS `NSPanel`、清理状态并将焦点归还上一个应用），再在后台线程延迟 `80ms` 调用 `flickdash_platform::paste::paste_into_frontmost_app()`；失败时输出错误日志（不记录剪贴板内容）。
  - **macOS 唤起不抢焦点**：`src-tauri/src/lib.rs` 的 `show_window` 移除了 `NSPanel` 分支里紧跟 `panel.show_and_make_key()` 的 `window.set_focus()`（`tao` 会激活整个应用并抢走原输入框焦点），保留 `show_and_make_key()` + `focus_webview_with_retry(app)` 维持非激活面板接收键盘输入与中文输入法。
- **已通过（自动化）**
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（322/350 行）、`npm test`（355/355）、`typecheck`、`check:ipc`（111/111）、`check:i18n`（1319 keys 对齐 / 278 backend / 16 runtime）、`check:contrast`（550 graded pairs 通过）。
  - `npm run build` 成功（396 ms）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings` 通过（0 warnings）。
- **未通过 / 无关项**
  - `cargo test --manifest-path src-tauri/Cargo.toml`：98/99 通过（`tools::tests::*` 全过）；无关用例 `oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server` 返回状态码 `0`（期望 `302`），本次未改动。
- **待验（真机）**
  - macOS Dev 模式与 Windows：在目标输入框打开剪贴板历史并按回车，确认面板隐藏、焦点回到原应用且内容正确粘贴（macOS 需已授予「辅助功能」权限）；同时确认图片条目和文本条目都能正常粘贴。

### 2026-12-25 · 收藏 / 建议分组与双模排序（`⌘K` + 拖拽手柄）

**目标**：重构主面板结果分组逻辑，将空查询时的「最佳匹配」调整为「收藏（空时隐藏）→ 建议（有使用频次）→ 更多结果」，并支持 `⌘K` 动作面板与鼠标拖拽手柄两种不冲突的收藏排序方式。

- **已完成**
  - **存储与后端**：`src-tauri/crates/core/src/store.rs` 升至 `SCHEMA_VERSION = 8`，新增 `favorites` 表与 `favorites_order` 索引，实现 `favorites()`、`favorite_toggle()`、`favorites_reorder()` 及单测 `favorites_toggle_reorder_and_persist`；`src-tauri/src/commands.rs` 为 `SearchResult` 增加 `favorite` / `use_count`，空查询时前置收藏项并去重，新增 `favorites_list`、`favorite_toggle`、`favorites_reorder` 三个 Tauri 命令并在 `src-tauri/src/lib.rs` 注册。
  - **前端状态与 IPC**：`src/types.ts`、`src/ipc.ts` 接入收藏字段与接口；`src/hooks/useLauncher.ts` 维护 `favoriteIds` 并暴露 `toggleFavorite`、`reorderFavorites`（操作后刷新结果列表并提示）。
  - **动作面板（`⌘K`）**：`src/actions/registry.ts` 在 `app` / `link` / `builtin` / `plugin` 注册 `rootFavoriteProvider`，提供加入/取消收藏、上移、置顶、下移（按位置动态显示）。
  - **分组与拖拽手柄**：`src/components/ResultList.tsx` 实现空查询「收藏 → 建议 → 更多结果」分组（无收藏不显示收藏组，仅计算器等精确命中在非空查询显示「最佳匹配」），并在多项收藏时启用拖拽重排；`src/components/ResultRow.tsx` 为收藏行增加悬停可见的拖拽手柄与上下插入指示线。
  - **i18n 与测试**：同步补齐 `src/locales/zh-CN.json`、`src/locales/en-US.json` 中 10 个收藏相关键；`src/__tests__/actionRegistry.test.mjs` 新增 `rootFavoriteProvider` 单测并更新 `ROOT_PROVIDER_REGISTRY.link` 计数断言。
- **已通过（自动化）**
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline` 全绿（`flickdash` 99 / `flickdash-core` 430 / `flickdash-platform` 177 / `flickdash-geom` 10 / `flickdash-packages` 10 / 集成 12）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings` 通过（0 warnings）。
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（322/350 行）、`npm test`（355/355，10k 文件搜索 P95 `7.53 ms`）、`typecheck`、`check:ipc`（111/111）、`check:i18n`（1297 keys 对齐 / 278 backend / 16 runtime）、`check:contrast`（550 graded pairs 通过）。
  - `npm run build` 成功（311 ms）。
- **待验（真机）**
  - macOS Dev 模式与 Windows：重启 `npm run app:dev`（含 Rust 变更）后，验收空查询分组显示、通过 `⌘K` 加入/取消/上移/下移/置顶收藏、通过拖拽手柄排序、以及重启后顺序持久化。

### 2026-12-25 · 可自定义的 Esc 键行为（默认先清空搜索）

**目标**：解决在主搜索框或内置子视图输入关键词后按 `Esc` 直接关闭窗口或退出视图的问题，支持自定义 `Esc` 键行为。

- **已完成**
  - **设置项与校验**：新增 `search.escape_behavior` 设置项，支持三种模式：`clear-or-back`（默认，有搜索词时先清空并保持窗口/子视图打开，为空再返回或关闭）、`navigate-back`（直接返回上一级或关闭窗口）、`close-window`（直接关闭窗口）。同步在 `src-tauri/crates/core/src/settings.rs` 增加白名单校验与单测。
  - **键盘解析与状态接入**：在 `src/launcher/keyboard.ts` 抽离纯函数 `resolveEscapeAction()` 并在 `src/__tests__/keyboard.test.mjs` 补充单测；`src/hooks/useLauncher.ts` 读取并监听 `settings://changed` 同步更新，在 `escape()` 中按策略处理（输入法组合态、快捷链接参数取消、回退设置页保持原有优先级）。
  - **设置页与重置**：在 `src/components/settings/GeneralPage.tsx` 的「搜索」分组下新增「Esc 键行为」下拉选择器，并在 `src/components/SettingsView.tsx` 接入读取、保存与重置默认。
  - **i18n**：同步补齐 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 中的 `error.setting.invalid_escape_behavior` 及 `settings.escapeBehavior.*`。
- **已通过（自动化）**
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core settings::tests`（4/4）与 `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-core -- -D warnings` 通过。
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（322/350 行）、`npm test`（354/354）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1287 keys 对齐 / 278 backend / 16 runtime）、`check:contrast` 通过。
  - `npm run build` 成功（303 ms）。
- **待验（真机）**
  - macOS Dev 模式与 Windows：在主搜索框及剪贴板/文件等子视图中输入文本后分别按 `Esc`，并在设置页「通用 → 搜索 → Esc 键行为」切换三种模式确认即时生效。

### 2026-12-25 · 全局加载态组件 `LoadingState` 与诗意文案

**目标**：统一各子视图加载与后台刷新态，用三点交错呼吸波浪动效与诗意中文/英文文案（统一末尾省略号 `…`）替代生硬的 "Loading…" / 转圈图标，并加入 150ms 防闪烁延迟。

- **已完成**
  - **通用组件**：新增 `src/components/ui/LoadingState.tsx`，支持 `panel`（空列表居中）与 `inline`（后台刷新紧凑横排）两种变体、`delayMs` 防闪烁延迟（默认 `150ms`，慢操作可传 `0`）以及 `role="status"` / `aria-live="polite"` 无障碍属性。
  - **样式与动效**：在 `src/styles.css` 新增 `.loading-dot` 与 `@keyframes loading-dot`（6px 圆点、6px 间距、`0ms / 120ms / 240ms` 交错上浮 2px 与透明度呼吸），并适配 `prefers-reduced-motion: reduce` 与 `--c-*` 浅深色令牌。
  - **诗意词典**：更新/新增 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 中 12 组加载文案（其中常用词句采用「重拾留存片语…」），全部统一以 `…` 结尾。
  - **视图接入**：已接入 `BookmarksView`、`UninstallView`、`KillProcessView`、`SystemMonitorView`、`PackagesView`（移除 `Loader2` 改用 `inline` + `delayMs={0}`）、`ExtensionStoreView`、`FileSearch`、`ClipboardHistory` 与 `SnippetsView`。
  - **单元测试**：新增 `src/__tests__/loadingState.test.mjs`，并同步更新 `bookmarksView.test.mjs`、`fileSearch.test.mjs`、`subviewFlow.test.mjs` 的加载态 mock 与断言。
- **已通过（自动化）**
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（322/350 行）、`npm test`（352/352）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1281 keys 对齐 / 277 backend / 16 runtime）、`check:contrast`（550 graded pairs 通过）。
  - `npm run build` 成功（271 ms）。
- **待验（真机）**
  - macOS Dev 模式（Ghostty）与 Windows：在 Packages、Extension Store、书签/文件搜索等慢读取场景下确认三点呼吸动效、浅深色对比度及 `150ms` 防闪烁观感。

### 2026-12-25 · 设置页与扩展商店切换为纯 SVG 双轨微缩图标（替换 3Dicons）

**目标**：用仿 Raycast 双轨风格的纯 SVG 微缩图标替代此前引入的 3Dicons 位图（20 px 下无统一底座、边缘发糊且个别图标偏暗），实现任意尺寸锐利缩放并消除 368 KB 位图资源。

- **已完成**
  - **纯 SVG 图标库**：重写 `src/components/icons/Artwork.tsx`，保留 `ArtName`、`artOfBuiltin`、`Artwork` 对外接口；内置 25 枚 `viewBox="0 0 24 24"` 纯矢量微缩图标，使用 `useId()` 生成独立渐变 ID 避免多实例冲突。
  - **双轨视觉规范**：系统组（`general` / `shortcuts` / `advanced` / `about` / `import`）采用冷灰与石墨双色微缩道具；功能组与内置命令采用统一圆角方底渐变 + 微缩物体。同时精修 `about`（菱形徽章 `i`）、`plugins`（标准双凸一凹拼图）、`files`（右下角放大镜加粗）。
  - **移除 3Dicons 引用与登记**：代码已不再引用 `src/assets/icons/3dicons/*.png`；`docs/THIRD_PARTY.md` 已移除 3Dicons 条目。
  - **待用户手动清理**：受仓库禁止批量删除与删除目录规则限制，`src/assets/icons/3dicons/`（25 张 PNG）与 `scripts/fetch-3dicons.mjs` 尚未从磁盘移除，请用户手动删除。
- **已通过（自动化）**
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（298/350 行）、`npm test`（349/349）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1276 keys 对齐）、`check:contrast` 通过。
  - `npm run build` 成功（354 ms，`dist/assets/` 不再包含任何 3Dicons PNG）。
  - `rg -n "3dicons|fetch-3dicons" src` 无残留引用。
- **待验（真机）**
  - macOS Dev 模式（热更新生效）：浅色与深色主题下设置页侧边栏、各分页页头与扩展商店卡片的 20/30/34 px 锐利度与配色观感。
  - Windows：同款 SVG 图标在各尺寸与高 DPI 下的表现。

### 2026-12-25 · 快捷链接弹窗表单（方案 A）与主窗口创建/编辑/复制

**目标**：设置页快捷链接的单行内联表单把标题、URL 和两个按钮挤在同一行，长链接（如 `{argument}`）被截断且无法用方向键在控件间直观切换。按方案 A 改为可复用的窗口内居中弹窗 `QuicklinkFormDialog`，并在主窗口补齐「新建快捷链接」内置命令与原位编辑（`⌘E`）/ 复制（`⌘D`）动作。

- **已完成**
  - **可复用弹窗组件**：新增 `src/components/QuicklinkFormDialog.tsx`，两行全宽输入（名称 + URL，不再截断），自动聚焦标题框，`↑`/`↓` 在两个输入框间切换，`Tab`/`Shift+Tab` 正常循环，`⌘↵`（Windows `Ctrl+↵`）保存，`Esc` 取消且不关闭外层窗口；打开时接入 `openEditor()` 防止外层接管按键。
  - **设置页替换**：`src/components/settings/QuicklinksSettingsPage.tsx` 移除原单行内联表单，改用 `QuicklinkFormDialog`；`src/components/SettingsView.tsx` 补齐 `duplicatingLink` 状态、`saveLink(nextTitle?, nextTarget?)` 直传参数与 `⌘K` 菜单「复制快速链接（`⌘D`）」动作。
  - **主窗口命令与原位动作**：`src-tauri/src/state.rs` 注册内置命令 `create-quicklink`，`src-tauri/src/commands.rs` 发射 `launcher://create-quicklink`；`src/actions/registry.ts` 将 `link-edit`（`⌘E`）改为原位弹窗编辑并新增 `link-duplicate`（`⌘D`）；`src/App.tsx` 监听事件并挂载 `QuicklinkFormDialog`，打开时拦截外层 `launcherOnKeyDown`。
  - **i18n**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `action.duplicateLink`、`builtin.create-quicklink.title`、`builtin.create-quicklink.description`。
- **已通过（自动化）**
  - `cargo check --manifest-path src-tauri/Cargo.toml --offline` 通过。
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（298/350 行）、`npm test`（349/349，含 `actionRegistry.test.mjs` 新增原位编辑与复制用例）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1276 keys 对齐，277 backend keys）、`check:contrast`。
  - `npm run build` 构建成功。
- **待验（真机）**
  - macOS / Windows（Ghostty Dev 模式）：在设置页点击「新建 / 编辑 / 复制快捷链接」验证弹窗布局、长 URL 完整显示、`↑`/`↓`/`Tab` 切焦点、`Esc` 取消、`⌘↵` 保存；在主面板搜索「新建快捷链接」打开弹窗创建，对已有快捷链接按 `⌘E` 编辑、`⌘D` 复制并确认列表刷新。
- **后续可选**
  - 「用其他浏览器打开（`Open With... ⇧⌘O`）」待后端补齐指定应用打开 URL 的 IPC 后接入。

### 2026-12-25 · 设置页改用 3Dicons 立体图标（第一版）

**目标**：把设置窗口的图标换成带质感的彩色立体图标（对齐 macOS「系统设置」侧边栏的观感），取代原来线性描边的 `lucide` 图形。

- **已完成**
  - **素材来源**：确认 3Dicons 免费集（`3dicons.co`，`3dicons.org` 已不可达）采用 CC0 1.0，可商用、可修改、无需署名；免费可用规格为 60/400 px 的 `clay` / `gradient` / `color` 三种风格，`premium` 与 800 px 以上属付费内容，未使用。
  - **抓取脚本**：新增 `scripts/fetch-3dicons.mjs`，从站点公共存储桶下载 25 个图标（`color` 风格、400 px），用 ffmpeg 抠掉白底并缩放为 128 px 透明 PNG，输出到 `src/assets/icons/3dicons/`（合计约 368 KB）。脚本自带图标清单表，可重复执行。
  - **前端接线**：新增 `src/components/icons/Artwork.tsx`（`Artwork` 组件 + `artOfBuiltin` 映射）；`src/components/SettingsView.tsx` 的侧边导航改用立体图标（20 px，替换原先的彩色底块 + `lucide` 图形），`sectionArt()` 负责分区到图标的映射，删除随之失效的 `SectionIcon` / `sectionIconColor`；`src/components/settings/Controls.tsx` 的 `SettingsArtTile` 改用立体图标（24/28/34 px），影响文件、书签、片段、包、导入、剪贴板、窗口布局等分页页头。
  - **扩展商店**：`src/components/ExtensionStoreView.tsx` 的卡片补齐 Tailwind 样式（此前 `store-card` / `store-icon` 等 class 在 `src/styles.css` 中并无定义，列表实际是裸排版），图标位由扩展名首字母换成立体图标；扩展自带 artwork 的支持留待后续。
  - **许可登记**：`docs/THIRD_PARTY.md` 的「随包数据」表登记 3Dicons 的来源、版本、许可与处理方式。
- **已通过（自动化）**
  - `npm run typecheck`、`npm run lint`（`eslint --max-warnings=0`）、`npm run check:css`（298/350 行）、`npm run check:all` 全绿（`npm test` 338/338、`check:ipc` 108/108、`check:i18n` 1273 keys 对齐、`check:contrast` 通过）、`npm run build`（`dist` 约 1.2 MB）。
  - 本批未改动 Rust 代码，`cargo test` / `cargo clippy` 结果沿用上一批记录。
- **待验（真机）**
  - macOS Dev 模式（`npm run app:dev`）：设置窗口侧边栏与各分页页头的图标观感、深色主题下的白边/暗边表现、20 px 小尺寸下的辨识度。
  - Windows：设置窗口与扩展商店的同款表现。
- **后续可选**
  - 结果行（24 px）当前仍沿用自绘的彩色块 `BuiltinIcon`，是否也换成立体图标待定（需先解决与行内其它小图标的风格统一）。
  - 扩展 artwork：给扩展清单加可选 `icon` 字段，由扩展自带图标（对齐 Raycast 做法），商店卡片优先使用。

### 2026-12-25 · 设置页内联编辑器的键盘链路（ESC 取消 / ⌘↵ 保存）

**目标**：设置页的行内编辑（快捷链接标题与地址、剪贴板排除应用、行内别名、快捷键录制）此前只能靠鼠标点「取消」退出，且全局 ESC 处理器会先一步吞掉 ESC，导致编辑器无法用键盘退出。改为「ESC 取消编辑并回到该行 → 继续用上下键浏览列表 → ⌘↵ 保存」的键盘链路。

- **方案取舍**：不采用 Raycast 那种「另开一个大窗口编辑」的形态。Flickdash 设置页是稠密的原生列表，且已统一遵循 `⌘K` 动作面板规范；为每类编辑再开窗口会引入多窗口焦点与生命周期成本，也打断「一页一键盘」的流。改为沿用行内表单，但补齐 Raycast 的两处键盘约定：`ESC` 取消、`⌘↵` 确认（Windows 为 `Ctrl+↵`），并在按钮上直接显示按键提示。若日后要做图标 / 标签 / 打开方式这类多字段表单，再单独升级为大窗口。
- **已完成**
  - **编辑器占用键盘**：新增 `src/settings/editorFocus.ts`（`openEditor()` / `isEditorOpen()` / `subscribeEditorFocus()`，带引用计数的开关函数，重复释放安全），供深处树里的编辑器（行内别名、快捷键录制）向页面汇报状态。
  - **ESC 优先级链**：设置页全局按键处理新增 `editorOpen` 分支——编辑器打开时全局不再接管 ESC 与方向键，ESC 由编辑器自己取消；编辑器关闭后键盘自动回到右侧列表（`focusZone` 复位为 `content`）。完整链路为「行内编辑器 → 右侧列表 → 左侧导航 → 关闭窗口」。
  - **行内表单补键盘**：`QuicklinksSettingsPage`（标题 + 地址）与 `ClipboardSettingsPage`（排除应用）把 `ESC` / `Enter` 处理从单个输入框上移到表单容器，两个字段都能取消与保存；`Enter` 与 `⌘↵` 均触发保存。
  - **行内触发器**：`AliasTrigger` 与 `HotkeyTrigger` 登记为编辑器，`ESC` 取消编辑 / 停止录制；两者的按钮不再 `stopPropagation`，点击行内「添加别名 / 录制快捷键」也会选中所在行。
  - **按键提示可见**：保存按钮旁显示 `⌘↵`（Windows `Ctrl+↵`）、取消按钮旁显示 `Esc`（`fd-kbd` 样式，无新增 i18n 文案，词典零改动）。
- **已通过**
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`、`npm test`（348/348，含新增 `src/__tests__/editorFocus.test.mjs` 4 项）、`typecheck`、`check:ipc`、`check:i18n`（1273 keys 对齐）、`check:contrast`。
  - `npm run build` 构建成功。
- **待验**
  - macOS 实机（Ghostty Dev 模式）：快捷链接行内编辑中按 `ESC` 取消后，行选中仍在且 `↑`/`↓` 继续在列表内移动；`⌘↵` 保存生效；行内别名编辑 ESC 取消不落库；快捷键录制 ESC 退出录制。Dev 窗口当时正被并行的图标改造占用，需在改动收敛后复测。
  - Windows 端：`Ctrl+↵` 保存与 `Esc` 取消。

### 2026-12-25 · 设置页左右分栏键盘接力（点右侧条目 → 上下键滚动右侧 → ESC 回到左侧）

**目标**：设置页此前右侧内容只能靠鼠标点选，选中左侧导航后上下键仍然只作用于左侧。改为「点右侧某一项 → 上下键在右侧内容里上下移动 → ESC 退回左侧导航」的接力式键盘操作。

- **已完成**
  - **焦点归属显式化**：新增 `src/settings/contentNavigation.ts`，定义 `SettingsFocusZone`（`nav` / `content`）、`nextContentRowId()`（按 `data-row-id` 行序求下一行，首尾不循环）与 `isTextEntryTarget()`（输入框 / 下拉 / 可编辑区自行保留键盘）。
  - **设置页接管键盘**：`src/components/SettingsView.tsx` 新增 `focusZone` 状态与 `pageRef`；点击任意命令行（`CommandListCard` 行）即 `handleRowSelect()` 选中该行并把焦点交给右侧；`↑` / `↓` 在右侧按行移动选中并 `scrollIntoView`；`ESC` 把焦点交还左侧导航（并 `stopPropagation`，避免被设置窗口 / 面板的「ESC 关闭」逻辑吞掉）。
  - **不越界规则**：文本框、下拉框、可编辑区内的按键不劫持；快捷键录制中（`HotkeyTrigger` 已 `preventDefault`）的按键不劫持；动作面板 / 筛选下拉打开时不接管；左侧导航用方向键换页时自动回到 `nav` 焦点并清空行选中。
  - **视觉提示**：新增 `SET_NAV_ITEM_FOCUSED`（`ring-1 ring-inset ring-primary/45`），键盘在左侧时给当前导航项描一圈细环；右侧选中行沿用既有 `bg-accent` 高亮。未新增任何用户可见文案，i18n 词典零改动。
- **已通过**
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（298/350 行）、`npm test`（344/344，含新增 `src/__tests__/contentNavigation.test.mjs` 6 项）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1273 keys 对齐）、`check:contrast`。
  - `npm run build` 构建成功。
  - macOS 实机（Ghostty Dev 模式，独立设置窗口）：点击右侧 `FSNotes` 行 → `↓` 选中移动到 `Raycast`（左侧导航细环消失）→ `ESC` 回到左侧（细环回到「应用」项，窗口未关闭）→ `↓` 切到「剪贴板历史」→ 再按 `ESC` 关闭窗口（保持原有关闭行为）。
- **待验**
  - Windows 端实机走查同一套接力操作（含 `ESC` 与设置窗口关闭的先后关系）。
  - 其余列表页（快捷键 / 剪贴板历史 / 快捷链接 / 文本片段 / 文件搜索 / 窗口布局 / 书签 / 扩展详情）在右侧方向键下的逐页手感。

### 2026-12-25 · 列表密度、Raycast 风格图标与真实窗口分屏接线

**目标**：按 Raycast 新版对齐列表密度与图标质量，并把「窗口分屏」从模拟预览接到真实系统窗口操作。

- **已完成**
  - **列表密度收紧**：主面板行高 `46px → 38px`、图标 `30px → 24px`、搜索栏 `58px → 52px`、底栏 `52px → 46px`，同一屏可显示的行数由 6 行提升到约 8 行（含 2 个分组标题）。改动落在 `src/components/ResultRow.tsx`、`src/components/ResultList.tsx`、`src/components/SearchBar.tsx`、`src/components/Footer.tsx`、`src/App.tsx` 与 `src/styles.css` 的 `.row` / `.row-icon` 共享样式上，所有子视图同步生效。
  - **内置命令图标重做**：新增 `src/components/icons/BuiltinIcons.tsx`，为 18 个内置命令手绘应用级 SVG 图标（圆角彩色底板 + 专属图形 + 高光描边），替换原先「Lucide 细线图标压在渐变方块上」的占位感做法；`src/components/ResultRow.tsx` 的内置命令行与设置页（剪贴板 / 书签 / 文件 / 片段 / 窗口布局 / 包管理 / 导入）均改用该图标。
  - **子视图图标清理**：剪贴板历史的 `T` / `↗` / `@` / `</>` / `📄` / `▣` 换为 Lucide 线性图标（`FileText`、`Link2`、`Mail`、`Code2`、`File`、`Image`）；书签、片段、文件、窗口布局预览、进程、监控、卸载页的 `↗` / `✂` / `/` / `PID` / `↓` / `⇄` / `◫` 同步替换。
  - **设置页图标风格**：去掉厚重高饱和渐变底板，改为柔和浅底 + 细描边 + 语义色线性图标（`src/components/settings/styles.ts`），分屏命令另按语义匹配 `PanelLeft` / `PanelRight` / `Maximize2` / `Columns3` 等图标。
  - **真实窗口分屏接线**：`src-tauri/crates/platform/src/window_ops.rs` 在 macOS 侧补齐 `kCGWindowOwnerPID` 采集与 `AXUIElementSetAttributeValue` 实现（按 size → position → size 顺序落位，CoreFoundation 引用用 RAII 释放），保留 `AXIsProcessTrusted` 权限校验；`src-tauri/src/window_bridge.rs` 新增 `apply_active_layout_command`；`src-tauri/src/commands.rs` 的 `window_layout_apply` 在 `dry_run: false` 时对前台窗口真实执行，不传或 `dry_run: true` 时维持原有安全预览。覆盖左右/上下半屏、四角四分屏、最大化、还原、居中、三分屏与三分之二、上下屏等 18 个预设。
- **已通过（自动化）**
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace`：`flickdash` 99、`flickdash-core` 429 + 7 + 5、`flickdash-geom` 10、`flickdash-packages` 10、`flickdash-platform` 177 全绿。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets -- -D warnings`（0 warnings）。
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（298/350 行）、`npm test`（338/338）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1273 keys 对齐）、`check:contrast`。
  - `npm run build` 构建成功。
  - 内置图标在 24px 实际行高下逐个渲染核对（Playwright 截图），无糊边、无裁切。
- **待验（真机）**
  - macOS：需在「系统设置 → 隐私与安全性 → 辅助功能」授权后，实测 `window.left-half` 等命令真实移动/缩放前台窗口（含跨屏与非整数缩放显示器）。
  - Windows：`SetWindowPos` 适配已存在但未在真机验证；Windows 端真实分屏入口仍需接入。
  - 图标在浅色 / 深色两套主题下的观感需真机确认。
- **后续可选**
  - 面板内执行 `window.*` 命令时把 `dry_run` 切到 `false`，实现按回车 / 快捷键直接分屏。
  - 应用类结果的真实 `.icns` 图标已由后端提取，若个别应用仍回退为字母块，可再补抽取兜底。

### 2026-12-25 · 桌面悬浮便签一期 MVP（`Notes`）

**目标**：实现类似 Raycast Notes 的桌面置顶悬浮便签一期功能，含独立悬浮窗、SQLite 持久化、主面板双栏搜索视图与 4 个内置命令。

- **已完成**
  - **核心层与存储**：新增 `src-tauri/crates/core/src/notes.rs`（`Note`、日期校验 `validate_daily_date`、首行标题派生 `derive_note_title`、大小写无关检索 `search_notes` 及 4 条单测）；`src-tauri/crates/core/src/store.rs` 升至 `SCHEMA_VERSION = 7`，新增 `notes` 表（含 `pinned DESC, updated_at DESC` 索引及 `daily_date` 唯一部分索引）及 CRUD/每日便签接口。
  - **悬浮窗口与 IPC**：新增 `src-tauri/src/note_window.rs`（无边框透明置顶可拖动窗口，macOS 启用 `set_visible_on_all_workspaces(true)`，复用 `material::apply_to_window`）；`src-tauri/capabilities/default.json` 授权 `"note"` 窗口；`src-tauri/src/state.rs` 与 `src-tauri/src/commands.rs` 新增 4 个内置命令（`notes`、`search-notes`、`create-note`、`create-daily-note`）与 9 个 IPC 命令（`notes_list`、`note_get`、`note_create`、`note_create_daily`、`note_update`、`note_set_pinned`、`note_delete`、`note_open`、`note_close`），变更广播 `notes://changed`。
  - **前端界面与 i18n**：新增 `src/lib/notes.ts`、`src/NoteWindowApp.tsx`（顶部拖动、关闭/最小化/置顶开关、标题、右上角 `⌘` 动作菜单 / 列表切换 / `+` 新建、300ms 防抖自动保存、底部字符/词数点击切换、`T` 字号循环）与 `src/components/NotesView.tsx`（`已置顶 / 今天 / 更早` 分组 + 右侧预览与信息栏）；`src/main.tsx` 接入 `?window=note` 路由；`src/launcher/subviews.ts`、`src/hooks/useLauncher.ts`、`src/App.tsx` 接入 `notes` 子视图及根级 `⌘K` 动作面板；`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐全部词条。
- **已通过（自动化）**
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline --no-fail-fast`：`flickdash` 99、`flickdash-core` 429 + 7 + 5、`flickdash-geom` 10、`flickdash-packages` 10、`flickdash-platform` 177 全绿。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`（0 warnings）。
  - `npm run check:all` 全绿：`eslint --max-warnings=0`、`check:css`（298/350 行）、`npm test`（338/338）、`typecheck`、`check:ipc`（108/108）、`check:i18n`（1273 keys 对齐）、`check:contrast`。
  - `npm run build`（`dist` 构建成功，311ms）。
- **待验（真机）**
  - macOS Dev 模式（`npm run app:dev`）：悬浮便签跨 Space 置顶观感、顶部拖动、中文输入法 IME、300ms 自动保存、字符/词数切换、`Search Notes` 双栏预览与 `⌘K` 动作。
  - Windows：置顶悬浮窗、`skipTaskbar`、透明度/材质与全部交互待真机验证。
- **后续可选（二期）**
  - Markdown / 富文本编辑器、`note-<id>` 多窗口同时贴桌面、独立全局快捷键、窗口位置持久化及屏外坐标回落。

### 2026-12-25 · 彻底拆离 `flickdash-core` 与 `flickdash-platform`（新增 `flickdash-packages`）

**目标**：消除 `flickdash-platform` 对 `flickdash-core` 的唯一反向依赖，让 `core` 与 `platform` 保持零直接依赖、平级独立，并恢复 macOS 本机对 `flickdash-platform` 的 Windows 跨目标检查。

- **已完成**
  - 新增零 C 依赖共享 crate `src-tauri/crates/packages/`（`flickdash-packages`，仅依赖 `serde_json`），将原 `src-tauri/crates/core/src/packages.rs` 的纯数据模型与输出解析函数迁入 `src-tauri/crates/packages/src/lib.rs`。
  - `src-tauri/Cargo.toml` 注册 workspace 成员 `crates/packages` 并供宿主依赖；`src-tauri/crates/core/src/lib.rs` 移除 `pub mod packages;` 并删除旧文件 `src-tauri/crates/core/src/packages.rs`。
  - `src-tauri/crates/platform/Cargo.toml` 将依赖从 `flickdash-core` 改为 `flickdash-packages`；同步更新 `src-tauri/crates/platform/src/packages.rs` 与 `src-tauri/src/packages.rs` 的导入路径。
  - 依赖图：`flickdash-geom` / `flickdash-packages`（纯 Rust、无 C 库）← `flickdash-core` 与 `flickdash-platform`（零互依赖）← `flickdash`（Tauri 宿主）。
- **已通过（自动化）**
  - `cargo test -p flickdash-packages -p flickdash-platform --lib --offline`：`flickdash-packages` 10 passed、`flickdash-platform` 177 passed。
  - `cargo clippy -p flickdash-packages -p flickdash-platform -p flickdash --all-targets --offline -- -D warnings`（0 warnings）。
  - `~/.cargo/bin/rustup run stable cargo check -p flickdash-platform --target x86_64-pc-windows-msvc --offline`（3.05s 全绿，不再被 `libsqlite3-sys` 拦住）。
- **待验（真机 / CI）**
  - Windows CI / 真机完整编译与 `app_control` / `packages` 联调。

### 2026-12-25 · 应用生命周期动作与注册阶段类型隔离（第三批）

**目标**：补齐 `app` 的运行状态探测及 Hide / Quit / Force Quit / Restart 动作，并将 `src/actions/registry.ts` 升级为注册阶段按类型分桶隔离（`ROOT_PROVIDER_REGISTRY`）。

- **已完成**
  - **平台层生命周期 API**：`src-tauri/crates/platform/src/lib.rs` 导出 `is_application_running`、`hide_application`、`quit_application`、`restart_application`；`macos.rs` 基于 `NSWorkspace::runningApplications` 实现（匹配 `bundleIdentifier` 或 `bundleURL.path`）；`windows.rs` 基于 `processes::list_processes` / `kill_process` 按进程名主干实现（`hide_application` 返回 `Unsupported`）；`unsupported.rs` 补齐占位。
  - **Tauri 命令与详情**：`src-tauri/src/commands.rs` 的 `CommandDetails` 新增 `isRunning`，并新增 `app_control(id, action)`（按索引校验 ID，不接受前端传入任意路径），已在 `src-tauri/src/lib.rs` 注册。
  - **注册阶段类型隔离**：`src/actions/registry.ts` 将原本的扁平 `ROOT_PROVIDERS` 改为 `ROOT_PROVIDER_REGISTRY: Record<CommandKind, Array<ActionProvider<RootContext>>>`；`app` 独享 `[rootAppProvider, rootAppLifecycleProvider, rootPackageLinkProvider]`，`link` / `snippet` / `calculator` / `builtin` / `plugin` 各用独立桶，添加或修改某类动作不会串到其他类型。
  - **前端接线与国际化**：`src/ipc.ts` 新增 `AppControlAction` / `appControl`；`src/App.tsx` 接入 `controlApp`；`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `action.hideApp` / `quitApp` / `forceQuitApp` / `restartApp` 等文案与 `error.app.*` 错误码；`src/__tests__/actionRegistry.test.mjs` 新增运行中/未运行差异与分桶隔离断言（共 7 条）。
- **已通过（自动化）**
  - `cargo check -p flickdash --offline`、`cargo clippy -p flickdash -p flickdash-platform --all-targets --offline -- -D warnings`（0 warnings）。
  - `npm run typecheck`、`npm test`（338/338，注：`fileSearch.test.mjs` 在与 Rust 编译并行时曾偶发超限，单独复跑 P95 17.13 ms 通过）。
  - `npm run check:i18n`（2 locales, 1219 keys aligned, 260 backend keys, 16 runtime keys resolved）。
  - `npm run check:ipc`（98 invoked / 98 registered / 26 imported types）。
- **待验（真机 / CI）**
  - macOS（Ghostty Dev 模式重启后）：对正在运行的应用按 `⌘K` 验证显示 `隐藏应用` / `重启应用` / `退出应用` / `强制退出应用` 并实测行为；对未运行的应用验证这 4 项不出现。
  - Windows：本机跨目标检查 `~/.cargo/bin/rustup run stable cargo check -p flickdash-platform --target x86_64-pc-windows-msvc --offline` 因 `flickdash-platform` 依赖 `flickdash-core` -> `libsqlite3-sys` 在 macOS 缺少 MSVC `stdlib.h` 而停在第三方 C 编译阶段（与此前 `ring` 环境限制一致），需在 Windows CI / 真机编译并验证 `app_control`（`quit` / `forceQuit` / `restart`）。
- **下一步**
  - 一并真机验收第一、二、三批 `⌘K` 动作面板体验。

### 2026-12-25 · 通用按类型动态动作注册表（第一批 + 第二批）

**目标**：重构 `⌘K` 动作面板，按条目类型动态显示不同动作、支持快捷键派发与关键词过滤，并打通根列表 `app` ↔ 包管理更新联动。

- **已完成**
  - **后端懒加载元数据**：`src-tauri/src/commands.rs` 新增 `CommandDetails` 与 `command_details(id)` 只读命令（已在 `src-tauri/src/lib.rs` 注册），仅在打开 `⌘K` 时查询 `path` / `bundleId` / `target` / `action` / `extension` / `command` / `uninstallId`，不触碰主搜索 `search` 路径与 1 万条延迟预算。
  - **通用动作注册表**：新增纯逻辑模块 `src/actions/registry.ts`，实现 `ActionContext` 判别联合、`buildActionsForContext`、`ROOT_PROVIDERS`（含叠加式 `rootPackageLinkProvider`）、`normalizeAppToken`、`findMatchingPackage`（含 macOS cask 双向包含匹配，如 `Downie 4` ↔ `downie`）与 `formatPackageUpgradeCommand`。
  - **动作面板与契约**：`src/interaction/contract.ts` 扩展 `ActionSection`（`primary` / `item` / `copy` / `manage` / `page` / `app` / `destructive` / `danger`）；`src/components/ActionPanel.tsx` 新增 `ActionHotkey`、`keywords`、`matchesActionHotkey`，支持面板打开时直接触发带修饰键的动作快捷键（忽略 IME 组合输入）。
  - **前后端联动与视图收口**：`src/ipc.ts` 新增 `CommandDetails` / `commandDetails`；`src/hooks/useLauncher.ts` 暴露 `allPackageRows` 与 `openPackagesView`；`src/App.tsx` 移除大段 `if/else` 改为调用注册表，复用 `ConfirmDialog` 做根列表卸载应用 / 删除快速链接二次确认，并补齐 `uninstall` / `processes` / `packages` 面板标题；`packages` 视图新增「复制升级命令」与「复制包 ID」。未改动 `src/styles.css`。
  - **国际化与测试**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `action.*` 与 `packages.action.copyCommand` / `copyId` 等 30 个键；新增 `src/__tests__/actionRegistry.test.mjs`（6 条用例）。
- **已通过（自动化）**
  - `cargo check -p flickdash --offline`、`cargo clippy -p flickdash --all-targets --offline -- -D warnings`（0 warnings）。
  - `npm run typecheck`、`npm test`（337/337）。
  - `npm run check:i18n`（2 locales, 1206 keys aligned, 255 backend keys, 16 runtime keys resolved）。
  - `npm run check:ipc`（97 invoked / 97 registered / 26 imported types）。
  - `npm run build`（CSS 79.45 kB / gzip 13.41 kB，JS 697.32 kB / gzip 203.58 kB）。
- **待验（真机）**
  - macOS（Ghostty Dev 模式重启后）：在根列表分别选中应用（如 Downie 4）、Quicklink、片段、计算器、内置命令按 `⌘K` 验证动作差异、快捷键触发（`⌘↵` / `⌘⇧C` / `⌘⌥C` / `⌘E` / `⌘,`）与删除/卸载二次确认；先打开一次「包管理」缓存快照后，回到根列表对可更新应用按 `⌘K` 验证「通过 Homebrew 更新」与「在包管理中查看」联动。
  - Windows：验证 `action.revealInExplorer`、快捷键提示与 `winget`/`scoop`/`choco` 命令复制。
- **下一步**
  - 第三批：在 `src-tauri/crates/platform/` 补双端应用运行状态探测及 Hide / Quit / Force Quit / Restart 动作。

### 2026-12-25 · 内置包管理器视图（Homebrew / winget / scoop / Chocolatey）

**目标**：按 `docs/PACKAGES_PLAN.md` 落地内置包管理器视图（只读采集 + 终端执行写操作），支持多 provider 并存、疑似重复标记与设置页锁定单一 provider。

- **加载性能与视觉优化（同日追加）**
  - 实测本机 `brew` 耗时：`brew --version` 0.06s、`brew outdated --json=v2`（加 `HOMEBREW_NO_AUTO_UPDATE=1`）1.09s、`brew missing` 0.62s、`brew cleanup -n` 1.65s。此前未禁自动更新且串行执行，首次加载易卡顿。
  - `src-tauri/crates/platform/src/packages.rs`：新增 `run_with_timeout_env`，对 `brew` 传入 `HOMEBREW_NO_AUTO_UPDATE=1` 与 `HOMEBREW_NO_ENV_HINTS=1`，并用 `std::thread::scope` 并行执行 `outdated` / `missing` / `cleanup -n`。
  - `src/hooks/useLauncher.ts`：再次打开「包管理」时不清空已有快照，改为先展示缓存并在后台静默刷新。
  - `src/components/PackagesView.tsx`：重做为 3 张概览卡（可更新 / 依赖缺失 / 可清理空间）+ 首次加载骨架屏与旋转加载指示 + 分类图标徽标与状态胶囊（formula / cask / program、疑似重复）；未改动 `src/styles.css`。
  - `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `packages.summary.*`、`packages.refreshing`、`packages.loadingHint`、`packages.emptyHint`、`packages.listHeading`。
  - 已通过：`cargo test -p flickdash-platform --lib --offline packages`（4/4）、`cargo clippy -p flickdash-platform --all-targets --offline -- -D warnings`、`npm run typecheck`、`npm run check:i18n`（1176 keys aligned）、`npm run check:contrast`（0 below AA）、`npm run build`。

- **已完成**
  - **Core 纯逻辑**：新增 `src-tauri/crates/core/src/packages.rs`（已在 `src-tauri/crates/core/src/lib.rs` 导出），实现 `Provider`、`PackageKind`、`PackageState`、`PackageRow`、`select_providers`、`package_id_is_safe`、`normalize_identity`、`mark_duplicates` 及 `brew outdated --json=v2`、`brew missing`、`brew cleanup -n`、`winget list --upgrade-available`、`scoop status`、`choco outdated --limit-output` 的纯函数解析器与单测。同时修复 `parse_brew_cleanup` 中 2 处 clippy 告警（`match_single_binding`、`unnecessary_min_or_max`）。
  - **设置校验**：`src-tauri/crates/core/src/settings.rs` 新增 `packages.provider`（`auto` / `brew` / `winget` / `scoop` / `choco`）校验与错误码 `error.setting.invalid_packages_provider`。
  - **平台层**：新增 `src-tauri/crates/platform/src/packages.rs`（已在 `src-tauri/crates/platform/src/lib.rs` 导出；`flickdash-platform` 新增依赖 `flickdash-core`），实现带超时的 `detect_providers`、`collect`、`provider_command`（ID 白名单防注入）与 `run_action`（macOS 通过 `osascript` 调用 Terminal，Windows 优先 `wt.exe` 回退 `cmd.exe`）。
  - **Tauri 命令与入口**：新增 `src-tauri/src/packages.rs`（`packages_snapshot`、`packages_providers`、`packages_action`），在 `src-tauri/src/lib.rs` 注册；`src-tauri/src/state.rs` 新增 `PACKAGES_PROVIDER_SETTING` 与内置命令 `packages`；`src-tauri/src/commands.rs` 接入 `launcher://packages` 分发。
  - **前端视图与筛选**：`src/ipc.ts`、`src/launcher/subviews.ts`、`src/hooks/useLauncher.ts`、`src/components/PackagesView.tsx`、`src/App.tsx`、`src/components/Footer.tsx` 接入 `packages` 子视图、搜索过滤、回车终端升级、`⌘K` 动作（升级 / 全部升级 / 健康检查）以及右上角 `⌘P` 下拉筛选（全部 / 各已装 provider / 疑似重复）。未新增 `src/styles.css` 规则。
  - **设置页**：`src/settings/settings.ts`、`src/components/settings/PackagesSettingsPage.tsx`、`src/components/SettingsView.tsx` 新增「包管理」设置页，支持锁定单一 provider（默认「全部」= 自动扫描）并展示本机已检测到的包管理器与版本。
  - **国际化**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `builtin.packages.*`、`launcher.placeholder.packages`、`footer.upgrade`、`packages.*`、`error.packages.*`、`error.setting.invalid_packages_provider`、`settings.nav.packages`、`settings.page.packages.*`。
- **已通过（自动化）**
  - `cargo test -p flickdash-core --lib --offline packages`（10 passed，0 failed）。
  - `cargo test -p flickdash-platform --lib --offline packages`（4 passed，0 failed）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`（0 warnings）。
  - `npm run typecheck`、`npm run build`（CSS 78.10 kB / gzip 13.22 kB，JS 682.24 kB / gzip 200.81 kB）。
  - `npm test`（330/330）。
  - `npm run check:i18n`（2 locales, 1167 keys aligned, 255 backend keys, 16 runtime keys resolved）。
  - `npm run check:ipc`（96 invoked / 96 registered / 26 imported types）。
  - `npm run check:contrast`（550 graded pairs, 0 below AA；Tailwind 270 对全部通过）。
- **待验（真机）**
  - macOS（Ghostty Dev 模式重启后）：搜索「包管理 / brew」进入视图，核对 Homebrew 版本、可更新 formula/cask、`brew missing` 依赖缺失条目与 `brew cleanup -n` 空间汇总；测试回车与 `⌘K` 在 Terminal 中打开 `brew upgrade` / `brew reinstall` / `brew doctor`；测试 `⌘P` 筛选与设置页「包管理」切换锁定模式。
  - Windows：真机验证 `winget`、`scoop`、`choco` 探测、本地化表格解析、多 provider 疑似重复标记、`wt.exe` / `cmd.exe` 打开终端执行，以及设置页锁定单一 provider。
- **下一步**
  - 按 `docs/PACKAGES_PLAN.md` 后续批次评估：后台轮询 + 主搜索列表可更新徽标。

### 2026-12-25 · 主搜索框内联文本片段展开

**目标**：在主搜索框输入完整片段关键词（如 `::docs`）时，直接展开为片段正文并定位光标，回车复制搜索框中的当前文本。

- **已完成**
  - 后端新增 `clip_write` 命令（`src-tauri/src/commands.rs` 并在 `src-tauri/src/lib.rs` 注册），支持将搜索框当前文本写入系统剪贴板（含 1 MiB 长度上限校验与 `error.clipboard.*` 错误码）。
  - `src/ipc.ts` 新增 `clipWrite`；`src/lib/snippetSearch.ts` 新增纯函数 `exactSnippetTrigger`（仅完整关键词命中，忽略大小写与首尾空白）与 `caretOffset`（按字符计算光标偏移并转为 UTF-16 索引）。
  - `src/hooks/useLauncher.ts` 接入内联展开逻辑：根视图非组合输入状态下命中完整关键词时调用 `snippetExpand(keyword, false)` 将展开正文写入搜索框并定位光标；按 Enter 时直接复制搜索框当前内容。
  - `src/locales/zh-CN.json`、`src/locales/en-US.json` 同步补齐 `launcher.snippetExpanded`。
  - `src/__tests__/snippetSearch.test.mjs` 新增 2 条用例，覆盖完整关键词触发与字符级光标偏移（含 emoji 与中文）。
- **已通过（自动化）**
  - `npm test`：330/330 通过（首次运行 `src/__tests__/fileSearch.test.mjs` 性能阈值偶发超限 25.02 ms / 20 ms，重跑通过）。
  - `npm run typecheck`、`npm run build`。
  - `npm run check:i18n`（2 locales, 1167 keys aligned, 255 backend keys, 16 runtime keys resolved）。
  - `npm run check:ipc`（96 invoked / 96 registered / 26 imported types）。
- **未通过 / 与本批无关**
  - `cargo test --workspace --offline --no-fail-fast`：`flickdash-core` 有 2 条既有延迟预算用例未过（`file_search_latency_over_ten_thousand_entries`、`generic_pinyin_search_budget`），其余 433 条通过。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：`src-tauri/crates/core/src/packages.rs:265` 存在 2 处既有告警（`unnecessary_min_or_max`）。
- **待验（真机）**
  - 在主搜索框输入完整关键词 `::docs`（注意不是 `::doc`）验证是否自动替换为 `docs: 📚 `、光标位置是否正确、按 Enter 是否复制搜索框中的最终文本。

### 2026-12-25 第四十一批 · 内置 `Uninstall App` 卸载应用（附：修复 Windows 端编译中断）

**目标**：像 Raycast 的「Uninstall App」那样，内置卸载应用的能力；同时在核对 Windows 端时发现仓库的 Windows 目标**当前编译不过**，一并修好，并给 Windows 端建立本地的类型检查手段。

- **已完成**
  - **平台层卸载模块**：新增 `src-tauri/crates/platform/src/uninstall.rs`（已在 `src-tauri/crates/platform/src/lib.rs` 导出）。`UninstallEntry` 携带应用 id、名称、版本与安装位置；`list_applications()` 列出可卸载的应用，`uninstall(id)` 按 id 卸载——**只认 id，不接受前端传来的路径**，避免前端指到任意文件。
  - **macOS 卸载路径**：只扫描 `/Applications` 与 `~/Applications`（系统应用与其它位置一律不出现），用 `Info.plist` 读 `CFBundleIdentifier` / `CFBundleShortVersionString`；卸载时用 `NSFileManager.trashItemAtURL` 把整个 bundle **移到废纸篓**（不弹权限、不静默删除，误操作可撤销），并拒绝卸载正在运行的 Flickdash 自身。新增 `objc2-foundation` 的 `NSError` / `NSFileManager` 特性。
  - **Windows 卸载路径**：新增 `src-tauri/crates/platform/src/windows_uninstall.rs`，读 `HKLM64` / `HKLM32` / `HKCU` 三处 `CurrentVersion\Uninstall` 注册表项，跳过 `SystemComponent=1` 与没有卸载命令的条目；卸载时优先用 `QuietUninstallString`，其次把 `MsiExec.exe /I{GUID}` 改写成 `msiexec.exe /x{GUID} /qn`（由 Windows Installer 静默卸载），最后按原样运行安装器自己写的卸载命令。`windows` crate 新增 `Win32_System_Registry` 特性。
  - **命令与内置入口**：`src-tauri/src/commands.rs` 新增 `uninstall_list`、`uninstall_run` 与 `UninstallRow`；`src-tauri/src/lib.rs` 注册两条命令；`src-tauri/src/state.rs` 注册 `uninstall-app` 内置命令（关键词含「卸载 / 卸载应用 / 移到废纸篓」）；`launcher://uninstall-app` 事件分发到新的 `uninstall` 子视图。
  - **前端**：新增 `src/components/UninstallView.tsx`（应用名 + 版本 + 安装位置，回车卸载）；`src/ipc.ts` 新增 `UninstallRow` / `uninstallList` / `uninstallRun`；`src/launcher/subviews.ts` 增加 `"uninstall"` 子视图；`src/hooks/useLauncher.ts`、`src/App.tsx`、`src/components/Footer.tsx` 接入页面、搜索过滤、回车卸载与 `⌘K` 的「卸载」动作；`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `builtin.uninstall-app.*`、`uninstall.*`、`footer.uninstall`、`launcher.placeholder.uninstall`、`error.uninstall.*`。
  - **修复 Windows 端编译中断（既有缺陷，与本批功能无关）**：`src-tauri/crates/platform/src/windows_clipboard.rs` 用的是旧版 windows-rs 的调用方式（`GetClipboardOwner()` 直接返回句柄、`GetWindowThreadProcessId` 传引用、`QueryFullProcessImageNameW` 传 `&mut [u16; 260]`），而依赖已是 `windows 0.101`，签名全部不同，导致 `cargo check --target x86_64-pc-windows-msvc` 报 3 个 E0308/E0609 错误——**Windows 端此前根本编译不过**。已改为 0.101 的写法（`Result` 解包、`Option<*mut u32>`、`PWSTR`）。
  - **Windows 端本地类型检查**：本机 rustup 工具链带有 `x86_64-pc-windows-msvc` 标准库，可用 `~/.cargo/bin/rustup run stable cargo check -p flickdash-platform --target x86_64-pc-windows-msvc --offline` 在本机检查 Windows 平台层代码（整仓检查会在第三方 `ring` crate 处停下——本机没有 MSVC 的 C 头文件，属环境限制）。
- **已通过（自动化）**
  - `cargo test --workspace --offline --no-fail-fast`：`flickdash` 99、`flickdash-core` 425 + 7 + 5、`flickdash-geom` 10、`flickdash-platform` 173 全绿（新增 `uninstall` 与 `windows_uninstall` 的 10 条用例，含 macOS 真机「能列出本机应用」与「每个列出的应用都能按 id 找回来」）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`（macOS，0 warnings）；`cargo clippy -p flickdash-platform --all-targets --target x86_64-pc-windows-msvc -- -D warnings`（Windows，0 warnings）。
  - `npm test`（328/328，含新增 `src/__tests__/uninstallView.test.mjs` 3 条渲染用例）、`npm run typecheck`、`npm run build`。
  - `npm run check:ipc`（92 invoked / 92 registered / 26 imported types）。
  - `npm run check:i18n`（2 locales, 1117 keys aligned, 245 backend keys, 16 runtime keys resolved）。
  - `npm run check:contrast`（550 graded pairs, 0 below AA）。
- **待验（真机）**
  - macOS（Ghostty Dev 模式已重新编译）：呼出「卸载应用」查看列表、搜索过滤、回车后应用是否真的进了废纸篓、通知文案是否正确；卸载正在运行的 Flickdash 是否被拒绝。
  - Windows：真机验证注册表三项读取（64 位 / 32 位 / 当前用户）、`msiexec /x /qn` 静默卸载是否成功、`QuietUninstallString` 分支、以及非 MSI 安装器带界面卸载时的表现。

### 2026-12-25 · 包管理器视图方案提案（仅设计，未实现）

**结论**：包管理器视图（Homebrew / winget / scoop / choco）**内置**为 Rust 命令，不做成插件。

- 理由：插件依赖本机 Node（`src-tauri/src/node.rs` 只做本地查找，主包不捆绑 Node），
  而"看哪些包能升级"是启动器级基础能力；插件跑在 Node 子进程里、开销更大；
  只有内置才能把"N 个包可更新"并进主搜索列表做常驻徽标。
- 写操作（升级 / 重装 / 清理）一律开终端执行，不在主进程内跑；
  `brew doctor` 这类自由文本不解析。
- Windows 侧自动探测 winget（首选）、scoop、choco 三个 provider，分别用
  `winget list --upgrade-available`、`scoop status` / `scoop checkup`、
  `choco outdated --limit-output --ignore-unfound`。
- 详细设计见 `docs/PACKAGES_PLAN.md`。

**待拍板**：是否按该方案开工（A 批 = macOS brew 适配器 + 只读视图）。

### 2026-12-25 第四十批 · 内置 `System Monitor` 系统监控

**目标**：像 Raycast 的系统监控那样，点开就能看到整机的 CPU、内存与磁盘占用；同时在「结束进程」页顶部也带一条实时占用条。开销必须可忽略——只在页面打开时采样，页面关闭即停止。

- **已完成**
  - **平台层指标模块**：新增 `src-tauri/crates/platform/src/metrics.rs`（已在 `src-tauri/crates/platform/src/lib.rs` 导出）。`SystemMetrics` 携带 CPU 占用、核心数、内存与磁盘的已用 / 总量；`cpu_usage`、`memory_percent`、`disk_percent`、`core_count` 为纯函数，可在任意平台单测。
  - **macOS 取数**：`host_statistics(HOST_CPU_LOAD_INFO)` 取 CPU ticks，与上一次采样做差得到瞬时占用（首次取开机以来的均值）；`host_statistics64(HOST_VM_INFO64)` 取 active / wired / compressor 页数算内存已用；`sysctlbyname("hw.memsize")` 取内存总量；`statfs("/")` 取磁盘；核心数用 `available_parallelism`。仅新增 `libc` 依赖（macOS 目标）。
  - **Windows 取数**：`GetSystemTimes` 取 CPU ticks（kernel 时间减去 idle 时间，语义与 macOS 对齐）；`GlobalMemoryStatusEx` 取内存；`GetDiskFreeSpaceExW` 取系统盘；核心数同样用 `available_parallelism`。`windows` crate 新增 `Win32_System_SystemInformation` 特性。
  - **命令与内置入口**：`src-tauri/src/commands.rs` 新增 `system_metrics` 命令与 `SystemMetricsView`；`src-tauri/src/lib.rs` 注册该命令；`src-tauri/src/state.rs` 注册 `system-monitor` 内置命令（关键词含「系统监控 / 活动监视器 / cpu / memory」）；`launcher://system-monitor` 事件分发到新的 `monitor` 子视图。
  - **前端**：`src/ipc.ts` 新增 `SystemMetrics` 与 `systemMetrics()`；`src/launcher/subviews.ts` 增加 `"monitor"` 子视图；新增 `src/components/SystemMonitorView.tsx`（CPU / 内存 / 磁盘三张仪表 + 占用最高的进程列表，可直接结束进程）；`src/components/KillProcessView.tsx` 顶部新增一条实时占用条；`src/hooks/useLauncher.ts` 在 `monitor` / `processes` 两种模式下每 2 秒采样一次指标，关闭页面即停止采样（不常驻、不占后台资源），`monitor` 模式的进程列表每 2 秒刷新，`processes` 模式的列表保持稳定以免选中行跳动；`src/App.tsx` 与 `src/components/Footer.tsx` 接入新的页面与 `⌘K` 动作。
  - **样式**：全部走 Tailwind 原子类，未新增 CSS 规则，`src/styles.css` 仍为 325 行（预算 350 行内）。
  - **国际化**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `builtin.system-monitor.*`、`launcher.placeholder.monitor`、`monitor.*`、`error.metrics.*`。
- **已通过（自动化）**
  - `cargo test --workspace --offline --no-fail-fast`：`flickdash` 99、`flickdash-core` 425 + 7 + 5、`flickdash-geom` 10、`flickdash-platform` 163+5 全绿。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`（0 warnings）。
  - `npm test`（325/325，含新增 `src/__tests__/systemMonitorView.test.mjs` 4 条渲染用例）、`npm run typecheck`、`npm run build`（CSS 76.98 kB / gzip 13.04 kB，JS 662.46 kB / gzip 196.33 kB）。
  - `npm run check:ipc`（90 invoked / 90 registered / 26 imported types）。
  - `npm run check:i18n`（2 locales, 1106 keys aligned, 240 backend keys, 16 runtime keys resolved）。
  - `npm run check:contrast`（550 graded pairs, 0 below AA；Tailwind 270 对全部通过）。
  - macOS 真机取数核对（Rust 单测 `the_sample_of_this_machine_is_plausible` 通过）：CPU 21.7%（8 核）、内存 13.0 GB / 16 GB（与 `vm_stat` 的 active+wired+compressor 一致）、磁盘 407.9 GB / 482.8 GB（与 `df -k /` 完全一致）。
- **待验（真机）**
  - macOS（Ghostty Dev 模式已启动）：呼出「系统监控」查看三张仪表与进程列表的实时刷新（2 秒）、搜索过滤、回车结束进程、「结束进程」页顶部的占用条。
  - Windows：真机验证 `GetSystemTimes` 两次采样差值、`GlobalMemoryStatusEx`、`GetDiskFreeSpaceExW` 的数值与本地化输出，以及 `taskkill` 与监控页联动的错误码映射。

### 2026-12-25 第三十九批 · 内置 `Kill Process` 进程管理

**目标**：补齐 Raycast 核心功能 `Kill Process`，支持按内存排序列出进程、过滤、优雅结束（Terminate）与强制结束（Force Kill），双端实现共用同一套命令与前端视图。

- **已完成**
  - **平台层进程模块**：新增 `src-tauri/crates/platform/src/processes.rs`（已在 `src-tauri/crates/platform/src/lib.rs` 导出），纯 Rust 实现 `parse_ps_output`、`parse_tasklist_csv`、`list_processes` 与 `kill_process`；按内存降序排列、跳过自身 PID，并拒绝结束 PID `0` 或自身进程。macOS 使用 `/bin/ps` 与 `/bin/kill`（SIGTERM / SIGKILL），Windows 使用 `tasklist.exe` 与 `taskkill.exe`（默认 / `/F`）。
  - **Tauri 命令与内置入口**：`src-tauri/src/state.rs` 注册 `kill-process` 内置命令；`src-tauri/src/commands.rs` 新增 `ProcessRow`、`process_list`、`process_kill` 以及 `launcher://kill-process` 事件分发，`src-tauri/src/lib.rs` 注册两条新命令。
  - **前端子视图与操作**：`src/ipc.ts` 新增 `ProcessRow`、`processList`、`processKill`；`src/launcher/subviews.ts` 增加 `"processes"` 子视图；新增 `src/components/KillProcessView.tsx`；在 `src/hooks/useLauncher.ts`、`src/components/Footer.tsx` 与 `src/App.tsx` 接入搜索过滤、回车结束、Esc 返回以及 `⌘K` 菜单中的 Terminate / Force Kill 操作。
  - **国际化**：在 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 `builtin.kill-process.*`、`error.process.*`、`process.*`、`footer.terminate`、`launcher.placeholder.processes`。
- **已通过（自动化）**
  - `cargo test -p flickdash-platform processes --offline`（4 passed，0 failed：覆盖 `ps` 解析、Windows `tasklist` CSV 解析、拒绝 PID `0` 与自身 PID）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`（0 warnings）。
  - `npm test`（321/321）、`npm run typecheck`、`npm run build`（CSS 76.98 kB / gzip 13.04 kB，JS 656.64 kB / gzip 195.18 kB）。
  - `npm run check:ipc`（89 invoked / 89 registered / 26 imported types）。
  - `npm run check:i18n`（2 locales, 1093 keys aligned, 236 backend keys, 16 runtime keys resolved）。
  - `npm run check:contrast`（550 graded pairs, 0 below AA）。
- **待验（真机）**
  - macOS（Ghostty Dev 模式重启后）：呼出 `Kill Process` 验证进程列表加载、按名称/PID 搜索过滤、Terminate 与 Force Kill 实际结束进程后的刷新行为。
  - Windows：真机验证 `tasklist.exe` CSV 解析（含本地化输出与内存单位）、`taskkill.exe` 常规/强制结束与错误码映射。

### 2026-12-25 第三十八批 · 主面板居中与拖动、favicon 磁盘缓存、设置侧栏选中态修复

**目标**：修复主面板呼出不在当前屏居中、无法拖动、快捷链接图标加载慢，以及第三十七批引入的设置侧栏选中无高亮回归。

- **已完成**
  - **设置侧栏选中态**：`src/components/settings/styles.ts` 将 `bg-transparent` 从 `SET_NAV_ITEM` 拆出为 `SET_NAV_ITEM_IDLE`，选中态单独使用 `SET_NAV_ITEM_ACTIVE`（`bg-accent hover:bg-accent`），`src/components/SettingsView.tsx` 三处导航按钮改用互斥切换，避免 `bg-transparent` 覆盖 `bg-accent`。
  - **主面板居中**：`src-tauri/crates/platform/src/macos.rs` 新增 `center_on_pointer`（在 `src-tauri/crates/platform/src/lib.rs` 导出），`src-tauri/src/lib.rs` 呼出主面板时若不在鼠标所在屏可见区域内则居中到该屏（已在该屏内则保留用户拖动位置）；非 macOS 首次呼出调用 `window.center()`。
  - **主面板拖动**：`src/App.tsx` 为主容器添加 `startPanelDrag`（左键按非交互区域调用 `getCurrentWindow().startDragging()`），`src-tauri/capabilities/default.json` 补充 `core:window:allow-start-dragging`。
  - **favicon 缓存与直连抓取**：此前 `src/lib/favicon.ts` 仅拼接 `https://www.google.com/s2/favicons` 且无本地缓存。现新增 `src-tauri/src/favicon.rs`（`favicon_fetch` 命令，已在 `src-tauri/src/lib.rs` 注册）：内存缓存 + `<data_dir>/favicons/<host>.icon` 磁盘缓存，优先直连站点自身 `/favicon.ico` 与 `/apple-touch-icon.png`，最后才回退 Google；返回 `data:` URL。前端新增 `faviconFetch`（`src/ipc.ts`）、`faviconDataUrl`（`src/lib/favicon.ts`，内存缓存与并发去重）、`useFavicon`（`src/hooks/useFavicon.ts`），接入 `src/components/ResultRow.tsx` 与 `src/components/SearchBar.tsx`。
- **已通过（自动化）**
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`（0 warnings）。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：`flickdash` 96（含新增 3 条 `favicon::tests::*`）、`flickdash-core` 425+7+5、`flickdash-geom` 10、`flickdash-platform` 152，全绿。
  - `npm run typecheck`、`npm run build`（CSS 72.48 kB / gzip 12.52 kB，JS 649.64 kB / gzip 191.74 kB）、`npm run check:i18n`（2 locales, 1056 keys aligned, 217 backend keys, 16 runtime keys resolved）、`npm run check:ipc`（86 invoked / 86 registered）、`npm test`（318/318）。
  - Playwright 浏览器检查设置侧栏选中项：`bg` 已恢复为 `rgb(228, 231, 236)`。
- **待验（真机）**
  - macOS（Ghostty Dev 模式，需重启以编译新 Rust 代码）：呼出主面板是否落在鼠标所在屏居中、背景拖动是否跟手、B站/百度等快捷链接首次加载及二次呼出的命中速度、设置侧栏选中态观感。
  - Windows：首次居中、背景拖动、favicon 磁盘缓存与选中态待实机验证。

### 2026-12-25 第三十七批 · 设置页样式收敛到 Tailwind 单一体系

**目标**：把 `src/styles.css` 收回约定的「两三百行核心样式」预算，不再为设置页养第二套样式体系。

- **背景（违反约定的来龙去脉）**
  - `src/styles.css` 在 Settings B/C 之前是 **307–324 行**（`25497db` / `032a2b3^`）。
  - `032a2b3`（Settings Layout B）与 `fe6087b`（Settings C）另起了一套 `.sc-*` 样式族（**770 行**）与 `--sc-*` 令牌族（**约 45 行**），文件涨到 **1155 行**。
  - 这条预算当时只存在于口头约定，`AGENTS.md` 里没有写，所以没有任何自动检查拦得住；本批已把它写进 `AGENTS.md`。
- **已完成**
  - 新增 `src/components/settings/styles.ts`：设置页基础样式改为 Tailwind 原子类常量（行、卡片、导航项、输入框、别名 / 键帽、图标磁贴、主题缩略图、冲突文案等），跨组件复用的字符串集中在此文件，不再落成 CSS。
  - `src/styles.css`：删除 Settings C 设计系统整块与 `--sc-*` 令牌族，**1155 行 → 326 行**；设计令牌统一使用主应用 `--c-*`，设置窗口与主面板共用一套配色与对比度基线。
  - 20 个设置相关组件改为 Tailwind 原子类：`src/components/SettingsView.tsx`（窗口外壳、侧栏、导航、工具栏）、`src/components/settings/` 下的 `Controls.tsx`、`CommandListCard.tsx`、`InlineTriggers.tsx` 与各设置页、`src/components/ExtensionStoreView.tsx`；图标色名语义化（`sc-c-blue` → `blue`）。
  - 侧栏毛玻璃不再依赖 `:root[data-material="glass"]` 选择器，改为按 material 状态给侧栏加类（`bg-elevated/85 backdrop-blur-[30px] backdrop-saturate-[1.4]`）。
- **已通过（自动化）**
  - `npm run typecheck`、`npm run build`（CSS 72.48 kB / gzip 12.52 kB）、`npm run check:i18n`（2 locales, 1056 keys aligned, 217 backend keys, 16 runtime keys resolved）、`npm run check:contrast`（270 对全部 AA）、`npm run check:ipc`（85 invoked / 85 registered）、`npm test`（318/318）。
- **已通过（目视比对）**
  - 用 Vite dev + Playwright 在 920×640 下逐页截图，与改造前基线对照：通用、快捷键、剪贴板历史、进阶、关于页在浅色与深色下版式、卡片、行分隔线、开关、分段控件、主题缩略图、图标磁贴一致。
- **待验（真机）**
  - macOS：独立设置窗口的毛玻璃侧栏与 vibrancy、真 NSPanel 下的行分隔线与焦点态。
  - Windows：系统标题栏、`Ctrl` 键帽、窗口材质（玻璃 / 实色）下的设置窗口。
- **下一步**
  - 后续任何设置页改动继续走 Tailwind 原子类；若确实需要新的共享样式，先在 `docs/STATUS.md` 说明原因。

### 2026-12-25 第三十六批 · 设置页私有样式回收（`.sc-inline-*` 下线）

**目标**：回收此前为设置页 C 新增的私有样式类，改为复用已有基础类，落实「不再新增页面私有样式」的约定。

- **已完成**
  - `src/styles.css`：删除 `.sc-inline-form`、`.sc-inline-input`、`.sc-inline-input:focus` 三条规则，设置页样式表不再为单个控件新增私有类。
  - `src/components/settings/QuicklinksSettingsPage.tsx`：快捷链接新增 / 编辑行由 `.sc-inline-form` 改为既有 `.sc-row`（自带 0.5px 分隔线），标题与目标两个输入框改用既有 `.sc-list-search` 字段样式 + Tailwind 几何类（`w-[150px] shrink-0`、`min-w-[180px] flex-1`），删除行内 `borderTop` 硬编码。
  - `src/components/settings/ClipboardSettingsPage.tsx`：「排除的应用」新增行同样改为 `.sc-row` + `.sc-list-search`，不再使用私有类与行内样式。
  - `AGENTS.md`：新增「禁止新增页面私有样式类」条目——新 UI 复用 `.sc-row` / `.sc-card` / `.sc-list-search` / `.sc-btn` 等既有类、`src/components/ui/` 原语与 Tailwind 原子类；禁止新增私有 CSS 类与行内硬编码颜色 / 边框。
- **已通过（自动化）**：`npm run typecheck`、`npm run build`（CSS 73.99 kB / gzip 13.39 kB）、`npm run check:i18n`（2 locales, 1056 keys aligned, 217 backend keys, 16 runtime keys resolved）。
- **待验**：macOS / Windows Dev 模式下，快捷链接新增行与「排除的应用」新增行的实际观感、聚焦态与回车 / Esc 行为。
- **待拍板（已决）**：`.sc-*` 样式族与 `--c-*` 体系并存的问题已在第三十七批收敛为一套（全部改走 Tailwind + `--c-*`）。

### 2026-12-25 · 设置页设计稿 D（设计稿 C 补充稿）

**目标**：补齐设计稿 C 未覆盖的设置页形态，不改动 C，也不改任何实现代码。

- 新增 `docs/design/mockups/flickdash-settings-d.html`：自包含 HTML，浏览器直接打开；沿用 C 的 token、组件与导航结构，C 已定稿的 11 页在 D 中只放指引卡。
- 覆盖内容：扩展商店页（列表 + 详情、安装中 / 安装失败 / 已禁用、`⌘P` 筛选）、导入 Raycast 配置页（三步流程、核对报告、冲突处理、导入结果、错误态）、扩展详情完整形态（作者 / 来源 meta、权限分组、偏好控件全集、更新卡片）、危险操作确认弹窗（卸载 / 清除搜索历史 / 重置 A·B 两方案）、`⌘P` 筛选下拉展开态（含表头开 / 关对比）、状态类（空态 / 骨架屏 / 错误态 / 冲突态）、Windows 形态（系统标题栏、`Ctrl` / `Alt` 键帽、路径与文案映射表）、最小窗口 820×560 与滚动规则。
- 顶部开关：深色 / 浅色、macOS / Windows、920×640 / 820×560、表头 开 / 关；URL hash 支持 `#页面,主题,平台,尺寸`（如 `#windows,light,win`）。
- **已通过**：内联脚本语法检查；在 Vite dev（1421 端口）用浏览器逐页走查深色 / 浅色 / Windows 形态 / 最小窗口，控制台无错误。
- **未做**：不改动 `flickdash-settings-c.html` 与实现代码；设计稿未与真实设置窗口并排对照。
- **待拍板**：重置范围选 A（改名并收窄）还是 B（扩大到全部设置）；快捷键总览表头去留；「读取的浏览器」分组放书签页还是进阶页。
- **待验**：Windows 形态仍无真机；设计稿中的交互（安装、导入、弹窗）尚未实现。

### 2026-12-25 第三十五批 · 插件 `popToRoot` 宿主链路与 `environment` 上下文同步

**目标**：核对并补齐插件运行时最关键的两个行为缺口，同时修正此前对已实现能力的过时描述。

- **已完成**
  - **`popToRoot()` 宿主链路**：`src-tauri/crates/core/src/capabilities.rs` 新增 `Capability::PopToRoot`（`System.popToRoot`）；`src-tauri/src/plugin.rs` 发射 `launcher://pop-to-root`（携带 `sessionId` 与 `clearSearchBar`）；`plugin-runtime/src/api.js` 改用 `hostCall("System", "popToRoot", ...)`；`src/hooks/useLauncher.ts` 监听该事件停止会话、回到根视图并按需清空查询词。
  - **`environment` 上下文同步**：`src-tauri/src/state.rs` 在 `IndexedHost::start_session` 统一注入 `appearance`（读 `THEME_SETTING`）、`commandMode`、`commandName`、`extension`、`locale`；`plugin-runtime/src/api.js` 新增 `setEnvironmentContext()` 同步 `theme` / `appearance` / `textColor` / `commandName` / `commandMode` / `launchType` / `extensionName` / `locale`；`plugin-runtime/src/main.js` 在 `startSession` 时应用。
  - **运行时回归**：`plugin-runtime/test/host-api.test.mjs` 新增 `popToRoot` 与 `environment` 上下文测试，并支持 `runFixture` 传入 `extraContext`；重新构建 `plugin-runtime/dist/runtime.cjs`（`461.1kb`）。
  - **现状核对（修正旧描述）**：`src-tauri/crates/core/src/raycast_import.rs` 已内置 `decrypt_raycfg3` 并有合成 `RAYCFG3` 单测；`src-tauri/crates/platform/src/keyring.rs` 已在 `FLICKDASH_SECRET_STORE=system|keychain` 下接入 macOS `security_framework` 与 Windows `windows_keyring`（macOS 的 `list_keys` / `list_namespaces` / `delete_by_namespace` 仍返回 `NotSupported`）。
- **已通过（自动化）**
  - `npm run runtime:build`（`461.1kb`）、`node --test plugin-runtime/test/*.test.mjs`（`101/101`，修复 `runFixture` 返回值解构后 `host-api.test.mjs` `3/3` 全绿）。
  - `npm run typecheck`、`npm run check:i18n`（`2 locales, 1056 keys aligned, 217 backend keys, 16 runtime keys resolved`）、`npm run check:ipc`（`85 invoked, 85 registered, 26 imported types`）、`npm run check:contrast`（`0 below AA`）、`npm test`（`318/318`）、`npm run build`（`260ms`）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`（0 warnings）。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：`flickdash` 93、`flickdash-core` 425+7+5、`flickdash-geom` 10、`flickdash-platform` 152，全绿。
- **待验（真机）**
  - macOS（Ghostty Dev 模式）：安装插件后实测 `popToRoot({ clearSearchBar: true })` 是否回到主搜索并清空输入；切换浅/深色主题后新启动插件是否拿到对应 `environment.theme` / `appearance`。
  - Windows：全部运行时表现与真实凭证库存取仍待实机验证。

### 2026-12-25 第三十四批 · ClipboardHistory 并轨根级 ActionPanel 与 ImportPage 视觉对齐

**目标**：完成 `ClipboardHistory` `⌘K` 面板与根级 `ActionPanel` 并轨，并将 `ImportPage` 统一到设置页 C 卡片/控件视觉。

- **已完成**
  - **`ClipboardHistory` 并轨根级 `ActionPanel`**：`src/components/ClipboardHistory.tsx` 新增 `externalActions` / `onActionStateChange`（独立调用与单测默认保持兼容）；`src/App.tsx` 将 `mode === "clipboard"` 纳入根级 `isActionShortcut`、`Footer.onOpenActions` 与单一根级 `<ActionPanel>`，消除重复面板实例。
  - **`ImportPage` 视觉对齐设置页 C**：`src/components/settings/ImportPage.tsx` 改用 `SettingsHeroCard`、`SettingsGroupTitle`、`SettingsCard`、`SettingsRowC`、`SettingsButton`、`SettingsIconTile`、`SettingsFootnote`，进度条与链接强调色统一走 `--sc-accent` / `--c-accent`。
- **说明与边界**
  - 仓库 `docs/design/mockups/` 目前**无**设计稿 D 文件（仅有 `b` / `c` / `directions` / `preview`），因此 `ImportPage` 与 `ExtensionStoreView` 均以设计稿 C 的控件与卡片规范为准对齐。
  - `PluginView.tsx` 内部 `⌘K` 面板依赖强绑定的 `sessionId` / `treeGeneration` 状态机（`reducePanel`）及大量单测，本轮保留其独立状态机以免回归；后续若需统一渲染壳，可在不改动 `reducePanel` 守卫的前提下抽离展示层。
- **已通过（自动化）**
  - `npm run typecheck`、`npm run check:i18n`（`2 locales, 1056 keys aligned, 217 backend keys, 16 runtime keys resolved`）、`npm run check:ipc`（`85 invoked, 85 registered, 26 imported types`）、`npm run check:contrast`（`0 below AA`）、`npm run build`（`301ms`）、`npm test`（`318/318`）。
- **待验（真机）**
  - macOS（Ghostty Dev 模式）：剪贴板历史 `⌘K` 与底栏「操作 ⌘K」按钮是否正常弹出根级面板并执行动作；导入页卡片、口令显隐、进度条与脚注样式。
  - Windows：全部表现待验。

### 2026-12-25 第三十三批 · Windows 系统设置面板、弹窗/筛选器/商店页与扩展详情增强

**目标**：在不依赖真机的前提下继续推进 Windows 系统设置面板支持、`ConfirmDialog`/`FilterDropdown`/`ExtensionStoreView` 视觉与 i18n 收口及扩展详情元数据。

- **已修复 / 已完成**
  - **Windows 系统设置面板**：`src-tauri/crates/platform/src/lib.rs` 新增 `windows_system_settings_entries()`（16 个常用 `ms-settings:` URI 与中英文关键词）及跨平台单元测试；`src-tauri/crates/platform/src/windows.rs` 在 `scan_applications_with_options(true)` 时追加这些条目。
  - **筛选下拉（`⌘P` / `Ctrl P`）**：`src/components/FilterDropdown.tsx` 支持 `platform` 属性（Windows 显示 `Ctrl P`、macOS 显示 `⌘P`）并升级下拉容器圆角/阴影；`src/App.tsx` 与 `src/components/SettingsView.tsx` 已传入 `platform`。
  - **确认弹窗视觉**：`src/components/ConfirmDialog.tsx` 升级为居中圆角卡片（`14px` 圆角、毛玻璃阴影），危险操作显示红色警示图标徽标。
  - **扩展详情元数据**：`src/components/settings/ExtensionDetailPage.tsx` 在存在商店数据时展示作者信息。
  - **商店页收口**：`src/components/ExtensionStoreView.tsx` 将 `"All Categories"` 迁入词典（`store.allCategories`，同步 `zh-CN`/`en-US`），并统一独立商店页的输入/按钮/筛选卡片样式。
- **未完成（本轮暂缓）**
  - `ClipboardHistory.tsx` 与 `PluginView.tsx` 内部 `⌘K` 面板并轨到根级 `ActionPanel`（涉及 `PluginView` 树绑定动作状态与相关单测，建议单独一轮重构）。
  - `ImportPage.tsx` 与 `ExtensionStoreView.tsx` 的设计稿 D 完整重构。
- **已通过（自动化）**
  - `npm run typecheck`、`npm run check:i18n`（`2 locales, 1056 keys aligned, 217 backend keys, 16 runtime keys resolved`）、`npm run check:ipc`（`85 invoked, 85 registered, 26 imported types`）、`npm run check:contrast`（`0 below AA`）、`npm run build`（`239ms`）、`npm test`（`318/318`）。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：`flickdash` 93、`flickdash-core` 425+7+5、`flickdash-geom` 10、`flickdash-platform` 152（含新增 `windows_system_settings_entries_use_unique_ms_settings_uris`）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：0 warnings（移至末尾后复跑通过）。
- **待验（真机）**
  - Windows：`ms-settings:` 条目检索与打开、窗口装饰、透明标题栏、`Ctrl`/`Alt` 键帽、`Ctrl P` 筛选下拉。
  - macOS（Ghostty Dev 模式）：第三十一、三十二批及本批确认弹窗/筛选下拉/商店页视觉与报错文案。

### 2026-12-25 第三十二批 · 商店页错误展示与硬编码文案收口

**目标**：在不依赖真机操作的范围内继续收口错误展示与 i18n 一致性。

- **已修复**
  - `src/components/ExtensionStoreView.tsx`：将 4 处直接渲染的 `String(err)` 替换为 `errorMessage(err)`（未知异常仅记 `console.error`，UI 显示 `error.unknown`）。
  - `src/components/ExtensionStoreView.tsx`：将底栏硬编码 `"Store"` 与 `"Show Details ↵"` 迁入词典（`store.aria` 与新增 `store.showDetails`），同步 `src/locales/zh-CN.json` 与 `src/locales/en-US.json`。
  - 核查 `src/` 其他业务代码（排除测试），无其他直接渲染 `String(err)` 的 UI 路径；`OnboardingView.tsx:86` 与 `ImportPage.tsx:103` 仅用于错误码匹配判断。
- **已通过（自动化）**
  - `npm run typecheck`、`npm run check:i18n`（`2 locales, 1055 keys aligned, 217 backend keys, 16 runtime keys resolved`）、`npm run check:ipc`（`85 invoked, 85 registered, 26 imported types`）、`npm run check:contrast`（`0 below AA`）、`npm run build`（`272ms`）、`npm test`（`318/318`）。
- **待验（真机）**
  - macOS Ghostty Dev 模式：扩展商店拉取/搜索/卸载报错时的提示文案、底栏按钮双语切换；其余第三十一批真机项同下。
  - Windows：全部表现待验。

### 2026-12-25 第三十一批 · 设置页 C 遗留问题修复（P0/P1/P2）

**目标**：修复设计稿 C 设置页走查遗留的 P0/P1/P2 问题，保持不改动设计稿 D、不擅自决定需用户确认的设计项、不删除未确认的文件。

- **已修复**
  - **P0-1 危险操作二次确认**：在 `src/components/SettingsView.tsx` 接入 `ConfirmDialog`，覆盖清除搜索历史、重置所有设置、卸载扩展三个操作；取消无任何副作用，文案全部走双语词典，危险按钮使用红色样式（确认弹窗先沿用现有 `ConfirmDialog` 视觉）。
  - **P0-2 原始异常兜底与事件清理**：`src/SettingsWindowApp.tsx` 的 `onEvent` 订阅改为安全 `try/catch` + `Promise.resolve().catch(...)` 并在卸载时清理；`src/i18n/i18n.ts` 的 `errorMessage()` 对未知异常只输出到 `console.error`，UI 统一返回词典键 `error.unknown`；同步更新 `src/__tests__/i18n.test.mjs`。
  - **P1-1 扩展详情页权限分组**：在 `src/components/settings/ExtensionDetailPage.tsx` 新增 `settings.page.extension.permissionsGroup` 分组，展示 `settings.page.extension.isolationTitle` 与 `settings.page.extension.permissionsEmpty` 空态，不再隐藏整组或留下未使用词典键。
  - **P1-2 扩展确定性图标色**：`src/components/settings/CommandIcon.tsx` 新增 `pluginIconColor(pluginId)` 哈希配色；`ExtensionDetailPage.tsx` 与 `SettingsView.tsx` 侧边栏优先使用 `CommandIcon`，回退为按扩展 ID 稳定派生的彩色瓦片。
  - **P1-3 扩展更新徽标与更新卡片**：`SettingsView.tsx` 后台复用 `storeGetConfig` / `storeSearchExtensions` / `storeInstallRemote` 检查更新（离线失败仅记 `console.warn`），侧边栏有新版本时显示「可更新」徽标，`ExtensionDetailPage.tsx` 顶部渲染「有可用更新」卡片与更新按钮。
  - **P2-1 书签页占位卡清理**：移除 `src/components/settings/BookmarksSettingsPage.tsx` 中与「读取的浏览器」重复的 `sourceGroup` 卡片，隐私说明合并为页脚一行 `SettingsFootnote`。
  - **P2-2 死代码与失效脚本清理**：经用户确认，逐个删除 `src/components/settings/CommandsPage.tsx`、`ExtensionsPage.tsx`、`HotkeyPage.tsx`、`LinksPage.tsx`、`PrivacyPage.tsx`、`SettingsTable.tsx`、`SettingsPageHeader.tsx`、`src/components/PluginManager.tsx`、`src/components/LocalTools.tsx` 与失效脚本 `scripts/privacy-and-files-e2e.mjs`，并移除 `src/__tests__/viewsEmptyAndAutostart.test.mjs` 中已无用的 `LocalTools` mock。
  - **P2-3 文档顺序**：将 `docs/STATUS.md` 中的第三十批移到第二十九批之前，使首条记录与开头说明一致，不改写历史内容。
  - **P1-4 应用页两个开关**：新增偏好键 `apps.enabled`（默认 `true`）与 `apps.include_system_settings`（默认 `false`）及校验错误码 `error.setting.invalid_apps_flag`（`src-tauri/crates/core/src/settings.rs`）；`src-tauri/crates/platform/src/{lib.rs,macos.rs,windows.rs,unsupported.rs}` 新增 `scan_applications_with_options(include_system_settings)`（macOS 扫描 `/System/Library/PreferencePanes`、`/Library/PreferencePanes`、`~/Library/PreferencePanes` 的 `.prefPane`；Windows/其他平台暂等同 `scan_applications()`）；`src-tauri/src/commands.rs` 在 `search()` 中按 `apps.enabled` 过滤应用条目，在 `settings_set()` 切换 `apps.include_system_settings` 时重建索引；`src/components/settings/AppsSettingsPage.tsx` 接入 hero 启用开关与「包含系统设置面板」开关并同步双语词典。
- **已确认决策（对齐 Raycast）**
  - 「重置所有设置」改名为「重置界面与搜索设置」，保持当前 5 项范围（主题、材质、灵敏度、搜索历史开关、全局热键），与实际行为一致。
  - 快捷键总览页保留表头（命令 / 别名 / 快捷键），对齐设计稿 C 与 Raycast。
  - 「读取的浏览器」仅保留在书签页，不在进阶页重复放置。
  - **P1-4 应用页两个开关**已完成实现与自动化验证，macOS 真机开关持久化与 `.prefPane` 检索、Windows 侧系统设置面板支持仍为待验。
- **已通过（自动化）**
  - `npm run typecheck`：通过。
  - `npm run check:i18n`：通过（`2 locales, 1054 keys aligned, 217 backend keys, 16 runtime keys resolved`）。
  - `npm run check:ipc`：通过（`85 invoked, 85 registered, 26 imported types`）。
  - `npm run check:contrast`：通过（`550 graded pairs`、`270 Tailwind pairs`，`0 below AA`）。
  - `npm run build`：通过（`vite build` 284ms）。
  - `npm test`：通过（`318/318`）。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：通过（`flickdash` 93、`flickdash-core` 425+7+5、`flickdash-geom` 10、`flickdash-platform` 151；沙箱外复跑以允许回环端口绑定）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：通过（0 warnings）。
- **待验（真机）**
  - macOS Ghostty Dev 模式：三个危险操作确认弹窗（确认/取消行为）、断网/无 IPC 时页面文案与控制台、扩展详情页权限分组/图标/更新徽标与更新卡片（需先安装有更新的扩展）、书签页脚说明、应用页两个开关的持久化与重启保持、`.prefPane` 搜索与打开。
  - Windows：窗口装饰、透明标题栏、`Ctrl`/`Alt` 键帽等全部表现待验。

### 2026-12-25 第三十批 · 设置页 C 实机走查与独立窗口接线修复

**目标**：在 Ghostty 的 Dev 模式下逐页实机走查设置页 C，对照 `docs/design/mockups/flickdash-settings-c.html` 修正差异，并修复「设置没有真的开独立窗口」的问题。

- **修复 · 设置窗口没有真正独立打开**
  - 根因：启动器面板的 `⌘,` 快捷键直接调用 `applyMode("settings")` 走面板内嵌视图，从不触发 `settings_open`，因此独立窗口永远不会被创建。
  - 修复：`src/hooks/useLauncher.ts` 的 `⌘,` 处理改为调用 `openSettings()`（走 `settings_open` → Rust 建独立窗口），面板内嵌视图保留为窗口创建失败时的兜底；`openSettings` 加入 `onKeyDown` 的依赖数组。
- **对齐设计稿文案（zh-CN / en-US 同步）**
  - `开机自启` → `登录时启动`；`呼出面板` → `呼出 Flickdash`；`材质` → `窗口材质`；匹配灵敏度与记录搜索历史的二级说明改用设计稿原句。
- **关于页平台信息**
  - Rust `Diagnostics` 增加 `arch` 字段；关于页「平台」由裸值 `macos` 改为 `macOS · Apple Silicon` 这类可读文本（新增 `settings.about.os.*` / `settings.about.arch.*` 词典条目）。
- **书签页 · 浏览器开关（补齐设计稿缺口）**
  - Rust 新增命令 `bookmark_browsers`：按浏览器聚合真实发现的书签源（浏览器、配置文件、书签数量），`bookmarks_search` 改为按用户启用的浏览器过滤。
  - 新增偏好 `bookmarks.browsers`（JSON 数组），`flickdash_core::settings::validate` 增加该键的校验规则与错误码 `error.setting.invalid_bookmark_browsers`。
  - 前端 `BookmarksSettingsPage` 增加「读取的浏览器」卡片，每个浏览器一行开关 + 真实书签数与配置文件名；`src/ipc.ts` 增加 `bookmarkBrowsers()`。
- **实机走查（macOS，Ghostty Dev 模式，深色 / 浅色各一轮）**
  - **已通过**：独立窗口以 `920×640` 打开、macOS 红黄绿按钮在左上角、侧边栏延伸至顶部；侧边栏 232px 三组结构（系统组 /「功能」/「扩展」+ `+`）与设计稿一致；搜索框实时过滤并高亮、`Esc` 清空并恢复列表；顶部工具栏前进/后退按钮组 + 仅四页显示页名；卡片无描边、10px 圆角、行高与内边距一致；主题/材质缩略图选中 2px 蓝色描边；开关、选中缩略图、链接色为系统蓝，危险操作为红色文字；通用、快捷键、进阶、关于、剪贴板历史、快捷链接、文本片段、文件搜索、窗口布局、书签各页与设计稿逐页对照无结构性差异；快捷键页顶部保留 `⌘P` 筛选下拉。
  - **差异与处理**：书签页原为「本地浏览器书签 / 未上传」占位行，改为真实的按浏览器开关（见上）；关于页「平台」原显示裸 `macos`，改为 `macOS · Apple Silicon`；通用页三处标题文案与设计稿不一致，已改齐。
  - **待验**：扩展详情页（需先安装扩展才有数据）、扩展「更新」徽标、`⌘P` 下拉在设置内的完整过滤行为、Windows 全部表现。
- **已通过（复测）**
  - `npm run typecheck`、`npm run build`、`npm test`（`318/318`）、`npm run check:i18n`（`2 locales, 1042 keys aligned, 216 backend keys, 16 runtime keys resolved`）、`npm run check:ipc`（`85 invoked, 85 registered`）、`npm run check:contrast`（`0 below AA`）。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：`flickdash` 93、`flickdash-core` 425+7+5、`flickdash-geom` 10、`flickdash-platform` 151，全绿。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：0 warning。
- **下一步**
  - 安装一个扩展后复验扩展详情页与「更新」徽标；Windows 真机复验窗口装饰与 `Ctrl`/`Alt` 键帽；处理 `scripts/privacy-and-files-e2e.mjs` 对已不存在的 `PrivacyAndFilesPage.tsx` 的残留引用。

### 2026-12-24 第二十九批 · 按设计稿 C 重构设置页（对标 Raycast，独立窗口 + 系统蓝强调色）

**目标**：严格按 `docs/design/mockups/flickdash-settings-c.html` 重做设置页视觉与交互，并落实两项默认决策：强调色改用系统蓝、设置拆分为独立常规窗口。

- **两项决策**
  - 强调色：开关、选中缩略图、录制中快捷键与链接色统一改用系统蓝（`--sc-accent` 浅色 `#007aff` / 深色 `#0a84ff`；`--c-accent` 为满足 AA 对比度使用浅色 `#0055cc` / 深色 `#4aa3ff`），珊瑚红仅保留给危险操作与冲突提示。
  - 窗口形态：拆分为独立常规窗口（label `settings`，默认 `920×640`，最小 `820×560`，可缩放，透明标题栏，macOS `TitleBarStyle::Overlay` + `hidden_title(true)` 侧边栏延伸至顶部）；启动器主面板 `main` 保持不变。
- **Rust 独立窗口与 IPC**
  - 新增 `src-tauri/src/settings_window.rs`：封装 `SETTINGS_LABEL`、`open()`、查询参数路由（`index.html?window=settings&section=...&extension=...`）与 `settings://navigate` 事件。
  - 更新 `src-tauri/capabilities/default.json`：为 `windows` 加入 `"settings"`。
  - 更新 `src-tauri/src/material.rs`：新增 `apply_to_window()`，`settings` 窗口使用 `Effect::Sidebar`，材质切换同步作用于 `main` 与 `settings`。
  - 更新 `src-tauri/src/commands.rs`：`Diagnostics` 增加 `data_dir`；新增 `settings_open` 与 `settings_reveal_dir`（`"plugins"` / `"data"`）；新增 `stored_material_value`；广播 `settings://changed` 与 `settings://material-changed`；`"settings"` 与 `"import"` 内置命令改为打开独立窗口。
  - 更新 `src-tauri/src/tray.rs`、`src-tauri/src/plugin.rs`、`src-tauri/src/lib.rs`：托盘设置入口与插件偏好跳转改调 `settings_window::open()`，注册新模块与命令，并将 `.on_window_event` 失焦隐藏逻辑限定在 `main` 窗口。
- **前端独立窗口与设置页 C**
  - 新增 `src/SettingsWindowApp.tsx`，更新 `src/main.tsx`、`src/types.ts`、`src/ipc.ts`、`src/hooks/useLauncher.ts`：按 `?window=settings` 路由到独立设置窗口，监听 `settings://navigate` / `settings://changed` / `settings://material-changed` 并同步主题与材质；`launcher://plugin-preferences` 跳转对应扩展详情页；保留旧 `section` 路由兼容。
  - 更新 `src/styles.css`：写入系统蓝强调色、`[data-theme]` 下完整 `--sc-*` 变量、`.sc-*` 布局与控件样式，毛玻璃模式侧边栏启用半透明模糊（`backdrop-filter: blur(30px) saturate(1.4)`）。
  - 更新 `src/settings/settings.ts`：抽离 `formatShortcutParts(spec, platform)`（Windows 显示 `Ctrl` / `Alt`）。
  - 重构 `src/components/settings/Controls.tsx`、`InlineTriggers.tsx`、`CommandListCard.tsx`、`CommandIcon.tsx`：统一开关、中性分段选择器、无底色下拉、按钮、键帽录制/冲突态、等宽别名行内编辑、主题/材质缩略图选择器、卡片/行/可删列表行与 `size` 图标尺寸。
  - 重构 `src/components/SettingsView.tsx`：232px 侧边栏（无边框搜索框 + `⌘F`/`Ctrl F` + 实时高亮/回车/Esc、无标题系统组 +「功能」+「扩展」三组、`+` 导入按钮与「浏览扩展商店…」行）、顶部工具栏（前进/后退按钮组 + 仅在通用/快捷键/进阶/关于显示页名 + `⌘P` 下拉筛选），移除页头大标题、「自动保存」标签与底栏。
  - 重构页面：`GeneralPage.tsx`、`ShortcutsOverviewPage.tsx`、`AdvancedPage.tsx`、`AboutPage.tsx`、`AppsSettingsPage.tsx`、`ClipboardSettingsPage.tsx`、`QuicklinksSettingsPage.tsx`、`FilesSettingsPage.tsx`、`SnippetsSettingsPage.tsx`、`WindowLayoutSettingsPage.tsx`、`BookmarksSettingsPage.tsx`、`ExtensionDetailPage.tsx`。
  - 同步更新 `src/locales/zh-CN.json`、`src/locales/en-US.json`（1025 keys 对齐）与 `src/__tests__/viewsEmptyAndAutostart.test.mjs`（对齐单行自启行断言）。
- **已通过**
  - `npm run typecheck`：通过。
  - `npm run check:i18n`：通过（`2 locales, 1025 keys aligned, 215 backend keys, 16 runtime keys resolved`）。
  - `npm run check:ipc`：通过（`84 invoked, 84 registered, 26 imported types`）。
  - `npm run check:contrast`：通过（`550 graded pairs`、`270 Tailwind pairs`，`0 below AA`）。
  - `npm run build`：通过（`vite build` 270ms）。
  - `npm test`：通过（`318/318`）。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：通过（`flickdash` 93、`flickdash-core` 425+7+5、`flickdash-geom` 10、`flickdash-platform` 151）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：通过（0 warnings）。
- **旧文件核查**
  - `src/components/settings/` 下当前**已不存在** `AliasesPage.tsx`、`HistoryPage.tsx`、`PrivacyAndFilesPage.tsx`；仅 `scripts/privacy-and-files-e2e.mjs` 仍引用 `src/components/settings/PrivacyAndFilesPage.tsx`（未擅自删除或改动该脚本）。
- **待验**
  - macOS：在外部终端 **Ghostty** 运行 `npm run app:dev`，逐页截图深色/浅色与 `docs/design/mockups/flickdash-settings-c.html` 并排对比，记录视觉差异（本次未完成逐页截图对比）。
  - Windows：未在真机运行，窗口装饰、透明标题栏、侧边栏留白与 `Ctrl`/`Alt` 键帽展示全部**待验**。
- **下一步**
  - 在 Ghostty Dev 模式完成深色/浅色逐页视觉对比与微调；确认后处理 `scripts/privacy-and-files-e2e.mjs` 及旧页面残留引用（如 `CommandsPage.tsx` / `ExtensionsPage.tsx` / `HotkeyPage.tsx` / `ImportPage.tsx` / `LinksPage.tsx` / `PrivacyPage.tsx` 等旧设置子页是否继续保留）。

### 2026-12-24 第二十八批 · 统一交互契约与设置页方案 B（上下双区 + 无框行内触发）

**目标**：按 `docs/design/INTERACTION_SYSTEM.md` 与 `docs/design/RAYCAST_UI_REDESIGN.md` §9 落地设置页 B（上下双区侧边栏 + 无框行内 `Alias` / `Add Hotkey` 触发 + 独立功能页）和统一 `⌘K` / `⌘P` 交互基础。

- **统一交互系统（前端）**
  - 新增 `src/interaction/contract.ts`：`ViewId` / `ViewContract` / `ACTION_SECTION_ORDER` / `isActionShortcut` / `isFilterShortcut` / `platformModifier` / `platformModifierKeys` / `sortActionsBySection` / `deriveFooterHints`。
  - 更新 `src/components/Footer.tsx`：统一所有视图底栏结构，补齐 `files` / `snippets` / `window-layout` / `bookmarks` / `store` 的 `操作 ⌘K` 按钮。
  - 更新 `src/App.tsx`：接入统一快捷判断与动作分组排序，为 `snippets` / `bookmarks` / `window-layout` / `store` 补齐 `ActionPanel`（`⌘K`）。
- **设置页方案 B 重构**
  - 新增 `src/components/settings/InlineTriggers.tsx`：`AliasTrigger`（点击变行内输入框，`Enter` 保存、`Esc` 取消、失焦保存，hover 显示清除按钮）与 `HotkeyTrigger`（点击录制，冲突标红，`Delete`/`Backspace` 清除）。
  - 新增 `src/components/settings/CommandListCard.tsx`：无表头 `[30px 图标] [标题/副标题] ... [Alias] [Hotkey]` 列表行，支持选中态与只读跳转模式。
  - 新增独立页面：`ShortcutsOverviewPage.tsx`（只读总览 + `⌘P` 筛选 + 点击跳所属页）、`AppsSettingsPage.tsx`（索引数/重新索引 + `⌘P` 筛选 + 行内触发）、`QuicklinksSettingsPage.tsx`、`SnippetsSettingsPage.tsx`、`WindowLayoutSettingsPage.tsx`、`BookmarksSettingsPage.tsx`、`ExtensionDetailPage.tsx`（接 `pluginPreferencesManifest` 显示真实命令与偏好）。
  - 更新 `GeneralPage.tsx`（可选内置全局热键录制行）、`ClipboardSettingsPage.tsx` 与 `FilesSettingsPage.tsx`（补充 `Commands` 分组与真实内置命令 ID `builtin:clipboard-history` / `builtin:file-search`）。
  - 重构 `src/components/SettingsView.tsx`：上下双区侧边栏（上半区 `通用 / 快捷键 / 进阶 / 关于` + 下半区彩色图标平铺 7 个内置功能 + `已安装扩展` 分组及商店/导入快捷入口）、设置项级 `⌘F` 跨页搜索、右上角 `⌘P` 筛选下拉、统一底栏与 `⌘K` `ActionPanel`，保留旧 `section` 路由兼容。
- **i18n**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步新增 48 个键（共 978 keys 对齐）。
- **已通过**
  - `npm run typecheck`：通过。
  - `npm run check:i18n`：通过（`2 locales, 978 keys aligned, 213 backend keys, 16 runtime keys resolved`）。
  - `npm run check:ipc`：通过（`82 invoked, 82 registered, 26 imported types`）。
  - `npm run check:contrast`：通过（`550 graded pairs` + `270 Tailwind utilities`，`0 below AA`）。
  - `npm run build`：通过（`vite build` 297ms）。
- **`npm test` 复测（2026-12-24 22:40，提交 `032a2b3` 之后）**
  - 测试已统一迁入 `src/__tests__/`，`tsxHarness.mjs` 随迁移修正后，原先 5 个失败用例（`clipboardHistory`、`viewsEmptyAndAutostart`、`viewsRender`、`subviewFlow`、`importView`）全部恢复：**318/318 通过**。
  - 同时复跑：`npm run typecheck` 通过；`npm run check:i18n` 通过（978 keys）；`node --test plugin-runtime/test/*.test.mjs` 100/100、`plugin-runtime/src/browserExtension.test.mjs` 2/2 通过。
  - 本次复测前的记录（282/287，5 个失败）作废。
- **待验**
  - 在外部终端 Ghostty 运行 `npm run app:dev` 真机验收深色/浅色、侧边栏双区、行内 `Alias`/`Add Hotkey` 触发、`⌘K` / `⌘P` / `⌘F` 交互。
  - 后续收口：`ClipboardHistory.tsx` 与 `PluginView.tsx` 内部 `⌘K` 面板彻底并轨到根级 `ActionPanel`；死页面 `AliasesPage.tsx` / `HistoryPage.tsx` / `PrivacyAndFilesPage.tsx` 待用户逐个确认后删除。

### 2026-12-24 第二十七批 · 剪贴板图片元信息对齐 Raycast（缩略图 / 尺寸 / 大小 / 来源）

**目标**：让剪贴板历史里的图片条目像 Raycast 一样显示 `24×24` 圆角缩略图、`图片 (宽×高)`、右侧「尺寸 / 大小 / 来源」信息，并让单位换算与 Raycast 一致。

- **列表行（前端）** `src/components/ClipboardHistory.tsx`
  - 预加载列表中**所有**图片条目的预览（`ipc.clipImagePreview(id)`），不再只加载选中项。
  - 图片行改为 `24×24`（`h-6 w-6 rounded-[5px]`）圆角缩略图；`onLoad` 读取 `naturalWidth × naturalHeight` 得到真实像素尺寸，行标题显示 `图片 (宽×高)`。
  - 尺寸未知时回退到原「图片占位 · N B」文案；置顶图标在有缩略图时让位给缩略图。
- **右侧信息区（前端）**
  - 新增「尺寸」行：`1422×740`（紧凑写法，与 Raycast 一致）。
  - 新增「来源」行：显示剪贴板条目的来源应用名。
  - 「大小」行改为 **SI 十进制单位**：`259 kB` / `1.29 MB`（此前用 1024 进制，Raycast 用 1000 进制，这是两边数字对不上的真正原因）。
- **来源应用（新增能力，Rust 全链路）**
  - `src-tauri/crates/platform/src/clipboard.rs`：新增 `ClipboardOwner` 与 `SystemClipboardBackend::frontmost_app()`；macOS 用 `NSWorkspace.frontmostApplication` 取应用名与 bundle id，Windows 用 `GetForegroundWindow` + `QueryFullProcessImageNameW` 取可执行文件名，其他平台返回 `None`。
  - `src-tauri/crates/core/src/clipboard.rs`：`ClipboardEntry` 新增 `source: Option<SourceApp>`（`#[serde(default)]`，旧数据可读），新增 `with_source()`；`ClipboardPrivacy::admit` 落库时写入来源。
  - `src-tauri/crates/core/src/store.rs`：schema 升到 **v6**，新增 `source_process` / `source_bundle` 两列（迁移前写入的行保持空）；读取映射与插入语句同步更新。
  - `src-tauri/src/tools.rs`：剪贴板轮询线程、手动「捕获」与模拟剪贴板三条入口都在写入时附带来源应用。
  - 前端 `src/types.ts` / `src/ipc.ts`：`ClipRaw` / `Clip` 增加 `source` 字段并做映射。
- **i18n**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步新增 `clipboard.imageDimensions`、`clipboard.preview.dimensions`、`clipboard.preview.source`。
- **约定遵守**：仍走 `⌘P` 下拉筛选，未新增横向筛选栏；`⌘P` 仍是置顶快捷键。
- **验证结果**
  - `npm run typecheck`：通过。
  - `npm run build`：通过（`vite build` 273 ms）。
  - `npm run check:i18n`：通过（`2 locales, 843 keys aligned, 213 backend keys, 16 runtime keys resolved`）。
  - `cd src-tauri && cargo test --workspace`：`flickdash-core` 425 个用例全通过（新增 `clipboard_entries_keep_their_source_application` 1 个），其余 crate 全绿。
  - `cd src-tauri && cargo clippy --workspace --all-targets -- -D warnings`：通过。
  - **真机（macOS，Dev 模式）**：本机数据库已由 v5 自动迁移到 v6（`PRAGMA table_info(clipboard_items)` 可见两个新列），新捕获条目已写入来源，实测取到 `Google Chrome`（`com.google.Chrome`）与 `ChatGPT`（`com.openai.codex`）。
  - **数值核对**：对照本机缓存 PNG 的真实字节——`3912027468275207.png` 为 1360×814 / 259374 B，十进制即 `259 kB`，与 Raycast 显示的 `1360×814` + `259 kB` 完全一致；此前差异来自 1000/1024 进制与两边选中的是不同条目。
- **待验**
  - Windows 侧 `frontmost_app()` 未实机验证（仅通过编译与 clippy）。
  - 迁移前写入的旧条目没有来源，右侧不显示「来源」行；如需回填需重新复制一次内容。

### 2026-12-24 第二十六批 · 三线并行真机体验升级（剪贴板多格式 / 插件导入管理 / 主面板 UI 质感）

按 3 个并行子代理严格按文件边界完成修改，并由主代理统一收口接线共享文件（`src-tauri/src/lib.rs`、`src/types.ts`、`src/ipc.ts`、`src/locales/zh-CN.json`、`src/locales/en-US.json`）。

- **线 A · 剪贴板多格式与真粘贴**
  - `src-tauri/crates/platform/src/clipboard.rs`：新增 `MAX_CLIPBOARD_IMAGE_BYTES`（16 MiB）与 `ClipboardPayload`（`Text` / `Image { png, byte_size }` / `Files`）；接通 macOS `NSPasteboard` 多格式读取（PNG 优先、TIFF 转 PNG）、PNG 写回与 `NSPasteboardTypeFileURL` 文件列表解析，非 macOS 保持桩实现。
  - `src-tauri/src/tools.rs`：`start_clipboard_watcher` 改用 `backend.read_payload()` 并按 `content_hash` 去重。
  - `src/components/ClipboardHistory.tsx`：补齐类型筛选栏（含 `file`）、图片缩略图预览（`previewDataUrl`）与「恢复并粘贴」按钮。
- **线 B · Raycast 插件导入与管理重做**
  - `src-tauri/src/plugin.rs`：新增 `PluginInspection`、`normalize_plugin_source`、`inspect_plugin_dir` 及 3 个命令（`pick_plugin_source`、`inspect_local_plugin`、`install_plugin_and_enable`）；统一残留错误消息为稳定错误码。
  - `src/components/ImportView.tsx`：新增 3 步进度条、解析/写入状态提示、结构化错误框与重试按钮、加密归档提示。
  - `src/components/PluginManager.tsx`：接入原生目录选择与检查预览卡（命令数、偏好数、必填偏好、构建状态、缺失入口、已安装版本），支持一键「安装并启用」。
- **线 C · 主面板 UI 质感重做**
  - `src/styles.css`、`src/components/SearchBar.tsx`、`src/components/ResultList.tsx`、`src/components/ResultRow.tsx`、`src/components/Footer.tsx`：优化主面板圆角（`16px`）、毛玻璃/实色阴影层次、搜索栏（`56px` 高、`24px` 图标、`20px` 字号）、列表行选中态与分类标签、底栏（`40px`）与快捷键帽质感。
- **统一接线**
  - `src-tauri/src/lib.rs`：注册 `plugin::pick_plugin_source`、`plugin::inspect_local_plugin`、`plugin::install_plugin_and_enable`。
  - `src/types.ts`、`src/ipc.ts`：新增 `PluginInspection`、`pickPluginSource`、`inspectLocalPlugin`、`installPluginAndEnable`，`toClip()` 保留 `image` 条目并透传 `previewDataUrl`。
  - `src/locales/zh-CN.json`、`src/locales/en-US.json`：同步补齐 27 个新增键（840 keys 对齐）。
- **已通过**
  - `npm run typecheck`、`npm run build`（322ms）、`npm run check:i18n`（840 keys）、`npm run check:ipc`（80/80）、`npm run check:contrast`（550/550 WCAG AA）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：零警告。
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline`：`flickdash` 93/93 通过、`flickdash-core` 422/424 通过（其余 2 项为并发负载下的性能预算抖动）。
- **失败（与本次改动无关的并发性能预算）**
  - `flickdash-core`：`files::tests::file_search_latency_over_ten_thousand_entries`（p95 169ms > 80ms）、`index::pinyin::tests::generic_pinyin_search_budget`（p95 197ms > 80ms）。
- **待验**
  - macOS 真机 `NSPasteboard` 图片/文件复制、TIFF 转 PNG、真粘贴到前台应用（含 `clip_restore_and_paste` / `clip_image_preview` 后续缓存与 IPC 接线）。
  - 本地 Raycast 扩展目录选择、未构建提示与一键安装启用真机流程；`.rayconfig` 导入页错误重试流程。
  - 浅色/深色与毛玻璃/实色材质在 macOS/Windows 真机 Dev 模式下的视觉观感。

### 2026-12-24 第二十五批 · 真实 Raycast 扩展兼容性实测与扩展商店远程安装链路

拉取 5 个真实 Raycast 官方扩展完成端到端兼容测试，修复暴露的运行时与宿主缺口，并补全扩展商店远程下载安装链路。

- **真实 Raycast 扩展兼容性实测（新增 `scripts/real-extension-compat.mjs`）**
  - 样本（取自 `raycast/extensions` 官方仓库，临时落于被忽略的 `src-tauri/target/real-extensions/`）：`base64`（List + 剪贴板）、`date-converter`（List + 第三方日期库 + `Clipboard.paste`）、`emoji`（List + 1898 项数据文件）、`word-count`（Form + 选区/剪贴板）、`1bookmark`（Detail + `Cache` 类）。
  - 结果：**5/5 全部通过**（`load=loaded`、`render=rendered`、`flow=ok`、`status=ok`）。
- **运行时与宿主兼容修复**
  - `plugin-runtime/src/utils.js`：补齐 `usePromise(fn, args, options)`，按真实 `@raycast/utils` 语义以 `fn(...args)` 调用并返回对象（`data`/`isLoading`/`error`/`cancel`/`revalidate`/`mutate`）。
  - `plugin-runtime/src/api.js`：`Clipboard` 补齐 `read`、`write`、`paste`；`Cache` 改为既支持 `new Cache(name)` 构造又支持静态方法的类；`environment` 补齐 `assetsPath` 与 `extensionPath`（由 `main.js` 启动会话时注入）。
  - `src-tauri/crates/core/src/capabilities.rs`、`src-tauri/src/plugin.rs`：新增 `ClipboardReadContents`（`Clipboard.read`）与 `ClipboardPaste`（`Clipboard.paste`）宿主能力。
  - `src-tauri/crates/platform/src/paste.rs`：新增 macOS `paste_into_frontmost_app()`（通过 `osascript` 发送 `Cmd+V`，其他平台返回 `Unsupported`）。
  - `src-tauri/crates/core/src/manifest.rs`、`src-tauri/src/preferences.rs`、`src-tauri/src/state.rs`：支持未设置偏好字段的中性默认值（`neutral_value`）以及命令级偏好合并（`resolve_command_preferences`）。
- **扩展商店远程安装链路**
  - `src-tauri/Cargo.toml`：新增 `ureq = { version = "2.12", default-features = false, features = ["tls"] }`（已登记 `docs/THIRD_PARTY.md`）。
  - `src-tauri/src/store_cmd.rs`、`src-tauri/src/lib.rs`、`src-tauri/src/plugin.rs`：新增 `store_install_remote` 命令（HTTPS 白名单校验、`MAX_ARCHIVE_BYTES` 限流下载、SHA-256 与字节数校验、临时文件解压安装、完成后清理并调用 `refresh_plugin` 刷新索引）；`store_uninstall_extension` 同步改为调用 `refresh_plugin(&app, &id, None)`。
  - `src/ipc.ts`、`src/components/ExtensionStoreView.tsx`：新增 `storeInstallRemote` 并在商店界面点击安装/更新时直接走远程校验安装流程。
  - `src/locales/zh-CN.json`、`src/locales/en-US.json`：同步新增 `store.toast.installed` 及 `error.store.*` 键（813 keys 对齐）。
- **已通过**
  - `npm run typecheck`、`npm run check:i18n`（813 keys）、`npm run check:ipc`（77/77）、`npm run build`（371ms）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：零警告。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core -p flickdash-platform -p flickdash-geom --offline`：全通过（`flickdash-platform` 150 passed）。
  - `node --test plugin-runtime/test/*.test.mjs`：100/100 通过。
  - `node scripts/real-extension-compat.mjs`：5/5 全部通过。
- **待验**
  - `Clipboard.paste` 在 Windows 上暂返回 `Unsupported`，真实辅助功能粘贴需 macOS 真机点验。
  - `store_install_remote` 需配合真实的 HTTPS registry 压缩包端到端联调验收。

### 2026-12-24 第二十四批 · 偏好面板去 stub、格式化收口与文档同步（收尾）

在第二十三批基线（保留全部未提交改动）上完成剩余收尾项。未提交、未推送、未建远端。

- **偏好面板彻底走 IPC（`src/components/PluginPreferences.tsx`、`src/components/PluginManager.tsx`）**
  - 移除 `PluginPreferences` 的 deprecated `manifest` prop 与 `PluginManager` 传入的空 manifest stub；面板只经 `plugin_preferences_manifest` 获取字段定义。
- **格式化收口**
  - 对本轮新增/改动的 Rust 文件执行 `rustfmt --edition 2021`：`crates/geom/src/lib.rs`、`crates/platform/src/{windows_logic,windows_clipboard_logic,windows_keyring_logic,autostart}.rs`、`crates/core/tests/oauth_offline_fixture.rs`。
  - 全仓纯格式化仍未做：会把历史改动与格式化混在同一 diff，违反「单独一笔仅格式化改动」的可 review 要求，留待提交后处理。
- **文档同步（`docs/ACCEPTANCE.md`、`docs/NEXT_TASKS.md`、`README.md`）**
  - `docs/ACCEPTANCE.md` 新增第二十三批验收表；`docs/NEXT_TASKS.md` 新增第十七至二十三批完成情况表；`README.md` 补充 `plugin_preferences_manifest` 命令与最新状态说明。
- **已通过**
  - `npm run typecheck`、`npm run check:i18n`（2 locales, 809 keys, 208 backend keys）、`npm run check:ipc`（76/76）、`npm run check:contrast`（550 graded + 270 Tailwind graded，0 below AA）、`npm test`（321/321）。
  - `npm run build -- --outDir "$PWD/src-tauri/target/frontend-night-batch-5"`：通过。
  - `npm run runtime:build && node --test plugin-runtime/test/*.test.mjs`：100/100；`node scripts/plugin-compat.mjs`：11 entries，`unexpectedFailures=0`，`activeChildCount=0`。
  - `node scripts/verify-windows-parity.mjs`：76 passed / 1 warned / 0 failed；`git diff --check`：通过。
  - Rust：`flickdash-geom` 10/10、`flickdash-platform` 149/149、`flickdash-core` 424 + 7 + 5、app `--lib` 89/89、双目标 `cargo clippy --all-targets --offline -- -D warnings` 零警告。
- **失败**
  - 无。
- **待验**
  - Windows 原生探针与 `workflow_dispatch` 真机验证。
  - 全仓 `rustfmt` 纯格式化（待提交后单独进行）。

### 2026-12-24 第二十三批 · 几何原语接线、偏好 manifest 独立 IPC 与对比度审计面扩展

在第二十二批基线（保留全部未提交改动）上并行完成 3 项核心收敛任务并由主控收口词典。未提交、未推送、未建远端。

- **几何原语接线（`flickdash-geom`）**
  - `flickdash-core` 与 `flickdash-platform` 共同依赖 `flickdash-geom`，两侧重复几何计算改为调用统一原语：`right_i32` / `bottom_i32` / `is_empty_rect` / `contains_point` / `intersection_area` / `rect_center`、`clamp_origin_i32`（platform 语义）/ `clamp_origin_in_span`（core 语义）/ `fit_size_i32`、`is_valid_scale` / `effective_scale` / `round_i32` / `round_u32` / `snap_to_device_pixel`。
  - 公开类型（`WindowRect` / `DisplayGeometry` / `Rect` / `Screen`）形状与序列化契约不变；两种钳制语义分别保留原溢出边界行为；既有单测原样通过。
- **偏好 manifest 独立 IPC**
  - Rust：新增命令 `plugin_preferences_manifest(app, id)`，从已安装扩展的 `package.json` 读取并校验 `manifest.name == id`，只输出字段定义、不含用户值；稳定错误码 `error.plugin.not_found`、`error.plugin.manifest_invalid`。
  - 前端：`src/ipc.ts` 增加 `pluginPreferencesManifest(id)`，`src/types.ts` 增加 `PluginPreferenceKind` / `PluginPreferenceOption` / `PluginPreferenceDefinition` / `PluginPreferenceCommandDefinition` / `PluginPreferencesManifest`；`PluginPreferences.tsx` 拆为容器（走 IPC 自取 manifest，扩展切换时重新拉取）与纯渲染表单。
  - 主控收口词典：`error.plugin.not_found`（zh-CN「未找到该扩展」/ en-US「The extension was not found」）、`error.plugin.manifest_invalid`（zh-CN「扩展清单无效」/ en-US「The extension manifest is invalid」）。
- **对比度审计面扩展（`scripts/contrast-check.mjs`、`src/styles.css`）**
  - 新增表面 `hover-elevated`（`bg-elevated/60`）、`hover-selected`（`bg-accent/70`）、`soft-sunken`（`bg-sunken/70`）、`overlay`（`bg-background/95`）；层级栈支持逐层 alpha，贴合浏览器真实合成。
  - graded 色对 310 → **550**，Tailwind utilities 审计 60 → **270**；D4 历史基线保持 77/77。
  - 修复：`.kind-calculator` 在 `accent-soft` 表面为 3.82–3.97:1（低于 AA），由 `text-emerald-700` 改为 `text-emerald-800`；深色 `.kind-link` 由 `dark:text-blue-400` 调整为 `dark:text-blue-300`。
  - 同时修复 `--json` 输出在管道场景被截断的隐患（改为同步 `writeSync`）。
- **已通过**
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-geom --offline`：10 passed。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform --offline`：149 passed。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --offline`：424 unit + 7 `fuzz_and_chaos` + 5 `oauth_offline_fixture` passed。
  - `cargo test --manifest-path src-tauri/Cargo.toml --offline --lib`：89 passed。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
  - `npm run typecheck`、`npm run check:i18n`（2 locales, 809 keys, 208 backend keys）、`npm run check:ipc`（76 invoked / 76 registered）、`npm run check:contrast`（550 graded + 270 Tailwind graded，0 below AA）、`npm test`（321/321）。
  - `npm run build -- --outDir "$PWD/src-tauri/target/frontend-night-batch-4"`：通过（`index-x98yl2oy.js` 567.82 kB / gzip 169.00 kB）。
  - `npm run runtime:build && node --test plugin-runtime/test/*.test.mjs`：100/100；`node scripts/plugin-compat.mjs`：11 entries，`unexpectedFailures=0`，`activeChildCount=0`。
  - `node scripts/verify-windows-parity.mjs`：76 passed / 1 warned / 0 failed；`git diff --check`：通过。
- **失败**
  - 无。
- **待办**
  - 单独一笔 `rustfmt` 纯格式化（避免与当前功能改动混在同一 diff）。
  - Windows 真机与 `workflow_dispatch` 验证仍待验。

### 2026-12-24 第二十二批 · 无 C 依赖几何 crate `flickdash-geom` 与深色对比度余量收口

在第二十一批基线（保留全部未提交改动）上完成几何 crate 拆分与深色模式对比度余量收口。未提交、未推送、未建远端。

- **新建 `src-tauri/crates/geom`（`flickdash-geom`）**
  - 零第三方依赖、零 C 依赖，接入 `src-tauri/Cargo.toml` workspace members。
  - 提供 `RectBounds`、`clamp_i32`、`clamp_rect_origin`、`scale_round_i32` 三个公共纯几何原语及 3 项单测，供后续 `flickdash-core` 与 `flickdash-platform` 共同依赖而不把 `rusqlite`（`bundled`）带入交叉目标编译。
- **深色对比度余量收口（`src/styles.css`）**
  - `.kind-link` 深色变体由 `dark:text-blue-400` 调整为 `dark:text-blue-300`，显著拉高在深色选中行背景上的对比度余量。
- **说明（`E1` / `E3` / 独立 manifest IPC）**
  - `E1`：按 `AGENTS.md` 约定，`.github/workflows/ci.yml` 保持仅 `workflow_dispatch` 手动触发，不新增 `push` 自动触发。
  - 本机已确认存在 `/opt/homebrew/bin/rustfmt`，但本批未做全仓纯格式化改动，避免与当前多批未提交功能改动混在一起。
  - `PluginPreferences` 拉取扩展 manifest 的独立 IPC 留待下一批单独接线（需同步改 `src/ipc.ts` 与 `src-tauri/src/lib.rs`）。
- **已通过**
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-geom --offline`：3 passed, 0 failed。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-geom --all-targets --offline -- -D warnings` 与 `--target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
  - `npm run check:contrast`：310 graded pairs + 60 Tailwind graded pairs，0 below AA。
  - `git diff --check`：通过。
- **失败**
  - 无。
- **待办**
  - 把 `window_ops.rs` 与 `window_layout.rs` 切到 `flickdash-geom` 的统一原语上调用。
  - 单独一笔 `rustfmt` 纯格式化提交（与功能改动分离）。
  - 为 `PluginPreferences` 补充拉取扩展 manifest 的独立 IPC。

### 2026-12-24 第二十一批 · `launchCommand` 双夹具、隐私与文件页回归、OAuth 离线夹具与几何依赖评估

在第二十批基线（保留全部未提交改动）上并行推进 4 项核心收敛任务：3 项完成落地，`window_ops` 几何收口因跨平台依赖冲突安全回滚并给出方案。未提交、未推送、未建远端。

- **`launchCommand` 跨扩展双夹具回归（`plugin-runtime/test/launch-command.test.mjs`）**
  - 新增 3 个双夹具用例（合成夹具在 `src-tauri/target/launch-command-test-fixtures`），覆盖 `System.launchCommand` 载荷完整性与双会话隔离、`error.plugin.not_found` / `error.plugin.launch_denied` 错误透传、并发/重复调用 `callId` 隔离与子进程回收。
- **隐私与文件设置页直接渲染回归（`src/privacyAndFilesPage.test.mjs`）**
  - 基于 `src/tsxHarness.mjs` 覆盖默认/空状态、合成数据状态（排除应用、保留期、暂停开关、授权目录、`saving`）及边界状态（`error`/`notice`、无真实用户路径泄露），全部文案取自 `t()`。
- **OAuth PKCE 离线伪授权服务器夹具（`src-tauri/crates/core/tests/oauth_offline_fixture.rs`）**
  - 新增 `OfflineAuthServer` 纯内存状态机及 5 个测试，覆盖完整 PKCE 流程、恒定时间 state 校验与状态复位、`Debug` 脱敏、8 线程并发刷新折叠与 `revoke()`、缺 `refresh_token` 报错，以及缺 `code`/空 `code`/64 KiB 超长错误响应边界。
- **`window_ops.rs` 几何计算复用 `window_layout`（已回滚，待定方案）**
  - 尝试让 `flickdash-platform` 依赖 `flickdash-core` 时，macOS 上交叉 `clippy --target x86_64-pc-windows-msvc` 触发 `rusqlite`（`bundled`）编译 `sqlite3.c` 缺少 `'stdlib.h'` 失败，已回滚 `Cargo.toml` 与 `window_ops.rs`。
  - 可选方案：新建无 C 依赖的轻量几何 crate（推荐）、让 `core` 依赖 `platform`、或将 `rusqlite` 设为 optional feature。
- **已通过**
  - `node --test plugin-runtime/test/launch-command.test.mjs`：3/3；`node scripts/plugin-compat.mjs`：11 entries，`unexpectedFailures=0`，`activeChildCount=0`。
  - `node --test src/privacyAndFilesPage.test.mjs src/privacyAndFiles.test.mjs`：12/12。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --offline --test oauth_offline_fixture`：5/5。
  - `npm run typecheck`、`npm run check:i18n`（807 keys）、`npm run check:ipc`（75/75）、`npm run check:contrast`（310 graded + 60 Tailwind graded，0 below AA）、`git diff --check`。
- **失败**
  - 无。
- **待定 / 待验**
  - `window_ops` / `window_layout` 几何复用方案待确认（推荐新建轻量无 C 依赖的几何 crate）。
  - 真机/Windows `workflow_dispatch` 验证保持待验。

### 2026-12-24 第二十批 · Windows 原生 `#[cfg(test)]` 用例补齐（只读/无副作用）

在第十九批基线（保留全部未提交改动）上补齐三个 Windows 专属适配器的原生用例（全部只读或仅作用于自有内存/临时目录，不读写用户剪贴板/凭证管理器，不抢焦点、不改前台窗口）。未提交、未推送、未建远端。

- **`src-tauri/crates/platform/src/windows.rs`（保留原有 2 项 + 新增 8 项 = 10 项）**
  - 新增 `default_search_scopes_point_at_real_start_menu_locations`、`shortcut_info_parses_a_synthetic_shortcut_file`、`shortcut_info_rejects_files_that_are_not_shortcuts`、`scan_shortcuts_finds_a_fixture_in_a_synthetic_directory`、`scan_applications_only_reports_shortcut_entries`、`window_ids_that_are_not_handles_are_rejected`、`a_null_window_handle_is_reported_as_missing`、`the_current_process_image_name_is_an_executable`。
- **`src-tauri/crates/platform/src/windows_clipboard.rs`（新增 6 项）**
  - 新增 `win32_format_constants_match_the_platform_independent_ones`、`global_memory_holds_a_utf16_string_with_its_terminator`、`global_memory_round_trips_text_outside_the_basic_plane`、`win32_failures_map_onto_the_backend_error`、`the_clipboard_sequence_number_is_readable_and_monotonic`、`oversized_text_is_rejected_before_the_clipboard_is_touched`。
  - 未覆盖 `read_text`/`read_image`/合法 `write_text` 及 `ClipboardSession` 失败路径（避免触碰真实剪贴板），留待 Windows 真机验证。
- **`src-tauri/crates/platform/src/windows_keyring.rs`（新增 10 项）**
  - 新增 `a_missing_credential_maps_to_the_not_found_error`、`a_denied_credential_maps_to_the_permission_denied_error`、`an_unmapped_credential_error_maps_to_a_backend_error`、`wide_strings_end_with_a_null_unit`、`pwstr_reads_the_buffer_it_borrows`、`an_empty_target_becomes_a_single_null_unit`、`reading_a_missing_target_reports_not_found`、`deleting_a_missing_target_succeeds`、`listing_a_missing_namespace_yields_no_keys`、`listing_namespaces_never_panics`。
  - 未调用 `set()` 写入真实凭证管理器，留待 Windows 真机验证。
- **已通过**
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform --offline`（macOS）：149 passed, 0 failed。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-platform --all-targets --offline -- -D warnings`（macOS）：零警告。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
- **失败**
  - 无。
- **待验**
  - 上述 26 项 Windows-only 用例目前仅在本机通过交叉编译与 clippy 校验，实际执行需在 Windows 机器或 GitHub Actions `workflow_dispatch` 上运行。

### 2026-12-24 第十九批 · Windows 平台层跨平台单测补齐与 parity 告警清零

在第十八批基线（保留全部未提交改动）上并行完成 3 个专项并统一收口。未提交、未推送、未建远端。

- **拆分方案**
  - `windows.rs` / `windows_clipboard.rs` / `windows_keyring.rs` 整体被 `#[cfg(target_os="windows")]` 门控，在 macOS 上不编译，因而长期没有任何单测。
  - 新增三个平台无关逻辑模块并接入 `src-tauri/crates/platform/src/lib.rs`：
    - `src-tauri/crates/platform/src/windows_clipboard_logic.rs`：Win32 剪贴板格式常量（`CF_UNICODETEXT` / `CF_DIB` / `CF_DIBV5`）、图片格式优先级与选择、DIB→PNG 纯逻辑、文本上限与 UTF-16 字节数。
    - `src-tauri/crates/platform/src/windows_keyring_logic.rs`：命名空间枚举过滤串、从目标名集合提取 keys/namespaces（排序去重）、命名空间归属判断、blob 上限检查、宽字符串编码。
    - `src-tauri/crates/platform/src/windows_logic.rs`：快捷方式 → `AppEntry` 映射、`.lnk` 文件名识别与路径切分、图标尺寸常量一致性、镜像名缓冲区截断。
  - 三个 Windows 适配器改为委托调用纯函数，Win32 调用顺序与语义保持不变；`windows_clipboard.rs` 用 `const _: ()` 断言 Win32 `CF_*` 与平台无关常量恒等，避免漂移。
- **新增单测（27 项，全部在 macOS 上可跑）**
  - 剪贴板 7 项：格式常量数值、优先级顺序、仅 DIB / 两者都有 / 都没有 / 全未知的选择分支、DIB→PNG 成功与失败路径（截断、位深错误、零尺寸、缺像素）、超长文本拒绝（等于上限 / 超过上限）、UTF-16 单元数与字节数（含结尾 NUL 与代理对）。
  - 凭证管理器 11 项：过滤串构造、从合成目标名集合提取 keys/namespaces（忽略非法目标名、去重、排序稳定）、空集、命名空间归属、超限拒绝、恰好等于上限、宽字符串结尾 NUL 与代理对。
  - 平台层 9 项：合成快捷方式集合 → `AppEntry` 映射（path/title/keywords 保留、`bundle_id`/`version` 为 `None`、顺序不变）、空扫描、`.lnk` 识别、非法名被拒、`\` 与 `/` 切分、图标尺寸一致性、缓冲区截断边界。
- **parity 脚本同步（`scripts/verify-windows-parity.mjs`）**
  - 测试探测改为同时识别适配器的平台无关 companion 模块，3 条「no unit tests」告警全部消除。
- **已通过**
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform --offline`：149 passed（第十八批为 123，+26），0 failed。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --offline`：422 unit + 7 `fuzz_and_chaos` passed，0 failed。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
  - `node scripts/verify-windows-parity.mjs`：76 passed / 1 warned / 0 failed（仅剩 darwin 跳过原生探针）。
- **失败**
  - 无。
- **待验**
  - Windows 原生探针（剪贴板文本与图像往返、Credential Manager 写读删枚举、`Run` 注册表写查删、真实窗口移动）需 Windows 机器或 GitHub Actions `workflow_dispatch` 执行。
  - `windows.rs` / `windows_clipboard.rs` / `windows_keyring.rs` 中仅 Windows 编译的 `#[cfg(test)]` 用例只能由 Windows CI 执行，本机已通过 Windows target clippy 做编译校验。
  - 真实 Win32 剪贴板与凭证管理器行为仍只有原生探针覆盖，纯逻辑层无法替代。

### 2026-12-24 第十八批 · Tailwind 对比度缺口收口、Windows 平台层自检与运行时抖动修复

在第十七批基线（保留全部未提交改动）上并行完成 2 个专项并统一收口。未提交、未推送、未建远端。

- **Tailwind 对比度缺口修复（`src/styles.css`、`scripts/contrast-check.mjs`）**
  - `.kind-link`：`text-blue-600` → `text-blue-700 dark:text-blue-400`；`.kind-plugin`：`text-violet-600` → `text-violet-700 dark:text-violet-300`；`.kind-calculator`：`text-emerald-600` → `text-emerald-700 dark:text-emerald-400`。
  - Tailwind utilities 审计由 informational 升级为 graded（低于 AA 时 `npm run check:contrast` 退出码为 1），并计入 `--json` 的 `tailwindFailures`。
  - 60 个审计色对全部达到 AA 4.5:1，最终区间 **4.60 – 9.08**（link 4.60–6.61 / plugin 6.27–9.08 / calculator 4.61–8.69）；最低值为深色 `dark:text-blue-400` 在选中行背景（4.60 solid / 4.98 glass）。
- **Windows 平台层自检与 CI 加固（`.github/workflows/ci.yml`、`.github/workflows/windows-self-hosted.yml`、`scripts/setup-flickdash-windows.ps1`、新增 `scripts/verify-windows-parity.mjs`）**
  - 两个工作流新增 `Lint the Windows platform layer`（`cargo clippy -p flickdash-platform --target <windows triple> --all-targets -- -D warnings` + `cargo test -p flickdash-platform`）与 `Windows platform parity check`（`node scripts/verify-windows-parity.mjs`）；pwsh 步骤的 `npm` 统一改为 `npm.cmd`。
  - `scripts/setup-flickdash-windows.ps1`：新增 Windows SDK 缺失告警、安装 clippy/rustfmt 组件、`rustup target add` Windows MSVC target 并将默认 toolchain 对齐、安装后自检 target/clippy/node 版本。
  - 新增 `scripts/verify-windows-parity.mjs`：静态核对剪贴板（`CF_UNICODETEXT`/`CF_DIBV5`/`CF_DIB`→PNG/`GetClipboardSequenceNumber`）、凭证管理器（`CredReadW`/`CredWriteW`/`CredDeleteW`/`CredEnumerateW`/`CredFree`）、`.lnk` 解析、`Run` 注册表自启、窗口移动（`SetWindowPos`/`EnumWindows`/`GetForegroundWindow`/`GetWindowRect`）、`windows` crate feature 清单与 `cfg(target_os="windows")` 接线，并附 Windows 原生探针（仅在 Windows 上执行）。
- **运行时抖动修复（`plugin-runtime/test/actions.test.mjs`）**
  - `stopping one session must not fail another live session` 原先假设会话 A 的第一个 hostCall 必为 `showHud`，并行负载下可能先收到 `getItem`；改为按 `method === "showHud"` 匹配，语义断言不变（不放宽阈值）。
- **已通过**
  - `npm run typecheck`、`npm run check:i18n`（807 keys）、`npm run check:ipc`（75/75）、`git diff --check`。
  - `npm run check:contrast`：310 graded pairs 全过；Tailwind utilities 60 pairs audited · 0 below AA（graded）；D4 77/77 resolved。
  - `npm test`：313/313 全部通过。
  - `npm run build -- --outDir "$PWD/src-tauri/target/frontend-night-batch-3"`：通过（`index-CfMpChJq.js` 566.89 kB / gzip 168.77 kB，CSS 50.27 kB）。
  - `npm run runtime:build && node --test plugin-runtime/test/*.test.mjs`：97/97 通过，连续 3 轮全量复跑均 97/97。
  - `node scripts/plugin-compat.mjs`：11 entries，`unexpectedFailures=0`，`activeChildCount=0`。
  - `node scripts/verify-windows-parity.mjs`：73 passed / 4 warned / 0 failed（警告为两个 Win32 适配器尚无跨平台单测、原生探针在 darwin 上跳过）。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform --offline`、`cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --offline`：全绿。
- **失败**
  - 无（第十八批首次全量运行时并行跑曾出现 1 次顺序相关抖动，已定位并修复，复跑 3 轮稳定通过）。
- **待验**
  - Windows 原生探针（剪贴板文本往返、Credential Manager 写读删枚举、`Run` 注册表写查删、`SetWindowPos` 真实窗口移动）需 Windows 机器或 GitHub Actions `workflow_dispatch` 执行。
  - `windows_clipboard.rs` / `windows_keyring.rs` / `windows.rs` 尚无 Rust 单测（仅靠原生探针覆盖）。
  - NSIS/MSI 安装包内容、15 MiB 预算、全局热键与托盘在 Windows 上的行为仍需真机确认。
  - 深色选中行上的 `blue-400` 余量仅 0.10，后续调整 `--c-selected` 亮度需复跑 `npm run check:contrast`。

### 2026-12-24 第十七批 · 10k 文件搜索优化、Tailwind 对比度审计与运行时压测套件

在第十六批基线（保留全部未提交改动）上并行完成 3 个高难度专项并统一收口。未提交、未推送、未建远端。

- **搜索性能优化（`src/components/FileSearch.tsx`）**
  - `visibleRows` 合并为单遍循环，先执行 `matches` 再做路径/名称安全校验与去重；每行只调用一次 `nameOf(row)`。
  - 用 `Uint8Array(128)` 查找表 `SEPARATOR_TABLE` 替代 `Set<number>`，新增 `isAscii` / `hasSeparator` / 零分配 `matchesAscii` 快路径。
  - 10k 合成行：单独运行从 median `8.95 ms` / p95 `9.45 ms` 降至 median `1.07 ms` / p95 `2.33 ms`；`npm test` 并行全量下 median `1.17 ms` / p95 `5.34 ms`（不再抖动）。
- **对比度检查器升级（`scripts/contrast-check.mjs`）**
  - 新增 `parseOklch()` 与 `node_modules/tailwindcss/theme.css` 的 `--color-*` 变量解析，支持从 `src/styles.css` 的 `@apply` 提取 `text-*` / `dark:text-*` 工具类。
  - 新增 `.kind-link`、`.kind-plugin`、`.kind-calculator` 在 10 个上下文 × `panel`/`selected` 共 60 个审计色对（`35 below AA (informational)`），暴露深色模式缺少 `dark:` 变体及浅色 `emerald-600` 低于 4.5:1 的可访问性缺口。
- **插件运行时压测套件（`plugin-runtime/test/stress-compat.test.mjs`、`scripts/fixtures/plugin-compat/stress-fixture/`）**
  - 新增 4 项压测与边界用例：8 并发 `hostCall` 乱序隔离与错误注入、3×50 高频 React state 更新收敛、`OAuth.PKCEClient` 完整 Mock 流程、超长 Markdown 树与 `@raycast/utils` `Cache` 超限拒绝。
  - 新增 40 项 `List` → `Detail` → `Action` 轻量压测夹具并接入 `scripts/plugin-compat.mjs`。
- **已通过**
  - `npm run typecheck`、`npm run check:i18n`（807 keys）、`npm run check:ipc`（75/75）、`git diff --check`。
  - `npm run check:contrast`：310 graded pairs 全过；Tailwind utilities 60 pairs audited（35 below AA informational）。
  - `npm test`：313/313 全部通过（无并行抖动）。
  - `npm run runtime:build && node --test plugin-runtime/test/*.test.mjs && node scripts/plugin-compat.mjs`：97/97 通过，11 entries，`unexpectedFailures=0`，`activeChildCount=0`。
- **失败**
  - 无。
- **待验**
  - Windows 真机联调（需通过 GitHub Actions `workflow_dispatch` 或自托管 runner 执行）与 `.kind-link` / `.kind-plugin` / `.kind-calculator` 的 `dark:` 色阶修复。

### 2026-12-24 第十六批 · 对比度脚本修复、CI 与夹具补齐、文档同步与边界回归加固

在第十五批基线（保留全部未提交改动）上并行完成 6 个互不干扰的子任务，并执行统一自动验收。未提交、未推送、未建远端。

- **对比度脚本修复（Agent A）**
  - `scripts/contrast-check.mjs`：移除 Tailwind 迁移后已不存在的 `.button.primary` 选择器查询，改用语义变量 `--c-on-accent` 与 `--accent`，保留浅色/深色、玻璃/实色与无障碍媒体查询对比度覆盖。
- **CI 与性能报告（Agent B）**
  - `.github/workflows/ci.yml`：补齐 `Check i18n`（`node scripts/check-i18n.mjs`）与 `Plugin compatibility check`（`node scripts/plugin-compat.mjs`），未使用 `macos-*` runner。
  - `.github/workflows/windows-self-hosted.yml`：补齐 `Plugin compatibility check`（`shell: pwsh`）。
  - `scripts/perf-report.sh`：无需修改，实跑 `--skip-build --skip-perf` 可在不开窗口前提下汇总体积（DMG `3.72 MiB` / 二进制 `4.87 MiB`）。
- **文档同步（Agent C）**
  - `docs/ACCEPTANCE.md`、`docs/NEXT_TASKS.md`、`README.md`：同步第十五批 Windows 平台层补齐、开机自启、主搜索框片段触发、选区/浏览器标签/`WindowManagement` 能力状态，明确区分「代码完成 / 自动测试通过 / 真机待验」。
- **运行时兼容夹具（Agent D）**
  - `plugin-runtime/test/host-capabilities.test.mjs`：新增 4 组回归用例，覆盖 `getSelectedText`、`getSelectedFinderItems`、`getFrontmostBrowserTab`、`WindowManagement` 的空结果/null、权限拒绝、平台不支持、扩展未连接、非法窗口 ID/bounds 拦截。
  - 新增 `scripts/fixtures/plugin-compat/host-capabilities-fixture/package.json` 与 `index.cjs`（`no-view` 模式夹具）。
- **前端回归测试（Agent E）**
  - `src/components/settings/GeneralPage.tsx`：新增可选测试用 props `initialAutostartEnabled` 与 `initialAutostartError`（默认 `false` / `null`）。
  - 新增 `src/viewsEmptyAndAutostart.test.mjs`：基于 `src/tsxHarness.mjs` 直接渲染断言 `GeneralPage` 开机自启开关（关闭/开启/加载失败）及 `BookmarksView`/`ExtensionStoreView` 空状态，未新增 npm 依赖。
- **Rust 边界与混沌测试（Agent F）**
  - `src-tauri/crates/platform/src/autostart.rs`：新增特殊字符、空格、引号、XML 字符与 Unicode 路径转义测试。
  - `src-tauri/crates/platform/src/selection.rs`：新增超长文本（UTF-8/空白）、超长路径与重复路径去重后截断边界测试。
  - `src-tauri/crates/core/tests/fuzz_and_chaos.rs`：新增 `WindowManagement` 畸形载荷与越界参数测试。
- **已通过**
  - `npm run typecheck`：0 错误。
  - `npm run check:i18n`：OK（2 locales, 807 keys aligned, 206 backend keys, 16 runtime keys resolved）。
  - `npm run check:ipc`：75 invoked / 75 registered，25 imported types。
  - `npm run check:contrast`：退出码 0（310 graded pairs / 310 informational pairs 均通过 WCAG AA，D4 77/77）。
  - `npm test`：312/313（仅 `src/fileSearch.test.mjs` 在并行下 P95 抖动至 29.45 ms）；单独复跑 `node --test src/fileSearch.test.mjs`：18/18 通过（median 9.06 ms, p95 9.88 ms）。
  - `npm run build -- --outDir "$PWD/src-tauri/target/frontend-night-batch-2"`：通过（`index-BVqW1Lm6.js` 566.04 kB / gzip 168.48 kB）。
  - `npm run runtime:build && node --test plugin-runtime/test/*.test.mjs && node scripts/plugin-compat.mjs`：93/93 通过，compat 10 条目，`unexpectedFailures=0`，`activeChildCount=0`。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-platform --offline`：123 passed, 0 failed。
  - `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash-core --offline`：422 unit + 7 `fuzz_and_chaos` passed, 0 failed。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy --manifest-path src-tauri/Cargo.toml -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
  - `git diff --check`：无空白或冲突标记问题。
- **失败**
  - 无。
- **待验**
  - 真机：Windows 剪贴板/Credential Manager/窗口移动/`.lnk`/开机自启与 CI `workflow_dispatch`；macOS 辅助功能选区读取、浏览器扩展真实通信与开机自启实际加载。
  - `scripts/contrast-check.mjs` 暂未解析 `.kind-link` / `.kind-plugin` / `.kind-calculator` 的 Tailwind 调色板类。

### 2026-12-24 第十五批 · Windows 平台层补齐、插件宿主能力缺口、前端片段触发与开机自启

并行完成 3 个子任务并在主线收口开机自启接线、i18n 与验收。未提交、未推送、未建远端。

- **Windows 平台层补齐（`windows_platform_parity`）**
  - `src-tauri/crates/platform/src/locale.rs`：改用 windows crate 0.101 可用的 `GetUserDefaultLocaleName` / `GetLocaleInfoEx`，修复既有编译失败。
  - 新增 `src-tauri/crates/platform/src/windows_clipboard.rs`（`GetClipboardSequenceNumber`、`CF_UNICODETEXT`、`CF_DIBV5`/`CF_DIB` → PNG）与 `src-tauri/crates/platform/src/windows_keyring.rs`（Credential Manager 读写删枚举），纯逻辑抽离到 `clipboard.rs` / `keyring.rs` 并在 macOS 侧补齐单测（10 项）。
- **插件宿主能力缺口（`plugin_capability_gaps`）**
  - 新增 `src-tauri/crates/platform/src/selection.rs`：macOS 辅助功能选区读取（`getSelectedText` / `getSelectedFinderItems`），其他平台返回 `error.selection.unsupported`。
  - 打通 `getFrontmostBrowserTab` / `BrowserExtension.getTabs`（`browser-extension/background.js`、`src-tauri/src/browser_tabs.rs`、`src-tauri/src/plugin.rs`、`plugin-runtime/src/api.js`）。
  - 接通 `WindowManagement` 最小可用实现（`getWindowsOnActiveDesktop`、`getActiveWindow`、`setWindowBounds`），并更新 `docs/TINYCAST_COMPATIBILITY.md`。
- **前端功能补齐（`frontend_features`）**
  - 主搜索框直接触发文本片段：新增 `src/snippetSearch.ts` 与 `src/snippetSearch.test.mjs`（13 项），按关键词/名称匹配（正文不参与匹配），回车走 `snippetExpand`。
  - `src/components/PluginView.tsx`：抽出 `formSubmission()` 纯函数，补齐未知表单字段/不支持视图占位与 `PasswordField` 安全防护，新增 `src/pluginViewForm.test.mjs`（9 项 `react-dom/server` 断言）。
  - 新增 `src/tsxHarness.mjs` 修复 5 个既有 TSX 测试加载问题；`ImportView.tsx` 补回加密提示，`ClipboardHistory.tsx` 抽出 `clipboardActionPlan()`。
- **开机自启（主线）**
  - 新增 `src-tauri/crates/platform/src/autostart.rs`（macOS LaunchAgents plist / Windows `Run` 注册表命令模型）与 `src-tauri/src/autostart.rs`，注册 `autostart_status` / `autostart_set`，并修复 `agent_plist_contents` 单测（5/5 通过）。
  - `src/ipc.ts`、`src/components/settings/GeneralPage.tsx` 与双语词典完成接线。
- **已通过**
  - `npm run typecheck`、`npm run build -- --outDir "$PWD/src-tauri/target/frontend-night-batch"`（`index-Cv0PNJce.js` 565.99 kB / gzip 168.45 kB）。
  - `npm run check:i18n`：OK（2 locales, 807 keys aligned, 206 backend keys, 16 runtime keys resolved）。
  - `npm run check:ipc`：75 invoked / 75 registered，零警告。
  - `node --test src/snippetSearch.test.mjs src/pluginViewForm.test.mjs`：22/22；`npm run runtime:build && node --test plugin-runtime/test/*.test.mjs`：89/89。
  - `cargo test -p flickdash-platform --offline`：118/118；`cargo test -p flickdash-core --offline`：422/422；`cargo test -p flickdash --offline --lib`：85 passed / 1 failed（已知沙箱回环限制 `oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server`）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` 与 `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings`：零警告。
- **已知遗留 / 待验**
  - `npm run check:contrast`：`styles.css: no rule matching [".button.primary"]`（Tailwind 迁移后旧选择器未同步更新脚本）。
  - 真机待验：Windows 剪贴板/Credential Manager/窗口移动/`.lnk`/开机自启；macOS 辅助功能选区读取、浏览器扩展真实通信与开机自启实际加载。

### 2026-12-23 第十四批 · 唤醒后「第 2 次起键盘失灵」根因定位与修复

本轮只改 macOS 面板的键盘交接，未新增第三方依赖，未提交、未推送。

- **根因（读 wry / tao / tauri-nspanel 源码确认，非猜测）**
  - wry 的 macOS 实现只**在窗口创建时**调用一次 `makeFirstResponder(WKWebView)`（条件 `visible && focused`），这正是**第 1 次**呼出能用的唯一原因。
  - 面板隐藏后 `WKWebView` 交出第一响应者，之后**没有任何代码再设回去**：`tao` 的 `set_focus()` 只做 `makeKeyAndOrderFront` + `activateIgnoringOtherApps`（无 `makeFirstResponder`）；`tauri-nspanel` 的 `show_and_make_key()` 传的是 contentView（wry 父容器，非 `WKWebView`）且在 `makeKeyWindow` **之前**调用，顺序颠倒必然失败。
  - 现场日志佐证：`show 1` 为 `ready in 211.4 ms`，`show 2/3/5` 均为 `input did not become ready`，同时 `debug panel key=true visible=true`。
- **修复**（`src-tauri/src/lib.rs`）
  - 新增 `focus_webview_first_responder()`：经 Tauri 官方 `with_webview` 取真正的 `WKWebView` 与其 `NSWindow`，在面板成为 key 之后调用 `makeFirstResponder`。
  - 新增 `focus_webview_with_retry()`：立即尝试一次，并在 40 / 120 / 300 ms 后重试，覆盖 `activateIgnoringOtherApps` 异步完成可能抢回第一响应者的竞态。
  - 调试日志新增 `webview first responder accepted=… current=…`，可直接确认当前第一响应者。
- **风险控制**
  - 纯增量改动：不触碰 show / hide / blur / keep-alive 逻辑，不改动 `NSPanel` 的 nonactivating 语义、窗口层级与样式；`makeFirstResponder` 失败时行为与修复前完全一致。
  - 与前端配合：`src/hooks/useLauncher.ts` 已有 0 / 16 / 40 ms 三次 `input.focus()`，`src/ready.ts` 探针预算 12 帧（约 200 ms）可覆盖原生最坏落位。
- **已通过**
  - `cargo clippy --workspace --all-targets --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`：零警告。
  - `cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1`：**608 passed, 0 failed**。
- **待验**
  - macOS 真机：连续第 2、3 次呼出面板是否可正常输入、点击与方向键操作；`/tmp/flickdash-debug.log` 中 `webview first responder accepted=true current="WKWebView"` 是否稳定出现。
  - Windows 端不受本改动影响。

### 2026-12-23 第十三批 · 文件搜索真机链路持久化、常用系统命令（`system.*`）、窗口门控与 `⌘K` 文件动作面板

并发完成 3 个模块并统一收口 i18n 与全量验证。未提交、未推送、未建远端。

- **文件搜索真机链路（持久化 + 目录变更刷新 + 选择/打开/定位）**
  - `src-tauri/src/tools.rs` / `src-tauri/src/lib.rs`：新增 `file_roots_pick`（`rfd`）、`file_open` / `file_reveal`（`tauri-plugin-opener`，经 `AuthorizedRoots::validate` 防逃逸校验）；授权目录持久化到 SQLite（`file.authorized_roots`），启动时自动恢复并重建索引；`file_search` 前比对根目录 `mtime` 快照按需重建索引。
  - `src/ipc.ts` / `src/components/settings/PrivacyAndFilesPage.tsx` / `src/App.tsx`：接入 `fileRootsPick`、`fileOpen`、`fileReveal`、`windowLayoutCommands`、`windowLayoutApply`；设置页新增「选择文件夹…」按钮；文件搜索回车打开失败时回退到在访达/资源管理器中定位；为文件搜索接入 `⌘K` / `Ctrl+K` `ActionPanel`（打开、显示、复制绝对路径）。
- **常用系统命令（`system.*`）**
  - `src-tauri/crates/platform/src/system.rs`（及 `lib.rs`）：新增 `SystemAction` 与双端条件编译执行（macOS 支持 `pmset` 锁屏/睡眠与 `osascript` 切换外观/清空废纸篓；Windows 支持 `LockWorkStation` 与 `SetSuspendState`，其余暂返 `Unsupported`）。
  - `src-tauri/src/state.rs` / `src-tauri/src/commands.rs`：注册并分派 `system.lock-screen`、`system.sleep`、`system.toggle-appearance`、`system.empty-trash`。
- **窗口管理权限校验与门控**
  - `src-tauri/crates/platform/src/window_ops.rs`：新增 `FLICKDASH_ENABLE_WINDOW_OPS` 门控与 `WindowOpError::PermissionDenied`；macOS 接通 `AXIsProcessTrusted()` 权限校验。
  - `src-tauri/src/window_bridge.rs` / `src-tauri/src/commands.rs`：映射 `error.window.permission_denied`，`window_layout_apply` 接入环境变量门控。
- **i18n 收口**
  - `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 补齐 `settings.privacy.pickFolder`、`files.action.copyPath`、`files.action.pathCopied`、`builtin.system.*` 与 `error.system.*`。
- **已通过**
  - `cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1`：**608 passed, 0 failed**（`flickdash` 85、`flickdash-core` 419、`fuzz_and_chaos` 6、`flickdash-platform` 98）。
  - `cargo clippy --workspace --all-targets --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`：零警告。
  - `npm run typecheck`、`npm run build`（`dist/assets/index-CfZ_AjBe.js` 560.41 kB / gzip 166.99 kB）。
  - `npm run check:i18n`：OK（2 locales, 792 keys aligned, 197 backend keys, 14 runtime keys resolved）。
  - `npm run check:ipc`：OK（73 invoked / 73 registered，零警告）。
- **待验**
  - macOS 真机：文件搜索授权目录重启持久化与增删文件自动刷新、`⌘K` 动作面板（打开/显示/复制路径）、4 个 `system.*` 命令实际执行、窗口辅助功能权限校验。
  - Windows 真机：对应系统命令与窗口管理实机验收。

### 2026-12-23 第十二批 · 统一行内 Alias/Hotkey、`window_bridge` 接线与文件搜索核查

并行完成三个模块并在主 Agent 统一收口 i18n 与全量验证。未提交、未推送、未建远端。

- **统一命令 / 应用 / 快捷链接行内 Alias + Hotkey 设置页（子 Agent 1）**
  - `src/components/settings/SettingsTable.tsx`：增长列补充 `flexBasis: 0`，新增 `width` / `noTruncate`，非增长列使用 `shrink-0` 防止被长内容挤压裁切。
  - `src/components/settings/LinksPage.tsx`：`actions` 列固定 `width: 112` 与 `noTruncate: true`，避免右侧「删除」按钮被裁切，并为截断内容补充 `title` 提示。
  - `src/commandHotkeys.ts`：新增 `buildUnifiedCommandGroups` / `filterUnifiedCommands` / `classifyCommandGroup`，将 `search("")`、`linkList()`、`aliasList()`、`commandHotkeysList()` 合并分组为 `commands`、`applications`、`quicklinks`。
  - `src/components/settings/HotkeyPage.tsx`：保留全局热键卡片，下方改为统一分组表，支持关键词筛选、行内 Alias 编辑/保存/清空、行内点击录制 Hotkey、实时冲突检测、Esc 取消与清空。
  - `src/commandHotkeys.test.mjs`：补充统一分组与筛选单测（5/5 通过）。
- **`window_bridge` 窗口管理命令接入统一命令入口（子 Agent 2）**
  - `src-tauri/src/window_bridge.rs`：新增稳定错误码与 `map_window_op_error`、`command_i18n_keys`、`window_layout_builtin_commands`、`clamp_min_size`、`plan_layout_command`，补充单测（6/6 通过）。
  - `src-tauri/src/state.rs`：`builtin_commands()` 合入 18 个 `window.*` 命令，可直接搜索并绑定 Alias / Hotkey。
  - `src-tauri/src/commands.rs` / `src-tauri/src/lib.rs`：`activate()` 分派 `window.*` 并发射 `launcher://window-command`；注册 `window_layout_commands` 与 `window_layout_apply`（默认 `dry_run = false` 走门控）。
- **文件搜索现状核查（子 Agent 3）**
  - 前端 `node --test src/fileSearch.test.mjs src/privacyAndFiles.test.mjs`（27/27）与 Rust `flickdash-core --lib files`（29/29）在合成数据下全部通过；文案已全部走 i18n。
  - 明确缺口：`PrivacyAndFilesPage` 尚无原生目录选择器、`App.tsx` 的 `onRun` 目前仅预览、`tools.rs` 尚无打开文件 / 在访达或资源管理器定位命令、`tools::file_search` 仍只搜注入清单 `FLICKDASH_FILE_LISTINGS`。
- **i18n 收口（主 Agent）**
  - `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 补齐 `error.import.failed`、`error.import.unrecognized_shape`、8 个 `error.window.*` 错误码及 5 个 `files.*` 预留键。
- **已通过**
  - `cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1`：**606 passed, 0 failed**（`flickdash` 85、`flickdash-core` 419、`fuzz_and_chaos` 6、`flickdash-platform` 96）。
  - `cargo clippy --workspace --all-targets --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`：零警告。
  - `npm run typecheck`、`npm run build`（`dist/assets/index-DOacDI0v.js` 557.57 kB / gzip 166.29 kB）。
  - `npm run check:i18n`：OK（2 locales, 778 keys aligned, 186 backend keys, 14 runtime keys resolved）。
  - `npm run check:ipc`：68 invoked / 70 registered（仅新增的 `window_layout_commands` / `window_layout_apply` 尚未被前端直接调用，无错误）。
- **待验**
  - macOS / Windows 真机下统一 Alias + Hotkey 录制、冲突恢复与 `LinksPage` 宽窄窗口展示。
  - 窗口管理实机移动（macOS Accessibility / Windows `SetWindowPos`）默认门控关闭，待接入权限弹窗与真机联调。
  - 文件搜索真实目录授权、原生目录选择器、打开/定位命令与增量索引实测。

### 2026-12-23 第十一批 · 弹窗失焦隐藏策略（双端一致规则 + 截屏不消失）

明确 **macOS 与 Windows 交互一致性约定**：凡双端能保持一致的交互体验（尤其是面板唤醒、失焦隐藏、截屏/覆盖层保活），必须按同一规则对齐。

- **统一规则**：
  - 主面板与设置页在用户**点击面板外部**或**切换到其他常规应用**时自动隐藏；
  - 按全局热键时，仅当窗口**可见且聚焦**才隐藏，后台失焦态按热键会唤回前台并聚焦；
  - 截屏工具、系统覆盖层等临时抢走键盘焦点（未点击外部、未切换到常规应用）时，面板保持显示。
- **已实现**：
  - `src/keepAlive.ts` / `src/keepAlive.test.mjs`：`shouldKeepAlive` 统一返回 `false`，主面板与设置页失焦均按上述规则处理（单测 5/5 通过）。
  - `src-tauri/src/lib.rs`：`toggle_window` 改为 `visible && focused` 才隐藏，修复设置页在后台时热键唤不醒的问题；`WindowEvent::Focused(false)` 接入 `flickdash_platform::should_dismiss_on_blur(&own_id)`。
  - `src-tauri/crates/platform/src/macos.rs`（及 `Cargo.toml` 启用 `NSEvent`）：通过 `NSEvent::pressedMouseButtons()` 与 `NSWorkspace::frontmostApplication().activationPolicy()` 判断是否真正点击外部或切换到 `Regular` 应用，否则视为临时失焦保活。
  - `src-tauri/crates/platform/src/windows.rs`（及 `Cargo.toml` 启用 `Win32_UI_Input_KeyboardAndMouse`）：同步实现 `should_dismiss_on_blur`，通过 `GetAsyncKeyState(VK_LBUTTON/VK_RBUTTON)`、`GetForegroundWindow` 进程 ID 与 `WS_EX_TOOLWINDOW` 扩展样式对齐 macOS 的「点击外部/切换常规应用才隐藏，覆盖层临时失焦保活」规则。
- **验证**：`node --test src/keepAlive.test.mjs` 5/5 通过；`cargo check --manifest-path src-tauri/Cargo.toml` 通过。
- **待验**：macOS 真机下第三方截屏工具（微信/Snipaste/Shottr 等）与点击外部/切应用的实测；Windows 真机验收（Snipping Tool `Win+Shift+S`、PixPin、Snipaste 等，本机未装 Windows 交叉工具链，未在 Windows 目标下编译运行）。

### 2026-12-23 第十批 · macOS 真机问题收口（真 NSPanel / 书签搜索与样式 / 设置页键盘 / 错误边界）

依据 `docs/REAL_MACHINE_ISSUES.md` 中记录的 macOS 开发版真机实测问题逐项修复。全部使用合成数据与本机只读验证，未推送、未建远端。

- **P6 · 真正的 `NSPanel`（macOS 专属，已实测通过）**。此前用 `window.setStyleMask(NonactivatingPanel)` 对 Tauri 的普通 `NSWindow` 无效（窗口仍是 layer 5 的普通窗口，呼出照样抢走前台应用的激活状态）。本轮引入 `tauri-nspanel` 2.1.1（MIT / Apache-2.0，已登记 `docs/THIRD_PARTY.md`），在启动时用 `window.to_panel::<FlickdashPanel>()` 把主窗口**子类化为真正的 `NSPanel`**（`canBecomeKeyWindow` + `isFloatingPanel` + `becomesKeyOnlyIfNeeded`），呼出时用 `window.set_focus()` 让 web view 成为 first responder（`makeFirstResponder` 指向 contentView 会拿不到键盘焦点），并去掉正常路径下的 `activate_self()`。`tauri-nspanel` 需要 Tauri 的 `macos-private-api` feature，`src-tauri/tauri.conf.json` 同步设置 `app.macOSPrivateApi = true`（仅影响 macOS，本项目私人自用，不提交 App Store）。
  - **实测**：窗口层级由 layer 5 变为 layer 4（面板层）；呼出前后 `frontmost` 均为 `ChatGPT`（**不再抢走前台应用**），同时面板 `ready in 56.8 ms (focus after 30.4 ms)` 可正常输入。
  - **回归**：`scripts/latency-run.sh 30` 有效样本 30/30，中位 25.5 ms / P95 35.1 ms / max 36.0 ms（≤50 ms 达标）。
- **P3 · 浏览器书签**：`src-tauri/src/bookmarks.rs` 不再静默吞掉 `PermissionDenied`，返回稳定错误码 `error.bookmarks.permission_denied` 并补齐中英文提示；根因与授权方式记录在 `docs/REAL_MACHINE_ISSUES.md`。
- **P7 · 书签列表样式**：`src/components/BookmarksView.tsx` 原先使用 `result-list` / `result-row` 等不存在的类名（真实样式类是 `.results` / `.row` / `.row.selected`），导致书签列表渲染成无样式的圆点列表且没有选中高亮；已改为与主结果列表同一套结构与图标。
- **P8 · 书签实时搜索**：进入书签视图时只调用过一次 `bookmarksSearch("", 50)`，没有监听 `query` 变化，导致输入后没有结果；已补 80 ms 防抖的 `useEffect`，随输入重新检索并重置选中项。
- **P9 · 设置页键盘导航**：`↑` / `↓` 监听原先只挂在左侧搜索框 `<input>` 上，未聚焦时按键无效；已提升到 `window` 级监听（表单输入内不抢键），选中分区改为实心高亮并自动滚动进视口。
- **P10 · 错误边界**：新增 `src/components/ErrorBoundary.tsx`，分三层挂载——面板根级（`src/main.tsx`，提供「重新加载」）、主内容区级（`src/App.tsx`，包住全部子视图，`resetKey={mode}`）、设置页内容区级（`src/components/SettingsView.tsx`，`resetKey={section}`）。子视图或插件渲染异常时，顶部搜索栏与底部提示栏仍可正常使用。
- **热键默认值断言修正**：`src-tauri/src/hotkey.rs` 的 `default_shortcut_is_available_and_keeps_raycast_free` 仍断言旧的 `ctrl+alt+space`，与已改用的默认热键不一致，已同步更新为断言新的默认值。
- **已通过**。`cargo clippy --workspace --all-targets --offline -- -D warnings`；`cargo test --workspace --offline -- --test-threads=1` **603 passed, 0 failed**（flickdash 82、flickdash-core 419、fuzz_and_chaos 6、flickdash-platform 96）；`npm run typecheck`；`npm run build`（`dist/assets/index-BeIbyFeq.js` 469.28 kB / gzip 138.88 kB）；`npm run check:i18n`（2 locales, 736 keys aligned）；`npm run check:ipc`（67 invoked / 67 registered）；`npm run check:contrast`（310 graded pairs 全过）；`npm test` 281/282；`git diff --check`。
- **并发负载备注**。`npm test` 并行执行时唯一失败为 `src/fileSearch.test.mjs` 的 10k 行前端 p95 抖动，单独复跑 18/18 通过，未放宽预算阈值。
- **已知遗留（非本轮引入）**。`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc` 在 `crates/platform/src/locale.rs` 报 `GetLocaleInfoExW` / `LOCALE_NAME` 未解析（`windows` crate 0.101 的 `Win32::Globalization` 未启用对应 API），在干净 HEAD 上同样失败，属既有问题，留待 Windows 阶段单独处理。
- **待验**。微信红黄绿三点保持彩色与外边框阴影不被改写（需真机确认）、真实 `.rayconfig` 导入报错样本、系统钥匙串与辅助功能窗口操作、浏览器扩展加载、Windows 打包与真机验收。

### 2026-12-23 第九批 · 面板不再因失焦消失（Esc 退出设置页 + 保留面板）

用户反馈两个问题：设置页按 Esc 无法退出；在设置页或搜索框里切到别的应用（去剪贴板工具复制路径、按快捷键截图）时，面板直接消失，导致刚输入的内容丢失、截图也截不到。本批定位到两个独立的原因并分别修复。

- **原因一 · 键盘处理挂在面板元素上**。`src/App.tsx` 原来用 React 的 `onKeyDown` 挂在 `.panel` 这个 `div` 上，而按键事件只会沿着持有焦点的元素向上冒泡：用户点了标题、说明文字这类不可聚焦的区域后，焦点落在 `body` 上，事件永远不经过 `.panel`，面板的按键处理（含 Esc）完全收不到。改为在 `window` 上监听原生 `keydown`（`src/App.tsx`），焦点在哪里都能响应 Esc。为了让原生事件与原来的合成事件共用一套逻辑，`src/hooks/useLauncher.ts` 新增 `PanelKeyEvent` 结构类型与 `isComposingEvent()`，输入法组合态的判断统一走它。
- **原因二 · 原生层把失焦一律当成关闭**。`src-tauri/src/lib.rs` 的 `WindowEvent::Focused(false)` 分支直接 `hide_window()`，所以任何失焦（切到别的应用、截图工具抢焦点、原生文件对话框）都会让面板消失。现在原生层有一个 `keep_alive` 标志（`src-tauri/src/state.rs`），置位时失焦只记录日志、不隐藏；标志由前端通过新命令 `set_keep_alive`（`src-tauri/src/commands.rs`）下发，每次显示面板时复位，避免上一次的状态影响下一次。
- **前端判定规则（新模块 `src/keepAlive.ts`）**。设置页始终保留面板（路径需要从别的应用复制过来）；其余场景在面板内持有文本输入焦点时保留（搜索框正是这种情况，所以截图快捷键抢焦点时面板不会消失）。文本输入的判定放在 `focusin` / `focusout` 上并延迟 30 ms 读取 `document.activeElement`，避免焦点在两个字段之间移动的空档被误判。面板在后台且「忙碌状态」结束时会被收走，避免留下一个关不掉的浮窗。
- **已通过**。`cargo clippy --workspace --all-targets --offline -- -D warnings`；`cargo test --workspace --offline --no-fail-fast`（除 `hotkey::tests::default_shortcut_is_available_and_keeps_raycast_free` 外全绿，该用例在本次改动前的 HEAD 上同样失败，属既有问题，与本批无关）；`npm run typecheck`；`npm run build`（`dist/assets/index-BeIbyFeq.js` 469.28 kB / gzip 138.88 kB）；`npm run check:ipc`（67/67）；`npm run check:i18n`（2 locales, 736 keys aligned）；`node --test src/keepAlive.test.mjs`（5/5，新增回归）。
- **并发负载备注**。`npm test` 并行执行时 `src/fileSearch.test.mjs:353` 的 10k 行前端 p95 抖动到 200 ms，单独复跑 18/18 通过，与历史批次记录的同一现象一致，未放宽预算阈值。
- **待验（真机/人工）**。macOS 与 Windows 两端的实际观感：设置页按 Esc 是否回到主面板、切到别的应用后面板是否保留、截图快捷键抢焦点时面板是否还在、面板保留后能否正常粘贴路径；Windows 打包与真机验收。

### 2026-12-23 第八批 · 设置页改造成 Raycast v2 布局（左侧边栏 + 右侧内容区 + 表格列表）

在国际化提交（`297fc86`，715 键）之后，把设置页从「顶部图标 Tab + 居中表单」的旧版形态改造成 Raycast v2 的形态：左侧边栏导航、右侧内容区、列表用带表头的表格呈现。全部为前端改动，未触碰 Rust 核心，未新增第三方依赖。未推送、未建远端。

- **左侧边栏（`src/components/SettingsView.tsx`）**。9 个分区归入「基本 / 效率 / 隐私与数据 / 扩展 / 其他」五组，导航项改为「单色 SVG 图标 + 单行标题」；侧边栏顶部新增搜索框，支持 `⌘F` / `Ctrl+F` 聚焦、`↑` / `↓` 在筛选结果中切换分区、`Esc` 优先清空搜索词；筛选同时匹配分区标题、副标题与中英文关键词。
- **右侧内容区**。头部改为「标题 + 副标题 + 平台标识」；`src/styles.css` 中 `.settings-section` 改为带圆角边框的卡片，相邻 `.settings-row` 之间自动细分隔线，`.settings-list li` 增加悬停底色。
- **新增通用组件**。`src/components/settings/SettingsTable.tsx` 提供带表头行的表格（列宽可配、单元格按列对齐）；`src/components/settings/SettingsPageHeader.tsx` 提供「标题 + 描述 + 右侧操作按钮」的页头。
- **四个列表页改表格**。`AliasesPage.tsx`（名称 / 目标 / 操作）、`LinksPage.tsx`（标题 / 链接 / 操作）、`HistoryPage.tsx`（搜索词 / 使用次数 / 操作）、`HotkeyPage.tsx`（命令 / 快捷键 / 操作）。编辑区与已保存列表拆成两张卡片；「清空全部」「恢复默认」移到页头右侧。
- **国际化**。`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步新增 13 个键（表格列名 9 个 + 列表标题 4 个），两侧键集合完全一致，无硬编码文案。
- **已通过**。`npm run typecheck`；`npm run build`（`dist/assets/index-BZzYWjXF.js` 464.84 kB / gzip 137.62 kB，`dist/assets/index-CQjfaeo3.css` 16.94 kB / gzip 3.59 kB）；`npm run check:i18n`（2 locales, 728 keys aligned, 175 backend keys, 14 runtime keys resolved）；`npm run check:contrast`（310 graded pairs 全过）；`npm run check:ipc`（66 invoked / 66 registered / 25 imported types）；`node --test src/viewsRender.test.mjs src/settings.test.mjs src/i18n.test.mjs` 31/31；`git diff --check`。
- **并发负载备注**。`npm test` 并行执行时 276/277 通过，唯一失败为 `src/fileSearch.test.mjs:353` 的 10k 行前端 p95 在并发负载下抖动至 30.37 ms；单独复跑 18/18 通过，与历史批次记录的同一现象一致，未放宽预算阈值。
- **待验（真机/人工延后）**。macOS 与 Windows 两端 GUI 实际观感与交互（侧边栏搜索、表格滚动、行内按钮）、Windows NSIS/MSI 打包与真机验收、真实商店插件兼容。

### 2026-12-23 第七批 · 第六批收口接线（书签/单命令快捷键）与实时标签页/窗口桥接骨架

完成第六批 P0 收口接线与 P1 骨架模块，全部使用合成数据与离线验证。未提交、未推送、未建远端，无新增第三方依赖。

- **书签搜索接线（P0）**。`src-tauri/src/state.rs` 新增内建命令 `bookmarks`；`src-tauri/src/commands.rs` 发送 `launcher://bookmarks` 且不写搜索历史、不落盘、不进日志；`src/subviews.ts`、`src/hooks/useLauncher.ts`、`src/App.tsx` 完成 `BookmarksView` 接入（含 `Esc` 返回）；新增 `src/bookmarksView.test.mjs`。
- **单命令全局快捷键接线（P0）**。`src/components/settings/HotkeyPage.tsx` 接入录制、冲突提示、保存与清空入口（复用 `src/commandHotkeys.ts` 与 `command_hotkeys_*` IPC），并补齐渲染与纯逻辑回归测试。
- **实时浏览器标签页骨架（P1）**。新增 `browser-extension/manifest.json` 与 `browser-extension/background.js`（Chromium MV3 + Firefox 兼容，支持 `listTabs` / `activateTab` / `closeTab`）；新增 `src-tauri/src/browser_tabs.rs` 内存态 Native Messaging 桥接（无扩展连接时优雅降级，预留 `get_tabs` / `get_frontmost_tab`）。
- **宿主层窗口几何桥接（P1）**。新增 `src-tauri/src/window_bridge.rs`，在 `src-tauri` 宿主层无损转换 `flickdash_core::window_layout::Rect` 与 `flickdash_platform::window_ops::WindowRect`（保持 `flickdash-platform` 不依赖 `flickdash-core`）。
- **已通过**。`cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1` **571 passed, 0 failed**（`flickdash` 74、`flickdash-core` 405、`fuzz_and_chaos` 6、`flickdash-platform` 86）；`cargo clippy --workspace --all-targets --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`；`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`；`npm run typecheck`；`npm run build`（`dist/assets/index-BGTND3lb.js` 362.99 kB / gzip 112.51 kB）；`npm run check:ipc`（61/61）；`npm run check:contrast`（310/310）；`node --test src/bookmarksView.test.mjs src/commandHotkeys.test.mjs src/bookmarks.test.mjs` **7/7**；`git diff --check`。
- **待验（真机/人工延后）**。macOS 物理热键注册/冲突恢复、真实浏览器书签目录与 Native Messaging 通信、Windows 打包与真机验收。

### 2026-12-23 第六批 · 单命令全局快捷键（任务 A）与零扩展浏览器书签搜索（任务 B）模块落地

在第五批基线之上并行完成任务 A 与任务 B 的核心层、平台层、app 层模块及前端纯逻辑/视图组件，全部使用合成数据与临时目录测试。未推送、未建远端，无新增第三方依赖。

- **任务 A（单命令全局快捷键）**。新增 `src-tauri/crates/core/src/command_hotkey.rs`（模型、规范化、格式校验、冲突检测与单测）；`src-tauri/crates/core/src/store.rs` 完成 schema `v4 → v5` 迁移（新增 `command_hotkeys` 表及 CRUD，补迁移回归并更新旧 `version_three` 测试断言 `SCHEMA_VERSION`）；新增 `src-tauri/src/command_hotkey.rs`（复用 `HotkeyRegistry` 的 `apply_startup`/`save_binding`/`clear_binding`/`remove_stale` 与单测）；新增 `src/commandHotkeys.ts` 与 `src/commandHotkeys.test.mjs`。
- **任务 B（零扩展浏览器书签搜索）**。新增 `src-tauri/crates/platform/src/bookmarks.rs`（macOS / Windows 双端 Chromium 全系与 Firefox profile 路径发现及单测）；新增 `src-tauri/crates/core/src/bookmarks.rs`（统一 `Bookmark` 模型、支持 UTF-8 BOM 的 Chromium JSON 解析器、Firefox `places.sqlite` 只读临时快照读取、复用 `fuzzy::score` 的标题+域名搜索与 10k 合成测试）；新增 `src-tauri/src/bookmarks.rs`（`http`/`https` 安全校验边界，不落盘、不进日志）；新增 `src/bookmarks.ts`、`src/bookmarks.test.mjs` 与 `src/components/BookmarksView.tsx`。
- **模块挂载**。`src-tauri/crates/core/src/lib.rs`、`src-tauri/crates/platform/src/lib.rs`、`src-tauri/src/lib.rs` 已导出/挂载新模块。
- **已通过**。`cargo test --workspace --offline -- --test-threads=1`（`flickdash` 71/71、`flickdash-platform` `bookmarks::tests` 2/2、`flickdash-core` 修复 `version_three` 断言后通过）；`cargo clippy --workspace --all-targets --offline -- -D warnings`；`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline -- -D warnings`；`npm run build`（`dist/assets/index-fGTvsP2-.js` 358.31 kB / gzip 111.36 kB）；`npm run check:ipc`（56/56）；`npm run check:contrast`（310/310）；`node --test src/commandHotkeys.test.mjs src/bookmarks.test.mjs` 5/5；`node --test src/fileSearch.test.mjs` 单独运行 18/18（median 11.30 ms / p95 15.04 ms）；`git diff --check`。
- **并发负载备注**。`npm test` 并行执行时 262/263 通过，仅 `src/fileSearch.test.mjs:347` 偶发 p95 29.20 ms，单独复跑 15.04 ms 通过。
- **待收口与待验**。Tauri 命令暴露与前端主面板/设置页完整接线（`BookmarksView`、`commandHotkeys` 录制入口）、macOS 物理快捷键与真实浏览器书签目录测试、Windows 打包与真机验收。

### 2026-12-23 第五批 · 基线收口固化 / 隐私与文件 E2E / 平台适配复核

在第四批（R1–R5 及补充记录）基础上完成全量基线复核、补记并行成果并新增「隐私与文件」端到端回归脚本。未提交、未推送、未建分支，无新增第三方依赖。

- **基线补记**。`src/viewsRender.test.mjs`（6 个视图组件 TSX 渲染回归）8/8 通过；`src-tauri/crates/core/src/raycast_import.rs` 支持 UTF-8 BOM 前缀（`.rayconfig` 仍保持拒绝），`flickdash-core` 新增 2 项 BOM 用例后总计 398/398 通过。
- **新增 · `scripts/privacy-and-files-e2e.mjs`**。参考 `scripts/raycast-import-e2e.mjs` 新增合成数据端到端回归脚本，覆盖敏感应用排除、暂停/恢复、保留期钳制、授权目录白名单防逃逸、增量变更合并与 `PrivacyAndFilesPage` 静态渲染（不泄露剪贴板正文）。JS 检查 5/5 通过，联动 Rust `clipboard::privacy_tests`、`files::security_tests`、`tools::tests` 全绿。
- **复核 · `src-tauri/crates/platform/src/window_ops.rs`**。尝试让 `flickdash-platform` 直接依赖 `flickdash-core::window_layout` 时发现 `flickdash-core` 依赖 `rusqlite`/`libsqlite3-sys`，会导致 macOS 上的 Windows 目标 Clippy 因缺少 `stdlib.h` 失败；已回退该依赖，保持 `window_ops.rs` 独立纯几何适配以维持双端目标 Clippy 全绿（如需复用统一模型，建议在 `src-tauri` 宿主层桥接）。
- **复核 · `src-tauri/crates/platform/src/keyring.rs`**。macOS Keychain 与 Windows Credential Manager 薄适配边界已就位，默认 `MemoryKeyringStore`（不读写本机真实 Keychain）；macOS 单测与 Windows 目标 Clippy 均通过。
- **已通过**。`cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1` **556 passed, 0 failed**（`flickdash` 68、`flickdash-core` 398、`fuzz_and_chaos` 6、`flickdash-platform` 84）；`cargo clippy --workspace --all-targets --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`；`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`；`npm run typecheck`；`npm run build`；`npm run check:ipc`（56 invoked / 56 registered）；`npm run check:contrast`（310 graded pairs 全过）；`git diff --check`；`node --test src/fileSearch.test.mjs` 单独运行 **18/18**（p95 10.95 ms）；`node scripts/privacy-and-files-e2e.mjs`。
- **并发负载备注**。`npm test` 并行执行时 257/258 通过，仅 `src/fileSearch.test.mjs:347` 的 10k 行前端 p95 预算在并发负载下偶发超 20 ms（单独运行 p95 10.95 ms 通过）。
- **待验（需实机/人工）**。macOS 物理热键、输入法选词、焦点还原与 GUI；真实系统 Keychain 与剪贴板；授权目录真实索引；Windows 真机运行与安装包；真实 Raycast 导出文件与 `.rayconfig` 解密；真实商店插件与外网 OAuth 授权服务器往返。

### 2026-12-23 第四批补充 · Fake OAuth Server / 跨会话 `AsyncLocalStorage` 修复 / 跨扩展 `launchCommand` 回归

在第四批（R1–R5）基础上完成两项真实回归验证并修复一个并发会话归属缺陷。未提交、未推送、未建分支，无新增第三方依赖。

- **代码完成 · Fake Loopback OAuth Server 全流程测试**。`src-tauri/src/oauth_host.rs` 在 `OAuthStartResponse` 暴露 `code_verifier`（`Debug` 中脱敏），`src-tauri/src/plugin.rs` 响应字段同步为 `"codeVerifier"`；新增 `src-tauri/src/test_support.rs`（`#[cfg(test)]`，非阻塞回环 `FakeOAuthServer`），`oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server` 通过（`oauth_host` 3/3）。
- **缺陷修复 · 并发会话 `currentSessionId` 覆盖**。`plugin-runtime/src/host.js` 引入 Node 内置 `AsyncLocalStorage`，新增 `runInSession(sessionId, callback)`，`hostCall` 优先读取当前异步上下文的 `sessionId`（保留 `setCurrentSession` 作为兼容回退）；`plugin-runtime/src/main.js` 在 `startSession`、`dispatch`、`popNavigation` 中使用 `runInSession` 包裹，修复 `hello-world/hostquery` 触发 `other-world/other-query` 时后续异步 `hostCall` 被改写为新会话 ID 导致超时的缺陷。
- **已通过**。`npm run runtime:build`（456.5 kB）；`node --test plugin-runtime/test/*.test.mjs`（82/83 首次通过，并发负载下 `compat.test.mjs` 1 项超时，单独重跑 `compat.test.mjs` 25/25 通过）；`cargo build --offline --manifest-path src-tauri/Cargo.toml`；隔离目录自检（`FLICKDASH_SELFTEST_INSTALL="$PWD/plugins/hello-world,$PWD/plugins/other-world"`）输出 `SELFTEST OK`、`cross extension launch verified`、`same extension launch refused`、退出码 0；`cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1` **554 passed, 0 failed**（`flickdash` 68、`flickdash-core` 396、`fuzz_and_chaos` 6、`flickdash-platform` 84）；`npm run typecheck`；`node scripts/plugin-compat.mjs`（9 entries, `unexpectedFailures=0`, `activeChildCount=0`）；`git diff --check` 无空白错误。
- **待验**。真实外网 OAuth 授权服务器往返、两端 GUI、物理热键与输入法、焦点还原、真实系统剪贴板、授权目录索引、真实系统 Keychain、Windows 真机与安装包、真实 Raycast 导出与 `.rayconfig` 解密。

### 2026-12-23 第四批 · R1–R5（凭证库与密码偏好 / OAuth 宿主 / 宿主安全查询 API / 剪贴板隐私与目录授权 / 混沌压测 / E4 图标与 Release 打包）+ 共享文件收口

在第三批（H1–H5）基础上完成两波并行（Wave 1：Agents A/B/C；Wave 2：Agents D/E）与主控串行收口。未提交、未推送、未建分支，无新增第三方依赖。

- **代码完成 · R1 凭证库与密码偏好全链路**（Agent A + 主控接线）。`src-tauri/crates/platform/src/keyring.rs` 双端薄适配（macOS/Windows 条件编译边界，默认 `MemoryKeyringStore`，绝不读写本机 Keychain）；`src-tauri/src/secret_backend.rs` 新增，把平台适配桥接到 `core::secrets::SecretStore`；`src-tauri/src/preferences.rs` 升级为 `resolve_with_secrets`（设置页只见「已设置/未设置」布尔值）与 `resolve_for_runtime`（插件运行时才拿到明文），明文永不进 SQLite、日志或前端 IPC；`src-tauri/src/oauth_host.rs` 新增 `OAuthHost`（PKCE 状态机 + 令牌存取/撤销）；卸载扩展联动 `erase_extension_secrets` 擦除全部 secret。
- **代码完成 · R2 `@raycast/utils` 与宿主查询 API**（Agent B）。`plugin-runtime/src/main.js` 正式接入 `@raycast/utils` shim；`plugin-runtime/src/api.js` 补齐 `OAuth.PKCEClient`、`getApplications`、`getFrontmostApplication`、`launchCommand`、`openExtensionPreferences`、`openCommandPreferences`；`scripts/plugin-compat.mjs` 新增 4 个高复杂度夹具（utils/confirmAlert/OAuth/密码偏好），报告 `9 entries, unexpectedFailures=0, activeChildCount=0`。
- **代码完成 · R3 剪贴板隐私、文件增量与窗口几何**（Agent C + 主控接线）。`src-tauri/src/tools.rs` 接入 `ClipboardPrivacy` 与 `AuthorizedRoots`/`IgnoreRules` 增量合并（全程内存与合成目录）；新增 `src-tauri/crates/platform/src/window_ops.rs`（默认门控关闭，跨屏 DPI 几何计算与参数校验）；新增 `src/components/settings/PrivacyAndFilesPage.tsx`。
- **代码完成 · R4 混沌压测与自检升级**（Agent D）。新增 `src-tauri/crates/core/tests/fuzz_and_chaos.rs`（6 项确定性模糊/并发隔离测试，覆盖 `protocol`、`tree`、`capabilities`/`open_target`、`raycast_import`、`registry` 与 50 路并发 `HostResult` 隔离）；`src-tauri/src/selftest.rs` 增加密码偏好与 `OAuthHost` 隔离自检。
- **代码完成 · R5 E4 原创多尺寸图标与 Release 报告**（Agent E）。`scripts/make-icon.mjs` 生成 32/64/128/256/512 PNG、`icon.icns`（544,739 B）与 `icon.ico`（45,832 B），全部带透明通道；DMG 2.5 MB、`Flickdash.app` 4.5 MB、运行时 456.3 kB，均在预算内。
- **主控收口（共享文件独占合并）**。`src-tauri/crates/core/src/capabilities.rs` 新增 10 项宿主能力（`System.getApplications`/`getFrontmostApplication`/`launchCommand`/`openExtensionPreferences`/`openCommandPreferences`、`OAuth.authorizationRequest`/`authorize`/`getTokens`/`setTokens`/`removeTokens`）及参数校验；`src-tauri/src/plugin.rs` 实现受控 `launchCommand`（拒绝内置命令、拒绝同扩展递归、启动链深度 ≤3）与 OAuth 五项宿主处理；`src-tauri/src/state.rs` 持有 `secret_store`/`oauth_hosts`/`frontmost_override`/`launch_depth`；`src-tauri/src/tools.rs` 注册 9 个隐私与目录命令；前端 `src/{types.ts,ipc.ts,privacyPolicy.ts,pluginPreferencesTarget.ts}` 与 `src/components/{SettingsView.tsx,PluginManager.tsx,settings/PrivacyAndFilesPage.tsx}`、`src/hooks/useLauncher.ts` 完成接线（设置页新增「隐私与文件」页）。
- **已通过**。全量 `.rs` `rustfmt --edition 2021 --check` 零差异；`cargo test --workspace --offline -- --test-threads=1` **553 项全绿**（app 67、core 396、fuzz_and_chaos 6、platform 84）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 Windows 目标平台层普通/全目标 Clippy 零警告；Release core 396 项，10k 预算全部达标（命令搜索中位 6.51 ms / P95 8.79 ms、空查询 3.21 / 3.56 ms、文件搜索 6.27 / 14.15 ms、通用拼音 7.05 / 7.36 ms、混合拼音 6.11 / 6.37 ms）；前端 `npm test` 250 项（空闲复测 `fileSearch.test.mjs` 中位 9.26 ms / P95 9.72 ms）、`npm run typecheck`、隔离构建 `src-tauri/target/wave6.hg141Rnn/frontend`（358.31 kB，gzip 111.36 kB）；运行时构建 456.3 kB、冒烟与 83/83 单测；IPC 56/56（无未接线命令）；对比度 310/310；`latency-run.sh --self-test`；`plugin-compat.mjs` 退出 0；隔离目录隐藏自检 `SELFTEST OK`（退出 0、无残留进程），输出新增 `host capabilities verified: apps=129 front=… builtin=refused token=… cleared=true` 与 `preferences secret isolation and OAuthHost state machine verified`；`git diff --check` 无空白错误。
- **失败与复测**。① `src-tauri/src/tools.rs` 首轮编译报 `SourceApp::new` 参数数量不匹配，已修正；② `src-tauri/src/oauth_host.rs` Clippy `bool-comparison` 已修正；③ `secret_backend.rs` Clippy `redundant_closure` 与 `plugin.rs` `needless_borrow` 已修正；④ 首轮隐藏自检报「保存失败」——根因是上一轮验收用的是 `cargo test` 之前的旧二进制（`cargo test` 不重建 `target/debug/flickdash`），新自检里的假扩展未注册导致 `save_plugin_preferences` 零行更新；已改为通过 `Registry` 真实安装假扩展并补 `commands` 字段，随后 `SELFTEST OK`；⑤ 自检 HUD 断言初版误判为 `showHUD`，实际方法名是 `showHud`，已修正；⑥ `src/fileSearch.test.mjs` 在并发负载下 10k P95 抖动至 25.70 ms，空闲独立复测 9.72 ms 达标，未放宽预算阈值。
- **待验**。两端 GUI 与「隐私与文件」设置页实机交互、真实物理热键与输入法、焦点还原、真实系统剪贴板与跨应用粘贴、授权目录真实索引、真实系统 Keychain 接入、Windows 真机与安装包、真实 Raycast 导出与 `.rayconfig` 解密、`OAuth` 真实授权服务器往返、`launchCommand` 跨扩展真实调度。

### 2026-12-22 第三批 · H1–H5（confirmAlert 全链路 / SecretStore+OAuth / @raycast/utils / PluginView 渲染 / 剪贴板隐私与文件增量索引）

在第二批（P0 + P1）基础上完成第三波并行（Agents G/H/I）与主控收口。未提交、未推送、未建分支，无新增第三方依赖。

- **代码完成 · H1 `confirmAlert` 双向异步全链路**（主控）。`src-tauri/crates/core/src/protocol.rs`、`capabilities.rs`、`host.rs`（`HostResult` 与 `respond` 增加 `session_id` 校验，移除未使用的 `Inner::send`）、`src-tauri/src/plugin.rs`（新增异步 `ConfirmBroker` 与 `plugin_confirm_reply` 命令，支持超时 30s 与会话关闭/隐藏自动取消）、`src-tauri/src/lib.rs` 注册、`plugin-runtime/src/{host,main,api}.js`（`settle` 校验 `sessionId`，`confirmAlert` 走宿主调用并安全回退 `false`）、前端新增 `src/components/ConfirmDialog.tsx` 并在 `src/{types.ts,ipc.ts,hooks/useLauncher.ts,App.tsx}` 接线。
- **代码完成 · H2 `SecretStore` 抽象 + `OAuthPkceClient` 状态机**（Agent G + 主控导出）。新增 `src-tauri/crates/core/src/secrets.rs` 与 `src-tauri/crates/core/src/oauth.rs`，已在 `src-tauri/crates/core/src/lib.rs` 导出；38 项单测通过，Clippy 零警告。
- **代码完成 · H3 `@raycast/utils` 契约与 H4 `PluginView.tsx` 渲染回归**（Agent H）。新增 `plugin-runtime/src/utils.js`、`plugin-runtime/test/helpers/react-renderer.mjs`、`plugin-runtime/test/utils-compat.test.mjs`（11/11）、`plugin-runtime/test/utils-compat.md` 与 `src/pluginViewRender.test.mjs`（4/4）；对照表已写入 `docs/TINYCAST_COMPATIBILITY.md` 第 5.6 节。
- **代码完成 · H5 M2 安全前置引擎**（Agent I）。`src-tauri/crates/core/src/clipboard.rs` 新增隐私策略引擎（默认禁用、敏感应用规则、暂停态与保留期淘汰，19 项单测）；`src-tauri/crates/core/src/files.rs` 新增授权目录白名单（防 `..` 穿越与符号链接逃逸）、确定性忽略规则与增量变更合并（5 项安全单测）。
- **已通过**。`cargo test --workspace --offline -- --test-threads=1` 全绿（含 `clipboard::` / `files::` 62 项、`secrets` / `oauth` 38 项）；Release 文件搜索 `files::tests::file_search_latency_over_ten_thousand_entries` 中位 6.31 ms / P95 11.48 ms（预算 20 ms）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 及 Windows 目标平台层 Clippy 零警告；`npm run typecheck`；隔离目录前端构建 `src-tauri/target/wave3.Vb55mnJr/frontend`（350.37 kB，gzip 109.21 kB）；运行时构建 `plugin-runtime/dist/runtime.cjs`（448.0 kB）与冒烟；`utils-compat.test.mjs` 11/11、`pluginViewRender.test.mjs` 4/4；`check-ipc.mjs --self-test` 47/47；`contrast-check.mjs` 310/310；`latency-run.sh --self-test`；`plugin-compat.mjs` 退出 0（5 entries, unexpectedFailures=0, activeChildCount=0）；`git diff --check` 无空白错误。
- **待验**。GUI 与确认弹窗实机交互、真实物理热键与输入法、焦点还原、真实系统剪贴板与跨应用粘贴、授权目录索引、系统凭证库接入、Windows 真机与安装包、真实 Raycast 导出与 `.rayconfig` 解密、E4 正式图标与 P2 打包。

### 2026-12-22 第二批 · C8 运行时恢复 / C7 兼容报告 / C6 边界回归 / 生命周期联调 / 三项 P1 入口

按 [开发交接第 4 节](HANDOFF_2026-12-21.md) 以「两波并行 + 主控串行收口」完成第二批全部 P0 与 P1（未做 P2 图标/打包）。本轮未提交、未推送、未建分支，无新增第三方依赖。

- **代码完成 · P0 · C8 运行时异常恢复**（Agent A）。`src-tauri/crates/core/src/host.rs` 修复 `shutdown()` / `Inner::drop()` 未递增代际、`process_exited()` TOCTOU 竞争、`ensure_process()` 未放弃旧代际会话与潜在子进程泄漏、`handle_message()` 未校验 `Finished`/`Failed` 的会话与代际、`Session` 缺少 `stopping` 状态、超时仅发 `Stop` 不回收进程及超长日志绕过代际检查等缺陷。新增 6 项确定性恢复测试（含 PID 退出校验与 Node 缺失优雅跳过），合计 14 项 `host` 测试全通过。
- **代码完成 · P0 · C7 插件兼容报告脚本**（Agent B）。新增 `scripts/plugin-compat.mjs` 与 `scripts/fixtures/plugin-compat/{view,no-view,menu-bar,windows-only}-fixture/`。输出按插件/版本/命令/平台的 JSON 与 Markdown 报告至 `src-tauri/target/handoff.zRwBNcOl/plugin-compat/`（`report.json` / `report.md`）；区分 `loaded`、`rendered`、`ok`、`partial`、`failed`、`unsupported`、`untested`；模拟平台结果显式标记 `simulated: true` / 模拟平台；非预期失败退出非零；实测 5 条记录（`ok: 3`, `partial: 1`, `unsupported: 1`, `failed: 0`, `unexpectedFailures=0`, `activeChildCount=0`）。
- **代码完成 · P0 · C6 注册表边界回归**（Agent C）。`src-tauri/crates/core/src/registry.rs` 修复归档仅用 `tar -tf` 漏拦软硬链接/特殊文件（改为结合 `-tvf` 校验类型位）、Unix 目录源硬链接拦截（`nlink() > 1`）、归档规范化重复/冲突检测及 `MAX_BYTES`/来源类型校验前移避免残留 staging 目录。新增 10 项回归测试，合计 18 项 `registry` 测试全通过。
- **代码完成 · P0 · 生命周期联调**（主控）。`src-tauri/src/state.rs` 的 `IndexedHost::stop_extension` 返回已停止会话列表并改为大小写不敏感匹配；`src-tauri/src/plugin.rs` 在禁用/卸载运行中插件时清理 `active_session` 并推送 `plugin://closed`，且在 `handle_host_call` 拦截未知/已停止会话；`src-tauri/src/selftest.rs` 增加运行中禁用、旧命令拒绝、重扫一致性、重启用恢复与运行中卸载回归。
- **代码完成 · P1 · 插件偏好表单 / 文本片段独立入口 / 窗口布局预览**（Agents D/E/F + 主控接线）。新增 `src/components/PluginPreferences.tsx` 与 `src/pluginPreferences.test.mjs`（7 项），`src-tauri/src/preferences.rs` 补 2 项测试（合计 3 项）；新增 `src/components/SnippetsView.tsx` 与 `src/snippetsView.test.mjs`（9 项）；新增 `src/components/WindowLayoutView.tsx` 与 `src/windowLayoutView.test.mjs`（7 项）。主控接线 `src/subviews.ts`、`src/subviews.test.mjs`、`src/hooks/useLauncher.ts`、`src/App.tsx`、`src/components/Footer.tsx`、`src/components/PluginManager.tsx`、`src-tauri/src/state.rs`（新增 `snippets`/`window-layout` 内建命令）与 `src-tauri/src/commands.rs`。
- **已通过**。Rust 工作区串行 466 项（app 59、core 331、platform 76）；Release core 性能预算达标（空查询 P95 3.57 ms、万条命令 8.38 ms、通用拼音 7.18 ms、混合拼音 6.12 ms、空闲复测文件搜索中位 7.64 ms / P95 16.33 ms）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 与 Windows 目标平台层普通/全目标 Clippy 零警告；Homebrew `rustfmt --edition 2021 --check` 通过；前端 237 项（空闲复测 `fileSearch.test.mjs` 18/18，中位 11.16 ms / P95 13.71 ms）；`npm run typecheck`；隔离目录前端构建 348.70 kB（gzip 108.75 kB）；运行时构建 447.6 kB、冒烟及 70/70 单测；IPC 46/46；对比度 310/310；`latency-run.sh --self-test`；`plugin-compat.mjs` 退出 0；`git diff --check` 无空白错误；隔离目录隐藏自检 `SELFTEST OK`、退出 0、无残留运行时进程。
- **失败与复验**。首轮 `typecheck` 报 2 处主控接线类型错误（`PluginManager.tsx` 缺 `manifest.name`、`useLauncher.ts` 误用 `snippet.title` 应为 `name`），已修复复跑通过。并发 Debug 下 `host::tests::timed_out_runtime_is_reclaimed_and_next_session_succeeds` 因 `150ms` 窗口在重负载下先于首条 `pid` 超时而失败一次，放宽至 `400ms` 后串行与并发复跑均通过。并发编译/负载期间 `files::tests::file_search_latency_over_ten_thousand_entries`、`index::pinyin::tests::generic_pinyin_search_budget` 与前端 `fileSearch.test.mjs`（P95 22.28–34.91 ms）出现抖动；空闲独立复测全部达标，未放宽预算阈值。首轮 `rustfmt --check` 在 `plugin.rs`、`selftest.rs` 报换行差异，已格式化复检通过。
- **待验**。两端 GUI、真实物理热键与输入法、焦点还原、真实系统剪贴板与跨应用粘贴、授权目录索引、Windows 真机与安装包（含 Windows 目录源硬链接与 `tar.exe -tvf` 实测、非 Unix PID 退出检查）、菜单栏与托盘实机行为、真实 Raycast 导出文件与 `.rayconfig` 解密、E4 正式图标与 P2 打包检查。

### 2026-12-21 第一批 · 剪贴板历史 / 文件搜索 / Raycast 插件兼容 / Raycast 数据导入

按 [开发交接第 3 节](HANDOFF_2026-12-21.md) 并发完成第一批四项功能，主控统一接线并验收。本轮未提交、未推送、未建分支。

- **代码完成 · P0-1 剪贴板历史**。`src/components/ClipboardHistory.tsx` 与 `src/clipboardHistory.test.mjs`（13 项）。独立列表、关键词筛选、内容预览、置顶、移除、清空未置顶；复用 core 的 `clip_history`，全程内存模式，重复内容去重。查询与内容不进入日志、搜索历史或 IPC 之外的落盘。
- **代码完成 · P0-2 文件搜索**。`src/components/FileSearch.tsx` 与 `src/fileSearch.test.mjs`（18 项）。名称 + 类型 + 可区分同名文件的路径副标题；只搜索 `FLICKDASH_FILE_LISTINGS` 注入清单，非法子项过滤；旧结果丢弃。Rust 侧 `tools.rs` 新增 `FileRow` 与纯函数 `search_rows()`，万条 P95 9.7 ms。
- **代码完成 · P0-3 Raycast 插件兼容**。`plugin-runtime/src/` 新增 `forms.js`、`icons.js`、`markdown.js`、`validation.js`，`api.js` 扩展到 List / Grid / Form / Detail / ActionPanel / MenuBarExtra / Navigation / Icon / Image / Clipboard / LocalStorage / Cache / environment / Toast / HUD / confirmAlert，Markdown 与图标走自写安全解析器，未校验 HTML、脚本与外部资源一律不加载。逐项能力对照见 [TINYCAST_COMPATIBILITY.md 第 5 节](TINYCAST_COMPATIBILITY.md)，差距清单同节 5.5。
- **代码完成 · P0-4 Raycast 数据导入**。新增 `src-tauri/crates/core/src/raycast_import.rs`（Snippets / Quicklinks / Aliases 的解析、预览、冲突策略与报告）、`src-tauri/src/import.rs`（`StoreSink`、`Reports` 会话报告缓存与 3 个 Tauri 命令）、`src/components/ImportView.tsx` 与 `src/components/settings/ImportPage.tsx`、`scripts/raycast-import-fixtures.mjs` 与 `scripts/raycast-import-e2e.mjs`。`.rayconfig` 加密包即使口令正确也拒绝解密，标为待验；口令与正文不进日志、数据库与 IPC 返回值。
- **主控接线**。`src/hooks/useLauncher.ts` 的模式扩展为 `root|plugin|settings|clipboard|files`，`src/subviews.ts` 抽出纯逻辑，`src/ipc.ts` 与 `src/types.ts` 补齐子视图与导入类型，`src/App.tsx` 挂载三个子视图，`src/components/Footer.tsx` 给出子视图键位提示，设置页新增第七页「导入」。
- **已通过**。Rust 工作区 448 项（app 57、core 315、platform 76）；Release core 315 项；前端 214 项；运行时 70 项（兼容 25、动作 40、表单 5）加冒烟；`cargo clippy --workspace --all-targets -- -D warnings` 与 Windows 目标平台层普通/全目标 Clippy 无警告；Homebrew `rustfmt --edition 2021 --check` 干净；`npm run typecheck`；隔离目录前端构建 319.52 kB（gzip 100.31 kB，未清空既有 `dist`）；运行时构建 447.6 kB；IPC 46/46；对比度 310/310；`latency-run.sh --self-test`；`git diff --check` 无空白错误。隐藏自检在独立数据目录 `SELFTEST OK`、退出 0、无残留进程，输出含 `raycast import verified: 10 previewed, 5 created`。导入夹具脚本 19/19 通过。
- **失败与复验**。首轮 `rustfmt --check` 在主控新增的 `src-tauri/src/import.rs`、`src-tauri/src/selftest.rs`、`src-tauri/src/lib.rs` 与 `crates/core/src/raycast_import.rs` 上报格式差异，已用 Homebrew `rustfmt` 格式化后复检通过。运行时兼容测试有一条断言把复选框必填文案写成通用文案，与 `validation.js` 给复选框单独文案的刻意设计冲突，已改断言、保留其余全部断言。C 代理在额度耗尽时中断，其收尾由主控完成。
- **待验**。两端 GUI、真实物理热键、输入法、焦点还原、真实系统剪贴板与跨应用粘贴、授权目录索引、Windows 真机与安装包、真实 Raycast 导出文件、`.rayconfig` 解密、菜单栏与托盘实机行为、`PluginView.tsx` 的直接渲染测试（现有前端测试只覆盖纯逻辑，无 TSX 渲染夹具）、C7 兼容报告脚本全部待验。本轮无新增第三方依赖，`docs/THIRD_PARTY.md` 未改。

**2026-12-21 优先级更新**。下一轮先做剪贴板历史、文件搜索、Raycast 插件兼容和 Raycast 数据导入，分工与验收见 [开发交接第 3 节](HANDOFF_2026-12-21.md)。Tinycast 只读对照见 [TINYCAST_COMPATIBILITY.md](TINYCAST_COMPATIBILITY.md)，导入范围见 [RAYCAST_IMPORT.md](RAYCAST_IMPORT.md)。下方 C7/C8 优先的建议已调整。

### 2026-12-21 提交前复验

提交固化前在 macOS（arm64）复跑 `AGENTS.md` 要求的四项检查，全部通过。

- **已通过**。`cargo test --workspace` 372 项（app 45、core 251、platform 76）；`cargo clippy --workspace --all-targets -- -D warnings` 无警告；`npm run typecheck`；隔离目录 `vite build`（未清空既有 `dist`，产物 279.46 kB / gzip 87.68 kB）；`npm test` 130 项；`node --test plugin-runtime/test/` 45 项；`npm run check:ipc` 43/43；`npm run check:contrast` 77/77；`git diff --check` 无空白错误；Homebrew `rustfmt --edition 2021 --check` 干净。
- **失败与复验**。`cargo test --workspace` 并行执行时 `generic_pinyin_search_budget` 失败一次（中位 54.45 ms、P95 84.67 ms，Debug 预算 80 ms）。单独以 `--test-threads=1` 复跑通过，串行全量复跑 372 项亦全通过。与「夜批次后续」记录的 Debug 计时波动同类，未改阈值。
- **提交前安全核查**。未跟踪项全为仓库内源码、测试与夹具文本，最大单文件 `src-tauri/crates/core/src/index/pinyin_table.rs` 229 KB。无密钥、无真实剪贴板或用户数据；`/Users/jerry` 仅出现在文档路径说明与 `src-tauri/src/node.rs:392` 单测夹具中。`src-tauri/target/`（21 GB）与本轮隔离构建输出 `target-verify/dist/` 均被 `.gitignore` 覆盖。无新增第三方依赖，`docs/THIRD_PARTY.md` 无需更新。
- **待验**。两端 GUI、真实物理热键、输入法、焦点还原、Windows 真机与安装包、远端 CI 仍未验证，与既有待验项一致。

### 2026-12-21 夜批次后续 · 本地集成

隐藏驻留脚本复测通过。Debug 一分钟 2 个样本，峰值 111.1 MiB，均无子进程。含启动瞬间样本，不作稳态对比。

- **F1–F4 代码完成**。通用设置接入手动内存历史、片段增改删与关键词展开、仅注入目录清单的文件搜索、默认关闭的模拟布局。没有新增系统剪贴板监听、用户目录扫描或窗口移动。实际环境变量及 13 个新增命令见 README。
- **C6 代码完成**。schema v4 注册表，目录、ZIP、tar.gz 本地安装，安装后禁用。显式启用才进入索引，启动前复验，禁用停止对应会话。卸载隔离归档插件与存储并清除偏好。暂存与归档保留在本机。隐藏 Debug 自检在独立目录完成片段、光标、内存历史、安装、启用、列表渲染、动作、no-view、存储与卸载，`SELFTEST OK`、退出 0。
- **C1–C4 代码完成（最小兼容范围）**。Form 提交、Grid、详情与元数据槽位，扩展偏好验证和会话注入。FilePicker 只提供文件名，Grid 图像和 Markdown 以基础文本展示。拒绝密码偏好，凭证库接入待做。
- **D6、D3 代码完成**。核实 core 位置已回映原文，前端过滤越界值，新增全角、分隔符与截断回归。设置拆成六页与共用控件。
- **E2、E3、E7 本地通过**。CI 加入运行时单测、Release 预算、Windows 全目标检查、隐藏驻留与格式检查。修正驻留样本计数。使用 Homebrew `rustfmt --edition 2021` 格式化并检查，README、验收与任务清单同步。
- **已通过**。工作区 372 项（app 45、core 251、platform 76），工作区全目标 Clippy、Windows 平台目标普通及全目标 Clippy，前端 130 项、类型检查与隔离构建，运行时构建、45 项单测及冒烟，IPC 43/43、对比度、延迟计数自检、YAML 解析及 `git diff --check`。Release core 251 项通过，万条命令 / 空查询 / 通用拼音 / 混合拼音 / 文件搜索 P95 分别为 9.22 / 6.04 / 9.43 / 8.24 / 11.23 ms。主要日志在 `src-tauri/target/after21/`。
- **失败与复验**。并发开发中模块未就绪及 Debug 计时波动，集成后默认并行复测通过。自检使用超出 app 最低 Rust 版本的 API，已修复并通过 Clippy。
- **待验与下一步**。两端 GUI、热键、输入法、焦点、真实插件、Windows 原生运行、安装包与远端 CI 均待验。下一步补 C7/C8 兼容夹具和进程恢复测试。本轮未提交、推送或创建分支。

2026-12-21 夜（并发批次，主控集成）。P0：B6 图标缓存失效落地——Rust 侧 `IconCache` 增加代际，`rebuild_index` 发布新索引后整体失效并唤醒在途等待者，`command_icon` 按发起代际存结果、被 rescan 唤醒时重试一次；前端以图标纪元配套（`launcher://index-updated` → bump → 清空旧图标、旧纪元回包不落地）。D2 完成：`useLauncher` 抽出 `searchGuards.ts`/`toasts.ts`/`ready.ts` 纯逻辑并补 39 项单测，修复迟到失败覆盖新结果、迟到空结果清列表、隐藏后再呼出展示旧快照、隐藏期插件树漏渲染、双击 Enter 重复执行、点击行被替换后仍执行、插件子搜索乱序、toast 无上限八类缺陷。通用拼音覆盖 GB2312 全部 6763 汉字（Unihan 派生表，多音字取前 3 读音、51 个精调名保持优先），10k 万条 P95 10.7 ms 无回退。P1：Windows 平台层 B2/B3——`.lnk` 纯 Rust 解析（含 RDL/环境块/畸形输入 400 例模糊）、自写 PNG 编码器与 64×64 图标提取、前台进程名与 `activate_self`（均为 Windows 目标 clippy 编译验证，实机待验）；E6 托盘菜单模型 + `tray` feature（默认双关闭：feature 未编译且 `tray.enabled` 默认 false，未显示图标）；插件动作面板 `pluginActions.ts` 状态机 + `PluginView` ⌘K/Ctrl+K 键盘导航，`App.tsx`/`useLauncher.ts` 已接线 `treeGeneration`；C5 运行时动作/导航 40 用例并修复跨会话误伤、stop 后空树推送、非活动屏动作可派发三处真实缺陷。P2：F1 剪贴板历史、F2 文本片段、F3 文件搜索、F4 窗口布局四个 core 模型全部落地（93 项单测，schema v2→v3 迁移含数据保留回归；全程合成数据，未触碰真实剪贴板/目录/窗口）。自动验收：Rust 工作区 356 项（app 41、core 239、platform 76）、工作区与 Windows 目标 Clippy、npm test 124 项、runtime 测试 40 项、类型检查、前端隔离构建、IPC 30/30、对比度 310/310、`latency-run.sh --self-test`、Release 打包（App 4.52 MiB、DMG 2.50 MiB）与隔离数据目录端到端自检全部通过。Release 万条中位 8.11 / P95 10.72 ms，通用拼音混合 10k P95 11.29 ms，文件搜索 10k P95 10.56 ms，空查询 P95 3.56 ms。实机 GUI、输入法、Windows 真机、托盘实机行为待验。工作区未提交。

2026-12-20 夜第二批，A2 设置校验、B5 常用名称子集、精确匹配排序、D4 配色已实现。搜索每次只预处理一次查询，构建及更新索引时为 51 个常用中文应用名生成全拼和首字母。测试夹具沿用仓库内保留策略。并发计时期间旧 Debug 搜索用例失败一次，三个计时用例改为互斥后保留原阈值复测通过。macOS Rust 185 项、前端 47 项、类型检查、前端隔离构建、工作区与 Windows 平台目标 Clippy、IPC 检查均通过。Release 30 次万条搜索 P95 7.69 ms，空查询 4.67 ms，含千条中文的混合拼音 5.53 ms。静态对比度 310/310 通过。GUI、Windows 实机、安装包待验。下一轮先做 B6、D2。

2026-12-20 夜，首批并发修改未提交。A1、A3–A5、B1、B4、D1、D5、E8 已有实现。代理报告 macOS Rust 179 项、前端 47 项、类型检查、前端构建、Windows 平台目标 Clippy 通过。调整测试目录后复跑 Node 解析、存储、迁移及工作区 Clippy 通过。D4 仍有 77 个已知对比度问题。E1/E2 仅本地检查 YAML，E5 仅验证已有产物体积。Windows 实机、完整性能报告及远端 CI 待验。下一步先审查工作区和 A2。执行偏差包括仓库外临时文件、删除空目录，已停止派发并修正新增测试目录策略。

| 日期 | 内容 | 状态 |
| --- | --- | --- |
| 2026-12-18 | 项目初始化：`AGENTS.md`、`docs/PLAN.md`、`docs/STATUS.md`、`docs/THIRD_PARTY.md`、`README.md`；Rust 核心与平台适配层、Tauri 应用、React 前端、Node 插件运行时、示例插件、CI 工作流 | 已完成 |
| 2026-12-18 | M0 技术验证：macOS 最小包构建、应用内自检端到端、体积与性能测量 | 已完成；界面四项与 Windows 待验 |
| 2026-12-18 | 首次推送：固化本文件与 `AGENTS.md` 的迭代规则，提交并推送到 `origin/main` | 已完成 |
| 2026-12-20 | M0 续跑：macOS 启动器界面实测（热键、中文输入、打开应用、Esc）、修复热键冲突致命退出与本地化应用名、补充前端按键单测并接入 CI | 部分完成；Windows CI 与输入法组合仍待验 |
| 2026-12-20 | 交接核查。M1 工作区已有设置、别名、快捷链接、计算器、最近搜索、匹配灵敏度与可配置热键 | 本地 Rust 73 项、前端 7 项、Clippy、类型检查、前端构建及插件冒烟测试通过。M1 未提交，未做整体验收 |
| 2026-12-20 | 稳定性修复：清空历史死锁、设置页失焦写入未注册快捷键、失焦误隐藏、关闭窗口即退出、Node 子进程残留、热键替换失败后的恢复 | 回归通过；热键与界面交互仍待人工实测 |
| 2026-12-20 | 热键延迟口径改为「按下热键 → 输入框确认获得焦点」，前端就绪上报要求 `activeElement` 命中输入框 | 代码与单测通过；30 次实测待人工按键 |
| 2026-12-20 | 内建屏预览改为默认 dry-run（不显示窗口）并加入屏幕名称校验；修复预览误显示到主屏的事故 | 见 `BUILTIN_PREVIEW.md`；可见窗口验收待允许 |
| 2026-12-20 | 呼出卡死根因修复：`command_icon` 在主线程同步做 AppKit 图标提取，面板显示瞬间阻塞事件循环，导致后续呼出/隐藏全部积压（栈采样证实） | 改为 async 命令 + `spawn_blocking`；Release 呼出从「1/20 有效、卡 3 秒」恢复到 30/30 有效 |
| 2026-12-20 | 就绪口径提速：前端从 rAF 轮询改为 `window` `focus` 事件即时探测 + rAF 兜底；图标加载去重不再重复/取消在途请求 | 实测中位数 ~26–28 ms（Release，测试触发器） |
| 2026-12-20 | 10k 匹配预算固化为回归断言（Release ≤20 ms、Debug ≤80 ms）；`docs/ACCEPTANCE.md` 建立 | Release 中位 6.9 ms、P95 10.7 ms |
| 2026-12-20 | M1.1 架构整理与毛玻璃重构：SQLite 打开错误分级与损坏恢复、链接统一校验、别名单事务编辑、历史判定收归 Rust、图标缓存与限流、React 拆分为控制 hooks 与视图组件、原生毛玻璃与实色回退、延迟脚本计数修正；收尾修复显示/激活顺序、图标通路与冷启动漏事件 | macOS 实机（内建屏）：四张材质截图、呼出 P95 3×30 + 100 次、Release 自检均通过；自动检查全通过；真实热键、Windows 记待验（见 11.8） |

## 0. 规划文档来源

`/Users/jerry/Project/tinycast/LAUNCHER_PLAN.md` 在 Tinycast 工作区中不存在，Git 历史里也没有任何分支包含它。
该内容以悬空对象的形式留在 Tinycast 的对象库里（blob `7c4580041c73fa7682d235f1a568a5e7dce7baa1`，13,122 字节），
已只读导出并保存为 `docs/PLAN.md`（SHA-256 `f98d0d7e09c49463062ebd46e2c8247f925c56604344b78b01ee2d4d8c38024d`）。
Tinycast 工作区与 Git 状态未做任何修改。请确认这份内容与你手上的版本一致。

## 1. 环境

| 项目 | 取值 |
| --- | --- |
| 操作系统 | macOS 27.3（26C62），arm64 |
| Rust | 1.100.1（rustup stable），已装 `x86_64-pc-windows-msvc` 标准库（仅用于类型检查） |
| Node.js | v24.14.1，npm 11.13.0 |
| Tauri | 2.13.1 |
| 前端 | React 19.3.1、Vite 8.4.4、TypeScript 5.9 |
| Windows 实机 | 无 |

## 2. M0 验收对照

规划中的 M0 标准：两端可构建最小包；热键呼出、中文输入、打开应用、Esc 收起并还原焦点；一个可信插件完成一次真实操作并记录运行时增量；缺少实测条件就标记待验。

| 验收项 | macOS | Windows | 依据 |
| --- | --- | --- | --- |
| 最小可构建包 | 已通过 | 待验 | macOS：`Flickdash.app` 4.30 MiB、DMG 2.38 MiB。Windows：平台层通过 `cargo check` 与 `cargo clippy --target x86_64-pc-windows-msvc`，未构建安装包 |
| 热键呼出 | 部分通过 | 待验 | 2026-12-20 实测：⌥Space 注册成功，按下后日志出现 `global shortcut pressed`，面板随之显示/隐藏。合成按键事件只能送达目标进程，无法从其他应用发起系统级热键，跨应用呼出待人工确认 |
| 中文输入 | 部分通过 | 待验 | 中文文本可输入并参与匹配（实测输入「备忘」「Calc」）。输入法组合期行为由单测覆盖（`npm test`），未用真实输入法（系统装有 Rime，但合成按键无法触发候选窗） |
| 打开应用 | 已通过 | 待验 | 2026-12-20 实测：搜索 `Calc` → 回车 → `Calculator` 进程启动（PID 26374），面板同时收起 |
| Esc 收起并还原焦点 | 部分通过 | 待验 | 2026-12-20 实测：Esc 后面板隐藏（窗口 AX 立即不可达）。自动化工具有限：前台应用始终被 Codex 应用占据，无法区分「已还原到原应用」与「系统默认回到 Codex」，还原目标待人工确认 |
| 可信插件完成一次真实操作 | 已通过 | 待验 | 自检覆盖：视图命令渲染、动作回传、剪贴板写入、Toast、no-view 命令、存储持久化 |
| 运行时增量 | 已记录 | 待验 | 见第 4 节 |

打开应用在 macOS 已验证。其余交互待验部分见第 8 节，M1 的热键和设置变更需要回归。

2026-12-20 的实测方式：在仓库内复制一份已签名的 `Flickdash.app`（`src-tauri/target/m0test/`）用于界面观察，避免改动 `/Applications` 中的既有安装；测试结束后已停止全部实例并清空临时环境变量。

### 2.1 本轮实测发现的问题与处理

| 问题 | 现象 | 处理 | 状态 |
| --- | --- | --- | --- |
| 热键被占用即致命退出 | 启动时 `register_hotkey` 失败会让 `setup` 返回错误，进程以 `failed to run flickdash` 直接崩溃，用户看不到原因 | 注册失败不再中断启动；错误写入状态、通过 `launcher://notice` 事件与 `diagnostics` 命令暴露，界面以警告提示呈现 | 已修复并通过自动检查 |
| `cargo build --release` 产出的包无法显示界面 | 直接用 cargo 构建的二进制内不含前端资源，运行后是空白窗口（`tauri build` 正常） | 明确构建方式必须用 `npm run app:build`（`tauri build`）；本轮实测即由此产生空白窗口 | 已修复（流程约束），CI 用 `cargo test/clippy` 不受影响 |
| 同 bundle id 出现两份副本会崩溃 | macOS 以 `NSApplication aborting because duplicate bundle identifier` 终止后启动的实例 | 不改产品行为（正常安装不会出现），但记录为开发期注意事项；实测期间用独立副本目录并改测试 bundle 标识规避 | 已记录 |
| 系统应用缺少本地化名称 | 中文查询「备忘」匹配不到「备忘录」，因为只读了 `CFBundleDisplayName`/`CFBundleName` | 平台层新增本地化名称读取（NSBundle → NSURL 本地化键 → LaunchServices），并把其它名称写入关键词参与匹配；已验证 `FindMy` → `Find My` 等名称修正 | 部分修复：系统应用的本地化名仍取不到（见第 9 节） |
| 前端按键逻辑没有可回归的测试 | 输入法组合保护只存在于组件内部 | 抽出 `src/keyboard.ts` 纯函数并新增 `src/keyboard.test.mjs`（`node --test`），CI 增加 `npm test` | 已完成 |

### 2.2 本轮稳定性修复（2026-12-20 晚）

| 问题 | 现象 / 风险 | 处理 | 状态 |
| --- | --- | --- | --- |
| 清空搜索历史可能死锁 | `activate` 的 `clear-history` 分支持有 `state.store` 锁时调用 `record_use`，后者再次获取同一把锁，形成不可重入死锁，界面会永久卡住 | 先释放 store 锁再记录使用次数，并补发 `launcher://history-cleared` 事件让设置页刷新 | 已修复；单测覆盖底层存储，命令级待交互复验 |
| 设置页失焦写入未注册快捷键 | 快捷键输入框 `onBlur` 直接 `settings_set`，把尚未注册或被占用拒绝的值写进 SQLite，重启后启动注册失败 | 删除该写入路径；只有 `hotkey_set` 注册成功才落盘。失焦时若草稿与生效值不同，恢复为生效值并提示 | 已修复，新增前端单测 |
| 失焦误隐藏 | 呼出后若先收到一次 `Focused(false)`（激活竞态），面板会立刻关掉 | 新增 `focused_since_show`：只有本次显示后真正获得过焦点，才把失焦当作“用户切走”；显示期间清零 | 已修复；真实切窗行为待实测 |
| 关闭窗口即退出 | 关闭唯一窗口会触发进程退出，热键失效 | `CloseRequested` 改为一律 `prevent_close` + 隐藏；`ExitRequested` 仅在显式退出时放行 | 已修复 |
| Node 子进程残留 | `PluginHost` 无 `Drop`，退出或崩溃时可能留下 Node 子进程 | 为 `Inner` 增加 `Drop` 终止并回收子进程；`RunEvent::Exit` 显式 `shutdown` | 已修复；退出后进程树待实测 |
| 热键替换失败后可能没有热键 | `unregister_all` 之后注册新键失败，若新旧相同则直接返回错误，什么也没注册 | 失败时总是尝试恢复上一个快捷键；恢复成功清除全局错误提示，恢复失败才标记为不可用 | 已修复，需真实冲突场景复验 |
| 计算器回车后焦点去向 | 复制结果后不还原焦点，无法立刻粘贴 | 改为还原到呼出前的应用；同时去掉窗口隐藏后看不到的 Toast | 已修复，待实测 |
| 预览误显示到主屏 | 见 `BUILTIN_PREVIEW.md`：几何坐标在内建屏内，但窗口并入主屏全屏 Space 后被用户看到 | 预览默认 dry-run，不调用 `orderFrontRegardless`；选屏要求名称可识别；脚本断言 `is_on_screen=false` | 已修复流程；可见窗口验收待允许 |
| 隐藏窗口后进程被系统结束 | 面板收起后进程以状态 0 静默退出，无 `ExitRequested`、无崩溃报告，热键随之失效（上几轮“PID 变化/失焦后消失”的根因） | 1) 应用改用 `ActivationPolicy::Accessory`，不再被当作普通窗口应用随最后窗口退出；2) 额外调用 `disableSuddenTermination`；3) 保留 `ExitRequested` 拦截与 `CloseRequested` 隐藏 | 已修复并实测：隐藏后 20 秒仍存活 |
| 呼出延迟未达标 | 旧口径中位数 56.5 ms、P95 145.8 ms | 去掉呼出关键路径上的多余 `activateIgnoringOtherApps`；前端 `focus()` 后同步判定 `activeElement` 再上报，不再等帧 | Release 30 次：中位 21.1 ms、P95 29.5 ms（测试触发器口径） |
| 显式退出被拦截 | `app.exit(0)` 会带 `code=Some(0)` 触发 `ExitRequested`，被“拒绝隐式退出”的逻辑一并拦下，自检打印结果后一直不退出 | 只有 `code` 为空（系统要求退出）时才拦截；自检本身也置位 `quitting` | 已修复，自检 `exit=0` 正常结束 |

## 3. 已通过的自动验证

| 检查 | 结果 |
| --- | --- |
| `cargo test --workspace` | 86 项通过（核心 77、平台 2、应用 7；含插件宿主进程测试、重启持久化与本轮新增用例） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 无警告 |
| `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc -- -D warnings` | 无警告（仅类型检查，未链接、未运行） |
| `npm run typecheck`、`npm run build` | 通过，前端产物 226 KB（gzip 71 KB） |
| `npm test` | 11 项通过：按键映射、输入法组合期忽略方向键/回车/Esc、结果环回、别名与链接校验、快捷键校验、失焦丢弃未应用快捷键、灵敏度文案 |
| `node plugin-runtime/test/smoke.mjs` | 通过：视图与 no-view 命令、处理器回传、宿主调用、结束事件 |
| 应用内自检 `FLICKDASH_SELFTEST=1` | 通过，输出见下 |
| `bash scripts/preview-builtin.sh`（dry-run） | 通过：选定 “Built-in Retina Display”，目标 `(-1116, 342)`（Cocoa），窗口 `is_on_screen=false` |
| `bash scripts/latency-run.sh 30` | 通过：Release 中位 21.1 ms、P95 29.5 ms；Debug 中位 20.6 ms、P95 29.0 ms |
| 界面实测（Release，内建屏，测试数据） | 通过：输入 `calc` 渲染 Calculator 并高亮、`1+2*3` 显示 `= 7`、⌘, 打开设置页、回车复制结果并收起且焦点还原、收起后 20 秒进程仍存活 |

自检实际输出（Debug 构建，示例插件）：

```text
index: 126 commands (124 apps, 2 plugin commands)
search 'greet': 1 results in 260.375µs -> Greet [plugin:hello-world/greet]
view session started: s1
render tree validated, top-level children: ["List"]
dispatching handler 1:onAction
host call observed: Clipboard.copy
clipboard updated by plugin: "Hello from Flickdash (0)"
toast host call observed after copy
no-view session s2 finished
plugin storage greet-count = Some("1")
```

自检会读写系统剪贴板，结束时恢复原有内容。

2026-12-20 用新构建复跑自检（同一流程）通过，索引为 128 条命令（126 apps + 2 plugin commands，条数差异来自本机新增应用）：

```text
SELFTEST OK
index: 128 commands (126 apps, 2 plugin commands)
search 'greet': 1 results in 291.5µs -> Greet [plugin:hello-world/greet]
render tree validated, top-level children: ["List"]
host call observed: Clipboard.copy
toast host call observed after copy
no-view session s2 finished
plugin storage greet-count = Some("2")
plugin runtime shut down
```

注意：自检必须能在正常登录会话中运行。在受限沙箱里直接启动 GUI 进程会在初始化阶段阻塞且无输出，需要在沙箱外执行。

2026-12-20 晚用 Release 复跑（修复退出拦截之后）：`exit=0`，索引 133 条命令（131 apps + 2 plugin commands），渲染、动作、剪贴板、Toast、no-view、存储、运行时关闭全部通过，最后打印 `flickdash: exit requested, code=Some(0)` 并正常结束。

## 4. 体积（macOS，arm64，Release）

| 项目 | 数值 |
| --- | --- |
| 主安装包（DMG） | 2.38 MiB（2,491,651 字节） |
| 首次下载量 | 同 DMG |
| 安装后磁盘占用 | 4.3 MB（`Flickdash.app`） |
| 可执行文件 | 3.8 MB |
| 应用资源 | 492 KB（图标 66 KB + 插件运行时 434 KB） |
| Node.js 增量 | 0：主安装包不捆绑 Node.js，使用本机 Node |
| 插件增量 | 运行时 424 KB；示例插件自身约 4.6 KB |

规划目标为单平台单架构 ≤ 15 MB，当前满足。Windows 体积待验。

2026-12-20 晚重新构建（含本轮修复）：DMG 2.42 MiB、`Flickdash.app` 4.38 MiB、可执行文件 4,092,336 字节、`icon.icns` 68 KB、插件运行时 424 KB。仍在 15 MB 预算内。

2026-12-20 M1.1 重新构建（原生毛玻璃、透明窗口、图标缓存后）：DMG 2.47 MiB、`Flickdash.app` 4.45 MiB、可执行文件 4,159,312 字节、插件运行时 424 KB（433,752 字节）。仍在 15 MB 预算内，透明窗口与材质未带来体积上涨。

## 5. 性能

| 指标 | 结果 | 目标 |
| --- | --- | --- |
| 1 万条本地匹配（Release、进程内、合成数据、30 次） | 中位 7.4 ms，P95 14.2 ms | P95 ≤ 20 ms |
| 面板显示到可输入（Release，测试触发器，30 次） | 中位 21.1 ms，P95 29.5 ms，最大 61.7 ms | P95 ≤ 50 ms，已达标 |
| 面板显示到可输入（Debug，测试触发器，30 次） | 中位 20.6 ms，P95 29.0 ms，最大 45.5 ms | 同上 |
| 真实按键呼出到可输入 | 待验：合成按键无法触发系统全局热键，需要人工按一次以上采集 | P95 ≤ 50 ms |

搜索延迟在 `cargo test --release -p flickdash-core search_latency -- --nocapture` 下测得，包含排序与结果构造。

热键延迟口径：起点改为全局热键回调（`AppState::hotkey_pressed_at`），终点改为前端确认 `document.activeElement` 就是搜索输入框后再上报 `report_ready`。窗口隐藏时上报会被拒绝，避免用过期时间戳。日志同时打印「按下 → 请求焦点」与「按下 → 可输入」两段，便于区分平台激活耗时与前端渲染耗时。上一轮 30 次中位 56.5 ms、P95 145.8 ms 是旧口径，不能直接比较。

自动化测量方式：`scripts/latency-run.sh [次数]` 通过 `FLICKDASH_TEST_TRIGGER` 指定的文件触发显示/隐藏，走与全局热键相同的 `show_window` 路径并写入同一时间戳，因此数字不含系统派发热键的 1～3 ms，其余（激活、显示、聚焦、WebView 绘制）全部计入。想要真实按键数据时，设置 `FLICKDASH_LATENCY_LOG` 启动应用，手动按「呼出 / Esc」各 30 次，再用同样的统计方式求中位数与 P95。

## 6. 资源（macOS，统计口径为 RSS）

| 场景 | 结果 |
| --- | --- |
| 应用隐藏空闲（Release，普通启动后收起 20 秒） | 约 84.7 MB RSS（86,032 KB） |
| 应用隐藏空闲（Release，预览 dry-run，从未显示） | 约 90.3 MB RSS（90,336–90,592 KB） |
| 应用隐藏空闲（M1.1 Release，30 分钟整段，`scripts/residency-run.sh`） | 60 个样本：均值 42.2 MiB、峰值 79.3 MiB；启动后约 81 MiB → 稳定约 58 MiB → 空闲置闲时被系统回收至约 13 MiB，**全程单调下降、无增长** |
| 应用隐藏空闲（同日较短两段） | 6 分钟：均值 53.6 MiB、峰值 78.9 MiB；9.5 分钟：均值 67.4 MiB、峰值 88.6 MiB、末值 58.0 MiB；与 30 分钟段趋势一致 |
| 隐藏期间的子进程 | 采样全程 `children=none`：插件未启用时不启动 Node 子进程 |
| 插件运行时空闲（Node 子进程） | 约 50.4 MB |
| 打开面板 | 待复测（本轮面板可见时未采样） |
| 运行插件时 | 待验 |
| 退出插件一分钟后的进程树 | 待验 |

M1.1 用 `scripts/residency-run.sh` 采样（`ps -o rss`，隐藏实例，不显示窗口）。30 分钟整段已取满（60 样本）：峰值 79.3 MiB、均值 42.2 MiB，末段约 13 MiB，全程无增长、无 Node 子进程。

## 7. 插件兼容记录

| 插件 | 命令 | 平台 | 版本 | 状态 |
| --- | --- | --- | --- | --- |
| hello-world（自写示例） | greet（view） | macOS | 0.1.0 | 完成主流程：渲染、动作回传、剪贴板、Toast、存储 |
| hello-world（自写示例） | count（no-view） | macOS | 0.1.0 | 完成主流程：存储读写、HUD、结束 |
| 真实 Raycast 插件 | — | — | — | 未测试，等待 3～5 个常用插件名单 |

插件运行时支持：视图命令（List、Detail、ActionPanel、Action 及其常用便捷动作）、no-view 命令、`Clipboard`、`LocalStorage`、`showToast`、`showHUD`、`open`、`closeMainWindow`、导航栈。未实现：Form、Grid 渲染、menu-bar 命令、OAuth、偏好设置、后台刷新。

2026-12-20 兼容性复核：运行时与示例插件重新构建后冒烟测试通过；新构建的应用内自检再次跑通完整插件链路（渲染 → 动作 → 剪贴板 → Toast → no-view → 存储）。真实 Raycast 插件仍缺样本，无法给出兼容性结论。

## 8. 手动验证步骤（macOS）

```sh
npm run runtime:build
node scripts/build-example-plugin.mjs
FLICKDASH_PLUGIN_DIR="$PWD/plugins" npm run app:dev
```

注意：必须用 `npm run app:build`（`tauri build`）产出可运行的 app 包；`cargo build --release` 得到的二进制不含前端资源，运行后是空白窗口。

1. 按 ⌥Space 呼出面板，确认输入框获得焦点（从其他应用唤起也要确认一次）。
2. 用中文输入法输入「微信」或英文关键字，确认组合期间方向键与回车不误触。
3. 输入「备忘」「微信」等中文，确认能匹配到系统应用；若匹配不到，记下应用名以便补本地化名称。
4. 回车打开一个应用，确认窗口收起、焦点回到原应用。
5. 再按 ⌥Space，输入 greet 回车，确认列表渲染；回车执行 Copy Greeting，确认剪贴板内容与 Toast。
6. 按 Esc 收起面板，确认焦点回到原先的前台应用。
7. 用另一个应用占用 ⌥Space 后启动 Flickdash，确认界面出现「Global shortcut unavailable」提示而不是直接崩溃。

复跑自检：

```sh
cd src-tauri
# 同时隔离 HOME：新数据目录默认把用户主目录登记为授权根，不隔离会让列表计数与注入列表不一致
t=$(date +%s); dir="target/selftest-$t"
mkdir -p "$dir/data" "$dir/plugins" "$dir/home"
HOME="$PWD/$dir/home" \
FLICKDASH_DATA_DIR="$PWD/$dir/data" \
FLICKDASH_PLUGIN_DIR="$PWD/$dir/plugins" \
FLICKDASH_CLIPBOARD=memory \
FLICKDASH_SELFTEST=1 \
FLICKDASH_SELFTEST_INSTALL="$PWD/../plugins/hello-world,$PWD/../plugins/other-world" \
  ./target/debug/flickdash
```

内建屏位置检查（默认不显示窗口）：

```sh
bash scripts/preview-builtin.sh          # dry-run：打印目标坐标并断言 is_on_screen=false
bash scripts/preview-builtin.sh --show   # 只在用户明确同意、且不在全屏播放时使用
```

自动化界面与延迟检查（会显示面板并短暂取得焦点，需用户同意）：

```sh
npm run app:build -- --debug --no-bundle     # 或 npm run app:build 出 Release
bash scripts/latency-run.sh 30                # 默认用 Debug，可用 FLICKDASH_LATENCY_BIN 指定 Release
```

测试触发器只在设置 `FLICKDASH_TEST_TRIGGER=<文件路径>` 时启用：修改该文件即等同按一次全局热键（显示/隐藏切换），并写入同一延迟时间戳。正常启动不会安装该触发器。

## 9. 与规划的差异和已知缺口

- 应用名称除 `CFBundleDisplayName`、`CFBundleName` 与文件名外，已尝试读取本地化名称；系统自带头像应用（如「备忘录」）的本地化名保存在系统应用名数据库里，本机三条读取途径都只返回英文名，仍匹配不到中文查询。
- 非拉丁文字没有罗马化匹配，中文名称只能直接匹配。
- 排序是自定的简化规则：精确匹配、匹配分数、使用频率、类型优先级、名称。没有别名与历史搜索词。
- 界面只渲染 List 与 Detail 的最小子集，没有动作面板菜单、表单与网格。
- 插件只支持本地目录扫描，没有安装、更新、卸载流程。
- 插件运行在普通 Node.js 进程中，没有系统级隔离，与规划一致：M0 只运行可信插件。
- 毛玻璃已在 M1.1 接入原生材质（macOS `NSVisualEffectView` / Windows Acrylic）；macOS 已用窗口级截图验证（见 11.8），Windows Acrylic 仍待验。托盘图标仍没有；Flickdash 自身的应用图标（`icon.icns`）仍是脚本生成的占位图标——与列表里的应用图标无关，后者已在 11.8 验证。
- 预览窗口会被并入主屏的全屏 Space（见 `BUILTIN_PREVIEW.md`），尚无“只在指定显示器所在 Space 显示”的可靠做法；默认 dry-run 规避。
- 热键与界面层的真实交互（跨应用呼出、输入法选词、Esc 还原、冲突提示、保存失败恢复）仍需人工授权后验收。
- macOS 适配层用 `objc2` 直接调用 AppKit，没有走命令行工具。

## 10. 下一步与本地交接

### 最新交接（M1.1 完成，见第 11 节；收尾实测见 11.8）

- M1.1 当日执行单四阶段全部落地：数据安全、职责与性能、毛玻璃 UI、回归交付。自动检查全通过，Release 自检 `exit=0`，工作区未提交、未推送、未进入 M2。
- 实机（macOS，内建屏，窗口级）：玻璃/实色 × 浅/深四张截图已取得（`src-tauri/target/m11-shots/final2-*.png`，含真实应用图标）。Release 呼出到可输入（测试触发器口径）最终版连续 3 轮 30/30 有效：中位 27.1–30.0 ms、P95 34.6–46.2 ms；100 次连续呼出/收起 100/100 有效：中位 28.1 ms、P95 39.8 ms。
- 收尾修复了 5 个实测暴露的问题：显示/激活顺序、图标缓存 subscribe 契约、图标像素 1024→64、图标请求队列被提前清空、WebView 冷启动漏接 `launcher://shown`（新增 `shown_generation` 补查询）。冷启动首呼（触发器就绪即显示）5/5 上报，73.7–141.4 ms，单列、不计入稳态 P95。
- 仍未验证：真实物理热键 P95（合成按键无法触发全局热键）、Windows 实机与安装包、远端 CI 新步骤、真实 Raycast 插件。
- 30 分钟隐藏驻留已取满（60 样本，均值 42.2 MiB、峰值 79.3 MiB、无增长、无 Node 子进程）。
- 测试期间用 `caffeinate -d -u -t 3600` 临时保持显示器唤醒（不改系统设置）；结束后用 `pmset -g assertions` 确认它已退出。

### 历史交接（M0/M1 架构复核）

- 下一轮按 [M1.1 当日执行单](M1_1_EXECUTION.md) 开展架构整理和毛玻璃 UI 重构。本次只新增交接计划，执行与双端验收尚未开始。

- 维持 Rust 核心、平台适配、Tauri 2、React + TypeScript。详见 [架构审查与阶段复查清单](ARCHITECTURE_REVIEW.md)。本次只审查和更新文档，以下风险仍在。
- 首先处理 SQLite 打开异常误重建和快捷链接校验。再将别名编辑事务、索引发布和历史策略收回 Rust，统一键盘与点击执行入口，限制图标提取并发。
- macOS 已通过前端 15 项、类型检查、Release core 83 项。合成 1 万条 30 次中位 6.98 ms、P95 12.68 ms。本次未运行 GUI、桌面打包或 Windows 测试。
- 更正上一轮解读。请求 30 次却有 31 或 32 条上报，另有一轮 P95 2172.9 ms。未排除预热混入、触发错位及系统负载，无法归因给系统激活。RSS 数 GB 的峰值仍需排查。仅回读几何位置不能确认 Space 隔离。旧实例中一次内存探测没有指定独立数据目录，可能访问了默认数据库，未确认是否发生写入。

### 第三轮交接（2026-12-20 晚，历史记录）

- 用户已允许本轮短暂占用焦点，窗口仍只允许落在 Mac 内建屏；`FLICKDASH_WINDOW_BUILTIN=1` 下 `place_on_builtin_if_requested` 定位失败会拒绝显示。本轮所有 GUI 实测都走该开关，未出现主屏窗口。
- 本轮核心修复（P0）：`command_icon` 原为同步 Tauri 命令，在 IPC 主线程里用 AppKit 提取图标（`NSWorkspace`→TIFF→PNG），面板一显示就为每个可见结果并发提取，长时间阻塞主线程，导致后续 `hide/show` 的 `run_on_main_thread` 闭包无法执行——表现为「呼出一次后再也收不起/呼不出、延迟采集 20 次只 1 个样本、单次卡 3 秒」。用 `sample` 抓到主线程栈后确认根因，改为 `async fn` + `tauri::async_runtime::spawn_blocking` 把提取移出主线程。修复后延迟脚本 30/30 有效。
- 前端就绪探测：从纯 rAF 轮询改为监听 `window` 的 `focus` 事件即时判定（焦点实际到达 ~18 ms，rAF 要等下一个 16.7 ms 帧），rAF 仅作兜底；图标加载用 `useRef<Set>` 去重，避免每次渲染重复发起/取消在途请求（原先会导致部分图标迟迟不出现）。
- 性能（Release，`scripts/latency-run.sh`，测试触发器口径，不含系统派发热键 1–3 ms）：多次 30 次运行中位数稳定在 **26–28 ms**；P95 随环境调度波动，最好一次 32.9 ms（max 46.3，全部 <50），另一次 56.4 ms（3/32 落在 51–68 ms，均为偶发 `focus after` 40–47 ms 的系统后台激活延迟）。结论：中位数稳定达标（≤50 ms），P95 在本机偶发越过 50 ms，属系统后台激活调度抖动；真实物理热键按下仍未采集。
- 10k 本地匹配（Release 单测 `search_latency_over_ten_thousand_entries`）：中位 6.9 ms、P95 10.7 ms，已把预算写成断言（Release ≤20 ms、Debug ≤80 ms）。
- 体积：Release `Flickdash.app` 4.41 MiB、DMG 2.44 MiB、可执行文件 4,125,664 字节；与上轮基线基本一致。
- 界面：Release 内建屏截图确认浅色主界面、真实应用图标（115生活 / About This Mac / Activity Monitor / AirPort Utility / Amphetamine / App Store / Apps / Archive Utility 全部渲染）、中文占位与底部快捷键提示正常；异步图标加载在显示后数秒内全部到位。
- 自动检查（本轮末）：`cargo test --workspace --offline` 98 项通过（core 83、app 13、platform 2）；`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；`npm test` 15 项、`npm run typecheck`、`npm run build`、`node plugin-runtime/test/smoke.mjs` 通过；Release 自检 `SELFTEST OK`、133 条命令、`exit=0`（`FLICKDASH_CLIPBOARD=memory`）。
- Windows：本机 cargo 为 Homebrew 安装、无 `rustup`，无法安装 `x86_64-pc-windows-msvc` 目标，Windows 目标 clippy 与实机、NSIS/MSI 构建本轮均记为**待验**。
- 内存：本机 `sysmond` 不可用（`pgrep`/`sample` 报 `sysmond service not found`），`ps -o rss` 对同一进程读数在 32 KB→6.6 GB 间跳变，不可信；内存与进程树数据本轮记**待验**，不以不可靠读数上报。
- 待验：真实物理热键按下与 P95、输入法真实选词、Esc 还原到原应用、Windows 实机与安装包、远端新 CI 打包步骤、内存/进程树。

### 上一轮交接（保留 2）

- 用户已允许占用焦点（2026-12-20 晚）。仍不要主动把窗口放到 DELL 主屏；内建屏预览保持默认 dry-run。
- 本轮（第二轮）实测通过：Release 面板在内建屏正常渲染；输入 `calc` 显示 Calculator 并高亮匹配；输入 `1+2*3` 显示 `= 7`；⌘, 打开设置页（灵敏度、全局快捷键 ctrl+alt+space、别名、快捷链接、搜索历史均正常显示）；回车复制结果到剪贴板、面板收起、焦点还原；收起后 20 秒进程仍存活。测试剪贴板已保存并恢复。
- 根因修复：隐藏窗口后进程被系统静默结束（状态 0、无 `ExitRequested`、无崩溃报告）。改为 `ActivationPolicy::Accessory` 后消失，另加 `disableSuddenTermination` 兜底。这解释了过去几轮“测试 PID 变化 / 失焦后消失”。
- 延迟：新口径下 Release 30 次中位 21.1 ms、P95 29.5 ms（测试触发器，不含系统派发热键 1～3 ms），已进入 50 ms 目标；真实物理按键采集仍待办（合成按键无法触发系统全局热键）。
- 资源：Release 普通启动后收起 20 秒 RSS 约 84.7 MB；从未显示的预览实例约 90.3 MB。
- 体积未变：DMG 2.42 MiB、App 4.38 MiB。
- 自动检查：`cargo test --workspace` 86 项、clippy、`npm test` 11 项、typecheck、build 全部通过。
- 本轮又修一处：显式 `app.exit(0)` 曾被“拒绝隐式退出”拦截，导致自检打印结果后不结束。改为只在 `code` 为空时拦截后，Release 自检 `exit=0` 通过（133 条命令、完整插件链路）。
- 仍待验：真实热键按下（含 P95）、输入法选词、Esc 从设置页返回（合成按键在 WebView 内不生效，需要真实键盘）、热键冲突与保存失败恢复、别名/链接的界面级增删、Windows 实机、真实 Raycast 插件、远端 CI 新打包步骤。
- 真实按键采集已准备但未取得数据：起了带 `FLICKDASH_LATENCY_LOG` 的实例并等待约 4 分钟，`global shortcut pressed` 计数为 0，说明期间没有按键送达（不是崩溃：进程一直在）。采集实例已停止，环境干净。
- 下一步：用户按一次真实热键确认跨应用呼出；需要数据时重开采集实例并按「呼出 / Esc」10～15 次；再按需推进 Windows 与插件兼容。

### 上一轮交接（保留 1）

- 先读 [内建屏测试交接](BUILTIN_PREVIEW.md)。预览已改为默认 dry-run；未获用户明确同意不要加 `--show`。用户在 DELL 主屏看剧时，禁止任何会显示窗口或抢焦点的操作。
- 本轮（2026-12-20 晚）已完成并自动验证：清空历史死锁、设置页失焦写入未注册快捷键、失焦误隐藏、关闭窗口即退出、Node 子进程回收、热键替换失败恢复、计算器焦点还原、延迟口径修正、CI 增加打包体积预算与 `npm test`、预览安全化。详见 2.2。
- 自动检查：`cargo test --workspace` 86 项、`cargo clippy --workspace --all-targets -D warnings`、Windows 目标平台层 clippy、`npm test` 11 项、`npm run typecheck`、`npm run build`、插件冒烟测试全部通过。
- 构建与体积：Release DMG 2.42 MiB、App 4.38 MiB、可执行文件 4,092,336 字节。隐藏空闲 RSS 约 90.3 MB。
- 内建屏 dry-run：选定 “Built-in Retina Display”（id=1，非主、非镜像），目标 Cocoa 坐标 `(-1116, 342)`，WindowServer 回读 `(-1116, 278)`，`is_on_screen=false`。几何位置正确，但**可见性验收未通过**——上一轮显示时用户在主屏看到窗口，尚未找到可靠的 Space 隔离手段。
- 仍待验：真实热键呼出与 P95、输入法选词、Esc 还原焦点、热键冲突与保存失败恢复、窗口失焦/关闭行为、Node 退出后的进程树、Windows 实机构建与交互、真实 Raycast 插件。
- 远端 CI 最新一次成功运行仍是旧工作流 `50574973240`；本地新增的打包与体积校验步骤只在本地 YAML 解析验证过，未在远端执行，需推送后重跑。
- 下一步：等用户允许后，用最终构建做人工交互验收并补测延迟；收到真实 Raycast 插件名单后再推进兼容验证。未经明确要求不提交、不推送。

### 更早交接（保留）

- 先读 [内建屏测试交接](BUILTIN_PREVIEW.md)。用户在 DELL 主屏看剧，暂停一切抢焦点的操作。旧 Test8 服务和误建的 Flickdash Agent 虚拟屏均已撤销。
- 已通过：macOS `cargo check --offline`、Tauri 调试构建和 `bash scripts/preview-builtin.sh`。仅内建屏预览，窗口可见，左上角 (-1116, 278)，720 × 461。复查 PID 已退出、无测试服务、无虚拟屏。此结果仅验证本次布局和窗口位置。
- 上轮 macOS Release 为 DMG 2.42 MiB、App 4.38 MiB，早于预览改动。默认键为 Ctrl+Option+Space。上轮见过跨应用呼出、中文组合及 Esc、别名、链接、历史与自写 greet/count 流程，后续出现失焦隐藏及测试 PID 变化，稳定性待复测。
- 上轮 30 次中位 56.5 ms、P95 145.8 ms，未达标。起点在 set_focus 之后，未验证输入框确实获焦，需改为从热键回调到确认可输入再重测。其余 RSS 场景待验。
- [远端 CI](https://github.com/tianwening/flickdash/actions/runs/50574973240) 双端旧工作流通过，未执行本地新打包步骤。Windows 安装包、实机交互及真实 Raycast 插件待验。
- 下一步先修 SettingsView 失焦写入未注册热键的问题，并检查清空历史命令的重复加锁。再补冲突、保存失败、重启恢复测试。待允许使用前台后进行双端交互验收。

### 旧交接清单

交接时远端 main 为 `403995d`，本地 HEAD 为 `9715020`。直接在本机原工作区继续。先检查 `git status -sb`、`git diff` 和未跟踪文件。计算器、热键解析、设置组件和设置测试等尚未纳入 Git。第 9 节描述 M0 基线，别名和历史已有 M1 初版。

1. 优先验证热键。用 `npm run app:dev` 或 `npm run app:build` 的产物，避免单独运行缺少 Vite 的开发二进制。测试跨应用呼出、真实中文输入法选词、Esc 返回原窗口、冲突后能打开设置。检查 `apply_hotkey` 注册失败、保存失败和恢复失败时的实际按键、提示与重启后配置是否一致。测量预热后 30 次呼出到可输入的 P95。
2. 复核 Windows 构建。交接时 `gh run list` 已可访问，返回空列表。现有工作流只跑检查，需补 Tauri 打包并记录安装包大小。远端手动运行只能验证已推送版本。分开记录 CI 与 Windows 实机交互结果。
3. 用临时配置验收 M1。覆盖别名冲突与删除、链接协议校验和打开、计算器错误输入与复制、历史清空、灵敏度和热键重启持久化，补回归测试。
4. 收集 3～5 个常用 Raycast 插件和具体命令，先审查一个可信插件的许可、平台和权限，验证一条完整操作。按插件版本、命令、平台回填第 7 节。当前仅自写示例通过。
5. 按 AGENTS.md 更新实测、失败、待验和下一步。未经明确要求不提交、不推送。

## 11. M1.1 迭代记录（2026-12-20）

按 [M1.1 当日执行单](M1_1_EXECUTION.md) 完成四个阶段：Rust 数据安全、职责收拢与性能、毛玻璃 UI、回归与交付。工作区保持未提交，未推送，未进入 M2。

### 11.1 做了什么

| 阶段 | 内容 |
| --- | --- |
| 1 数据安全（P0） | `crates/core/src/store.rs` 打开错误分级（锁定 / 权限 / 迁移失败 / 确证损坏），普通错误不再移动库文件；新增 `crates/core/src/recovery.rs`：只有确认损坏才先备份（主库 + WAL + SHM，逐个校验字节数）再改名并新建库，备份失败立即停止；`crates/core/src/link.rs` 重写为唯一链接规则（只允许 http/https，拒绝凭证、空主机、非法或越界端口、危险协议，支持 IPv6 字面量），保存、加载入索引与执行前共用同一规则；`crates/core/src/history.rs` 把「是否记历史」从前端移到 Rust |
| 2 职责与性能 | 别名编辑从「先删后建」改为 `alias_apply` 单事务（`AliasEdit`/`AliasEditOutcome`，冲突回滚并保留旧项）；索引重建拆成「只采平台数据 → 一次锁内读链接与别名 → 整体发布」，扫描期间的编辑不会被旧快照覆盖（`state::merge_commands`）；历史判定、链接复验、快捷键写入口收归 Rust（`settings_set` 拒绝写 `hotkey`）；图标改为 `IconCache` + `IconLimiter`（合并在途请求、容量 256、并发 4、输出 64×64），前端只请求可见行并预载 120px；新增 `hotkey_status` 暴露「持久化值 / 实际注册值 / 错误」；插件迟到事件按会话过滤 |
| 3 毛玻璃 UI | 主题（浅色 / 深色 / 跟随系统）与材质（玻璃 / 实色）分离为两套变量；原生材质由平台层决定：macOS `NSVisualEffectView`（`Effect::UnderWindowBackground` + 14px 圆角），Windows Acrylic，不支持或失败回退实色并填窗口底色；`prefers-reduced-transparency` / `prefers-contrast` 强制实色；`data-material` 未就绪时默认实色，避免首帧闪白；React 从 `App.tsx` 拆出 `useLauncher` 控制 hook 与 `SearchBar` / `ResultList` / `ResultRow` / `Footer` / `ToastStack` / `SettingsView` 视图组件；新增 `src/selection.ts` 把「哪条命令被执行」变成纯函数，视图替换不影响执行 |
| 4 回归与交付 | `scripts/latency-run.sh` 计数重写（预热单列、触发前建立基线、按显示编号配对、超时与遗漏单列、计数不符整轮作废）并新增 `--self-test`；新增 `scripts/residency-run.sh` 采样隐藏实例的常驻内存；新增 `scripts/display-guard.m/.sh` 与 `scripts/visible-guard.sh`：直接读取 WindowServer 的显示器、Space 归属与全屏窗口，作为「能否安全显示」的动态判据；新增 `scripts/capture-panel.sh` 按窗口 ID 截图；补齐 core/app 单测与前端单测 |
| 5 收尾实机修复 | 屏幕唤醒后实测暴露并修复：`show_window` 改为先 `window.show()`、再激活、再 `set_focus()`（否则激活时没有可见窗口，面板不进入活动 Space，WebView 不被合成）；`IconCache::subscribe` 首次请求返回 `None` 交给调用方自己提取（此前第一次请求也拿到 receiver，无人提取，所有图标请求永久挂起）；平台层图标用 64×64 画布重绘后再编码（此前只改逻辑尺寸，PNG 仍是 1024×1024）；前端图标排队不再被 `launcher://shown` 清空后丢失、`launcher://hidden` 清空时释放请求标记（`dropPendingIcons`）；新增 `shown_generation` 命令，前端订阅完成后补查「当前是否正在显示」，修复冷启动时 `launcher://shown` 丢失导致不聚焦、不上报就绪、不加载图标；`command_icon` 在 `FLICKDASH_DEBUG` 下输出提取诊断 |

### 11.2 自动检查结果（本轮实跑）

| 命令 | 退出码 | 结果 |
| --- | --- | --- |
| `npm test` | 0 | 21 项通过（新增 5 项选择/执行判定单测） |
| `npm run typecheck` | 0 | 通过 |
| `npm run build` | 0 | 最终版：JS 251.78 kB（gzip 78.80 kB）、CSS 13.07 kB（gzip 2.97 kB） |
| `npm run runtime:build` | 0 | `plugin-runtime/dist/runtime.cjs` 423.6 kB |
| `node scripts/build-example-plugin.mjs` | 0 | 生成 `plugins/hello-world` |
| `node plugin-runtime/test/smoke.mjs` | 0 | 通过 |
| `cargo test --workspace --offline` | 0 | 收尾后最终一轮 131 项通过（core 103、app 25、platform 3） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过 |
| `cargo test --release -p flickdash-core search_latency_over_ten_thousand_entries -- --nocapture` | 0 | 最终版实跑中位 6.93 ms、P95 11.71 ms（同日其他轮 6.61 / 8.16、6.98 / 11.34，均在预算内） |
| `cargo test --release -p flickdash-core empty_query_latency -- --nocapture` | 0 | 空查询中位 3.17 ms、P95 3.65 ms（新增用例：先测再决定是否优化克隆） |
| `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc -- -D warnings` | 0 | 通过：平台层在 Windows 目标上类型检查与 lint 干净（本机 rustup 缺失但已装该目标标准库） |
| `npm run app:build` | 0 | 最终版：`Flickdash.app` 4.45 MiB（4560 KiB）、`Flickdash_0.1.0_aarch64.dmg` 2.47 MiB（2,587,832 字节）、可执行文件 4,159,344 字节、包内 `runtime.cjs` 433,752 字节 |
| `bash scripts/latency-run.sh --self-test` | 0 | 计数逻辑 4 个用例全部通过（不显示任何窗口） |
| Release 自检 `FLICKDASH_SELFTEST=1`（最终版，隔离 `FLICKDASH_DATA_DIR`、`FLICKDASH_CLIPBOARD=memory`） | 0 | `SELFTEST OK`，133 条命令（131 应用 + 2 插件命令），插件链路 渲染→动作→剪贴板→Toast→no-view→存储 全通，`plugin runtime shut down`，`exit=0` |
| `git diff --check` | 0 | 无空白错误 |

### 11.3 修复前后的证据

| 问题 | 修复前 | 修复后 |
| --- | --- | --- |
| 数据库打开异常 | 任何打开错误都尝试移动主库与 WAL，锁冲突也会清空配置 | `StoreError` 分级；锁定/权限/迁移失败原库不动，只有 `quick_check` 确认损坏才备份恢复；core 单测覆盖「损坏库备份恢复」「只读库不动」「迁移失败不动」 |
| 快捷链接 | 允许含凭证的 URL，端口不校验，执行时直接交给系统 | `link.rs` 统一规则；`open_validated` 保证非法目标**零次**调用打开器（core 单测用计数器证明） |
| 别名编辑 | 前端先删后建，失败用标题回滚并吞错 | `alias_apply` 单事务；冲突回滚保留旧项；同命令不同拼写只保留一条（core 单测覆盖） |
| 索引发布 | 分段读链接与别名后整体替换，扫描期间的保存可能被旧快照覆盖 | 扫描只采平台数据，发布前一次锁内读取并合并；`state::merge_commands` 单测覆盖「扫描期间新增/删除」「非法链接不入索引」 |
| 执行入口 | 回车检查过期、点击直接执行，历史由前端决定 | 键盘与点击共用 `runResult`；`src/selection.ts` 纯函数决定可执行项；历史判定在 Rust，失败/计算器/清空历史不写回 |
| 图标开销 | 同步提取阻塞 IPC 主线程，面板一显示就卡 | `IconCache`（合并在途、容量上限 256）+ `IconLimiter`（并发 4）+ 64×64 输出；前端只请求可见行 |
| 延迟脚本计数 | 预热混入、触发错位、30 次请求收到 31/32 条无法一一对应 | 预热单列、触发前基线、按显示编号配对、超时与遗漏单列、计数不符整轮作废；`--self-test` 用合成日志验证四种情形 |
| 材质与主题 | 无材质概念 | 主题与材质分离；原生材质失败、减少透明度、高对比度均回退实色；材质状态由 `panel_material` 暴露给界面 |
| 显示与激活顺序（收尾） | 先 `activate_self()` 再 `window.show()`：内建屏唤醒后 30/30 全部「not reported」，面板留在内建屏 Space 但不成为活动 Space，WebView 不被合成 | 先 `window.show()` → `activate_self()` → `set_focus()`；随后 30/30 有效（中位 22.9 / 23.2 ms，P95 29.1 / 29.2 ms），窗口回读 `layer=5 bounds=-1116,278,720,461 spaces=169` |
| 图标缓存订阅契约（收尾） | `subscribe` 对第一次请求也返回 receiver，却没有任何人提取 → 所有 `command_icon` 永久等待，界面只有占位字母 | 第一次请求返回 `None` 由调用方提取，后来的请求才等待；单测补「空结果也会唤醒等待者」；`FLICKDASH_DEBUG` 日志出现 `icon app:… extracted (… bytes)` |
| 图标像素尺寸（收尾） | `setSize(64×64)` 只改逻辑尺寸，PNG 仍是 1024×1024 | `NSImage` 64×64 画布 + `drawInRect` 重绘后编码；平台单测断言 PNG 魔数与宽高 ≤256；实测 64×64、每枚约 11–19 KB |
| 图标请求排队（收尾） | 首屏观测早于或穿插在 `launcher://shown` 时队列被清空，`iconRequests` 标记又不释放 → 之后永远不再请求 | `shown` 不再丢弃已排队请求；`hidden` 用 `dropPendingIcons` 清空时同步释放标记；`final2-*.png` 八个可见应用全部显示真实图标 |
| 冷启动漏接 `launcher://shown`（收尾） | 显示发生在 WebView 尚未装好监听时：事件丢失 → 输入框不聚焦、不上报就绪、图标不加载。诊断（触发器就绪后 0 ms 触发）4/4 无上报，延时 0.5 s / 1.0 s 均正常；`capture-panel.sh` 也因此偶发截到占位图标 | 新增 `shown_generation` 命令：前端在事件订阅完成后补查当前显示编号，走同一个 `handleShown` 并按编号去重；同一诊断 0 ms 触发 5/5 上报（73.7–141.4 ms，含 WebView 启动）；最终版 3 轮 30 次与 100 次连呼全部为 30/30、100/100 有效 |

### 11.4 本轮性能与体积

| 指标 | 本轮实测 | 目标 |
| --- | --- | --- |
| 1 万条本地匹配（Release） | 最终版中位 6.93 ms、P95 11.71 ms（同日其他轮 6.61 / 8.16、6.98 / 11.34） | P95 ≤ 20 ms，达标 |
| 1 万条空查询（Release，新增用例） | 最终版中位 3.17 ms、P95 3.65 ms | 无需优化克隆路径 |
| 面板显示到可输入（Release，测试触发器，30 次，最终版） | 3 轮均为 30/30 有效：①中位 30.0 / P95 40.6 / max 48.8 ms；②27.1 / 34.6 / 36.5 ms；③29.2 / 46.2 / 50.1 ms | P95 ≤ 50 ms，达标 |
| 100 次连续呼出/收起（最终版，测试触发器） | 100/100 有效：中位 28.1 / P95 39.8 / max 53.6 ms，无超时、无输入未就绪 | 达标 |
| 冷启动首呼（触发器就绪后立即显示，最终版，5 次） | 5/5 上报：73.7–141.4 ms（含 WebView 首次加载，单列，不计入稳态 P95） | 记录用，不设目标 |
| 同日演进轮次（同一 Release 谱系，30 次） | 激活顺序修复后（图标未推迟）：30/30，22.9 / 29.1 与 23.2 / 29.2；图标 64 px 后未推迟：30/30，31.7 / 49.5 与 26.7 / 37.2；推迟到就绪后（build 5）：30/30，27.0 / 41.6，另有两轮因显示次数与请求数不符被脚本作废、未发布统计 | 作废轮不计入 |
| 主安装包 DMG | 2.47 MiB（2,587,832 字节） | ≤ 15 MB，达标 |
| 安装后 App | 4.45 MiB（4560 KiB） | 达标 |
| 可执行文件 | 4,159,344 字节 | 达标 |
| 插件运行时（随包） | 433,752 字节（424 kB），包内路径 `Contents/Resources/plugin-runtime/runtime.cjs` | 主包不捆绑 Node.js |
| 隐藏驻留 RSS（M1.1 Release，30 分钟整段） | 60 个样本：均值 42.2 MiB / 峰值 79.3 MiB；81 MiB → 约 58 MiB → 约 13 MiB，全程单调下降 | 无持续增长，达标 |
| 隐藏期间的子进程 | 采样全程无 Node 子进程 | 插件按需启动 |

### 11.5 待验与原因

| 项目 | 状态 | 原因 |
| --- | --- | --- |
| 毛玻璃 / 实色、浅色 / 深色对照（窗口级截图） | **已通过**（macOS 实机，2026-12-20 收尾） | `src-tauri/target/m11-shots/final2-glass-light.png`、`final2-glass-dark.png`、`final2-solid-light.png`、`final2-solid-dark.png`：窗口 `layer=5 bounds=-1116,278,720,461 spaces=169`，只在内建屏；玻璃半透明、实色不透明，选中行/边框/底部提示与真实图标均正常。仍属静态截图，未做拖动/滚动/输入法动态录证 |
| 面板显示到可输入 P95（新计数脚本，Release） | **已通过**（测试触发器口径） | 最终版 3 轮均 30/30 有效：P95 40.6 / 34.6 / 46.2 ms，中位 30.0 / 27.1 / 29.2 ms；100 次连呼 100/100：P95 39.8 ms、中位 28.1 ms。前置条件：内建屏为活动显示器且未休眠（见 11.8） |
| 冷启动首呼（WebView 尚未就绪时显示） | **已修复并实测** | 修复前 4/4 丢事件；修复后 5/5 上报（73.7–141.4 ms）。此为启动瞬间的一次性窗口，不计入稳态 P95 |
| 真实物理热键 P95 | 待验 | 合成按键无法触发系统全局热键，需人工按压 |
| 插件运行及退出一分钟后的进程树 / RSS | 部分：自检结束后复查无残留 | selftest 结束（`plugin runtime shut down`）后用 `pgrep -fl` 查 flickdash 与 runtime.cjs 均无残留；未做「运行插件 → 退出 → 一分钟」的连续 RSS 采样 |
| 连续搜索、面板可见时 RSS | 待验 | 需要往 WebView 注入真实键盘/文本输入（合成按键进不了 WebView），本轮未采 |
| Windows NSIS/MSI 安装包与 Acrylic 材质 | 待验 | 本机无 Windows 运行环境与实机（平台层 `--target x86_64-pc-windows-msvc` 的 clippy 已通过） |

### 11.6 下一步

1. 人工按一次真实热键（并重复 10–30 次），确认跨应用呼出与真实口径 P95；顺带复核输入法选词与 Esc 还原。
2. 有 Windows 环境时跑平台层 clippy 与 NSIS/MSI 构建，做一次实机交互与 Acrylic 对照。
3. 视需要补测：面板可见时 RSS、连续搜索、插件运行→退出一分钟的 RSS/进程树、动态拖动/滚动录证。
4. 收集 3～5 个可信 Raycast 插件做兼容验证（M1.1 之后仍属 M1 范围，不进入 M2）。

无需人工在场的机器可执行任务另列在 [机器可执行任务清单](NEXT_TASKS.md)：安全收紧（插件 `System.open`、设置白名单、Node 解析、插件存储配额、schema 迁移）、平台层可单测部分（Windows 路径/`.lnk`/焦点、macOS 本地化名、拼音匹配、图标缓存失效）、插件运行时补全（Form/Grid、偏好、动作单测、安装启用卸载、兼容夹具）、前端质量（`pluginTree` 与 `useLauncher` 纯逻辑单测、SettingsView 拆分、对比度检查）、工程化（CI 触发器与检查步骤、rustfmt、真图标、性能报告、托盘代码、IPC 一致性）与 M2 前置建模。

### 11.7 动态 Space 守卫与真实一轮计数（本轮追加）

**守卫**（`scripts/display-guard.m` + `scripts/display-guard.sh` + `scripts/visible-guard.sh`）：用 clang/ObjC 直接读 WindowServer（`CGSMainConnectionID` / `CGSGetActiveSpace` / `CGSCopyManagedDisplaySpaces` / `CGSCopySpacesForWindows`）并枚举覆盖整屏的窗口，得到的是 Space 归属而非几何推断。本机当前事实：

```
display=3 name="DELL U2720QM" uuid=DCB8E63F-… bounds=0,0,1920,1080 main=1 builtin=0 mirrored=0
display=1 name="Built-in Retina Display" uuid=37D8832A-… bounds=-1512,0,1512,982 main=0 builtin=1 mirrored=0
active_space=1
space=1   display="DCB8E63F-…" current=1 fullscreen=0      ← DELL 当前 Space
space=169 display="37D8832A-…" current=1 fullscreen=0      ← 内建屏当前 Space
window_count=30（无窗口覆盖整屏 → 主屏当前没有全屏窗口）
```

守卫给出两档结论：`mode=hidden-on-builtin`（用户在看别的显示器，面板落在内建屏 Space、不被合成、用户看不到也测不到）与 `mode=visible-on-builtin`（用户正在看内建屏，面板只显示在内建屏上，可测量可截图）。任一前提不成立（找不到内建屏、内建屏是主屏、镜像、主屏有全屏窗口）直接拒绝。`latency-run.sh` 与 `capture-panel.sh` 已接入守卫；显示后再回读一次窗口自身 Space：必须落在内建屏 Space 且不在主屏任何 Space，越界或不属于内建屏立即 `kill` 并退出。

**真实一轮（Release，`FLICKDASH_TEST_CONFIRM=1 FLICKDASH_LATENCY_BIN=src-tauri/target/release/flickdash bash scripts/latency-run.sh 30`）**：守卫判定 `hidden-on-builtin`，脚本仍按要求跑完并如实作废：

- 记录 31 次显示 = 预热 1 + 采样 30，与请求一致；窗口回读 `app_window=28385 … bounds=-1116,278,720,461 spaces=169`（完全在内建屏、Space 169，不在主屏 Space 1）。
- 结果：预热「not reported」，30 个采样编号全部列为 `shows without any report (timeout): 2 … 31`，`valid samples: 0 of 30`，`round invalidated: no valid sample`，不发布中位数/P95。
- 原因已定位：面板所在 Space 不是活动 Space，WebView 不被合成，`requestAnimationFrame` 不触发，就绪探测既不成功也不超时上报——是「测量不可得」，不是「面板慢」。这同时验证了新版计数的四条规则在真实运行里生效（预热单列、编号配对、超时单列、无有效样本即作废）。

**窗口级截图**：`screencapture -x -l <窗口ID>` 返回 `could not create image from window`，同样因为窗口不在活动 Space（未被合成）。截图与延迟采样只差一个条件：把内建屏切为活动显示器（用户点一下内建屏即可），守卫随即变为 `visible-on-builtin`，两条命令无需改动即可直接跑。

**追加排查（为什么没被合成）**：`display-guard.sh` 现在同时回读 `active=` / `asleep=`。命中时两块屏幕均为 `asleep=1 active=0`——整机处于休眠，WindowServer 不合成任何窗口，与「窗口落在哪个 Space」无关。守卫据此直接以 `the built-in display is asleep` 拒绝显示。结论：内建屏可以测；缺的只是屏幕亮着、有人在场的时机。

**隐藏模式下的窗口级实拍**（不需要活动 Space，供参考）：窗口回读 `layer=5 bounds=-1116,278,720,461 spaces=169`，完整落在内建屏可用区域内（内建屏 `-1512,0,1512,982`）。

### 11.8 收尾：屏幕唤醒后的实机验收（最终版，2026-12-20 20:00–20:20）

**前置事实**。11.7 的「30/30 超时」有两个独立原因：一是内建屏当时不在活动 Space，二是两块屏都处于 `asleep=1 active=0`（整机休眠，WindowServer 不合成任何窗口）。用户提醒「不是已经把内建屏设成不熄灭了吗」后核查：Amphetamine 的会话只有 `PreventUserIdleSystemSleep`（系统不睡），没有 `PreventUserIdleDisplaySleep`；`pmset -g` 显示 `sleep 0`、`displaysleep 30`。临时用 `caffeinate -d -u -t 3600`（约 19:36 启动，20:36 自动结束，不改系统设置）保持显示器唤醒后，`display-guard.sh` 回读两块屏均 `active=1 asleep=0`，`visible-guard.sh` 给出 `mode=visible-on-builtin`。Amphetamine 里取消「Allow display to sleep」或改用 `caffeinate -d -u` 也可达到同样效果；`pmset displaysleep 0` 会改系统设置，未使用。

**屏幕醒来后仍全部「not reported」的根因**：`show_window` 先 `activate_self()` 再 `window.show()`——激活时应用还没有可见窗口，激活无处可去，面板留在内建屏 Space 169 却不成为活动 Space，WebView 不被合成，rAF 与焦点都到不了。改为「先 `window.show()` → `activate_self()` → `set_focus()`」后第一轮即 30/30，窗口回读 `layer=5 bounds=-1116,278,720,461 spaces=169`。`activate_self` 之前只动应用激活、不改显示器配置。

**图标不显示的三层原因（逐层实测）**：

1. `IconCache::subscribe` 对第一次请求也返回 receiver，但没有任何一方执行提取，所有 `command_icon` 永久挂在等待上。改为第一次请求返回 `None` 由调用方提取、后续请求才等待；单测同步更新。
2. 平台层 `application_icon` 的 `setSize(64×64)` 只改逻辑尺寸，PNG 实际仍为 1024×1024。改为 64×64 画布 `drawInRect` 重绘后编码，平台单测断言 PNG 签名与宽高 ≤256；`FLICKDASH_DEBUG` 日志显示每次提取为 `64×64` 约 11–19 KB。
3. 前端图标排队：首屏 `IntersectionObserver` 回调早于 `launcher://shown` 到达时，已入队请求被 `pendingIcons.current = []` 清掉，而 `iconRequests` 标记仍在，之后永远不再请求。改为 `shown` 不清队列、`hidden` 用 `dropPendingIcons()` 清空时同步释放标记。第三次截图验证时日志出现 11 条 `icon app:… extracted`，八个可见应用全部为真实图标。

**冷启动最后一个竞态（诊断 → 修复 → 复测）**：`capture-panel.sh` 偶发截到占位图标、`latency-run.sh` 偶发预热「not reported」。诊断脚本在测试触发器就绪后以不同延迟触发首次显示：0 ms × 4 次全部无上报；0.5 s × 3、1.0 s × 3 全部正常。原因是 `launcher://shown` 在 WebView 订阅事件之前发出即丢失（Rust 的测试触发器比页面 JS 早就绪）。修复：新增 Tauri 命令 `shown_generation`，前端在 `Promise.all(subscriptions)` 之后补查「当前是否正在显示」，若在显示则以同一 `handleShown` 处理并按编号去重。复测 0 ms × 5 次 5/5 上报：141.4 / 73.7 / 106.4 / 97.1 / 113.9 ms（含 WebView 首次加载，属冷启动单列数据）。修复后 `capture-panel.sh` 立即触发也稳定得到 `ready in 74.9 ms for show 1` 与 11 枚图标。

**最终版实测（Release，测试触发器口径，窗口只在内建屏）**：

| 轮次 | 有效样本 | 中位 | P95 | max | 原始日志 |
| --- | --- | --- | --- | --- | --- |
| 第 1 轮 | 30 / 30 | 30.0 ms | 40.6 ms | 48.8 ms | `latency.zEnZZC9v` |
| 第 2 轮 | 30 / 30 | 27.1 ms | 34.6 ms | 36.5 ms | `latency.uE6F6U69` |
| 第 3 轮 | 30 / 30 | 29.2 ms | 46.2 ms | 50.1 ms | `latency.OwH12TdN` |
| 100 次连续呼出/收起 | 100 / 100 | 28.1 ms | 39.8 ms | 53.6 ms | `latency.j9XPzn4t` |

三轮 30 次的预热均正常上报（87.5 / 88.8 / 82.3 ms），全部样本按显示编号配对，无超时、无输入未就绪、无作废。P95 目标 ≤50 ms 达标；max 偶尔略超 50 ms（单点 50.1 / 53.6 ms）如实记录。100 次连呼全程约 22.5 秒（含启动与收尾），结束后 `pgrep -fl 'flickdash|runtime.cjs'` 无残留。

**窗口级截图（最终版，`screencapture -x -l`，仅内建屏）**：`src-tauri/target/m11-shots/final2-glass-light.png`、`final2-glass-dark.png`、`final2-solid-light.png`、`final2-solid-dark.png`。观感：玻璃为半透明灰白/深灰蓝面板，带 14px 圆角、细边框与柔和阴影；实色为不透明白/深灰；选中行为浅蓝/深蓝；底部快捷键提示克制；应用图标为真实图标且尺寸统一（64 px 源图缩到 30 px）。静态截图只能说明这些可见项，拖动、滚动、输入法候选窗等动态观感未录证。

**收尾后的架构复查**：

- 核心业务仍全在 Rust：图标合并/限流/缓存、就绪判定、显示编号、历史与激活规则均不在 React；本轮新增的 `shown_generation` 只是在 `commands.rs` 暴露既有状态，未把业务搬回前端。
- 平台差异仍只在 `crates/platform`（图标的 AppKit 重绘在 `macos.rs`）；`crates/core` 无 Tauri 依赖，本轮未改 core 公共 API，103 项 core 测试继续全过。
- UI 仍可独立替换：`useLauncher` 通过 `LauncherController` 暴露 `icons`、`requestIcon` 等状态/动作，`ResultList`/`ResultRow` 只接属性和回调；本次图标与就绪修复都在控制层与 IPC 边界，视图组件无需改动。
- 性能优先：图标请求全部推迟到 `report_ready` 之后才发出（先 `iconsReady = true` 再 `flushIcons()`），不再与呼出关键路径争用；`command_icon` 仍为 `async` + `spawn_blocking` + 并发 4 + 缓存 256。
- 新的潜在风险：`shown_generation` 让「启动瞬间显示」也能上报，其耗时包含 WebView 加载（73.7–141.4 ms），属冷启动单列数据，不应与稳态 P95 混算；`FLICKDASH_DEBUG` 下的图标日志包含 bundle id，仅诊断时开启。

### 11.9 五项核心能力离线适配收口（2026-12-23）

全部改动保持默认开关关闭，测试仅使用合成数据、内存后端与 `tempdir`，未触碰真实剪贴板、用户目录、系统 Keychain 或真实窗口。

| 能力 | 代码与离线单测 | 主要改动 | 待人工真机验收 |
| --- | --- | --- | --- |
| 剪贴板历史（监听与粘贴） | **已通过** | 新增 `src-tauri/crates/platform/src/clipboard.rs`（`ClipboardBackend`、`MemoryClipboardBackend`、`SystemClipboardBackend` 默认禁用、`ClipboardMonitor` 防自回声与大小上限脱敏）；`src-tauri/src/tools.rs` 新增 `poll_clipboard_with_privacy`（仅在启用且未暂停时入库，不输出正文） | macOS/Windows 真实剪贴板变化监听、跨应用粘贴、敏感应用排除实测 |
| 文件搜索（授权目录真实扫描） | **已通过** | `src-tauri/crates/core/src/files.rs` 新增 `scan_authorized_dirs`（仅遍历 `AuthorizedRoots`，防 `..` 与符号链接逃逸，遵守 `IgnoreRules`、深度与条目上限）及 `tempdir` 单测；`src-tauri/src/tools.rs` 新增 `scan_real_if_authorized`（未配置授权目录时不触碰磁盘） | 真实用户授权目录扫描性能与权限弹窗 |
| 窗口管理（macOS/Windows 薄适配） | **已通过**（macOS/Windows 编译与 Clippy） | `src-tauri/crates/platform/src/window_ops.rs` 新增 `NativeWindowInfo`、`list_windows`、`set_window_bounds` 及双端薄适配（macOS `AXUIElement` 占位、Windows `SetWindowPos`），默认 `enabled=false` 拒绝执行 | macOS Accessibility 授权后真实移动窗口、Windows 实机 `SetWindowPos` |
| 系统凭证库（Keychain/Credential Manager） | **已通过**（双端编译与离线单测） | `src-tauri/crates/platform/src/keyring.rs` 保留 `MemoryKeyringStore` 默认测试后端，完善 Windows `os_backend` 门控与目标名/错误脱敏 | macOS Keychain 与 Windows Credential Manager 真实读写与授权弹窗 |
| 浏览器实时标签页（扩展与宿主安装器） | **已通过** | `browser-extension/background.js` 补齐 `activateTab` 聚焦窗口；新增 `src-tauri/crates/platform/src/browser_host.rs`（支持 Chrome/Edge/Brave/Arc/Vivaldi/Firefox 的 macOS/Windows 路径表、manifest 生成/安装/卸载与非法路径拒绝） | 加载扩展到浏览器、Native Messaging 真实通信与 `listTabs`/`activateTab`/`closeTab` |

**本轮验证命令与结果**：
- `cargo test -p flickdash-platform --offline -- --test-threads=1`：95/95 通过
- `cargo test -p flickdash-core --offline scan_authorized_dirs_respects_rules_limits_and_symlink_escape`：通过（全量 core 中 `index::pinyin::tests::generic_pinyin_search_budget` 在并发 debug 构建下抖动 89 ms / 80 ms 预算）
- `cargo test -p flickdash --lib --offline -- --test-threads=1`：74/74 通过
- `cargo clippy --workspace --all-targets --offline -- -D warnings`：通过
- `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline -- -D warnings`：通过
- `npm test`：264/265 通过（`src/fileSearch.test.mjs` 并发抖动，单独复测 18/18 通过，中位 9.26 ms / P95 10.62 ms）
- `npm run typecheck`、`npm run build`、`npm run check:ipc`（61/61 命令，25 类型）、`npm run check:contrast`（310/310 AA）、`git diff --check`：全部通过

### 11.10 Raycast `.rayconfig`（`RAYCFG3`）离线解密与映射（2026-12-23）

- 已在 `docs/THIRD_PARTY.md` 登记并引入 `scrypt` (`0.11.0`)、`aes-gcm` (`0.10.3`)、`flate2` (`1.1.11`)。
- 在 `src-tauri/crates/core/src/raycast_import.rs` 独立实现：
  - `RAYCFG3\n` 线格式解析与 `header`（上限 1 MB）/ `payload`（上限 512 MB）限长 gzip 解压；
  - `schemaVersion == 3`、16 字节 hex `iv` / `salt` 校验；
  - `scrypt(N=16384, r=8, p=1, dkLen=32)` 密钥派生（用后清零）与 `AES-256-GCM`（16 字节 nonce）认证解密；
  - `quicklinks` 支持 `{Query}` → `{argument}` 归一化与 `openWithPlatforms` 对象形态读取；
  - 错误口令与损坏容器返回清晰错误（`InvalidPassphrase` / `CorruptArchive`）且不泄露口令；无口令仍返回 `EncryptedArchive`。
- 验证：
  - `cargo test -p flickdash-core --offline raycfg3 -- --test-threads=1`：3/3 通过
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：通过
  - `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline -- -D warnings`：通过
  - 真实 `.rayconfig` 导出文件与两端 GUI 导入流程：**待人工真机验收**

**极简真机人工验收清单**：
1. **剪贴板**：开启开关并复制一段合成文本 → 打开剪贴板历史能看到条目；切换到排除应用复制 → 不入库。
2. **文件搜索**：添加测试授权目录 → 搜索命中目录内文件，不包含 `node_modules` 或越界符号链接。
3. **窗口管理**：授予辅助功能权限后执行左半屏/居中 → 目标窗口准确贴合当前显示器工作区。
4. **凭证库**：显式启用 `FLICKDASH_SECRET_STORE=system` 写入并读回测试键 → 重启后仍可读回，日志无明文。
5. **浏览器标签页**：安装宿主清单并加载 `browser-extension/` → 面板可列出、切换并聚焦、关闭测试标签页。

### 11.11 并行模块补齐与离线收口（2026-12-23）

本轮通过 4 个并行子 Agent 完成核心逻辑、桥接骨架与单测，默认安全开关（真实权限、真实剪贴板、真实窗口、托盘 `tray`、`FLICKDASH_SECRET_STORE=system`、浏览器扩展加载）均保持关闭。

- **窗口管理（子 Agent A）**：
  - `src-tauri/crates/core/src/window_layout.rs` 补齐 `Restore` 与三分屏（`LeftThird` / `CenterThird` / `RightThird` / `FirstTwoThirds` / `LastTwoThirds`），并预留 `HOTKEY_COMMAND_IDS`（共 18 个命令 ID）。
  - `src-tauri/src/window_bridge.rs` 新增 `WindowCommandDescriptor`、`list_window_layout_commands`、`compute_layout`、`apply_layout_command_id`。
- **剪贴板体验（子 Agent B）**：
  - `src-tauri/crates/core/src/clipboard.rs` 新增 `ClipboardContentType`、`classify_text`、`ClipboardEntry::content_type`、`filter`、`toggle_pinned`、`pinned_count`/`unpinned_count`、`clear_unpinned`/`clear_all`、`RetentionPolicy::is_valid`。
  - 前端 `src/components/ClipboardHistory.tsx` 与 `src/clipboardHistory.test.mjs` 补齐类型分类、筛选与可选 props（向下兼容）。
- **菜单栏/系统托盘（子 Agent C）**：
  - `src-tauri/src/tray.rs` 新增 `MenuBarExtraNode`（`Item` / `Submenu` / `Section` / `Separator`）、`MenuBarExtraDescriptor`、`TrayMenuTreeItem`、`MenuBarExtraEvent`、`menu_bar_item_id`、`parse_menu_bar_event_id`、`dispatch_menu_bar_event`、`map_menu_bar_extra`。
- **浏览器桥接与抖动排查（子 Agent D）**：
  - `src-tauri/src/browser_tabs.rs` 新增 `BrowserTabSnapshot`、`find_tab`、`snapshot`、`replace_tabs` 及异常/空响应/断开降级单测。
  - 新建 `plugin-runtime/src/browserExtension.js` 与 `plugin-runtime/src/browserExtension.test.mjs`；主 Agent 已在 `plugin-runtime/src/api.js` 接线 `createBrowserExtensionBridge` 用于 `BrowserExtension` 与 `getFrontmostBrowserTab`。
  - 排查确认 `generic_pinyin_search_budget` 与 `src/fileSearch.test.mjs` 的偶发抖动源于并发测试时的 CPU/GC 抢占，单独串行均通过，未削弱阈值。

**本轮验证结果**：
- **已通过**：
  - `cargo test -p flickdash-core --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1`：`418 passed; 0 failed`（集成测试 `fuzz_and_chaos`：`6 passed; 0 failed`）
  - `cargo clippy --workspace --all-targets --offline --manifest-path src-tauri/Cargo.toml -- -D warnings`：通过（0 警告）
  - `node --test src/clipboardHistory.test.mjs src/fileSearch.test.mjs plugin-runtime/src/browserExtension.test.mjs`：`35 passed; 0 failed`
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:contrast && git diff --check`：全部通过（65 个 IPC 命令对齐，310 组对比度通过）
- **沙盒限制失败（待本地/非沙盒复跑）**：
  - `cargo test --workspace --offline --manifest-path src-tauri/Cargo.toml -- --test-threads=1`：`flickdash` 单测 `79 passed; 1 failed`，唯一失败项 `oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server` 因沙盒禁止绑定 loopback 端口报 `PermissionDenied`。
- **待共享入口接线与待真机验收**：
  - 共享入口待接线：`window_bridge`（`commands.rs`/`state.rs`/`lib.rs`）、`tray` 的 `MenuBarExtra` 渲染与事件转发（`lib.rs`/`tray.rs` `tray` feature）、剪贴板新筛选/清空参数（`tools.rs`/`commands.rs`/`src/App.tsx`）、以及将 `BrowserTabSession` 挂入共享 `AppState`（替换 `src-tauri/src/plugin.rs:546` 的占位新建）。
  - 待真机验收：真实权限、真实剪贴板、真实窗口移动/还原、系统钥匙串（`FLICKDASH_SECRET_STORE=system`）、浏览器扩展加载及 Windows 实机验证。

### 11.12 国际化（i18n）基础设施与最小试点（2026-12-23）

- **词典与注册表**：
  - 新建 `src/locales/zh-CN.json`（基准语言）与 `src/locales/en-US.json`，按模块分层点分命名，统一 `{name}` 占位符。
  - 新建 `src/locales/index.ts`，维护 `SUPPORTED_LOCALES`、`LOCALE_FALLBACKS`（如 `zh-HK` → `zh-CN` → `en-US`）与 `MessageKey` 类型推导。
- **极简运行时与强校验**：
  - 新建 `src/i18n.ts`，提供 `t()`、`getLocale()`、`getLocalePreference()`、`setLocale()`、`resolveLocale()`、`getFallbackChain()`、`subscribeLocale()` 与 `useI18n()`，零重型第三方依赖。
  - 新建 `scripts/check-i18n.mjs` 并在 `package.json` 添加 `check:i18n`，校验键集合与占位符一致。
  - 新建 `src/i18n.test.mjs`，覆盖 `system` 解析、回退链、占位符插值与缺失键降级。
- **最小试点接入**：
  - `src/settings.ts` 新增 `LOCALE_SETTING = "appearance.locale"`（直接复用既有 SQLite 键值表，未改 Rust 代码）。
  - `src/components/SearchBar.tsx` 接入 `search.ariaLabel`。
  - `src/components/settings/GeneralPage.tsx` 新增界面语言切换（`system` / `zh-CN` / `en-US`）并迁移外观/搜索文案。
  - `src/components/SettingsView.tsx` 接入语言偏好读写并迁移侧栏分类、分组与页头文案。
- **Rust 侧约定**：
  - 核心与平台层保持返回稳定 ID 或错误码，由前端用 `t()` 映射展示文案，不在 Rust 层拼装面向用户的多语言句子。
- **文档约束**：
  - 已在 `AGENTS.md` 新增「国际化（i18n）约定」小节。
- **后续分批迁移计划**：
  1. 批次 1：设置其余子页（`HotkeyPage`、`AliasesPage`、`LinksPage`、`HistoryPage`、`PrivacyAndFilesPage`、`ImportPage`、`AboutPage`）与 `src/settings.ts` 校验文案。
  2. 批次 2：主面板高频视图（`Footer`、`ResultRow`、`ClipboardHistory`、`WindowLayoutView`、`SnippetsView`、`BookmarksView`、`FileSearch`）。
  3. 批次 3：扩展商店、插件管理与错误码映射（`ExtensionStoreView`、`PluginManager`、`PluginView`、`ConfirmDialog`、`ToastStack`）。

### 11.13 国际化（i18n）设置子页与核心面板迁移（2026-12-23）

- **已完成迁移**：
  - 设置全系子页：`Controls.tsx`、`HotkeyPage.tsx`、`AliasesPage.tsx`、`LinksPage.tsx`、`HistoryPage.tsx`、`AboutPage.tsx`、`ImportPage.tsx`、`PrivacyAndFilesPage.tsx`，以及 `SettingsView.tsx` 中的提示/错误文案。
  - 校验与核心面板：`src/settings.ts`、`src/App.tsx`、`src/components/Footer.tsx`、`src/components/ResultRow.tsx`、`src/components/ConfirmDialog.tsx`、`src/components/LocalTools.tsx`、`src/hooks/useLauncher.ts`、`src/pluginTree.ts`。
  - 词典规模：243 个对齐键（`src/locales/zh-CN.json` 与 `src/locales/en-US.json`）。
- **测试修复**：
  - Node 24 默认 `navigator.language` 为 `en-US`，已在 `src/pluginTree.test.mjs`、`src/settings.test.mjs` 与 `src/viewsRender.test.mjs` 中显式设置 `setLocale("zh-CN")` 并为 `viewsRender.test.mjs` 的 `loadTsx` 补充 `../i18n` mock。
- **验证结果**：
  - `npm run check:i18n`：通过（`2 locales, 243 keys aligned`）
  - `node --test src/pluginTree.test.mjs src/settings.test.mjs src/viewsRender.test.mjs src/i18n.test.mjs`：`58/58` 通过
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:contrast && git diff --check`：全部通过
  - `npm test` 全量并发下 `src/fileSearch.test.mjs` 出现已知并发 CPU 抖动（27.37 ms / 20 ms 预算），其余均通过。
- **待继续迁移**：
  - `src/components/FileSearch.tsx`、`src/components/ImportView.tsx`、`src/components/WindowLayoutView.tsx`、`src/components/ClipboardHistory.tsx`、`src/components/SnippetsView.tsx`、`src/components/ExtensionStoreView.tsx`、`src/components/PluginPreferences.tsx`、`src/components/PluginView.tsx`、`src/components/PluginManager.tsx`。

### 11.14 国际化（i18n）插件管理与扩展商店迁移（2026-12-23）

- **已完成迁移**：
  - `src/components/PluginManager.tsx`、`src/components/ExtensionStoreView.tsx`。
  - 词典规模：283 个对齐键（`src/locales/zh-CN.json` 与 `src/locales/en-US.json`）。
- **验证结果**：
  - `npm run check:i18n`：通过（`2 locales, 283 keys aligned`）
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:contrast && git diff --check`：全部通过
- **待继续迁移（剩余 7 个带 `loadTsx` 渲染单测的视图）**：
  - `FileSearch.tsx`、`ImportView.tsx`、`WindowLayoutView.tsx`、`ClipboardHistory.tsx`、`SnippetsView.tsx`、`PluginPreferences.tsx`、`PluginView.tsx`。
  - 迁移时需同步在 `src/viewsRender.test.mjs`、`src/pluginPreferences.test.mjs`、`src/pluginViewRender.test.mjs` 的 `loadTsx` mock 中注入 `../i18n`。

### 11.15 国际化（i18n）前端全量迁移收口（2026-12-23）

- **已完成全部剩余 7 个视图迁移**：
  - `src/components/ClipboardHistory.tsx`、`src/components/SnippetsView.tsx`、`src/components/WindowLayoutView.tsx`、`src/components/PluginPreferences.tsx`、`src/components/PluginView.tsx`、`src/components/FileSearch.tsx`、`src/components/ImportView.tsx`。
  - 同步更新 `src/viewsRender.test.mjs`、`src/clipboardHistory.test.mjs`、`src/snippetsView.test.mjs`、`src/windowLayoutView.test.mjs`、`src/importView.test.mjs`、`src/pluginPreferences.test.mjs`、`src/pluginViewRender.test.mjs` 的 `../i18n` mock 并显式固定 `setLocale("zh-CN")`。
- **词典与规范覆盖**：
  - 词典规模：**515 个对齐键**（`src/locales/zh-CN.json` 与 `src/locales/en-US.json`）。
  - `src/` 除词典、测试、双语搜索关键词（`SettingsView.tsx:110-118`）、1 条注释及 1 条后端错误匹配（`ImportPage.tsx:111`）外，已无硬编码中文 UI 文案。
- **验证结果**：
  - `npm run check:i18n`：通过（`2 locales, 515 keys aligned`）
  - `node --test`（10 个受影响测试文件）：`126/126` 通过
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:contrast && git diff --check`：全部通过

### 11.16 国际化（i18n）Rust 侧错误码化收口（2026-12-23）

- **背景**：前端已在 11.12–11.15 完成全量迁移后，Rust 侧仍存在约 104 处用户可见中文（core 错误 44 处、Tauri 错误 44 处、`Notice` 12 处、托盘菜单 4 处）。按 AGENTS.md 约定全部收口为稳定 ID / 错误码。
- **Rust 核心（`src-tauri/crates/core/src/`）**：
  - 全部 `#[error("中文")]` 与 `Err("中文")` 改为稳定错误码：`error.secret.*`、`error.link.*`、`error.setting.*`、`error.snippet.*`、`error.storage.*`、`error.oauth.*`、`error.target.*`、`error.import.*`。
  - `window_layout.rs`：删除中文 `LayoutCommand::title()`，只保留 `as_str()` 稳定 ID；测试改为 `commands_are_addressable_by_id`。
  - `clipboard.rs`：图片预览尺寸改为稳定键 `clipboard.imageSize`。
- **Tauri 层（`src-tauri/src/`）**：
  - 144 个 `error.*` 错误码，覆盖 `error.plugin.*`、`error.prefs.*`、`error.import.*`、`error.database.*`、`error.clipboard.*`、`error.snippet.*`、`error.listing.*`、`error.alias.*`、`error.link.*`。
  - `lib.rs`：`Notice { title, message }` 改为 `Notice { code, detail }`，共 5 个 `notice.*` 码（`notice.hotkey_unavailable` 等）。
  - `state.rs`：`builtin_commands()` 的标题/描述改为 `builtin.<id>.title` / `builtin.<id>.description`；中文短语保留在 `keywords` 中以保证中文搜索仍可命中。
  - `plugin.rs`：确认框默认标题/按钮置空，由前端 `t("common.confirm")` / `t("common.cancel")` 接管。
  - `tray.rs`：新增 `LOCALE_SETTING = "appearance.locale"`、`menu_model(locale)`、`tray_locale(stored)`、`rebuild(app)`；托盘菜单按 `zh` / 其他语言出中英文（原生菜单不经过 WebView，是 Rust 侧唯一内嵌双语文案的位置）。
  - `commands.rs`：`settings_set` 命中 `appearance.locale` 时调用 `crate::tray::rebuild(&app)`，切换语言后托盘菜单立即生效。
  - `window_bridge.rs`：`WindowCommandDescriptor` 去掉 `title` 字段，只留 `id`；`tools.rs` 的 `ToolStatus.layouts` 由 `Vec<(&str,&str)>` 改为 `Vec<&str>`（只给稳定 ID）。
- **平台层**：新增 `src-tauri/crates/platform/src/locale.rs`，`system_locale()` 在 macOS/Linux 读 `LC_ALL`/`LC_MESSAGES`/`LANG`，Windows 用 `GetUserDefaultUILanguage`（`platform/Cargo.toml` 增加 `Win32_Globalization` feature）。
- **前端**：
  - `src/i18n.ts` 新增 `isMessageKey()`、`translateText()`、`errorMessage()`（后端 `error.x.y` 或 `error.x.y: detail` → 词典翻译，未知原样返回）；`useI18n()` 一并返回。
  - 所有展示后端错误处由 `String(failure)` 改为 `errorMessage(failure)`：`App.tsx`、`PluginManager.tsx`、`useLauncher.ts`、`LocalTools.tsx`、`PluginPreferences.tsx`、`PluginView.tsx`、`SettingsView.tsx`、`HotkeyPage.tsx`、`ImportPage.tsx`。
  - `useLauncher.ts` 的 `launcher://notice` 监听改为 `{ code, detail }`，标题用 `translateText(code)`。
  - `ResultRow.tsx`：标题/副标题用 `translateText()`；标题被翻译时丢弃后端给出的高亮位置。
  - 新增 `src/windowLayout.ts`：`WINDOW_LAYOUT_KEYS`（19 个 `window.*` 命令 ID → `window.action.*` 键）与 `windowLayoutTitle(id)`。
  - **修复真实缺陷**：`WindowLayoutView.tsx` 的 `LAYOUT_PRESETS` 原为模块级常量，`t()` 在导入时固化导致切换语言后标题不更新；已改为 `layoutPresets()` 函数，`listLayoutPresets()` / `presetTitle()` 同步更新，`useLauncher.ts` 改用 `layoutPresets().length`。
  - `ImportPage.tsx`：密码错误判定改为匹配原始码 `error.import.bad_passphrase`（不再匹配中文）。
- **检查脚本与词典**：
  - `scripts/check-i18n.mjs` 扩展为同时扫描 `src-tauri/**/*.rs` 中带引号的 `error.` / `notice.` / `builtin.` 键，以及 `src/windowLayout.ts` 的 `window.action.*` 键，校验都存在于基准词典中；支持 `error.x.y: <detail>` 形式。
  - 词典规模：**693 个对齐键**（含 144 个 `error.*`、5 个 `notice.*`、22 个 `builtin.*`）。
  - `src/i18n.test.mjs` 新增「后端错误码映射」「键翻译」2 个用例，现 6/6 通过。
- **验证结果**：
  - `npm run check:i18n`：通过（`2 locales, 693 keys aligned, 166 backend keys resolved`）
  - `node --test src/i18n.test.mjs`：`6/6` 通过
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:contrast && git diff --check`：全部通过
  - `cd src-tauri && cargo clippy --workspace --all-targets --offline -- -D warnings`：通过
  - `cd src-tauri && cargo test --workspace --offline --no-fail-fast -- --test-threads=1`：core 96 + app 418 + 其余全部通过；**唯一失败**为 `oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server`，原因是沙盒禁止绑定 loopback 端口（`PermissionDenied`，见 §11.11 记录的既有问题，与本轮改动无关）。
  - `npm test`：`272/273` 通过；唯一失败为 `src/fileSearch.test.mjs` 的 10k 行 P95 性能用例，并发下抖动到 27.35 ms（预算 20 ms），单独运行通过，属既有问题。
- **残留中文说明**：Rust 与前端源码中剩余的中文仅为 (a) 单元测试合成数据，(b) 操作系统原生名称与「- 快捷方式」后缀识别，(c) 双语搜索关键词，(d) 托盘菜单按语言二选一的内嵌文案。四类均非可翻译 UI 文案。
- **待验项**：
  - Windows 侧 `system_locale()`（`GetUserDefaultUILanguage`）与托盘英文菜单需在 Windows 实机验证。
  - 托盘菜单切换语言后的即时重建需在 macOS 实机点验。
  - 沙盒受限的 OAuth 流程测试与 `cargo test` 需在放开端口后复跑一次。
- **后续计划**：
  - 分批补齐 `zh-CN` 之外的语言（先 `en-US` 已完成；如需 `zh-TW`/`ja-JP` 只需加 JSON 并在 `src/locales/index.ts` 注册一行）。
  - 插件运行时（`plugin-runtime/`）若新增用户可见输出，需同样按稳定 ID + 前端映射处理。

### 11.17 国际化（i18n）扩展能力审计与收口（2026-12-23）

- **审计问题**：复核「所有涉及语言的代码是否都已国际化、后续扩展是否只需改字典」，发现并修复 6 处真实缺口。
- **已修复的缺口**：
  1. **语言偏好存不进去**：`appearance.locale` 不在 Rust `settings::validate` 白名单里，`settings_set` 一律返回 `error.setting.unknown_key`。已在 `flickdash-core/src/settings.rs` 放行 `appearance.locale`（接受 `system` 或 BCP 47 标签，如 `zh-CN` / `ja-JP`），并新增错误码 `error.setting.invalid_locale`。
  2. **重启后语言回到系统语言**：前端从不读取已保存的偏好。新增 `src/locale.ts`（`initLocale` / `changeLocale` / `watchLocale` / `pushTrayTitles`），`src/main.tsx` 在首次绘制前读取偏好（800 ms 超时兜底），`src/components/SettingsView.tsx` 改用共享的 `changeLocale`。
  3. **文档语言标记写死**：`index.html` 的 `lang="zh-CN"` 从不更新。新增 `applyDocumentLocale()`，跟随当前语言写入 `documentElement.lang` 与 `dir`（右到左语言表已内置，加语言无需改代码）。
  4. **托盘菜单只认中/英**：Rust 侧硬编码 `locale.starts_with("zh")`。改为由前端把翻译好的标题通过新命令 `tray_set_titles` 下发，Rust 只保留中英文兜底；`tray_locale()` 也改为原样使用已存标签（此前 `ja-JP` 会被当成未知值退回系统语言）。
  5. **漏迁的前端文案**：`src/components/BookmarksView.tsx`（`Loading bookmarks…` / `No matching bookmarks` / `aria-label`）、`src/components/ExtensionStoreView.tsx`（商店搜索占位符）、`src/commandHotkeys.ts`（快捷键冲突与格式错误三条英文文案）、`src/pluginActions.ts`（`Untitled`）。
  6. **插件运行时内嵌文案**：`plugin-runtime/src/` 里的中文校验文案、英文动作标题与错误消息全部改为稳定键（`plugin.form.*` / `plugin.action.*` / `plugin.error.*` / `plugin.hud.copiedToClipboard`），由面板用 `translateText()`、`translatePluginText()` 翻译；插件作者自己写的文案原样保留。
- **扩展能力改造**：
  - `src/locales/index.ts` 改为**单点注册**：`SUPPORTED_LOCALES` 一个数组是唯一来源，回退链、语言前缀映射（`zh` → `zh-CN`）、`MESSAGES_BY_LOCALE` 全部自动推导；基准语言 `zh-CN` 不变，`MessageKey` 类型不受新增语言影响。
  - `t()` 的参数收紧为严格 `MessageKey`（原为 `MessageKey | (string & {})`，等于放开了任意字符串）：写错键名现在会被 `npm run typecheck` 拦下。改动后全量 `tsc --noEmit` 零报错，说明现有调用点都是字面量或已收窄的类型。
  - 未注册语言的回退链补齐了基准语言的后备链：例如 `ja-JP` 现在回退到 `zh-CN → en-US`，而不是只到 `zh-CN`。
  - `src/ipc.ts` 的片段展开日期/时间改用当前语言格式化（`toLocaleDateString(getLocale())`）。
  - `scripts/check-i18n.mjs` 加强：Rust 键扫描支持大写与连字符（`builtin.clear-history.title` 这类此前扫不到），新增 `plugin-runtime/src/*.js` 稳定键扫描。
- **干跑验证（已撤回）**：临时新增 `src/locales/ja-JP.json` 并在 `SUPPORTED_LOCALES` 注册一条，`npm run check:i18n` 显示 `3 locales, 715 keys aligned`；`resolveLocale("ja-JP")` 与 `resolveLocale("system","ja-JP")` 均返回 `ja-JP`，`getFallbackChain("ja")` 返回 `[ja-JP, en-US, zh-CN]`；`tsc --noEmit` 通过。干跑结束后已删除该临时词典文件并还原注册表。
  - **结论**：新增一种语言 = 1 个 JSON 词典 + `src/locales/index.ts` 里 1 条注册项（加 1 行 import），其余（回退链、前缀映射、语言选择器、类型检查、键一致性检查）自动生效，**不需要改 Rust、不需要改任何组件**。
- **词典规模**：**715 个对齐键**（`src/locales/zh-CN.json` 与 `src/locales/en-US.json`）。
- **测试**：
  - `src/i18n.test.mjs` 由 6 个增至 10 个：新增「注册表是唯一来源」「各语言键集合与基准一致」「未注册语言回退到基准语言」「文档语言标记跟随」4 个用例。
  - 修复因新增 i18n 依赖而失效的既有测试：`src/bookmarksView.test.mjs`（注入 `../i18n` mock）、`src/pluginActions.test.mjs`、`src/commandHotkeys.test.mjs`（改用可解析的 `./i18n.ts` 导入路径）。
  - `plugin-runtime/test/compat.test.mjs`、`plugin-runtime/test/utils-compat.test.mjs` 的断言从中文/英文句子改为稳定键。
- **验证结果**：
  - `npm run check:i18n`：通过（`2 locales, 715 keys aligned, 175 backend keys, 14 runtime keys resolved`）
  - `node --test src/i18n.test.mjs`：`10/10` 通过
  - `npm test`：`277` 个用例，`276` 通过；唯一失败为 `src/fileSearch.test.mjs` 的 10k 行 P95 性能用例，并发下抖动到 29.70 ms（预算 20 ms），单独运行 18/18 通过，属既有问题。
  - `node --test plugin-runtime/test/*.test.mjs`：`83/83` 通过
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:contrast && git diff --check`：全部通过
  - `cd src-tauri && cargo clippy --workspace --all-targets --offline -- -D warnings`：通过
  - `cd src-tauri && cargo test --workspace --offline --no-fail-fast -- --test-threads=1`：仅 `oauth_host::tests::the_full_flow_works_against_a_fake_authorization_server` 因沙盒禁止绑定 loopback 端口而失败（既有问题，见 §11.11），其余全部通过；新增 `settings::tests::the_language_setting_accepts_system_or_a_language_tag` 与两个托盘用例均通过。
  - `cd plugin-runtime && npm run build`：通过（`dist/runtime.cjs` 456.6 kb）
- **残留非文案中文**：Rust 与前端剩余的中文仅为单元测试合成数据、操作系统原生名称与「- 快捷方式」后缀识别、双语搜索关键词。四类均非可翻译 UI 文案。
- **待办 / 提醒**：
  - `plugin-runtime/src/browserExtension.js` 与 `plugin-runtime/src/browserExtension.test.mjs` 目前是**未跟踪文件**，下次提交时需要一并纳入，否则运行时源码会丢失。
  - Windows 侧 `system_locale()`、托盘菜单的实际显示与切语言即时重建仍需实机验证。
  - 沙盒受限的 OAuth 用例需在放开端口后复跑。

### 2026-12-24 · 对标 Raycast 的主面板、子视图与设置页重构（Stage 1–3）

- **设计沉淀**：新增 `docs/design/RAYCAST_UI_REDESIGN.md`、`docs/design/UI_REDESIGN_PROMPT.md` 及 4 份交互式 HTML 设计稿（`docs/design/mockups/flickdash-{launcher,settings}-{directions,preview}.html`）。
- **Stage 1（设计系统与主面板）**：
  - `src/styles.css`：升级深/浅中性炭灰调色板、选中态中性高亮、克制强调色、`14px` 面板圆角、`30px` 列表图标盒与 `.fd-kbd` 键帽样式；所有 solid/glass/light/dark/高对比度组合均满足 WCAG AA。
  - `src/components/SearchBar.tsx`、`ResultList.tsx`、`ResultRow.tsx`、`Footer.tsx`、`ActionPanel.tsx`、`ui/card.tsx`：统一 60px 搜索栏、轻量分组标题、46px 列表行（选中行右侧切换为 `↵` 键帽）、42px 底部动作栏与扁平化浮层菜单。
- **Stage 2（内容子视图双栏 Inspector）**：
  - `src/components/FileSearch.tsx`、`SnippetsView.tsx`：升级为响应式双栏预览（左侧结果列表，右侧元数据/路径/光标展开预览与快捷操作）。
  - `src/components/ClipboardHistory.tsx`：对齐双栏卡片视觉层次，保留右上角 `⌘P` 筛选下拉（未引入横向筛选标签栏）。
- **Stage 3（设置页信息架构与自动保存重构）**：
  - 新增 `src/components/settings/SettingsGroup.tsx`、`CommandsPage.tsx`、`ExtensionsPage.tsx`、`ClipboardSettingsPage.tsx`、`FilesSettingsPage.tsx`、`PrivacyPage.tsx`、`AdvancedPage.tsx`。
  - 重构 `src/components/SettingsView.tsx`、`GeneralPage.tsx`、`HotkeyPage.tsx`、`AboutPage.tsx` 与 `src/hooks/useLauncher.ts`：
    - 侧边栏收束为 **4 分组 / 8 栏**（核心：通用、命令；功能：扩展、剪贴板、文件；信任：隐私；系统：进阶、关于），选中态改为中性高亮。
    - 顶部栏提供 `⌘F` / `Ctrl+F` 跨页搜索结果面板与「自动保存」状态标识；兼容 `hotkey` / `aliases` / `links` / `store` / `import` / `history` 旧路由，并将 `launcher://plugin-preferences` 指向 `extensions`（已安装页签）。
    - 全局热键支持点击录制（`shortcutFromKeyEvent`）与手动输入；剪贴板设置拆出独立页面并改为变更即自动保存（含人类可读保留期预设）；文件索引授权独立成页。
- **国际化**：`src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐全部新增键并修复 JSON 闭合格式。
- **验证结果**：
  - `npm run typecheck`：已通过
  - `npm run build`：已通过
  - `npm run check:i18n`：已通过（`2 locales, 895 keys aligned, 213 backend keys, 16 runtime keys resolved`）
  - `npm run check:ipc`：已通过（82 个命令、26 个类型全部对齐）
  - `npm run check:contrast`：已通过（`550/550` graded pairs 通过 WCAG AA，0 below AA）
  - 改版相关单测（`src/fileSearch.test.mjs`、`src/snippetsView.test.mjs`、`src/viewsEmptyAndAutostart.test.mjs`、`src/privacyAndFilesPage.test.mjs`、`src/settings.test.mjs`）：`46/46` 已通过
  - 全量 `npm test` 备注：有 4 个既有无关用例失败（工作区既有改动导致）：`src/clipboardHistory.test.mjs`、`src/viewsRender.test.mjs`、`src/subviewFlow.test.mjs` 因 `ClipboardHistory.tsx` 引入 `../ipc` 后在 CJS 测试壳下遇到 `import.meta.env?.DEV` / 缺 mock；`src/importView.test.mjs:517` 因 `ImportView.tsx` 既有报表分隔符改动导致文案断言不匹配。
- **待验项**：
  - macOS / Windows 实机在 Ghostty 中启动 `npm run app:dev` 验收主面板、剪贴板/文件/片段双栏预览、以及 8 栏设置页在浅色/深色/毛玻璃/实色下的真实渲染与键盘导航。

### 2026-12-25 · 拖动主面板居中虚线辅助线（Raycast 风格）

- **平台层（`src-tauri/crates/platform/src/drag_guides.rs`）**：
  - 新增纯 Rust 几何与对齐判断（`compute_guide_layout`、`has_moved_enough`）：基于屏幕 `visibleFrame` 计算主面板居中框，设置 `1.5 pt` 移动阈值避免普通点击误闪，以及 `2.5 pt` 居中对齐容差。
  - macOS 使用单个可复用的原生无边框透明点击穿透 `NSWindow`（`setIgnoresMouseEvents(true)`，`orderWindow(Below, launcher)`），零额外 WebView 开销；在主面板正后方绘制左右两条全高竖向虚线与上下两条全宽横向虚线（双层半透明描边兼顾深浅壁纸，居中对齐时对应轴线提亮）。
  - 非 macOS 平台保留无操作桩函数以保证跨平台编译通过。
  - `src-tauri/crates/platform/Cargo.toml` 启用 `objc2-app-kit` 的 `NSBezierPath`、`NSColor`、`NSGraphics`、`NSResponder`、`NSView` 特性；`lib.rs` 导出 `drag_guides_begin`、`drag_guides_update`、`drag_guides_end`。
- **Tauri 与前端接入**：
  - `src-tauri/src/commands.rs` 合并为原子命令 `panel_start_drag`（主线程内调用 `drag_guides_begin` 与 `window.start_dragging()`）；因 macOS `start_dragging()` 启动 WindowServer 拖动后会立即返回，改由 `drag_guides.rs` 内的短生命周期 `CGEventSourceButtonState` 监听线程（带代数计数 `WATCH_GEN` 防串会话）在松开鼠标左键后派发 `drag_guides_end`。
  - `src-tauri/src/lib.rs` 注册该命令，在 `WindowEvent::Moved` 中调用 `drag_guides_update`，并在 `hide_window` 中调用 `drag_guides_end` 兜底隐藏。
  - `src/ipc.ts` 新增 `panelStartDrag`，`src/App.tsx` 的 `startPanelDrag` 直接调用 `panelStartDrag()`。
  - 强化浅色/纯白背景虚线对比度（未对齐时深色底描边 `0.42` + 浅色虚线 `0.72`；居中对齐时靛蓝高亮 `0.90` + 白色虚线 `0.95`），并在 `orderWindow_relativeTo` 后调用 `displayIfNeeded()`。
- **验证结果**：
  - `cargo test -p flickdash-platform drag_guides --offline`：已通过（`3/3`）
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:i18n`：已通过（`87` IPC 命令对齐，`1060` i18n 键对齐）
- **待验项**：
  - macOS 实机在 Ghostty 的 `npm run app:dev` 中拖动主面板，确认虚线在面板背后显示、普通点击不闪现、跨屏跟随、居中对齐轴线提亮及松手/隐藏后立即消失。
  - Windows 原生透明分层窗口虚线覆盖层尚未实现（当前为 no-op 桩）。

### 2026-12-25 · 修复主面板四角毛刺 / 直角底色外露

- **原因**：
  - `src/App.tsx` 的根容器贴满无边框窗口（`h-full`），`shadow-[var(--shadow)]` 无法向外扩散，只能在 `14px` 圆角与窗口 `90°` 直角之间的 4 个三角缝隙里形成深色毛刺。
  - `src-tauri/src/material.rs` 在 `Solid` 模式下调用 `window.set_background_color(Some(color))` 填满了整个矩形 `NSWindow`，导致圆角外侧露出直角纯色底块。
- **改动**：
  - `src/App.tsx`：移除主面板贴边根容器上的 `shadow-[var(--shadow)]`。
  - `src-tauri/src/material.rs`：macOS 主面板在 `Solid` 模式下保持窗口背景透明（`set_background_color(None)`），独立设置窗口与其他平台保持原逻辑。
- **验证结果**：
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）
  - `npm run typecheck && npm run build`：已通过
- **待验项**：
  - macOS 实机确认 `Glass` 与 `Solid` 两种材质下主面板四角平滑无直角/毛刺。

### 2026-12-25 · 主面板视觉精修（对齐 Raycast 观感）

- **改动**：
  - **更大圆角**：`src/styles.css` 的 `--radius` 与 `src-tauri/src/material.rs` 的 `PANEL_RADIUS` 同步从 `14` 调整为 `20`。
  - **去掉硬分割线**：移除 `src/components/SearchBar.tsx` 的 `border-b border-border` 与 `src/components/Footer.tsx` 的 `border-t border-border bg-elevated`，让搜索区、列表和底部融为一体。
  - **通透玻璃与柔和选中态**：`src/styles.css` 的 `:root[data-material="glass"]` 将 `--bg` 调为 `72%`、`--selected` 调为 `64%`；`.row.selected` 去掉内描边。`src/styles.css` 仍保持 `325` 行（预算 ≤ `350` 行）。
  - **右下角悬浮动作胶囊**：`src/components/Footer.tsx` 将主动作（`打开 ↵` 等）与 `操作 ⌘ K` 收纳进右下角圆角半透明胶囊（`rounded-full border-border-strong/70 bg-elevated/85 backdrop-blur-md`）。
- **验证结果**：
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:i18n`：已通过（`87` IPC 命令对齐、`1060` i18n 键对齐）
  - `npm run check:contrast` 备注：报出 58 项 `accent-text/*` 低于 AA，经 `git diff src/styles.css` 确认来源于工作区既有未提交的 `--c-accent` 改动（`#0055cc` → `#007aff`、`#4aa3ff` → `#0a84ff`），未在本轮覆盖。

### 2026-12-25 · 质量门禁全绿、拖动辅助线跨平台几何抽取与 Windows 验收清单

- **1. 质量门禁收口**：
  - `src/styles.css` 恢复符合 WCAG AA 的 `--c-accent`（浅色 `#0055cc`、深色 `#4aa3ff`）。
  - `npm run check:contrast`：已通过（`550/550` graded pairs 通过、`270/270` Tailwind 工具类通过、`D4 77/77` 已解决）。
  - `npm test`：已通过（`318/318`）。
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:i18n`：全部通过（`87` IPC 命令对齐、`1060` i18n 键对齐）。
- **2. 拖动辅助线跨平台几何抽取**：
  - `src-tauri/crates/platform/src/drag_guides.rs` 抽取纯 Rust `GuideSegment` 与 `guide_segments(layout)`，macOS `draw_rect` 改为复用共享线段计算，新增 `guide_segments_snap_to_half_pixels_with_screen_offset` 单测（本机无 Windows `rustup` 交叉目标，暂保留 Windows no-op 桩，避免写入未经编译器验证的 `unsafe` Win32 代码破坏 CI）。
  - `cargo test -p flickdash-platform drag_guides --offline`：已通过（`4/4`）。
  - `cargo test --workspace --offline --no-fail-fast -- --test-threads=1`：已通过（`699/699`：`97` app + `425` core + `7` fuzz_and_chaos + `5` oauth_offline_fixture + `10` geom + `155` platform）。
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）。
- **3. 插件运行时与产物核查**：
  - `node --test plugin-runtime/test/*.test.mjs`：已通过（`101/101`）。
  - `node --test plugin-runtime/src/browserExtension.test.mjs`：已通过（`2/2`，且源码已纳入 Git 跟踪）。
  - `npm run runtime:build`：已通过（`plugin-runtime/dist/runtime.cjs` `461.1kb`）。
- **4. Windows 交接与仓库状态**：
  - 新增 `docs/WINDOWS_CHECKLIST.md`，列出 Windows 云端打包、启动热键、托盘语言、剪贴板/文件/窗口管理、拖动虚线覆盖层与插件验收项。
  - 核查 `git status -s` 无临时文件、构建产物、密钥或用户数据；本轮未执行 `git commit` 或推送，未在 `target/` 生成额外 `.app` 副本。
- **待验项**：
  - Windows 实机验收（按 `docs/WINDOWS_CHECKLIST.md` 逐项勾选）及 Windows 原生分层虚线覆盖层实现。
  - macOS 实机复验主面板拖动虚线、圆角玻璃/实色效果及沙盒外真实 OAuth 交互。

### 2026-12-25 · 内置 Emoji 选择器、扩展系统动作与本地 Script Commands

- **1. 扩展内置系统命令**：
  - `src-tauri/crates/platform/src/system.rs` 与 `src-tauri/src/state.rs` 新增 `system.restart`（重启电脑）、`system.shut-down`（关机）、`system.log-out`（退出登录）、`system.screensaver`（启动屏保），与既有的 `system.lock-screen`、`system.sleep`、`system.toggle-appearance`、`system.empty-trash` 一起构成完整内置系统动作集（macOS 与 Windows 双端实现；`screensaver` 在 Windows 暂报 `Unsupported`）。
- **2. 本地 Script Commands（`src-tauri/src/scripts.rs`）**：
  - 自动扫描 `~/.flickdash/scripts`（Windows 为 `%USERPROFILE%\.flickdash\scripts`），解析兼容 Raycast 的 `@raycast.title` / `@raycast.description` / `@raycast.packageName` 注释头，扫描期绝不执行脚本。
  - 严格按已扫描文件名 ID 执行（拒绝路径穿越与非法扩展名），带 `15s` 超时回收；前端不拼接任何 Shell 字符串。
  - 已注册到 `rebuild_index` / `commands::activate` 的 `script:<filename>` 分派分支。
- **3. 内置 Emoji 选择器**：
  - 新增 `src/lib/emojis.ts`（中英文双语关键词表情库 + `filterEmojis`）与 `src/components/EmojiPickerView.tsx`（8 列网格 Tailwind UI、实时名称/关键词预览栏）。
  - 接入 `src/launcher/subviews.ts`、`src/hooks/useLauncher.ts`（支持 `ArrowLeft`/`ArrowRight`/`ArrowUp`/`ArrowDown`、`Enter` 复制并收起、`Esc` 返回）、`src/App.tsx`、`src/components/Footer.tsx`。
  - `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 同步补齐 20 个新键（现 `1080` 个对齐键）。
- **验证结果**：
  - `cargo test -p flickdash-platform system --offline`：已通过（`5/5`）
  - `cargo test scripts --offline`：已通过（`2/2`）
  - `cargo clippy --workspace --all-targets --offline -- -D warnings`：已通过（0 warnings）
  - `npm test`：已通过（`321/321`，含新增 `src/__tests__/emojis.test.mjs` 3 项用例）
  - `npm run typecheck && npm run build && npm run check:ipc && npm run check:i18n && npm run check:contrast`：全部通过（`87` IPC 命令、`1080` i18n 键、`550/550` 对比度通过）
- **待验项**：
  - macOS / Windows 实机点验 Emoji 选择器键盘网格导航与复制、重启/关机/退出登录/屏保/清空废纸篓执行，以及在 `~/.flickdash/scripts` 放入测试脚本后重新扫描与运行。

### 2026-12-25 · 极简新 Logo 与全局/设置页/主搜索栏 UI 样式优化

- **1. 极简 Typeless 风格新 Logo**：
  - 新增 `src-tauri/icons/app-icon.svg`（浅白圆角方砖 + 斜切深炭黑 `F` 折划）并通过 `npx tauri icon src-tauri/icons/app-icon.svg` 重新生成 `src-tauri/icons/*` 全套多端应用图标。
  - `src/assets/flickdash-mark.svg` 改为同比例全出血无滤镜矢量稿，在主搜索栏（`src/components/SearchBar.tsx`）、关于页（`src/components/settings/AboutPage.tsx`）和引导页（`src/components/OnboardingView.tsx`）统一落地，去除旧紫红渐变与硬编码阴影。
- **2. 全局样式与对比度层次（`src/styles.css`）**：
  - 调整浅色主题 `--c-text-dim`（`#3f4552`）与 `--c-text-faint`（`#606775`），在严格满足 WCAG AA（≥ 4.5:1）前提下拉开两档次要文字层级。
  - 列表行圆角 `.row` 与 `src/components/ResultRow.tsx` 调整为 `12px`，与外层 `20px` 面板 + `8px` 内边距同心。
  - 清理未使用的 `.settings-content` / `.settings-nav` 滚动条死样式，`src/styles.css` 降至 `301` 行（≤ 350 行预算）。
- **3. 设置页令牌化、键盘可达性与控件统一**：
  - `src/components/settings/styles.ts` 去除侧栏硬编码色值（改用 `bg-sunken` / `border-border` / `bg-accent`）与硬编码告警色（改用 `bg-warning`），合并侧栏与页内搜索框基础样式，新增共享 `SET_FOCUS_RING` 焦点环。
  - `src/components/settings/Controls.tsx` 为开关、分段控件、下拉、按钮、图标按钮、缩略图和新增行补齐 `focus-visible` 焦点环；`SettingsCard` 增加 `border-border/80` 细边框；`SettingsRowC` 改用语义 `<span>` 并支持键盘 `Enter`/`Space` 触发与悬停反馈；`EditorButtons`/`EntryActions` 统一改用 `SettingsButton`。
  - `src/components/settings/AboutPage.tsx` 移除数据目录行嵌套重复点击按钮；`src/components/settings/ImportPage.tsx` 与 `src/components/PluginPreferences.tsx` 统一使用设置页控件与输入框样式；`src/components/SettingsView.tsx` 清理行内 `style`。
- **4. 主搜索栏与结果列表体验**：
  - `src/components/SearchBar.tsx` 与 `src/App.tsx`：将子视图返回按钮移至搜索栏左侧并展示当前视图图标与标题（剪贴板历史同样显示，不再与右侧 `⌘P` 筛选按钮冲突）；增加底部分隔线；快捷链接参数态同时展示网站图标与名称胶囊；输入框统一 `caret-primary`。
  - `src/App.tsx` 移除结果容器 `scroll-smooth` 避免长按方向键拖滞；`src/components/ResultRow.tsx` 移除未选中 hover 背景消除鼠标静止与键盘选中并存时的双高亮。
- **5. 修复剪贴板历史首次打开触发 ErrorBoundary 的 Hook 顺序异常**：
  - `src/components/ClipboardHistory.tsx` 原在 `memoryOnly !== true` 时提前 `return`，导致首次进入剪贴板时跳过后续两个 `useEffect`，数据返回变为 `true` 后因 Hook 数量变化触发 React 异常；已将提前返回移至全部 Hook 之后，并在 `src/__tests__/clipboardHistory.test.mjs` 新增回归用例。
- **6. 主搜索框错误隔离加固与 ESLint React 规范强校验**：
  - `src/components/ErrorBoundary.tsx` 支持 `fallback` 属性并为 `root` 兜底补齐面板外框样式；`src/App.tsx` 对 `buildActionsForContext` 加 `try/catch` 兜底，并将 `SettingsView`、`Footer`、`ConfirmDialog`、`ActionPanel` 各自包进 `ErrorBoundary`，防止局部异常向上冒泡破坏主搜索框。
  - 引入开发依赖 `eslint`、`@eslint/js`、`typescript-eslint`、`eslint-plugin-react-hooks`、`globals`（已登记 `docs/THIRD_PARTY.md`），新增 `eslint.config.mjs` 强制启用 `react-hooks/rules-of-hooks`、`react-hooks/exhaustive-deps` 与 `@typescript-eslint/no-use-before-define`（拦截条件 Hook 与变量提前引用 TDZ 崩溃），接入 `package.json` 的 `lint` / `check:all` 与 `AGENTS.md` 提交前必跑项。
  - 按新规则修复存量提前引用与 Hook 依赖问题（`src/hooks/useLauncher.ts`、`src/App.tsx`、`src/components/ClipboardHistory.tsx`、`src/components/PluginView.tsx`、`src/components/PluginPreferences.tsx`、`src/components/ExtensionStoreView.tsx`、`src/components/SnippetsView.tsx`、`src/components/WindowLayoutView.tsx`、`src/plugin/pluginTree.ts`、`src/settings/settings.ts`）。
- **7. 扩展 React/DOM 强校验规则、CSS 预算门禁与存量问题修复**：
  - 增补开发依赖 `eslint-plugin-react-x`、`eslint-plugin-react-dom`、`eslint-plugin-react-refresh`（已登记 `docs/THIRD_PARTY.md`），更新 `eslint.config.mjs` 强制报错：`react-dom/no-missing-button-type`、`react-dom/no-dangerously-set-innerhtml`、`react-dom/no-dangerously-set-innerhtml-with-children`、`react-dom/no-script-url`、`react-dom/no-void-elements-with-children`、`react-x/no-missing-key`、`react-x/no-duplicate-key`、`react-x/no-array-index-key`、`react-x/no-nested-component-definitions`、`react-x/no-nested-lazy-component-declarations`、`react-x/set-state-in-render`、`react-x/no-direct-mutation-state`、`react-x/no-access-state-in-setstate`、`react-x/no-set-state-in-component-did-update`、`react-x/no-forward-ref`、`react-x/use-state`；并将 `package.json` 的 `lint` 升级为 `eslint src --max-warnings=0`。
  - 去重关闭与 `eslint-plugin-react-hooks` 重叠的 `react-x/rules-of-hooks` / `react-x/exhaustive-deps`；关闭 `react-refresh/only-export-components`（`tsxHarness` 单测刻意直接从 `.tsx` 导入纯函数）与 `react-x/set-state-in-effect`（29 处存量 effect 同步逻辑留作后续按需重构）。
  - 新增 `scripts/check-css-budget.mjs`（`npm run check:css` 自动校验 `src/styles.css <= 350` 行）并接入 `npm run check:all`；在 `AGENTS.md` 新增「前端与 React 强约定」章节，固化提交前 `npm run check:all && npm run build` 门禁与主搜索框错误隔离不变量。
  - 修复新规则扫描出的全部存量问题：
    - `src/components/ActionPanel.tsx`：`runAction` 改用 `useCallback` 并补齐 `useEffect` 依赖，快捷键标签去除下标 `key`。
    - `src/SettingsWindowApp.tsx`：`readInitialParams()` 改由 `useState(readInitialParams)` 惰性初始化并补齐 `initial.extensionId` 依赖，移除 `eslint-disable`。
    - `src/components/settings/FilesSettingsPage.tsx` 与 `src/components/settings/Controls.tsx`：消费 `busy` 状态防止重复唤起原生选目录弹窗并禁用添加行按钮。
    - `src/i18n/i18n.ts`：`useI18n` 改为 `useSyncExternalStore(subscribeLocale, getLocaleSnapshot, getLocaleSnapshot)`（含 SSR 快照）。
    - `src/components/ErrorBoundary.tsx`：用 `static getDerivedStateFromProps` 替代 `componentDidUpdate` 内的 `this.setState`。
    - `src/components/ui/{button,card,input,separator,switch}.tsx`：迁移为 React 19 直接接收 `ref` 属性，移除 `React.forwardRef`。
    - `src/components/ClipboardHistory.tsx`、`src/components/Highlighted.tsx`、`src/components/ImportView.tsx`、`src/components/PluginView.tsx`、`src/components/settings/CommandListCard.tsx`、`src/components/settings/InlineTriggers.tsx`：将 10 处数组下标 `key` 改为稳定内容/出现次数键。
- **验证结果**：
  - `npm run check:css`：已通过（`src/styles.css` `301/350` 行）
  - `npm run lint`（`eslint src --max-warnings=0`）：已通过（`0 errors, 0 warnings`）
  - `npm run check:contrast`：已通过（`550/550` graded pairs、`270/270` Tailwind pairs、`D4 77/77` 全部通过 WCAG AA）
  - `npm run check:i18n`：已通过（`2` locales、`1219` keys 对齐）
  - `npm run check:ipc`：已通过（`98` commands 对齐）
  - `npm run typecheck && npm run build`：已通过
  - `npm test`：已通过（`338/338`）
- **待验项与下一步**：
  - macOS / Windows 实机（`npm run app:dev`）目视验收新 Logo、浅色/深色毛玻璃下的设置卡片边框与侧栏层次、Tab 键盘焦点环以及子视图左侧返回胶囊表现。
  - 未被引用的 `src/components/settings/SettingsGroup.tsx` 按删除规则暂未自动删除，待用户确认后可单独移除。

## UI 对齐批改 — 批次 1（P0 · 焦点与颜色纪律）

- **已完成**：
  - `src/components/ResultRow.tsx`：选中态补齐三要素（`bg-accent` 底 + `1px` `color-mix(in srgb, var(--c-accent) 30%, transparent)` 主题色内描边 + 右侧强调色主动作文案，`↵` 键帽仅保留在底栏）；预留 `primaryActionLabel` 属性供批次 2 传入目标上下文文案。
  - `src/styles.css`：新增固定中性占位色令牌 `--c-placeholder`（浅色 `#5e6165`、深色 `#9b9fa3`，不随预设变色相）；玻璃材质 `--bg` 提至 `68%`、`--bg-elevated` `74%`、`--bg-sunken` `62%`、`--border` `60%`、`--border-strong` `80%`、`--selected` `80%`；同步收敛基准浅/深 `--c-border` 与 `--c-border-strong` 以满足实色与玻璃材质分级对比度。
  - `src/components/SearchBar.tsx`：主搜索框与快捷链接参数输入框占位符改用 `placeholder:text-placeholder`（固定中性灰）。
  - `src/settings/themes.ts`：按 OKLCH 色度纪律收敛各预设文字色相（`--c-text` ≤ 0.015、`--c-text-dim`/`--c-text-faint` ≤ 0.03、`--c-accent` ≥ 0.10、`--c-selected` ≤ 0.08），并同步调整 `--c-border` / `--c-border-strong` 与 `light/dawn` `--c-danger`（`#b3293f`）以满足全部预设对比度门禁。
  - `scripts/contrast-check.mjs`：直接解析 `src/settings/themes.ts` 全部 10 套预设，纳入 `solid` 与 `glass`（68% 混合）分级门禁（文字 ≥ 4.5:1、控件描边/焦点环 ≥ 3:1、分隔发丝线 ≥ 1.3:1）及 OKLCH 色度纪律检查；任意越界即返回非零退出码。
- **门禁结果**：
  - `npm run lint`（`eslint src --max-warnings=0`）：已通过（`0 errors, 0 warnings`）
  - `npm run check:css`：已通过（`src/styles.css` `338/350` lines）
  - `npm test`：已通过（`356/356`）
  - `npm run typecheck`：已通过
  - `npm run check:ipc`：已通过（`120/120` commands，`27` imported types）
  - `npm run check:i18n`：已通过（`2` locales，`1375` keys aligned）
  - `npm run check:contrast`：已通过（`550` graded、`270` Tailwind、`700/700` theme presets、`50/50` colour discipline、`D4 77/77`，中性灰桌面信息项从 `45` 降至 `12`）
  - `npm run build`：已通过（`vite build` `419ms`）
  - `cargo test` / `cargo clippy -- -D warnings`：待验（本批未修改 Rust 文件，且检测到 Ghostty 的 Dev 进程与后台 clippy 正在运行，避免并发负载影响性能预算用例）
- **待验项**：
  - macOS 实机（深/浅 × 玻璃/实色 4 组及各预设）目视截图验收。
  - Windows 实机渲染与对比度验收。

## UI 对齐批改 — 批次 2（P1 · 手感）

- **已完成**：
  - 主面板高度自适应：`src-tauri/src/commands.rs` 新增 `panel_set_height`（宽度固定 `720`，高度钳制 `[112, 520]`），在 `src-tauri/src/lib.rs` 注册并在 `src/ipc.ts` 导出；`src/App.tsx` 按当前视图与结果行数动态调整高度（`root` 空态/结果态上限 9 行约 `500px`，双栏子视图保持 `460px`，设置/引导 `480px`），不卸载主搜索框。
  - 目标上下文底栏主动作：`src-tauri/src/lib.rs` 在 `launcher://shown` 透传 `previousAppName`；`src/hooks/useLauncher.ts` 维护该状态；`src/App.tsx` 生成带目标上下文的 `footerPrimaryLabel`（如 `打开 {name}`、`运行 {name}`、`粘贴到 {name}`），同步传给 `Footer`（支持截断）、当前选中 `ResultRow` 以及 `ActionPanel` 第一项，保持同名同键。
  - 列表信息密度：新增 `src/lib/dateGroup.ts`；`ClipboardHistory.tsx`（已置顶 / 今天 / 昨天 / 更早）与 `FileSearch.tsx`（今天 / 昨天 / 更早或文件夹 / 文件）增加语义分组头；`ResultRow.tsx` 支持行内展示最多 3 个别名 chip（数据来自 `aliasList`）；`SearchBar` 在无筛选下拉的视图右侧常驻条数 accessory。
  - 新增 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 对应键：`footer.openTarget`、`footer.runTarget`、`footer.pasteToApp`、`group.*`、`search.resultCount`。
  - 同步更新 `src/__tests__/fileSearch.test.mjs` 与 `src/__tests__/subviewFlow.test.mjs` 的 `../lib/dateGroup` 模块映射。
- **门禁结果**：
  - `npm run lint`（`eslint src --max-warnings=0`）：已通过（`0 errors, 0 warnings`）
  - `npm run check:css`：已通过（`src/styles.css` `338/350` lines）
  - `npm test`：已通过（`356/356`）
  - `npm run typecheck`：已通过
  - `npm run check:ipc`：已通过（`121/121` commands，`27` imported types）
  - `npm run check:i18n`：已通过（`2` locales，`1385` keys aligned）
  - `npm run check:contrast`：已通过（`550` graded、`270` Tailwind、`700/700` theme presets、`50/50` colour discipline、`D4 77/77`）
  - `npm run build`：已通过（`vite build` `277ms`）
  - `cargo test` / `cargo clippy -- -D warnings`：待验（本批改动了 `src-tauri/src/commands.rs` 与 `src-tauri/src/lib.rs`，待 Dev 进程退出后统一复核）
- **待验项**：
  - macOS 实机验证高度自适应变化是否跟手、无输入框跳动、长名称底栏截断效果。
  - Windows 实机验证 `set_size` 行为与 DPI 缩放。

## UI 对齐批改 — 批次 3（P1 · 图标收敛）

- **已回退**（按用户反馈）：
  - 已将 `src/components/icons/BuiltinIcons.tsx`、`src/components/ResultRow.tsx`、`src/components/SearchBar.tsx` 恢复为原先的彩色圆角底板内置图标与彩色回退底托。
  - 已从 `docs/design/UI_PARITY_STANDARD.md` 移除原「图标体系（I1 / I2）」与对应批次 3 要求。

## UI 对齐批改 — 批次 4（P2 · 设置页与动效）

- **已完成**：
  - 新增独立一级设置页 `src/components/settings/PrivacyDataPage.tsx`（含本机存储说明、显式「导入数据」入口、剪贴板隐私与文件授权目录跳转、数据目录/清空历史/重置设置）。
  - `src/components/SettingsView.tsx`：将 `"privacy"` 加入 `CanonicalSection` 与 `SYSTEM_SECTIONS`（`normalizeSection` 中 `"privacy"`/`"history"` 指向 `"privacy"`），并移除设置窗口底部复用的主面板「操作 ⌘K」底栏。
  - `src/styles.css`：新增 `@keyframes panel-enter`（`120ms ease-out`，当前 `343/350` 行）；在 `ActionPanel.tsx` 与 `ResultList.tsx` 应用 `animate-[panel-enter_120ms_ease-out] motion-reduce:animate-none`；在 `ResultRow.tsx` 细化选中态过渡为 `100ms ease-out` 并尊重 `prefers-reduced-motion`。
  - 同步补充 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 键：`settings.nav.privacy`、`settings.page.privacy.*`。
- **门禁结果**：
  - `npm run lint`（`eslint src --max-warnings=0`）：已通过（`0 errors, 0 warnings`）
  - `npm run check:css`：已通过（`src/styles.css` `343/350` lines）
  - `npm test`：已通过（`360/360`）
  - `npm run typecheck`：已通过
  - `npm run check:ipc`：已通过（`122/122` commands，`27` imported types）
  - `npm run check:i18n`：已通过（`2` locales，`1413` keys aligned，`282` backend keys，`16` runtime keys）
  - `npm run check:contrast`：已通过（`550` graded、`270` Tailwind、`700/700` theme presets、`50/50` colour discipline、`D4 77/77`）
  - `npm run build`：已通过（`vite build` `298ms`）
  - `cargo test`：已通过（`flickdash` 103、`flickdash-core` 434、`flickdash-geom` 10、`flickdash-packages` 10、`flickdash-platform` 188；注：并发跑测试时 10k 延迟断言偶发超出 80ms debug 预算，单跑均通过）
  - `cargo clippy --workspace --all-targets -- -D warnings`：已通过
- **待验项**：
  - macOS 实机（深/浅 × 玻璃/实色 4 组，以及各主题预设）截图验收。
  - Windows 实机验收（对比度、`panel_set_height` 缩放、隐私与数据页）。

## 上下文动作面板优化 · 阶段 A（优先解决误操作）

- **已完成**：
  - 扩展商店（`src/components/ExtensionStoreView.tsx`、`src/App.tsx`、`src/components/SettingsView.tsx`）：已安装项的主动作改为「管理已安装扩展」（`store.manage`，经 `openSettings("extensions", id)` 进入设置中的扩展详情），行点击、回车、底栏与操作面板首项共用该动作；卸载只保留末组 `store.uninstall`（无快捷键、`destructive`），经共享确认框显示扩展名，确认回调里用 `storeUninstallTarget()` 重验 ID 与 `installed` 状态，同一 ID 在飞行中只发一次 `storeUninstallExtension`，取消/状态变化时零调用（`store.toast.uninstallStale`）。设置内嵌商店同样接入确认与详情页跳转。
  - 确认框（`src/components/ConfirmDialog.tsx`）：打开时焦点落在「取消」，Enter 只在按钮自身聚焦时由浏览器原生点击，不再全局把 Enter 当作确认；同一请求只回应一次（`answeredRef`），Esc 仍取消。
  - 系统监控 / 进程管理拆分：`ActionContext` 新增 `monitor`，`src/actions/registry.ts` 的 `view/monitor` 主动作是 `monitor-process-detail`（`openProcesses(pid)` 进入进程管理并选中该进程），另有复制指标摘要、复制 PID、`monitor-open-processes` 页面动作，面板内不存在任何结束动作；`view/processes` 的 ↵（`process-terminate`）只打开确认框，强制结束（`process-force-kill`）同样确认，新增复制 PID / 复制名称。`useLauncher.killProcessAt()` 发信号前用 `findLiveProcessGroup()` 按 PID 与启动时间复核，失效提示 `process.error.gone` 且不调用 `process_kill`。
  - `SystemMonitorView` 行点击改为 `onActivate`（查看详情，不再结束进程）；`KillProcessView` 行点击改为 `onRequestKill`（只打开确认）；`UninstallView` 行点击与回车改为 `onRequestUninstall`（确认并复核行仍在列表中，失效提示 `uninstall.stale`）。
  - `src/components/ActionPanel.tsx` 抽出纯函数 `filterActions` / `hotkeyAction` / `resolveHighlight`：热键只在过滤后的可见动作里匹配，禁用项不响应，输入法与连按不触发，动作消失后不高亮任何项。
  - 词典新增 `store.action.manage`、`store.uninstallConfirmTitle`、`store.uninstallConfirm`、`store.toast.uninstallStale`、`process.*`（确认文案、复制、`process.error.gone`）、`monitor.action.*`、`monitor.metrics*`、`uninstall.stale` 等中英对齐键；`src/__tests__/contextActions.test.mjs` 新增监控零结束、进程/商店确认与取消、PID 复用与启动时间、仅剩危险项、无匹配搜索、热键被过滤、异步详情选中等回归（`59/59`）。
- **实测（模拟数据）**：
  - `npm run check:actions`：已通过（`59/59`）。
  - `npm test`：已通过（`509/509`）。
  - `npm run typecheck`：已通过。
  - `npm run lint`：已通过（0 warnings）。
- **待验项**：
  - macOS / Windows 实机：商店卸载确认框焦点与 Esc/Enter 行为、进程结束确认与启动身份变化场景、监控页进入进程管理的选中定位。
  - 原生进程身份复核依赖真实 `process_list` 刷新时机，需实机确认。

## 上下文动作面板优化 · 阶段 B（文件、应用与 Quick Links）

- **已完成**：
  - 文件动作（`src/actions/registry.ts` 的 `fileActions` / `canPreviewFile` / `filePreviewKindOf`）：复用 `fileSearchLogic.previewKindOf` 判定预览能力；视频等可预览类型顺序为 `file-open` ↵ → `file-quick-look` Mod+Y → `file-reveal` Mod+Enter → `file-copy-path` Mod+Shift+C → `file-copy-name`（新增「复制文件名」）；目录与不支持预览的文件（如 `.zip`）不生成预览动作，同时 `src/App.tsx` 的 Mod+Y 处理器以 `canPreviewFile` 拦下快捷键，文件夹仍保留打开、定位、复制路径与名称。
  - `view/files` 增加 `files-open-settings`（直达文件设置）；`files-search-contents` 改为只在非空查询时出现，标题「用当前关键词搜索文件正文」，执行时 `open("file-contents")` 并 `setQuery(原词)`；空查询只在主页内置命令保留入口。`ActionContext` 的 `files` 增加 `query`。
  - 应用：主动作标题按真实运行状态变化（`details.isRunning === true` → `action.switchToApp`「切换到「名称」」，未运行或 `details === null` 未知 → 「打开」）；生命周期动作只在运行中显示，隐藏限 macOS，路径 / Bundle ID / 更新 / 卸载按各自真实数据出现；收藏排序仍在管理组末尾。`footerPrimaryLabel` 在详情确认运行中时显示 `footer.switchToTarget`。
  - Quick Links：新增 `linkActionState()`，复用 `src/lib/quicklink.ts` 的 `hasQuickLinkPlaceholder` / `applyQuickLinkPlaceholder`。固定链接：`link-edit`（当前项）→ `link-copy-url` → `link-copy-name` → 复制快捷链接、收藏、`link-open-settings` → `link-delete`。模板：未填写时主动作「填写参数」、`link-edit` 改名「编辑模板」、`link-copy-template` 复制原文（保留占位符）、无实际网址可复制；参数输入激活后主动作改为打开链接，`link-copy-url` 与打开共用同一 `actualUrl`，空白参数禁用主动作与复制、`link-delete` 隐藏。合成数据 `https://example.com/search?q={Query}` + `A & B` 验证得到 `https://example.com/search?q=A%20%26%20B`，模板复制仍为 `{Query}`。临时网址保持打开 / 复制完整网址 / 存为快捷链接。
  - `useLauncher` 抽出 `submitQuickLink` 并导出；`App.tsx` 在根上下文传入 `quickLink` 状态与 `openQuickLink` 依赖，回车、底栏与面板首项走同一条打开路径。
  - `src/__tests__/contextActions.test.mjs` 新增视频顺序、目录/无预览隐藏、关键词带入、应用三态、Quick Link 多状态、临时网址、同名对象命中（文件 / 链接 / 应用）；`src/__tests__/actionRegistry.test.mjs` 与 `src/__tests__/clipboardHistory.test.mjs` 同步旧行为断言。
- **实测（模拟数据）**：
  - `npm run check:actions`：已通过（`72/72`）。
  - `npm test`：已通过（`525/525`）。
  - `npm run check:all`：已通过（`lint` 0 warnings、`check:css`、`typecheck`、`check:ipc` 159 条、`check:i18n` 1788 键对齐、`check:contrast` 全部通过）。
  - `npm run build`：已通过（`vite build` `321ms`）。
- **待验项**：
  - macOS / Windows 实机：目录与 `.zip` 焦点按 Mod+Y 不预览、视频五项顺序与键帽展示、应用运行/未运行切换文案、Quick Link 参数输入期间打开与复制一致。
  - 未改动 Rust，未重跑 `cargo test` / `cargo clippy`；本轮无 Rust 改动。

## 上下文动作面板优化 · 阶段 C（其他对象与跨入口一致性）

- **已完成**：
  - 剪贴板（`src/components/ClipboardHistory.tsx`、`src/lib/clipboardLogic.ts`）：`clipboardActionPlan` 按内容类型给真实动作——链接（仅 http/https）`open-link`，颜色 `copy-hex` / `copy-rgb`（新增 `parseClipColor` / `formatColorHex` / `formatColorRgb`，支持 #rgb/#rgba/#rrggbb/#rrggbbaa、rgb()/rgba()、hsl()/hsla()），文本/代码/邮箱/文件提示 `copy-text`；图片不伪造图片动作（只保留恢复、置顶、移除）；忙碌时动作禁用。面板回调经 `ipc.clipWrite` / `ipc.bookmarkOpen` 执行。
  - 书签：新增 `bookmark-copy-title`、`bookmark-save-quicklink`（存为 Flickdash 快捷链接，不改浏览器来源）。
  - 标签页：新增 `browser-tab-copy-title`；`browser-tab-close` 改为 `destructive` 且先弹确认，确认后按 `hostId + id` 重验再调用 `closeBrowserTab`（取消零关闭）。
  - 片段：主页与子页共用 `snippetActions()`（`snippet-copy`、`snippet-manage`），子页另加 `snippet-create` 页面动作；仍以 `snippet-expand` 为主动作。
  - 计算器：去掉与主动作重复的 `calc-copy-result`，保留 `calc-copy-expression`、`calc-copy-equation`、`calc-continue`。
  - 布局：确认 `layout-preview` 只走模拟，真实应用为显式 `layout-apply-real`；禁用时两者均不执行（新增回归）。
  - `src/__tests__/contextActions.test.mjs` 新增剪贴板内容类型与颜色转换、书签、标签页确认、片段统一、计算器去重、布局仅模拟等用例（`72/72`）。
- **实测（模拟数据）**：
  - `npm run check:actions`：已通过（`72/72`）。
  - `npm run check:all`：已通过（`lint`、`check:css`、`test` `525/525`、`typecheck`、`check:ipc`、`check:i18n`、`check:contrast`）。
  - `npm run build`：已通过。
- **剩余风险与依赖（未交付 / 待验）**：
  - 需要新增平台能力后才能做的专属动作：按应用限定浏览器标签页（「搜索此浏览器的标签页」）、编辑器最近项目、Emoji 单条肤色选择、PowerToys 模块级专属动作；本轮不展示，也未用空回调占位。
  - 插件视图保留既有作者分组、会话快照与权限校验，本轮未改动 `PluginView`，插件内部动作的实机派发仍按既有待验项。
  - macOS / Windows 实机（深/浅色）未运行，全部列待验：剪贴板链接打开与颜色复制、书签存为快捷链接、标签页关闭确认、片段与计算器动作、布局模拟零副作用。
  - 本轮未改 Rust；`cargo test` / `cargo clippy -- -D warnings` 沿用上一轮记录，未重跑。
