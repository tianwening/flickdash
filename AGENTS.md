# Flickdash 开发约定

本文件是本仓库的协作规则。开工前先读 `docs/PLAN.md`（规划）和 `docs/STATUS.md`（进度与实测记录）。

## 仓库边界

- 只在本仓库 `/Users/jerry/Project/flickdash` 写文件（下方「构建产物、缓存与磁盘空间」白名单例外允许的清理动作不在此限，但仍须满足该例外的全部条件；Tinycast 等明确只读的目录仍不得改动）。
- Tinycast（`/Users/jerry/Project/tinycast`）只供查阅：禁止在其中创建或修改文件、改变 Git 状态、提交或推送。
- 未经用户明确要求，不发布、不推送代码、不创建远端仓库、不改写 Git 历史。

## 删除规则

- 禁止递归删除、批量删除、通配符删除和删除目录。
- 禁止 `rm -rf`、`rm -r`、`find ... -delete`、`find ... -exec rm`、`xargs rm`、glob 形式的 `rm *.log` 等。
- 需要删除时，一次只删除一个明确路径的普通文件，删除前确认目标是单个文件。
- 需要删除多个文件或整个目录时，停止操作并请用户手动处理。

### 构建产物、缓存与磁盘空间（上面的删除规则有一个受限例外）

**受限例外**：只有下面白名单里的构建产物 / 缓存目录，允许 agent 自己直接清理（可以用递归删除），不必等用户手动执行。agent 在运行中发现符合以下全部条件、且明显闲置或磁盘空间紧张的此类目录时，可以直接清理并在汇报中写明路径与释放空间，无需逐次向用户确认。白名单之外的一切删除（其他目录、任何已跟踪文件、源码、用户数据、密钥）仍严格按上面的禁止规则：一次只删一个明确路径的普通文件，或请用户手动处理。

允许清理的白名单（仅限这些）：

- Rust：`target/`
- Node / 前端：`node_modules/`、`.next/`、`.nuxt/`、`.turbo/`、`.svelte-kit/`、`.output/`、`.parcel-cache/`、`.vite/`、`coverage/`
- Python：`.venv/`、`venv/`、`__pycache__/`、`.mypy_cache/`、`.pytest_cache/`、`.ruff_cache/`、`.tox/`
- Flutter / Dart：`build/`、`.dart_tool/`；Swift：`.build/`
- 全局缓存：`~/.npm`、`~/.cache/<缓存目录>`、`~/Library/Caches/<缓存目录>`、`~/.cargo/registry`、`~/Library/Developer/Xcode/DerivedData`
- 仅当未被 git 跟踪时：`dist/`（`git ls-files` 有内容就不得删除，例如有些仓库故意提交 `dist/registry.json` 发布索引）
- 临时测试目录：系统临时目录（`/tmp/`、`/private/tmp/`、`$TMPDIR`、Windows `%TEMP%`）下由当前会话或测试明确创建的独立临时目录（例如一次性测试数据、日志目录），须确认不再使用且不含真实用户数据、仓库源码或唯一备份

执行例外时必须同时满足：

1. 目标必须是明确的绝对路径，且末级目录名属于上面的白名单，或为上述系统临时目录根下的单个独立临时测试目录；不得用通配符 / glob / xargs / find 批量匹配，不得直接删除系统临时根目录本身，也不得对不确定用途的目录下手。
2. 删除前用 `git ls-files <目录>` 确认其中没有任何被跟踪内容；有就跳过并告诉用户。
3. `cargo clean` 必须指向含 `Cargo.toml` 的目录（`cargo clean --manifest-path <dir>/Cargo.toml`；Tauri 项目常在 `src-tauri/` 下，在仓库根直接跑会报找不到 `Cargo.toml`）。每个 git worktree 各自有 `target/`（`git worktree list`、`~/.codex/worktrees/*`），也要各自清理。
4. `build/` 与 `dist/` 最容易混入非编译产物：删除前确认是纯生成物（例如 `saymint/build/asr-models` 是可再下载的模型资产、`saymint/output/` 可能含发布包）；不确定就不删，改问用户。
5. 清理前确认没有正在进行的构建 / 编辑器正在使用该目录；清理后在汇报中写明删了哪些路径、释放了多少空间。
6. 大构建（Rust / Tauri / Flutter / Electron）开始前先 `df -h`；可用空间少于约 10 GB 时先按白名单清理并告知用户。曾出现 `src-tauri/target` 89 GB、磁盘 100% 导致编译失败与 macOS Vision/ANE 异常。
7. 发现大量过期 worktree 时提醒用户用 `git worktree list` / `git worktree prune` 处理（worktree 目录本身不在白名单内，不能自行删）。

## 扩展与迁移

- 插件与导入改动先读 [平台路线](docs/EXTENSIONS.md)、[SDK 合约](docs/SDK.md)、[迁移规则](docs/RAYCAST_IMPORT.md)。新插件只面向 `@flickdash/api`。改动导出面时同时更新类型、运行时、正反测试与文档。兼容层仅保留既有回归和修复。
- 导入只处理用户确认的数据，不安装插件或迁移凭证。设置和首次引导遵守同一预览、冲突与确认规则。

## 技术约定

- macOS 与 Windows 都是交付目标。核心业务用 Rust 写，系统差异只放在平台适配层（`src-tauri/src/platform/`）。
- 核心逻辑与 Tauri 解耦，可在 `cargo test` 下单独测试；平台层只做薄适配。
- 前端用 React + TypeScript + Vite。键盘导航、搜索、列表、设置都在前端；前端不拼接 Shell 字符串，所有动作由 Rust 按命令 ID 分派。
- SQLite 存放偏好、使用记录和应用索引缓存；路径与凭证留在本机，凭证只进系统凭证库。
- 插件按需启用：未启用插件时不启动 Node.js 子进程，主安装包不捆绑 Node.js。
- 插件代码不进入拥有 Tauri 权限的主 WebView；Rust 校验来自子进程的每一条消息。
- 默认独立实现。引入第三方代码前，在 `docs/THIRD_PARTY.md` 记录来源、版本、许可证和用途。
- Tinycast 为 AGPL-3.0：默认只参考设计与实现思路，不复制源码。确需复用时先单独评估许可证与技术影响并记录。
- **主线程不阻塞与异步命令（强约束）**：Tauri 的同步 `#[tauri::command]`（未标 `async`）与 `activate` 都跑在窗口主线程，macOS 上 WKWebView 的渲染、输入与窗口事件也共用这条线程。主线程只要在等待外部工作，整个面板、搜索框、热键与关闭动作都会冻结。新增或修改任何 Tauri 命令、`activate` 分支、热键 / 托盘回调、事件处理前，必须逐条遵守：
  - **禁止**在同步命令或主线程回调里等待或执行可能耗时的操作：`std::process::Command` 的 `.output()` / `.status()` / `.wait()` / `.wait_with_output()`、`thread::sleep` 或 `try_wait()` 轮询、`osascript` / AppleScript / Finder / System Events / `pmset` / `open` / `launchctl` / `reg.exe` 等外部进程、目录遍历 / 文件索引 / 批量读写 / 大图读取与 base64、应用 / 插件 / 卸载 / 书签 / 浏览器 Profile / 系统面板等枚举与解析、`ureq` 等网络请求、跨应用 `AXUIElement` 窗口操作（除非已有每次调用的超时）。`Command::spawn()` 启动极短的 helper 可以留在同步校验阶段，但等待其退出必须在后台线程。
  - 会阻塞的命令一律写成 `pub async fn` 并用 `tauri::async_runtime::spawn_blocking` 包住阻塞部分，保持 IPC 名称、参数与错误码稳定。`activate` 保持同步分发短路径，分支内的阻塞工作交给后台线程，或改为下面的「即发即走」。
  - **即发即走（触发型与系统型动作）**：清空废纸篓、重启 / 关机 / 注销 / 锁屏 / 睡眠 / 切换外观 / 屏保、`script:*` 用户脚本、`rescan` 等，正确模式是：同步完成校验并启动 helper（失败立刻返回 `error.*` 稳定码）→ 立刻 `record_use` / `record_history` → 立刻 `hide_window` 并返回，不在 `activate` 中等待外部完成。等待与超时放到工作线程，迟到的失败通过 `launcher://notice` 上报稳定错误码。Finder 的删除进度与完成音效、系统重启等交给系统自己；平台差异留在 `flickdash-platform`（参考 `system::execute_detached`、`scripts::start_script`）。
  - **轮询与视图加载型命令**（进程 / 监控 / 卸载 / 书签 / 浏览器状态 / 目录授权扫描 / 插件与商店文件操作等）同样一律 `async` + `spawn_blocking`；前端必须先渲染 busy / loading 再 `await`，不能指望同步命令执行期间还能重绘。
  - **保留同步的范围**仅限纯内存、耗时极短且有界的操作（索引查询、小型设置 / 别名 / 链接读写、窗口句柄操作、插件消息投递等），以及必须在主线程执行的短 AppKit 调用。原生模态文件对话框属于系统流程可以同步；不得把耗时工作放在主线程再用「先收输入」或「先显示状态」掩盖。
  - **错误与文案**：前置校验失败沿用同步 `Err("error.<域>.<原因>[: detail]")`，由前端 `errorMessage()` 翻译；异步迟到失败只发稳定码到 `launcher://notice`，技术细节留在详情 / 日志，不写中文或英文句子（遵守 i18n 约定）。
  - **复核与记录**：测试或改动后按「谁在等、最长等多久、是否依赖外部（废纸篓大小、锁文件、磁盘、权限弹窗、慢应用）、跑在哪条线程、失败怎样告知用户」五项自检；搜索新增代码里的 `Command::new`、`.output()`、`.status()`、`.wait()`、`sleep`、`read_dir`、`scan`、`ureq` 与 `#[tauri::command]` 是否 `async`。在 `docs/STATUS.md` 记录哪些耗时路径已异步化、哪些保留同步及有界依据与待验平台。单元测试不得真实触发清空废纸篓 / 关机等副作用，只测纯逻辑与错误码映射。

- **原生能力隔离与崩溃降级（强约束）**：屏幕捕获 / 覆盖层、全局输入钩子、无障碍自动化、OCR / 编解码、厂商 SDK，以及任何需要 `unsafe` 原生 FFI 或手工 retain/release 的新功能，**不得**直接跑在主进程；必须按 [原生能力隔离与崩溃降级](docs/NATIVE_SAFETY.md) 放进 helper 子进程，经严格协议回传结果，崩溃 / 超时 / 非法输出统一降级为 `error.<域>.helper_failed` 并恢复主界面。主进程 `src-tauri/src/` 新增 `unsafe` 需先评审并更新 `scripts/check-native-safety.mjs` 白名单；`[profile.release]` 固定 `panic = "unwind"`；提交前跑通 `npm run check:native-safety`。

## 验证与记录

- 每个阶段在 `docs/STATUS.md` 记录双端构建与实测结果，明确区分「已通过 / 失败 / 待验」。
- 没有实际运行过的平台或场景一律标为待验，不写成已通过。
- 测试只用合成数据与临时配置。禁止提交密钥、剪贴板数据、个人配置、下载的插件或真实用户数据。
- 日志不输出用户内容。
- 提交前至少跑通：`cargo test`、`cargo clippy -- -D warnings`、`npm run check:all`（含 `lint`、`check:css`、`test`、`typecheck`、`check:ipc`、`check:i18n`、`check:contrast`）、`npm run build`。

## 国际化（i18n）约定

- 所有用户可见文案必须与代码分离，以分层点分键值对形式写入 `src/locales/*.json` 词典，插值统一使用 `{name}` 占位符。
- 任何新增功能只要涉及用户可见文本，都必须先在基准语言 `src/locales/zh-CN.json` 中补充条目并同步 `src/locales/en-US.json`，禁止随意硬编码到组件或代码中。
- `t()` 的参数类型由基准词典推导，写错键名 `npm run typecheck` 报错；不要为了绕过报错把键名写成变量。
- 词典是**唯一**的文案来源：组件、Hook、工具函数里不得出现面向用户的中文或英文句子，连 `aria-label`、`placeholder`、`title` 这类属性也不例外。
- 新增语言时只需两步：
  1. 添加 `src/locales/<code>.json`（键集合必须与基准语言完全一致）；
  2. 在 `src/locales/index.ts` 的 `SUPPORTED_LOCALES` 中加一条 `{ code, displayName, load: () => import("./<code>.json", { with: { type: "json" } }), fallback }`。
  - 回退链、语言前缀映射（如 `ja` → `ja-JP`）、语言选择器、键类型全部由该数组自动推导，不需要再改别处。
  - 基准语言 `zh-CN` 永远不变，因此新增语言不会影响 `MessageKey` 类型。
- Rust 核心与平台层一律返回稳定 ID 或错误码，**不得**返回面向用户的中文/英文句子；展示文案由前端用 `t()` 映射。
- Rust 错误码统一为 `error.<域>.<原因>`（如 `error.alias.not_found`），通知码为 `notice.<原因>`，内置命令的标题/描述为 `builtin.<id>.title` / `builtin.<id>.description`。
  - Rust 侧若需要附带上下文，用 `error.<域>.<原因>: <detail>` 形式追加；前端 `errorMessage()` 会按第一个 `: ` 切分，只翻译码部分。
  - 新增或改名任何 Rust 错误码/通知码/内置命令键，必须同步在 `src/locales/zh-CN.json` 与 `src/locales/en-US.json` 中补齐对应条目。
- 前端消费后端稳定 ID 时用 `translateText()`（把纯键字符串翻译，已知普通文本原样返回）与 `errorMessage()`（错误码 → 文案）；不得直接 `String(err)` 展示。
- 插件运行时（`plugin-runtime/src/*.js`）同样不得内嵌文案：它发送稳定键（`plugin.form.*`、`plugin.action.*`、`plugin.error.*`），由面板用 `translateText()` / `translatePluginText()` 翻译；插件作者自己写的文案原样保留。
- 系统托盘菜单由前端把翻译好的标题通过 `tray_set_titles` 下发给 Rust，因此新增语言同样不需要改 Rust。
- 提交前需跑通 `npm run check:i18n`（校验所有语言 JSON 的键集合与 `{placeholder}` 变量名一致，并扫描 `src-tauri/**/*.rs` 与 `plugin-runtime/src/*.js` 中的稳定键，确保都已在基准词典中）。
- 新增用户可见文本时，除基准词典外还要同步 `en-US.json`；只写中文的条目视为未完成，`npm run check:i18n` 会因此失败。
- 计数类文案避免复数变化（写「{count} 条」而不是「{count} 项」）；确实需要复数变体时用独立键（`xxx.one` / `xxx.other`）并在所有语言中补齐。

## 迭代与推送

- **提交前必写续接 TODO**：每次执行 `git commit` 之前，先在 `docs/STATUS.md` 顶部的「下一步 TODO（新窗口可直接续接）」区块中更新当前基线、已通过范围、待办顺序、待确认决策和关键环境约束，确保新开会话无需回翻历史就能直接继续推进。

## 前端与 React 强约定

- **变更必过门禁**：每次修改前端代码后必须跑通 `npm run check:all && npm run build`；`npm run lint` 使用 `eslint src --max-warnings=0` 零容忍，禁止随意用 `eslint-disable` 绕过核心校验。
- **Hooks 与初始化安全**：所有 Hook 必须在组件或自定义 Hook 顶层无条件调用，严禁放在条件分支、循环或提前 `return` 之后；严禁遗漏 `useEffect`/`useCallback`/`useMemo` 依赖数组；严禁变量声明前提前引用（TDZ）。
- **组件与 DOM 规范**：禁止在组件渲染体内嵌套定义子组件或 `lazy` 组件；禁止在渲染期直接 `setState` 或在 `componentDidUpdate` 直接 `setState`；列表项必须提供稳定非下标 `key`；所有 `<button>` 显式声明 `type`；禁止 `dangerouslySetInnerHTML`、`javascript:` URL 及空元素子节点；React 19 封装组件直接接收 `ref` 属性，不再使用 `forwardRef`。
- **主搜索框错误隔离不变量**：主搜索框（`SearchBar`）必须独立于子视图、设置页、底栏（`Footer`）、确认弹窗（`ConfirmDialog`）和动作面板（`ActionPanel`）之外，上述区域各自包裹在内层 `ErrorBoundary` 中，局部渲染或动作构建异常不得向上冒泡导致主搜索框消失。

## UI 强约定

- **长列表与搜索必读**：新增或修改长列表、网格、主页搜索、筛选、分页和虚拟滚动前，必须遵守 [长列表与性能规范](docs/design/LARGE_LISTS.md)，逐项核对第 4 节。主页命令禁止固定总量截断，筛选先于分批。新增长列表优先通过共享层接入 TanStack Virtual，不得各页重复自研。键盘定位和动作以完整逻辑序列的稳定 ID 为准。记录改造前后性能、包体增量与双端待验项。

- **交互必读与验收**：新增或修改视图、键位、浮层、列表、底栏、设置或插件 UI 前必须阅读并遵守 [docs/design/INTERACTION_SYSTEM.md](docs/design/INTERACTION_SYSTEM.md)，逐项核对第 5 节。⌘K / Ctrl+K 只开操作，⌘P / Ctrl+P 只开筛选，两者互斥并精确匹配修饰键。显示与执行共用筛选后的稳定 ID，普通主动作四入口一致，预览禁止真实副作用。交互修改须有回归测试。

- **上下文动作必读与门禁**：新增或修改主页结果类型、子视图、对象状态、动作、快捷键、底栏或插件操作前，先读 [上下文动作面板规范](docs/design/CONTEXT_ACTIONS.md) 第 0、4 节。先列目标 ID、状态、主动作、可用条件、危险与空态，再实现。新增 `CommandKind` / `SUBVIEWS` 项必须同步第 0 节登记表与 `src/__tests__/contextActions.test.mjs` 真实动作构建用例。既有类型新增状态也要补正反用例。禁止用空提供器、跳过检查或复制一套页面菜单占位。运行 `npm run check:actions`（已由 `check:all` 的 `npm test` 覆盖），再按交互规范第 5 节验证实际派发与取消。第 1、3、5 节的待办不代表已实现。

- **克制边框（默认无硬边框）**：快捷键提示（`<kbd>`）、计数徽章、别名/标签、行内状态芯片等小元素**默认禁止**使用 `border` / `border-border-strong` 或底部凸起投影（如 `shadow-[0_1px_0_0_var(--border)]`）；优先用纯文字（`text-muted-foreground`）或无边框轻底色（如 `bg-foreground/[0.07]` / `dark:bg-white/[0.10]` 或 `bg-sunken`）区分层级。列表选中态同样只用背景高亮（`bg-accent`），禁止叠加 `inset` 1px 描边。仅在确实需要强视觉边界的交互容器（输入框聚焦态、弹窗、下拉菜单、复选框、主/次描边按钮、待验证的特殊控件）中按需加边框。

- **搜索匹配高亮只用文字色**：命中字符（`<mark>`）只允许使用强调色文字（`text-primary`）并用 `bg-transparent` 清除浏览器默认黄底；**禁止**叠加底色块（如 `bg-primary/15`）、内边距、圆角或边框。主结果列表（`ResultRow`）与设置搜索（`SET_MARK`）保持同一套纯文字高亮。

- **功能图标单一真源与全端一致**：全应用的功能图标与内置命令图标统一收敛到 `src/components/icons/Artwork.tsx`（唯一真源，`BuiltinIcon` 与 `SettingsArtTile` 仅作委托封装）。同一功能在主搜索列表（`ResultRow`）、搜索栏回退态（`SearchBar`）、设置侧边栏（`SettingsView`）、设置子页 Hero 与列表回退、快捷键总览（`ShortcutsOverviewPage`）、导入分类（`ImportPage`）等所有位置**必须**复用同一个 `ArtName`，确保配色与图形 100% 一致；禁止在单个页面里用 `SettingsIconTile` 或手写彩色方块 + Lucide 图标另起一套，也禁止不同设置导航项共用同一图标。新增功能/导航图标时直接扩展 `Artwork.tsx`（系统类沿用银灰金属风格，功能类沿用彩色圆角微缩图形）；Lucide 图标仅用于通用交互控件（搜索、返回、开关、删除、更多等操作按钮）及外部实体默认占位（如单个文件、具体窗口方向、未提供图标的第三方插件）。

- **主面板全出血通透滚动与悬浮底栏约定**：主面板所有列表/网格视图（主页及全部子视图）必须允许滚动内容自然延伸至面板最底部、透在悬浮磨砂 `Footer` 下方并通过底部渐隐遮罩柔和淡出，同时在滚动容器末尾留足底部滚动内边距（`pb-[50px]` / `pb-[52px]`、`scroll-pb-[56px]`）及 `data-scrollbar-inset-bottom="52"` 避让悬浮胶囊。单栏视图（主页、Emoji、书签、进程、卸载、系统监控、包管理、商店等）直接由外层 `.body` 承担滚动，**禁止**在子视图内部再包一层 `flex-1 overflow-y-auto` 截断底栏区域；双栏分屏视图（剪贴板、文件搜索、便签、文本片段）将外层 `.body` 设为 `overflow-hidden pb-0`，由左栏滚动列表自行承接底部渐隐遮罩与 `pb-[52px]`。子视图的底部选中项信息或状态摘要（如 Emoji 名称与关键词）必须通过 `Footer` 的 `leftContent` 插槽展示在最底栏左下角，与右下角操作胶囊齐平对齐，**禁止**在内容区底端另起横条把列表/网格顶离底栏。

- **筛选统一走 `⌘P`（Command + P）下拉菜单**：在剪贴板历史等已有右上角 `⌘P` 筛选下拉的视图中，**禁止**在搜索栏或标题栏下方再新增/恢复横向筛选标签栏（如 `全部 / 文本 / 链接 / 代码 / 颜色 / 文件 / 图片`），避免双份入口和占用垂直空间。

- **筛选菜单文案与图标统一（`FilterDropdown`）**：所有 `⌘P` / `Ctrl+P` 筛选下拉的每个选项都必须带前置单色字标，`FilterOption.iconNode` 必填且统一取自 `src/components/icons/FilterGlyphs.tsx`（16px 网格、1.5px 圆头描边、单一 `currentColor`，固定 16px 图标槽），禁止在调用处临时拼 Lucide 图标、彩色底板或 Emoji，禁用 `Artwork` 彩色图标代替。任何筛选的「不限」选项文案一律只写「全部」/“All”，禁止写「全部类型 / 全部便签 / 全部浏览器 / 全部文件夹 / 全部分组 / 全部窗口 / 全部分类 / 全部平台」；触发按钮同时显示当前选项的图标与文案。排序菜单复用同一槽位与 `MetricGlyphs`。完整判据与回归要求见 [筛选菜单规范](docs/design/FILTER_MENUS.md)。

- **二级页面返回主页强约束（`Esc` / 空搜索框 `Backspace` / 左上角 `<` 返回按钮）**：
  - 所有主面板二级页面（`src/launcher/subviews.ts` 中 `SUBVIEWS` 定义的全部子视图，含剪贴板、文件搜索、文本片段、便签、窗口布局、书签、Emoji、进程、系统监控、卸载、包管理、扩展商店等，以及插件视图 `plugin`、内嵌设置页 `settings`）在默认键位模式下**严禁**按一次 `Esc` 直接隐藏/退出主面板。
  - **`Esc` 行为**：浮层（动作面板 `⌘K`、筛选下拉 `⌘P`、确认弹窗等）打开时先关浮层；否则默认 `clear-or-back` 模式下，搜索框有内容先清空搜索词，搜索框为空时返回上一级/主页（`navigate-back` 模式下直接返回上一级/主页；仅当用户在设置中显式选择 `close-window` 时才直接隐藏主面板）。
  - **`Backspace`（删除键）行为**：在任意二级页面或插件视图中，当搜索框内容已清空（`query.length === 0`）、未处于输入法组合态且焦点不在子视图内部其他可编辑控件（`input` / `textarea` / `select` / `contenteditable`）时，按下无修饰键的 `Backspace` 必须返回上一级/主页。
  - **左上角 `<` 返回按钮**：始终直接返回上一级/主页（不受 `escapeBehavior` 影响）。
  - **单一真源与防复发红线**：二级视图集合以 `src/launcher/subviews.ts` 的 `SUBVIEWS` / `isSubview()` 为唯一真源，`src/launcher/keyboard.ts`（`resolveEscapeAction`、`resolveEmptyBackspaceAction`）、`src/hooks/useLauncher.ts`、`src/App.tsx` 必须统一复用 `isSubview()`，**禁止**各自手写硬编码列表；嵌入主面板的子视图不得私自监听未 `stopPropagation` 的 `Escape` 导致双次触发返回并误隐藏窗口。新增任何二级视图时必须纳入 `SUBVIEWS`，并由 `src/__tests__/keyboard.test.mjs` 遍历全量校验。

- **全局悬浮滚动条单一真源与安全槽**：全应用滚动条统一由 `src/lib/overlayScrollbar.ts`（在 `src/main.tsx` 单例挂载）与 `src/styles.css` 中的 `.fd-sb` / `.fd-sb-thumb` 负责，对标 Raycast 三态（静止完全隐藏且 `pointer-events: none`、真实滚动浮现 `3.5px` 无轨道短胶囊 `20–32px` 并自动淡出、悬停可见滑块时立即展开为 `12px` 无硬边框浅槽轨与 `10px` 滑块，拖拽保持相同宽度，横向占位 `14px`）。**严禁**在组件中另写独立自定义滚动条、局部覆写 `::-webkit-scrollbar` 视觉样式或恢复空闲全页面 `pointermove` 近边呼出；所有独立纵向滚动容器必须保留 `≥ pr-3.5`（`14px`）右安全槽，带中线的双栏左侧列表采用 `gap-0` + `pr-3.5` 让滚动条贴线不压字，带底部悬浮底栏的容器通过 `data-scrollbar-inset-bottom` 声明避让。完整复盘与防复发红线见 `docs/OVERLAY_SCROLLBAR.md`。

- **样式预算**：`src/styles.css` 只保留核心必要样式，**总行数不超过 350 行**（当前 301 行，由 `npm run check:css` 自动门禁校验）。禁止为单个页面 / 控件新增私有 CSS 类，禁止另起平行设计令牌族（曾经的 `--sc-*` 已下线，令牌统一用主应用 `--c-*`），禁止用行内 `style` 硬编码颜色、边框等视觉细节（仅允许一次性几何值，如宽度）。
- **新样式走 Tailwind**：新 UI 一律用 Tailwind 原子类或 `src/components/ui/` 的基础原语；多个组件共用的原子类字符串集中在 `src/components/settings/styles.ts` 这类 TS 常量文件里，不落成 CSS。确需在 `src/styles.css` 新增规则时，先说明为什么 Tailwind 做不到，并在 `docs/STATUS.md` 记录原因，同时保证文件仍在预算内。

- 每次迭代结束先更新 `docs/STATUS.md`：写清做了什么、实测结果、待验项和下一步。
- 用户说「推送」时，先把文档更新完并提交固化，再推送；不要推送没有记录的改动。
- 推送前检查 `git status`，确认没有构建产物、依赖目录、密钥或用户数据被带进去。
- 除用户明确要求外，不推送、不建远端、不改写历史。

## 预算

- 单平台、单架构 Release 安装包首版目标 ≤ 15 MB。
- 分别记录主安装包、首次下载量、安装后磁盘占用、Node 与插件增量。
- 性能目标（待实测）：热键到可输入 P95 ≤ 50 ms，1 万条本地匹配 P95 ≤ 20 ms。

## 打包与 CI 分工

- **日常开发与真机联调统一使用 Dev 模式**：运行 `npm run app:dev`（`tauri dev`），不生成 `.app` 安装包，避免 Spotlight 索引出多个旧副本。
- **开发启动方式**：不要在代理内部终端常驻运行 `npm run app:dev`，改为在用户的外部终端 **Ghostty** 中打开并运行（如 `open -a Ghostty ...`）。
- **Release 包仅在发版或最终验收时构建**：macOS 产出后只保留并覆盖安装到单一位置 `/Applications/Flickdash.app`，不在 `target/` 或其他目录保留多个旧测试包。
- **Dev 与 Release 区分**：日常测试优先在 Dev 模式完成；若本机曾安装旧版 `.app`，先退出旧进程再清理旧包。
- **macOS 打包只能在本机执行**：在本地 Mac 上运行 `npm run app:build` 产出 `Flickdash.app` 和 DMG。禁止在 GitHub Actions 中使用 `macos-*` 托管 runner 构建或打包。
- **Windows 打包优先走 GitHub Actions 托管 runner**：通过 `.github/workflows/ci.yml` 的手动 `workflow_dispatch` 在 `windows-latest` 上构建，不设 `push` / `pull_request` 自动触发。
- **Actions 额度不足时，Windows 改走自托管 runner**：使用 `.github/workflows/windows-self-hosted.yml`（标签 `flickdash-win`），初始化脚本为 `scripts/setup-flickdash-windows.ps1`。详见 `docs/RELEASE_WORKFLOW.md`。
