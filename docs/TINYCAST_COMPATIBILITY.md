# Tinycast 与 Raycast 数据参考地图

2026-12-21 建立。Tinycast（`/Users/jerry/Project/tinycast`，AGPL-3.0）只读参考，不修改其文件或 Git 状态。默认独立实现，不复制源码；确需复用前，在 `THIRD_PARTY.md` 单独评估并记录。

## 1. 与 Flickdash 的关键技术差异

Tinycast 用 JavaScriptCore，需要自行模拟 Node.js 能力。Flickdash 用独立 Node.js 子进程，原生提供 Buffer、Stream、HTTP、Events、URL、WebSocket 等能力。因此，Tinycast 的 `node-shims.js`、`buffer.js`、`streams.js`、`websocket.js` 等兼容文件不能直接照搬。应优先复用真实 Node.js，重点参考它的组件协议、API 语义和宿主能力。

## 2. 参考路径

| Tinycast 文件 | 值得研究的行为 | 对应 Flickdash 位置 |
| --- | --- | --- |
| `Scripts/raycast-runtime/src/reconciler.js` | 元素槽位、函数处理器句柄、动作回传 | `plugin-runtime/src/reconciler.js` |
| `Scripts/raycast-runtime/src/api/components.js` | Raycast 组件树结构 | `plugin-runtime/src/api.js` |
| `Scripts/raycast-runtime/src/api/index.js` | `@raycast/api` 导出面 | `plugin-runtime/src/api.js` |
| `Scripts/raycast-runtime/src/api/system.js` | 剪贴板、系统、应用、文件能力 | `src-tauri/src/plugin.rs`、`commands.rs`、`tools.rs` |
| `Scripts/raycast-runtime/src/api/oauth.js` | OAuth 与登录会话 | 待实现 Rust 凭证能力 |
| `Scripts/raycast-runtime/src/modules.js` | 模块解析与兼容边界 | `plugin-runtime/src/loader.js` |
| `Scripts/raycast-runtime/src/host.js` | 宿主消息协议 | `src-tauri/crates/core/src/host.rs`、`protocol.rs` |
| `Scripts/raycast-runtime/fixtures.mjs` | 兼容性测试夹具 | `plugin-runtime/test/`、`scripts/plugin-compat.mjs` |
| `Scripts/raycast-runtime/src/node-shims.js` | macOS 专属假设与 Node 模拟 | 仅对照，不直接复用 |
| `Tinycast/Features/Extensions/Service/ExtensionRuntime.swift` | 插件运行与会话生命周期 | `src-tauri/src/plugin.rs`、`state.rs` |
| `Tinycast/Features/Extensions/Service/ExtensionHostBridge.swift` | 宿主能力桥接 | `src-tauri/src/plugin.rs` |
| `Tinycast/Features/Extensions/Service/ExtensionInstaller.swift` | 插件安装 | `src-tauri/crates/core/src/registry.rs` |
| `Tinycast/Features/Extensions/Service/ExtensionManager.swift` | 插件管理 | `src-tauri/src/plugin.rs`、`registry.rs` |
| `Tinycast/Features/Extensions/Service/ExtensionStorage.swift` | 插件独立存储 | `src-tauri/crates/core/src/storage.rs` |
| `Tinycast/Features/Extensions/Service/ExtensionCatalog.swift` | 插件目录与元数据 | 插件中心前期调研 |
| `Tinycast/Features/Extensions/Service/ExtensionStoreClient.swift` | 商店接口 | 插件中心前期调研 |
| `Tinycast/Features/Extensions/Service/ExtensionSignInSession.swift` | 登录认证 | OAuth 能力前期调研 |
| `Tinycast/Features/Extensions/Service/ExtensionFetcher.swift` | 网络请求 | 插件能力安全调研 |
| `Tinycast/Features/Extensions/Service/ExtensionMenuBarHost.swift` | 菜单栏插件 | `MenuBarExtra` 后续任务 |
| `Tinycast/Features/Extensions/Service/SymbolCatalog.swift` | 图标与符号 | `plugin-runtime/src/api.js`、前端图标资源 |

## 3. 当前对照状态

`fixtures.mjs:570` 表明 Tinycast 测试过 `@raycast/utils` 依赖的 `node-fetch`。Flickdash 的 `loader.js` 目前只替换 `react`、`@raycast/api` 等少数模块，未单独提供 `@raycast/utils`。后续优先验证“插件编译时打包真实 utils，Flickdash 只兼容 `@raycast/api` 和宿主能力”的路线。具体许可证与复用范围待单独评估。

## 4. 下一步研究任务

1. 建立 `@raycast/api` 和 `@raycast/utils` 的逐项能力对照，明确 Flickdash 的支持情况、缺失点和优先级。
2. 对照组件行为、动作、快捷键、表单、Markdown、Grid 图标与附件。
3. 研究插件安装、资源、依赖编译、版本和偏好流程，评估能否支持本地可信源自动安装。
4. 研究宿主能力和 OAuth，为跨平台 Rust 接口设计提供依据。
5. 参考现有测试夹具，独立建立 Flickdash 兼容性回归集。
6. 把每项结论更新回本文和 `docs/HANDOFF_2026-12-21.md`。
