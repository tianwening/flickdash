# 扩展商店协议与本地发布流程

客户端扩展仓库协议由 `src-tauri/crates/core/src/store_registry.rs`、`src-tauri/src/store_cmd.rs`、`src-tauri/crates/core/src/registry.rs` 与 `ExtensionStoreView.tsx` / `ExtensionDetailPage.tsx` 共同实现。2026-12-28 起 `tianwening/flickdash-extensions` 的 `main` 已发布签名索引与 `hello-flickdash` 示例归档；**生产私钥只存维护者本机 Keychain / CI secret，不入库**。

## 清单互操作

CLI `package` 产出：

- `release/<id>-<version>.zip`：根目录含 `package.json` 与各命令编译入口 `<name>.js`。
- `release/<id>-<version>.json`：`{ schemaVersion: 1, extension: <registry entry>, archiveFile, sdk, build }`。
- registry entry 字段与 Rust `StoreExtension` 对齐：`id, name, version, description, author, platforms, categories, license, sdk, permissions, network, archiveUrl, sha256, sizeBytes, commands[]`；可选 `yanked: true` 从搜索结果中隐藏。

源码清单 → 产物清单规则见 [PLUGIN_CLI.md](PLUGIN_CLI.md)。Rust 校验 `sdk == "@flickdash/api"`、权限/域名合法、sha256 为 64 位小写十六进制、归档大小不超过 16 MiB、归档 URL 只允许 `DEFAULT_ALLOWED_HOSTS`（`raw.githubusercontent.com`、`github.com`、`objects.githubusercontent.com`，且必须 HTTPS）。

## 索引路径与签名

- **统一后的路径**：商店仓库 `scripts/build-registry.mjs` 输出 `dist/registry.json` 与 `dist/archives/*.zip`，客户端 `DEFAULT_REGISTRY_URL` 现与之对齐：`https://raw.githubusercontent.com/tianwening/flickdash-extensions/main/dist/registry.json`。`LEGACY_REGISTRY_URL`（`main/registry.json`）仅在默认 URL 返回 404 时作为兼容回退；用户自定义 URL 不会回退到其他路径。
- **已发布（2026-12-28，扩展仓库 `main` = `0533d8e`）**：`dist/registry.json`（带 Ed25519 签名）与 `dist/archives/hello-flickdash-0.1.0.zip` 已提交，`curl` 核对 raw URL 返回 200 且与提交逐字节一致；扩展仓库 CI（新增 `node scripts/verify-dist.mjs`）验证归档与源码重建一致、哈希一致、签名有效并通过。索引的 `archiveUrl` 指向 `main/dist/archives/hello-flickdash-0.1.0.zip`。
- `hello-flickdash` 已重建为原生 SDK 合约：`name = id = hello-flickdash`、`title` 为显示名、`sdk = "@flickdash/api"`、`permissions`/`network` 显式数组、入口 `hello.js` 在包根；源码与测试位于扩展仓库 `sources/hello-flickdash/`（用桌面仓库 CLI 编译后拷入 `extensions/hello-flickdash/`），`extensions/hello-flickdash/` 只含 `package.json` 与 `hello.js`。扩展仓库校验器现在强制原生合约（`name == id`、`sdk`、权限/域名、根目录 `<command>.js` 入口）。

### Ed25519 签名（生产密钥已生成、索引已签名发布）

- 签名格式：`signature: { algorithm: "ed25519", keyId, value }`，`value` 为 64 字节签名的 base64。
- 签名载荷（`canonical_registry_payload`）：去掉顶层 `signature` 后，对象键按 UTF-8 字节序递归排序，紧凑 JSON 序列化（`serde_json::Value` 的默认 BTreeMap 输出）。`cli/lib/sign.mjs` 的 `canonicalJsonText` 与之一致：键按 `Buffer.compare`（UTF-8 字节序）排序，数字只接受安全整数，与 `JSON.stringify` 的转义规则一致（注册表 schema 键均为 ASCII）。互通测试 `cli_signs_registry_and_rust_verifies_the_same_canonical_payload` 用 Node 签、Rust 验证明字节一致。
- 签名工具：`node cli/bin/flickdash-plugin.mjs sign <registry.json> [--out <path>] [--key-id <id>]`，私钥只从 `FLICKDASH_REGISTRY_PRIVATE_KEY`（base64 32 字节种子）读取，`keyId` 取 `--key-id` 或 `FLICKDASH_REGISTRY_KEY_ID`。不会把私钥写入任何文件或日志。`keygen` 生成一对密钥并提醒私钥只进密钥库 / CI secret，禁止入库。
- 扩展仓库自包含签名（2026-12-28，`main = 90b5749`）：`node scripts/sign-registry.mjs` 读取同一环境变量，默认原地签 `dist/registry.json`，可用 `--in` / `--out` / `--key-id`；不依赖相邻桌面仓库，签完立即用派生公钥复验。`node scripts/rotation-drill.mjs` 用一次性密钥做纯内存轮换演练，不落盘。
- 客户端信任公钥：`src-tauri/src/store_cmd.rs` 的 `PRODUCTION_REGISTRY_PUBLIC_KEY` 内置生产公钥（Ed25519，base64 32 字节；公钥不是机密；SHA-256 指纹 `478817b868cb4c8423bce30f9125c44d974b601edb5a1e2adca19d775bd0b029`，与扩展仓库 `registry-public-key.txt` 相同）；`FLICKDASH_REGISTRY_PUBLIC_KEY` 仍可经 `option_env!` 编译期覆盖或运行期同名环境变量覆盖（仅接受 32 字节公钥）。
- 生产密钥托管：`keyId` = `flickdash-store-2026`；私钥种子（base64 32 字节）只存本机 macOS Keychain（login keychain，service `flickdash-registry-signing`，account `flickdash-store-2026`），从未写入仓库或日志。需要 CI 自动签名时，用 `security find-generic-password -a ... -s flickdash-registry-signing -w` 取出后放入 CI secret；导出与轮换前需同步更新 `PRODUCTION_REGISTRY_PUBLIC_KEY` 与扩展仓库 `registry-public-key.txt`。
- 强制策略（`flickdash_core::store_registry::signature_required`，优先级从高到低）：
  1. `FLICKDASH_ALLOW_UNSIGNED_REGISTRY` 为真值（`1/true/yes/on`）**且不是 release 构建** → 不强制（本地夹具/开发构建的显式逃生开关；release 构建无法关闭强制签名）。
  2. `FLICKDASH_REQUIRE_REGISTRY_SIGNATURE` 为真值、有可信公钥（内置生产公钥默认存在）、或 release 构建（`!debug_assertions`）→ 强制签名。
  3. 否则（debug 且未绑定公钥，仅在移除了内置公钥的自定义构建里可能出现）→ 允许未签名。
- 错误码：未签名但要求签名 → `error.store.signature_required`；带签名但无可信公钥 → `error.store.signature_unverified`；签名/算法/keyId 不合法 → `error.store.signature_invalid`。
- 已执行的发布流程：`keygen` 生成密钥（私钥进 Keychain）→ 扩展仓库构建并提交原生 `hello-flickdash` 与 `dist/` → 用 Keychain 私钥 `sign dist/registry.json --key-id flickdash-store-2026` → `node scripts/verify-dist.mjs` → 推送扩展仓库 `main` → raw URL 核对 200 且字节一致；`gh run list` 确认扩展仓库 CI 成功（含 `verify-dist` 签名校验）。重新发布时按扩展仓库 README 的命令重复构建、签名、`verify-dist`、提交推送。
- CI 自动签名（准备完成、secret 待配置）：扩展仓库 `.github/workflows/publish-registry.yml` 支持手动 `workflow_dispatch`，接收 `key_id`，使用仓库 secret `FLICKDASH_REGISTRY_PRIVATE_KEY` 签名；随后 `verify-dist`，只在 `dist/` 有变化时提交并推送 `main`。2026-12-28 已用当前 Keychain 私钥在临时文件上验证重签字节一致，但 GitHub secret 尚未配置，因此远端签名发布未实际运行。

## 安装、更新、回滚与权限

1. `store_fetch_registry` 仅允许 HTTPS；`store_search_extensions` 校验签名（若要求）并解析索引。
2. `store_install_remote` 下载归档 → 校验 `sha256` 与 `sizeBytes` → 写入 `plugin-staging` → `Registry::stage_verified` → `Registry::commit_verified`。
2a. **安装与索引条目绑定（2026-12-28）**：安装请求必须携带已验签索引条目（`id` / `version` / `sha256` 与整份索引 JSON），Rust 重新验签并据此确定安装对象，调用方不能再指定安装目录或条目。解包后逐项核对包内清单与索引条目：ID、版本、SDK、权限、域名、平台（忽略大小写与顺序）、命令名/标题/模式/入口，任一不符返回 `error.store.package_mismatch`。提交前复核整包指纹，提交后指纹不一致同样拒绝。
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
- `cargo test -p flickdash-core --offline --test store_interop -- --test-threads=1`（2026-12-28 更新）：CLI 归档经 `stage_verified` + `commit_verified` 安装；用 v1 条目安装 v2 归档被拒；清单任一字段（权限、域名、平台、命令入口）与索引不符时拒绝安装；解包后被改动的包在提交前指纹复核失败，数据库不留安装记录。
- `npm run test:cli` 与 `npm run check:all`：清单转换、确定性归档、keygen/sign 规范化与签名验证、前端权限摘要/更新差异。

### 真实链路自动验证（2026-12-29）

- `cargo test --manifest-path src-tauri/Cargo.toml -p flickdash --lib store_cmd::tests::live_signed_registry --offline -- --ignored --nocapture --test-threads=1`：从默认 URL 拉取已发布签名索引（内置生产公钥验签）→ 解析 → 下载 `hello-flickdash-0.1.0.zip` → 校验 sha256/size → 截断归档被拒、篡改索引 `error.store.signature_invalid`、去签名索引 `error.store.signature_required` → 临时数据目录安装（`stage_verified` + `commit_verified`）→ 读取权限/域名元数据 → `uninstall` 清空目录与记录。debug 与 `--release` profile 在 macOS / Windows 均通过。
- 隐藏自检 `FLICKDASH_SELFTEST_STORE=1`（连同 `FLICKDASH_SELFTEST=1` 与隔离的 `FLICKDASH_DATA_DIR` / `FLICKDASH_PLUGIN_DIR` / `HOME` / `USERPROFILE`）：在真实客户端调用 `fetch_registry` / `search_extensions` / `install_archive`，启用后重建索引，以 no-view 会话运行 `plugin:hello-flickdash/hello`，等待 `System.showHud`（`Hello from Flickdash Store!`）与 `Finished`，再卸载并确认命令与目录消失；双端输出 `signed store live chain verified: hello-flickdash 0.1.0`。
- 网络请求遵循 `ALL_PROXY` / `HTTPS_PROXY` / `HTTP_PROXY` 环境变量（`ureq` 的 `proxy-from-env` 特性；不处理 `NO_PROXY`，不读取系统代理设置）。Windows 侧 `HTTPS_PROXY` 指向本机代理时商店链路可用。
- Windows 在 AppContainer 中运行商店安装的扩展需要显式容器只读 ACE：插件从 `plugin-staging` rename 进 `plugins/` 不会继承父目录 ACE，`plugin::refresh_locked` 在启用时调用 `windows_sandbox::grant_plugin_read_access` 逐项授予。

## 待验与发布前门禁

- 实窗 UI（需用户在场）：macOS Tauri Dev / release 包打开商店点击安装/更新/卸载 → 权限确认弹框 → 运行 `Say Hello`；未签名/篡改索引在界面上的 `error.store.signature_*` 文案；`FLICKDASH_ALLOW_UNSIGNED_REGISTRY=1` 的实机豁免。
- 更新失败（断网 / 截断归档 / 摘要不符）后旧版本与已撤销权限保持：`store_interop` 3/3 双端通过（本地夹具），商店 UI 的完整回滚展示待实窗。
- 带凭证扩展的系统凭证清理（`hello-flickdash` 未声明凭证，自动化只验证了目录、索引与记录清理）。
- 真实生产密钥轮换（更新 `store_cmd.rs` 与扩展仓库 `registry-public-key.txt` 后重新签名）；纯内存轮换演练脚本已完成并通过。CI 自动签名工作流已准备，仍需用户确认后才能把私钥写入 GitHub Actions secret 并实跑。
- 真实扩展提交的审核案例；审核与发布流程文档已落在扩展仓库 `docs/REVIEW.md`（`main = 4013a83`），但在双端隔离验证完成前仍仅允许受信插件进入索引。
