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
- **凭证**：`Secrets` 与 OAuth 令牌只进系统凭证库（macOS Keychain / Windows Credential Manager，或显式选择的隔离后端），不写入 Storage、SQLite、日志、渲染树或磁盘明文。清理按命名空间逐键删除并复查：macOS Keychain 只取该服务的键、逐个擦除后复查是否仍有残留；Windows Credential Manager 只枚举本程序写入的通用凭据，任一条删除失败即整体报错。清理失败时保留「已禁用」的安装，用户可重试卸载，不会出现凭证还在、插件却已消失的状态。
- **网络**：运行时无网络对象；请求由 Rust `ureq` 发起，仅允许清单域名（精确或 `*.` 通配），拒绝重定向、`@`/控制字符/非法端口；响应不写日志。
- **日志**：运行时错误只输出异常堆栈/稳定错误码，不记录用户内容；示例插件测试扫描 `console.`、Storage 与直接 `fetch`。

## 生命周期、超时与撤销

- 每次命令启动为独立 session，基于 generation 令牌隔离；停止会话后清除未决 `hostCall`、表单草稿与回调。
- 运行时 watch 超时会回收子进程并让挂起的会话失败；进程崩溃/EOF 自动重启并只影响相关会话（见 `crates/core/src/host.rs` 测试）。
- 权限撤销时 `plugin_set_permission` 立即写入 SQLite 并停止该插件所有活动会话；后续旧动作/旧回调调用宿主会被论为未授权或会话已结束。超时确认弹窗在到期后按取消回复。
- 凭证写入与 OAuth 令牌写入与卸载流程互斥（同一把插件生命周期锁），不会出现卸载已经删掉插件、随后又写进一条凭证的窗口。
- 关闭插件、卸载或禁用后不保留旧会话回调入口；`plugin_host` 在无活动会话时仍会保留空闲子进程直到应用退出或 watchdog 回收，后续可进一步按空闲时间回收。

## 操作系统层隔离

### 共性：Node 权限模型（运行时级纵深防护，非完整沙箱）

`crates/platform/src/sandbox.rs` 在 Node 20+ 上附加 Node 权限模型参数：Node 22.13+ / 23.5+ / 24+ 使用 `--permission`，Node 20–23 旧版使用 `--experimental-permission`。通过 `--allow-fs-read` 只放行运行时脚本、运行时父目录与插件根目录/插件数据目录，默认拒绝文件写入、`child_process`、`worker_threads`、原生 addon 与 WASI。Node 权限模型不限制网络套接字，也不能替代操作系统级隔离；Node <20 没有该能力。

### macOS（已实现，自动化验证）

`crates/platform/src/sandbox.rs` 在 macOS 默认用 `/usr/bin/sandbox-exec`（Seatbelt）包裹 Node 运行时，并在同一命令中附加 Node 权限模型参数：

- 默认拒绝，仅允许执行解析到的 Node 二进制、fork、读取系统库/运行时/Node 安装目录/插件根目录；用户主目录、`/Volumes`、临时目录的数据读取被拒绝；禁止写文件（除 `/dev/null` 与继承的标准流）；不授予网络权限。
- 诊断时可用 `FLICKDASH_PLUGIN_SANDBOX=off` 显式关闭；默认开启。关闭或 `/usr/bin/sandbox-exec` 不存在时，Node 20+ 退回仅 Node 权限模型（失去网络层拒绝），Node <20 则不包装沙箱。
- 自动化测试用合成临时目录并实际派生 Node 探测进程验证：允许读取插件文件；写入被拒绝；插件根目录外文件与主目录读取/列目录被拒绝；Node 权限模型可用时 `child_process` 与 `worker_threads` 被拒绝；对本机监听端口的 TCP 连接被拒绝。真实 Flickdash Dev 窗体下的插件启动路径仍为待验。

### Windows（AppContainer + Job Object 已实现并通过 Windows 目标编译；真机验收待验，必须继续仅受信插件）

- 进程内边界沿用同一 Node 子进程 + Rust 权限校验 + Node 20+ 权限模型，并在启动时清空继承环境（仅补回 `SystemRoot`、`WINDIR`）；宿主为 GUI 子系统，派生 Node 时附加 `CREATE_NO_WINDOW`，不会弹出控制台窗口。
- **已实现：AppContainer + Job Object 强制容器**（`crates/platform/src/windows_sandbox.rs`、`crates/platform/src/sandbox.rs`；`crates/core/src/host.rs` 通过 `RuntimeChild` / `RuntimeSpawner` 接平台启动器）：
  - **AppContainer**：运行时启动前确保 `Flickdash.PluginRuntime` 容器 profile 存在，并以该 SID + `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES` 创建进程；`SECURITY_CAPABILITIES` 的能力列表为空，不授予 `internetClient` 或 `privateNetworkClientServer`，出站网络由内核默认拒绝。
  - **最小只读 ACL**：为插件目录、插件数据目录、运行时目录和 Node 安装目录添加容器 SID 的只读 ACE（Node 目录为读 + 执行）；宿主写入仍留在宿主，运行时不能直接写插件目录。部分系统目录（如 `Program Files`）已有默认包 ACL 或宿主无 `WRITE_DAC`，辅助 ACL 失败只会减少可读范围，不会放宽权限，也不会回退到无沙箱启动。
  - **受控子进程创建**：使用 `CreateProcessW`，通过 `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` 只继承 stdin / stdout / stderr 三个管道句柄；环境块只包含 `SystemRoot`、`WINDIR`；用 UTF-16 环境块与 MSVC 规则构造命令行；附加 `CREATE_NO_WINDOW`。
  - **原子挂接 Job**：先在挂起态创建进程（`CREATE_SUSPENDED`），再把进程分配给已设置的 Job，成功后才 `ResumeThread`，消除“先启动后挂接”的窗口。每个运行时进程独占一个 Job：
    - `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`：宿主退出、崩溃或回收运行时（关闭最后一个 Job 句柄）时，内核终止 Job 内所有进程；
    - `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` + `ActiveProcessLimit = 1`：Job 内只允许运行时自身一个活动进程，运行时试图派生常驻或辅助进程会被内核拒绝，不依赖 Node 权限模型（Node <20 同样生效）；
    - `JOB_OBJECT_LIMIT_PROCESS_MEMORY` / `JOB_OBJECT_LIMIT_JOB_MEMORY` 各 1 GiB：失控插件耗尽内存时由内核终止，不再无限增长。
  - 任一容器创建、属性设置、进程创建、Job 分配或恢复线程步骤失败，都会终止已创建的进程并返回稳定错误码 `error.plugin.sandbox_unavailable: <detail>`，不会降级为无容器运行。`FLICKDASH_PLUGIN_SANDBOX=off|0|false|none` 是与 macOS 同一语义的诊断开关，关闭后不启动 AppContainer/Job（Node 20+ 的权限模型参数仍会附加）。
  - Node 20+ 的权限模型参数仍会附加在 AppContainer 命令中；Node <20 没有 Node 权限模型，但仍受 AppContainer 与 Job 约束。
- **未采用主方案：受限令牌**（`CreateRestrictedToken`）+ 低完整性级别只能限制写入与提权，不能默认拒绝网络；保留 AppContainer 作为文件、注册表与网络隔离的主方案。
- **验证状态**：`crates/platform` 的 macOS 单元测试、`cargo test --workspace --offline`、`cargo clippy --workspace --all-targets --offline -- -D warnings`，以及 `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets --offline -- -D warnings` 已通过。Windows 专属运行验证仍为**待 Windows 真机/CI**：`windows_job_containment_tracks_and_terminates_the_child`、真机 Node 在 AppContainer + Job 内的启动/响应/回收、无网络能力、主目录与任意用户文件不可读、插件目录可读且不可写、派生进程被拒绝、`Program Files` 与版本管理器安装的 Node 的 ACL 行为、嵌套终端 Job 环境、`FLICKDASH_PLUGIN_SANDBOX=off` 诊断开关，以及整仓 Windows 目标构建。
- 在 AppContainer + Job 真机验收通过前，**第三方插件不得开放安装**；商店只允许经审核的受信条目。
- Windows 额外门禁（2026-12-28）：只允许从商店安装经验签的扩展，本地目录安装被拒绝（debug + 自检环境除外）；安装时记录整包指纹，启用与每次执行前复核指纹，文件被改动即拒绝启动。**这只是受信门禁，不是强隔离**：AppContainer + Job 的真机行为尚未验收。

## 必须保持的门禁

- 未声明/未授权能力默认拒绝，新增权限升级再确认，撤销即时生效。
- 插件脚本永不进入 Tauri 主 WebView；网络只能经 Rust 宿主与域名白名单；凭证只进系统凭证库。
- 禁止通过放宽默认值、跳过权限检查或让测试忽略失败来“通过”验证。
- 安全能力矩阵与未验证项（macOS 真机、Windows 全项、真实钥匙串、真实 OAuth/网络）在 `docs/STATUS.md` 持续记录。
