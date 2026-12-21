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
| `FLICKDASH_RUNTIME_PATH` | 插件运行时脚本路径 |
| `FLICKDASH_NODE` | Node.js 可执行文件路径，默认 `node` |
| `FLICKDASH_DEBUG` | 打开插件运行时与宿主日志 |
| `FLICKDASH_DATA_DIR` | 覆盖应用数据目录（测试用，配合独立临时目录） |
| `FLICKDASH_CLIPBOARD` | 设为 `memory` 时用内存模拟剪贴板，自检/测试不读写真实系统剪贴板 |
| `FLICKDASH_WINDOW_BUILTIN` | macOS 显示前检查内建屏几何位置，定位失败拒绝显示，无法保证 Space 隔离 |
| `FLICKDASH_TEST_TRIGGER` | 设为文件路径时启用测试触发器：修改该文件等同按一次全局热键，用于延迟测量 |
| `FLICKDASH_TEST_CONFIRM` | `scripts/latency-run.sh` 需设为 `1` 才允许显示窗口并采样 |

## 通用设置与本地插件

在「设置 → 通用」输入已审查的本地预编译目录、ZIP 或 tar.gz 的绝对路径。根目录或单层包目录需要 `package.json` 和每个命令对应的 `<命令名>.js`。解包依赖系统 `tar`，安装不联网、不运行安装脚本。安装后默认禁用，检查版本及偏好后手动启用。命令 ID 为 `plugin:<扩展名>/<命令名>`。执行插件才启动 Node，普通 Node 进程能访问本机文件与网络，只运行可信代码。

禁用移除索引项并停止对应会话。卸载会移除注册记录及偏好，插件目录和独立存储移至数据目录下的 `plugin-archive`。失败安装可能保留 `plugin-staging`。不自动清理归档。旧版手动放置的插件需从独立来源安装，或通过开发目录显式加载。

偏好编辑器接受清单声明的非敏感 JSON 对象，按扩展写入 SQLite，启动时校验必填项、合并默认值并注入 `context.preferences`。密码偏好尚未接入凭证库，拒绝设置密码，切勿在普通字段填入凭证。

文本片段支持完整关键词展开与 `{date}`、`{time}`、`{cursor}`、`{clipboard}`。剪贴板历史仅限 `memory` 模式手动记录，不监听、不写入历史数据库。文件搜索最多显示 50 项，布局预览使用 1440 × 900 模拟屏幕。

| 功能 | 设置键或新增 Tauri 命令 |
| --- | --- |
| 通用设置 | `search.sensitivity`、`history.enabled`、`appearance`、`tray.enabled`（默认关闭，还需 `tray` feature），`hotkey` 和 `appearance.material` 通过专用接口修改 |
| 本地工具 | `tools_status`、`clip_history`、`snippet_list`、`snippet_save`、`snippet_remove`、`snippet_expand`、`file_search`、`layout_preview` |
| 插件管理 | `list_plugins`、`install_plugin`、`set_plugin_enabled`、`uninstall_plugin`、`plugin_preferences` |

2026-12-21 本地自动验证通过。Windows 仅平台层交叉编译检查通过，原生构建、安装包、系统 `tar` 与两端 GUI 均待验。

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
