# 开发进度

最后更新：2026-12-20（M0 技术验证阶段 · 第二次实测）

## 迭代记录

| 日期 | 内容 | 状态 |
| --- | --- | --- |
| 2026-12-18 | 项目初始化：`AGENTS.md`、`docs/PLAN.md`、`docs/STATUS.md`、`docs/THIRD_PARTY.md`、`README.md`；Rust 核心与平台适配层、Tauri 应用、React 前端、Node 插件运行时、示例插件、CI 工作流 | 已完成 |
| 2026-12-18 | M0 技术验证：macOS 最小包构建、应用内自检端到端、体积与性能测量 | 已完成；界面四项与 Windows 待验 |
| 2026-12-18 | 首次推送：固化本文件与 `AGENTS.md` 的迭代规则，提交并推送到 `origin/main` | 已完成 |
| 2026-12-20 | M0 续跑：macOS 启动器界面实测（热键、中文输入、打开应用、Esc）、修复热键冲突致命退出与本地化应用名、补充前端按键单测并接入 CI | 部分完成；Windows CI 与输入法组合仍待验 |

## 0. 规划文档来源

`/Users/jerry/Project/tinycast/LAUNCHER_PLAN.md` 在 Tinycast 工作区中不存在，Git 历史里也没有任何分支包含它。
该内容以悬空对象的形式留在 Tinycast 的对象库里（blob `7c4580041c73fa7682d235f1a568a5e7dce7baa1`，13,122 字节），
已只读导出并保存为 `docs/PLAN.md`（SHA-256 `f98d0d7e09c49463062ebd46e2c8247f925c56604344b78b01ee2d4d8c38024d`）。
Tinycast 工作区与 Git 状态未做任何修改。请确认这份内容与你手上的版本一致。

## 1. 环境

| 项目 | 取值 |
| --- | --- |
| 操作系统 | macOS 27.3（26C62），arm64 |
| Rust | 1.100.1（rustup stable），已装 `x86_64-pc-windows-msvc` 标准库（仅用于类型检查） |
| Node.js | v24.14.1，npm 11.13.0 |
| Tauri | 2.13.1 |
| 前端 | React 19.3.1、Vite 8.4.4、TypeScript 5.9 |
| Windows 实机 | 无 |

## 2. M0 验收对照

规划中的 M0 标准：两端可构建最小包；热键呼出、中文输入、打开应用、Esc 收起并还原焦点；一个可信插件完成一次真实操作并记录运行时增量；缺少实测条件就标记待验。

| 验收项 | macOS | Windows | 依据 |
| --- | --- | --- | --- |
| 最小可构建包 | 已通过 | 待验 | macOS：`Flickdash.app` 4.30 MiB、DMG 2.38 MiB。Windows：平台层通过 `cargo check` 与 `cargo clippy --target x86_64-pc-windows-msvc`，未构建安装包 |
| 热键呼出 | 部分通过 | 待验 | 2026-12-20 实测：⌥Space 注册成功，按下后日志出现 `global shortcut pressed`，面板随之显示/隐藏。合成按键事件只能送达目标进程，无法从其他应用发起系统级热键，跨应用呼出待人工确认 |
| 中文输入 | 部分通过 | 待验 | 中文文本可输入并参与匹配（实测输入「备忘」「Calc」）。输入法组合期行为由单测覆盖（`npm test`），未用真实输入法（系统装有 Rime，但合成按键无法触发候选窗） |
| 打开应用 | 已通过 | 待验 | 2026-12-20 实测：搜索 `Calc` → 回车 → `Calculator` 进程启动（PID 26374），面板同时收起 |
| Esc 收起并还原焦点 | 部分通过 | 待验 | 2026-12-20 实测：Esc 后面板隐藏（窗口 AX 立即不可达）。自动化工具有限：前台应用始终被 Codex 应用占据，无法区分「已还原到原应用」与「系统默认回到 Codex」，还原目标待人工确认 |
| 可信插件完成一次真实操作 | 已通过 | 待验 | 自检覆盖：视图命令渲染、动作回传、剪贴板写入、Toast、no-view 命令、存储持久化 |
| 运行时增量 | 已记录 | 待验 | 见第 4 节 |

界面相关的四项（热键、输入法、打开应用、Esc 焦点）需要人工在桌面验证：验证时机器正在被使用，自动验证会抢焦点，所以留待人工确认。手动步骤见第 8 节。

2026-12-20 的实测方式：在仓库内复制一份已签名的 `Flickdash.app`（`src-tauri/target/m0test/`）用于界面观察，避免改动 `/Applications` 中的既有安装；测试结束后已停止全部实例并清空临时环境变量。

### 2.1 本轮实测发现的问题与处理

| 问题 | 现象 | 处理 | 状态 |
| --- | --- | --- | --- |
| 热键被占用即致命退出 | 启动时 `register_hotkey` 失败会让 `setup` 返回错误，进程以 `failed to run flickdash` 直接崩溃，用户看不到原因 | 注册失败不再中断启动；错误写入状态、通过 `launcher://notice` 事件与 `diagnostics` 命令暴露，界面以警告提示呈现 | 已修复并通过自动检查 |
| `cargo build --release` 产出的包无法显示界面 | 直接用 cargo 构建的二进制内不含前端资源，运行后是空白窗口（`tauri build` 正常） | 明确构建方式必须用 `npm run app:build`（`tauri build`）；本轮实测即由此产生空白窗口 | 已修复（流程约束），CI 用 `cargo test/clippy` 不受影响 |
| 同 bundle id 出现两份副本会崩溃 | macOS 以 `NSApplication aborting because duplicate bundle identifier` 终止后启动的实例 | 不改产品行为（正常安装不会出现），但记录为开发期注意事项；实测期间用独立副本目录并改测试 bundle 标识规避 | 已记录 |
| 系统应用缺少本地化名称 | 中文查询「备忘」匹配不到「备忘录」，因为只读了 `CFBundleDisplayName`/`CFBundleName` | 平台层新增本地化名称读取（NSBundle → NSURL 本地化键 → LaunchServices），并把其它名称写入关键词参与匹配；已验证 `FindMy` → `Find My` 等名称修正 | 部分修复：系统应用的本地化名仍取不到（见第 9 节） |
| 前端按键逻辑没有可回归的测试 | 输入法组合保护只存在于组件内部 | 抽出 `src/keyboard.ts` 纯函数并新增 `src/keyboard.test.mjs`（`node --test`），CI 增加 `npm test` | 已完成 |

## 3. 已通过的自动验证

| 检查 | 结果 |
| --- | --- |
| `cargo test --workspace` | 56 项通过（核心 crate、平台层本地化名称测试，含插件宿主进程测试） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 无警告 |
| `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc -- -D warnings` | 无警告（仅类型检查，未链接、未运行） |
| `npm run typecheck`、`npm run build` | 通过，前端产物 226 KB（gzip 71 KB） |
| `npm test`（新增） | 3 项通过：按键映射、输入法组合期忽略方向键/回车/Esc、结果环回 |
| `node plugin-runtime/test/smoke.mjs` | 通过：视图与 no-view 命令、处理器回传、宿主调用、结束事件 |
| 应用内自检 `FLICKDASH_SELFTEST=1` | 通过，输出见下 |

自检实际输出（Debug 构建，示例插件）：

```text
index: 126 commands (124 apps, 2 plugin commands)
search 'greet': 1 results in 260.375µs -> Greet [plugin:hello-world/greet]
view session started: s1
render tree validated, top-level children: ["List"]
dispatching handler 1:onAction
host call observed: Clipboard.copy
clipboard updated by plugin: "Hello from Flickdash (0)"
toast host call observed after copy
no-view session s2 finished
plugin storage greet-count = Some("1")
```

自检会读写系统剪贴板，结束时恢复原有内容。

2026-12-20 用新构建复跑自检（同一流程）通过，索引为 128 条命令（126 apps + 2 plugin commands，条数差异来自本机新增应用）：

```text
SELFTEST OK
index: 128 commands (126 apps, 2 plugin commands)
search 'greet': 1 results in 291.5µs -> Greet [plugin:hello-world/greet]
render tree validated, top-level children: ["List"]
host call observed: Clipboard.copy
toast host call observed after copy
no-view session s2 finished
plugin storage greet-count = Some("2")
plugin runtime shut down
```

注意：自检必须能在正常登录会话中运行。在受限沙箱里直接启动 GUI 进程会在初始化阶段阻塞且无输出，需要在沙箱外执行。

## 4. 体积（macOS，arm64，Release）

| 项目 | 数值 |
| --- | --- |
| 主安装包（DMG） | 2.38 MiB（2,491,651 字节） |
| 首次下载量 | 同 DMG |
| 安装后磁盘占用 | 4.3 MB（`Flickdash.app`） |
| 可执行文件 | 3.8 MB |
| 应用资源 | 492 KB（图标 66 KB + 插件运行时 434 KB） |
| Node.js 增量 | 0：主安装包不捆绑 Node.js，使用本机 Node |
| 插件增量 | 运行时 424 KB；示例插件自身约 4.6 KB |

规划目标为单平台单架构 ≤ 15 MB，当前满足。Windows 体积待验。

2026-12-20 重新构建后数值基本不变：DMG 2.38 MiB（2,494,302 字节）、`Flickdash.app` 4.3 MB、可执行文件 4,008,928 字节、插件运行时 424 KB。

## 5. 性能

| 指标 | 结果 | 目标 |
| --- | --- | --- |
| 1 万条本地匹配（Release、进程内、合成数据、30 次） | 中位 7.4 ms，P95 14.2 ms | P95 ≤ 20 ms |
| 热键触发到可输入 | 待验 | P95 ≤ 50 ms |

搜索延迟在 `cargo test --release -p flickdash-core search_latency -- --nocapture` 下测得，包含排序与结果构造。

## 6. 资源（macOS，统计口径为 RSS）

| 场景 | 结果 |
| --- | --- |
| 应用隐藏空闲 | 约 82.9 MB（含 WKWebView） |
| 插件运行时空闲（Node 子进程） | 约 50.4 MB |
| 打开面板 | 待验 |
| 运行插件时 | 待验 |
| 退出插件一分钟后的进程树 | 待验 |

## 7. 插件兼容记录

| 插件 | 命令 | 平台 | 版本 | 状态 |
| --- | --- | --- | --- | --- |
| hello-world（自写示例） | greet（view） | macOS | 0.1.0 | 完成主流程：渲染、动作回传、剪贴板、Toast、存储 |
| hello-world（自写示例） | count（no-view） | macOS | 0.1.0 | 完成主流程：存储读写、HUD、结束 |
| 真实 Raycast 插件 | — | — | — | 未测试，等待 3～5 个常用插件名单 |

插件运行时支持：视图命令（List、Detail、ActionPanel、Action 及其常用便捷动作）、no-view 命令、`Clipboard`、`LocalStorage`、`showToast`、`showHUD`、`open`、`closeMainWindow`、导航栈。未实现：Form、Grid 渲染、menu-bar 命令、OAuth、偏好设置、后台刷新。

2026-12-20 兼容性复核：运行时与示例插件重新构建后冒烟测试通过；新构建的应用内自检再次跑通完整插件链路（渲染 → 动作 → 剪贴板 → Toast → no-view → 存储）。真实 Raycast 插件仍缺样本，无法给出兼容性结论。

## 8. 手动验证步骤（macOS）

```sh
npm run runtime:build
node scripts/build-example-plugin.mjs
FLICKDASH_PLUGIN_DIR="$PWD/plugins" npm run app:dev
```

注意：必须用 `npm run app:build`（`tauri build`）产出可运行的 app 包；`cargo build --release` 得到的二进制不含前端资源，运行后是空白窗口。

1. 按 ⌥Space 呼出面板，确认输入框获得焦点（从其他应用唤起也要确认一次）。
2. 用中文输入法输入「微信」或英文关键字，确认组合期间方向键与回车不误触。
3. 输入「备忘」「微信」等中文，确认能匹配到系统应用；若匹配不到，记下应用名以便补本地化名称。
4. 回车打开一个应用，确认窗口收起、焦点回到原应用。
5. 再按 ⌥Space，输入 greet 回车，确认列表渲染；回车执行 Copy Greeting，确认剪贴板内容与 Toast。
6. 按 Esc 收起面板，确认焦点回到原先的前台应用。
7. 用另一个应用占用 ⌥Space 后启动 Flickdash，确认界面出现「Global shortcut unavailable」提示而不是直接崩溃。

复跑自检：

```sh
cd src-tauri
FLICKDASH_SELFTEST=1 FLICKDASH_PLUGIN_DIR="$PWD/../plugins" ./target/debug/flickdash
```

## 9. 与规划的差异和已知缺口

- 应用名称除 `CFBundleDisplayName`、`CFBundleName` 与文件名外，已尝试读取本地化名称；系统自带头像应用（如「备忘录」）的本地化名保存在系统应用名数据库里，本机三条读取途径都只返回英文名，仍匹配不到中文查询。
- 非拉丁文字没有罗马化匹配，中文名称只能直接匹配。
- 排序是自定的简化规则：精确匹配、匹配分数、使用频率、类型优先级、名称。没有别名与历史搜索词。
- 界面只渲染 List 与 Detail 的最小子集，没有动作面板菜单、表单与网格。
- 插件只支持本地目录扫描，没有安装、更新、卸载流程。
- 插件运行在普通 Node.js 进程中，没有系统级隔离，与规划一致：M0 只运行可信插件。
- 窗口不透明，没有毛玻璃与托盘图标；图标是脚本生成的占位图标。
- macOS 适配层用 `objc2` 直接调用 AppKit，没有走命令行工具。

## 10. 下一步

1. 人工完成第 8 节第 1、2、6、7 项（跨应用热键、真实输入法组合、Esc 焦点还原、热键冲突提示），回填第 2 节。
2. Windows CI：本轮网络不可用且 `gh` 令牌失效，无法触发或查看 `.github/workflows/ci.yml`。需要恢复 GitHub 访问后跑一次两个 job；本地已用 `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --all-targets -- -D warnings` 覆盖 Windows 条件编译。
3. 提供 3～5 个常用插件名称或商店链接，做真实插件验证。
4. M0 复盘：确认热键与焦点体验、体积与内存是否达标，再锁定 M1 范围。
