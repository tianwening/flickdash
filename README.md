# Flickdash

面向 macOS 与 Windows 的跨平台启动器：打开应用、运行命令、按需运行 Raycast 风格的插件。

- 桌面壳：Tauri 2
- 核心：Rust + SQLite
- 界面：React + TypeScript + Vite
- 插件：按需启动的 Node.js 子进程，提供最小 `@raycast/api` 兼容层

当前处于 M0 技术验证阶段，进度与实测记录见 `docs/STATUS.md`，规划见 `docs/PLAN.md`，协作规则见 `AGENTS.md`。

## 目录结构

```text
src/                     前端（React + TypeScript）
src-tauri/               Tauri 应用
  crates/core/           纯 Rust 核心：模糊匹配、排序、存储、插件协议与进程管理
  crates/platform/       平台适配层：macOS 与 Windows
  src/                   应用装配、命令、插件宿主桥接
plugin-runtime/          Node.js 插件运行时与打包脚本
examples/hello-world/    自写的可信示例插件
scripts/                 图标与示例插件构建脚本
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
| `FLICKDASH_PLUGIN_DIR` | 插件目录，默认是应用数据目录下的 `plugins` |
| `FLICKDASH_RUNTIME_PATH` | 插件运行时脚本路径 |
| `FLICKDASH_NODE` | Node.js 可执行文件路径，默认 `node` |
| `FLICKDASH_DEBUG` | 打开插件运行时与宿主日志 |

## 检查

```sh
npm run typecheck
npm run build
npm test                         # 前端按键与输入法组合保护单测
cd src-tauri && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings
node plugin-runtime/test/smoke.mjs
```
