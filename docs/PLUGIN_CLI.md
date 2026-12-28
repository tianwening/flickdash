# `@flickdash/cli` 插件开发工具

本仓库内置官方 CLI 源码：`cli/bin/flickdash-plugin.mjs`。当前版本 `1.0.0-preview.1`，**不发布 npm 包**，从仓库直接运行；构建复用仓库已安装的 `esbuild`。

## 命令

| 命令 | 作用 |
| --- | --- |
| `create <dir>` | 创建三种模板之一：`no-view`（无界面命令）、`list`（列表型）、`form`（表单型）。可选 `--template --id --title --description --author --command` |
| `build [dir] [--out-dir dist]` | 用 esbuild 将每个命令编译为独立 CommonJS 入口，写入 `dist/<command>.js` 与转换后的 `dist/package.json` |
| `validate [dir] [--out-dir dist]` | 校验源码清单、权限/域名、禁止导入、符号链接、敏感文件、产物清单、入口存在性以及源码/产物清单一致性 |
| `test [dir] [--out-dir dist]` | 先构建，再运行 `tests/` 下全部 `*.test.mjs/.cjs/.js`（`node --test --test-concurrency=1`） |
| `dev [dir] [--dev-dir .flickdash/dev] [--once] [--launch --app-dir <dir>]` | 构建到项目内 `.flickdash/dev/<id>`，与正式安装目录隔离；默认监听源码/清单改动并重建，写入 `dev.json` |
| `package [dir] [--out-dir dist] [--release-dir release] [--base-url <url>]` | 构建、校验后生成确定性 ZIP、sha256、sizeBytes、registry entry 与 metadata JSON |
| `keygen` | 生成一组 Ed25519 商店索引签名密钥（32 字节 base64 私钥种子与公钥），只打印到标准输出并提醒私钥只能进密钥库/CI secret |
| `sign <registry.json> [--out <path>] [--key-id <id>]` | 读取索引文件，按与 Rust 校验器一致的规范化字节签名，写入带 `signature` 的索引（默认原地覆盖，`--out` 可另存） |

```bash
node cli/bin/flickdash-plugin.mjs create my-plugin --template list --id my-plugin
node cli/bin/flickdash-plugin.mjs build my-plugin
node cli/bin/flickdash-plugin.mjs validate my-plugin
node cli/bin/flickdash-plugin.mjs test my-plugin
node cli/bin/flickdash-plugin.mjs package my-plugin --release-dir release
node cli/bin/flickdash-plugin.mjs dev my-plugin --once
node cli/bin/flickdash-plugin.mjs keygen
FLICKDASH_REGISTRY_PRIVATE_KEY=... node cli/bin/flickdash-plugin.mjs sign dist/registry.json --key-id flickdash-store-2026
```

## 编译合约

- 每个命令单独入口，输出 CommonJS；`react`、`react/jsx-runtime`、`react/jsx-dev-runtime`、`react-dom`、`@flickdash/api` 始终列为 external，不打入插件产物。
- 产物目录只含 `package.json` 与各命令 `<name>.js`。ZIP 条目按名称做字节序排序、固定时间戳与压缩参数，因此相同源码重复打包得到相同 sha256。
- 禁止导入 `@raycast/api`、`@raycast/utils`、Tauri API、Node 内置模块（`fs`、`child_process`、`net`、`http(s)`、`process`、`vm` 等）；`validate` 对源码和编译产物都扫描。
- 源码清单到产物清单的转换规则在 `cli/lib/manifest.mjs`：`id` 复制为 `name`，保留 `title/description/author/version/license/platforms/categories/sdk/permissions/network/preferences`，命令 `entry` 改为 `<command.name>.js`，`private` 固定为 `true`。列表必须显式声明 `permissions` 与 `network`（无权限时写 `[]`）。

## 开发模式隔离

`dev` 输出到 `<project>/.flickdash/dev/<id>`，并给出隔离数据目录 `<project>/.flickdash/data`，不会写入正式插件目录或用户数据。启动 Flickdash 时使用：

```bash
FLICKDASH_PLUGIN_DIR="<project>/.flickdash/dev" \
FLICKDASH_DATA_DIR="<project>/.flickdash/data" \
npm run app:dev
```

`--launch` 必须同时提供 `--app-dir <Flickdash 仓库>`（或设置 `FLICKDASH_APP_DIR`），CLI 不会把插件目录误当成主程序目录。开发目录中的插件属于受信本地开发构建：仍需显式清单声明，但不写入已安装插件的授权表。

## 商店索引签名

`sign` 的签名载荷与 Rust `flickdash_core::store_registry::canonical_registry_payload` 一致：去掉顶层 `signature` 后，对象键按 UTF-8 字节序递归排序、紧凑 JSON 序列化（数字只接受安全整数，与 `serde_json::Value` 输出一致）。`cli/lib/sign.mjs` 提供 `generateRegistryKeyPair`、`signRegistry`、`registrySigningPayload`。

- 私钥只从环境变量 `FLICKDASH_REGISTRY_PRIVATE_KEY` 读取（base64 32 字节 Ed25519 种子），不会被写入任何文件或日志；`keyId` 取 `--key-id` 或 `FLICKDASH_REGISTRY_KEY_ID`。
- 公钥通过 `FLICKDASH_REGISTRY_PUBLIC_KEY`（base64 32 字节）在发布构建时编译进客户端（`option_env!`），也可在运行期用同名环境变量覆盖。
- 互通回归：`cli_signs_registry_and_rust_verifies_the_same_canonical_payload`（Node 签 → Rust `verify_registry_signature` 通过，篡改与错误公钥被拒）。

## 自动化测试

`cli/test/cli.test.mjs` 覆盖：三模板 `create → build → validate → test`、非法清单/导入/敏感文件拒绝、产物清单漂移检测、`package` 确定性与 registry 元数据、`dev` 隔离与源码变更重建、`--launch` 缺少 app-dir 拒绝，以及 CLI 二进制端到端。运行：

```bash
npm run test:cli
```

真实 macOS/Windows 上的开发热重载与 Flickdash UI 加载仍为待验项；自动化测试只使用临时目录和合成插件。
