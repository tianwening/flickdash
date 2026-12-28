# 首页完整搜索与虚拟滚动执行提示词

请在 Flickdash 仓库直接实施首页完整搜索和共享虚拟滚动。先读 AGENTS.md、docs/PLAN.md、docs/STATUS.md、docs/design/INTERACTION_SYSTEM.md、docs/design/LARGE_LISTS.md、docs/design/CONTEXT_ACTIONS.md 和 docs/OVERLAY_SCROLLBAR.md。检查当前改动，保留已有工作。按下列次序实施并验证，不停在方案阶段。

1. 先用合成数据建立可复测的基线，补第 51 条、末项、跨类型导航和过期请求的失败用例。记录现有搜索、传输、渲染和包体成本。
2. 核实 @tanstack/react-virtual 与核心依赖的版本、许可及兼容性，先登记 docs/THIRD_PARTY.md 再安装并更新锁文件。封装共享 Hook，复用现有滚动容器和悬浮滚动条。只接入主页，保留 Emoji 现有网格。
3. 取消主页命令固定总上限，保留收藏、建议、去重和排序。首页保持混合搜索，搜索栏不放计数和分类菜单，不拦截 Mod+P。先限定来源再排名，必要时连续分批。搜索词、请求序号、索引版本共同防止旧结果覆盖。文件混合预览与完整文件搜索分开处理，禁止空查询扫盘。
4. 分离逻辑结果和虚拟行，按稳定 ID 处理键盘、鼠标、四入口动作和弹层。验证屏外定位、分组、计算器动态高度、拖拽、图标懒加载、底栏避让与无障碍。其他页面迁移、窗口管理和无关动作重排留给后续阶段。
5. 执行长列表规范第 4 节、交互规范第 5 节和仓库门禁。运行 cargo test、cargo clippy -- -D warnings、npm run check:all 和 npm run build。用相同条件复测并比较，未达标先定位再优化。更新 docs/STATUS.md，交付变更摘要、前后数据、已通过、失败和待验项。没有原生实测的平台明确待验。遵守仓库删除限制，不打安装包、不提交、不推送。
