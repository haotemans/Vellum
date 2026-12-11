# 绘格

绘格是面向插画和漫画的本地创作工作台，采用 Rust + GPUI，Windows 优先。项目、素材、出图和离线词库保存在本机，不做云同步。当前是开发预览，不包含可用的生图或 Agent 后端。

## Windows 试用

打开 [Windows EXE 工作流](https://github.com/haotemans/huige/actions/workflows/windows-build.yml)，选与你要试的提交对应的成功构建，下载 `huige-windows-x64`。把解压后的 `huige.exe` 放入仓库的 `dist` 文件夹，双击运行；试用预编译版不需要 Rust、Visual Studio 或 GitHub CLI。测试 PR 时要选该 PR 的构建，不要误用较旧的 main 版。详见 [下载、源码构建与验收](docs/windows-build.md)。

## 工作台怎么用

1. **插画**：导入一张图，或在资产中心选「在插画中打开」。滚轮缩放、拖动画布；用「适应窗口」回到初始视图。文件名和尺寸在右侧「属性」。画布底部的「最近图片」可收起，可以点缩略图或用左右按钮翻看。
2. **漫画**：打开内置四格《末班车》，选中分镜编辑独立对白，导出 3072 × 4096 PNG。它仍是原型：每格最多渲染 20 字，不适合长对白。
3. **资产中心**：在「素材」「出图」之间切换，批量导入或预览本地图片。漫画导出的 PNG 会尝试归档到「出图」，归档失败不影响已导出的文件。
4. **生成**：在右栏选择模型，编辑正负提示词。NovelAI 面板支持逐画师权重、CFG、采样器、步数和三种图形化画幅。当前只编辑参数，不会调用模型。
5. **Agent**：点击第一行右侧的对话图标打开独立弹窗，不占绘画侧栏。当前可写草稿，但后端未接入，不能发送。

首次使用标签词库，下载并解压 [Tag library 工作流](https://github.com/haotemans/huige/actions/workflows/tag-library.yml) 的 `huige-tag-library`，把 `tags.sqlite` 和新版 EXE 放在同一目录，从该目录执行：

```powershell
.\huige.exe tag install .\tags.sqlite
```

之后在「生成」里按画师、角色、通用标签离线查找，点选即可加入提示词。数据库安装目前是一次性命令，日常使用在 GUI。详见 [离线词库](docs/tag-engine.md) 和 [本地图库](docs/gallery.md)。

## 预览边界

- 顶栏以图标切换工作区，悬停显示名称，当前项使用淡紫底。风格实验室仍是空状态。
- 云团界面暂停；真实推理、Agent 与 GUI 的项目编辑双向同步未实现。CLI 是 Agent 和开发工具入口，不是日常创作界面。
- 编译成功不等于实机验收。Windows 窗口、滚动与缩放、DPI 和微软拼音请按 [验收清单](docs/windows-build.md#实机验收) 核对。

[文档索引](docs/README.md) · [界面设计](docs/design/workspace.md) · [更新记录](CHANGELOG.md)
