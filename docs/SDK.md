# @flickdash/api · v1 预览

本地可信插件使用。公开接口以 [index.d.ts](../sdk/api/index.d.ts) 为准，运行时按会话从 [flickdash.js](../plugin-runtime/src/flickdash.js) 注入。仅在子进程中可用。开发期通过 [tsconfig](../sdk/tsconfig.json) 的 paths 找到类型，无需 npm 下载。预览版本（`1.0.0-preview.1`）私有，不可发布。逐项实现状态、权限与边界见 [SDK_API_MATRIX.md](SDK_API_MATRIX.md)；作者工具见 [PLUGIN_CLI.md](PLUGIN_CLI.md)、[PLUGIN_DEVELOPMENT.md](PLUGIN_DEVELOPMENT.md)。

## 从命令到页面

1. 查看[列表样例](../sdk/examples/list.tsx)和[无界面样例](../sdk/examples/copy.ts)。每个命令默认导出一个函数。view 同步返回组件，no-view 异步执行后结束。主程序负责搜索、主题、焦点、返回与操作面板。
2. 运行 `npm run check:sdk`，TypeScript 检查正反用例，然后测试程序从样例编译 CommonJS，并启动独立运行器，以模拟宿主验证参数、会话隔离、权限错误、取消、Network/Secrets/OAuth 与生命周期。测试不会触碰真实剪贴板、网络或凭证库。
3. 样例构建目录为 `src-tauri/target/sdk-preview/sdk-sample/`。[清单](../sdk/examples/package.json)兼容两端入口规则，包名 name 与 id 一致，title 存显示名称，命令 list 的入口为根目录 list.js。样例为私有测试夹具，不上架。
4. 正式交付时每个命令打包为单个 CommonJS 文件，React、react/jsx-runtime、@flickdash/api 保持 external。商店 v1 的 commands[].entry 指向编译文件。源码清单、CLI 和 npm 分发尚未上线。禁止在浏览器或主 WebView 中直接加载插件。
5. 关闭页面后旧回调失效。渲染只读，副作用放在用户动作或无界面命令里。失败在命令内处理，禁记用户内容。平台不支持时显示可恢复的错误。翻译由插件自己的词典提供，主程序负责内置动作文案。

## 调用面

| 能力 | 预览契约 |
| --- | --- |
| List、Grid、Detail、Form | 只使用声明中的项目、分组、详情、表单字段。列表项 ID 在刷新和排序后不变，不传 HTML、style 或 className；`Form.useFormValues()` 读取会话表单值 |
| ActionPanel、Action | 主动作在前，绑定当前 ID，禁用时不可触发。复制/粘贴/打开通过宿主与对应权限，表单使用 SubmitForm。危险操作放末尾并调用 confirmAlert |
| useNavigation、popToRoot、closeMainWindow | push 元素、pop 一层、回主页、关闭面板，遵守[交互规范](design/INTERACTION_SYSTEM.md) |
| Clipboard | readText / copy / paste / clear 返回 Promise；读、写、粘贴分别需要 `clipboard.read/write/paste`。请求失败返回稳定错误码，不能把复制当作粘贴成功 |
| Storage | getItem 返回字符串或 undefined，setItem 和 removeItem 操作插件命名空间（需 `storage`），禁止存凭证 |
| getSelectedText | 请求当前选区文本（需 `selection.read`），未选中时返回 null，平台不支持或权限不足时拒绝；支持 `AbortSignal` |
| getPreferenceValues | 读取本次启动的偏好副本（结构化克隆），未知字段先检查类型 |
| showHUD、showToast、confirmAlert、open | 宿主提示、确认和目标打开；`open` 需 `open` 权限。确认失败按取消处理。调用前验证目标，不拼 Shell |
| Network.fetch | 宿主发起 HTTPS 请求；需 `network` 权限并声明 `network` 域名白名单；禁止重定向、默认 15s 超时、2 MiB 响应上限；TLS 校验证书；`AbortSignal` 与会话结束会发送 `cancelHostCall`，Rust 按调用/会话取消并关闭在途 socket，取消后不回复迟到结果；Windows 的宿主等待每 50 ms 检查一次取消，底层请求仍受原超时约束 |
| Secrets | get/set/delete/list；需 `secrets`；只存系统凭证库，按插件命名空间隔离，不进入 Storage/SQLite/日志/渲染树 |
| OAuth.PKCEClient | authorizationRequest / authorize / getTokens / setTokens / removeTokens；需 `oauth`；宿主管理 state/verifier 与令牌存储，换票由插件经 Network 完成 |
| environment / FlickdashError / cancelledError | 环境是每会话隔离快照（主题、locale、命令、扩展名/版本、路径）；错误带稳定 `code`，`: ` 后诊断文本不稳定 |

预览不承诺未列出的兼容接口。后台任务、直接文件访问、子进程、环境变量、通用 Cache/utils、AI/WindowManagement/BrowserExtension 等不在原生 SDK 中（仅保留 Raycast 兼容层的既有回归）。`Action.Trash/CreateSnippet/CreateQuicklink/ToggleQuickLook` 明确返回 `error.plugin.unsupported`。

## 版本、兼容与废弃

- 预览版 `1.0.0-preview.1` 可能调整；稳定后遵循语义化版本：新增可选 API 升次版本，删除/改名/改变默认行为升主版本。
- 废弃接口先标注 `@deprecated` 并保留至少一个大版本；文档记录替代项与迁移方法。Raycast 兼容层冻结扩张，仅做既有回归与迁移相关修复。
- 清单必须声明 `sdk: "@flickdash/api"`；`permissions`、`network` 显式列出，升级新增权限需用户再次确认，撤销即时生效。
- 每次扩展 API 同时更新：类型、运行时、Rust 宿主校验、权限声明、错误码词典、正反测试、双端支持矩阵与文档。
