# Flickdash 统一交互系统（对标 Raycast）

2026-12-24 · 设计沉淀稿 · 适用于 macOS / Windows 双端 · 与 `docs/design/RAYCAST_UI_REDESIGN.md` 配套

## 1. 为什么需要这一份

目前每个页面各自为政：动作面板有多套实现、筛选下拉只有剪贴板有、键盘处理散落在多个视图里、底栏提示逐个手写。结果是同一个按键在不同页面含义不同，同一个页面里有的功能没有入口。

本文件把「**⌘K = 针对当前项的动作**」「**⌘P = 筛选**」升级为**全仓硬约束**：任何视图（主列表、应用、剪贴板、文件、文本片段、书签、窗口布局、扩展商店、插件视图、设置页）都必须通过同一套契约接入，不允许自己监听按键、自己画面板、自己写底栏。

---

## 2. 全局键位（硬约束）

| 按键（macOS / Windows） | 语义 | 说明 |
| --- | --- | --- |
| `↵` | **主动作** | 当前选中项的 primary action，由视图契约声明 |
| `↑` / `↓` | 选择 | 浮层（动作面板 / 筛选下拉）打开时归浮层 |
| `esc` | 返回上一层 | 浮层打开时先关浮层；否则回上一层视图，再按一次隐藏面板 |
| `⌘K` / `Ctrl+K` | **动作面板** | 针对「当前选中项 + 当前页面」的动作，右下角浮出 |
| `⌘P` / `Ctrl+P` | **筛选下拉** | 仅当视图声明了筛选维度时存在；搜索栏右侧唯一入口 |
| `⌘,` / `Ctrl+,` | 打开 / 关闭设置 | 全局 |
| `⌘F` / `Ctrl+F` | 设置内搜索 | 仅设置页 |

规则：

1. **视图不得自行监听 `⌘K` / `⌘P`**。按键由面板根（`src/App.tsx`）按当前视图契约统一分发。
2. **同一时刻只能开一个浮层**：动作面板与筛选下拉互斥。
3. **浮层打开时**，`↑` `↓` `↵` `esc` 归浮层，主列表不得抢键。
4. **视图专属单键**（例如剪贴板的置顶 / 删除）必须登记在契约里，并且**在动作面板中有同名、同快捷键的一条**，保证「看到的键都能按、按的键都能看到」。
5. 快捷键文案统一由平台决定（macOS 用 `⌘ ⇧ ⌥ ⌃`，Windows 用 `Ctrl` / `Shift` / `Alt`），不得在视图里硬编码。

---

## 3. 视图契约（每个页面必须实现）

```ts
// 目标形态：src/interaction/contract.ts
export interface ViewContract<Ctx> {
  /** 稳定 ID，与 useLauncher 的 mode 一一对应。 */
  id: ViewId;
  /** 页头 / 面包屑 / 动作面板标题。 */
  title: (ctx: Ctx) => string;
  /** 回车做什么。第一条同时是动作面板的第一行。 */
  primary: (ctx: Ctx) => ActionItem | null;
  /** ⌘K 面板的全部动作，按分组顺序返回。 */
  actions: (ctx: Ctx) => ActionItem[];
  /** ⌘P 筛选维度；没有筛选就返回 undefined，此时界面不出现筛选入口。 */
  filters?: (ctx: Ctx) => FilterOption[];
}
```

`ActionItem` 沿用现有形状（`src/components/ActionPanel.tsx:5`）：`id` / `title` / `icon` / `shortcut` / `section` / `destructive` / `disabled` / `onSelect`。

分组顺序固定为：

1. `primary` —— 主动作（`↵`）
2. `item` —— 针对当前选中项的动作（置顶、复制、删除、在访达中显示…）
3. `page` —— 针对当前页面 / 视图的动作（清空未置顶、重新索引、打开商店…）
4. `app` —— 启动器自身（打开设置 `⌘,`）

插件视图的 `ActionPanel` 渲染树（`src/pluginActions.ts`）是同一契约的一种数据来源：插件声明的动作排在 `item` 组，启动器内置动作排在 `page` / `app` 组。

---

## 4. 动作面板规则

- **唯一实现**：`src/components/ActionPanel.tsx`。插件视图目前自绘的 overlay 必须改为把 `pluginActions.ts` 的快照映射成 `ActionItem` 交给同一组件，不允许第二套面板。
- 位置与尺寸沿用现状：右下角浮出、宽 `300px`、圆角 `12px`、顶部当前项标题、分组分隔线、底部即时筛选输入框。
- 第一行永远是主动作；`destructive` 动作不进第一组，用警示色。
- 面板里显示的快捷键必须真实可按（全局监听或面板内监听，二选一，但必须登记）。
- 无选中项时面板仍可打开，只显示 `page` / `app` 组。

## 5. 筛选下拉规则

- **唯一入口**：搜索栏右侧 accessory（`src/components/SearchBar.tsx` 的 `accessory`），复用 `src/components/FilterDropdown.tsx`。
- **禁止**在搜索栏或标题栏下方新增横向筛选标签栏（`AGENTS.md` 强约定）。
- 只有声明了 `filters` 的视图才出现入口；没有筛选维度的页面不显示 `⌘P`，也不拦截这个键。
- 筛选与搜索词同时生效（AND）；切换筛选后选中索引归 `0`。
- 底栏在有筛选时显示当前筛选名。

## 6. 底栏规则

- 底栏内容**由契约推导**，不允许视图自带 footer：
  - 左侧：`↑↓ 选择`、`esc 返回`，有子视图时显示面包屑提示；
  - 右侧：主动作名 + `↵`，竖线分隔后是 `操作 ⌘K`；
  - 有筛选时左侧追加当前筛选名。
- 现有 `src/components/Footer.tsx` 里按 `mode` 硬编码的分支要改成读取契约。

---

## 7. 现状审计（2026-12-24）

| 视图 | `⌘K` 动作 | `⌘P` 筛选 | 键盘处理 | 底栏 | 主要问题 |
| --- | --- | --- | --- | --- | --- |
| 主列表 `root` | ✅ App 层 | — | 全局 | ✅ | 动作只有「打开 / 设置」两条，缺复制等 |
| 剪贴板 `clipboard` | ✅ 视图内自带 | ✅ | 视图内自监听 `⌘K` | ✅ | 第二套面板接线，与 App 层重复 |
| 文件 `files` | ✅ App 层 | ❌ | 全局 | ❌ | 底栏没有 `⌘K` 入口，按键能用但看不见 |
| 文本片段 `snippets` | ❌ | ❌ | 视图自处理 | ✅ | 没有任何动作面板 |
| 书签 `bookmarks` | ❌ | ❌ | 无 | ❌ | 底栏没有对应分支 |
| 窗口布局 `window-layout` | ❌ | ❌ | 视图自处理 | ✅ | 无动作面板 |
| 扩展商店 `store` | ❌ | ❌ | 视图自处理 | ❌ | 无底栏、无动作面板 |
| 插件 `plugin` | ✅ 自绘 overlay | ❌ | 视图自处理 | ✅ | **第二套面板实现**（`src/pluginActions.ts` + 自绘 overlay） |
| 设置 `settings` | ❌ | ❌ | 视图自处理 | 无 | 只有 `⌘F`；设置行没有动作面板 |

结论：动作面板 **2 套实现 + 3 处接线**（`src/App.tsx`、`src/components/ClipboardHistory.tsx`、`src/components/PluginView.tsx`），筛选 **1 处**，键盘监听分散在 `useLauncher`、`App`、`ClipboardHistory`、`PluginView`、`SnippetsView`、`WindowLayoutView`、`ExtensionStoreView`、`SettingsView`。

---

## 8. 迁移顺序

1. **批次 1 · 抽契约与分发**：新增 `src/interaction/`（契约类型、键位分发、底栏推导），`src/App.tsx` 统一接管 `⌘K` / `⌘P`，视图只声明契约；现有三处接线改为走分发器，行为不变。
2. **批次 2 · 补齐缺口**：`snippets` / `bookmarks` / `window-layout` / `store` 补契约、动作面板与底栏；`files` 底栏补 `⌘K`；主列表补常用动作。
3. **批次 3 · 插件面板并轨**：`src/components/PluginView.tsx` 改用统一 `ActionPanel`，`src/pluginActions.ts` 只保留模型与校验。
4. **批次 4 · 设置页 B**：按 `docs/design/RAYCAST_UI_REDESIGN.md` §9 落地，设置行同样接入 `⌘K`（复制路径、在访达中显示、卸载扩展等）。

每批必须跑通：`npm run typecheck`、`npm run build`、`npm run check:i18n`、`npm run check:ipc`、`npm run check:contrast`、`npm test`。

## 9. 防回归

建议新增 `npm run check:interaction`（待实现）：静态扫描 `src/components/**`，除 `src/interaction/**`、`src/components/ActionPanel.tsx`、`src/components/FilterDropdown.tsx` 外，任何文件出现 `metaKey` / `ctrlKey` 与 `k` / `p` 的组合即失败；并断言 `useLauncher` 的每个 `mode` 都有对应契约。
