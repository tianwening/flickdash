# 插件开发指南

本指南面向 Flickdash 原生插件（`@flickdash/api`，TypeScript / TSX）。Raycast 插件只用于数据迁移；不要基于 `@raycast/api` 新写功能，也不要调用宿主私有接口。

## 开始

1. 阅读 [SDK 能力矩阵](SDK_API_MATRIX.md) 与 [插件安全模型](PLUGIN_SECURITY.md)。
2. 用 CLI 创建模板（无界面 / 列表 / 表单）：

   ```bash
   node cli/bin/flickdash-plugin.mjs create my-plugin --template list --id my-plugin
   ```

3. 在 `src/commands/` 编写命令（`.ts` 或 `.tsx`），默认导出 `view` 组件或 `no-view` 异步函数。页面只能用 `List`、`Grid`、`Detail`、`Form`、`ActionPanel`、`Action` 声明，不写 HTML/CSS/DOM/Tauri。
4. 在 `package.json` 显式声明：
   - `sdk: "@flickdash/api"`
   - `permissions: [...]`（无权限写 `[]`）
   - `network: [...]`（仅声明实际请求的域名，支持 `*.example.com`）
   - `commands[].entry`（指向源码入口；编译后由 CLI 转为 `<name>.js`）
5. 使用 `Secrets` 保存 API key/令牌；永远不要写入 `Storage`、日志、偏好或前端持久化。错误提示只使用稳定错误码和翻译后的文案，不回显用户输入。

运行环境建议 Node 20+：宿主会为 Node 20+ 附加权限模型参数（读取限运行时与插件目录，拒绝写入/子进程/Worker/原生 addon；macOS 另有 Seatbelt；Windows 另有 AppContainer + Job Object 文件/网络边界与进程树/内存边界）。Windows AppContainer 真机行为尚未验收；插件仍须按最小权限声明，第三方安装尚未开放。

## 构建、验证与测试

```bash
node cli/bin/flickdash-plugin.mjs build my-plugin
node cli/bin/flickdash-plugin.mjs validate my-plugin
node cli/bin/flickdash-plugin.mjs test my-plugin
node cli/bin/flickdash-plugin.mjs package my-plugin --release-dir release
```

编译输出为每个命令独立的 CommonJS 文件，`react`、`react/jsx-runtime`、`@flickdash/api` 保持 external，不进入 bundle。详见 [PLUGIN_CLI.md](PLUGIN_CLI.md)。

## 开发模式加载

```bash
node cli/bin/flickdash-plugin.mjs dev my-plugin \
  --launch --app-dir /path/to/flickdash
```

或直接设置：

```bash
FLICKDASH_PLUGIN_DIR="<my-plugin>/.flickdash/dev" \
FLICKDASH_DATA_DIR="<my-plugin>/.flickdash/data" \
npm run app:dev
```

开发目录与正式安装目录隔离；源码改动触发重建，`dev.json` 记录 revision 与上次错误。开发插件是受信本地构建，仍需显式清单声明。

## 官方示例与运行方式

- **Developer Tools**（`official-plugins/developer-tools`）：本地 JSON/Base64/URL/时间戳/UUID 工具，零网络、仅 `clipboard.write`；适合查看 Form/Detail/Action 与双语、测试结构。
- **Translate**（`official-plugins/translate`）：表单与选区翻译、DeepL 固定域名、`Secrets`、`Network.fetch`、取消/加载/失败态；适合查看网络与凭证模式。
- **GitHub**（`official-plugins/github`）：PKCE OAuth、仓库搜索、Issues/PR 分页、打开浏览器与退出授权；适合查看分页与 OAuth 流程。

三个示例都可独立运行：

```bash
for dir in official-plugins/developer-tools official-plugins/translate official-plugins/github; do
  node cli/bin/flickdash-plugin.mjs build "$dir"
  node cli/bin/flickdash-plugin.mjs validate "$dir"
  node cli/bin/flickdash-plugin.mjs test "$dir"
done
```

自动化测试全部使用合成输入与模拟宿主/模拟 API；真实 DeepL、GitHub OAuth/API、系统钥匙串与真实 Flickdash Dev 窗体加载均为待验。

## 键盘、主题与 i18n

- 键盘导航、搜索、筛选、动作面板、滚动、底栏与深浅色主题由宿主统一渲染；插件不自行注入样式或监听全局快捷键。
- 插件文案放在 `src/locales/<lang>.json`（中英键集合一致），通过自己的 `t()`/`environment.locale` 取词；宿主错误码/动作码用稳定键，由宿主词典翻译。
- 不要假设英文或中文是唯一语言；未识别的 locale 回退英文。

## 发布检查清单

- [ ] `permissions` / `network` 最小化且与实现一致
- [ ] 无 Storage 存凭证、无日志记录输入、无直接 `fetch`/Node 内置/Tauri/Raycast 导入
- [ ] 有取消/超时/错误状态，且错误文案不回显用户内容
- [ ] 中英文词典键一致，无障碍标签由宿主组件提供
- [ ] `validate`、`test`、`package` 全部通过
- [ ] 记录真实平台/服务/系统权限未验证项
