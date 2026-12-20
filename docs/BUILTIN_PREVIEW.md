# Flickdash 内建屏测试交接

用户在 DELL U2720QM 主屏看视频。只在 Mac 自带的物理显示器做后台预览。不要改主屏、排列或镜像，不创建虚拟屏，不使用桌面热键、全屏截图、前台激活或鼠标操作。两个屏幕共享键盘焦点。

## 2026-12-20 事故与新的强制规则

- 事故：按旧脚本运行 `bash scripts/preview-builtin.sh`，窗口按几何坐标落在内建屏区域（WindowServer 回读 `(-1116, 278)`，与内建屏 `x=-1512…0` 一致），但用户在 DELL 主屏看到了它。回读显示窗口所在 Space 为 169，而当时当前 Space 是 1——很可能窗口被并入主屏上的全屏 Space（用户在 DELL 上看全屏视频）而显示在主屏。**结论：几何正确不等于用户看不到。**
- 新规则：
  1. `bash scripts/preview-builtin.sh` 默认是 **dry-run**：只计算并打印目标位置，窗口保持隐藏，脚本会断言 `is_on_screen=false`。
  2. 只有加 `--show` 才会调用 `orderFrontRegardless`，且必须在用户明确同意、且不在全屏播放时使用。
  3. 选屏额外要求屏幕名称可识别为内建屏（Built-in / 内建 / 内置 / Liquid Retina…），不再只依赖 CoreGraphics 的 builtin 标志位。
  4. 本轮之后不要再启动任何 release 二进制做“手动采样”；`src-tauri/target/release/flickdash` 曾残留旧预览行为，重新构建前不要运行。
- 事故处理：实例均已 `kill -TERM` 停止，复查无残留 flickdash 进程。此后未再显示任何窗口。

## 2026-12-20 晚 复测（用户已允许占用焦点）

- 以 `FLICKDASH_WINDOW_ORIGIN="-1116,278"` + `FLICKDASH_SHOW_ON_START=1` 启动 Release 实例做界面验收：窗口回读 `(-1116, 278)`，位于 Space 169（非 "Main" 的 DELL 显示器 Space），用户未报告窗口出现在主屏。
- 依次验证：输入 `calc`、`1+2*3`，打开设置页，回车复制结果并收起；收起后 20 秒进程仍存活。
- 本次仅验证当时布局。显式原点无法保证跨 Space 隔离。`scripts/preview-builtin.sh` 保持 dry-run 默认。

## 下个模型从这里开始

1. 在 Flickdash 仓库检查 `git status -sb`、`git diff`、未跟踪文件。读 `AGENTS.md`、`docs/PLAN.md`、`docs/STATUS.md` 第 10 节和最新记录、`docs/THIRD_PARTY.md`。保留工作区，不提交、不推送、不发布。不要复用旧 Test7、Test8 或旧安装包。
2. 确认内建屏处于扩展模式，DELL 为主屏，测试期间保持开盖和显示器连接。运行 `bash scripts/preview-builtin.sh`（dry-run，不显示窗口）。需要本机 Tauri 构建环境、cua-driver 和系统允许的 GUI 会话。脚本构建调试版，用仓库内独立测试目录启动，等到日志出现目标位置后只查询该 PID 的窗口并结束实例。保留测试目录，遵守删除限制。
3. 预览使用 `FLICKDASH_BUILTIN_PREVIEW=1`。通过 CoreGraphics 识别内建、非主、非镜像屏，在隐藏状态下按 AppKit 可用区域居中并回读边界。跳过应用热键注册和主动聚焦。位置不符、无窗口、服务报错或屏幕布局变化时停止，不能改用普通启动或全局热键重试。
4. 核对输出中 Flickdash 的 `is_on_screen` 和 `bounds` 是否完整落在内建屏。坐标随排列变化，禁止硬编码。仅凭进程存在无法判断成功。预览只用于窗口位置检查，不能证明输入、渲染内容或热键正常。
5. 用户看剧期间可以跑无界面的 Rust 和前端测试。等用户明确允许占用焦点后，再测全局热键、中文输入、Esc、快捷键冲突与恢复。每轮更新 `docs/STATUS.md`，明确标注待验项。

## 运行时强制内建屏：`FLICKDASH_WINDOW_BUILTIN=1`

- 与 dry-run 预览不同，这是给**正常启动/测试**用的运行时开关：每次 `show_window` 前调用 `place_on_builtin_if_requested`，通过 CoreGraphics 识别内建屏（名称含 Built-in/内建/内置/Liquid Retina 且非主、非镜像）并把窗口居中放进其可见区域。
- 识别不到内建屏或窗口放不下时，**拒绝显示**（日志 `refusing to show the window`），绝不退回主屏。窗口在其它 Space 时，`cua-driver list_windows` 可能看不到，但 `screencapture -x -l <id>` 仍可截取。
- 这个开关只检查几何位置，不能证明窗口属于内建屏当前 Space。无法动态确认 Space 时跳过可见测试。

## `scripts/latency-run.sh` 的安全约束

- 仅 macOS；必须 `FLICKDASH_TEST_CONFIRM=1` 才运行，否则拒绝。
- 强制 `FLICKDASH_WINDOW_BUILTIN=1`，并在采样前校验日志出现 `panel placed on built-in display`，否则中止、不出样本。
- 用 `FLICKDASH_TEST_TRIGGER` 文件触发器模拟切换。
- 脚本尚未验证 Space。要求显示器隔离时，请保持隐藏预览。不要改主屏、排列或镜像，不建虚拟屏，不全桌面截图。

### 2026-12-20 计数重写（M1.1）

- 采样不再混计：预热（第一次显示，用于确认内建屏定位）单独一行报告，不进统计。
- 每次触发前先建立基线（当前显示数、报告数），再等本次显示与本次报告，迟到的旧报告不会被算到下一次。
- 报告按**显示编号**配对：Rust 侧在 `window shown (show N)`、`ready in … for show N`、`input did not become ready for show N` 和延迟日志文件里都带同一个编号，脚本按编号一一配对，不再按日志顺序猜。
- 超时（该编号没有任何报告）与输入未就绪分别单列，不计入有效样本。
- 请求次数与收到的样本数不符（30 次请求收到 31 或 32 条）、编号重复、出现未请求的编号：整轮作废，不发布统计。
- 新增 `bash scripts/latency-run.sh --self-test`：用合成日志跑「正常轮 / 作废轮 / 超时轮 / 输入未就绪轮」四种情形，不显示任何窗口。本轮自检退出码 0。
- 触发器口径仍不等于真实物理热键：后者缺条件时记待验，两者分别报告。

### 2026-12-20 动态 Space 守卫（M1.1 追加）

- 新增 `scripts/display-guard.m`（编译产物在 `src-tauri/target/tools/`）与包装脚本 `scripts/display-guard.sh`：直接读 WindowServer 的显示器列表、每个显示器的 Space 与当前 Space、活动 Space，以及覆盖整屏的窗口（全屏检测）。可用 `display-guard.sh --pid <pid>` 回读某个进程所有窗口的 Space。只读，不显示任何东西。
- 新增 `scripts/visible-guard.sh`：把上述事实折成两档结论。`mode=visible-on-builtin`＝用户正在看内建屏，面板只显示在内建屏上（可测量、可截图）；`mode=hidden-on-builtin`＝用户在看别的显示器，面板落在内建屏 Space、不被合成，用户看不到也测不到。凡找不到内建屏、内建屏为主屏、镜像、主屏存在全屏窗口，一律拒绝。
- `scripts/latency-run.sh` 与 `scripts/capture-panel.sh` 已接入守卫：前者还要求 `visible-on-builtin`（否则就绪永远等不到），显示后回读窗口自身 Space，必须落在内建屏 Space 且不在主屏任何 Space，越界立即终止。
- 实测：面板窗口 `layer=5 bounds=-1116,278,720,461 spaces=169`，内建屏 Space 169、主屏 Space 1、无全屏窗口。`hidden-on-builtin` 下 WebView 不被合成：rAF 不触发、输入框拿不到焦点、`screencapture -l` 报 `could not create image from window`。因此可见测量与截图的前提是**内建屏为当前活动显示器**（用户点一下内建屏）。
- 守卫同时回读 `active=` / `asleep=`：本机排查时两块屏幕均为 `asleep=1 active=0`（系统休眠，无人在场），此时任何窗口都不会被合成，守卫直接以 `the built-in display is asleep` 拒绝显示。屏幕唤醒后重新运行 `scripts/visible-guard.sh` 即可，无需改动显示器配置。

### 2026-12-20 收尾：屏幕休眠、临时唤醒与最终实测

- 用户以为内建屏已设为不熄，但 `pmset -g assertions` 显示 Amphetamine 只持 `PreventUserIdleSystemSleep`（系统不睡），没有 `PreventUserIdleDisplaySleep`；`pmset -g` 为 `sleep 0`、`displaysleep 30`。所以灯还是会在 30 分钟后熄。
- 临时办法：`caffeinate -d -u -t 3600`（`-d` 持 `PreventUserIdleDisplaySleep`，`-u` 同时声明用户活动；`-t` 到点自动退出）。它不改任何系统设置，退出后恢复原 `displaysleep`。用户侧也可在 Amphetamine 取消「Allow display to sleep」或新建带 Prevent Display Sleep 的会话。`pmset displaysleep 0` 属于改系统设置，本轮未用。
- 唤醒后 `display-guard.sh` 回读 `display=1 … active=1 asleep=0`、`display=3 … active=1 asleep=0`，`visible-guard.sh` 输出 `mode=visible-on-builtin`，此时 `latency-run.sh` 与 `capture-panel.sh` 可直接运行。
- 另有一个与休眠无关的显示顺序问题：`show_window` 原先先 `activate_self()` 再 `window.show()`，激活落在没有可见窗口的应用上，面板留在内建屏 Space 169 却不成为活动 Space，WebView 依旧不被合成（30/30「not reported」）。改为先 `window.show()` → `activate_self()` → `set_focus()` 后恢复 30/30。此后所有呼出延迟采样与截图均用该版本 Release。
- 安全约束不变：`FLICKDASH_WINDOW_BUILTIN=1` 只保证几何；可见性的判据仍是守卫的 Space 回读 + 显示后窗口 `spaces=` 复核。测试期间未改显示器排列/镜像，未向 DELL 主屏显示任何窗口。
