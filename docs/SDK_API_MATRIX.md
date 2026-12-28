# @flickdash/api 能力矩阵（1.0.0-preview.1）

状态以当前仓库的类型（`sdk/api/index.d.ts`）、运行时（`plugin-runtime/src/flickdash.js`、`api.js`）、Rust 宿主（`src-tauri/crates/core/src/capabilities.rs`、`permissions.rs`、`src-tauri/src/plugin.rs`）和自动化测试为准。未在实机离开模拟宿主验证的能力不会写成“已通过”。

图例：**已实现** = 类型、运行时、宿主校验/执行与自动化覆盖一致；**部分实现** = 主链路可用但存在明确边界；**待实现** = 尚未进入原生 SDK。

## 页面组件

| 能力 | 状态 | 契约与说明 |
| --- | --- | --- |
| `List` / `List.Item` / `List.Item.Detail` / `List.Section` / `List.EmptyView` | 已实现 | 声明式树；`isShowingDetail`、`isLoading`、`searchBarPlaceholder`、`onSearchTextChange`、`filtering`、`searchBarAccessory`；项目 `id` 稳定、无 HTML/CSS/DOM |
| `List.Dropdown` / `Grid.Dropdown` | 已实现 | `Item`、`Section`、`value/defaultValue/onChange`、`error`、`disabled` |
| `Grid` / `Grid.Item` / `Grid.Section` / `Grid.EmptyView` | 已实现 | `columns`、`aspectRatio`、`inset`、`itemSize`、`content` 图标；复用 List 的搜索与动作槽位 |
| `Detail` / `Detail.Metadata`（Label/Link/Separator/TagList） | 已实现 | Markdown、metadata、`isLoading`、动作面板；插件不提供原始 HTML |
| `Form` 字段 | 已实现 | `TextField`、`PasswordField`、`TextArea`、`Checkbox`、`Dropdown`、`DatePicker`、`TagPicker`、`FilePicker`、`Separator`、`Description`、`LinkAccessory`、`useFormValues()` |
| `ActionPanel` / `ActionPanel.Section` / `ActionPanel.Submenu` | 已实现 | 主动作、分组、子菜单；动作按当前稳定 ID 绑定，禁用项不可触发 |
| `Action` 与常用动作 | 已实现 | `Action` 基础属性（`title/subtitle/icon/onAction/disabled/style/shortcut/autoFocus`）；`CopyToClipboard`、`Paste`、`OpenInBrowser`、`Open`、`SubmitForm`、`Push` 均走宿主能力与权限 |
| `Action.Trash` / `CreateSnippet` / `CreateQuicklink` / `ToggleQuickLook` | 待实现 | 显式返回 `error.plugin.unsupported`，不会假装成功 |
| `Alert` / `Toast` / `ActionStyle` / `Icon` / `Color` | 已实现 | 稳定枚举与内置图标名；未知图标在树校验阶段拒绝 |

## 基础能力与宿主调用

| 能力 | 所需权限 | 状态 | 说明 |
| --- | --- | --- | --- |
| `Clipboard.readText` / `clear` | `clipboard.read` / `clipboard.write` | 已实现 | 每次调用经宿主权限表；读失败不伪装为空文本 |
| `Clipboard.copy` / `write` | `clipboard.write` | 已实现 | 只接受文本；错误返回稳定错误码 |
| `Clipboard.paste` / `Action.Paste` | `clipboard.paste` | 已实现（实机待验） | 宿主写剪贴板并调用平台粘贴；macOS/Windows 真实粘贴未在自动测试中执行 |
| `Storage.getItem/setItem/removeItem` | `storage` | 已实现 | 按插件 ID 命名空间隔离；单文件 JSON 存储；限制键长、值大小、条目数与配额；禁止存凭证 |
| `getSelectedText` | `selection.read` | 已实现（实机待验） | 返回 `string \| null`；支持 `AbortSignal`；无选区返回 `null` |
| `getPreferenceValues<T>()` | 无 | 已实现 | 每次会话读取本机持久化副本并通过结构化克隆返回；按插件/命令隔离 |
| `useNavigation().push/pop` | 无 | 已实现 | 会话内导航栈；不改变宿主主搜索框 |
| `popToRoot` | 无 | 已实现 | 触发宿主 `launcher://pop-to-root`，支持 `clearSearchBar` |
| `closeMainWindow` | 无 | 已实现 | 仅当前会话；关闭面板不取消已完成动作 |
| `showHUD` / `showToast` / `confirmAlert` | 无 | 已实现 | 提示与确认走宿主事件；确认超时按取消处理；错误码稳定 |
| `open` | `open` | 已实现 | 宿主校验目标，不允许 Shell 拼接或未授权协议 |
| `environment` | 无 | 已实现 | 每会话隔离快照（平台、主题、locale、命令、扩展名/版本、assets/extension/support 路径）；并发会话互不覆盖 |
| `FlickdashError` / `cancelledError` | 无 | 已实现 | `code` 为稳定错误码，`: ` 后为诊断文本；会话停止后旧回调失效 |
| `Network.fetch` | `network` + 域名声明 | 已实现（真实网络待验） | Rust 宿主在独立线程发起 HTTPS 请求：域名白名单、禁止重定向、默认 15s 超时、2 MiB 响应上限、`rustls` 证书校验；`AbortSignal` 与会话结束发送 `cancelHostCall`，宿主按调用/会话取消并关闭底层 socket，TLS 握手与响应读取立即中断，取消后不回复迟到结果 |
| `Secrets.get/set/delete/list` | `secrets` | 已实现（系统钥匙串实机待验） | 宿主按插件命名空间调用系统凭证存储；不进入 Storage/SQLite/日志/渲染树；系统存储不可用时返回稳定错误 |
| `OAuth.PKCEClient` | `oauth` | 部分实现 | 宿主生成 state/PKCE verifier、校验回调并存储/清除令牌（系统凭证库）；令牌交换由插件经 `Network.fetch` 完成；宿主尚未提供浏览器回调拦截/自动换票 |

## 错误码与生命周期

- 宿主拒绝的错误使用 `error.<域>.<原因>`：`error.permission.denied`、`error.permission.network_domain`、`error.network.*`、`error.storage.*`、`error.secret.*`、`error.oauth.*`、`error.plugin.session_stopped`、`error.plugin.unsupported`、`error.cancelled` 等；前端词典与 `check:i18n` 同步校验。
- 每次插件启动是独立会话；停止/关闭/权限撤销会清理该会话的未决宿主调用、form 草稿与回调入口。旧会话的回调即使被插件代码捕获，也只会得到 `error.plugin.session_stopped`，不会命中新会话。
- Node 运行时只在首个插件命令启动时派生；没有启用插件时不会启动 Node 子进程。插件脚本不进入 Tauri 主 WebView。运行时启动前清空宿主环境变量（Windows 仅保留 `SystemRoot`/`WINDIR`）；macOS 默认叠加 Seatbelt 与 Node 20+ 权限模型；Windows 已接入 AppContainer + Job Object（无出站网络能力、最小只读 ACL、受控句柄继承、单活动进程、1 GiB 内存上限、句柄关闭即回收进程树）并叠加 Node 20+ 权限模型。AppContainer 真机行为尚未验收，第三方安装保持关闭。

## 尚未进入原生 SDK 的能力

以下能力只存在 Raycast 兼容层（`@raycast/api` 内部 shim）或尚未实现，原生 `@flickdash/api` 不承诺：

- `AI`、`WindowManagement`、`BrowserExtension`、`getApplications`、`getFrontmostApplication`、`getSelectedFinderItems`、`launchCommand`（部分为兼容层宿主能力，未在原生 SDK 公开）。
- 通用 `Cache`、`useCachedPromise`、`useFetch`、`useForm` 等 Raycast utils 兼容 API（仅兼容层保留，冻结新增）。
- 后台任务、定时器/常驻进程、菜单栏扩展、原生模块加载、文件系统直接读写、子进程、任意环境变量。
- 系统级插件沙箱的 Windows 强制隔离（见 [PLUGIN_SECURITY.md](PLUGIN_SECURITY.md)）。

## 版本兼容与升级策略（预览期）

- 当前包版本 `1.0.0-preview.1` 为私有预览，不发布 npm。清单必须声明 `sdk: "@flickdash/api"`；宿主拒绝其他 SDK 名。
- 稳定版后采用语义化版本：新增可选字段/API 升次版本；删除、改名或改变默认行为升主版本；主版本并行期在类型和文档标注 `@deprecated` 与替代项，至少保留一个大版本并在 `docs/STATUS.md` 记录。
- 插件清单的 `permissions`/`network` 只能显式声明，新增权限在升级时重新确认；不得通过运行时静默扩权。
- 废弃流程：先在文档和类型注释标记、运行时保留兼容但不新增能力，再在下一个主版本移除；Raycast 兼容层不随原生 SDK 扩张。
