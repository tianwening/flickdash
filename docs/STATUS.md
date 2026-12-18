# 开发进度

最后更新：2026-12-18（M0 技术验证阶段）

## 迭代记录

| 日期 | 内容 | 状态 |
| --- | --- | --- |
| 2026-12-18 | 项目初始化：`AGENTS.md`、`docs/PLAN.md`、`docs/STATUS.md`、`docs/THIRD_PARTY.md`、`README.md`；Rust 核心与平台适配层、Tauri 应用、React 前端、Node 插件运行时、示例插件、CI 工作流 | 已完成 |
| 2026-12-18 | M0 技术验证：macOS 最小包构建、应用内自检端到端、体积与性能测量 | 已完成；界面四项与 Windows 待验 |
| 2026-12-18 | 首次推送：固化本文件与 `AGENTS.md` 的迭代规则，提交并推送到 `origin/main` | 已完成 |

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
| 热键呼出 | 待验 | 待验 | ⌥Space 注册在启动时执行且未报错（应用正常运行 6 秒），未做真实按键验证 |
| 中文输入 | 待验 | 待验 | 前端在输入法组合期间忽略方向键、回车与 Esc；未实测输入法 |
| 打开应用 | 待验 | 待验 | 已实现（macOS 用 `NSWorkspace`，Windows 用 `ShellExecuteW`），未实测，避免在用户机器上拉起应用 |
| Esc 收起并还原焦点 | 待验 | 待验 | 已实现（记录前台应用、隐藏后重新激活），未实测 |
| 可信插件完成一次真实操作 | 已通过 | 待验 | 自检覆盖：视图命令渲染、动作回传、剪贴板写入、Toast、no-view 命令、存储持久化 |
| 运行时增量 | 已记录 | 待验 | 见第 4 节 |

界面相关的四项（热键、输入法、打开应用、Esc 焦点）需要人工在桌面验证：验证时机器正在被使用，自动验证会抢焦点，所以留待人工确认。手动步骤见第 8 节。

## 3. 已通过的自动验证

| 检查 | 结果 |
| --- | --- |
| `cargo test --workspace` | 55 项通过（核心 crate，含插件宿主进程测试） |
| `cargo clippy --workspace --all-targets -- -D warnings` | 无警告 |
| `cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc -- -D warnings` | 无警告（仅类型检查，未链接、未运行） |
| `npm run typecheck`、`npm run build` | 通过，前端产物 226 KB（gzip 71 KB） |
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

## 8. 手动验证步骤（macOS）

```sh
npm run runtime:build
node scripts/build-example-plugin.mjs
FLICKDASH_PLUGIN_DIR="$PWD/plugins" npm run app:dev
```

1. 按 ⌥Space 呼出面板，确认输入框获得焦点。
2. 用中文输入法输入「微信」或英文关键字，确认组合期间方向键与回车不误触。
3. 回车打开一个应用，确认窗口收起、焦点回到原应用。
4. 再按 ⌥Space，输入 greet 回车，确认列表渲染；回车执行 Copy Greeting，确认剪贴板内容与 Toast。
5. 按 Esc 收起面板，确认焦点回到原先的前台应用。

复跑自检：

```sh
cd src-tauri
FLICKDASH_SELFTEST=1 FLICKDASH_PLUGIN_DIR="$PWD/../plugins" ./target/debug/flickdash
```

## 9. 与规划的差异和已知缺口

- 应用名称只读取 `CFBundleDisplayName`、`CFBundleName` 与文件名，没有读取本地化名称。
- 非拉丁文字没有罗马化匹配，中文名称只能直接匹配。
- 排序是自定的简化规则：精确匹配、匹配分数、使用频率、类型优先级、名称。没有别名与历史搜索词。
- 界面只渲染 List 与 Detail 的最小子集，没有动作面板菜单、表单与网格。
- 插件只支持本地目录扫描，没有安装、更新、卸载流程。
- 插件运行在普通 Node.js 进程中，没有系统级隔离，与规划一致：M0 只运行可信插件。
- 窗口不透明，没有毛玻璃与托盘图标；图标是脚本生成的占位图标。
- macOS 适配层用 `objc2` 直接调用 AppKit，没有走命令行工具。

## 10. 下一步

1. 人工完成第 8 节的界面验证，并回填第 2 节的待验项。
2. 提供 3～5 个常用插件名称或商店链接，做真实插件验证。
3. 在 Windows 实机或 GitHub Actions 上跑 `.github/workflows/ci.yml`（该工作流尚未运行过）。
4. M0 复盘：确认热键与焦点体验、体积与内存是否达标，再锁定 M1 范围。
