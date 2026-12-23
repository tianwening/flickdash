# Raycast 数据导入

2026-12-21 建立。目标是从 Raycast 导出配置后，导入 Flickdash 并直接使用常用数据。

## 1. 导出范围

Raycast 官方说明，`Export Settings & Data` 将 11 类数据导出为一个加密 `.rayconfig` 文件，需要不少于 8 个字符的密码。包含 AI 聊天、命令与预设、剪贴板历史、Quicklinks、Snippets、Notes、Emoji 与符号历史、MCP 服务器、商店安装的 Extensions、Settings 与 Aliases、Hotkeys、Calculator 历史、固定截图、自定义 Translate 命令、Raycast Wrapped，以及窗口管理布局。Snippet 和 Quicklink 可以单独导出，不加密且不需要密码。

## 2. Flickdash 导入目标

| 数据 | 目标能力 | 状态 |
| --- | --- | --- |
| Snippets | 文本片段 | 🟢 代码完成，合成夹具通过；真实导出文件与两端 GUI 待验 |
| Quicklinks | 快捷链接 | 🟢 代码完成，合成夹具通过；真实导出文件与两端 GUI 待验 |
| Aliases | 应用别名 | 🟢 代码完成，合成夹具通过；真实导出文件与两端 GUI 待验 |
| Hotkeys | 全局快捷键 | 🟠 需要处理冲突、平台符号和系统注册 |
| Window Management Layouts | 窗口布局 | 🟠 当前只有模拟预览，真实布局待实现 |
| Calculator history | 计算器历史 | 🟡 可选导入 |
| Clipboard History | 剪贴板历史 | 🟠 先仅支持内存演示，默认关闭；正式导入需明确隐私开关 |
| Notes | 浮动笔记 | 🟠 尚未建模 |
| Extensions installed from Store | 已安装插件 | 🔴 需插件来源、编译与许可审查 |
| AI Chats, Commands & Presets | AI 功能 | 🔴 暂不导入 |
| Emoji & Symbol History | 符号历史 | 🔴 暂不导入 |
| MCP Servers | MCP 配置 | 🔴 暂不导入 |
| Raycast Wrapped | 使用统计 | 🔴 暂不导入 |

## 3. 第一批导入要求

优先支持 Snippets、Quicklinks 和 Aliases。

1. 优先接受用户通过 Raycast 单独导出的 Snippet 和 Quicklink 文件，避免一开始处理整个加密 `.rayconfig`。
2. 若用户提供完整 `.rayconfig` 和密码，仅在用户主动触发的本地导入流程中使用。密码不写入日志、数据库、剪贴板历史或 IPC 返回值。导入结束后立即清除内存中的密码。
3. 解析时只读取用户确认导入的数据类别，不自动写入未确认的数据。
4. 每项导入前显示数量、冲突项和不可支持项，由用户确认后才写入。
5. 导入必须可预览、可取消、可回滚，并生成导入报告。
6. 目标格式无法识别时，保留原文件和当前数据，明确提示失败原因。
7. 先导入公开 JSON 格式；`.rayconfig` 解密与二进制结构属于后续研究任务，未验证前不得宣称已支持。

## 4. 导入命令设计

2026-12-21 已落地（core 纯逻辑 `raycast_import.rs`，app 装配 `src-tauri/src/import.rs`，设置「导入」页 `src/components/settings/ImportPage.tsx` 驱动 `src/components/ImportView.tsx`）：

- `raycast_import_preview(path, passphrase?) -> ImportPreview`：预览不写入数据库。
- `raycast_import_commit(path, passphrase?, categories, policy) -> ImportReport`：只处理用户选择的类别，按冲突策略写入，成功或回滚后触发一次索引与别名刷新。
- `raycast_import_report(id) -> ImportReport | null`：读回本次会话的报告。

规则：

- 预览不写入数据库；分类与计划基于同一份数据库快照。
- 提交只处理用户选择的类别。
- 密码仅通过 `Passphrase` 一次性安全内存传递：不可序列化、`Debug` 打码、`Drop` 清零，不写入日志、SQLite 或 IPC 返回值。加密归档即便密码正确也一律拒绝，正确与错误密码返回同一原因。
- 冲突项可选择跳过、重命名或覆盖；覆盖保留被替换整行用于回滚。
- 计划（`ImportPlan`）与撤销步骤（`UndoOperation`）携带整行用户内容，故意不 `Serialize`，不过 IPC；只有携带标识符的 `ImportReport` 跨边界。
- 导入记录包含成功、跳过、失败和原因，不记录用户内容（正文与地址）。
- 重复导入按内容指纹幂等：第二次不写入任何行。
- 导入过程不得联网。
- `.rayconfig` 加密归档：仅识别（扩展名或首 512 字节含 NUL）并明确拒绝，容器与密钥派生格式未验证，标为待验。

## 5. 数据映射

### Snippets

映射到现有 `flickdash_core::snippet`。支持名称、触发词、正文和动态占位符。`{cursor}`、`{date}`、`{time}`、`{clipboard}` 已有模型支持。其他占位符按原样保留，导入报告中标记为部分支持。

### Quicklinks

映射到现有快捷链接。支持名称、目标、打开方式、别名和标签。仅允许当前安全规则支持的目标协议，其他目标标记为不可导入。

### Aliases

尝试匹配 Flickdash 已有应用或命令。能唯一匹配时导入，否则进入待确认列表。

### Hotkeys

导入前先做冲突检测，不直接注册系统快捷键。macOS 与 Windows 快捷键符号需转换。冲突项默认跳过并提示。

### Clipboard History

默认不导入。只有用户明确选择后，才导入到内存演示模式或未来正式历史，且必须在导入前显示隐私警告。

### Extensions

不直接复制商店插件。只导入插件名称、版本和命令元数据，用于生成待安装清单。实际安装必须经过用户授权、来源审查、许可证检查、依赖分析和兼容性测试。

## 6. 验收

使用合成导出文件测试：

| 验收项 | 结果 | 依据 |
| --- | --- | --- |
| 正常导入 Snippets、Quicklinks、Aliases | 通过 | core 64 项单测；app sink 7 项单测（`src-tauri/src/import.rs`）；隐藏自检 `raycast import verified: 10 previewed, 5 created` |
| 冲突项处理（跳过 / 重命名 / 覆盖） | 通过 | `conflict.json` 夹具；覆盖回滚单测还原被替换整行 |
| 部分不支持数据的跳过与报告 | 通过 | `partial.json` 夹具；`{date format=…}` 降级、未知占位符原样保留并标 `partial` |
| 错误格式和损坏文件 | 通过 | `broken.json`、`empty.json`、`binary.dat`、`no-records.json`；原因不含文件内容，原文件字节未改动 |
| 密码错误 | 通过（口径受限） | 加密归档一律拒绝，正确与错误密码返回同一 `EncryptedArchive` 原因，密码不解密也不回显 |
| 导入取消与回滚 | 通过 | 每个操作必带撤销步骤，失败按倒序 revert，报告如实上报 `rolledBack` / `rollbackError` |
| 重复导入幂等 | 通过 | 内容指纹去重，第二次计划为空、报告全部 `skipped` |
| 导入后搜索、执行和持久化 | 通过 | core 单测断言触发词命中、`expand()` 光标与占位符、`link::is_valid`；提交后 `refresh_aliases` + `rebuild_index` |
| 日志和数据库不包含密码及未授权内容 | 通过 | `Passphrase` 不可序列化、打码、清零；报告只含标识符；e2e 断言 payload 无密码 / 正文 / 地址 |
| `.rayconfig` 完整解密 | 待验 | 容器与密钥派生格式未公开、仓库无样本、禁止联网与读取真实数据 |
| `.rayconfig`（`RAYCFG3`）离线解密与合成夹具 | 通过（待真实文件验收） | 已独立实现 `RAYCFG3\n` 容器解析、`scrypt(16384,8,1,32)`、`AES-256-GCM(16-byte IV)`、`gzip` 限长解压、`schemaVersion == 3` 校验及 `{Query}`→`{argument}` / `openWithPlatforms` 映射；3 项合成内存夹具单测通过，真实 `.rayconfig` 仍待人工验收 |
| 真实 Raycast 导出文件、两端 GUI 导入流程 | 待验 | 需用户提供并明确授权，测试后不得提交个人数据 |

复现：`node scripts/raycast-import-fixtures.mjs` 生成 9 个合成夹具，`node scripts/raycast-import-e2e.mjs` 跑 19 项端到端检查（core 驱动 + 视图渲染真实 payload），产物在 `src-tauri/target/batch1-20261221/agentD/`。
