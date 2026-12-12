# 绘格

本地插画与漫画工作台。白色画布、右侧生成参数、底部最近图片；素材、出图和标签词库都留在本机。使用 Rust + GPUI，Windows 优先。

## 下载试用

**[查看 Windows 构建](https://github.com/haotemans/huige/actions/workflows/windows-build.yml)** · [便携版说明](docs/windows-build.md#下载便携版)

在目标提交对应的成功运行中，下载 `huige-windows-portable-x64`，完整解压后双击 `huige.exe`，保留同目录的 `portable.flag` 与 `data`。包内还有启动脚本、说明和素材示例。便携版不会搬动单 EXE 版的原有数据；单 EXE 仍可单独下载。离线词库另下。

## 打开后从哪开始

- **插画**：导入一张图片，或从「资产中心」选择「在插画中打开」。底部可翻看最近图片，右侧「属性」查看原图尺寸。
- **漫画**：左栏「创作过程」点「＋ 幕」（自动建首格），再到右侧「属性」点「＋ 文字框」，输入后点「保存文字」。手动分镜和对白不需要 API。只有内置四格样例《末班车》支持导出 3072 × 4096 PNG；自建和 Agent 新增分镜可编辑，暂不能导出。
- **生成与图库**：右侧调整正负提示词、单个画师权重和 NovelAI 参数。资产中心分别保存「素材」和「出图」，漫画导出会尝试归档到「出图」。
- **Agent**：顶栏 [创作 Agent](docs/agent/scene-planner.md) 打开后可收起，任务不会中断，画布也能继续编辑。通过自配的 HTTPS 文本 API，在漫画读本幕并提议新增分镜，在插画读当前提示词并提议调整。确认才写回，支持受保护的撤销；不自动出图。

> **翻图和套用参数是两件事。** 翻图只换预览；点「套用参数」才读取 NovelAI PNG 内的生成记录，包括原尺寸。比如套用一张 896 × 1152 的图后，三档预设不会高亮。点击画幅图形可切回竖图 **832 × 1216**、方图 **1024 × 1024** 或横图 **1216 × 832**。

## 离线标签词库

打开右侧「生成」即可搜索中文、原名和别名。例如在 NovelAI 下搜「荷兰角」会显示 `dutch angle`，悬停可看「倾斜构图」。内置 91,580 个标签，无需额外下载。

如需更多标签和关联查询，可从 [Tag library 工作流](https://github.com/haotemans/huige/actions/workflows/tag-library.yml) 的成功运行下载 `huige-tag-library`。解压后把 `tags.sqlite` 放在 `huige.exe` 旁边，在该目录打开 PowerShell，执行一次：

```powershell
.\huige.exe tag install .\tags.sqlite
```

点击搜索结果即可加入正向或负向提示词。词库只是标签数据，不附带图片，也不把投稿总量当成静态图数量。

## 当前范围

创作 Agent 可选用自配的 HTTPS 文本 API；生图 API 和外部工具的实时双向同步尚未接入。内置四格支持本地对白同步；风格实验室仍为空，云团界面暂缓。绘格不提供云同步。

[界面说明](docs/design/workspace.md) · [离线词库](docs/tag-engine.md) · [本地图库](docs/gallery.md) · [源码构建与实机验收](docs/windows-build.md) · [文档索引](docs/README.md) · [更新记录](CHANGELOG.md)
