# 发布与打包路径

本仓库参考 `saymint` 的打包分工，避免消耗 GitHub Actions 的 macOS 免费时长。

## 硬性规定

- **macOS 打包只能在本机执行**：在本地 Mac 上运行 `npm run app:build` 产出 `Flickdash.app` 和 DMG。托管工作流中不再保留 `macos-*` 构建作业。
- **Windows 打包优先走 GitHub Actions 托管 runner**：额度可用时手动触发 `.github/workflows/ci.yml`（`windows-latest`），不设 `push` / `pull_request` 自动触发。
- **Actions 额度不足时，Windows 改走自托管 runner**：手动触发 `.github/workflows/windows-self-hosted.yml`，在标签为 `flickdash-win` 的 Windows 电脑上构建并上传安装包。

## 怎么触发

| 平台 | 路径 | 触发方式 |
| --- | --- | --- |
| macOS | 本机打包 | 本地执行 `npm run runtime:build && node scripts/build-example-plugin.mjs && npm run app:build` |
| Windows（默认） | GitHub Actions 托管 | Actions 页面手动触发 `CI`（`workflow_dispatch`） |
| Windows（备用） | Windows 自托管 | Actions 页面手动触发 `Windows Self-hosted Build`（`workflow_dispatch`） |

## 初始化 Windows 自托管 Runner

在 x64 Windows 电脑上用普通用户 PowerShell 运行：

```powershell
.\scripts\setup-flickdash-windows.ps1
```

脚本会检查/安装 VS 2022 Build Tools、Git、GitHub CLI、Node.js LTS、Rust MSVC 工具链，下载 GitHub Actions Runner（校验 SHA-256），并以标签 `flickdash-win` 注册到 `tianwening/flickdash`。注册完成后在 `%LOCALAPPDATA%\Flickdash-Runner` 中运行 `.\run.cmd` 即可接收任务。

## 配置后台常驻与开机自启

注册完成后，运行以下命令把 runner 挂到后台并注册「登录后自动启动」计划任务（隐藏窗口）：

```powershell
.\scripts\install-flickdash-autostart.ps1
```

如需为 runner 的子进程（`git`/`cargo`/`npm`）配置代理，可传入 `-Proxy` 参数：

```powershell
.\scripts\install-flickdash-autostart.ps1 -Proxy 'http://127.0.0.1:7890'
```

脚本会停止同目录的前台 runner、写入启动脚本 `start-hidden.ps1`、注册计划任务 `Flickdash Actions Runner` 并立即启动校验进程状态。

## 体积与资源校验

- 单平台、单架构 Release 安装包预算：≤ 15 MiB。
- Windows 构建与自托管构建均会校验 `Flickdash.exe` 与 `runtime.cjs` 是否存在，并上传安装包与 `bundle-size.txt` artifact。
