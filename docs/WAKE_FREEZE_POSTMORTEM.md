# 唤醒后卡住 / 无响应排查与历史汇总

本文件汇总 Flickdash 在 macOS 真机上历次「唤醒后卡住、无响应、收不起/呼不出、焦点异常」的排查记录、现场证据与标准排查流程。下次再出现类似现象时，直接按文末清单逐层定位。

## 1. 本次现场（2026-12-23 17:36）

- **现象**：按热键唤醒后，启动器面板停在主列表画面（搜索框显示「搜索应用、命令或输入计算式」，选中「窗口布局预览」），界面卡住无法正常交互。
- **现场进程**：
  - `target/debug/flickdash`（PID `80817`，17:29 启动，CPU `0.0%`）
  - `com.apple.WebKit.WebContent`（PID `81060`，17:29 启动，CPU `0.0%`）
  - `com.apple.WebKit.GPU`（PID `81059`，17:29 启动，CPU `0.0%`）
  - `vite`（PID `78964`）/ `tauri dev`（PID `78822`）
- **主线程采样（`sample 80817 1`）**：
  - 采样文件：`/tmp/flickdash_2026-12-23_173645_1zjT.sample.txt`
  - 主线程 `com.apple.main-thread`：正常停在 `-[NSApplication run]` → `_DPSNextEvent` → `__CFRunLoopRun` → `mach_msg2_trap`，**没有死锁，也没有阻塞在业务代码**。
  - `start_clipboard_watcher` 线程：正常停在 `std::thread::sleep` → `__semwait_signal`。
  - `WebCore: Scrolling` / `com.apple.NSEventThread`：均正常等待事件。
- **直接结论**：
  - 这次**不是** Rust 互斥锁死锁，**不是**主线程同步提取图标阻塞，**不是** WebKit JS 死循环。
  - 问题集中在 **面板显示/隐藏/焦点状态机（`NSPanel` + `tao` `window` + `WindowEvent::Focused` 混用）**。

### 代码层已发现的可疑点（`src-tauri/src/lib.rs`）

1. **`show_window` 混用了 `panel.show_and_make_key()` 与 `window.set_focus()`**：
   - `src-tauri/src/lib.rs` 在 macOS 分支调用 `panel.show_and_make_key()` 后，紧接着又调用了 `window.set_focus()`。`tao` 的 `set_focus()` 按普通 `NSWindow` 语义处理，在 `NonactivatingPanel` 子类上容易与 `NSPanel` 的 key-window 状态打架。
2. **`hide_window` 与 `toggle_window` 仍只读/调 `window` 而不是 `panel`**：
   - `hide_window` 只调 `window.hide()`，没有对称地走 `panel` 隐藏。
   - `toggle_window` 用 `window.is_visible()` / `window.is_focused()` 判断是否隐藏，而 `NonactivatingPanel` 的真实状态在 `panel.is_visible()` / `panel.as_panel().isKeyWindow()`。两者不一致时，按热键可能进入错误分支。
3. **`should_dismiss_on_blur` 在 `NonactivatingPanel` 下的语义偏差**：
   - `src-tauri/crates/platform/src/macos.rs` 中 `should_dismiss_on_blur` 通过 `NSWorkspace::sharedWorkspace().frontmostApplication().activationPolicy() == Regular` 判断是否切换到了外部常规应用。
   - 但因为 Flickdash 已改为 `NonactivatingPanel`，呼出期间前台应用**本来就是**上一个 `Regular` 应用（如 Ghostty、微信）。一旦发生任何失焦事件（且过了 `BLUR_GRACE`），都会被判定为「切换到常规应用」而触发隐藏，或者把 `focused_since_show` 置为 `false` 导致状态漂移。

---

## 2. 历史同类问题总表

| 日期 | 现象 | 根因 | 修复 | 状态 |
| --- | --- | --- | --- | --- |
| 2026-12-20 | 呼出一次后再也收不起/呼不出，延迟采集 20 次仅 1 个样本、单次卡 3 秒 | `command_icon` 为同步 Tauri 命令，在主线程用 AppKit（`NSWorkspace` → TIFF → PNG）提取图标，阻塞事件循环，导致 `hide/show` 闭包积压（`sample` 证实） | 改为 `async fn` + `tauri::async_runtime::spawn_blocking` 移出主线程，并加 `IconCache`（并发上限 4） | 已修复（延迟脚本恢复 30/30） |
| 2026-12-20 | 清空搜索历史后界面永久卡住 | `activate` 的 `clear-history` 分支持有 `state.store` 锁时调用 `record_use`，后者再次加同一把不可重入锁，形成死锁 | 先释放 `store` 锁再调用 `record_use` | 已修复 |
| 2026-12-20 | 面板收起后进程静默退出，热键随之失效（PID 变化/失焦后消失） | 普通窗口应用在隐藏唯一窗口后被 macOS 静默结束（无 `ExitRequested`、无崩溃报告） | `ActivationPolicy::Accessory` + `disableSuddenTermination()` + 拦截 `CloseRequested` | 已修复 |
| 2026-12-20 | 呼出后立刻自动关闭（失焦误隐藏） | 激活竞态中先收到 `Focused(false)`，原生层直接 `hide_window` | 增加 `focused_since_show` 与 `BLUR_GRACE`：仅本次显示真正获得过焦点后，才把失焦当作切走 | 已修复 |
| 2026-12-20 | 唤醒后 30/30 全部 `not reported`，面板可见但 WebView 不合成 | 1) 先 `activate_self()` 再 `window.show()`，激活时无可见窗口，面板不进入活动 Space；2) 显示器实际处于 `asleep=1 active=0` | 改为先 `window.show()` → `activate_self()` → `set_focus()`；测试期用 `caffeinate -d -u` 保持屏幕唤醒 | 已修复 |
| 2026-12-20 | 所有图标请求永久挂起，界面只有占位字母 | `IconCache::subscribe` 对首次请求也返回 receiver，无人执行提取 | 首次请求返回 `None` 交给调用方提取，后续请求才等待 | 已修复 |
| 2026-12-20 | 冷启动偶尔不聚焦、不上报就绪、不加载图标 | `launcher://shown` 在 WebView 装好事件监听前发出而丢失 | 新增 `shown_generation` 命令，前端订阅完成后补查当前显示编号并走同一 `handleShown` | 已修复 |
| 2026-12-23 | 呼出时后面应用失焦、面板圆角外有直角灰框 | 普通 `NSWindow` 加 `NonactivatingPanel` style mask 无效；窗口阴影未关闭 | 引入 `tauri-nspanel` 2.1.1 子类化为真实 `NSPanel`，`tauri.conf.json` 设置 `"shadow": false` | 已修复（待与焦点问题联合复测） |
| 2026-12-23 | 唤醒后只能显示，鼠标不聚焦、上下键和 `⌘K` 无反应（17:58 复现） | 工作区改为只调 `panel.show_and_make_key()`，去掉了 `window.set_focus()`，且 `FlickdashPanel` 保留 `becomes_key_only_if_needed: true`，导致 `WKWebView` 未拿到键盘焦点 | 保留 `panel` 的显示/隐藏/可见性判断，在 `show_window` 补回 `window.set_focus()`，并将 `becomes_key_only_if_needed` 设为 `false` | 已修复（待真机复测） |

## 1.1 再次复现与修复（2026-12-23 17:58）

- **现象**：按热键能唤醒面板并停在主列表，但鼠标无聚焦、上下方向键无反应、`⌘K` 无反应。
- **现场进程与采样**：
  - `target/debug/flickdash`（PID `83817`，17:40 启动，CPU `0.0%`，内存约 37 MB）：`sample 83817 1` 显示主线程停在 `-[NSApplication run]` → `mach_msg2_trap`，剪贴板监听线程正常 `sleep`，tokio worker 正常 `park`，**无死锁、无阻塞**。
  - `com.apple.WebKit.WebContent`（PID `84239`，17:40 启动，CPU `0.0%`，内存约 155 MB）：`sample 84239 1` 显示主线程同样空闲在 `mach_msg2_trap`，**无 JS 死循环**。
  - 排查中发现 `~/Library/Logs/DiagnosticReports/flickdash-2026-12-23-152014.ips`，那是 15:20 另一次启动（PID `40924`，`SIGABRT`）的历史崩溃日志，与本次 17:40 启动的进程无关。
- **根因核对（对照 `git diff src-tauri/src/lib.rs`）**：
  - 17:36 记录之后的未提交改动其实已将 `hide_window` 与 `toggle_window` 切到 `panel` 接口；
  - 但该次改动在 `show_window` 中删掉了 `window.set_focus()`，只保留了 `panel.show_and_make_key()`，且 `FlickdashPanel` 仍配置 `becomes_key_only_if_needed: true`；
  - 在 macOS `NSPanel` 上，仅调用 `panel.show_and_make_key()` 不会稳定把键盘焦点交给 `WKWebView`（此前提交 `a8a5899` 的说明也明确记录过这一点），导致面板可见但所有键盘与交互无响应。
- **本次修复**：
  1. `src-tauri/src/lib.rs`：`FlickdashPanel` 中将 `becomes_key_only_if_needed` 从 `true` 改为 `false`。
  2. `src-tauri/src/lib.rs`：`show_window` 的 macOS 分支在 `panel.show_and_make_key()` 后补回 `let _ = window.set_focus();`。
  3. 保留 `hide_window` / `toggle_window` 对 `panel` 的统一调用，避免状态混用。

## 1.2 切换语言与暗色模式后再次复现（2026-12-23 18:09）

- **现象**：完整重启 `npm run app:dev`（PID `90208`，18:05 启动）后，切换了语言（`en-US`）和暗色模式，再唤醒面板时又出现无响应（界面已渲染为英文 + 深色模式主列表）。
- **现场进程**：
  - `target/debug/flickdash`（PID `90208`，18:05 启动，采样时 CPU `9.2%`，内存约 77 MB）。
- **已定位的关联路径**：
  - 切换主题/暗色模式时会调用 Rust 命令 `panel_material_apply`（`src-tauri/src/commands.rs:1261`），进而执行 `crate::material::apply(&app, requested, color)` 修改原生窗口材质/背景。
  - 下一步重点排查：`panel_material_apply` 在 `NSPanel` 上调用后是否重置了窗口层级、first responder 或 `isKeyWindow` 状态，以及为何复现时 CPU 停留在 `9.2%`。
- **状态**：已留档，待进一步抓取 `sample 90208` 与检查 `src-tauri/src/material.rs`。

## 1.3 第 1 次能用、第 2 次起键盘完全失灵（2026-12-23 19:58）· 已定位根因

- **现象**：完整重启 `npm run app:dev` 后，**第 1 次**按热键呼出面板完全正常（`ready in 211.4 ms`，图标正常加载）；从**第 2 次**开始，面板能显示、`isKeyWindow=true`、也能收到 `Focused(true)`，但**键盘与鼠标点击都无任何反应**，界面停在主列表。
- **现场日志**（`FLICKDASH_DEBUG=1 npm run app:dev 2>&1 | tee /tmp/flickdash-debug.log`）：
  ```
  flickdash: window shown (show 1)
  flickdash: debug panel key=false visible=true
  flickdash: run event WindowEvent { label: "main", event: Focused(true) }
  flickdash: ready in 211.4 ms (focus after 14.1 ms) for show 1
  ...
  flickdash: global shortcut pressed
  flickdash: window shown (show 2)
  flickdash: debug panel key=true visible=true
  flickdash: run event WindowEvent { label: "main", event: Focused(true) }
  flickdash: input did not become ready for show 2
  ```
  即：**原生面板正常成为 key window，但前端输入框拿不到焦点**（`input did not become ready`）。
- **根因（读 wry / tao / tauri-nspanel 源码确认，非猜测）**：
  1. `wry` 的 macOS 实现把 `WKWebView` 放进自建的 `WryWebViewParent` 容器，`setContentView(parent_view)`，并且**只在窗口创建时**（`attributes.visible && attributes.focused`）调用一次 `makeFirstResponder(webview)`。→ **第 1 次呼出能用的唯一原因**。
  2. 面板隐藏后 `WKWebView` 交出第一响应者，之后**没有任何代码再把它设回去**：
     - `tao` 的 `Window::set_focus()`（macOS）只做 `makeKeyAndOrderFront` + `activateIgnoringOtherApps`，**完全没有 `makeFirstResponder`**；
     - `tauri-nspanel` 的 `show_and_make_key()` 虽然调了 `makeFirstResponder`，但 (a) 传的是 **contentView（wry 的父容器，不是 `WKWebView`）**，(b) **在 `orderFrontRegardless` / `makeKeyWindow` 之前调用**，顺序颠倒必然失败。
  3. 结论：**第 2 次起 `WKWebView` 永远不是第一响应者**，键盘事件自然全部丢失。
- **本次修复**（`src-tauri/src/lib.rs`）：
  1. 新增 `focus_webview_first_responder()`：通过 Tauri 官方 `WebviewWindow::with_webview` 拿到真正的 `WKWebView` 与其 `NSWindow`，在**面板成为 key 之后**调用 `makeFirstResponder`。
  2. 新增 `focus_webview_with_retry()`：立即尝试一次，并在 **40 / 120 / 300 ms** 后重试——因为 `activateIgnoringOtherApps` 是异步的，应用激活完成时可能把第一响应者抢回给旧窗口，最后一次尝试必须落在激活稳定之后。
  3. 调试日志新增 `webview first responder accepted=… current=…`，可直接看到当前第一响应者是谁（应为 `WKWebView`）。
- **与前端探针的配合**：前端 `src/hooks/useLauncher.ts` 已有 0 / 16 / 40 ms 三次 `input.focus()`，`src/ready.ts` 的探针预算为 12 帧（约 200 ms），足以覆盖原生的最坏落位（≤300 ms 的极端重试仍在下一轮探针内生效）。
- **风险评估**：改动是**纯增量**的——只在面板已经显示并成为 key 之后追加一次「把键盘交给 web view」的动作，不改动 show / hide / blur / keep-alive 逻辑、不改动 `NSPanel` 的 nonactivating 语义、不改动窗口层级与样式。若 `makeFirstResponder` 失败，行为与修复前完全一致（不会更差）。
- **状态**：已通过 `cargo clippy --workspace --all-targets -- -D warnings` 与 `cargo test --workspace`（608 passed）。**待真机复测**（第 2、3 次呼出是否可输入）。

---

## 3. 下次复现时的标准排查清单

遇到「唤醒后卡住 / 无响应 / 键盘没反应 / 关不掉」时，**先别急着重启或杀进程**，按下面 5 步采集现场：

1. **看进程是否还在、CPU 是否异常**
   ```bash
   ps aux | grep -i -E "flickdash|WebKit\.WebContent|WebKit\.GPU" | grep -v grep
   ```
   - 如果 `flickdash` 不在了 → 查「静默退出 / `ActivationPolicy` / 崩溃报告」。
   - 如果 `flickdash` CPU 飙高 → 主线程或后台线程死循环，直接跳第 2 步。
   - 如果 `WebContent` CPU 飙高 → 前端 React / JS 死循环或重渲染风暴。
   - 如果都为 `0.0%` → 大概率是死锁（第 2 步可确认）或 `NSPanel` 焦点/事件路由卡住（第 3–4 步确认）。

2. **抓主进程线程栈（1 秒）**
   ```bash
   sample <PID> 1 -mayDie
   ```
   - 主线程停在 `mach_msg2_trap`（`-[NSApplication run]`）：主线程**没卡死**，排除 AppKit 阻塞和 Rust 死锁。
   - 主线程停在 `pthread_mutex_lock` / `std::sync::Mutex::lock`：Rust 死锁，顺着调用栈查重复加锁。
   - 主线程停在 `NSWorkspace` / `TIFF` / 图标 / 文件 IO：阻塞操作误放主线程，移入 `spawn_blocking`。

3. **检查面板 `NSPanel` 与 `tao` 状态是否一致**
   - 用 `FLICKDASH_DEBUG=1` 启动时，观察每次显示/隐藏/失焦输出的：
     - `panel.as_panel().isKeyWindow()`
     - `panel.is_visible()`
     - `window.is_visible()` / `window.is_focused()`
     - `focused_since_show` 与 `keep_alive`
   - 如果 `visible=true` 但 `isKeyWindow=false`：说明面板显示了但没拿到键盘焦点。

4. **检查系统显示器与 Space 状态**
   - 屏幕休眠（`asleep=1 active=0`）时 WindowServer 不合成 WebView，表现为全超时。
   - 检查命令：`pmset -g`、`scripts/display-guard.sh`、`scripts/visible-guard.sh`。

5. **区分前端白屏 / 热更新失配**
   - Dev 模式下改了 React Hook 数量会触发 Fast Refresh 失配（需重启 `npm run app:dev`）。
   - 子视图崩溃会被 `src/components/ErrorBoundary.tsx` 拦截，不会导致主线程卡死。

---

## 4. 彻底修复建议（下一步）

1. **统一 macOS 面板 API**：在 `src-tauri/src/lib.rs` 中，macOS 分支的显示、隐藏、可见性判断、焦点判断尽量全部走 `panel`（`tauri_nspanel`），不要与 `window.is_visible()` / `window.is_focused()` / `window.set_focus()` 混用。
2. **修正 `should_dismiss_on_blur` 判定**：既然 Flickdash 已是 `NonactivatingPanel`，不要只用 `frontmostApplication().activationPolicy() == Regular` 当作「用户切走了」的唯一依据（因为呼出时前台应用本来就是 `Regular`）。需要结合鼠标点击、`resignKey` / `didResignKeyNotification` 和显式的应用切换信号来判定。
3. **保留轻量诊断日志**：在 `FLICKDASH_DEBUG=1` 下统一打印 `show` / `hide` / `toggle` / `blur` 时的 `generation`、`panel_visible`、`panel_key`、`focused_since_show` 与 `keep_alive`，复现时一眼能看出卡在哪个状态。
