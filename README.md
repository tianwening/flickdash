# Flickdash

面向 macOS 与 Windows 的跨平台启动器：打开应用、运行命令、按需运行 Raycast 风格的插件。

- 桌面壳：Tauri 2
- 核心：Rust + SQLite
- 界面：React + TypeScript + Vite
- 插件：按需启动的 Node.js 子进程，提供最小 `@raycast/api` 兼容层

当前处于 M0/M1 验收阶段。参阅[架构审查与阶段复查清单](docs/ARCHITECTURE_REVIEW.md)、[进度](docs/STATUS.md)、[规划](docs/PLAN.md)、[机器可执行任务清单](docs/NEXT_TASKS.md)和[协作规则](AGENTS.md)。

## 目录结构

```text
src/                     前端（React + TypeScript）
  hooks/                 控制逻辑（搜索、会话、窗口事件、键盘）
  components/            视图组件（搜索框、结果行、设置页、提示）
src-tauri/               Tauri 应用
  crates/core/           纯 Rust 核心：模糊匹配、排序、存储、插件协议与进程管理
  crates/platform/       平台适配层：macOS 与 Windows
  src/                   应用装配、命令、插件宿主桥接、材质与图标缓存
plugin-runtime/          Node.js 插件运行时与打包脚本
examples/hello-world/    自写的可信示例插件
scripts/                 图标与示例插件构建、延迟测量、驻留测量脚本
docs/                    规划、进度、第三方记录
```

## 开发

```sh
npm install
npm --prefix plugin-runtime install
npm run runtime:build            # 生成 plugin-runtime/dist/runtime.cjs
node scripts/build-example-plugin.mjs   # 生成 plugins/hello-world
npm run app:dev                  # 开发运行
npm run app:build                # 产出可运行的 app 包（不要用 cargo build --release 代替）
```

> 只用 `cargo build --release` 得到的二进制不包含前端资源，运行后是空白窗口。可安装产物必须由 `npm run app:build`（`tauri build`）产出。

环境变量：

| 变量 | 作用 |
| --- | --- |
| `FLICKDASH_PLUGIN_DIR` | 显式指定可信开发插件的父目录。默认仅加载注册表中已启用的插件，受管同名项优先 |
| `FLICKDASH_SELFTEST_INSTALL` | 配合 `FLICKDASH_SELFTEST=1`、独立数据目录与内存剪贴板使用，指向已编译的 `hello-world` 目录绝对路径 |
| `FLICKDASH_FILE_LISTINGS` | 注入 JSON 目录清单，例如 `{"demo":[{"name":"report.txt","is_dir":false}]}`。未注入或解析失败时关闭，不遍历磁盘 |
| `FLICKDASH_WINDOW_LAYOUT` | 仅 `preview` 开启模拟屏幕布局计算，默认关闭，不移动真实窗口 |
| `FLICKDASH_SELFTEST_IMPORT` | 配合 `FLICKDASH_SELFTEST=1` 使用，指向一个合成 Raycast 导出 JSON 的绝对路径，自检会跑一次预览与提交并核对写入结果 |
| `FLICKDASH_RUNTIME_PATH` | 插件运行时脚本路径 |
| `FLICKDASH_NODE` | Node.js 可执行文件路径，默认 `node` |
| `FLICKDASH_DEBUG` | 打开插件运行时与宿主日志 |
| `FLICKDASH_DATA_DIR` | 覆盖应用数据目录（测试用，配合独立临时目录） |
| `FLICKDASH_CLIPBOARD` | 设为 `memory` 时用内存模拟剪贴板，自检/测试不读写真实系统剪贴板 |
| `FLICKDASH_SECRET_STORE` | 设为 `system` 时请求系统凭证库；默认使用进程内存后端，OS 适配未实现时拒绝并回退，绝不静默写入别处 |
| `FLICKDASH_WINDOW_BUILTIN` | macOS 显示前检查内建屏几何位置，定位失败拒绝显示，无法保证 Space 隔离 |
| `FLICKDASH_TEST_TRIGGER` | 设为文件路径时启用测试触发器：修改该文件等同按一次全局热键，用于延迟测量 |
| `FLICKDASH_TEST_CONFIRM` | `scripts/latency-run.sh` 需设为 `1` 才允许显示窗口并采样 |

## 通用设置与本地插件

在「设置 → 通用」输入已审查的本地预编译目录、ZIP 或 tar.gz 的绝对路径。根目录或单层包目录需要 `package.json` 和每个命令对应的 `<命令名>.js`。解包依赖系统 `tar`，安装不联网、不运行安装脚本。安装后默认禁用，检查版本及偏好后手动启用。命令 ID 为 `plugin:<扩展名>/<命令名>`。执行插件才启动 Node，普通 Node 进程能访问本机文件与网络，只运行可信代码。

禁用移除索引项并停止对应会话。卸载会移除注册记录及偏好，插件目录和独立存储移至数据目录下的 `plugin-archive`。失败安装可能保留 `plugin-staging`。不自动清理归档。旧版手动放置的插件需从独立来源安装，或通过开发目录显式加载。

偏好编辑器接受清单声明的非敏感 JSON 对象，按扩展写入 SQLite，启动时校验必填项、合并默认值并注入 `context.preferences`。清单声明为 `password` 类型的偏好走凭证库：设置页只显示「已设置 / 未设置」，明文不进 SQLite、不进日志、不进设置页的返回值，只有插件运行时才会拿到明文；卸载扩展会联动擦除该扩展的全部 secret。切勿在普通字段填入凭证。

## 隐私与文件

「设置 → 隐私与文件」管理两件事。剪贴板一侧是隐私策略：默认关闭捕获，可随时暂停，排除名单按应用名或包名匹配，保留期按秒数与条数淘汰。策略变更只作用于内存，不监听系统剪贴板。文件一侧是目录授权白名单：只有被授权的目录才会进入增量索引，含 `..` 的路径被拒绝，授权结果保存在设置里，下一次启动自动恢复。「模拟一次捕获」用一次合成内容验证策略，不触碰真实剪贴板。

剪贴板策略、目录白名单与插件凭据都只在本机保存，路径与凭证不会离开这台机器。
文本片段支持完整关键词展开与 `{date}`、`{time}`、`{cursor}`、`{clipboard}`。剪贴板历史仅限 `memory` 模式手动记录，不监听、不写入历史数据库。文件搜索最多显示 50 项，布局预览使用 1440 × 900 模拟屏幕。

## 从启动器直接进入的两个子视图

剪贴板历史与文件搜索各自是一个内建命令，在主搜索框输入「剪贴板 / clipboard」或「文件 / file」即可打开，`Esc` 返回主列表并清空查询。两页复用主输入框，因此查询与内容和主搜索走同一套防护：切换视图时旧结果不会被误执行，隐藏面板时它们持有的内容会被丢弃。

| 子视图 | 内建命令 | 键盘 | 数据来源与边界 |
| --- | --- | --- | --- |
| 剪贴板历史 | `builtin:clipboard-history` | `↑↓` 选择、`Enter` 恢复到内存剪贴板、`⌘P`/`Ctrl+P` 置顶、`⌘⌫`/`Ctrl+⌫` 移除、`Esc` 返回 | 仅 `FLICKDASH_CLIPBOARD=memory` 下可用；只走 `clip_history`，不监听系统剪贴板，内容与查询不进入日志或搜索历史 |
| 文件搜索 | `builtin:file-search` | `↑↓` 选择、`Enter` 查看完整路径（不打开文件）、`Esc` 返回 | 只搜索 `FLICKDASH_FILE_LISTINGS` 注入清单，不扫描本机目录；`Enter` 仅显示路径，打开真实文件属后续显式授权范围 |

文件搜索同名文件各自显示可区分的父路径，长路径中间省略，注入清单为空时提示未注入。剪贴板历史置顶项排在最前，「清空未置顶」保留置顶项，图片占位不显示文本内容。

## Raycast 数据导入

「设置 → 导入」（或在主搜索框输入「导入 / import / raycast」直达）接受 Raycast 单独导出的 Snippets 与 Quicklinks 公开 JSON。输入导出文件的绝对路径后先解析预览：预览只读，列出每类数量、冲突、部分支持与不支持项；勾选类别并选择冲突策略（跳过 / 重命名 / 覆盖，默认跳过）后才写入。

导入不联网，只读写本机 SQLite。密码仅用于加密归档，只在一次调用的内存中传递（不可序列化、日志打码、用完清零），不写入日志、数据库或返回值。加密的 `.rayconfig` 归档目前只识别并拒绝：其容器与密钥派生格式未验证。别名只在唯一匹配现有命令时导入，否则进入待确认列表。重复导入按内容指纹幂等，提交失败按撤销步骤回滚，报告中如实说明是否回滚成功。范围与验收见 [docs/RAYCAST_IMPORT.md](docs/RAYCAST_IMPORT.md)。

| 功能 | 设置键或新增 Tauri 命令 |
| --- | --- |
| 通用设置 | `search.sensitivity`、`history.enabled`、`appearance`、`tray.enabled`（默认关闭，还需 `tray` feature），`hotkey` 和 `appearance.material` 通过专用接口修改 |
| 开机自启 | `autostart_status`、`autostart_set`（macOS LaunchAgents plist / Windows `Run` 注册表；自动测试通过，真机待验） |
| 本地工具 | `tools_status`、`clip_history`、`snippet_list`、`snippet_save`、`snippet_remove`、`snippet_expand`、`file_search`、`layout_preview` |
| 隐私与文件 | `clip_privacy_get`、`clip_privacy_set`、`clip_privacy_pause`、`clip_admit_simulated`、`clip_apply_retention`、`file_roots_add_canonical`、`file_roots_list`、`file_roots_remove`、`file_apply_changes_simulated` |
| 插件管理 | `list_plugins`、`install_plugin`、`set_plugin_enabled`、`uninstall_plugin`、`plugin_preferences`、`plugin_preferences_manifest`（按扩展读取偏好字段定义，扩展缺失返回 `error.plugin.not_found`，清单损坏返回 `error.plugin.manifest_invalid`） |

2026-12-24 第十七至二十三批已完成 10k 文件搜索性能优化（median `8.95 ms` → `1.07 ms`）、Tailwind 对比度审计（graded 310 → 550 色对、0 below AA）、共享几何 crate `flickdash-geom` 与 `window_ops` / `window_layout` 收口、偏好 manifest 独立 IPC、插件运行时压测套件、OAuth 离线伪授权夹具，以及 Windows 平台层跨平台单测与 parity 自检（76 passed / 0 failed）；上述能力均为「代码完成 / 自动测试通过」，双端真机与安装包均待验。

## 检查

```sh
npm run typecheck
npm run build
npm test                         # 前端按键与输入法组合保护单测
(cd src-tauri && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings)
node scripts/check-ipc.mjs
node --test plugin-runtime/test/*.test.mjs
node plugin-runtime/test/smoke.mjs
```

延迟测量会显示面板并取得焦点。`scripts/visible-guard.sh` 通过 WindowServer 回读显示器的 Space 归属：只有确认面板只落在内建屏、不在主屏任何 Space、内建屏已唤醒且不是镜像时才允许显示，其余情况直接拒绝。采样限制见[内建屏测试交接](docs/BUILTIN_PREVIEW.md)。

```sh
bash scripts/visible-guard.sh                   # 只读：现在是否允许显示（visible-on-builtin / hidden-on-builtin / 拒绝）
bash scripts/latency-run.sh --self-test         # 只验证计数逻辑，不显示窗口
bash scripts/residency-run.sh 30                # 隐藏实例的 RSS 驻留采样，不显示任何窗口
bash scripts/display-guard.sh --pid <pid>       # 只读：某个进程窗口的 Space / 位置
npm run app:build -- --no-bundle                # 或 npm run app:build 出完整 App + DMG
FLICKDASH_TEST_CONFIRM=1 FLICKDASH_LATENCY_BIN=src-tauri/target/release/flickdash \
  bash scripts/latency-run.sh 30                # Release 呼出延迟（测试触发器口径）
bash scripts/capture-panel.sh "$PWD/panel.png" glass light   # 窗口级截图（screencapture -l），仅内建屏
```

内建屏预览默认 dry-run，详见 [docs/BUILTIN_PREVIEW.md](docs/BUILTIN_PREVIEW.md)。

## 外观

- 主题：浅色、深色、跟随系统。
- 材质：玻璃（macOS `NSVisualEffectView` / Windows Acrylic）或实色。系统不支持、初始化失败、请求减少透明度或高对比度时自动回退实色。
- 主题与材质互相独立，材质选择保存在 `appearance.material`，在设置页切换。

## 扩展商店仓库

- 官方扩展与 Store 索引仓库：[`tianwening/flickdash-extensions`](https://github.com/tianwening/flickdash-extensions)（独立 Git 历史，软关联）。
- 默认索引 URL：`https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/registry.json`（允许在客户端覆盖）。
- 索引与 manifest 规范：[`docs/REGISTRY_SCHEMA.md`](https://github.com/tianwening/flickdash-extensions/blob/main/docs/REGISTRY_SCHEMA.md)。
