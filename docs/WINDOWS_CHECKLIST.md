# Windows 实机验收清单

拿到 Windows 实体机或虚拟机后，按下面顺序逐项验收，结果回填到 `docs/STATUS.md`。

## 1. 获取安装包（二选一）

- 在 GitHub Actions 手动触发 `.github/workflows/ci.yml`（`workflow_dispatch`，`windows-latest`）。
- 若 Actions 额度不足，改用自托管 runner `.github/workflows/windows-self-hosted.yml`（标签 `flickdash-win`）。
- 安装后核对记录：安装包大小（目标 ≤ `15 MB`）、安装后磁盘占用、是否复用系统 WebView2。

## 2. 启动、热键与输入

- [ ] 安装并首次启动 Flickdash，无崩溃、无空白窗口。
- [ ] 全局热键呼出主面板并自动聚焦输入框，反复呼出/收起 10 次键盘均正常响应。
- [ ] 中文输入法（微软拼音等）组合输入、候选词确认、`Esc` 行为正常。
- [ ] 搜索并回车打开常见应用、快捷链接、计算器、`ms-settings:` 系统设置面板。
- [ ] `Esc` 收起主面板后焦点正确回到原先应用。

## 3. 托盘、语言与设置窗口

- [ ] `system_locale()` 识别系统语言，托盘菜单文字与当前语言一致。
- [ ] 在设置中切换 `zh-CN` / `en-US` 后，托盘菜单与界面立即更新，重启后保持。
- [ ] 独立设置窗口打开、搜索（`Ctrl+F`）、保存偏好并重启持久化。
- [ ] 开机自启开关（Run 注册表项）开启/关闭无报错。

## 4. 高频功能（M2）

- [ ] 剪贴板历史捕获文本/链接/代码/颜色/图片，排除规则生效，粘贴回原应用正常。
- [ ] 文本片段搜索、展开与光标位置预览正常。
- [ ] 文件搜索处理 Windows 盘符与 UNC 路径、重复文件名消歧正常。
- [ ] 窗口布局操作与多屏 DPI 缩放（如 125% / 150%）符合预期。
- [ ] 窗口搜索页列出真实显示器，动作面板的「移动到 …」能把窗口移到另一块屏幕并保留相对位置。
- [ ] 进程页 CPU 数值与任务管理器大致一致（当前为生命周期均值），结束进程前身份校验生效、PID 复用不会误杀。

## 5. 拖动虚线覆盖层（待实现）

- [ ] 当前 `src-tauri/crates/platform/src/drag_guides.rs` 的几何逻辑（`compute_guide_layout` / `guide_segments`）已跨平台单测通过，Windows 原生覆盖层暂为 no-op 桩。
- [ ] 在 Windows 上补齐 `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` 分层覆盖层，复验拖动显示、对齐提亮、松手隐藏。

## 6. 插件运行时（按需）

- [ ] 未启用插件时不启动 Node.js 子进程。
- [ ] 启用插件并跑通 1–2 个双端常用插件主流程（列表、表单、动作、HUD/Toast）。
- [ ] 退出插件或主程序后无残留 Node.js 子进程。

## 7. 插件运行时隔离（AppContainer + Job Object）

以下 2026-12-28 记录保留上一轮证据。当前统一基线的复测和待验项见 [STATUS.md](STATUS.md#2026-12-29--双端真机验收第一阶段)。

- [x] （macOS 交叉编译）`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 通过；下列运行项仍须 Windows 实机。
- [x] **已通过（Windows 实机，2026-12-28）** `cargo test -p flickdash-platform --offline -- --test-threads=1` 236 项全部通过，其中 `windows_job_containment_tracks_and_terminates_the_child` 实际运行通过；`windows_sandbox::probe` 新增 10 项真机探针全部通过（真实 `spawn_in_container` 启动真实 Node，见下）。
- [x] **已通过** Node 子进程无控制台窗口：`the_runtime_has_no_console_window` 用 `EnumWindows`/`IsWindowVisible` 断言可见顶层窗口为 0（`CREATE_NO_WINDOW`）。
- [x] **已通过** 关闭插件 / 强制结束宿主后无残留 `node.exe`：`the_job_closes_with_the_runtime` 用 ToolHelp 快照断言进程数在结束前后一致；隐藏自检退出后 `Get-Process node` 仍只有验收前已有的两个进程。
- [x] **已通过** 子进程派生被拒绝：`the_container_cannot_start_a_child_process`（容器 + Job 下 `child_process.spawn` 无法产生新 `node.exe`，进程计数不增）；`the_node_permission_model_denies_child_processes`（Node 26 `--permission` 直接返回 `ERR_ACCESS_DENIED`）。**结论：容器 + Job 路径下 `spawn` 会阻塞事件循环而不是立刻报错，生产路径由 Node 权限模型快速拒绝；两条证据都记录在探针里。**
- [x] **已通过（探针模拟）** 嵌套 Job：`the_container_starts_inside_a_nested_job` 先把测试进程加入一个外层 Job，再启动 AppContainer + Job，探针正常完成。**待验**：在真实 Windows Terminal / VS Code 终端里手工启动 Flickdash 再跑一遍（界面应正常或显示 `error.plugin.sandbox_unavailable`）。
- [x] **已通过** `FLICKDASH_PLUGIN_SANDBOX=off`：`the_diagnostic_switch_skips_the_container` 证明容器跳过（可读宿主用户文件）；`the_windows_runtime_keeps_the_permission_model_in_every_mode` 证明开关打开/关闭时 `--permission` 与 `--preserve-symlinks-main` 都保留。自检在 `off` 下同样退出码 0，测后已移除该环境变量。
- [x] **已通过** AppContainer 内可加载真实 Node 与 hello-world / other-world 插件：隐藏自检（隔离 `FLICKDASH_DATA_DIR`/`FLICKDASH_PLUGIN_DIR`/`HOME`/`USERPROFILE`，内存剪贴板，`FLICKDASH_NODE` 指向 `C:\Program Files\nodejs\node.exe`）退出码 0，输出 `SELFTEST OK`，覆盖视图渲染、动作、剪贴板、Toast、no-view、存储、跨扩展启动限制、运行中卸载与重扫。**待验**：Node < 20 的旧版本（本机只有 Node 26.15.1）。
- [x] **已通过** 无 `internetClient` / `privateNetworkClientServer`：探针对 `1.1.1.1:443`、`192.0.2.1:80`（RFC 5737 保留段）与真实监听的 `127.0.0.1:<port>` 全部连接失败（返回值 0）。
- [x] **已通过** 只能读取授权目录：探针 `read_plugin`/`read_runtime`/`read_node`/`list_plugin` 为 1，`read_user`（临时用户目录文件）为 0；`write_plugin`/`write_data`/`write_user` 全为 0（写入必须回宿主，自检里的 plugin storage 即走宿主）。**已记录偏差**：`C:\Windows\win.ini` 在 AppContainer 这层是可读的（Windows 默认给 `ALL APPLICATION PACKAGES` 系统目录只读权限），由第二层 Node `--permission` 拒绝（`the_node_permission_model_limits_the_runtime_to_the_granted_roots`：`read_win_ini=0`、`read_user=0`、`read_node=0`、`read_plugin=1`、`write_plugin=0`）。
- [x] **已通过** 两套 Node 安装路径：`every_installed_node_runs_in_the_container` 逐一启动 `C:\Program Files\nodejs\node.exe` 与 fnm 用户目录下的 `node.exe`（mklink/硬链接的真实路径）并都输出 `ready`；容器 ACL 授权失败只被忽略（`grant_access` 返回 `Err` 不终止、不放宽），已确认没有给祖先目录/盘根/用户主目录加任何 ACE（试验后已用 `icacls /remove` 清掉残留，只保留 Node 安装目录的读取权限）。
- [x] **已通过** `FLICKDASH_PLUGIN_SANDBOX=off` 仅跳过 AppContainer/Job，Node 20+ 权限参数仍附加（同上单元测试 + 探针）。
- [x] **已通过** 商店 / 第三方入口仍仅受信：本轮未安装任何第三方插件，`FLICKDASH_SELFTEST_INSTALL` 只用仓库内 `plugins/hello-world`、`plugins/other-world` 合成夹具。

**已实现的关键修正（Windows 真机暴露）**

- AppContainer 环境块必须包含 `LOCALAPPDATA`（缺失时 `CreateProcessW` 返回 `0x800700CB` `ERROR_ENVVAR_NOT_FOUND`）。生产使用隔离目录 `<data_dir>\runtime-local-app-data`；Windows 会把低盒令牌的 `LOCALAPPDATA` 重写为 `<隔离目录>\Packages\flickdash.pluginruntime\AC` 并在其下生成 `TEMP`/`TMP`，不泄漏真实用户配置路径（探针逐项断言环境只有这 5 个变量且都在隔离目录内）。
- Node 会把主模块解析成真实路径，AppContainer 无法 `lstat` 授权目录以上的祖先（盘根返回 `EPERM`）。Windows 的 Node 参数因此追加 `--preserve-symlinks-main`（`sandbox.rs`），不通过给祖先目录加 ACE 绕过（给 `AppData\Local` 加可继承 ACE 触发过分钟级 NTFS 继承遍历，已回退并清理）。
- `std::fs::canonicalize` 在 Windows 返回 `\\?\` 前缀，与 Node 权限模型允许列表的拼写不一致会导致 `ERR_ACCESS_DENIED`。`sandbox.rs` 的 `canonical()` 在 Windows 去掉了该前缀。
- AppContainer profile 创建会并发竞争（`CreateAppContainerProfile` 返回 `0x8000FFFF`）。`ensure_container_profile` 先 `DeriveAppContainerSidFromAppContainerName`，失败再创建或按已存在处理。

## 8. 商店签名与更新回滚（2026-12-28 新增）

- [x] **已通过（单元级，Windows 实机 cargo test）**：未签名索引在要求签名时返回 `error.store.signature_required`（`store_cmd::tests::unsigned_registry_is_rejected_only_when_signature_is_required`）；篡改/错误签名返回 `error.store.signature_invalid`（`store_registry` 的 Ed25519 验签用例）；生产公钥为 32 字节 Ed25519 密钥（`production_registry_public_key_is_a_32_byte_ed25519_key`）；`FLICKDASH_ALLOW_UNSIGNED_REGISTRY` 的豁免策略由 `signature_policy_requires_a_key_in_release_and_allows_explicit_opt_out` 覆盖；非 https 地址在建连前就被拒绝（`fetch_registry_rejects_non_https_urls_before_connecting`）。
- [x] **已通过（自动化，2026-12-29）**：release profile 的 `store_cmd::tests::live_signed_registry_fetch_verify_install_and_uninstall` 用编译期生产公钥拉取并验签已发布索引；实体 `npm run app:build` 包内打开商店的 GUI 路径仍待验。
- [ ] **待验** `FLICKDASH_ALLOW_UNSIGNED_REGISTRY=1` 的本地豁免实际读取未签名索引。
- [x] **已通过（自动化，2026-12-29）**：`live_signed_registry` 单测与隐藏自检 `FLICKDASH_SELFTEST_STORE=1` 真实拉取签名索引并下载 `hello-flickdash-0.1.0.zip` → 校验 sha256/size → `stage_verified` + `commit_verified` 安装 → 读取安装后的权限/域名元数据 → 启用 → 运行 `Say Hello`（HUD `Hello from Flickdash Store!`）；商店 UI 的权限清单展示仍待实窗。
- [ ] **待验** 更新失败（断网 / 截断归档 / 摘要不符）后旧版本仍可运行，权限与已撤销状态保持。
- [x] **已通过（自动化，2026-12-29，无凭证样例）**：隐藏自检卸载后插件目录、索引命令均消失；带凭证扩展的凭证清理仍待验。

**当前准入**：继续执行已验签商店条目和包指纹的受信门禁。双端下载、安装、运行与卸载已通过 2026-12-29 自动化；更新回滚仍以 `store_interop` 本地互操作测试为准，商店 UI 实窗交互、带凭证扩展与嵌套终端场景仍待验。签名索引及原生样包的发布记录见 [扩展平台路线](EXTENSIONS.md)。
