# Windows 单文件 EXE 构建与验收

## 下载

从 [Windows EXE 工作流](https://github.com/haotemans/Vellum/actions/workflows/windows-build.yml) 选择目标提交的成功运行，核对 SHA 与运行编号。下载 `huige-windows-x64`，解开 GitHub 提供的 ZIP 后，双击唯一的 `Vellum.exe`。可单独移动该文件，无需安装 NSH、Rust、Python 或另带资源目录。

已登录 GitHub CLI 时，在仓库根目录运行以下任一命令。

```powershell
.\scripts\download-dist.ps1
.\scripts\download-dist.ps1 -RunId <运行编号>
```

脚本先在临时目录校验 EXE 版本资源中的运行编号和提交号格式，再放入 `dist/huige-windows-x64-<运行编号>/`。同名目录不会覆盖。`-Portable` 仅适用于提供便携包的历史运行。

默认项目数据仍在 `%LOCALAPPDATA%\Huige`。不要覆盖旧便携目录或移除其中的 `portable.flag`，该标记会让 Core 继续使用旁边的 `data/`。新 EXE 自带 CLI，在 PowerShell 中使用管道等待 GUI 子系统进程并接收输出。

```powershell
.\Vellum.exe --cli --data-dir | Out-Host
.\Vellum.exe --cli agent snapshot | ConvertFrom-Json
```

## 构建

在 Windows x64 上安装 Rust stable MSVC、Windows 10/11 SDK、Python 3.12 和 Pillow、Longbridge NSH 0.10.1。在仓库根目录运行以下命令。

```powershell
cargo test --locked --workspace
cargo test --locked --manifest-path apps/workbench/ext/huige-native/Cargo.toml
Push-Location apps/workbench
nsh test -j 1
Pop-Location
.\scripts\build-windows.ps1
.\scripts\test-windows-exe.ps1 -Directory dist/single -RunId 0 -Source (git rev-parse HEAD)
```

构建脚本将 NSH 发行字节码、图标和 CLI 链接进 `dist/single/Vellum.exe`。本地运行编号默认为 0。设计见 [ADR 0007](adr/0007-windows-single-exe.md)。

## 验收

工作流运行 NSH 测试，并下载本次构建，核验单文件布局、版本和隔离 Core 快照。实机验收记录提交、运行编号、Windows 版本、缩放和结果。将对应产物放在全新目录，用临时测试项目启动，检查窗口标题、图标、四大工作空间和右栏滚动。点提示词进入权重浮层，验证拖动预览、松手写回、0.01 微调、数值输入与重置。另行验证不同窗口尺寸、100% / 150% DPI、微软拼音、关闭确认、跨进程同步与撤销。
