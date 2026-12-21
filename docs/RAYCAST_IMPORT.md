# Raycast 数据导入

2026-12-21 建立。目标是从 Raycast 导出配置后，导入 Flickdash 并直接使用常用数据。

## 1. 导出范围

Raycast 官方说明，`Export Settings & Data` 将 11 类数据导出为一个加密 `.rayconfig` 文件，需要不少于 8 个字符的密码。包含 AI 聊天、命令与预设、剪贴板历史、Quicklinks、Snippets、Notes、Emoji 与符号历史、MCP 服务器、商店安装的 Extensions、Settings 与 Aliases、Hotkeys、Calculator 历史、固定截图、自定义 Translate 命令、Raycast Wrapped，以及窗口管理布局。Snippet 和 Quicklink 可以单独导出，不加密且不需要密码。

## 2. Flickdash 导入目标

| 数据 | 目标能力 | 状态 |
| --- | --- | --- |
| Snippets | 文本片段 | 🟡 core 模型已有，导入未实现 |
| Quicklinks | 快捷链接 | 🟡 快捷链接已有，导入未实现 |
| Aliases | 应用别名 | 🟡 别名已有，导入未实现 |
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

建议新增：

- `raycast_import_preview(path, passphrase?)`
- `raycast_import_commit(path, passphrase?, categories)`
- `raycast_import_report(id)`

规则：

- 预览不写入数据库。
- 提交只处理用户选择的类别。
- 密码仅通过一次性安全内存传递，不写入 SQLite。
- 冲突项可选择跳过、重命名或覆盖。
- 导入记录包含成功、跳过、失败和原因，不记录用户内容。
- 导入过程不得联网。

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

- 正常导入 Snippets、Quicklinks、Aliases。
- 冲突项处理。
- 部分不支持数据的跳过与报告。
- 错误格式和损坏文件。
- 密码错误。
- 导入取消与回滚。
- 重复导入幂等。
- 导入后搜索、执行和持久化。
- 日志和数据库不包含密码及未授权内容。

真实 Raycast 导出文件需用户提供并明确授权，测试后不得提交个人数据。
