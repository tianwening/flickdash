# 全局悬浮滚动条复盘与最终方案

2026-12-26 沉淀。记录 Flickdash 在对齐 **Raycast** 滚动条体验过程中遇到的典型问题、完整排查定位路径、最终双端兼容与性能优化方案，以及后续防复发红线。

---

## 1. 目标与对标基准

Flickdash 的滚动条体验对标 **Raycast（macOS 原生 `NSScrollerStyleOverlay`）**，同时要求在 **macOS（`WKWebView`）与 Windows（`WebView2`）** 两端保持一致：

- **静止态**：完全隐藏，不占内容宽度，不拦截鼠标事件（`pointer-events: none`）。
- **滚动态**：仅在真实滚动时浮现一根细圆角短胶囊滑块（`4px` 宽、`20–32px` 高），**无外层轨道背景和边框**，停止滚动后 `750ms` 自动淡出。
- **展开态（悬停 / 拖拽）**：仅当鼠标悬停到可见滑块或按住拖拽时，才平滑展开为轻薄浅半透明圆角槽轨（`9px` 宽、距容器右缘 `2px`、无硬边框）与居中加宽加深滑块（`5px` 宽）。
- **局部避让**：在首页、文件搜索、剪贴板历史等带悬浮底栏（`打开 ↵ / 操作 ⌘K` 玻璃胶囊）的视图中，滚动条止步于底栏上方，不穿模遮挡。
- **安全槽不压内容**：滚动条横向占位固定在容器右缘 `11px` 内（`[right - 11px, right - 2px]`），所有纵向滚动容器统一保留 `≥ 14px`（`pr-3.5`）右内边距，滚动态留 `6.5px`、展开态留 `3px` 净空。
- **零性能感知**：空闲 0 开销，60/120Hz 滚动无重排、无重绘、不抢占主线程。

---

## 2. 此前遇到的问题与真实根因

### 2.1 路线弯路：CSS `::-webkit-scrollbar` 在 macOS `WKWebView` 退化

- **现象**：最早尝试用 `*::-webkit-scrollbar` 搭配 `[data-scrolling="true"]` 切显隐。
- **根因**：macOS `WKWebView` 只要对元素声明了自定义 `::-webkit-scrollbar` 伪元素（非 `display: none`），就会立即退出原生 Overlay 机制并回退到**占位式经典老滚动条**，既挤占右侧宽度，又忽略 CSS 过渡动画与悬停态。

### 2.2 「滚动条重复叠加」的真正元凶：双套自定义实现并存

- **现象**：改用全局 DOM 单例 `src/lib/overlayScrollbar.ts` 后，用户仍反复看到两条长短、位置不一的滚动条叠在一起。
- **误判**：上一轮排查只发现了 Vite HMR 热更新未清理旧 `.fd-sb` 节点，却漏查了历史代码。
- **真实根因**：早期提交（`e5a47c3`）引入的 React 组件 `src/components/OverlayScrollbar.tsx` 依然挂载在 `src/App.tsx`（主列表）和 `src/components/ClipboardHistory.tsx`（列表、文本预览、信息区共 3 处）；而 `src/main.tsx` 又全局挂载了新单例 `initOverlayScrollbar()`。两套实现都在容器右缘 `4px`、宽 `12px` 处绘制，但滑块高度上限（`32px` vs 无上限）和底栏避让（`52px` vs `8px`）不同，直接叠成双影。

### 2.3 「一直出来 / 关不掉」的 3 个触发漏洞

1. **近右缘探测 + 自我锁死**：旧版 `src/lib/overlayScrollbar.ts` 设置了 `EDGE_REVEAL_PX = 20`，鼠标只要扫过右侧「应用 / 命令」类型标签就会呼出 `.fd-sb` 并打开 `pointer-events: auto`；由于 `.fd-sb` 恰好位于距右缘 `4–16px`、顶层 `z-index`，刚弹出就立即触发自身的 `pointerenter`，把 `hovering` 置为 `true` 并清空淡出定时器，导致鼠标停在右侧时滚动条永远不消失。
2. **旧组件隐藏态未关点击穿透**：已删除的 `OverlayScrollbar.tsx` 在 `opacity-0` 时未加 `pointer-events-none`，鼠标经过右侧隐形热区就会触发 `onMouseEnter` 强制常显。
3. **程序滚动误唤出**：输入搜索词、切换视图或切换条目时，业务代码会重置 `scrollTop = 0` 或调用 `scrollIntoView`，这些非主动滚轮产生的原生 `scroll` 事件被全局捕获监听器接住，导致每次切列表都闪出滚动条。

### 2.4 「视觉偏粗、滑块过长」

- **轨道误画在基础态**：旧版 `src/styles.css` 把 `12px` 半透明灰色轨道和内描边直接写在 `.fd-sb` 基础类上，导致普通滚动也会直接弹出整条粗轨道，与 Raycast 仅在悬停展开轨道的轻盈质感背离。
- **50 条结果下纯比例滑块过长**：Flickdash 首页默认最多展示 `50 条`，按纯 `clientHeight / scrollHeight` 计算出的滑块高达 `68–76px`（跨约两行），而 Raycast 命令库条目极多、滑块始终是不到一行的紧凑短胶囊（`20–32px`）。

### 2.5 隐藏的性能隐患

- 旧 React 组件 `OverlayScrollbar.tsx` 在每个滚动容器上挂了全子树 `MutationObserver({ childList: true, subtree: true })`，且每次 `scroll` 都调用 React `setState` 触发重渲染。
- 旧版全局单例每次 `pointermove` 都逐层调用 `window.getComputedStyle` + `scrollHeight` + `getBoundingClientRect`，且每次 `scroll` 直接写 `thumb.style.top`（触发 Layout/Paint）并重复读取布局几何。

---

## 3. 问题定位的标准排查路径

后续遇到同类「浮层重复、常显关不掉、视觉不符合预期」问题时，按以下顺序排查，避免只盯单一文件：

1. **先全局搜同类实现**：用 `rg -n "scrollbar|OverlayScrollbar|fd-sb" src/` 核对全仓是否存在多套实现或历史残留组件。
2. **检查本机系统配置与 WebView 机制**：在 macOS 核对 `defaults read -g AppleShowScrollBars` 和外接鼠标状态，区分是 WebView 原生条漏网还是前端自绘条。
3. **审计显隐状态机闭环**：逐条检查触发源（用户主动输入 vs 程序设置 `scrollTop`）、`pointer-events` 在隐藏态是否关闭、是否可能因为“弹出在鼠标正下方”触发 `pointerenter` 造成自我锁死，以及 `blur` / `visibilitychange` 是否复位所有悬停/拖拽态。
4. **核对 CSS 基础态与修饰态**：确认背景色、边框、尺寸是否错放在基础类而不是 `[data-expanded="true"]` 修饰态。
5. **核对渲染热路径**：确认滚动回调是否避免 `getComputedStyle` / `getBoundingClientRect` 同步回流，位移是否使用 `transform: translate3d` 走合成层。

---

## 4. 最终方案架构与实现

### 4.1 为什么不选纯原生或纯 CSS `animation-timeline: scroll()`

| 路线 | 结论 | 原因 |
| --- | --- | --- |
| 纯原生 WebView 滚动条 | 不采用 | macOS 外接普通鼠标在默认 `Automatic` 下会退回常显占位粗灰条；Windows `WebView2` 默认常显粗灰条；`.body` 底部 `[mask-image]` 渐隐遮罩会把原生滚动条底部一起裁淡 |
| 纯 CSS `animation-timeline: scroll()` | 不采用 | 旧版 macOS `WKWebView` 兼容性不足，且无法实现「停滚 `750ms` 自动淡出」「悬停展开轨道」「点击轨道跳转与鼠标拖拽」 |
| **单一全局 DOM 浮层滚动条（当前方案）** | **采用** | macOS `WKWebView` 与 Windows `WebView2` 100% 视觉交互一致，彻底屏蔽系统差异，且可精确避让底栏并做到微秒级合成层渲染 |

### 4.2 单一真源组成

- **屏蔽双端原生滚动条**（`src/styles.css`）：
  - `* { scrollbar-width: none; }` 与 `*::-webkit-scrollbar { display: none; }`，覆盖所有版本 `WKWebView` 与 `WebView2`。
- **全局单例引擎**（`src/lib/overlayScrollbar.ts`，由 `src/main.tsx` 挂载并接入 `import.meta.hot.dispose` 清理）：
  - 整窗仅维护 2 个 DOM 节点（`.fd-sb` 与 `.fd-sb-thumb`），均带 `aria-hidden="true"` 与 `data-no-drag=""`（避免拖拽滚动条误触发窗口拖动 `panelStartDrag`）。
- **严格三态样式**（`src/styles.css`，总行数维持在 `350` 行预算内）：
  - 静止：`.fd-sb` 默认 `opacity: 0; pointer-events: none; background: transparent;`。
  - 滚动（`[data-visible="true"]`）：轨道保持完全透明，仅显示 `3.5px` 宽圆角胶囊滑块（`color-mix(in srgb, var(--text) 34%, transparent)`），`750ms` 无续滚后淡出。
  - 展开（`[data-expanded="true"]`）：鼠标移入**已可见**滚动条或按住拖拽时，平滑展开 `9px` 浅半透明圆角槽轨（距右缘 `2px`、`7%` `--text`、无硬边框）与 `5px` 居中加深滑块（`52%` `--text`）。
- **真实滚动意图门控**：
  - 仅在捕获到 `wheel`、`touchmove` 或导航/翻页键（`ArrowDown` / `ArrowUp` / `PageDown` / `PageUp` / `Home` / `End`）后 `320ms` 内，且 `scrollTop` 真实位移超过 `0.5px` 时才首次唤出。
  - 已经对当前容器可见时，允许后续 `scroll` 事件持续刷新，完整兼容 macOS 触控板惯性滚动；切词/切视图时的程序 `scrollTop = 0` 不再误触发。
  - `window.blur` 与 `document.visibilitychange` 时强制结束拖拽、清缓存并立即隐藏。
- **容器级底栏避让与短胶囊比例**：
  - 通过 `data-scrollbar-inset-top` / `data-scrollbar-inset-bottom` 声明上下留白；首页 `.body`（`src/App.tsx`）、文件搜索左右栏（`src/components/FileSearch.tsx`）和剪贴板左栏（`src/components/ClipboardHistory.tsx`）声明底部 `52px` 避让悬浮 `Footer` 胶囊。
  - `computeScrollbarMetrics()` 将滑块高度约束在 `20px–32px`（极矮子容器内不超过轨道有效高度的 `45%`），并对 macOS 越界回弹（`scrollTop < 0` 或 `> maxScroll`）做 `0..1` 钳制。
- **统一安全槽与双栏贴线规范（避免压内容）**：
  - 单栏/网格主壳 `src/App.tsx` `.body` 统一使用 `pl-2 pr-3.5`（`14px`），所有接入主壳的既有与新增子视图（首页、Emoji、包管理、卸载、进程、扩展商店、书签、插件等）自动获得滚动安全槽。
  - 双栏带竖向分隔线的视图（`ClipboardHistory`、`FileSearch`、`NotesView`）不在左栏与中线之间留外层 `gap-*`，改用 `gap-0` + 左栏内侧 `pr-3.5`，让滚动条紧贴分隔线、彻底消除中线旁空缝且不挤占文字宽度；卡片式双栏（`SnippetsView`）和次级小滚动区（文本预览、信息栏、设置侧栏、`ActionPanel`、`NoteWindowApp` 列表）统一对齐 `pr-3.5`。

### 4.3 性能设计

- **空闲零开销**：无全文档 `pointermove` 监听（仅在拖拽期间挂 `window` `pointermove`，松手立即解绑），无 `MutationObserver`，无常驻定时器或 `rAF` 循环。
- **热路径零回流**：
  - 滚动开始或切换容器时测量一次容器几何并写入 `CachedGeometry`；连续滚动和拖拽期间直接复用缓存，**零 `getComputedStyle`、零 `getBoundingClientRect`、零 `dataset` 解析**；容器 `scrollHeight` / `clientHeight` 变化、`resize`、悬停进入或淡出后自动失效重测。
  - 所有滚动更新经 `requestAnimationFrame` 合帧；拖拽期由拖拽帧直接同步滑块位置并跳过自身触发的重复 `scroll` 排帧。
- **GPU 合成层渲染**：
  - `.fd-sb` 声明 `contain: layout style` 隔离布局树；`.fd-sb-thumb` 声明 `will-change: transform`，通过 `computeThumbOffset()` 仅在偏移变化时写 `transform: translate3d(0, y, 0)`；显隐过渡只走 `opacity`。

### 4.4 双端兼容性核对

| 能力 | macOS（`WKWebView`） | Windows（`WebView2` / Chromium） |
| --- | --- | --- |
| 原生条隐藏（`scrollbar-width: none` + `::-webkit-scrollbar`） | ✅ 全版本生效（含外接鼠标） | ✅ 全版本生效 |
| 布局隔离（`contain: layout style`） | ✅ Safari 15.4+ | ✅ Chromium 52+ |
| 主题混色（`color-mix(in srgb, ...)`） | ✅ Safari 16.2+ | ✅ Chromium 111+ |
| 合成层位移（`translate3d` + `will-change`） | ✅ 原生支持 | ✅ 原生支持 |
| 拖拽捕获（`PointerEvent` + `setPointerCapture`） | ✅ Safari 13+ | ✅ Chromium 55+ |
| 惯性滚动与回弹 / 滚轮步进 | ✅ 钳制回弹、平滑延续惯性 | ✅ 步进滚动即刻跟手 |

---

## 5. 防复发红线

1. **严禁引入第二套滚动条**：全应用只允许保留 `src/lib/overlayScrollbar.ts` 这一套实现，禁止在任何子视图再写独立 React 滚动条组件或局部 `::-webkit-scrollbar` 样式。
2. **严禁恢复全页面空闲 `pointermove` 近边呼出**：既会导致鼠标路过右侧标签时误触发并自我锁死，也会造成每次移动鼠标触发全局布局读取。
3. **隐藏态必须保持 `pointer-events: none`**：未滚动时滚动条区域必须是完全透明且不可命中的。
4. **滚动条样式改动必须守住三态分离**：普通滚动态绝不给 `.fd-sb` 加背景色或描边；轨道仅允许在 `[data-expanded="true"]` 时呈现，且遵守 `AGENTS.md` 无硬边框与 `src/styles.css ≤ 350 行` 预算。
5. **新增带底部悬浮遮挡物的滚动容器时**：直接在容器上声明 `data-scrollbar-inset-bottom`（如 `"52"`），不要在 JS 里硬编码视图判断。
6. **新增任何独立 `overflow-y-auto` 容器必须预留 `≥ pr-3.5`（`14px`）安全槽**：若属于带中线的双栏左侧列表，禁止用外层 `gap-*` 把滚动条顶离中线，必须把间距收进左栏 `pr-3.5`；接入主壳 `.body` 或设置页内容壳的新页面自动继承安全槽，无需重复处理。
7. **滚动热路径禁止引入同步布局读取或 React 状态更新**：不得在 `scroll` 回调中引入未缓存的 `getComputedStyle` / `getBoundingClientRect` 或触发 React 重渲染。

---

## 6. 回归与验收清单

- **自动化验证**：
  - 单测：`src/__tests__/overlayScrollbar.test.mjs`（覆盖不溢出隐藏、短列表 `32px` 上限与底栏避让、长列表 `20px` 下限、macOS 越界回弹钳制与 `computeThumbOffset` 映射）。
  - 门禁：`npm run check:all && npm run build`（含 `eslint` 0 警告、`check:css` ≤ 350 行、`typecheck`、`check:contrast`）。
- **实机目视检查（macOS / Windows）**：
  1. 打开面板、输入搜索词、切换子视图：全程不闪出滚动条，无双条叠加、无原生粗灰条。
  2. 滚轮/触控板滚动首页（50 条）、文件搜索、剪贴板历史、设置页：仅浮现细短圆角胶囊滑块，停滚约 `0.75s` 自然淡出，不遮挡右下角 `操作 ⌘K` 胶囊。
  3. 滚动期间鼠标移到滑块上或拖拽：平滑展开无硬边框浅半透明轨道与加深滑块，拖动不误拖窗口、不失焦，松手移开后自动淡出。
