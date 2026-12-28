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
