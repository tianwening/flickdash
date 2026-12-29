# Flickdash 扩展平台与交付顺序

产品目标是迁移使用习惯，独立定义插件接口。Raycast 兼容模块只维护既有回归、安全与数据迁移。禁止为新插件增加兼容特例。已有本地插件安装入口单独管理，迁移页不得加载、下载或执行任何插件。变更本文件、[SDK](SDK.md) 和商店贡献规范时核对版本与实际测试。

## 先后顺序与验收条件

| 优先级 | 交付 | 通过条件 |
| --- | --- | --- |
| P0.1 | [数据迁移](RAYCAST_IMPORT.md) | 设置和首次引导均先预览八类数据。快捷键、剪贴板历史默认不选。便签写入本地，布局存为工作区。只写确认的类别，重复不增量。合成回归、两端真实导出与系统注册分开验收 |
| P0.2 ✅(本地) | [原生 SDK 预览](SDK.md) | 类型、运行时、Rust 能力校验与测试同步；`List/Grid/Detail/Form/ActionPanel/Action`、Clipboard/Storage/Selection/Preferences/Navigation/Toast/Confirm/Open、Network/Secrets/OAuth 已有契约与正反测试；见 [SDK_API_MATRIX.md](SDK_API_MATRIX.md) |
| P1.1 ✅(模拟) | 开发者工具、翻译、GitHub 三个自研样本 | `official-plugins/` 下三个原生插件完成 CLI 创建/构建/验证/测试/打包；翻译与 GitHub 使用模拟宿主/模拟 API 验证，真实服务与系统凭证待验 |
| P1.2 ◐(索引已发布) | 作者工具与商店 | 见 [PLUGIN_CLI.md](PLUGIN_CLI.md) 与 [STORE_RELEASE.md](STORE_RELEASE.md)：三模板、源码→产物清单、确定性归档、隔离开发目录、权限差异确认、签名校验、更新失败回滚已完成本地验证；扩展仓库 `main = 4013a83` 已发布签名索引与原生合约 `hello-flickdash`，内置自包含签名器、轮换演练、审核/发布/回滚流程与手动签名发布工作流，客户端内置生产公钥；双端隐藏自检与 `live_signed_registry` 单测已跑通真实签名索引→下载→安装→运行 `Say Hello`→卸载（2026-12-29），商店实窗 UI 点击、真实密钥替换与 GitHub secret 配置后的签名发布实跑仍待验 |
| P1.3 | 可选迁移 | 验证独立搜索模板和更多布局格式。按插件和命令稳定 ID 维护人工审核的替代表，安装后再次确认绑定。禁止按相似名称安装 |
| P2 | 外部开发者与官网 | 双端隔离及隐私验收后逐步放开第三方安装。网站文档可提前准备，发布独立排期 |

## 维护边界

- 内置搜索、剪贴板、片段、窗口管理、设置和商店。可选的第三方服务及垂直工具走同一套公开 SDK。移植先写功能用例、独立实现，复用源码和素材前在 THIRD_PARTY.md 登记具体版本与许可。
- 客户端主仓库维护类型、运行时、协议、Rust 能力校验及交互规范。扩展仓库维护源码、作者说明、制品清单、审核与索引。SDK 主版本、商店索引 schemaVersion 和插件版本互相独立。
- 当前运行器可加载 Node 模块，审核和类型检查不能提供沙箱。仅运行受信源码。宿主对每条消息检查会话、参数、权限表及目标，过期事件作废；默认不启动 Node，插件脚本不得进入主 WebView，派生运行时前清空继承环境变量。macOS 默认使用 Seatbelt + Node 20+ 权限模型（读取限运行时/Node/插件根目录，拒绝写入与网络，权限模型同时拒绝子进程与 Worker）；Windows 已接入 AppContainer + Job Object 强制容器（无 `internetClient` 能力、插件/运行时/Node 目录最小只读 ACL、受控句柄继承、挂起态绑入 Job 后恢复，失败即拒绝启动；见 `windows_sandbox.rs`）并叠加 Node 20+ 权限模型。Windows 真机行为尚未验收，因此开放第三方安装前仍只允许受信插件。详见 [PLUGIN_SECURITY.md](PLUGIN_SECURITY.md)。
- 开放安装的门槛包括双端验证文件、网络、子进程、环境变量和跨插件数据隔离，拒绝未授权访问、可撤销授权（撤销即停会话）、超时取消与崩溃回收。凭证只进系统凭证库，日志不含内容。
- 商店 v1 构建输出 dist/registry.json，客户端默认 URL 已对齐 `main/dist/registry.json`（`main/registry.json` 仅作 404 回退）；扩展仓库已将 `dist/registry.json`（Ed25519 签名）与 `dist/archives/` 提交到 `main` 并由 CI `verify-dist` 校验签名与哈希。CLI `keygen`/`sign`、扩展仓库自包含 `scripts/sign-registry.mjs` 与 Rust 校验逐字节互通；客户端内置生产公钥（`store_cmd.rs` `PRODUCTION_REGISTRY_PUBLIC_KEY`），私钥只存维护者 Keychain（`FLICKDASH_ALLOW_UNSIGNED_REGISTRY` 为显式本地豁免，仅限非 release 构建）。`scripts/rotation-drill.mjs` 已完成纯内存轮换演练；`.github/workflows/publish-registry.yml` 已就绪，但需配置 GitHub secret 后才能实际签名发布。CLI 归档与 Rust 解析/校验/安装、v1→v2 更新权限保留与篡改/截断回滚已通过本地互操作测试；双端真机安装与真实密钥替换仍待验。
- 安装路径 2026-12-28 起绑定已验签条目：客户端把索引条目（ID / 版本 / sha256）与索引 JSON 一并交给 Rust，Rust 重新验签、解包后逐项核对包内清单（版本、SDK、权限、域名、平台、命令入口与模式），并复核整包指纹。Windows 额外只允许商店验签安装并复核指纹，本地目录安装被拒绝；这属于受信门禁，不改变「AppContainer + Job 真机验收前只运行受信插件」的结论。

## 官网 TODO（尚未建站）

- [ ] 在 /developers 建立中英文**快速开始**（Node/CLI 安装与三种模板）与**插件开发教程**（视图、动作、无界面命令、生命周期）。
- [ ] **SDK API Reference**：从版本化 `sdk/api/index.d.ts` 生成，逐项标注权限、错误码、取消/超时、最低 SDK 版本与跨平台支持矩阵，并附可运行示例。
- [ ] **UI 组件参考**：`List/Grid/Detail/Form/ActionPanel/Action` 的属性、事件、键盘/筛选/主题行为与组件预览，使用同一组 SDK 夹具持续编译。
- [ ] **权限说明**：逐项权限、域名白名单、Secrets/OAuth 凭证边界、升级新增权限确认与撤销行为、macOS/Windows 隔离差异。
- [ ] **示例项目**：Developer Tools、Translate、GitHub 的项目说明、模拟数据测试指南与真实服务/系统权限待验提示。
- [ ] **发布审核流程**：源码提交、依赖与许可证清单、可复现构建、归档摘要、签名、下架与风险版本处理。
- [ ] **版本兼容和升级指南**：SDK 预览/稳定语义化版本、弃用周期、清单 schema 兼容、迁移步骤与变更日志。
- [ ] 正式发布前验证 npm 包名所有权（`@flickdash/cli`、`@flickdash/api`）与安装命令；预览期不提供虚构的下载入口。
