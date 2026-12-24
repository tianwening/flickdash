# Flickdash UI 重设计执行提示词（可直接交给 AI 编码代理）

> 使用说明：复制下方代码块中的完整提示词，粘贴给负责编码实现的 AI 代理即可。默认按“主面板先落地 → 子视图分栏预览 → 设置页重构”分阶段推进；如只想先做主面板，在末尾注明“本次仅执行阶段 1 和阶段 2”即可。

```markdown
你现在负责对 `/Users/jerry/Project/flickdash` 进行对标 Raycast 的 UI 与设置页信息架构重设计。

## 一、开工前必读
1. 先阅读仓库根目录 `AGENTS.md`、`docs/PLAN.md`、`docs/STATUS.md`。
2. 仔细阅读本次设计规范与可交互设计稿：
   - 设计规范：`docs/design/RAYCAST_UI_REDESIGN.md`
   - 主面板设计稿：`docs/design/mockups/flickdash-launcher-directions.html`（已拍板方向：**Classic** 紧凑单栏为底，内容子视图吸收 **Inspector** 分栏预览）
   - 设置页设计稿：`docs/design/mockups/flickdash-settings-directions.html`（推荐方向：**Sidebar** 8 分类骨架 + 顶栏 `Search First` 跨页搜索 + 扩展页 **Extension Workspace** 工作区）

## 二、必须遵守的仓库硬约束
- **仓库边界**：只在 `/Users/jerry/Project/flickdash` 写文件；禁止修改 `/Users/jerry/Project/tinycast`；不要 `git commit` 或 `git push`。
- **删除规则**：严禁 `rm -rf`、递归删除、通配符删除或删除目录。
- **筛选强约定**：剪贴板历史等视图的筛选统一走右上角 `⌘P`（Windows `Ctrl+P`）下拉菜单，**禁止**在搜索栏下方新增或恢复横向筛选标签栏。
- **国际化（i18n）**：所有新增或修改的用户可见文案（含 `aria-label`、`placeholder`、`title`）必须同步写入 `src/locales/zh-CN.json` 和 `src/locales/en-US.json`，禁止在 TSX 中硬编码中英文句子；提交前必须跑通 `npm run check:i18n`。
- **可访问性对比度**：修改 `src/styles.css` 颜色 Token 后必须跑通 `npm run check:contrast`（所有实色/毛玻璃、浅色/深色组合达到 WCAG AA 4.5:1）。
- **前后端边界**：不改动既有 Tauri IPC 协议签名；如需复核，必须跑通 `npm run check:ipc`。
- **Dev 启动方式**：不要在代理内部终端常驻运行 `npm run app:dev`。

## 三、分阶段实施要求

### 阶段 1：设计系统 Token 与主面板（Classic 方向）
- 涉及文件：`src/styles.css`、`src/components/SearchBar.tsx`、`src/components/ResultList.tsx`、`src/components/ResultRow.tsx`、`src/components/Footer.tsx`、`src/components/ActionPanel.tsx`、`src/components/ui/*`
- 要求：
  1. 重做 `src/styles.css` 深浅色 Token 与毛玻璃/实色材质层次：深色采用低饱和炭灰（`#15161A` / `#1C1E23` / `#101114`），选中态使用中性高亮 + `1px` 内描边，去除廉价高饱和蓝块；优化窗口圆角（`14px`）、双层阴影与 `kbd` 物理键帽质感。
  2. 优化 `SearchBar`（`60px–62px` 高、`19px–20px` 输入字号、发丝线分隔）。
  3. 优化 `ResultList` 与 `ResultRow`：统一 `30px` 图标容器与圆角、增加轻量分组标题（最佳匹配 / 命令 / 应用等）；未选中行右侧显示弱化类型标签，选中行右侧平滑切换为 `↵` 回车提示。
  4. 优化 `Footer`（`40px–42px` 略抬升底栏，左导航/状态，右主动作 `↵` + 分隔线 + `操作 ⌘K`）与 `ActionPanel`（右下角浮层、分组分隔线、底部搜索框）。

### 阶段 2：内容型子视图分栏预览（吸收 Inspector 方向）
- 涉及文件：`src/components/ClipboardHistory.tsx`、`src/components/FileSearch.tsx`、`src/components/SnippetsView.tsx`
- 要求：
  1. 宽屏下采用左列表（约 45%）+ 右实时预览（约 55%）的双栏结构，窄屏自动回退单栏。
  2. 剪贴板右侧展示完整内容（文本/代码/链接/颜色色块/图片缩略图/文件路径）与元信息，严格保留右上角 `⌘P` 筛选下拉，不新增横向标签栏。
  3. 保持所有键盘导航（`↑/↓`、`Enter`、`⌘K`、`⌘P`、`Esc`）与现有单测完全兼容。

### 阶段 3：设置页重做（对标 Raycast，重构不合理功能布局）
- 涉及文件：`src/components/SettingsView.tsx` 及 `src/components/settings/*`、`src/components/ExtensionStoreView.tsx`、`src/components/PluginManager.tsx`、`src/components/ImportView.tsx`
- 要求：
  1. 将原 9 个零散页面重构为 4 组 8 项清晰侧栏（核心：通用 / 命令；功能：扩展 / 剪贴板 / 文件；信任：隐私与数据；系统：进阶 / 关于），侧栏选中态改为中性高亮而非刺眼实心主色块。
  2. 右侧页面统一采用“页头标题 + 分组标题 + 统一设置行（左标题与简短说明 / 右控件对齐）”的 Raycast 风格，去掉多层嵌套厚边框卡片。
  3. 修正不合理功能交互：
     - **命令页**：合并原快捷键、别名、快捷链接的重复管理入口；全局热键支持点击直接按键录制，而非手敲字符串。
     - **剪贴板页与文件页拆分**：不再混在“隐私与文件”里；剪贴板保留期提供人性化预设下拉（24 小时 / 7 天 / 30 天 / 不限制），移除或隐藏面向开发调试的“模拟捕获”控件；移除多余的手动“保存”按钮，改为即时自动保存。
     - **通用页**：移除底部突兀挂载的 `<LocalTools />`，只保留外观、材质、语言、登录自启、匹配灵敏度。
     - **扩展页**：采用左侧扩展列表 + 右侧详情工作区（状态/版本/命令快捷键/偏好设置），顶栏提供“打开商店”与“从 Raycast 导入”入口，不再让一次性导入长期占主导航一级位置。
     - **顶栏全局搜索（`⌘F` / `Ctrl+F`）**：支持按中文/英文关键词跨页面检索具体设置项并直达。

## 四、验收标准
完成后必须全部跑通以下检查并如实汇报结果，同时更新 `docs/STATUS.md`：
1. `npm run typecheck`
2. `npm run build`
3. `npm run check:i18n`
4. `npm run check:ipc`
5. `npm run check:contrast`
6. `npm test`
7. 列出所有修改的文件路径、关键视觉与交互变化，以及需要在外部终端 Ghostty 中运行 `npm run app:dev` 真机确认的清单。
```
