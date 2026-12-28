# 扩展商店协议与本地发布流程

客户端扩展仓库协议由 `src-tauri/crates/core/src/store_registry.rs`、`src-tauri/src/store_cmd.rs`、`src-tauri/crates/core/src/registry.rs` 与 `ExtensionStoreView.tsx` / `ExtensionDetailPage.tsx` 共同实现。当前仅做本地合成索引与归档验证；**不发布真实插件、不生成或提交生产签名密钥**。

## 清单互操作

CLI `package` 产出：

- `release/<id>-<version>.zip`：根目录含 `package.json` 与各命令编译入口 `<name>.js`。
- `release/<id>-<version>.json`：`{ schemaVersion: 1, extension: <registry entry>, archiveFile, sdk, build }`。
- registry entry 字段与 Rust `StoreExtension` 对齐：`id, name, version, description, author, platforms, categories, license, sdk, permissions, network, archiveUrl, sha256, sizeBytes, commands[]`；可选 `yanked: true` 从搜索结果中隐藏。

源码清单 → 产物清单规则见 [PLUGIN_CLI.md](PLUGIN_CLI.md)。Rust 校验 `sdk == "@flickdash/api"`、权限/域名合法、sha256 为 64 位小写十六进制、归档大小不超过 16 MiB、归档 URL 只允许 `DEFAULT_ALLOWED_HOSTS`（`raw.githubusercontent.com`、`github.com`、`objects.githubusercontent.com`，且必须 HTTPS）。

## 索引路径与签名

- 商店仓库当前构建输出 `dist/registry.json`；客户端默认读取 `main/registry.json`。`store_cmd.rs` 在默认 URL 失败时回退到 `main/dist/registry.json` 候选，作为兼容处理；发布前应统一索引路径。
- 2026-12-28 核对远端 `tianwening/flickdash-extensions` 的 `main`：两个候选 URL（`main/registry.json`、`main/dist/registry.json`）均为 HTTP 404；仓库 `.gitignore` 忽略 `/dist/`，CI 仅上传 `flickdash-registry` artifact 而不提交或部署索引，因此客户端会显示“商店索引尚未发布（404）”。发布需要在有写权限的商店仓库任务中提交/部署索引与归档（或改用 GitHub Pages/Releases），再统一客户端默认 URL。
- 本地 `extensions/hello-flickdash` 仍是旧合约：包名为 `Hello Flickdash`（含空格）、入口声明为 `dist/hello.js` 且归档内只有 `dist/hello.js`；原生宿主安装要求根目录 `package.json` 的 `name` 等于插件 id、入口为根目录 `<command>.js`。启用真实商店前需重建该示例或移除。
- 可选 Ed25519 签名：`signature: { algorithm, keyId, value }`，对去掉 `signature` 字段后的紧凑 JSON 规范化字节签名。
- 环境变量：
  - `FLICKDASH_REGISTRY_PUBLIC_KEY`：base64 编码公钥（32 字节）。
  - `FLICKDASH_REQUIRE_REGISTRY_SIGNATURE=1`：强制要求签名；未签名或公钥缺失/不匹配即失败（`error.store.signature_*`）。
- 当前默认未强制签名以兼容本地合成/CI 测试；开放真实发布前必须配置生产公钥、签名流程与强制校验，并记录真实密钥验证结果。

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
- `cargo test -p flickdash-core --offline --test store_interop -- --test-threads=1`：CLI 生成插件 → package 归档 → Rust registry 解析 → sha256 校验/篡改拒绝 → 归档安装。
- `npm run test:cli` 与 `npm run check:all`：清单转换、确定性归档、前端权限摘要/更新差异。

## 待验与发布前门禁

- 真实商店仓库路径统一与 CI 生成索引；远端发布与签名密钥（不得提交到仓库）。
- macOS/Windows 真机下载、安装、更新、失败回滚、卸载与系统凭证清理。
- 真实登记扩展的审核流程；在双端隔离验证完成前仅允许受信插件进入索引。
