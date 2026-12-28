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

1. ~~建立 `@raycast/api` 和 `@raycast/utils` 的逐项能力对照~~。2026-12-21 第一批已完成 `@raycast/api` 侧的逐项对照，见第 5 节；`@raycast/utils` 仍未对照。
2. 对照组件行为、动作、快捷键、表单、Markdown、Grid 图标与附件。
3. 研究插件安装、资源、依赖编译、版本和偏好流程，评估能否支持本地可信源自动安装。
4. 研究宿主能力和 OAuth，为跨平台 Rust 接口设计提供依据。
5. 参考现有测试夹具，独立建立 Flickdash 兼容性回归集。
6. 把每项结论更新回本文和 `docs/HANDOFF_2026-12-21.md`。

## 5. `@raycast/api` 逐项能力对照（2026-12-21 第一批）

对照依据是本仓库自己写的 `plugin-runtime/src/api.js`、`forms.js`、`icons.js`、`markdown.js`、`validation.js` 实际导出面，以及 `plugin-runtime/test/compat.test.mjs` 的 25 项兼容回归、`plugin-runtime/test/actions.test.mjs` 40 项动作回归与 `src/pluginTree.test.mjs` 33 项前端树回归。**不是**逐字复制 Raycast 的公开实现，而是按插件作者实际写出的调用面逐项归类。

状态含义：**已支持** = 有实现且有回归用例；**部分** = 能调用但语义收窄或只覆盖一部分；**拒绝** = 导出占位但调用即以可读原因失败；**未导出** = 名字不存在，导入会抛 `TypeError`。

### 5.1 组件

| Raycast API | Flickdash 状态 | 说明 |
| --- | --- | --- |
| `List` / `List.Item` / `List.Section` / `List.EmptyView` / `List.Dropdown` | 已支持 | 列表项支持标题、副标题、关键词、图标、访问器、ActionPanel 附属区 |
| `List.Item.Detail` / `List.Item.Detail.Metadata` | 已支持 | Metadata 槽位与 `TagList`、`Link` 分开归属（`plugin-runtime/src/reconciler.js`） |
| `List.Item.Accessories` | 部分 | 文本与图标类访问器可用；依赖真实文件缩略图与外部资源的附件不加载 |
| `Grid` / `Grid.Item` / `Grid.Section` / `Grid.EmptyView` / `Grid.Dropdown` | 已支持 | `Grid.Item` 支持 `keywords`，动作面板挂在网格项上 |
| `Detail` / `Detail.Metadata` / `Detail.Metadata.TagList.Item` / `Detail.Metadata.Link` | 已支持 | Markdown 详情走自写安全解析器，见 5.4 |
| `ActionPanel` / `ActionPanel.Section` / `ActionPanel.Submenu` | 已支持 | `⌘K` / `Ctrl+K` 打开动作列表，上下选择、回车执行 |
| `Form` + 全部子字段 | 已支持 | `TextField` `PasswordField` `TextArea` `Checkbox` `Dropdown` `TagPicker` `DatePicker` `FilePicker` `Separator` `Description` `LinkAccessory` |
| `Form.useFormValues` | 已支持 | 读当前表单值，不必等待提交 |
| `FormContext` | 已支持 | 提交时给出字段与值 |
| `MenuBarExtra` / `.Item` / `.Submenu` / `.Section` / `.Separator` | 部分 | 运行时能构造并渲染；托盘默认关闭，未实机验证菜单栏行为 |
| `Action` / `ActionPanelItem` | 已支持 | 见 5.3 |
| `Form.FilePicker` | 部分 | 只返回文件名，不返回真实路径或文件内容，避免宿主暴露用户目录 |
| `Form.PasswordField` | 部分 | 只在内存中收集值，不写入数据库、不进 IPC 返回值、不进日志 |

### 5.2 导航与图标

| API | 状态 | 说明 |
| --- | --- | --- |
| `Navigation.useNavigation` | 已支持 | `push` / `pop` 走 `NavigationRoot`，切换会话后草稿隔离 |
| `Icon`（内置图标名 + `Color` / `COLOR_HEX`） | 已支持 | 自写图标目录 `plugin-runtime/src/icons.js`，未知名字回退到安全占位 |
| `Image` / `Image.Mask` | 部分 | 只接受受控来源；外部 URL 图片不加载，避免未校验的网络请求 |
| `environment` | 部分 | `platform`、`theme` / `appearance`、`textColor`、`commandName`、`commandMode`、`extensionName`、`locale` 由宿主在 `start_session` 注入；`canAccess()` 恒为 `false` |
| `Keyboard.Shortcut.Common` | 部分 | 只提供常量表，不注册真实全局快捷键 |
| `PopToRootType` / `GridFit` / `GridInset` / `GridItemSize` / `GridAspectRatio` / `DatePickerType` | 已支持 | 枚举值齐备 |

### 5.3 动作

| API | 状态 | 说明 |
| --- | --- | --- |
| `Action.CopyToClipboard` / `OpenInBrowser` / `Open` / `Paste` / `Push` / `SubmitForm` | 已支持 | `Push` 进入导航栈；`SubmitForm` 触发校验后回传值 |
| `Action.Trash` / `ShowInFinder` | 拒绝 | 导出占位，调用即拒绝，避免宿主代替用户做删除类操作 |
| `Action.CreateQuicklink` / `ToggleQuickLook` | 拒绝 | 同上 |
| `ActionPanel.Submenu` | 已支持 | 子菜单项可展开 |

### 5.4 宿主能力

| API | 状态 | 说明 |
| --- | --- | --- |
| `Clipboard.copy` / `readText` / `clear` | 已支持 | 只走内存模式（`FLICKDASH_CLIPBOARD=memory`），未接真实系统剪贴板 |
| `LocalStorage`（增删查清） | 已支持 | 按扩展隔离持久化，卸载即清理 |
| `Cache` | 已支持 | 进程内存缓存，支持过期时间，随运行时进程消亡 |
| `getPreferenceValues` | 已支持 | 读取 manifest 偏好；密码字段拒绝持久化 |
| `showToast` / `showHUD` | 已支持 | 走宿主消息，样式枚举齐备 |
| `confirmAlert` | 已支持 | 走宿主双向异步 `ConfirmBroker` + `ConfirmDialog.tsx`，支持确认/取消、30s 超时与会话关闭自动取消；无响应安全回退 `false` |
| `open` / `closeMainWindow` | 已支持 | `open` 目标仍受宿主白名单校验 |
| `clearSearchBar` / `captureException` / `updateCommandMetadata` | 已支持 | 空实现或安全空操作 |
| `getApplications` | 已支持 | 只读应用索引，按 `path` 可选过滤；不暴露索引外的路径 |
| `getFrontmostApplication` | 已支持 | 走平台层前台应用查询；测试可注入固定值（`AppState::frontmost_override`） |
| `launchCommand` | 部分 | 受控启动：可启动应用、快捷链接与**已启用**的插件命令；拒绝内置命令，拒绝同扩展递归启动，启动链深度 ≤3 |
| `openExtensionPreferences` / `openCommandPreferences` | 已支持 | 走宿主事件 `launcher://plugin-preferences`，前端打开对应扩展的偏好面板 |
| `OAuth.PKCEClient`（`authorizationRequest` / `authorize` / `getTokens` / `setTokens` / `removeTokens`） | 部分 | 宿主托管 PKCE 状态机与令牌存取：令牌只进凭证库，不进 SQLite、不进日志；宿主不做网络交换，令牌由插件自行换取后交回 |
| `getPreferenceValues`（密码字段） | 部分 | 密码偏好走 `SecretStore`：设置页只见布尔值，插件运行时才拿到明文 |
| `popToRoot` | 已支持 | 走 `System.popToRoot` → `launcher://pop-to-root`，停止会话回到根视图并按 `clearSearchBar` 清空搜索框 |
| `trash` / `showInFinder` / `getDefaultApplication` | 拒绝 | 导出占位并以可读原因拒绝，不静默失败 |
| `getSelectedText` | 部分 | macOS 走辅助功能 API 读取当前聚焦元素的选中文本；需要「辅助功能」权限，无权限时报 `error.selection.permission_denied`；Windows 暂未实现，报 `error.selection.unsupported` |
| `getSelectedFinderItems` | 部分 | macOS 走辅助功能 API 读取文件管理器当前选中的文件路径（只接受绝对路径，去重且上限 64 条）；Windows 暂未实现，报 `error.selection.unsupported` |
| `getFrontmostBrowserTab` | 已支持 | 走宿主 → 浏览器扩展 Native Messaging；扩展未连接时报 `error.browser_extension.not_connected`，不再用空数组冒充成功 |
| `BrowserExtension.getTabs` | 已支持 | 同上，未连接时报同一错误码 |
| `WindowManagement` | 部分 | `getWindowsOnActiveDesktop` / `getActiveWindow` / `setWindowBounds` 已接通宿主：Windows 用 `EnumWindows` 与 `SetWindowPos` 真实执行，macOS 用 CoreGraphics 窗口列表读取窗口；移动窗口受 `FLICKDASH_ENABLE_WINDOW_OPS` 门控，未开启时报 `error.window.disabled`；`getDesktops` 报 `error.window.unsupported`（两端都还没有虚拟桌面枚举） |
| `AI`（`ask` 等） | 拒绝 | 命名空间存在，成员调用即拒绝 |
| `OAuth`（`authorize` / `refreshAccessToken` / `getAccessToken` 顶层函数） | 拒绝 | 顶层便捷函数拒绝；只有 `OAuth.PKCEClient` 一条路径可用 |
| `MenuBarExtra` 之外的菜单栏能力 | 拒绝 | 托盘默认双关闭，未接 |

### 5.5 仍缺少的能力（差距清单）

1. **模态确认**：`confirmAlert` 已在第三批接入宿主双向异步确认弹窗（`ConfirmBroker` + `ConfirmDialog.tsx`），实机 GUI 交互待验。
2. **系统选区与浏览器标签**：已在第十五批接上宿主链路。`getSelectedText` 与 `getSelectedFinderItems` 的 macOS 实现依赖辅助功能权限，Windows 端仍报 `error.selection.unsupported`；`getFrontmostBrowserTab` 需要浏览器扩展真实加载并连上 Native Messaging，链路已通但实机未验。
3. **窗口管理**：`WindowManagement` 的窗口枚举、当前窗口与 `setWindowBounds` 已接通，macOS 经辅助功能 `AXUIElement` 真实移动窗口、Windows 经 `SetWindowPos` 执行（受 `FLICKDASH_ENABLE_WINDOW_OPS` 门控）；窗口搜索页另有「移动到显示器」动作（`window_move`，保留相对位置并换算跨屏 DPI）。macOS 的窗口列表来自 CoreGraphics（窗口标题在没有录屏权限时为空），跨屏与虚拟桌面（`getDesktops`）两端仍待实机验证。
4. **OAuth 与凭证**：宿主托管的 PKCE 状态机、令牌存取与撤销已接通（第四批 R1），但系统凭证库适配仍是内存后端，真实 Keychain 与真实授权服务器往返待做。
5. **真实剪贴板与真实文件**：隐私策略引擎、授权目录白名单与增量合并已接入宿主与设置页（第四批 R3），真实系统剪贴板与真实目录索引仍属于 M2。
6. **外部资源加载**：图片、附件、远程字体一律不加载，安全优先，功能受限。
7. **`@raycast/utils`**：运行时模块 shim 已正式接入（第四批 R2），`require("@raycast/utils")` 可用，`showFailureToast` 默认接到宿主 `showToast`，见 5.6。
8. **菜单栏实机行为**：`MenuBarExtra` 有运行时结构但托盘默认关闭，未实机验证。
9. **C7 兼容报告脚本**：第二批已落地 `scripts/plugin-compat.mjs`，第四批补齐 4 个高复杂度夹具（utils、confirmAlert、OAuth、密码偏好），实机插件仍待验。
10. **跨扩展 `launchCommand`**：受控启动已实现并有自检覆盖，跨扩展真实调度与失败回滚仍待实测。

### 5.6 `@raycast/utils` 逐项对照（2026-12-22 第三波）

| `@raycast/utils` API | Flickdash 状态 | 说明 |
| --- | --- | --- |
| `Cache` / `CacheStore` | 已支持 | 进程内存缓存，支持 TTL 过期、键/全局订阅与退订、键长度与值大小上限校验 |
| `useCachedState` | 已支持 | 基于 React 19 `useSyncExternalStore` 与 `Cache` 订阅同步 |
| `useCachedPromise` | 已支持 | 支持缓存命中去重、TTL 失效、`AbortSignal` 取消，卸载时自动中止且不缓存过期结果 |
| `useFetch` | 部分 | 不允许插件自行联网；仅在宿主注入 `fetcher` 时执行并支持 `AbortSignal` 取消，否则以可读错误拒绝 |
| `useForm` / `createFormController` | 已支持 | 维护初始值、设值、校验、错误映射、`isDirty` 脏状态与 `reset` 重置 |
| `useExec` | 部分 | 只接受命令 ID（不拼接 Shell 字符串），通过宿主 `System.runCommand` 分派并支持取消 |
| `showFailureToast` | 已支持 | 仅传递错误 `title` / `message`（不透传堆栈），通过可注入 `setToastSink` 输出 |
| `useAI` / `AI.useAI` | 拒绝 | 返回可读错误并拒绝 `revalidate`，不联网、不伪造模型输出 |
| `AbortError` / `InvalidCacheKeyError` | 已支持 | 取消与非法键的显式错误类型 |
