# Flickdash 跨平台全局取色器可行性评估

2026-12-29 · 源码与技术调研 · Flickdash 基线 `e311821` 及当时的本地工作树

## 1. 结论与首版范围

**建议进入双端 PoC。** 把取色器做成内置命令，复用搜索、命令快捷键、偏好与剪贴板。Windows 先测可复用 DIB 的 GDI 小区域采样。macOS 先测仅在会话内开启的 ScreenCaptureKit，比较移动裁剪区与单屏 GPU 缓存两条路径。放大镜和输入由轻量原生覆盖层处理，Tauri 保留启动器与设置。纯 Rust 核心留在 `flickdash-core`，后续 GPUI 可复用会话、颜色和坐标契约。

**P0 发布条件**为双端通过实时采样和覆盖层自捕获测试。首版包括主页搜索、可用的全局快捷键入口、实时中心像素、最近邻放大镜、多屏与混合缩放、左键确认并复制、Esc 取消，以及 HEX、RGB、HSL 三种格式。默认 HEX，可在会话内切换格式。热键优先复用现有的按命令绑定能力，开箱默认组合须经两端冲突测试。覆盖层首版可用高对比固定配色。P1 再加默认格式偏好、完整主题适配、历史、收藏、历史搜索、HSV、OKLCH、RGBA 与转换视图。P2 再评估调色板、图片提色、主辅色、WCAG 对比度、CSS 与渐变。

**首版颜色契约**为当前交互桌面上经系统捕获的合成像素，以 8-bit sRGB 表达。已知 HDR、无法判定色彩解释的输出及受保护内容需要明确处理。macOS 新功能建议从 12.3 起做能力门控，应用仍按现有 11.0 最低版本构建；旧版是否交付系统采样降级由 PoC 决定。若 11–12.2 也必须具备完整 P0，则旧系统可靠性和部署验证属于发布门槛。

本轮核对项目及候选库源码、已发布包、Apple SDK 头文件、官方文档和问题记录。下文涉及性能、颜色误差、权限存续、兼容实窗和包体增量的结论均为设计目标、推算或**待验证**。未实施功能或运行双端 PoC。

## 2. 现有项目如何接入

| 能力 | 当前实现与复用方式 |
| --- | --- |
| Rust 分层 | [工作区](../src-tauri/Cargo.toml)已有 core、platform、geom 等 crate。会话规则、颜色模型、格式输出进 core，捕获、原生窗口与输入进现有 `crates/platform/src`。geom 可复用矩形、相交与边界裁剪，采样像素的坐标类型单独定义。 |
| 搜索和命令 | [state.rs](../src-tauri/src/state.rs)的 `builtin_commands()` 产生命令并进既有索引，[commands.rs](../src-tauri/src/commands.rs)按 `CommandPayload::Builtin` 分发。提议 ID `builtin:color-picker`，沿用 `root/builtin` 主动作和同一激活入口。首版覆盖层是独立窗口，主页无需新增子视图。 |
| 快捷键 | [command_hotkey.rs](../src-tauri/src/command_hotkey.rs)按命令 ID 绑定，已有冲突及注册失败处理、Pressed 分派。[hotkey.rs](../src-tauri/src/hotkey.rs)和 [lib.rs](../src-tauri/src/lib.rs)另有启动器热键。搜索动作与随处呼出的命令热键汇入同一会话入口，压住重复触发。热键入口避免先弹出主面板。 |
| 窗口、输入与焦点 | [lib.rs](../src-tauri/src/lib.rs)的 `hide_window` 会消费原应用凭据、停止外部点击监视并处理当前插件会话。取色开始前转交原焦点凭据，确认主面板离开合成画面再接受首个有效样本。Mac 优先参考既有 [NSPanel 行为](../src-tauri/crates/platform/src/macos.rs)，Windows 复用前台身份与 [窗口几何](../src-tauri/crates/platform/src/window_ops.rs)的既有判定思路。异步结束与 `show_generation` 协调，避免隐藏用户重新打开的面板。 |
| 剪贴板 | [commands.rs](../src-tauri/src/commands.rs)已有系统文本写入与内存镜像，[platform clipboard](../src-tauri/crates/platform/src/clipboard.rs)另有系统读写、剪贴板标记和测试边界。确认后由宿主经一个输出入口写一次，取消不写，自动粘贴保持关闭。若用户打开了剪贴板历史，PoC 须核对自写文本是否被现有监视器收录，并确定与既有暂停、排除规则的一致行为。 |
| 配置、SQLite 与主题 | [settings.rs](../src-tauri/crates/core/src/settings.rs)和 [store.rs](../src-tauri/crates/core/src/store.rs)复用默认值、旧偏好处理、SQLite 迁移和命令绑定。首版可只记命令使用，颜色值与搜索查询不进入取色诊断。P1 用独立记录保存用户确认的颜色、时间与收藏状态，分页复用现有列表契约。原生面板由宿主传解析后的主题和本地化字符串，功能图标沿用 [Artwork](../src/components/icons/Artwork.tsx)。 |
| 扩展和依赖 | 插件运行时按需启动并隔离在 Node 子进程。全局捕获、权限、焦点属于宿主能力，内置方案可直接复用 Rust 接口，也省去给第三方插件扩大屏幕权限。Windows PowerToys 集成现有模块管理能力可用于验证快捷键共存，取色器本身独立运行。 |

**动作契约。** 目标 `builtin:color-picker`，主动作「开始取色」，由 Enter、点击结果、底栏、操作面板派发同一 ID。可用时启动一次，准备中合并重入，能力不可用时给出稳定原因及授权入口，失效的会话不确认。无删除和破坏动作，未取色态无确认。覆盖层 Esc 只取消当前会话。同步分派只做状态检查和短窗口操作。后台负责系统授权查询、捕获初始化与停止、像素转换、可能阻塞的剪贴板写入；AppKit 窗口创建、布局与销毁留在主线程，Win32 消息跟随窗口所有者线程。权限 UI 只走平台要求的系统和线程流程，不在窗口回调里等用户或帧。迟到失败经 `launcher://notice` 送稳定码，原生层只显示已本地化内容。实施时同步 [交互规则](design/INTERACTION_SYSTEM.md)与[动作门禁](design/CONTEXT_ACTIONS.md)。

## 3. macOS 捕获、坐标和系统版本

| 版本 | 推荐路径与限制 |
| --- | --- |
| 11–12.2 | 已低于 ScreenCaptureKit 门槛。PoC 可比较 `NSColorSampler` 的系统交互降级和 `CGDisplayCreateImageForRect` 的旧系统短时采样。前者由系统控制 UI 和回调，热键入口仍可由宿主触发，实时颜色、自定义放大镜及权限行为待测。完整 P0 优先将能力标为不可用，直至有可靠证据。 |
| 12.3–13.x | `SCStream`、显示器过滤、排除自身窗口或应用；使用小队列、无音频、隐藏捕获光标，按实际帧尺寸和显示模式校验像素映射。显示器源区由 `sourceRect` 描述，移动更新成本待实测。 |
| 14–14.x | 可用 `SCScreenshotManager` 做首帧、小区域单次对照及快照 PoC；实时路径仍用 stream。`SCContentFilter.pointPixelScale` 与 `contentRect` 自 14.0 可用。 |
| 15 及以上 | 继续走 ScreenCaptureKit。15 起有 HDR 动态范围和 local/canonical presets，按 Apple Silicon、实际系统和帧格式探测；15.2 加 `captureImage(in:)`，便于对照全局矩形，短方法签名没有排除自身窗口的过滤参数。26 又有带配置、可选 filter 的截图 API，无需成为 P0 基线。 |

SDK 标注 `CGDisplayStreamCreate` 与 `CGWindowListCreateImage` 在 14.0 deprecated、15.0 obsoleted，`CGDisplayCreateImage[ForRect]` 在 14.4 deprecated、15.0 obsoleted。这里的 obsoleted 是 SDK 可用性标注，对部署目标、旧符号运行行为和授权体验的影响分开验证。Core Graphics 的显示器枚举、色彩转换与权限预检仍适用。苹果记录了新版系统对旧捕获 API 可能额外提示。若采用 objc2 绑定，须审计 framework 弱链接和符号可用性，并在现有 11.0 最低版本真机或 VM 验证应用能启动，避免仅靠运行时分支掩盖链接风险。[Apple 样例](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos) · [ScreenCaptureKit 更新](https://developer.apple.com/documentation/updates/screencapturekit) · [macOS 15 发布说明](https://developer.apple.com/documentation/macos-release-notes/macos-15-release-notes) · [Firefox SDK 可用性问题](https://bugzilla.mozilla.org/show_bug.cgi?id=1982470) · [NSColorSampler](https://developer.apple.com/documentation/appkit/nscolorsampler)

**推荐采样流程。** 用 `SCDisplay` 和显示器 ID 建映射，在会话期间只捕获鼠标所在显示器。实验一用 display filter、输出像素尺寸与 `sourceRect`，对鼠标移动合并最新配置请求。帧必须绑定已经生效的区域、来源时间、显示器代次与输出尺寸；若无法可靠辨认更新后的首帧，放弃逐移动更新。实验二在同一个显示器保持一条 stream，在 IOSurface/Metal 纹理中查找中心，按帧从 GPU 拷贝小块或在可读映射上按行读取小块。比较系统端的合成开销、映射成本和框架复用，确认只读局部以后才作为候选默认。切屏期间标为准备中，暂停确认，过期帧直接废弃。显示热插拔、镜像和配置变更按新代次重建。窗口短时隐藏及新 filter 生效前需验证首帧干净。 [区域配置](https://developer.apple.com/documentation/screencapturekit/scstreamconfiguration/sourcerect) · [点到像素比例](https://developer.apple.com/documentation/screencapturekit/sccontentfilter/pointpixelscale)

**坐标。** AppKit 全局点与采集的 Quartz 全局坐标有不同原点与 Y 轴约定。按匹配的显示器边界做转换，再把显示器局部点映射到实际帧网格。Retina 的 backing 比例、显示模式渲染尺寸、屏幕物理面板尺寸和 stream 输出尺寸逐项记录；对缩放模式依照帧元数据与单像素夹具校准。鼠标热点用半开区间做量化，显示器边沿保持真实热点并标记缺失邻居，放大镜的窗口位置在点单位算，网格放大在采样像素单位算。全屏与 Spaces 探针使用 NSPanel 集合行为、窗口层级和各显示器工作区匹配，覆盖系统全屏、Mission Control、桌面切换与权限弹窗。系统层面的私有保留画面可不可捕获由 OS 决定。

## 4. Windows 捕获、DPI 和 HDR

| API | 源数据与成本 | 定位 |
| --- | --- | --- |
| Win32 `GetPixel` | 屏幕 DC 读 1 个像素，返回 COLORREF 或 `CLR_INVALID`。真实合成同步成本取决于驱动与系统。连续调用 N 次会增加调用和潜在同步成本。 | 用作单点开销对照及错误对照。 |
| GDI `BitBlt` + `CreateDIBSection` | 会话内复用屏幕 DC、内存 DC、top-down 32-bit DIB。每批只请求热点附近小矩形，`GdiFlush` 后按实际 stride 读 BGR，alpha 按不透明处理。对比 `SRCCOPY` 与 `CAPTUREBLT` 的内容差异及自身窗口排除；BitBlt 无 ICM。 | SDR 主路径候选。先通过动态、ICC 和覆盖层验证。 |
| DXGI Desktop Duplication | Windows 8 起的 API 按输出交付合成纹理，常规 `DuplicateOutput` 为 BGRA8，`DuplicateOutput1` 可协商高色深。可 `CopySubresourceRegion` 到复用的小 staging texture，缓存最后可用帧供静止画面上的鼠标移动。须处理 rotation、row pitch、指针形态、不同 GPU adapter、帧释放、`ACCESS_LOST` 与重建。 | GDI 延迟、覆盖内容或动态性能超预算时的候选。显卡驱动、专属全屏、RDP、切换桌面待验。 |
| Windows Graphics Capture | WinRT 捕获起于 Windows 10 1803，桌面应用 `CreateForMonitor` 自 1903（18362）可用。按监视器创建帧池，GPU 纹理上局部拷贝，适合评估 FP16 HDR。会话的边框、操作系统同意与关闭光标的能力受 API 版本和策略约束。 | 优先评估为高级色彩路径，也可作为 DXGI 对照。 |

在 HWND 线程核对实际 Per-Monitor-V2 上下文（Windows 10 1703 起），采样使用物理鼠标坐标与带符号的虚拟桌面坐标；用 `GetPhysicalCursorPos` 与 `MonitorFromPoint` 验证鼠标热点所属屏，原生窗口按 `WM_DPICHANGED` 更新尺寸，避免把桌面绝对坐标乘上当前屏的 DPI。会话优先使用用户已登录的交互桌面；企业策略、RDP、锁屏、UAC 安全桌面及保护表面都要验证。Windows 10 22H2、Windows 11 当前目标版本是优先测试矩阵，API 出现的版本只代表接口门槛。[GetPixel](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-getpixel) · [BitBlt](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-bitblt) · [CreateDIBSection](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-createdibsection) · [虚拟桌面](https://learn.microsoft.com/en-us/windows/win32/gdi/the-virtual-screen) · [鼠标坐标](https://learn.microsoft.com/en-us/windows/win32/menurc/about-cursors) · [高 DPI](https://learn.microsoft.com/en-us/windows/win32/hidpi/high-dpi-desktop-application-development-on-windows) · [Desktop Duplication](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api) · [DuplicateOutput1](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_5/nf-dxgi1_5-idxgioutput5-duplicateoutput1) · [WGC 与 HDR](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture) · [CreateForMonitor](https://learn.microsoft.com/en-us/windows/win32/api/windows.graphics.capture.interop/nf-windows-graphics-capture-interop-igraphicscaptureiteminterop-createformonitor)

## 5. PowerToys 源码实查

基于 `2497df127931d6b9a668f0107304669b0e257580`。此快照已经是 WinUI 3 实现，开发说明里逐次新建 1×1 位图的示意与该提交的运行路径有差异。以下结论仅针对该提交。 [模块源码目录](https://github.com/microsoft/PowerToys/tree/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI) · [模块文档](https://github.com/microsoft/PowerToys/blob/main/doc/devdocs/modules/colorpicker.md)

| 部分 | 源码行为与借鉴 |
| --- | --- |
| 实时颜色 | `MouseInfoProvider` 复用 1×1 GDI Bitmap 与 Graphics，`CopyFromScreen(SRCCOPY)` 后以 Bitmap 的 `GetPixel` 取色。按主屏刷新率设 `DispatcherQueueTimer`，tick 在鼠标位置变化时采样，捕获失败会被处理。可借鉴复用缓冲。Flickdash 要求动态内容随静止光标更新，且窗口线程禁止等待采图。 [MouseInfoProvider](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/Mouse/MouseInfoProvider.cs) |
| 放大镜 | 滚轮启用独立固定位置的放大镜，进入时从屏幕取一次 50×50 GDI 快照，后续缩放使用缓存，关闭时丢弃 GPU 位图。Win2D 最近邻绘制像素格，高倍率下按亮度画网格，鼠标可定位缓存中的单像素。可借鉴最近邻、资源复用和网格手感。Flickdash 的实时跟随放大镜应与色块共享当下同一帧。 [ZoomWindowHelper](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/Helpers/ZoomWindowHelper.cs) · [ZoomView](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/Views/ZoomView.xaml.cs) |
| 窗口与输入 | 提示卡与放大镜分窗，透明且非激活。提示卡按光标所在显示器移动，以 `SetWindowPos` 重申置顶。短时 `WH_MOUSE_LL` 捕获点击、滚轮与右键，应用生命周期驱动订阅。借鉴取色期短生命周期、目标屏定位、避免点击穿透与自窗口排除，独立实现 Rust 线程、焦点、清理和会话规则。 [Overlay](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/ColorPickerXAML/ColorPickerOverlayWindow.xaml.cs) · [MouseHook](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/Mouse/MouseHook.cs) · [AppStateHandler](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/Helpers/AppStateHandler.cs) · [排除捕获 helper](https://github.com/microsoft/PowerToys/blob/2497df127931d6b9a668f0107304669b0e257580/src/modules/colorPicker/ColorPickerUI/Helpers/WindowCaptureExclusionHelper.cs) |
| 已知边界 | 官方文档列出部分 Shell 界面的置顶限制与 WCG/HDR 限制。ICC 色值偏差报告 #11585 仍开放，HDR 偏差案例 #41107 已关闭，其状态不能证明所有 HDR 路径已修。保留自有色块和显示配置验收。 [官方产品说明](https://learn.microsoft.com/en-us/windows/powertoys/color-picker) · [ICC #11585](https://github.com/microsoft/PowerToys/issues/11585) · [HDR #41107](https://github.com/microsoft/PowerToys/issues/41107) · [授权及来源](https://github.com/microsoft/PowerToys/blob/main/NOTICE.md) |

PowerToys 是 Windows 交互和 GDI 成本的对照组。Raycast 可作为进入、复制、退出步骤的体验参考。macOS 数码测色计可作为像素定位和输出色彩空间的人工对照。两者的行为均应使用同一组合成色块现场比较。 [Raycast Color Picker](https://www.raycast.com/extensions/color-picker) · [Apple 数码测色计](https://support.apple.com/guide/digital-color-meter/welcome/mac)

## 6. Rust 候选库

版本以本次查到的已发布版本为准。发布、维护和源码支持是静态证据，系统矩阵与实际增量仍待 PoC。同类库许可证一般允许商业使用；未来实际引入时按固定版本核对许可证、NOTICE 和传递依赖，并登记到 [THIRD_PARTY.md](THIRD_PARTY.md)。

| 候选 | 源码能力和边界 | 维护、依赖及取舍 |
| --- | --- | --- |
| **xcap 0.11.0** | 已发布源码对应 `ca72fdd6cfb6f2ee5bd48a8e806916428000ec8d`。Windows 单张默认 GDI 局部 BitBlt，`wgc` 可选。连续帧默认 DXGI，可选 WGC，GPU 裁剪后读回对应区域；要区分 OS 仍提供整输出纹理。macOS SDR 截图仍调用 `CGWindowListCreateImage`，读 provider 后按行拷贝、重排 BGRA。stream 走 ScreenCaptureKit、配置 sourceRect、输出像素尺寸、光标及自窗口排除。监视器枚举与 DPI 已接通，区域参数在 Mac 为点、Win 为像素；1×1 矩形仍走图像路径。HDR 有独立 API，Mac 新 SCK + Apple Silicon，Windows DXGI，WGC 录制分支按 SDR。 | Apache-2.0，2026-12-22 发布。代码包含 image、各平台绑定和其他捕获后端，复用其中少量能力需要先核对链接增量。源码对行填充做了处理，并注明 #29/#38 的历史截屏故障。区域动态更新、当前驱动上首帧等待、HDR/SDR 与跨 DPI 待验。作为对照和原型，优先保留可控制会话与色彩元数据的窄平台实现。 [macOS 截图](https://github.com/nashaofu/xcap/blob/ca72fdd6cfb6f2ee5bd48a8e806916428000ec8d/src/macos/capture.rs) · [Mac stream](https://github.com/nashaofu/xcap/blob/ca72fdd6cfb6f2ee5bd48a8e806916428000ec8d/src/macos/impl_video_recorder.rs) · [Windows 截图](https://github.com/nashaofu/xcap/blob/ca72fdd6cfb6f2ee5bd48a8e806916428000ec8d/src/windows/capture.rs) · [GPU 裁剪](https://github.com/nashaofu/xcap/blob/ca72fdd6cfb6f2ee5bd48a8e806916428000ec8d/src/windows/utils.rs#L308) · [#29](https://github.com/nashaofu/xcap/issues/29) · [#38](https://github.com/nashaofu/xcap/issues/38) |
| **palette 0.7.7** | 泛型 RGB、线性光转换和 HSL、HSV、Oklab/OKLCH 等转换。无屏幕捕获或系统 ICC 解析。可作为纯 Rust 参考实现，用于交叉检验边界、gamma 与量化。Windows/Mac 共享，Rust 1.71。 | MIT 或 Apache-2.0，2026-08-02 发布。P0 RGB/HEX 格式化和 sRGB→HSL 可独立实现并用向量覆盖，P1 多颜色模型若实际引入则审计最小 features、`palette_derive` 等依赖及 release LTO 结果。 [文档](https://docs.rs/palette/0.7.7/palette/) · [源码](https://github.com/Ogeon/palette/tree/f39786a7c7611a0191c647f9aef3fb688ea291e8) |
| **arboard 3.7.0** | 平台文本与图像剪贴板，支持 macOS、Windows 等；没有屏幕坐标、捕获、ICC 或持续帧功能。系统剪贴板可能短时被其他进程持有，线程和失败策略由宿主管理。Rust 1.71。 | MIT 或 Apache-2.0，2026-10-15 发布，当前锁文件已由 Tauri 剪贴板插件间接拉入 3.7.0。P0 复用既有宿主入口和内存验证，无需另加直接依赖及图像功能。 [API 与并发说明](https://docs.rs/arboard/3.7.0/arboard/struct.Clipboard.html) · [源码](https://github.com/1Password/arboard) |
| **global-hotkey** | 支持 Mac/Win 系统热键与按键状态，注册依赖事件循环及线程条件。适合启动会话，覆盖层的 Esc、鼠标确认、捕获和 DPI 属于输入或平台层。 | MIT 或 Apache-2.0。现仓锁 0.8.0，0.11.0 在 2026-12-03 发布（Rust 1.77）。复用 Tauri 全局快捷键插件，无需为取色改版本或重复注册。 [当前锁定版 API](https://docs.rs/global-hotkey/0.8.0/global_hotkey/) · [最新版发布信息](https://crates.io/crates/global-hotkey) |
| **objc2-screen-capture-kit 0.3.2** | Mac 专用原生 bindings。可直连 `SCStream`、显示器过滤、配置、截图与回调，结合现用的 objc2/block2 与 CoreMedia 等绑定。像素读回、队列生命周期、色彩元数据和部署兼容由调用侧负责。 | Zlib / MIT / Apache-2.0，2025-10-04 发布，Rust 1.71。ScreenCaptureKit 能力从 12.3 起，具体方法各有版本。优先审计 features 和 framework 链接，用作 Mac 窄实现候选。 [生成绑定与 features](https://docs.rs/objc2-screen-capture-kit/0.3.2/objc2_screen_capture_kit/) |
| **screencapturekit 12.0.2** | Mac 专用安全封装，stream、截图、过滤、区域和 HDR 随 OS 版本开放；可研究帧和资源 RAII。ScreenCaptureKit 12.3 起，截图管理器 14 起。 | MIT 或 Apache-2.0，2026-12-10 发布，Rust 1.82。构建脚本编译 Swift bridge 并处理运行时库搜索路径，x86_64 运行时链接有历史问题 #171。适合 PoC 对照，额外构建和兼容成本待测。 [构建脚本](https://github.com/doom-fish/screencapturekit-rs/blob/27b09df700ec55a668391b485aed2de56a95cb54/build.rs) · [#171](https://github.com/doom-fish/screencapturekit-rs/issues/171) |
| **windows-capture 2.0.1** | Windows 专用。核对了 WGC 后端的自由线程入口、帧输出、整帧 CPU buffer 和局部 crop 读回。后者在 D3D11 做区域拷贝，但方法本身每次新建 staging，可用性、阻塞和驱动行为要实测。可访问底层资源做复用。HDR 用合适的 WGC 格式和 MS HDR 路径；窗口与显示器选择独立于 DPI 转换。 | MIT，2.0.1 于 2026-08-08 发布，核对后续源码提交 `36d65d2`（2026-12-06）。WGC 的 1903 互操作门槛和库自身支持声明分别核对，PoC 先覆盖 Win10 22H2 和当前 Windows 11。D3D、WinRT、编码模块与现仓绑定的重合度都需实测。作为高级色彩方案的活跃对照。 [版本与源码](https://crates.io/crates/windows-capture) · [帧源码](https://github.com/NiiightmareXD/windows-capture/blob/36d65d2ab74ac0423ff638a74a96615295a5bec9/src/frame.rs#L175) · [捕获入口](https://github.com/NiiightmareXD/windows-capture/blob/36d65d2ab74ac0423ff638a74a96615295a5bec9/src/capture.rs) |
| **scap / CrabGrab / screenshots** | scap 跨平台流，Mac SCK 接受 sourceRect、窗口排除，Windows 包装 WGC，两个平台的选项语义、图像/音频通道和像素复制各异。CrabGrab 支持 Mac/Win 流，screenshots 偏单次截图。 | scap MIT，0.1.0-beta.1 于 2025-08 发布、Rust 1.85；其 Windows 音频和多平台栈扩大依赖面。CrabGrab 2024-10 归档。screenshots 0.8.10 于 2024-03 发布、Apache-2.0。三者无须进入 P0 依赖，平台最低版本与 HDR 不作为承诺。 [scap Mac](https://github.com/CapSoftware/scap/blob/c03f15a4631f40cd8d2e36807befb83b314cfeb7/src/capturer/engine/mac/mod.rs) · [scap Win](https://github.com/CapSoftware/scap/blob/c03f15a4631f40cd8d2e36807befb83b314cfeb7/src/capturer/engine/win/mod.rs) · [CrabGrab](https://github.com/AugmendTech/CrabGrab) · [screenshots](https://crates.io/crates/screenshots) |

**依赖计数口径。** 源码清单声明的直接运行依赖数，含可选声明，排除 dev 和传递依赖。同一个绑定是否与当前 Cargo.lock 合并，以最终 features 和版本为准。xcap 为公共 4 项、macOS 另 11 项、Windows 另 2 项；scap 为公共 3 项、macOS 另 4 项、Windows 另 3 项；windows-capture 5 项；screencapturekit 3 项，另有 Swift 构建桥；objc2-screen-capture-kit 12 项，主要是按功能组合的 objc2 绑定家族。palette、arboard 与 global-hotkey 的新增生产依赖规划均为 0 项，后两者走现有锁定版本。xcap 的 macOS 录像能力需要 SCK，与其旧截图路径分开测；同一跨平台库没有一个能覆盖所有后端的最低版本或一项可外推的 CPU/GPU 数字。 [xcap 清单](https://github.com/nashaofu/xcap/blob/ca72fdd6cfb6f2ee5bd48a8e806916428000ec8d/Cargo.toml) · [objc2 绑定清单](https://docs.rs/crate/objc2-screen-capture-kit/0.3.2/source/Cargo.toml)

## 7. 五条捕获路线

| 路线 | 首帧、延迟和动态效果 | 资源与实现成本 | 结论 |
| --- | --- | --- | --- |
| A · 按需读单点 | GDI 读 1×1 易于冷启动；性能取决于同步成本。鼠标停住时仍需按节奏更新才能看见新背景。macOS 截图 API 即使只请求 1×1 也有合成、回调与权限成本。 | CPU 可见结果只有一个像素，OS/GPU 内部开销未知。无邻域，要放大还得另采。 | Windows 比较项、诊断，以及精简预览的备用方案。 |
| B · 动态小区域 | 一份区域同时提供色块和放大镜，能保留动态视觉。GDI 每次请求小块。SCK 移动 sourceRect 可能触发配置开销、回调延迟或旧帧错配。 | 应用侧内存、复制与转换随区域面积增长，区域 API 无法推导系统只合成该区域。 | Windows 首选。Mac 有明确帧关联和延迟数据后再选。 |
| C · 完整帧流＋缓存 | 鼠标移动可直接在最近的干净帧查色，与桌面新帧独立调度。首次要等建流、首帧、可能的 GPU 同步。适合动态画面。 | 优先单屏，留最新帧；GPU 或映射视图只读回 ROI。整帧 CPU 复制会增加内存带宽、buffer 与延迟。 | Mac 若 B 不达标，用单屏局部读回。Windows 可用 DXGI/WGC 作后备。 |
| D · 一次快照 | 图像准备后，取色和移动几乎只受 UI 调度。动态画面、切屏、光标悬停导致的变化会过时。 | 一次获取、保存会话内帧或小块；静态放大里可兼容旧后端。 | 对照组或明确标记的冻结模式，P0 实时要求仍需实时路径。 |
| E · 平台差异化 | 两端共用输入语义和像素契约，按上表采用各自最合适的实现。 | 两套适配与测试成本。共用会话、节流、颜色、剪贴板流程，后续替换后端不牵动 UX。 | **推荐**。Win GDI 小矩形，Mac SCK 区域或单屏 GPU/映射裁剪，以 PoC 结果定。 |

## 8. 覆盖层与未来 UI 迁移

| 路线 | 唤醒与渲染 | 窗口与维护 | 决策 |
| --- | --- | --- | --- |
| Tauri 透明 WebView | 主题和现成组件接入最快。冷初始化 WebView2/WKWebView 与 JS，热窗口占常驻内存，高频 IPC 和序列化增加路径。Canvas 可实现最近邻。 | 各端透明、焦点、穿透和捕获排除仍要拿原生句柄实测。 | 适合比较原型或 P1 编辑器，实时放大镜默认走原生。 |
| Tauri 管窗口＋原生绘制 | 复用宿主生命周期和事件循环，绘制走 NSView/Core Graphics 或 HWND/GDI，画少量像素、标记和文本费用可控。 | 要区分纯原生窗口和宿主 WebView 的窗口及子视图。宿主可保留窗口路由，绘制和输入仍按平台边界。 | 可复用生命周期方案，PoC 比较拥有权和焦点行为。 |
| GPUI | 可用 GPU 渲染路径，但首次设备、管线与事件循环整合都须实测。 | 混缩、置顶、透明、保护捕获仍依赖 OS，迁移涉及应用焦点和输入法。 | 复用 Rust 会话及 patch 视图模型。首版无需引入。 |
| AppKit/Win32 原生小覆盖层 | 不创建 WebView，最近邻绘制小 RGBA patch，系统帧节奏内更新。 | 两端分别做短会话窗口、UI 线程提交、无激活显示与权限。能直接控制排除 ID 和 hit-test。 | **推荐**。宿主只传开始、结束、主题、文案与复制结果。 |
| egui / winit + softbuffer 等 | 可快速绘制大像素和标签，完整渲染栈带来包体和初始化成本。 | 事件循环共存、alpha/透明、无激活和排除仍需原生补齐。 | 可作独立试验，无需增加生产依赖。 |

**防止递归捕获。** 色块、十字准星与镜头保持在有效 ROI 外，靠边则换象限，并把阴影与边缘计入避让。Mac 以 `SCContentFilter` 排除自身窗口或应用，确认显示前后过滤确实成立。Windows 尝试给自身顶层 HWND 设置 `WDA_EXCLUDEFROMCAPTURE`（Windows 10 2004 起），分别验证 GDI、WGC、DXGI 的输出与黑块情况，成功返回不能替代画面对照。几何避让是共同的第一层。如果锁定锚点、边缘或切屏使避让失败，暂停预览或收起镜头，等待新的无覆盖帧。不要每帧闪烁隐藏窗口。用高对比合成背景和覆盖层独特色块验证中心与邻域全程无 UI 像素。 [Microsoft 捕获排除](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity) · [Tauri 在 macOS 15 的分享标志问题](https://github.com/tauri-apps/tauri/issues/14200)

**输入和焦点。** 优先验证独立的短时输入窗口和视觉覆盖层能否分工。Mac 可测排除在 filter 外的透明命中层和可成为 key 的面板；若必须监听系统事件，分别检查 Input Monitoring 和 Accessibility 需要哪项、是否能消费目标事件、拒绝后能否降级。Windows 可测会话作用域的低级鼠标／键盘输入、Win32 窗口消息和非激活覆盖层组合。输入回调只接收点击、Esc 与必要快捷键，尽快转给工作队列并匹配按下/释放，确认或取消均不能误触底层。激活时记住前台应用或精确窗口；非激活路径尽量保留焦点，必要时只在原凭据仍有效且用户未切换前台时尝试恢复。Alt+Tab、Space 切换和系统弹窗期间应取消或重新确认，避免抢回焦点。活动会话拦截有时限和清理路径；退出、锁屏、捕获丢失均释放输入。

## 9. 架构与 Rust 接口草案

```mermaid
flowchart LR
  Entry["启动器搜索 / 命令热键"] --> Host["Flickdash 宿主 · Tauri"]
  Host --> Core["Rust Core · 状态、坐标、颜色、格式"]
  Host --> Mac["macOS · ScreenCaptureKit / AppKit"]
  Host --> Win["Windows · GDI / Win32"]
  Mac -->|"局部像素与元数据"| Core
  Win -->|"局部像素与元数据"| Core
  Core -->|"预览 patch 与色值"| Overlay["平台原生覆盖层"]
  Overlay -->|"确认 / 取消"| Core
  Core -->|"已确认文本"| Host
  Host --> Clipboard["现有剪贴板"]
  Host -. P1 .-> SQLite["现有 SQLite"]
```

```text
src-tauri/
  crates/core/src/color_picker/
    mod.rs              会话、动作和平台无关错误
    color.rs            色彩类型、转换与格式化
  crates/platform/src/color_picker/
    mod.rs              平台能力、捕获后端与原生覆盖层入口
    macos.rs            ScreenCaptureKit、AppKit、TCC 和显示器映射
    windows.rs          Win32、GDI 与后续 DXGI/WGC
  src/color_picker.rs    宿主编排、热键分派、焦点交接和剪贴板
```

示例类型由 core 定义，平台实现由宿主适配。若保持现有依赖图，不让 platform 直接依赖 core，则由宿主用薄适配器连接平台数据与 core 类型。只有出现第二个实际消费者且共享边界稳定时，再考虑拆出独立 crate。Linux 未来接 Wayland portal/PipeWire 或其他系统能力，接口保留能力探测即可。采样是否能跨桌面及持续读取，由该平台自行验证。

```rust
struct PixelPoint {
    display: DisplayId,
    x: u32, // 显示器局部的采样像素
    y: u32,
}

struct Patch {
    session: SessionId,
    topology_generation: u64,
    // 描述实际返回的源矩形和热点。屏边热点不一定在数组中央。
    area: PixelRect,
    hotspot: PixelPoint,
    observed_at: std::time::Instant,
    encoding: SampleEncoding,
    pixels: Vec<u8>,
    row_stride: usize,
}

enum SampleEncoding {
    SrgbBgra8,
    Bgra8WithProfile(ColorProfileId),
    Bgra8Unspecified,
    LinearScRgbRgba16f,
}

enum PickIntent {
    Move(PixelPoint),
    Confirm { point: PixelPoint, at: std::time::Instant },
    SetFormat(ColorFormat),
    Cancel,
}

// 宿主在捕获工作线程调用，返回交付最新 patch 的有界会话。
// deadline/cancel 为调用侧控制，平台必须丢弃无法取消的迟到回调。
trait CaptureSource {
    fn capabilities(&self) -> CaptureCapabilities;
    fn start(&mut self, config: SessionConfig, control: StopToken)
        -> Result<Box<dyn CaptureSession>, PickError>;
}

trait CaptureSession {
    fn latest_patch(&mut self, cursor: PixelPoint, deadline: std::time::Instant)
        -> Result<Option<Patch>, PickError>;
    fn stop(&mut self);
}
```

状态为准备、可取色、确认中、结束。确认按点击位置查找与当前会话、显示器、拓扑和 UI 所示颜色一致的有效样本。若用户点击时位置尚无有效像素，短时等待对应位置的干净帧并显示忙态；超时、跨屏或权限变化报告失败，避免复制旧屏或别处像素。预览只持最新 patch（应用队列容量 1），点击与取消状态由有序控制通道接收，完成提交以会话 ID 去重。Esc 可在确认进入剪贴板提交前取消；提交点之后只完成一次。停止采用有界平台等待、幂等清理与迟到结果丢弃，保存最近一帧和临时画布的引用在退出时释放。格式转换和取色状态可用纯 Rust fixture 验证。

## 10. 颜色准确性与权限

**输出边界。** 采样值来自 OS 捕获到的桌面合成结果，受源应用色彩管理、透明混合、桌面合成、捕获 API 及输出色彩空间影响。物理面板的亮度、校准硬件 LUT、局部背光和观看条件超出软件采样范围。应用内原始设计值和截图值可以不同。色值和放大镜必须来自同一帧、同一坐标映射、同一转换策略。对 SDR，应优先要求捕获输出 sRGB 或验证帧有明确色彩空间，避免盲目套用显示器 ICC 导致重复转换。Windows GDI 的调色来源若无法证明，标注为 SDR 近似或按发布门槛禁用这类输出。 [Apple ColorSync](https://developer.apple.com/documentation/colorsync) · [Apple HDR 捕获](https://developer.apple.com/videos/play/wwdc2024/10088/) · [Microsoft Advanced Color 与 ICC](https://learn.microsoft.com/en-us/windows/win32/wcs/advanced-color-icc-profiles)

- **色彩处理。** 标准 sRGB 色块保留编码值做 HEX/RGB/HSL。HSL、HSV 使用经过 sRGB 编码的分量；P3、OKLCH、ICC 或 HDR 转换先确认原色和传递函数，转换在需要时进入线性光。Mac 先测显式颜色空间配置或 Core Graphics/ColorSync 对带 profile 图像的局部转换。Display P3 超出 sRGB 时采用明确的色域映射或裁剪策略，并保留精度标识；P0 先验证已知契约的 sRGB。8-bit 规范化时最后舍入一次。10-bit/FP16 扩展保留原格式、线性空间、HDR 参考白和色调映射元数据，勿直接将高动态范围分量乘 255。合成输出 alpha 只按不透明处理，后续 RGBA 文本可补 1.0，无法从屏幕像素追回源应用的 alpha。桌面级黑像素不能普遍用来识别受保护内容，合法黑色仍可取。仅在平台有明确不可捕获信号或无有效帧时报告不可用。
- **标准色块。** 使用合成的全不透明 sRGB 固色、灰阶、边缘单像素、半透明叠加、Display P3 色域内外色块和 HDR 参考灰阶亮度。对 sRGB 管理已知、关闭 HDR 和相关夜色功能的基础屏，发布提议为平坦色块中心各通道误差 ≤1 LSB，热点在渲染/采样网格上不偏一个像素，Hex/RGB/HSL 与离线参考一致。用 CPU fixture 验证四舍五入、无彩色与 hue 环绕。在有 ICC/P3 的屏上与系统工具或带 profile 的参考捕获逐项比较，记录通道差与色差；HDR 开关、10-bit、不同参考白和光照调整单列。多屏跨边界时，对每一屏分别报告采样编码、颜色走向和可用性。
- **macOS 权限与身份。** 跨应用桌面走自定义 ScreenCaptureKit 时按系统先预检，在用户发起取色后才请求屏幕录制或「屏幕与系统音频录制」权限，实际配置禁用捕获音频。拒绝、撤权、需要重启、企业策略拒绝分别提示，当前会话直接释放，重试以系统状态为准。应用签名、bundle ID、路径与更新方式可能影响系统记忆授权。比较 Ghostty Dev、未签名或 ad-hoc 构建、同 Bundle ID 和 Developer ID 的已签名安装升级、改签名身份和撤销授权。持久性以系统实验证明。公证、签名与捕获权限属于独立环节。输入监听权限依选定方案另外评估。系统采样器的授权和降级体验待实测。 [预检](https://developer.apple.com/documentation/coregraphics/cgpreflightscreencaptureaccess()) · [屏幕录制权限](https://support.apple.com/guide/mac-help/mchld6aa7d23/mac) · [签名身份 TN3127](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements) · [CGEventTap](https://developer.apple.com/documentation/coregraphics/cgevent/tapcreate(tap:place:options:eventsofinterest:callback:userinfo:))
- **Windows 权限与隐私。** 普通交互桌面的 GDI 通常无类似 TCC 的首次提示。WGC 系统选择器、Win32 监视器互操作、捕获边框和企业策略的行为分别测。DRM、受保护或排除的窗口可能缺失、变黑或返回错误；UAC 安全桌面、锁屏、会话断开时停止会话。避免通过提权访问特殊桌面。所有像素和颜色转换在本机，捕获仅活跃于短会话，丢弃帧和缓冲，不导出截图、不上传、不做后台捕获。持久化只允许 P1 明确开启的颜色数据；诊断仅记时延、错误类别、尺寸等合成或非内容统计。 [WGC](https://learn.microsoft.com/en-us/windows/apps/develop/media-authoring-processing/screen-capture) · [DXGI 捕获权限与会话错误](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_2/nf-dxgi1_2-idxgioutput1-duplicateoutput)

## 11. 性能、资源与包体

理论值按 BGRA8、无行填充与单次线性复制计算。GPU 到 CPU 读回、屏幕合成、系统排队、色彩转换与上传都需额外计量。保留两三张帧、双屏并发或 FP16 会提高预算。

| 区域 | 一帧 | 60 FPS 单次复制 |
| --- | ---: | ---: |
| 25×25 ROI | 2,500 B | 150,000 B/s |
| 1920×1080 | 7.91 MiB | 475 MiB/s |
| 2560×1440 | 14.06 MiB | 844 MiB/s |
| 3840×2160 | 31.64 MiB | 1,898 MiB/s |
| 5120×2880 | 56.25 MiB | 3,375 MiB/s |

一次取色会话至多一个活动源，限制系统队列和应用最新帧队列，复用 DIB 或 staging 小块。输入可高频到达，采样和渲染在显示节奏合并。桌面画面和鼠标移动独立驱动更新，静态帧可用干净缓存重新定位。无会话时没有捕获帧、轮询、GPU 设备初始化或取色输入监听。首轮以 60 FPS 为目标，120 FPS 只有显著降低可见延迟且资源可接受时再兑现。60 Hz 一个刷新周期已有 16.67 ms，16 ms 可作为输入到应用色块更新的目标，输入到真正屏幕呈现另记 P95 并解释 vsync；SCK 冷建流可能超过 50 ms，需分开记录首轮启动和同一进程热唤醒，两种均排除授权弹窗等待后另记。

| 指标 | 实测方案与初步判据 |
| --- | --- |
| 首帧、取色响应、点击复制 | 分别打点热键/点击、读到光标、收到首个有效源帧、局部读回、颜色转换、窗口绘制提交、实际首帧可见、剪贴板成功。记录 P50/P95/P99 和最差；热唤醒首帧 P95 ≤50 ms、应用内颜色提交通路 P95 ≤16 ms 为参考。漂亮的窗口空壳不计首帧。对合成运动用单调时钟标记，必要时用高速相机对照实际显示。 |
| 更新率与帧年龄 | 1080p、1440p、4K、Retina，60/120 Hz 及机器可用的更高刷新档。分别测移动光标、静止光标＋动态背景、跨屏、无内容变化。记录新源帧、实际呈现帧、重复帧、丢帧、采样区更新和 GPU→CPU 拷贝字节。目标动态画面接近稳定 60 FPS。 |
| CPU、GPU、内存 | Release 同机器同显示设置下测空闲、取色期、退出后一段稳定时间。记录采样 CPU、进程与系统合成 CPU、GPU 占用、进程私有内存/RSS、GPU 显存或系统共享表面、线程/句柄、功耗代理。Mac Instruments/系统活动，Windows ETW/WPA 与 GPU 统计；测量不叠加额外覆盖层。空闲 CPU/GPU 增量接近 0，记录工具噪声。冷和热各做至少 30 次，连续进出至少 100 次后核对资源是否回到稳定带，没有单调增长。 |
| 包体 | 当前记录中，较早 macOS DMG 3.72 MiB、二进制 4.87 MiB；Windows 历史 NSIS 3.52 MiB、MSI 4.58 MiB、EXE 7.97 MiB。样本来自既有不同基线。用同一提交、target、release LTO、打包压缩及签名配置做取色启用前后 A/B，比较二进制、DMG/NSIS/MSI、安装后占用、首次下载和依赖树。项目首版安装包目标 ≤15 MB。系统 frameworks/DLL 已随 OS 提供，原生小后端预期增量小，Rust 绑定、Swift bridge、GPUI 或视频编码库的最终链接增量均待量化。 [历史记录](STATUS.md) |

## 12. PoC、分阶段实施与成本

1. **PoC A · 双端捕获与像素（5–8 人日）。** 用独立探针测 Win 的 1×1 GetPixel/GDI、25×25 BitBlt 与 WGC/DXGI 局部读回对照；Mac 比较 SCK 移动区域、整屏 GPU 缓存＋局部读回、14+ 单次截图基准。采样测试用已知颜色与动画色块、每像素标记棋盘、ICC/P3/SDR/HDR、旋转与异构 DPI。测源 API 与拷贝行为，保留单点、窗口遮挡和动态样本。通过后选择各自后端与版本门槛。
2. **PoC B · 覆盖层、输入和权限（4–6 人日）。** 双端试原生跟随层与 WebView 对照。验证多屏负坐标、边缘避让、全屏、Spaces、置顶、鼠标输入只消费一次、Esc、授权拒绝/重启、锁屏、撤权、干净首帧、热键和焦点。Mac 同时做 11.x 旧部署与 12.3+ 运行测试、签名更新对照。Windows 在已登录交互桌面测试 Windows 10/11 并覆盖混缩、Intel/AMD/NVIDIA 中可用的至少两种设备或驱动栈。Mac 与 Windows 同时在线时，Mac 只在内建屏放测试窗口，Windows 使用 Dell HDMI；显示链路不明确时先做后台验证，双屏组合另约合规测试条件。
3. **MVP · 集成、回归和打包（8–13 人日）。** 接命令、热键、单会话编排、剪贴板与两端覆盖层，补状态/色彩 fixture、上下文动作实际派发、权限边界和双端退出、崩溃恢复、100 轮资源测试。应用构建和签名包比较在项目规定渠道做，Windows 本轮无 release 包。只有捕获和 UI 分项都通过，再将它注册为用户可用功能。
4. **P1 增强（5–9 人日）。** 默认格式偏好、历史/收藏/搜索、颜色格式库评估、主题等。HDR/广色域做独立验收决策。P2 按使用反馈拆分评估。

估计首版 **17–27 人日**，含这两轮 PoC，不含额外的旧版 macOS 完整实现、硬件采购、HDR 精确输出或正式发版等待。单平台回归随 OS 或 GPU 驱动升级预留半天至一天，跨平台年度成本取决于支持矩阵。无需因单一工具启动 GPUI 主界面重构。

| 关键风险 | 实施门槛与退路 |
| --- | --- |
| Mac ROI 不够快、配置代次无法稳定判读 | 对比固定单屏 SCK 流＋ROI 读回。两路都不达标则缩小首版 OS 支持或延后实时功能，快照单列为冻结模式。 |
| 放大镜吃到自己的 UI、边沿点击穿透 | 显示前后对比像素，覆盖层极端位置采用几何避让和无覆盖帧门槛。一旦两端捕获或输入协议失效，取消并还原焦点。 |
| GDI HDR 或 ICC 偏差 | 以色块校验决定哪些输出能承诺标准 sRGB；检测已知 HDR 模式时明确提示 SDR 限制或禁用，WGC FP16 为后续验证。 |
| 权限、旧系统与签名升级 | 在同 Bundle ID 的已签名升级、Dev 和旧版本按矩阵实测。启动兼容性独立验收，权限遗失提示重试与设置入口。 |
| 低概率资源泄漏与慢调用冻结 | 队列有界，源帧和窗口释放幂等，锁定耗时调用所在工作线程。检查等待的调用者、最长等待、外部依赖、执行线程与失败通知。锁屏、拔屏、输入拦截超时、关闭应用都经相同清理路径。 |

**决策。** 双端先实现可以丢弃的 PoC。优先验证 Windows GDI 局部读回、Mac ScreenCaptureKit 单屏有限帧路径和原生覆盖层。进入 MVP 前按同一夹具确认移动与动态画面、颜色解释、排除自身窗口、点击/取消和焦点恢复。只有验证结果要求时才引入更重的捕获或图形依赖。
