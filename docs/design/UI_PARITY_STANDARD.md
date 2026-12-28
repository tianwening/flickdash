# Flickdash UI 对标 Raycast 验收标准（v1）

2026-12-26 · 验收标准 · 适用于 macOS / Windows 双端
配套：[RAYCAST_UI_REDESIGN.md](RAYCAST_UI_REDESIGN.md)（设计方向）、[INTERACTION_SYSTEM.md](INTERACTION_SYSTEM.md)（交互契约）

本文件是**可判定的验收标准**，不是设计建议。每条都必须能被脚本判定或实机截图判定，不接受主观描述。
阈值以 2026-12-26 的代码实测值为锚点，来源见对应条目的「现状实测」。

## 0. 适用范围与优先级

- 适用：主面板、动作面板、筛选下拉、底栏、所有子视图、独立设置窗口、预览窗口。
- 优先级：**P0** 不做就不能算「对标 Raycast 的焦点与色彩」；**P1** 影响手感和扫读效率；**P2** 打磨项。
- 现状基线：结构骨架已与 Raycast 对齐（主面板布局、`⌘K` 动作面板、剪贴板双栏、设置页信息架构）；主题色与 5 浅 5 深预设已落地（`src/settings/themes.ts`）。差距集中在焦点表达、颜色纪律、窗口自适应、主操作文案、图标体系。

## 1. 焦点与选中态（P0）

| 编号 | 判据 | 验证方式 |
| --- | --- | --- |
| F1 | 选中行同时具备三项：主题色底（`--c-selected`）、1px 主题色内描边（accent 25%–35% 透明度）、右侧主动作提示 | 实机截图；`ResultRow` 选中态类名断言 |
| F2 | 选中行右侧显示**当前项的主动作文案**（强调色），不再用 `↵` 键帽；`↵` 键帽只保留在底栏 | 实机截图 + 单测 |
| F3 | hover 态与选中态必须可区分（hover 用 `elevated` 系，不得与 `selected` 同色） | 实机截图（悬停未选中行） |
| F4 | 键盘上下移动时，选中态变化有 ≤ 150ms 过渡；`prefers-reduced-motion` 下关闭 | 实机 + CSS 检查 |

**现状实测**：`src/components/ResultRow.tsx` 选中态为 `bg-accent` + `shadow-[inset_0_0_0_1px_var(--border)]`（中性描边），右侧仍是 `↵` 键帽 —— F1 缺描边、F2 未做。

## 2. 颜色纪律（P0）—— 色相只给焦点

用 OKLCH 色度 C 作为判据。当前 default 深色实测 `text-dim` C=0.017、`text-faint` C=0.019，视觉上是中性的，以此为基准留一档余量。

| 编号 | 判据 | 现状实测 |
| --- | --- | --- |
| C1 | `--c-text` 的 C ≤ 0.015（正文必须近中性） | 全部预设 0.003–0.028，**dawn 0.028 超标** |
| C2 | `--c-text-dim` / `--c-text-faint` 的 C ≤ 0.03 | **ocean 0.033/0.041、midnight 0.052/0.061、dawn 0.043/0.047 超标**；default / forest / ember 达标 |
| C3 | `--c-accent` 的 C ≥ 0.10（强调色必须明确有色相） | 全部 0.13–0.20 ✅ |
| C4 | `--c-selected` 的 C ≤ 0.08（选中底是「淡化主题色」，不能变成实色块） | 全部 0.022–0.079 ✅（midnight 0.079 贴边） |
| C5 | 强调色只允许出现在：选中态、匹配高亮、开关/激活控件、链接、关键动作按钮。**禁止**用于占位符、副标题、类型标签、分组小标。匹配高亮只允许强调色文字（`text-primary`）+ 透明底（`bg-transparent`），**禁止**底色块、内边距、圆角与边框 | 代码扫描 + 实机截图 |
| C6 | 搜索框占位符必须使用中性灰（不随预设变色相） | 实机截图（逐预设） |

**现状实测**：`src/components/SearchBar.tsx` 占位符用 `placeholder:text-faint-foreground`，在 ocean / midnight / dawn 下会带明显色相 —— C6 未做。

## 3. 主题预设门禁（P0）

| 编号 | 判据 |
| --- | --- |
| T1 | `npm run check:contrast` 必须覆盖 `src/settings/themes.ts` 的**全部预设 × 全部 token 配对**；新增或修改任一预设 token 未通过即失败 |
| T2 | 文字类配对 ≥ 4.5:1；控件描边与焦点环 ≥ 3:1；分隔发丝线 ≥ 1.3（不要求 3:1，但玻璃材质下必须可辨） |
| T3 | 玻璃材质（`--bg` = 68% 混合）下的配对也要计算，不能只算实色 |
| T4 | 预设切换后不重装页面即可生效，且首帧不出现默认色闪烁 |

**现状实测**：`scripts/contrast-check.mjs` 只读 `src/styles.css`，不读 `themes.ts`；预设靠 `root.style.setProperty` 注入 15 个 `--c-*`，完全在门禁之外。手工核算 22 组关键配对的结果：深色 5 套全过；浅色 `default` 的 `--c-warning` on `--c-bg` = 4.26（差 0.24，放在 elevated 上通过）；`sage` / `dawn` / `mist` 的 `--c-border` on `--c-bg` 为 1.25–1.29。

## 4. 窗口几何（P1）

| 编号 | 判据 |
| --- | --- |
| W1 | 主面板高度随内容自适应：`高度 = 搜索栏 + 列表可视区 + 底栏 + 上下留白`；结果 ≤ N 行时不得留 ≥ 1/3 空白 |
| W2 | 最小高度（仅搜索栏 + 底栏）与最大高度（列表可视 8–10 行）之间连续变化，宽度保持 720 |
| W3 | 高度变化动画 ≤ 120ms，`prefers-reduced-motion` 下关闭；不得出现布局跳动或输入框卸载 |

**现状实测**：`src-tauri/tauri.conf.json` 的 main 窗口固定 720×460、`resizable: false`，全仓没有 `set_size` 逻辑 —— W1–W3 均未做。

## 5. 主操作文案（P1）

| 编号 | 判据 |
| --- | --- |
| A1 | 底栏主动作必须带目标上下文（例：「粘贴到 ChatGPT」「打开 剪贴板历史」），不得只有「打开 / 恢复」 |
| A2 | 动作面板第一条与底栏主动作**同名同键** |
| A3 | 文案全部走 `src/locales/*.json`，不得硬编码 |

## 6. 列表信息密度（P1）

| 编号 | 判据 |
| --- | --- |
| L1 | 剪贴板 / 文件 / 片段列表必须有语义分组（今天 / 昨天 / 更早，或按类型），分组小标 10.5–11px |
| L2 | 有别名的项在行内显示别名 chip（最多 3 个），不得挤占标题 |
| L3 | 无筛选维度的视图，搜索栏右侧应有常驻 accessory（视图状态或入口），不得长期留空 |

## 7. 设置页信息架构（P2）

| 编号 | 判据 |
| --- | --- |
| S1 | 一级导航必须包含独立「隐私与数据」页；隐私项不得散落在功能页 |
| S2 | 导入入口必须可见（不得只藏在二级页） |
| S3 | 设置窗口不得复用主面板底栏（「操作 ⌘K」），或必须明确定义其语义 |
| S4 | 除危险操作外，所有设置项即时生效 |
| S5 | 外观设置的主题与材质缩略图必须按真实预设令牌绘制迷你窗口（禁用固定装饰渐变）；白天 / 夜间配色使用带当前色块的紧凑下拉选择器，不得平铺圆点按钮行；毛玻璃与实色预览必须能直观看出半透明与不透明差异 |

## 8. 样式预算与动效（P2）

| 编号 | 判据 |
| --- | --- |
| M1 | `src/styles.css` ≤ 350 行（`npm run check:css` 门禁不变，当前 333 行） |
| M2 | 新增 CSS 规则必须先说明 Tailwind 做不到的原因，并记入 `docs/STATUS.md` |
| M3 | 关键过渡（选中切换、面板展开、列表进入）必须存在且 ≤ 150ms |

## 9. 功能图标单一真源与收敛约定

[当前图标总览](ICON_PREVIEW.png) 由实际组件渲染，包含功能、系统、布局预设和部分面板操作。交互验收同时遵循 [交互强约束](INTERACTION_SYSTEM.md)。

| 编号 | 判据 |
| --- | --- |
| IC1 | 所有功能与内置命令图标统一收敛在 `src/components/icons/Artwork.tsx`（单一真源）；`BuiltinIcon` 与 `SettingsArtTile` 只委托 `Artwork`，禁止维护第二套平行 SVG 图标 |
| IC2 | 同一功能在主搜索列表、搜索栏回退态、设置左侧导航、设置子页 Hero 与列表回退、快捷键总览、导入分类等所有位置必须复用同一个 `ArtName`，图形与底色 100% 一致 |
| IC3 | 禁止在页面内用 `SettingsIconTile` 或手写 Tailwind 彩色底板 + Lucide 图标重复绘制已有功能图标；禁止不同导航项共用同一个图标（如 `general` 与 `privacy` 各自独立） |
| IC4 | 新增功能/系统图标时统一扩展 `Artwork.tsx` 并保持双轨视觉一致（系统页银灰金属微缩图标，功能页彩色圆角微缩图标）；Lucide 仅用于操作型 UI 控件（搜索/返回/关闭/删除/更多等）与非功能类动态子项 |
| IC5 | 按稳定命令 ID 精确映射，禁止按标题子串猜测。新增内置命令必须通过 `src/__tests__/artwork.test.mjs` 检查，禁止退回通用占位。系统返回的真实应用图标始终优先 |
| IC6 | 窗口管理入口用银灰分栏窗。预设共用横向灰阶屏幕，浅底上用深色标出目标区域，半屏、分栏、四分屏按比例绘制。放大、缩小、还原和跨屏用路径画动作符号，禁止再套彩色方块。主面板和设置复用 [同一套图形](WINDOW_ICONS.png)。通用操作通过 `ActionIcon.tsx` 选用 16px 单色线性图标 |
| IC7 | 侧栏 22px、二级搜索栏功能图标 20px。主搜索与快捷键总览的混排列固定 24px，内置图标用 `ListArtwork` 居中显示 20px 主体，窗口预设用 `WindowLayoutGlyph` 在同等槽位内显示约 19×13px。保留应用原图的透明留白。功能图标用轻拟物材质，系统图标用中性银灰、炭黑。禁止统一套用高光框、蓝灰厚底、重投影或多层描边。浅色、深色背景均需验证 |
| IC8 | [品牌图标](APP_ICON.md) 在主搜索框、侧栏「关于」、关于页使用同一 `Artwork name="about"`，分别为 28、22、84px。仅主搜索框传入 `brandPlacement="search"`，浅色为黑 F 白底，深色为白 F 深灰底。侧栏和关于页固定白底黑 F。字形必须与 `src/assets/flickdash-mark.svg` 一致。保持主搜索文字起点，禁止浮雕、金属反光、颗粒噪点和另画带速度线的 F |
| IC9 | `FilterDropdown` 筛选菜单不使用彩色 Artwork；每个选项（含「全部」）必须带 `FilterOption.iconNode` 必填的单色字标，唯一来源为 `src/components/icons/FilterGlyphs.tsx`，统一 16×16 网格、1.5px 圆头描边与固定 16px 槽位；「不限」选项文案一律只写「全部」/“All”。完整判据见 [筛选菜单规范](FILTER_MENUS.md) |

## 10. 主面板全出血通透滚动与悬浮底栏（P0）

| 编号 | 判据 |
| --- | --- |
| B1 | 主页与所有主面板子视图的列表/网格内容必须自然延伸至面板最底部、透在悬浮磨砂 `Footer` 下方，并通过底部渐隐遮罩柔和淡出（与主搜索列表一致），滚动至末尾时通过 `pb-[50px]`/`pb-[52px]` 与 `scroll-pb-[56px]` 让末行越过底栏 |
| B2 | 单栏子视图（Emoji、书签、进程、卸载、系统监控、包管理等）必须由外层 `.body` 统一承担滚动，禁止在子视图内部再嵌套 `flex-1 overflow-y-auto` 将内容截断在底栏之上 |
| B3 | 双栏分屏子视图（剪贴板、文件搜索、便签、文本片段）必须将外层 `.body` 设为 `overflow-hidden pb-0`，并由左栏滚动列表独立承接底部渐隐遮罩、`pb-[52px]` 与 `data-scrollbar-inset-bottom="52"` |
| B4 | 子视图的当前选中项说明或底部状态摘要（如 Emoji 图标、名称与关键词）必须经 `Footer` 的 `leftContent` 插槽展示在面板最底栏左下角，与右下角操作胶囊齐平对齐，禁止在内容区内部底端追加横条 |

## 11. 二级页面返回与防误退出约束（P0）

| 编号 | 判据 |
| --- | --- |
| N1 | 全部主面板二级视图（`src/launcher/subviews.ts` 的 `SUBVIEWS`，含扩展商店 `store`）在默认 `clear-or-back` / `navigate-back` 模式下按 `Esc` 必须先清搜索词或返回主页，严禁直接隐藏主面板 |
| N2 | 全部主面板二级视图与插件视图在搜索框内容为空（且非 IME 组合态、焦点不在内部可编辑控件）时，按无修饰键 `Backspace` 必须返回上一级/主页 |
| N3 | 搜索栏左上角 `<` 返回按钮始终直接返回上一级/主页，不受 `escapeBehavior` 影响 |
| N4 | `src/launcher/subviews.ts` 的 `SUBVIEWS` / `isSubview()` 为唯一真源，`keyboard.ts` / `useLauncher.ts` / `App.tsx` 禁止维护重复模式列表；`src/__tests__/keyboard.test.mjs` 必须遍历全量 `SUBVIEWS` 断言 `Esc` 与空搜索框 `Backspace` 返回行为 |

## 12. 验证与记录（强制）

- 每批完成后跑通：`cargo test`、`cargo clippy -- -D warnings`、`npm run check:all`、`npm run build`。
- 跑 `cargo test` 前先确认没有重负载：Dev 进程（`npm run app:dev`）在跑时，两个 Debug 性能预算用例会假红。
- 实机验收必须覆盖 **macOS 深/浅 × 玻璃/实色 = 4 组**，以及每个新增或修改的预设至少 1 组截图。
- `docs/STATUS.md` 必须区分「已通过 / 失败 / 待验」；没有实际跑过的平台或场景一律标待验。
- 截图与测试只用合成数据与临时配置，不得提交剪贴板内容、密钥、个人配置；日志不输出用户内容。

---

## 附录 A · 执行提示词（可直接粘贴给执行方）

```text
【背景】
Flickdash 是一个对标 Raycast 的跨平台启动器（Tauri 2 + React + TypeScript + Tailwind v4，
Rust 核心 + 平台适配层）。仓库在 /Users/jerry/Project/flickdash，当前处于 Dev 模式
（外部终端 Ghostty 里跑着 npm run app:dev），工作区有大量未提交改动，其中包含刚加的主题色与
5 浅 5 深主题预设（src/settings/themes.ts）、预览窗口（src/PreviewWindowApp.tsx、
src-tauri/src/preview_window.rs）和 fs_watch。

对照本机 Raycast 实机截图做了一轮 UI 评估，结论是：结构骨架已经和 Raycast 对齐
（主面板布局、⌘K 动作面板、剪贴板双栏、设置页信息架构），主题色也已补上；剩下的差距集中在
「焦点表达不准、颜色纪律松、窗口不自适应、主操作文案不感知上下文、图标体系不统一」。
验收标准见 docs/design/UI_PARITY_STANDARD.md，本轮按它执行。

【本轮目标】
按下面的批次把 UI 拉到可验收状态。每批独立可交付，不做大范围重构。

【硬约束（来自 AGENTS.md，违反即回滚）】
- 只在本仓库写文件；Tinycast 只供查阅。
- 不递归/批量/通配符删除；需要删多个文件时停下来问人。
- 所有用户可见文案走 src/locales/zh-CN.json 与 en-US.json，用 {name} 插值，禁止硬编码；
  Rust 侧只返回稳定错误码/通知码，不返回面向用户的句子。
- 筛选统一走右上角 ⌘P 下拉，禁止新增横向筛选标签栏。
- src/styles.css 总行数 ≤ 350（npm run check:css 门禁）；新样式优先 Tailwind 原子类或
  src/components/ui/ 原语；确需加 CSS 时先说明 Tailwind 做不到的原因并记入 docs/STATUS.md。
- 所有 Hook 顶层无条件调用；列表项用稳定非下标 key；所有 <button> 显式 type；
  主搜索框必须独立于子视图/设置页/底栏/确认弹窗/动作面板的 ErrorBoundary 之外。
- 不提交、不推送、不建远端、不改写历史，除非用户明确要求。
- 不引入新的第三方依赖；如确需引入，先在 docs/THIRD_PARTY.md 记录来源/版本/许可证/用途。

【执行批次】

批次 1（P0 · 焦点与颜色纪律）
1. 选中态补齐三要素：主题色底 + 1px 主题色内描边（accent 25%–35%）+ 右侧主动作文案。
   现状：src/components/ResultRow.tsx 选中态用 bg-accent 与中性
   shadow-[inset_0_0_0_1px_var(--border)]，右侧仍是 ↵ 键帽。改成主题色描边，
   并把右侧换成强调色的主动作文案（↵ 键帽只留在底栏）。
2. 颜色纪律：把色相从次要文字里收回来。判据用 OKLCH 色度：
   --c-text 的 C ≤ 0.015；--c-text-dim / --c-text-faint 的 C ≤ 0.03；
   --c-accent 的 C ≥ 0.10；--c-selected 的 C ≤ 0.08。
   当前超标：ocean 的 dim/faint（0.033/0.041）、midnight（0.052/0.061）、dawn（0.043/0.047），
   以及 dawn 的 --c-text（0.028）。搜索框占位符改为固定中性灰，不随预设变色相
   （现状：src/components/SearchBar.tsx 用 placeholder:text-faint-foreground）。
   强调色只允许出现在选中态、匹配高亮、开关/激活控件、链接、关键动作按钮。
3. 把 src/settings/themes.ts 的全部预设纳入 npm run check:contrast：
   现状 scripts/contrast-check.mjs 只读 src/styles.css，对预设零约束。
   要求：文字类配对 ≥ 4.5:1，控件描边与焦点环 ≥ 3:1，分隔发丝线 ≥ 1.3，
   且玻璃材质（--bg 为 68% 混合）下的配对也要算。任一预设不过即门禁失败。

批次 2（P1 · 手感）
4. 主面板高度随内容自适应。现状 src-tauri/tauri.conf.json 里 main 窗口固定 720×460、
   resizable: false，全仓没有 set_size。要求：高度 = 搜索栏 + 列表可视区 + 底栏 + 上下留白，
   最小高度为「仅搜索栏 + 底栏」，最大高度为列表可视 8–10 行，宽度保持 720，
   变化动画 ≤ 120ms 且尊重 prefers-reduced-motion，输入框不得卸载或跳动。
5. 底栏主动作文案带目标上下文（例「粘贴到 ChatGPT」「打开 剪贴板历史」），
   不再只有「打开 / 恢复」；动作面板第一条与底栏同名同键。
6. 列表信息密度：剪贴板/文件/片段列表加语义分组（今天/昨天/更早或按类型）；
   有别名的项在行内显示别名 chip（最多 3 个）；无筛选维度的视图给搜索栏右侧补常驻 accessory。

批次 3（P2 · 设置页与动效）
8. 设置页补独立「隐私与数据」一级页（隐私项不得散落在功能页），让导入入口可见；
   去掉设置窗口里复用的主面板底栏「操作 ⌘K」，或明确定义其语义。
9. 补关键过渡（选中切换、面板展开、列表进入），≤ 150ms，prefers-reduced-motion 下关闭。

【验收与记录】
- 每批结束跑通：cargo test、cargo clippy -- -D warnings、npm run check:all、npm run build。
  注意：跑 cargo test 前先确认没有别的重负载（Dev 进程会让两个 Debug 性能预算用例假红）。
- 实机验收覆盖 macOS 深/浅 × 玻璃/实色 4 组，每个新增或修改的预设至少 1 组截图。
- 每批结束更新 docs/STATUS.md，写清做了什么、实测结果、待验项、下一步；
  没实际跑过的平台或场景一律标「待验」，不得写成「已通过」。
- 测试只用合成数据与临时配置；日志不输出用户内容。

【不要做】
- 不要动预览窗口（PreviewWindowApp / preview_window.rs）与 fs_watch，除非本轮任务明确要求。
- 不要改主面板宽度（保持 720），不要改全局热键，不要顺手重构无关模块。
- 不要为了过门禁放宽阈值或加 eslint-disable / #[allow]。
- 不要提交或推送。

【输出格式】
每批完成后回复：改了哪些文件、门禁结果（贴关键数字）、实机验证了什么、哪些仍是待验。
遇到需要用户决策的分歧（例如某个预设要不要保留色相），停下来问，不要自己拍板。
```
