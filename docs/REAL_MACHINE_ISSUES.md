# 真机实测问题与根因分析（2026-12-23）

本文件记录 macOS 开发版真机验收中发现的 6 个核心可用性问题、根因定位、修复策略与复测标准。

## 问题总览

| 编号 | 模块 | 现象 | 严重度 | 根因 |
| --- | --- | --- | --- | --- |
| P1 | 剪贴板历史 | 默认提示「剪贴板历史已停用，仅在内存剪贴板模式下记录」 | 高 | 默认门控未开启真实系统剪贴板监听，且无后台轮询循环 |
| P2 | 快捷链接（Quicklinks） | 含 `{Query}` 的链接直接显示原样 URL，没有参数输入框 | 高 | 缺少 `{Query}` / `{argument}` 解析与搜索栏内联参数输入 UI |
| P3 | 浏览器书签 | 搜索关键词返回「没有匹配的书签」，同机 Raycast 正常命中 | 高 | 需排查真实浏览器书签目录发现、解析或 IPC 调用链路 |
| P4 | 窗口管理 | 打开提示「仅在 FLICKDASH_WINDOW_LAYOUT=preview 模拟模式下开启」 | 高 | 窗口操作默认门控关闭，且根列表未直接暴露「左半屏/右半屏/居中/最大化」等命令 |
| P5 | Raycast 数据导入 | 「选择文件」要求手输绝对路径；手动输入路径和密码后仍无法解析 | 高 | 未接入系统原生文件选择对话框；需排查真实 `.rayconfig` / JSON 解析报错 |
| P6 | 面板激活与窗口样式 | 呼出时后面应用（如微信）出现失焦边框/阴影变化；面板圆角外有直角灰框 | 中 | 使用普通 `NSWindow` 激活应用而非 `NSPanel`（`NonactivatingPanel`）；窗口背景/阴影未透明裁切 |

## 逐项分析与修复计划

### P1 · 剪贴板历史
- **原因**：仅在 `FLICKDASH_CLIPBOARD=memory` 时启用内存记录，真实系统剪贴板后台轮询未默认接线。
- **修复方向**：接入 macOS `NSPasteboard` 变化监听（通过 `changeCount` 轻量轮询，不输出正文到日志），设置页提供开关与排除列表；保留 `FLICKDASH_CLIPBOARD=memory` 给自动化测试。

### P2 · Quicklinks 动态参数
- **原因**：`link.rs` 与 `SearchBar.tsx` 缺少 `{Query}` / `{argument}` 占位符检测和内联参数输入态。
- **修复方向**：解析占位符，在搜索栏右侧渲染内联 `Query` 输入框，回车时 URL 编码并替换后打开。

### P3 · 浏览器书签
- **已定位根因**：本机 `~/Library/Application Support/Google/Chrome/Default/Bookmarks` 文件存在（273 KB），但读取时报 `Operation not permitted`（macOS TCC 限制：需要「完全磁盘访问权限」或浏览器数据访问授权）。`src-tauri/src/bookmarks.rs` 用 `if let Ok(raw) = std::fs::read_to_string(...)` 静默吞掉了错误，导致前端只看到空列表「没有匹配的书签」。
- **修复方向**：将 `PermissionDenied` 等读取错误明确返回给前端，在 `BookmarksView` 中展示清晰的权限提示与设置引导按钮（不输出书签内容）。

### P4 · 窗口管理
- **原因**：`FLICKDASH_WINDOW_LAYOUT=preview` 默认未开，且 `window_ops.rs` 默认 `enabled=false`；真正的窗口布局命令没有直接出现在启动器根搜索列表中。
- **修复方向**：将常用布局命令（左半屏/右半屏/居中/最大化/还原）注册到根列表；macOS 接入真实 `AXUIElement` 窗口读写并在无权限时引导授权。

### P5 · Raycast 导入
- **原因**：前端未接入原生文件选择器；需针对真实导出格式定位解析失败原因。
- **修复方向**：接入系统原生文件选择对话框；完善解密与格式报错分类（不泄露密码）。

### P6 · 面板非激活焦点与圆角边框
- **原因**：macOS 上默认用普通窗口激活应用，导致前一个应用变为非活跃状态；WebView 窗口四角存在直角灰色阴影边框。
- **修复方向**：切换为 `NSPanel`（`NSWindowStyleMaskNonactivatingPanel`）或调整激活策略，并消除面板四角外的直角灰框。

## 修复记录与复测状态

| 编号 | 状态 | 备注 |
| --- | --- | --- |
| P1 | **已修复（待复测）** | `flickdash-platform` 接入 macOS `NSPasteboard` 读写与 `changeCount` 轮询；`tools.rs` 默认启用真实系统剪贴板并写入 SQLite `clipboard_items` 表（保留 `FLICKDASH_CLIPBOARD=memory` 给测试）；`SnippetsView` 启用剪贴板并真正写入系统剪贴板。 |
| P2 | **已修复（待复测）** | 新增 `src/quicklink.ts`（及 `src/quicklink.test.mjs`），在 `SearchBar.tsx` / `useLauncher.ts` / `App.tsx` 支持 `{Query}` 与 `{argument}` 大小写兼容识别、搜索栏内联查询词输入与回车 `encodeURIComponent` 替换后通过 `bookmark_open` 打开；文案已同步 `zh-CN.json` / `en-US.json` |
| P3 | **已修复（待复测）** | `src-tauri/src/bookmarks.rs` 不再静默吞掉 `PermissionDenied`，返回 `error.bookmarks.permission_denied` 并补齐中英文提示；复测需给 Ghostty 授予完全磁盘访问权限 |
| P4 | 待改造（需接 `AXUIElement`） | `tools.rs:185` 默认仅 `FLICKDASH_WINDOW_LAYOUT=preview` 开启，需把布局命令放到根列表并接入真实窗口读写 |
| P5 | 待改造（需原生文件框 + 报错样本） | `ImportPage.tsx` 未接入原生文件选择器（`NSOpenPanel` / `tauri-plugin-dialog`）；真实 `.rayconfig` 失败原因待补充报错截图 |
| P6 | **已修复（已通过真机复测 2026-12-23）** | **最终根因**：① `window.to_panel::<FlickdashPanel>()` 子类化后不会自动加上 `NSWindowStyleMask::NonactivatingPanel`；② `show_window()` 里仍调用了 `window.show()` 和 `window.set_focus()`，`tao` 的 `set_focus()` 在 macOS 上会主动激活整个应用，导致后方微信左上角红黄绿三点置灰。**最终方案**：① `src-tauri/tauri.conf.json` 保持 `"shadow": false` 消除四角直角阴影；② 在 `src-tauri/src/lib.rs` 的 `to_panel` 成功后显式调用 `panel.add_style_mask(StyleMask::empty().nonactivating_panel().value())`；③ 在 `show_window()` 的 macOS 分支改为直接调用 `panel.show_and_make_key()`（仅发送 `makeFirstResponder`、`orderFrontRegardless`、`makeKeyWindow`，不激活应用）。 |

## 第二轮复测新增问题（2026-12-23 上午）

| 编号 | 现象 | 根因 | 状态 |
| --- | --- | --- | --- |
| P7 | 书签列表是无样式的圆点列表、没有选中高亮 | `BookmarksView.tsx` 用了 `result-list` / `result-row`，而真实样式类是 `.results` / `.row` / `.row.selected` | **已修复** |
| P8 | 书签视图里打字没有结果 | 进入书签视图时只调用了一次 `bookmarksSearch("", 50)`，没有监听 `query` 变化 | **已修复**：补 80ms 防抖的 `useEffect` |
| P9 | 设置页 `↑`/`↓` 打开时切换不了 | 方向键监听只挂在左侧搜索框 `<input>` 上，未聚焦时按键无效 | **已修复**：提升到 `window` 级监听并排除表单输入；选中项改为实心高亮 + 自动滚动进视口 |
| P10 | 插件/子视图崩溃会导致整个面板白屏 | 没有错误边界 | **已修复**：新增 `src/components/ErrorBoundary.tsx`，分三层挂载（面板根 / 主内容区 / 设置页内容区），子视图崩溃时搜索栏与底栏仍可用 |
| P11 | 改前端 Hook 后热更新白屏，需要重启 `npm run app:dev` | React Fast Refresh 在 Hook 数量变化时会失配 | **已缓解**：根级 ErrorBoundary 提供「重新加载」按钮；今后改 Hook/Rust 后会在交付说明里明确标注需要重启 |
