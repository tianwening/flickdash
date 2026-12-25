# 包管理器视图（Homebrew / winget / scoop / choco）方案

状态：设计提案，**未实现**。本文只描述方案与取舍，不含任何实测数据。
参考：Raycast 扩展 `Brew`（命令：Search / Show Installed / Show Upgrades / Upgrade，升级动作在终端执行）。

## 1. 结论：内置，不做插件

包管理器视图作为 **Rust 内置命令** 落地，代码放在
`src-tauri/crates/platform/src/packages/`（平台差异）+ `src-tauri/crates/core/src/packages.rs`（纯解析逻辑），
前端复用现有子视图机制（`src/launcher/subviews.ts`）。

### 为什么不做成插件

1. **插件依赖 Node.js，而包管理器功能不该有这种前置条件。**
   `src-tauri/src/node.rs` 只在本机查找 Node（系统安装、nvm/fnm/asdf 等版本管理器），
   主安装包不捆绑 Node。未装 Node 的机器上插件根本起不来，而"看哪些包能升级"是启动器级的基础能力。
2. **插件链路的成本大于收益。**
   插件在独立 Node 子进程里跑（`plugin-runtime/src/main.js`），启动子进程本身就要上百毫秒；
   `brew outdated` 又要 1～3 秒，插件形态纯属再叠一层开销。
3. **只有内置才能做"启动器级常驻状态"。**
   "3 个包可更新"要出现在主搜索列表里，需要 Rust 侧后台轮询并把结果并进索引；
   插件的输出只存在于插件视图内部，拿不到这个位置。

### 为什么内置的代价可以接受

- 已有同类先例：`platform/src/{metrics,processes,uninstall}.rs` 都是"平台取数 + 纯函数解析"，
  `flickdash-platform` 现有 163 个单测，解析逻辑可以完全离线测试。
- 已有完整模板可抄：`kill-process` / `system-monitor` 两条内置命令，
  覆盖 `state.rs` 注册 → `commands.rs` 分派 → `ipc.ts` → 子视图 → 组件 → 词典的整条链路。
- 已有"按 ID 执行 + 超时 + 不拼 shell 字符串"的约定：`src-tauri/src/scripts.rs`。
  `brew outdated` 同样必须由 Rust 直接 `Command::new("brew").args([...])`，前端只传包 ID。

### 保留的插件化口子

把包管理器做成 **provider 表**（brew / winget / scoop / choco），以后要加 npm 全局包、pipx、mise，
加一行适配器即可。**但不开放"插件执行任意包管理器命令"的 host 能力**：
读操作在内置里做，写操作走终端，插件无法借宿主获得 shell 执行权。

## 1b. 为什么 Raycast 是插件形态，我们却要内置

Raycast 用扩展承载 Homebrew，是**商业模式**决定的，不是技术必然：

1. Raycast 核心闭源，任何第三方能力都只能以扩展形式存在，所以"包管理器"必然是别人写的扩展。
2. Raycast **自带 JS 运行时**，扩展不需要用户装 Node；装完扩展直接能用。
3. 扩展是第三方代码，Raycast 不可能把它编进主程序。

我们的仓库在这三点上完全不同：

| | Raycast | Flickdash |
| --- | --- | --- |
| 第三方能力形态 | 扩展（zip + manifest） | 扩展（Node 子进程） |
| 运行时 | 应用自带 JS 运行时 | **不捆绑 Node**（`src-tauri/src/node.rs` 只在本机找） |
| 谁来写 | 社区作者 | 目前只有我们 |

所以"Raycast 用插件"不能直接推出"我们也该用插件"——照搬会把 Raycast 隐藏掉的运行时成本
（几十 MB 的 JS 运行时 + 每次起子进程）挪到我们身上，而收益（别人写扩展）现在还不存在。

### 可以照搬 Raycast 的那一半：分发形态

我们已经有自己的扩展商店（`flickdash-extensions` 的 `registry.json`，
`src-tauri/crates/core/src/store_registry.rs`）。可以给内置实现挂一个**官方条目**：

- 标记 `builtin: true`，由宿主用 Rust 直接执行，**不走 Node 子进程**；
- 商店里可见、可更新、可卸载（卸载 = 关掉这个 provider，不是真删代码）。

这样既有 Raycast 的"商店里能搜到、能升级"体验，又没有 Node 依赖。
第一批不做，先把内置命令跑通；A 批之后再决定要不要挂商店条目。

## 1c. Windows 用哪个包管理器

**不替用户选，做 provider 表自动探测**；三个都能装就都显示，设置里可勾选启用哪些。
默认展示顺序按"覆盖面 + 稳定性"：

| 优先级 | provider | 取数命令 | 写操作 | 说明 |
| --- | --- | --- | --- | --- |
| 1 | `winget` | `winget list --upgrade-available` | `winget upgrade --id <id>` | Win10 1809+ / Win11 自带 App Installer，覆盖面最广、不用额外装东西 |
| 2 | `scoop` | `scoop status`（表格）、`scoop export`（已装清单 JSON）、`scoop checkup`（健康检查） | `scoop update <pkg>`（**不需要管理员**） | 开发者工具多，用户级安装，适合 CLI 党 |
| 3 | `choco` | `choco outdated --limit-output --ignore-unfound` | `choco upgrade -y <pkg>` | 老牌，多半需要管理员权限 → 由终端弹 UAC |

对应 macOS 三个视图：可更新 / 失效 / 已安装。

- **winget 的"失效"**：源里已下架 / 无可用升级但装了旧版本 → 建议 `winget uninstall`。
- **scoop 的"失效"**：`scoop checkup` 报出的 broken shim、缺 Git / 7-Zip 等，正好对应 `brew missing`。
- **choco 的"失效"**：本地版本与源不同步、pinned 的包。

注意：winget / scoop 的表格输出列名随系统语言本地化，解析要按列位置而非列名；
必要时用 `winget --language en-US` 固定输出语言再解析。

## 1d. 三个 provider 同时装着怎么办：归属规则

### 不存在"以哪个为准"，只存在"这个包归谁管"

scoop 装的 `git` 和 choco 装的 `git` 是**两份不同的安装**，不是同一份数据的不同视图。
所以每个包必须归属到**唯一的管理者**：

- 行的版本、升级动作、卸载动作，一律用**拥有它的那个 provider** 的数据和命令；
- 绝不跨 provider 猜测，也绝不合并版本号。

唯一的例外是 **winget 会报告别人装的包**：winget 读的是系统的 ARP 注册表，
choco 用 installer 装的包会出现在 `winget list` 里（Source 列显示 `chocolatey`）；
而 scoop 装的是 portable 应用，根本不进 ARP，winget 看不见。
→ 于是同一台机器上，**winget 和 choco 会各报一份同一个包**，这是真实的重复，不是 bug。

### 重复的处理

1. 规范化标识：winget 的 `Git.Git` 去掉发布者段、scoop 的 `git`、choco 的 `git`
   统一小写、去空格、去掉已知后缀（`.git` / `-git` / `-cli` / `k`）。
2. 规范化后撞上 → 标为**疑似重复**，两行都保留，各自显示自己的版本和来源。
3. 重复包的升级动作不给"一键全升"，而是**按来源分别执行**：
   两份都在的话，升了 scoop 那份，choco 那份还是旧版——这是事实，不该被 UI 抹平。
4. 规范化是启发式（`rg` / `ripgrep` 这种可能误撞），所以文案写"疑似重复"，不写"重复安装"。

### 谁家的数据算"已安装"的真相

| 包的状态 | 真相来源 |
| --- | --- |
| scoop 装的可执行文件 | scoop（`scoop list` / `scoop export`） |
| choco 装的包 | choco（`choco list --local-only`） |
| winget 装的包 | winget（Source 列为 `winget` / `msstore`） |
| 别人装的、winget 顺带看到的 | winget 那一行，来源标 `chocolatey` 或 `msstore` |
| 没被任何管理器管的（手动装的 app） | 不出现在包视图里（那属于"卸载应用"和"应用索引"的地盘） |

→ 一个包在两个 provider 列表里都出现时，**两份都显示**，各自主人的版本号为准，
另外在 `⌘P` 筛选里给一个"疑似重复"过滤项。

### 用户怎么"选 provider"

三层，从重到轻：

1. **设置 → 包管理器页**：一个「默认包管理器」单选 + 每个 provider 一行状态卡。

   | 选项 | 行为 |
   | --- | --- |
   | **自动（默认）** | 扫描所有已安装的 provider，全部出现在列表里，各自标注来源 |
   | **仅 winget** / **仅 scoop** / **仅 choco** | **锁定模式**：只扫描、只轮询、只显示这一个 provider |

   锁定模式的意义正是"我 Windows 上基本只用 winget，另外两个装归装了但不看"：
   被锁掉的 provider 完全不参与扫描和后台轮询，既不占开销，也不会带来重复噪音。
   锁定项没装时，视图提示"未安装"并给出安装指引，而不是空列表。

   锁定模式下，各 provider 卡片上的启用开关直接反映"未选中"，
   切回"自动"即可恢复全开；不需要第二套开关语义。

2. **视图内筛选**：按约定**不做横向筛选标签栏**，provider 过滤放进 `⌘P` 下拉，
   分组为"全部 / winget / scoop / choco / 疑似重复"。
3. **"只看一个生态"的锁**：即上面设置里的锁定模式（适合 choco 和 scoop 混用、互相看不见的用户）。

**出厂默认是「自动」**：大多数人只装了一个包管理器，自动模式下就等于只有它；
真装了多个又只用一个的用户，改一次设置就锁死，之后不用再看重复噪音。

### 需要一个"默认 provider"吗

只在**写操作**上需要，而且只在"装一个包"这种场景需要（首版不做安装）。
将来如果做安装，默认顺序按**权限最小**排：

> scoop（用户级、不需要管理员）→ winget（系统自带、通常也不需要管理员）→ choco（多半要 UAC）

并始终在动作菜单里列出其他 provider，让用户当场改选，不替用户隐藏。
在锁定模式下，那个被锁定的 provider 就是唯一的默认。

### provider 不可用时不能装作"没有可更新的包"

探测（`where <cli>` / `--version`）失败、或 CLI 报错、或超时，都要把该 provider 标成
**不可用**并显示原因（`error.packages.not_found` / `error.packages.timeout`），
而不是显示成空列表——否则用户会以为一切正常。

## 2. 读 / 写分离

### 只读（Flickdash 进程内执行）

| macOS | Windows |
| --- | --- |
| `brew outdated --json=v2` | `winget list --upgrade-available`（优先 `--output json`，不支持时回退表格解析） |
| `brew missing`（依赖缺失 = 用户说的"失效包"，退出码非 0 仍算有效结果） | `scoop status`（新版支持 `--json`）、`scoop checkup` |
| `brew cleanup -n`（解析 "Would remove … (xx MB)" 汇总可回收空间） | `choco outdated --limit-output --ignore-unfound`（`name\|current\|available\|pinned`） |

`brew doctor` 是自由文本，**不解析**；改成"打开终端跑 `brew doctor`"的入口。

### 写操作（全部开终端执行，不在主进程里跑）

升级、重装、清理都需要交互、可能提权、可能跑很久。Raycast 的 Brew 扩展也是这么做的
（在 Terminal 里跑 `brew upgrade`）。Flickdash 同样：

- macOS：`osascript -e 'tell app "Terminal" to do script "brew upgrade foo"'`
  （检测到 iTerm2 时用 iTerm；都没有则用 Terminal）。
- Windows：`wt.exe cmd /k choco upgrade -y foo`（Windows Terminal），没有 wt 则退回 `powershell.exe`。
- 需要提权的（choco、部分 winget 场景）由终端自己弹 UAC，Flickdash 不碰提权逻辑。

## 3. 视图设计

内置命令 `packages`（关键词：包管理 / 包更新 / brew / homebrew / winget / scoop / choco / 软件包），
打开子视图 `packages`：

- 顶部分段：**可更新 / 失效 / 已安装 / 可清理空间**。
- 行内容：包名、已装版本 → 可用版本、来源（brew formula / cask / winget / scoop / choco）、标记（pinned）。
- 行操作（`⌘K`）：升级（在终端执行）、重装、查看主页（`formulae.brew.sh/formula/<name>`）、复制包名。
- 全局操作：刷新、全部升级（在终端执行）、打开 `brew doctor` / `scoop checkup`。
- 空态：说明"未检测到包管理器"，并给出安装入口文案（指向 scoop / winget 官网）。

样式全部走 Tailwind 原子类，不新增 `src/styles.css` 规则（预算 350 行）。

## 4. 错误码与文案

- Rust 只返回稳定 ID：`error.packages.not_found` / `error.packages.timeout` / `error.packages.parse_failed` /
  `error.packages.no_manager` / `error.packages.terminal_failed`，通知码 `notice.packages.*`。
- 内置命令标题/描述：`builtin.packages.title` / `builtin.packages.description`。
- 全部同步 `src/locales/zh-CN.json` 与 `src/locales/en-US.json`；Rust 不返回面向用户的中英文句子。

## 5. 分批实施

| 批次 | 内容 | 验收 |
| --- | --- | --- |
| A | platform 层 provider 表 + brew 适配器 + core 纯解析单测；内置命令 `packages` + `PackagesView.tsx`（只读列表 + 开终端执行） | macOS 真机列出可更新 / 失效包；解析单测全绿 |
| B | Windows 适配器（winget / scoop / choco），与 A 同批写代码但标"待验" | Windows 真机跑通三个 provider |
| C | 后台轮询 + 主列表徽标"N 个可更新"；`brew cleanup` 空间汇总；修复失效包向导 | 两端实测徽标与轮询开销 |

## 6. 明确不做（首版）

- 不在 Flickdash 进程内执行任何写操作（升级 / 卸载 / 清理）。
- 不解析 `brew doctor`、`brew update` 等自由文本输出。
- 不做包管理器安装（`brew install`）——Raycast 的 Brew 扩展有 Search/Install，
  但那需要 Homebrew API，收益低、失败面大，放到后续单独评估。
- 不做 Brewfile / dotfile 管理。
