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

## 7. 插件运行时隔离（AppContainer + Job Object，2026-12-28 新增）

- [x] （macOS 交叉编译）`cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 通过；下列运行项仍须 Windows 实机。
- [ ] `cargo test -p flickdash-platform --target x86_64-pc-windows-msvc` 中 `windows_job_containment_tracks_and_terminates_the_child` 通过（macOS 上无法运行）。
- [ ] 启用插件后任务管理器确认 Node 子进程无控制台窗口（`CREATE_NO_WINDOW`），功能正常、无卡顿。
- [ ] 关闭插件 / 强制结束宿主进程后，`tasklist` 无残留 Node 子进程（`KILL_ON_JOB_CLOSE`）。
- [ ] 插件代码尝试派生进程（`child_process` 或 Node <20 的等价路径）时被拒绝且主程序不崩溃。
- [ ] 在 Windows Terminal / VS Code 终端等嵌套 Job 环境启动 Flickdash 时，插件仍能启动；失败时界面显示 `error.plugin.sandbox_unavailable` 而不是静默放行。
- [ ] 设置 `FLICKDASH_PLUGIN_SANDBOX=off` 后 Job 不挂接（诊断开关）。
- [ ] AppContainer 内可加载真实 Node 与 hello-world 插件，输出正常；Node <20 也能在 AppContainer + Job 内启动（无 Node 权限模型时仍受 OS 容器限制）。
- [ ] AppContainer 内无 `internetClient` / `privateNetworkClientServer` 能力：访问外网、局域网与 localhost 端口均被拒绝。
- [ ] AppContainer 内不能读取宿主主目录或任意用户文件，只能读取插件目录、插件数据目录、运行时与 Node 安装目录；不能修改这些目录或用户数据（写入必须回宿主）。
- [ ] `Program Files` 安装的 Node 与版本管理器（用户目录）安装的 Node 都能启动；检查 ACL 记录，确认辅助授权失败只会拒绝读取而不会放宽权限。
- [ ] `FLICKDASH_PLUGIN_SANDBOX=off` 仅跳过 AppContainer/Job 作诊断，Node 20+ 权限参数仍附加。
- [ ] 在 AppContainer + Job 真机验收完成前，确认商店 / 第三方插件入口仍保持仅受信状态。

## 8. 商店签名与更新回滚（2026-12-28 新增）

- [ ] release 构建（编译期 `FLICKDASH_REGISTRY_PUBLIC_KEY`）拉取已签名索引成功；未签名索引返回 `error.store.signature_required`；篡改签名返回 `error.store.signature_invalid`。
- [ ] `FLICKDASH_ALLOW_UNSIGNED_REGISTRY=1` 仅作本地验收豁免，能读取未签名索引。
- [ ] 真实归档从签名索引下载 → 校验 sha256 → 安装成功；安装后能看到权限清单。
- [ ] 更新失败（断网 / 截断归档 / 摘要不符）后旧版本仍可运行，权限与已撤销状态保持。
- [ ] 卸载清理插件目录与凭证，无残留。
