# 插件权限与安全模型

开放第三方插件前的核心原则：**默认拒绝、逐条宿主校验、按安装授权、权限变更再确认、可撤销且即时生效、运行时进程不接触主 WebView**。当前仍只允许受信/已审核插件，不能用类型检查或 Node `vm` 代替操作系统隔离。

## 信任边界

- 插件源码在独立 Node 子进程中执行，`plugin-runtime/src/loader.js` 只注入显式白名单模块（React、`@flickdash/api`、兼容层），屏蔽 Node 内置模块、`fetch`/`WebSocket` 与 `process.env`。这是**事故边界**，不是安全沙箱。
- 运行时子进程启动前调用 `env_clear()`，不继承宿主的环境变量（`PATH`、令牌、用户目录等）；Windows 只补回 Node 加载器必需的 `SystemRoot`、`WINDIR` 两个非敏感变量。测试用哨兵环境变量验证宿主环境不会泄漏到运行时，macOS 仅允许 Node 启动时由 CoreFoundation 生成的 `__CF_USER_TEXT_ENCODING`。
- 插件不能进入拥有 Tauri 权限的主 WebView，也不能直接调用 Tauri IPC；所有能力经 `hostCall` JSON 行协议交给 Rust。
- Rust 对每条消息重新解析会话、校验参数（`flickdash_core::capabilities::validate_args`）、核对清单声明与安装授权（`permissions.rs` / `plugin.rs::authorize_host_call`），并检查网络域名白名单。过期会话或未注册会话直接拒绝。
- 未启用插件不会启动 Node 子进程；首个插件会话才按需派生运行时。主安装包不捆绑 Node.js，使用用户已安装的 Node 或应用解析到的解释器。

## 权限表

清单 `permissions` 必须显式声明；原生 SDK 清单缺少 `permissions` 表示全部敏感能力拒绝。安装时新权限写入 `plugin_permissions(granted=0)` 或经安装确认的首次授权；升级保留既有授权（含已撤销状态），新增权限默认未授权，用户在更新确认框中明确确认后才会授予本次新增项。

| 权限 | 覆盖能力 | 说明 |
| --- | --- | --- |
| `clipboard.read` | `Clipboard.readText` / `Clipboard.read` | 读取系统剪贴板文本 |
| `clipboard.write` | `Clipboard.copy/write/clear` | 写系统剪贴板；仅文本 |
| `clipboard.paste` | `Clipboard.paste` / `Action.Paste` | 写剪贴板并向最前台应用粘贴 |
| `selection.read` | `getSelectedText`、Finder 选区（兼容层） | 读取当前选区文本 |
| `storage` | `Storage.*` | 插件命名空间 JSON 存储；禁止凭证 |
| `open` | `open`、`Action.Open(InBrowser)` | 打开经过校验的 URL/路径 |
| `network` | `Network.fetch` | 必须同时声明 `network` 域名白名单；仅 HTTPS、禁止重定向、15s 默认超时、2 MiB 限制 |
| `secrets` | `Secrets.*` | 系统凭证库，按插件命名空间隔离 |
| `oauth` | `OAuth.PKCEClient.*` | PKCE state/verifier、回调校验与令牌存储 |
| `commands.launch` | 兼容层 `launchCommand` | 启动其它命令；同扩展递归与深度限制 |
| `applications.read` | 兼容层应用读取 | 只读应用列表/前台应用 |
| `windows` | 兼容层窗口管理 | 窗口列举/移动；受平台开关约束 |
| `browser.tabs` | 兼容层浏览器标签页 | 读取已连接浏览器的标签页 |

## 数据与凭证隔离

- **偏好**：SQLite `plugins.preferences` 按插件 ID 存储；运行时按会话注入，`getPreferenceValues()` 返回克隆，跨插件不可见。
- **存储**：`plugin-storage/<id>.json`，Rust 强制键/值/条目/配额上限；卸载时归档并清理。跨插件文件隔离由宿主路径决定，不依赖插件自觉。
- **凭证**：`Secrets` 与 OAuth 令牌只进系统凭证库（macOS Keychain / Windows Credential Manager，或显式选择的隔离后端），不写入 Storage、SQLite、日志、渲染树或磁盘明文。
- **网络**：运行时无网络对象；请求由 Rust `ureq` 发起，仅允许清单域名（精确或 `*.` 通配），拒绝重定向、`@`/控制字符/非法端口；响应不写日志。
- **日志**：运行时错误只输出异常堆栈/稳定错误码，不记录用户内容；示例插件测试扫描 `console.`、Storage 与直接 `fetch`。

## 生命周期、超时与撤销

- 每次命令启动为独立 session，基于 generation 令牌隔离；停止会话后清除未决 `hostCall`、表单草稿与回调。
- 运行时 watch 超时会回收子进程并让挂起的会话失败；进程崩溃/EOF 自动重启并只影响相关会话（见 `crates/core/src/host.rs` 测试）。
- 权限撤销时 `plugin_set_permission` 立即写入 SQLite 并停止该插件所有活动会话；后续旧动作/旧回调调用宿主会被论为未授权或会话已结束。超时确认弹窗在到期后按取消回复。
- 关闭插件、卸载或禁用后不保留旧会话回调入口；`plugin_host` 在无活动会话时仍会保留空闲子进程直到应用退出或 watchdog 回收，后续可进一步按空闲时间回收。

## 操作系统层隔离

### 共性：Node 权限模型（运行时级纵深防护，非完整沙箱）

`crates/platform/src/sandbox.rs` 在 Node 20+ 上附加 Node 权限模型参数：Node 22.13+ / 23.5+ / 24+ 使用 `--permission`，Node 20–23 旧版使用 `--experimental-permission`。通过 `--allow-fs-read` 只放行运行时脚本、运行时父目录与插件根目录/插件数据目录，默认拒绝文件写入、`child_process`、`worker_threads`、原生 addon 与 WASI。Node 权限模型不限制网络套接字，也不能替代操作系统级隔离；Node <20 没有该能力。

### macOS（已实现，自动化验证）

`crates/platform/src/sandbox.rs` 在 macOS 默认用 `/usr/bin/sandbox-exec`（Seatbelt）包裹 Node 运行时，并在同一命令中附加 Node 权限模型参数：

- 默认拒绝，仅允许执行解析到的 Node 二进制、fork、读取系统库/运行时/Node 安装目录/插件根目录；用户主目录、`/Volumes`、临时目录的数据读取被拒绝；禁止写文件（除 `/dev/null` 与继承的标准流）；不授予网络权限。
- 诊断时可用 `FLICKDASH_PLUGIN_SANDBOX=off` 显式关闭；默认开启。关闭或 `/usr/bin/sandbox-exec` 不存在时，Node 20+ 退回仅 Node 权限模型（失去网络层拒绝），Node <20 则不包装沙箱。
- 自动化测试用合成临时目录并实际派生 Node 探测进程验证：允许读取插件文件；写入被拒绝；插件根目录外文件与主目录读取/列目录被拒绝；Node 权限模型可用时 `child_process` 与 `worker_threads` 被拒绝；对本机监听端口的 TCP 连接被拒绝。真实 Flickdash Dev 窗体下的插件启动路径仍为待验。

### Windows（未实现操作系统级强制隔离，必须继续仅受信插件）

- 现有 Windows 构建沿用同一 Node 子进程 + Rust 权限校验 + Node 20+ 权限模型，并在启动时清空继承环境（仅补回 `SystemRoot`、`WINDIR`）。
- Node 权限模型在 Windows 上只限制文件读写、子进程、Worker 与原生 addon，**不限制网络**，也不等同于 AppContainer/受限令牌/Job Object 的操作系统级隔离。Node <20 时 Windows 上没有任何进程级权限模型。
- 计划评估：AppContainer 或受限令牌降低文件/注册表/网络权限，Job Object 限制子进程树与内存/CPU，并在 Windows 真机验证 Node 兼容性与能力边界。上述探测测试仅在 macOS 运行，Windows 侧全部为待验。
- 在完成 Windows 强制隔离和双端安全验收前，**第三方插件不得开放安装**；商店只允许经审核的受信条目。

## 必须保持的门禁

- 未声明/未授权能力默认拒绝，新增权限升级再确认，撤销即时生效。
- 插件脚本永不进入 Tauri 主 WebView；网络只能经 Rust 宿主与域名白名单；凭证只进系统凭证库。
- 禁止通过放宽默认值、跳过权限检查或让测试忽略失败来“通过”验证。
- 安全能力矩阵与未验证项（macOS 真机、Windows 全项、真实钥匙串、真实 OAuth/网络）在 `docs/STATUS.md` 持续记录。
