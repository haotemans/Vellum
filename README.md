# 绘格

本地插画与漫画工作台。白色画布、右侧生成参数、底部最近图片；素材、出图和标签词库都留在本机。使用 Rust + GPUI，Windows 优先。

## 下载试用

**[下载 Windows x64 预览版](https://github.com/haotemans/huige/actions/runs/48725501584/artifacts/16491778041)** · [其他构建](https://github.com/haotemans/huige/actions/workflows/windows-build.yml)

这是 [PR #2](https://github.com/haotemans/huige/pull/2) 中包含顶栏 Agent 的构建。登录有仓库权限的 GitHub 账号后下载 ZIP，解压出 `huige.exe`，放进项目的 `dist` 目录并双击。只试用不需要安装 Rust、Visual Studio 或 GitHub CLI。下载过期或要试其他提交时，去「其他构建」选择对应版本。编译和打包已通过，Windows 实机交互尚未验收。

## 打开后从哪开始

- **插画**：导入一张图片，或从「资产中心」选择「在插画中打开」。底部可翻看最近图片，右侧「属性」查看原图尺寸。
- **漫画**：左栏「创作过程」可新建幕与空白分镜，填写并保存本地备注。也可打开独立的四格样例《末班车》，点分镜改对白，再导出 3072 × 4096 PNG。样例预览和导出每格最多渲染 20 字；新建分镜暂不支持文字框或导出。
- **生成与图库**：右侧调整正负提示词、单个画师权重和 NovelAI 参数。资产中心分别保存「素材」和「出图」，漫画导出会尝试归档到「出图」。
- **Agent**：点第一行右侧的对话图标打开独立弹窗，不占绘画侧栏。可以用内置 Skills 读取、更新或撤销分镜对白，也能整理 NovelAI 草稿。[操作说明](docs/agent/skills.md)。也可打开[分模型提示词](docs/agent/prompt-writer.md)，分别预览 Anima 和 NovelAI 的写法。不联网，不使用对话模型。

> **翻图和套用参数是两件事。** 翻图只换预览；点「套用参数」才读取 NovelAI PNG 内的生成记录，包括原尺寸。比如套用一张 896 × 1152 的图后，三档预设不会高亮。点击画幅图形可切回竖图 **832 × 1216**、方图 **1024 × 1024** 或横图 **1216 × 832**。

## 安装离线词库

从 [Tag library 工作流](https://github.com/haotemans/huige/actions/workflows/tag-library.yml) 的成功运行下载 `huige-tag-library`。解压后把 `tags.sqlite` 放在 `huige.exe` 旁边，在该目录打开 PowerShell，执行一次：

```powershell
.\huige.exe tag install .\tags.sqlite
```

之后打开右侧「生成」，就能离线搜画师、角色和通用标签，点击加入正向或负向提示词。词库只是标签数据，不附带图片，也不把投稿总量当成静态图数量。

## 当前范围

真实模型调用和通用项目双向同步尚未接入。内置四格支持本地对白同步；风格实验室仍为空，云团界面暂缓。绘格不提供云同步。

[界面说明](docs/design/workspace.md) · [离线词库](docs/tag-engine.md) · [本地图库](docs/gallery.md) · [源码构建与实机验收](docs/windows-build.md) · [文档索引](docs/README.md) · [更新记录](CHANGELOG.md)
