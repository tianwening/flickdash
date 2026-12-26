# 给执行 Agent 的任务 · Flickdash 交互统一

请在 /Users/jerry/Project/flickdash 直接完成交互修复、测试和记录。先读 AGENTS.md、docs/PLAN.md、docs/STATUS.md、docs/design/INTERACTION_SYSTEM.md 和 docs/design/UI_PARITY_STANDARD.md，再核对当前工作树，保留已有未提交改动。以下为前端合成数据审计时发现的问题，请在当前版本复现并核验，已修复项保留回归。按 P0 → P1 → P2 执行，不要停在方案阶段。保持现有主面板视觉、图标体系、应用原图、国际化和插件安全边界。禁止改 Tinycast、批量删除、删除目录、提交或推送。

## P0 · 优先阻止错目标、误执行和快捷键冲突

1. 剪贴板。构造文本 A 在前、链接 B 在后，Mod+P 只看链接。当前显示 B，但回车和 Mod+Backspace 曾向 A 派发恢复、移除。检查 useLauncher 的 clipList、clipListRef、App 的 clipTypeFilter、ClipboardHistory 的 activeFilter 与 onRun。统一筛选后的序列和稳定 ID。逐个验证回车、点击、底栏、Mod+K 首项、置顶与移除，另测空结果、查询叠加、重排、异步刷新和旧 ID 消失。
2. 浮层。当前从剪贴板 Mod+K 再 Mod+P 可同时开启两层，按 ↓ 两边一起移动。合并 App 中的独立开关，统一鼠标、快捷键、焦点恢复和事件消费。覆盖反向切换、同键、Esc、输入法、零匹配、编辑器、确认框和长按。精确区分 Mod+Shift+P 置顶和 Mod+P 筛选，以及 Mod+Enter 与 Enter。核对 Emoji、文件和插件面板内外的绑定。
3. 窗口布局。界面显示模拟预览，useLauncher.applyLayoutCommand 却传 dryRun=false，后端存在真实应用分支。所有预览入口必须只模拟，禁用态不派发。保留明确标注的真实布局命令，区分主搜索直接执行和预览页，勿破坏现有全局快捷键。给 Mod+K 补选中预设的动作，禁止只有设置。用模拟桥接断言参数，禁止移动用户真实窗口。
4. 文件搜索。当前直接 Enter 仅显示路径，点击或 Mod+K 的「打开」会请求 file_open。统一四入口为打开同一可见文件，预览、定位、复制路径按规范独立绑定。检查 PowerToys、便签、片段、商店、进程及卸载的主动作。删除、清空、强退、卸载不得被默认选中或穿透确认。仅用合成记录和模拟桥接，禁止操作真实文件、进程、剪贴板或系统电源。

## P1 · 全部视图使用同一套规则

- 从 src/launcher/subviews.ts 派生视图集合，完成 src/interaction/contract.ts、src/actions/registry.ts、App、useLauncher、Footer 的统一分发。单一声明产生可见目标、主动作、可用操作、平台键帽及可选筛选，删除重复的分支逻辑。避免为页面新建平行实现。
- 剪贴板、文件、包管理、Emoji、Apple 快捷指令、商店保留已有筛选。设置页保留应用和快捷键筛选。按现有数据补齐有意义的维度，例如书签浏览器、便签置顶及每日、布局分组。没有可靠维度则不显示也不拦截 Mod+P。按视图列明取舍。
- 插件通过 src/plugin/pluginActions.ts 快照适配公共 ActionPanel，保留会话、过期动作拒绝、子菜单、作者图标与表单。核对独立和内嵌设置、首页菜单、点击入口与快捷键一致性。所有操作使用现有单色图标组件，功能图标复用 Artwork。不要另起图标方案。

## P2 · 最终体验验收

统一空态、无匹配、加载、禁用、重试、成功与错误反馈，成功提示不得使用错误色。核对滚动到底、焦点可见、键盘与鼠标切换、减少动画、窄窗口、深浅主题、中英文。保留左上角返回与主搜索框错误隔离。不要增加第二条筛选栏或底栏。

## 交付

逐条执行 INTERACTION_SYSTEM.md 第 5 节，补真实事件分发与模拟桥接回归，不能仅做纯函数或源码字符串断言。输出逐页表格，列出主动作、Mod+K、Mod+P、空态、已测平台与未验原因。前端跑 npm run check:all 和 npm run build，Rust 跑 cargo test、cargo clippy -- -D warnings。按仓库规则避免构建清空旧目录。需要原生联调时只在 Ghostty 使用 Dev 模式，不打 Release。先更新 docs/STATUS.md，最终说明修改文件、复现与修复证据、门禁结果和仍待真机验证项。
