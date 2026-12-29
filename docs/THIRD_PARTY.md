# 第三方组件与来源记录

引入或更新第三方代码前，先在本文件登记。许可证以各上游仓库为准，下表为登记时的取值。

## 运行时依赖（Rust）

| 组件 | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| tauri | 2.13.1 | MIT / Apache-2.0 | 桌面壳、窗口、IPC、打包。可选 `tray` feature（本项目默认关闭）复用其内置 `tray-icon` 0.27.0 / `muda` 0.22.3（MIT / Apache-2.0，随 tauri 锁定于 Cargo.lock，未新增顶层依赖） |
| tauri-plugin-global-shortcut | 2.4.1 | MIT / Apache-2.0 | 全局热键 |
| tauri-plugin-clipboard-manager | 2.5.0 | MIT / Apache-2.0 | 剪贴板读写（插件宿主能力） |
| tauri-plugin-opener | 2.7.3 | MIT / Apache-2.0 | 打开链接与文件的备用通道 |
| rusqlite / libsqlite3-sys | 0.44 / 0.41 | MIT / SQLite 公有领域 | SQLite 存储（bundled 编译） |
| serde / serde_json | 1.0 | MIT / Apache-2.0 | 序列化 |
| thiserror | 2.0 | MIT / Apache-2.0 | 错误类型 |
| base64 | 0.23 | MIT / Apache-2.0 | 把应用图标 PNG 编码成 `data:` URL 供前端显示；扩展商店签名公钥解码 |
| ring | 0.17 | ISC / MIT / OpenSSL | 扩展商店索引的 Ed25519 签名验证（`store_registry.rs`）；仅在读取并校验签名索引时使用 |
| image | 0.25.10 | MIT / Apache-2.0 | 书签 favicon 规范化（裁掉透明留白并缩放到 48×48 PNG）与视频封面缩略图的 JPEG 编码；features 为 `ico`、`jpeg`、`png`，版本已在 Cargo.lock 中随剪贴板插件引入，未新增 crate |
| objc2 / objc2-app-kit / objc2-foundation | 0.6 / 0.3 | MIT | macOS 应用枚举、启动、前台应用与焦点还原 |
| objc2-av-foundation / objc2-core-foundation / objc2-core-graphics / objc2-core-media | 0.3.2 | MIT（`objc2-av-foundation` 为 Zlib OR Apache-2.0 OR MIT） | macOS 视频封面抽帧：`AVURLAsset` + `AVAssetImageGenerator` 解码首帧，`CGBitmapContext` 转 RGBA；版本已在 Cargo.lock 中随 objc2-app-kit / Tauri 引入，未新增 crate |
| objc2-screen-capture-kit / dispatch2 | 0.3.2 / 0.3.1 | Zlib OR Apache-2.0 OR MIT | macOS 全局取色器的屏幕采样：`SCShareableContent` 枚举显示器、`SCContentFilter` + `SCStream` 按显示器输出 BGRA 帧，`DispatchQueue` 承载帧回调队列；`dispatch2` 同时用于把覆盖层更新投递到主线程。两者均属既有 objc2 0.6 家族，前端无新增依赖 |
| security-framework | 3.7.0 | MIT / Apache-2.0 | macOS 系统钥匙串（Keychain）安全存储，仅在显式启用 `FLICKDASH_SECRET_STORE=system\|keychain` 时调用 |
| plist | 1.10 | MIT | 读取 `Info.plist` |
| windows | 0.101 | MIT / Apache-2.0 | Windows 启动、打开、前台窗口、`.lnk` 图标提取（GDI/DIB）、进程名查询、系统区域名（`Win32_Globalization`）、系统剪贴板（`Win32_System_DataExchange` / `Win32_System_Memory` / `Win32_System_Ole`）、系统凭证库（`Win32_Security_Credentials`）与视频封面缩略图（`IShellItemImageFactory` + `GetDIBits`）；features 为 `Win32_Foundation`、`Win32_Globalization`、`Win32_Graphics_Gdi`、`Win32_Security_Credentials`、`Win32_Storage_FileSystem`、`Win32_System_Com`、`Win32_System_DataExchange`、`Win32_System_Memory`、`Win32_System_Ole`、`Win32_System_Threading`、`Win32_UI_Input_KeyboardAndMouse`、`Win32_UI_Shell`、`Win32_UI_WindowsAndMessaging`，未新增 crate |
| webview2-com / windows-core | 0.39.1 / 0.62.2 | MIT / Apache-2.0 | Windows 隐藏态 WebView2 内存优化（`ICoreWebView2_3::TrySuspend` / `Resume`、`ICoreWebView2_19::SetMemoryUsageTargetLevel`）；版本已在 Cargo.lock 中随 wry 0.58.2 引入，未新增 crate |
| scrypt | 0.11 | MIT / Apache-2.0 | `RAYCFG3` 加密导入文件的口令密钥派生（`N=16384, r=8, p=1, dkLen=32`），仅在用户主动导入时于内存调用 |
| aes-gcm | 0.10 | MIT / Apache-2.0 | `RAYCFG3` 加密导入文件的 `AES-256-GCM` 认证解密（含 16 字节 tag 校验） |
| flate2 | 1.1 | MIT / Apache-2.0 | `RAYCFG3` header 与解密后 payload 的 gzip 解压（带上限保护） |
| tauri-nspanel | 2.1.1 | MIT / Apache-2.0 | macOS 专用。把 Tauri 的窗口**子类化**为真正的 `NSPanel`（`NonactivatingPanel`），让面板在显示时**不抢走**前台应用的激活状态：微信等应用的红黄绿三点保持彩色、窗口阴影不被改写，同时面板仍可正常接收键盘与中文输入法输入。来源：crates.io `tauri-nspanel`（仓库 `ahkohd/tauri-nspanel`）。仅 macOS 生效，Windows 走原有普通窗口路径。 |

> `tauri-nspanel` 要求打开 Tauri 的 `macos-private-api` feature，并在 `src-tauri/tauri.conf.json` 中设置 `app.macOSPrivateApi = true`。该开关只影响 macOS，且意味着本应用不能提交到 Mac App Store（本项目为私人自用，无影响）。

## 前端与插件运行时

### 可选的 Windows 本机 OCR

| 组件 | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| [Tesseract OCR](https://github.com/tesseract-ocr/tesseract) | 5.x CLI | Apache-2.0 | 识别用户已授权的截图。只调用已安装在 Program Files 的程序，使用本机已有简体中文、繁体中文和英文字库。应用不下载、不捆绑 OCR 程序或模型。 |

测试依赖另记：Rust crates.io `tempfile` 3.27.0（MIT / Apache-2.0），用于 core 与 platform 的隔离测试夹具（本轮起 platform dev-dependencies 亦使用）。

| 组件 | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| react / react-dom | 19.3 | MIT | 界面 |
| vite / @vitejs/plugin-react | 8.4 / 6.3 | MIT / Apache-2.0 | 前端构建 |
| typescript | 5.9 | Apache-2.0 | 类型检查 |
| @tauri-apps/api / @tauri-apps/cli | 2.13 | MIT / Apache-2.0 | 前端 IPC 与打包命令行 |
| react-reconciler | 0.34 | MIT | 插件运行时把 React 树序列化为 JSON |
| esbuild | 0.28 | MIT | 打包插件运行时与示例插件 |

## 随包数据（非代码依赖）

| 数据 | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| Unicode Unihan Database · `Unihan_Readings.txt`（仅取 `kHanyuPinlu` / `kMandarin` / `kXHC1983` / `kTGHZ2013` 字段） | Unicode 18.0.0 | Unicode Terms of Use / Unicode Data License（允许再分发，非 copyleft） | 生成 `src-tauri/crates/core/src/index/pinyin_table.rs`：GB2312 6763 个汉字的无声调音节表（约 62 KB rodata），供中文应用名的全拼与首字母匹配。派生表只存 ASCII 音节，不含词典原文；生成脚本 `scripts/generate_pinyin_table.py`。未引入任何第三方 crate。 |
| Unicode Emoji · [`emoji-test.txt`](https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt) 与 Unicode CLDR · `annotations/{en,zh}.xml`、`annotationsDerived/{en,zh}.xml` | Emoji 17.0；注释来自 CLDR main | Unicode Terms of Use / Unicode Data License（允许再分发，非 copyleft） | 由 `scripts/generate-emoji-data.mjs` 生成按需加载的 `src/lib/emojiCatalog.ts`。当前目录含 1,910 条 Emoji（含肤色支持标记与中英文名称/关键词）和 240 条常用符号。字符清单按发布版本固定，避免引入系统字体尚未覆盖的项目。 |

## 仅参考、未复制代码

## 运行时依赖（前端）

| 依赖 | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| [@tanstack/react-virtual](https://github.com/TanStack/virtual/tree/main/packages/react-virtual) | 3.15.4 | MIT | npm React 适配器，支持 React / React DOM 19，共享虚拟列表 Hook，首页首用 |
| [@tanstack/virtual-core](https://github.com/TanStack/virtual/tree/main/packages/virtual-core) | 3.22.2 | MIT | 上述适配器锁定的 npm 传递依赖，范围计算、尺寸测量和屏外定位 |
| `lucide-react` | `^1.96.0` | ISC | 按需引入的统一矢量 UI 图标（内置命令、筛选下拉、操作面板等），支持 tree-shaking |
| `tailwindcss` / `@tailwindcss/vite` | `^4` | MIT | Tailwind CSS v4 原子化样式框架与 Vite 插件，仅打包实际使用的类名 |
| `clsx` | `^2` | MIT | 条件 className 拼接（shadcn/ui 工具函数 `cn()`） |
| `tailwind-merge` | `^3` | MIT | Tailwind 类名冲突合并（shadcn/ui 工具函数 `cn()`） |
| `class-variance-authority` | `^0.7` | Apache-2.0 | 组件变体样式管理（Button / Badge 等） |
| `@radix-ui/react-slot` | `^1` | MIT | shadcn/ui `asChild` 多态渲染原语 |
| `@radix-ui/react-switch` | `^1` | MIT | 无障碍开关原语 |
| `@radix-ui/react-dialog` | `^1` | MIT | 无障碍对话框原语 |
| `@radix-ui/react-separator` | `^1` | MIT | 无障碍分隔线原语 |
| `ureq`（`src-tauri`） | `2.12` | MIT OR Apache-2.0 | 扩展商店远程下载扩展压缩包（仅启用 `tls`） |
| `webpki-roots`（`src-tauri`） | `0.26` | CDLA-Permissive-2.0 | 插件 `Network.fetch` 的自定义 TLS connector 校验 HTTPS 证书；版本已随 `ureq` 的 `tls` feature 锁定在 Cargo.lock |

## 开发与静态检查依赖（不打入发行包）

| 依赖 | 版本 | 许可证 | 用途 |
| --- | --- | --- | --- |
| `eslint` / `@eslint/js` | `^10` | MIT | 前端静态代码规范检查 |
| `typescript-eslint` | `^8` | MIT | TypeScript 解析与静态规范检查（含变量提前引用 TDZ 检测） |
| `eslint-plugin-react-hooks` | `^7` | MIT | 强制检查 React Hooks 规则（禁止条件/提前返回后调用 Hook、依赖数组校验与渲染期纯度检查） |
| `eslint-plugin-react-x` | `^5` | MIT | React 19 JSX 与组件规范检查（缺 key、嵌套定义组件、条件渲染泄漏、重复 key 等） |
| `eslint-plugin-react-dom` | `^5` | MIT | React DOM 安全与语义检查（缺 button type、危险 HTML、`target="_blank"` 安全属性等） |
| `eslint-plugin-react-refresh` | `^0.5` | MIT | Vite Fast Refresh 热更新边界提示 |
| `globals` | `^17` | MIT | 浏览器 / Node 运行环境全局变量定义 |

## 仅参考、未复制代码
| 项目 | 许可证 | 说明 |
| --- | --- | --- |
| Tinycast（`abue-ammar/tinycast` @ 78ad5a9b） | AGPL-3.0 | 只读参考设计与实现思路，不复制源码。已参考搜索排序、插件协议（元素槽位与处理器句柄）、焦点还原。后续还将对照其 Raycast API 兼容层、插件安装与宿主能力，详见 [TINYCAST_COMPATIBILITY.md](TINYCAST_COMPATIBILITY.md)。 |

## 复用 Tinycast 代码的规则

默认不复制。确需复用时，先在本文件记录来源文件、提交版本、改动内容、授权与所需声明，并评估 AGPL-3.0 对本项目分发方式的影响，再动手移植。
