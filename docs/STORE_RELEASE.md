# 扩展商店协议与本地发布流程

客户端扩展仓库协议由 `src-tauri/crates/core/src/store_registry.rs`、`src-tauri/src/store_cmd.rs`、`src-tauri/crates/core/src/registry.rs` 与 `ExtensionStoreView.tsx` / `ExtensionDetailPage.tsx` 共同实现。当前仅做本地合成索引与归档验证；**不发布真实插件、不生成或提交生产签名密钥**。

## 清单互操作

CLI `package` 产出：

- `release/<id>-<version>.zip`：根目录含 `package.json` 与各命令编译入口 `<name>.js`。
- `release/<id>-<version>.json`：`{ schemaVersion: 1, extension: <registry entry>, archiveFile, sdk, build }`。
- registry entry 字段与 Rust `StoreExtension` 对齐：`id, name, version, description, author, platforms, categories, license, sdk, permissions, network, archiveUrl, sha256, sizeBytes, commands[]`；可选 `yanked: true` 从搜索结果中隐藏。

源码清单 → 产物清单规则见 [PLUGIN_CLI.md](PLUGIN_CLI.md)。Rust 校验 `sdk == "@flickdash/api"`、权限/域名合法、sha256 为 64 位小写十六进制、归档大小不超过 16 MiB、归档 URL 只允许 `DEFAULT_ALLOWED_HOSTS`（`raw.githubusercontent.com`、`github.com`、`objects.githubusercontent.com`，且必须 HTTPS）。

## 索引路径与签名

- **统一后的路径**：商店仓库 `scripts/build-registry.mjs` 输出 `dist/registry.json` 与 `dist/archives/*.zip`，客户端 `DEFAULT_REGISTRY_URL` 现与之对齐：`https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json`。`LEGACY_REGISTRY_URL`（`main/registry.json`）仅在默认 URL 返回 404 时作为兼容回退；用户自定义 URL 不会回退到其他路径。
- 2026-12-28 核对远端 `tianwening/flickdash-extensions` 的 `main`：`main/registry.json` 与 `main/dist/registry.json` 均为 HTTP 404；仓库 `.gitignore` 忽略 `/dist/`，CI 仅上传 `flickdash-registry` artifact 而不提交或部署索引，因此客户端会显示“商店索引尚未发布（404）”。**该缺口只能在有写权限的商店仓库任务中修复**（提交/部署 `dist/`，或改用 GitHub Pages/Releases 并保持路径与客户端默认一致），本仓库不能代改。
- 本地 `extensions/hello-flickdash` 仍是旧合约：包名为 `Hello Flickdash`（含空格）、入口声明为 `dist/hello.js` 且归档内只有 `dist/hello.js`；原生宿主安装要求根目录 `package.json` 的 `name` 等于插件 id、入口为根目录 `<command>.js`。启用真实商店前需重建该示例或移除。

### Ed25519 签名（已实现本地流程，生产密钥待生成）

- 签名格式：`signature: { algorithm: "ed25519", keyId, value }`，`value` 为 64 字节签名的 base64。
- 签名载荷（`canonical_registry_payload`）：去掉顶层 `signature` 后，对象键按 UTF-8 字节序递归排序，紧凑 JSON 序列化（`serde_json::Value` 的默认 BTreeMap 输出）。`cli/lib/sign.mjs` 的 `canonicalJsonText` 与之一致：键按 `Buffer.compare`（UTF-8 字节序）排序，数字只接受安全整数，与 `JSON.stringify` 的转义规则一致（注册表 schema 键均为 ASCII）。互通测试 `cli_signs_registry_and_rust_verifies_the_same_canonical_payload` 用 Node 签、Rust 验证明字节一致。
- 签名工具：`node cli/bin/flickdash-plugin.mjs sign <registry.json> [--out <path>] [--key-id <id>]`，私钥只从 `FLICKDASH_REGISTRY_PRIVATE_KEY`（base64 32 字节种子）读取，`keyId` 取 `--key-id` 或 `FLICKDASH_REGISTRY_KEY_ID`。不会把私钥写入任何文件或日志。`keygen` 生成一对密钥并提醒私钥只进密钥库 / CI secret，禁止入库。
- 客户端信任公钥：发布构建时用 `FLICKDASH_REGISTRY_PUBLIC_KEY=<base64 32 字节>` 编译进二进制（`option_env!`）；运行期同名环境变量可覆盖（仅接受 32 字节公钥）。
- 强制策略（`flickdash_core::store_registry::signature_required`，优先级从高到低）：
  1. `FLICKDASH_ALLOW_UNSIGNED_REGISTRY` 为真值（`1/true/yes/on`）→ 不强制（本地夹具/开发构建的显式逃生开关）。
  2. `FLICKDASH_REQUIRE_REGISTRY_SIGNATURE` 为真值、或编译进了公钥、或 release 构建（`!debug_assertions`）→ 强制签名。
  3. 否则（debug 且未绑定公钥）→ 允许未签名。
- 错误码：未签名但要求签名 → `error.store.signature_required`；带签名但无可信公钥 → `error.store.signature_unverified`；签名/算法/keyId 不合法 → `error.store.signature_invalid`。
- 发布流程（待用户在有密钥库与扩展仓库写权限的环境执行）：`keygen` 一次 → 私钥进 CI secret / 密钥库、公钥写入发布构建环境变量 → 构建 registry → `sign` → 提交/部署签名后的 `dist/registry.json` 与 `dist/archives/` → 用真实 release 包验收。**当前尚未生成生产密钥，也未发布签名索引；因此 release 构建会拒绝当前未签名的远端索引（符合门禁）。**

## 安装、更新、回滚与权限

1. `store_fetch_registry` 仅允许 HTTPS；`store_search_extensions` 校验签名（若要求）并解析索引。
2. `store_install_remote` 下载归档 → 校验 `sha256` 与 `sizeBytes` → 写入 `plugin-staging` → `Registry::install_or_update`。
3. 新装：目录原子重命名、写插件表、初始化权限表（安装确认后授予声明权限）。
4. 更新：旧包先移入 `plugin-archive`，切换新包，更新版本，再同步权限；任一步失败回滚目录与版本，保留旧版本与既有授权/撤销状态，新增权限默认未授权。
5. 搜索结果附带已安装版本（`installedVersion`）及 `installedPermissions` / `installedNetwork`；安装/更新确认框展示完整权限与新增权限 + 新增域名。用户确认更新后，前端仅对本次新增权限调用 `pluginSetPermission` 授予；旧权限若已撤销保持撤销。
6. 撤销权限：`pluginSetPermission` 立即写入数据库并停止该插件活动会话。
7. 兼容检查：要求 `sdk == "@flickdash/api"`；semver 更高版本才提示 `update_available`；`yanked` 或缺失/无效条目不会进入搜索。
8. 卸载：归档插件目录与存储并清理权限和凭证；卸载前经确认框，执行前重验当前行仍为已安装。

## 本地验证

- `cargo test -p flickdash-core --offline registry:: -- --test-threads=1`：升级、授权保留、失败回滚、归档路径安全。
- `cargo test -p flickdash-core --offline --test store_interop -- --test-threads=1`：CLI 生成插件 → package 归档 → Rust registry 解析 → sha256 校验/篡改拒绝 → 归档安装；CLI v1→v2 更新（已撤销权限保持撤销、新增权限未授权）→ 截断归档更新失败旧版本与权限保持 → 卸载清理；Node 签名的索引由 Rust 校验通过，篡改/错公钥/缺公钥被拒。
- `cargo test -p flickdash-core --offline store_registry:: -- --test-threads=1`：签名策略矩阵（显式豁免、强开、编译期公钥、release 构建）与默认索引 URL。
- `cargo test -p flickdash --offline --lib store_cmd:: -- --test-threads=1`：默认索引候选顺序与回退、未签名索引按策略接受/拒绝。
- `npm run test:cli` 与 `npm run check:all`：清单转换、确定性归档、keygen/sign 规范化与签名验证、前端权限摘要/更新差异。

## 待验与发布前门禁

- 远端发布：需要在有写权限的 `flickdash-extensions` 任务中提交/部署 `dist/registry.json` 与归档（或改为 Pages/Releases 并同步默认 URL）、重建符合原生合约的 `hello-flickdash` 示例；这是客户端拿到非 404 索引的前提。
- 生产密钥：生成并托管 Ed25519 密钥（不得提交），把公钥写进发布构建；在真实 release 包上验证签名索引通过、未签名/篡改被拒。
- macOS/Windows 真机下载、安装、更新、失败回滚、卸载与系统凭证清理。
- 真实登记扩展的审核流程；在双端隔离验证完成前仅允许受信插件进入索引。
