# Windows EXE：下载、构建与验收

桌面端已全线迁移至 Longbridge Native Shell（`apps/workbench`，NSH v0.10.1，底层 GPUI 渲染），不再保留旧版独立 `huige-gpui-poc`。

## 下载到独立目录

1. 从 [Windows EXE 工作流](https://github.com/haotemans/huige/actions/workflows/windows-build.yml) 选择目标提交的成功运行，核对提交 SHA 与运行编号。
2. 下载 `huige-windows-x64` 并完整解压到一个新目录（保留 `Huige.exe` 同级的 `nsh/`、`huige-cli.exe`、`VERSION.txt`），双击 `Huige.exe` 启动。

已登录 GitHub CLI 时：

```powershell
# 当前分支最近一次成功构建
.\scripts\download-dist.ps1

# 指定 Actions 运行编号
.\scripts\download-dist.ps1 -RunId <RunId>

# 下载同一运行的便携版
.\scripts\download-dist.ps1 -RunId <RunId> -Portable
```

脚本先下载到独立临时目录，校验包内容和运行编号后，才放到 `dist/<产物名>-<运行编号>/`。已有同名目录会报错，不覆盖、不更新旧目录。失败也不会清空 `dist/`。

默认模式数据保存在 `%LOCALAPPDATA%\Huige`。便携版在 `portable.flag` 同级的 `data/` 保存数据。先关闭旧版并备份；新版本另行解压，不将空 `data/` 覆盖到旧目录。

## 从源码构建与测试

Windows x64 需安装 Rust stable（MSVC 工具链）、Python 3.12（Pillow）与 Longbridge NSH v0.10.1：

```powershell
# 核心工作区与原生扩展单测
cargo test --locked --workspace
cargo test --locked --manifest-path apps/workbench/ext/huige-native/Cargo.toml

# 生成 57 号色环 PNG 图标
python scripts/build-icon.py

# 启动或打包 NSH 工作台
Push-Location apps/workbench
nsh test -j 1
nsh run
nsh package --target windows --out ..\..\dist\nsh-win
Pop-Location
```

`Windows EXE` 工作流并行执行 `test-nsh`（`nsh test -j 1`）与 `build`（`nsh package --target windows` + `cargo build --release --locked -p huige-cli`），再由 `verify-portable` 校验下载产物。

## 实机验收要点

记录对应的提交 SHA、Actions 运行编号、Windows 版本、显示缩放与实际结果：

- 双击独立解压目录里的 `Huige.exe`，核对应用图标、窗口标题「绘格」及四大工作空间（插画、漫画、风格实验室、资产中心）切换。
- 检查顶栏「主题」切换（四套 Apple Liquid Glass 主题）、「工作栏」四分页（参数 / 角色 / 发包 / 助手）及 NovelAI 官方 / Langbai / YesNovelAI 接口切换与限制提示。
- 在正向提示词输入并点击词条权重条，核对 `weight::tag::` 实时写回、自动保存、微软拼音输入法组合及跨进程（`huige-cli.exe`）同步与撤销。
- 核对不同窗口尺寸与 100% / 150% DPI 缩放下的滚动、布局与关闭未保存确认。
