# 并发执行提示词（可复用）

本文件是给编码代理的开工提示词。复制「提示词正文」一节即可使用。任务清单见 [NEXT_TASKS.md](NEXT_TASKS.md)。

## 提示词正文

```text
收到本提示词后自主规划并立即执行，直到所有可做项完成或有明确阻塞。无需等我回复。
主控和所有子代理统一使用「常用」Routing Group（group/group）。按当前代码和 STATUS 跳过已完成项。
下方波次仅供参考。遇到共享接口、数据库迁移或同一文件时串行执行，尤其 C3 与 D2 都涉及 useLauncher。
派发前向每个代理明确传达全部仓库约束。禁止写 /tmp 等仓库外路径，禁止测试自动递归清理或删除目录。
不能安全执行的步骤标为待验并继续其他项。最终只需一份合并报告，不要求逐项人工确认。

你在 /Users/jerry/Project/flickdash 工作。先读 AGENTS.md、docs/PLAN.md、docs/STATUS.md（重点第 9–11 节）、
docs/ACCEPTANCE.md、docs/NEXT_TASKS.md，再开工。Tinycast 只读，禁止写入。

目标：按 docs/NEXT_TASKS.md 推进，只做不需要人工按键、不显示窗口、不抢焦点的机器可验证任务。

并发要求：
- 允许你自己规划波次并创建多个子代理并发执行，模型用 group/group（常用路由组），fork_context 不必开。
- 并发的前提是写集合互不重叠。按文件划分，不按任务编号划分：同一个文件在一个波次里只能有一个代理能写。
- 共享文件必须串行或交给主控：src-tauri/crates/core/src/lib.rs、src-tauri/crates/platform/src/lib.rs、
  src-tauri/src/lib.rs、package.json、.github/workflows/ci.yml、docs/*。新增 core/platform 模块会改 lib.rs，
  这类任务放同一波次里由一个代理做，或推到下一波。
- 每个代理只在自己的 fork 工作区改文件，最终回答里列出改动文件的绝对路径、每条验收命令与退出码、
  以及没做完的部分和原因。
- 多个代理同时跑 cargo 会争 target 目录锁，属正常等待；不要让代理去删 target 或改 CARGO_TARGET_DIR。
- 主控（你）负责：波次划分、集成、跑全量验收、统一改共享文件、更新文档、最后汇总。

硬性约束（对每个子代理同样生效）：
- 只在本仓库写文件；临时数据放 src-tauri/target/ 下本次新建目录。
- 不提交、不推送、不建分支、不改历史、不发布。
- 删除只能一次一个明确路径的普通文件；禁止 rm -rf、rm -r、通配符删除、find -delete、xargs rm、删目录。
- 测试只用合成数据与临时目录；任何实例都显式传 FLICKDASH_DATA_DIR 与 FLICKDASH_CLIPBOARD=memory。
- 新增第三方依赖前先在 docs/THIRD_PARTY.md 登记来源、版本、许可证、用途；默认自写实现。
- 核心业务留在 Rust，系统差异只放 crates/platform，前端不拼 Shell 字符串。
- 不修与本任务无关的既有失败；发现就在汇总里说明。
- 代码风格与既有实现一致，不写无谓注释，不加版权头，不用单字母变量。

每项任务的验收口径：
- Rust：cd src-tauri && cargo test --workspace --offline && cargo clippy --workspace --all-targets --offline -- -D warnings
- Windows 目标：cargo clippy -p flickdash-platform --target x86_64-pc-windows-msvc --offline -- -D warnings
- 前端：npm test && npm run typecheck && npm run build
- 运行时：npm run runtime:build && node plugin-runtime/test/smoke.mjs
- 基线（不得回退）：cargo test 131 项（core 103 / app 25 / platform 3）、npm test 21 项、git diff --check 干净。
- 安全类任务必须用计数器证明「非法输入零次调用系统打开器」，参照 crates/core/src/link.rs 的既有测试写法。
- 性能类改动必须跑 cargo test --release -p flickdash-core search_latency_over_ten_thousand_entries 并确认预算内。

波次建议（可按实际冲突调整，但必须保证写集合互斥）：
- 第 1 波（5 个代理并发）：
  P1 = A1（capabilities.rs + src/plugin.rs）
  P2 = A4 + A5（storage.rs + store.rs）
  P3 = A3（src/node.rs）
  P4 = B1 + B4（platform crate 全部：windows.rs、macos.rs、新增 paths.rs、platform/lib.rs）
  P5 = D1 + D5 + D4 + E8（新增 src/pluginTree.test.mjs、src/keyboard.test.mjs、
       scripts/contrast-check.mjs、scripts/check-ipc.mjs）
  主控同期做 E1（ci.yml 触发器）、E5（scripts/perf-report.sh）。
- 第 2 波：A2 + B5（core 新增 settings.rs、pinyin.rs，需改 core/lib.rs，由一个代理做）；
  C1 + C2 + C5（plugin-runtime/src/api.js 与 plugin-runtime/test/*）。
- 第 3 波：C6 + C4（core 新增 registry.rs、manifest.rs 偏好解析）；C3（前端 PluginView 与动作面板）；
  B6（src/icons.rs 缓存失效）；D2 + D3（useLauncher 拆分、SettingsView 拆分）。
- 收尾由主控做：E3 rustfmt 全量格式化（单独一次改动，逐文件显式路径，不用通配符）、
  E2 CI 步骤补齐、E6 托盘代码（默认关闭、本轮不启用）、E7 文档同步、全量验收、汇总。

最后交付：
- 中文汇总，按「已完成 / 部分完成 / 失败 / 待验」分组，每条给出改动文件、验收命令与退出码、证据。
- 明确区分代码完成、构建通过、实机通过；没跑过的平台一律标待验。
- 更新 docs/STATUS.md 与 docs/ACCEPTANCE.md，并把 NEXT_TASKS.md 里已完成项标注结果。
- 不提交、不推送，把 git status 结果附在汇总末尾。
```

## 写集合划分速查

| 波次 | 代理 | 独占可写文件 |
| --- | --- | --- |
| 1 | P1 | `src-tauri/crates/core/src/capabilities.rs`、`src-tauri/src/plugin.rs` |
| 1 | P2 | `src-tauri/crates/core/src/storage.rs`、`src-tauri/crates/core/src/store.rs` |
| 1 | P3 | `src-tauri/src/node.rs` |
| 1 | P4 | `src-tauri/crates/platform/src/{lib.rs,windows.rs,macos.rs,paths.rs}` |
| 1 | P5 | `src/pluginTree.test.mjs`、`src/keyboard.test.mjs`、`scripts/contrast-check.mjs`、`scripts/check-ipc.mjs` |
| 1 | 主控 | `.github/workflows/ci.yml`、`scripts/perf-report.sh` |
| 2 | P6 | `src-tauri/crates/core/src/{lib.rs,settings.rs,pinyin.rs,index.rs}` |
| 2 | P7 | `plugin-runtime/src/api.js`、`plugin-runtime/src/reconciler.js`、`plugin-runtime/test/*` |
| 3 | P8 | `src-tauri/crates/core/src/{registry.rs,manifest.rs}`、`src-tauri/src/state.rs` |
| 3 | P9 | `src/components/PluginView.tsx`、`src/pluginTree.ts`、`src/hooks/useLauncher.ts` |
| 3 | P10 | `src-tauri/src/icons.rs`、`src/components/SettingsView.tsx` 及 `src/components/settings/*` |
| 收尾 | 主控 | 全部 `*.rs`（仅格式化）、`package.json`、`docs/*` |
