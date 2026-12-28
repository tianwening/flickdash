# Raycast 数据迁移

入口在首次引导或「设置 → 隐私与数据 → 导入数据 → 打开导入」。目标是带走习惯和用户创建的内容。扩展改用 [Flickdash SDK](SDK.md)，[平台路线](EXTENSIONS.md)记录下一阶段。

## 1. 数据边界

[Raycast 官方导出说明](https://manual.raycast.com/import-export)列出独立 JSON 和完整归档的类别。它没有给出通用字段契约。下表列的是 Flickdash 识别的输入，真实版本与两端 GUI 仍待验。导入仅在本地进行。

| 类别 | 读取与处理 | 冲突或限制 |
| --- | --- | --- |
| 文本片段 | 名称、触发词、正文与本机可用占位符 | 无触发词不写。未知变量原样保留，格式降级标为部分支持 |
| 快捷链接 | 标题与合法 HTTP(S) 地址。常用 Query 和带名称的 argument 映射到单个查询参数 | 标签、指定浏览器、多参数语义和链接内嵌别名不保证保留。独立别名匹配已有命令 |
| 命令别名 | 独立别名表或命令记录，按 ID、名称和已有别名规则匹配 | 零匹配和多匹配均跳过。新创建链接若尚未进入索引，可再次预览 |
| 收藏 | 仅追加唯一匹配的命令，保留有序数组中首次出现的顺序 | 不取消本地收藏，不按关键词猜测，不承诺恢复单独的置顶层级 |
| 全局快捷键 | 默认不选。确认后才尝试系统注册 | 仅限现有命令，既有绑定、系统拒绝、主热键冲突、同批重复占用均跳过。禁止自动改键、覆盖或启用被禁用的绑定 |
| 剪贴板历史 | 默认不选。仅导入文本，按内容去重，保留置顶 | 排除图片、文件、标记敏感的记录和已知密码管理器来源。容量不足跳过，不挤掉本地记录 |
| 便签 | 纯文本或 Markdown，保留独立标题和置顶 | 不解析富文本对象和附件。相同内容跳过，本地已修改的同一条不覆盖 |
| 窗口布局 | 有应用标识和可识别位置的布局存入「工作区」 | 同名跳过，导入不移动窗口。用户恢复时仅匹配唯一窗口 |
| 扩展清单 | 仅预览名称或 ID 与数量 | 不写库、不执行、不安装、不联网，不导入扩展偏好、缓存或授权。用户可在 Flickdash 扩展商店手动搜索和安装替代扩展 |

不迁移凭证、AI 会话、搜索历史或统计。独立搜索引擎和通用偏好留待验证。不要向仓库提交导出文件或个人数据。

## 2. 输入合约

支持独立数组、组合 JSON（文件上限 8 MiB）和现有读取器支持的加密 RAYCFG3（.rayconfig 文件上限 64 MiB）。根或 settings 下识别 hotkeys / hotKeys / commandHotkeys、favorites / favourites / pinnedCommands / favoriteCommands、commands 和 aliases。仅在根识别 extensions / installedExtensions / nodeExtensions 数组。禁止递归扫描插件目录和任意偏好。以下是合成回归样例。

```json
{
  "snippets": [{"name":"Greeting","keyword":";hi","text":"Hello {cursor}"}],
  "quicklinks": [{"name":"Search","url":"https://example.org/?q={Query}"}],
  "settings": {
    "aliases": {"clip":"builtin:clipboard-history"},
    "hotkeys": [{"commandId":"builtin:clipboard-history","key":"c","modifiers":["cmd","shift"]}],
    "favorites": ["builtin:clipboard-history", "builtin:snippets"]
  },
  "clipboardHistory": [{"type":"text","text":"Example","isPinned":true}],
  "notes": [{"id":"n1","title":"Plan","markdown":"- Example"}],
  "windowLayouts": [{"name":"Study","windows":[
    {"bundleIdentifier":"test.editor","position":"leftHalf"},
    {"appId":"test.browser","rect":{"x":0.5,"y":0,"width":0.5,"height":1}}
  ]}],
  "nodeExtensions": [{"name":"sample"}]
}
```

快捷键还接受命令到组合键的映射、shortcut / hotkey 字段和 ⌘⌥⇧⌃ 符号。Windows 模式将 Command 转成 Ctrl，原组合已经同时包含两者时跳过。双击修饰键、未知键码和未识别的格式不猜测。绑定只按稳定 ID、应用包标识、内置映射或唯一精确名称解析。记录缺少可识别字段时可能无法计入统计。

### 三类新增数据

- **剪贴板历史**对应 `clipboard`。识别根下 clipboardHistory、clipboardItems、clipboard。读文本、URL 等文本型记录，不读取系统剪贴板或图片缓存。遵守当前进程的来源排除规则、允许名单、保留期限及数量设置。手动导入和后台捕获开关独立，不改变捕获设置。最多保留 200 条、合计 2 MiB，包括已有内容和置顶项。按输入顺序占用剩余空间，超限条目跳过。标记敏感的条目、已知密码管理器来源以及过期的未置顶条目跳过。无来源或无敏感标记的文本仍可能含有私密内容，不确定时不要勾选。
- **便签**对应 `notes`。读取根下 notes，支持字符串、text、content、body、plainText 或 markdown。独立标题若不同于首行则放到首行。相同内容去重，有 id / uuid 时还用来源标识防止重复导入已编辑的便签。无标识且正文已修改时会作为新便签。保留 pinned / isPinned，不创建每日便签。剪贴板和便签接受 Unix 秒或毫秒，无法识别的时间按导入时间和文件顺序排列。
- **窗口布局**对应 `layouts`。读取根下 windowLayouts 或 windowManagementLayouts。按名称保存为工作区，上限沿用 100 组、每组 128 个窗口、名称 64 字符。每个窗口需要应用标识和位置。支持平铺预设、归一化矩形、显式 percent 百分比或以当前屏幕工作区左上角为原点的逻辑点坐标。任一窗口无法识别或同一应用的目标难以区分时整组跳过。恢复时要求应用标识和指定的窗口标题精确匹配，未指定标题时只允许该应用唯一的已打开窗口。按窗口所在屏幕计算位置，不启动应用、不跨屏或跨系统猜测应用标识。
- 三类均接受数组和包一层 items、entries、records 或 data 的形式。带有明确类别的混合数组也可解析。未识别的结构可能不出现在预览中。先检查预览数量，再决定是否导入。

## 3. 确认与恢复

设置与首次引导以 previewId 和类别 ID 为目标，按文件名与类别显示可导入数。主动作只提交勾选类别，次动作取消。空选、忙碌、失效或读取失败时禁止写入。剪贴板与便签明细只显示序号和状态。导入不接触系统剪贴板，不申请窗口权限，不触发扩展安装。工作区恢复沿用已有独立动作，目标缺失或有歧义时跳过。

- 目标为当前文件的 previewId、用户勾选的类别和解析后的命令 ID。选择文件或提交密码只执行 raycast_import_preview。预览、不选、取消和迟到结果均不得写入或注册。重新选择、取消、提交或卸载组件时释放前端对密码的引用。Rust 每次调用结束清除密码缓冲区。
- 预览统计覆盖全部记录。最多展示 200 条明细，快捷键优先。超过显示范围的快捷键整类不可勾选。扩展名称单独最多显示 200 条。没有可写记录时禁用确认，仍可查看跳过统计。
- raycast_import_commit 要求 previewId。重新读取文件和本地数据，校验文件内容、状态与目标。发生变化时重新预览。界面固定 skip，核心保留旧内容类 rename / overwrite 策略。快捷键、剪贴板历史、便签和布局在任何策略下均不覆盖已有记录。
- 注册在数据库锁外执行，写入完成前事件无效。系统拒绝的键只影响该条。写入失败逆序撤销并释放预留，释放失败提示重启。报告保留在当前进程最近八次记录中，用户内容正文和链接目标不返回。界面只持久化最近一次导入的文件名、计数、类别与完成时间。
- 本次未新增命令类型、子页或主面板动作。确认只属于导入表单，输入密码回车只预览。主面板导航、筛选及操作快捷键沿用[交互约定](design/INTERACTION_SYSTEM.md)。

## 4. 验收

- 自动化使用合成 JSON、合成 RAYCFG3、内存 SQLite 和模拟注册器。覆盖八类记录、同名目标、跨平台修饰键、空选、迟到与重复确认、文件变化、系统拒绝、重复迁移和反向撤销。复现时在 src-tauri 运行 `cargo test --workspace import`，仓库根运行 `npm run check:all`。
- macOS 与 Windows 分别在隔离配置用合成数据生成真实导出，核对两种入口、正确与错误密码、明暗主题、键盘与输入法、确认前零副作用、系统抢占、关闭重启后的动作、收藏顺序及搜索结果，核对私密记录排除、便签持久化、不同缩放下的工作区恢复与重名窗口跳过。结果写入 [STATUS](STATUS.md)。不得将模拟注册写为系统实测。
