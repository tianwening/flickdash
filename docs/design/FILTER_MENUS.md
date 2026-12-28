# Flickdash 筛选菜单规范（Mod+P）

适用于全部 `FilterDropdown` 实例：主面板子视图的 `⌘P` / `Ctrl+P` 筛选（剪贴板、文件搜索、便签、窗口布局、窗口搜索、书签、包管理、Emoji、Apple 快捷指令、扩展商店、进程排序）以及独立设置窗口的筛选下拉。本规范是交付标准，新增或修改任何筛选菜单时逐条核对；实测记录写入 `docs/STATUS.md`。

## 1. 「全部」文案

| 编号 | 判据 |
| --- | --- |
| A1 | 任何筛选下拉的「不限该项」选项，文案一律只写 **全部**（英文 **All**），不得写「全部类型 / 全部便签 / 全部浏览器 / 全部文件夹 / 全部分组 / 全部窗口 / 全部分类 / 全部平台」这类带领域名词的后缀 |
| A2 | 可访问名称（`aria-label`）保留领域说明（如「按文件类型筛选」），触发按钮只显示当前选项的短文案。领域信息已由所在视图与 `aria-label` 表达，选项里重复会拉长按钮（`max-w-[190px]` 会截断）并让列表参差不齐 |
| A3 | 带「全部」的其他文案只允许用于动作或正文（如「清空全部」「全选」「升级全部」「全部命令的只读总览」），不属于筛选选项；新增筛选键必须同步 `zh-CN.json` 与 `en-US.json` 且同为「全部」/“All” |
| A4 | 扩展商店内的分类、平台等内联 `<select>` 筛选同样遵守 A1（`store.allCategories`、`store.allPlatforms` 统一为「全部」/“All”） |

## 2. 图标

| 编号 | 判据 |
| --- | --- |
| G1 | 每个筛选选项（包括第一项「全部」）都必须带前置单色字标。`FilterOption.iconNode` 为必填属性，由 TypeScript 在 `npm run typecheck` 阶段强制；禁止留下空槽、缺图标的行或在调用处用条件判断跳过图标 |
| G2 | 所有筛选分类字标来自唯一直源 `src/components/icons/FilterGlyphs.tsx`（`FilterGlyph` / `FilterGlyphName`）。统一 16×16 网格与单一 `currentColor`，允许三种统一画法：① 1.5px 圆头圆角描边，可叠加 ≤20% 同色软底；② 双色实心（≤20% 软底 + 实心主形状）；③ 实心负形（整体实心，细节用 `evenodd` 镂空）。同一字标最多使用两级透明度，不得在调用处手写彩色底板、Emoji、Lucide 临时图标或第三方图标 |
| G3 | 职责分工：彩色轻拟物 `Artwork` 只服务功能入口、系统命令、布局预设与设置导航；筛选菜单只用单色 `FilterGlyph`，也不得把 `FilterGlyph` 当作功能入口图标使用 |
| G4 | 同义分类跨视图复用同一字标：全部=`all`、文本=`text`、代码=`code`、图片=`image`、文件=`file`、目录/文件夹=`folder`、置顶=`pin`、最近/常用=`clock`、浏览器/网址=`globe`、包管理器=`package`。领域类型到字标的映射集中在图标包装组件（`FileKindIcon`、`ClipboardTypeIcon`）或选项构建处，并用 `satisfies Record<Domain, FilterGlyphName>` 保证穷尽，新增枚举值必须补图标 |
| G5 | 动态来源的选项（书签浏览器、Apple 快捷指令文件夹、包管理器、窗口应用、显示器、商店分类）使用类别字标（`globe` / `folder` / `package` / `appWindow` / `monitor` / 类别图标），不拉取品牌 favicon；整个菜单保持单色 |
| G6 | 排序菜单（`processSortOptions`）复用同一 `FilterOption.iconNode` 槽：CPU 与内存使用 `MetricGlyphs.tsx` 的 `CpuGlyph` / `MemoryGlyph`（经 `FilterGlyph name="cpu" \| "memory"` 委托），与进程行内指标列一致 |
| G7 | 字标以 15px 渲染。线条不得细于 1.3px，不依赖 1px 细节传达语义；实审需同时查看浅色、深色与选中/悬停态，确保 15px 下仍可辨认 |
| G8 | 文件分类采用 A 版轮廓图形。文本为带底座 T，文档为折角纸张和两行字，图片为单峰和太阳，视频为描边播放屏和实心三角，音频为加粗双音符，压缩包为分盖收纳盒。调整前先出预览确认。文件和剪贴板列表沿用 15px，文件预览显式指定 24px |
| G9 | 分屏按真实分区绘制两栏、三栏、四格，避免仅用填充宽度区分。参见[组件对照图](FILTER_GLYPHS_V2.png) |

## 3. 布局与可访问性

| 编号 | 判据 |
| --- | --- |
| L1 | 触发按钮与下拉每一行都使用固定 16px（`size-4`）的居中图标槽，图标本体 15px，保证所有选项文字左对齐、不因图标宽度不一而抖动 |
| L2 | 触发按钮必须显示「当前选项的图标 + 当前选项文案」（当前为全部时显示 `all` 字标 + 全部），不得只显示泛用筛选图标；保留下拉箭头、`aria-haspopup="listbox"`、`aria-expanded`、`aria-keyshortcuts` 与含 `${platformModifier}P` 的 `title` |
| L3 | 选项行左侧为图标槽 + 文案，右侧仅当前选中项显示对勾；`role="option"`、`aria-selected`、稳定非下标 `key={option.value}` 保持不变 |
| L4 | 新增筛选菜单必须同时提供：字典条目（双语）、所有选项的字标、与上一级筛选项一致的 Mod+P 开关与焦点恢复，以及覆盖选项文案与图标的回归测试 |

## 4. 回归与门禁

- `npm run check:all` 必须通过；其中 `typecheck` 借助必填 `iconNode` 拦截漏图标的新选项，`check:i18n` 保证双语键对齐。
- `src/__tests__/filterMenus.test.mjs` 负责：
  - 遍历 `FILTER_GLYPH_NAMES`，断言每个字标都渲染为合法 SVG 且互不重复；
  - 断言文件搜索与剪贴板的共享分类（全部、文本、代码、图片、文件）使用完全相同的字标；
  - 断言 `FilterOption.iconNode` 为必填；
  - 断言全部筛选「全部」文案在 `zh-CN.json` 为「全部」、在 `en-US.json` 为 “All”。
- 新增筛选字标时同步扩展 `FilterGlyphs.tsx` 的 `FilterGlyphName` 与 `FILTER_GLYPH_NAMES`，并在 `docs/STATUS.md` 记录图表核对与待验项。
