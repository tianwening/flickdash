# 原生能力隔离与崩溃降级

原生代码造成的 `SIGSEGV` / `SIGBUS`、Objective-C 异常、驱动或系统框架崩溃，**不是** Rust `panic`，`catch_unwind`、全局 panic hook、`spawn_blocking` 都接不住，进程会直接死亡。要让一个功能出问题时「只报错、不带走主程序」，唯一可靠的边界是**独立进程**。

## 强约束

1. **高风险原生能力必须走 helper 子进程。** 包括但不限于：屏幕捕获 / 覆盖层、全局输入钩子、无障碍自动化、OCR / 编解码、厂商 SDK、任何持有 `unsafe` FFI 或需要手工 retain/release 的功能。helper 复用主程序可执行文件，在 `tauri::generate_context!` 之前识别专用参数并直接退出主流程；主进程只负责启动、限时等待、解析严格协议和写剪贴板等轻量动作。
2. **主进程只做受控消费。** 主进程不得直接调用该功能的原生 `Session` / `Overlay` / `unsafe` API。协议必须版本化并只接受白名单消息、格式枚举、错误码和经过校验的颜色值；像素、窗口句柄与原生对象不跨进程。未知字段、非法值或畸形输出一律按 `error.<域>.helper_failed` 处理。
3. **崩溃 / 超时 / 非法输出都要降级。** helper 非零退出、被信号杀死、超时、输出缺失或畸形时：终止并回收子进程，恢复主面板，发稳定错误码通知；主进程继续存活。主程序退出时也要清理仍存活的 helper。不得无限自动重启，也不得静默吞掉失败。
4. **主进程 `unsafe` 白名单。** `src-tauri/src/` 只允许已评审的 `lib.rs`、`high_refresh.rs`、`webview_suspend.rs` 中的既有 `unsafe`。新增 `unsafe`、`extern` 或原生 FFI 前，先迁到 helper 或经评审后更新 `scripts/check-native-safety.mjs` 白名单，并在 `docs/STATUS.md` 记录原因。
5. **FFI 所有权纪律。** Cocoa / CoreFoundation / CoreMedia 严格区分 Create/Copy（+1）与 Get（+0）。回调参数默认借用，只在回调内 `Retained::retain` 后再把所有权交给等待线程；不得对 +0 对象 `CFRelease` / `Retained::from_raw`；不得在回调池外释放借用对象。每处 `unsafe` 都应写明调用契约。
6. **Release 使用 unwind。** `[profile.release]` 固定 `panic = "unwind"`，后台 worker 的 panic 只结束当前任务；helper 的 worker 外层再包 `catch_unwind`，确保能输出稳定错误码并请求主循环退出。

## 验收清单

- 独立探针连续多轮 `start` / 采样 / `stop` 不崩溃，且能正常退出。
- 故障注入：让 helper 被信号杀死、立即退出、输出非法协议、超时，父进程都必须存活并得到 `helper_failed`（Rust 单测 `a_crashing_helper_becomes_a_stable_error_without_taking_the_parent_down` 与协议测试覆盖解析与等待逻辑）。
- 实窗验证：权限拒绝、用户取消、正常取色、右键取消、helper 启动失败、helper 运行中被杀，主面板都能恢复或保持可用，错误文案已同步 `zh-CN` 与 `en-US`。
- 至少用 Release 配置复测一次；macOS 与 Windows 分别记录「已通过 / 待验」。

## 现有落地：全局取色器

- `src-tauri/src/color_picker.rs`：主进程侧，只读取格式、界面语言与最近颜色列表，启动 `--flickdash-color-picker-helper`、限时 480 秒、逐条校验版本化 JSON 协议（v2）、写剪贴板并回执、剪贴板成功后保存格式与最近颜色、失败恢复面板并发通知。像素、冻结帧与原生窗口句柄不跨进程。
- `src-tauri/src/color_picker_helper.rs`：helper 进程侧，先启动捕获再请求主线程显示通用覆盖层、运行纯状态机，并处理 `Space` 冻结 / 恢复与 `Tab` 最近颜色循环；在工作线程外层用 `catch_unwind` 收口。只有主进程真实写完剪贴板并回执后，HUD 才进入成功态。
- `src-tauri/crates/platform/src/screen_capture/`：可复用的局部屏幕采样、设备像素坐标、跨屏切换、指针逐像素移动，以及 `freeze` / `resume` / `is_frozen` 冻结帧捕获与 `crop_frozen` 裁剪；半径由消费者传入；不包含颜色或取色 UI。冻结帧只驻留 helper 内存。
- `src-tauri/crates/platform/src/screen_overlay/`：可复用的全屏透明事件层、视觉卡片、数据驱动场景、显式焦点交还与 `Space` / `Tab` 物理键映射；当前取色器用它接收并消费真实键鼠事件，后续原生放大镜可复用同一层。
- Windows helper 在创建捕获 / 覆盖层前幂等开启 Per-Monitor-V2 DPI 感知，坐标与指针移动统一使用物理设备像素；覆盖层消息线程调用 `ImmDisableIME`，避免中文输入法吞掉取色的字母与方向键。两者都只位于 helper 可使用的平台层，主进程无新增 `unsafe`。
- `flickdash-core::color_picker`：纯格式、输入结果、冻结 / 最近颜色预览和提交状态机，平台层不自行决定取色业务规则。
- `npm run check:native-safety`：校验 Release profile、父侧零 `unsafe`、color-picker / Windows Search / PDFKit / OCR / 视频缩略图 helper 早期入口与退出清理、helper `catch_unwind`、主进程禁止直调进程内 PDFKit 或静态链接 Vision/CoreML、主进程 `unsafe` 白名单。

## 现有落地：原生文档解析、OCR 与视频缩略图隔离

- `src-tauri/crates/platform/src/file_text.rs`：macOS 的 PDF 正文提取通过 `--flickdash-pdf-text-helper` 隔离到独立子进程（在 `src-tauri/src/lib.rs` 的 `tauri::generate_context!` 之前提前拦截退出，主程序退出时通过 `shutdown_pdf_text_helper()` 清理）；`extract_pdf_text_in_process` 保持模块私有，主进程只能经 `PdfTextSession` 使用版本化二进制帧协议（v1）按需惰性拉起 helper。
- `src-tauri/crates/platform/src/screenshot_ocr.rs`：macOS 截图 OCR 通过 `--flickdash-ocr-helper` 隔离到独立子进程（Windows 侧已通过管道调用独立 `tesseract.exe`）；移除主进程对 `Vision` / `CoreML` 的静态链接，改为 helper 进程内按需 `NSBundle` 动态加载，经版本化二进制帧协议（v1）+ 独立读写线程传输有界图像字节（≤ 20 MiB），单图 20 秒超时、每 32 张自动退出回收 Vision/CoreML 内存、连续 3 次异常熔断，主程序退出时通过 `shutdown_ocr_helper()` 清理。
- `src-tauri/crates/platform/src/thumbnails.rs`：macOS（AVFoundation / CoreMedia / CoreGraphics）与 Windows（COM `IShellItemImageFactory` 第三方 Shell 缩略图扩展）视频抽帧统一通过 `--flickdash-thumbnail-helper` 一次性隔离进程执行，版本化二进制帧协议（v1）严格校验宽高与 RGBA 字节上限（≤ 1024×1024），10 秒硬超时，单次解码完立即退出归还内存，主程序退出时通过 `shutdown_thumbnail_helper()` 清理。
- 降级与验证边界：所有解析类 helper 均在 `tauri::generate_context!` 之前早期退出，外层包 `catch_unwind`，崩溃（如 `SIGBUS`）/ 超时 / 畸形输出均由父进程终止并回收子进程且安全降级为空结果，主进程继续存活；单测覆盖协议往返、畸形帧拒绝、信号崩溃、超时/取消立杀与熔断恢复。
- `src-tauri/crates/platform/src/file_contents.rs`：Windows Search COM / OLE DB 查询经 `--flickdash-wsearch-helper` 隔离到独立子进程，限时 12 秒并限制输出字节上限；macOS `NSMetadataQuery` 为系统 Foundation 异步查询回调（带 `catch_unwind`、超时与取消，失败回退 `mdfind`），已评审留在平台层。
