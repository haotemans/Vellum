# 素笺 · Vellum

> 原名绘格（Huige）。本仓库延续原项目及其开发历史。

本地插画与漫画创作工作台。桌面端全线采用 [Longbridge Native Shell (NSH)](https://nsh.dev/)（底层 GPUI 渲染、TSX/Signals + Rust `nshm` 原生模块）与共享 Rust Core；素材、出图、分镜和标签词库全部留在本地，Windows x64 优先。

## 仓库结构

Windows 程序已更名为 `Vellum.exe`。请更新快捷方式和外部 MCP 的启动路径。保留 `huige-*` 内部模块名称、Agent 接口和原数据目录。

- `apps/workbench`：Longbridge NSH 桌面工作台（TSX/Signals UI + `ext/huige-native` Rust 原生扩展）
- `apps/cli`：无 GUI 的独立命令行工具 `huige-cli`（主要供 Agent 与脚本调用）
- `crates/huige-core`：项目状态、SQLite 存储、事件同步、NovelAI 三家接口兼容规则、离线标签词库与本地图库
- `crates/huige-agent`：本地创作 Agent 与离线写词逻辑
- `crates/huige-provider`：OpenAI 兼容 HTTPS 文本传输、三家官方图像协议适配、ComfyUI 工作流离线预检
- `docs/`：架构决策记录（ADR）、设计规范与验收文档

## 下载与运行

**[查看 Windows 构建](https://github.com/haotemans/Vellum/actions/workflows/windows-build.yml)** · [Windows 构建与下载说明](docs/windows-build.md)

- **Windows 单文件桌面版**。从目标提交的 Actions 下载 `huige-windows-x64`，解压后双击唯一的 `Vellum.exe`。也可运行 `.\scripts\download-dist.ps1 -RunId <运行编号>` 下载到独立目录。默认数据保存在 `%LOCALAPPDATA%\Huige`，无需随 EXE 携带资源文件夹。
- **从源码本地调试**：安装 Rust stable 与 Longbridge NSH v0.10.1 后，在 `apps/workbench` 运行 `nsh run` 或 `nsh test -j 1`；核心测试运行 `cargo test --locked --workspace`。

## 图像服务

[三家官方图像服务、费用配置及验收边界](docs/live-image-services.md)。配置分离，写词不会触发生图；未获授权时不做真实请求。

## 离线标签词库

内置 91,580 个 Danbooru 标签，支持中文检索、中文释义与原标签插入。如需更多扩展标签，可从 [Tag library 工作流](https://github.com/haotemans/Vellum/actions/workflows/tag-library.yml) 下载 `huige-tag-library`，在 PowerShell 中运行 `.\Vellum.exe --cli tag install .\tags.sqlite | Out-Host` 安装到本地数据库。

[NSH 工作台说明](apps/workbench/README.md) · [三家接口兼容与主题规范](docs/design/novelai-3gateway-compat.md) · [离线词库](docs/tag-engine.md) · [本地图库](docs/gallery.md) · [Windows 构建与下载](docs/windows-build.md) · [文档索引](docs/README.md) · [更新记录](CHANGELOG.md)
