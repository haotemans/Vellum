# 从外部助手调用绘格

使用稳定位置的单文件 Vellum.exe。在相应客户端合并以下配置，替换示例绝对路径，保留其他服务。客户端通过标准输入输出启动子进程，无需先启动工作台。不需要 API Key 或监听端口。

## Codex

在 [Codex MCP 配置](https://developers.openai.com/codex/mcp/)中加入以下 TOML。

```toml
[mcp_servers.huige]
command = "D:/Apps/Vellum.exe"
args = ["--cli", "mcp"]
```

## Antigravity 和 Gemini CLI

在 [Antigravity](https://antigravity.google/docs/mcp/?tab=ide) 的 MCP 配置文件或 [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/) 的 settings.json 中合并以下 JSON。其他 Gemini 桌面产品需要独立确认是否支持本地 stdio。

```json
{
  "mcpServers": {
    "huige": {
      "command": "D:/Apps/Vellum.exe",
      "args": ["--cli", "mcp"]
    }
  }
}
```

## 权限与验收

重载客户端后，确认发现两个工具。可要求助手用 huige_search_styles 搜索 5 或 4.5 版内置画师串，或用 huige_parse_prompt 解析传入的 0.70::artist:ciloranko::。前者支持 query 和 offset，每页最多 12 条。后者接收 text，最多 4096 个字符。

外部客户端可能将工具返回值发给其模型提供商。按需选择一种启动方式，修改后重启 MCP 进程。移除授权参数并终止旧进程即可收回访问权。

|启动参数|项目权限|
|---|---|
|`--cli mcp`|只提供两个公共工具，不访问项目|
|`--cli mcp --allow-prompt-read`|增加 huige_saved_prompt，仅可读取已保存的正负提示词、版本和撤销目标|
|`--cli mcp --allow-prompt-write`|增加当前本地工作室的提示词快照、变更历史、保存和撤销，允许撤销用户修改。仅为可信客户端开启|

写入授权对该进程持续有效。外部助手可以直接修改项目提示词，绘格窗口不再逐次确认。以上权限单独使用时不开放生图、文件浏览、漫画修改或聊天记录。切换数据目录后重启连接。请让共享同一数据目录的客户端使用新版程序，旧版无法识别来源为 mcp 的事件。

### 双向协作流程

1. 在上述配置中将 args 改为 `["--cli","mcp","--allow-prompt-write"]`。先用 huige_saved_prompt 读取 version。所有版本均为十进制字符串。
2. huige_patch_prompt 接受 `{"expectedVersion":"7","positive":"night sky"}`。示例中的版本请换成实读值。省略字段保留，空字符串清空。每个字段最多 6000 个字符且不超过 16 KiB。保存结果给出新版本和 undoVersion。
3. 用 huige_prompt_changes 读取 `{"after":"7"}`。按 nextVersion 续读，hasMore 为真时继续，以版本去重。reset 为真时丢弃旧游标和历史缓存，以 snapshot 恢复。界面仅同步已提交内容，未保存输入及临时模型草稿不会被外部读取。
4. huige_undo_prompt 接受 `{"expectedVersion":"8","targetVersion":"8"}`。分别来自刚读取的 version 和 undoVersion，二者不一定相同。只允许撤销栈顶提示词，不能跳过分镜操作。遇到版本冲突先重新读取和核对，禁止自动覆盖。

内置助手可查询同一组画风、解析提示词和提出修改或撤销建议。用户在窗口确认后才提交。两边共用版本与撤销历史，不共享对话内容。详见[运行时设计](adr/0013-agent-runtime.md)。

按 [MCP 标准输入输出](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)逐行传输 JSON-RPC，单条请求含换行最多 128 KiB。仅实现初始化、ping、工具列表与调用。客户端配置示例不代表所有版本均已实测。

### 漫画和资产

在原有参数后按需追加以下授权。提示词权限不会自动开启这些工具。

|启动参数|新增权限|
|---|---|
|`--allow-studio-read`|huige_read_selected_comic_panel 读取选中分镜，huige_list_assets 分页读取图库元数据，huige_read_asset_mark 查询已发布作品的收藏、星级及版本。均不返回路径或原图|
|`--allow-comic-write`|需工作室读取权限。先在同一连接读取分镜，再用 huige_save_selected_comic_note 提交 panelId、expectedVersion 和 note。可在漫画页撤销栈顶修改|
|`--allow-asset-mark`|需工作室读取权限。huige_set_asset_mark 接收 assetId、expectedVersion、favorite、stars（0 至 5）。只修改已发布作品的标记，使用标记版本，保留原文件|

### 生图

Windows 单文件程序的两种方式都需要 `--allow-studio-read` 和提示词读或写权限。先调用 huige_saved_prompt，再传入字符串 expectedVersion。工具没有密钥、路径和任意服务地址参数。

- 加 `--allow-image-review` 后，huige_request_image_review 另需 requestId。到插画页点「核对 MCP 生图申请」，核对工作台参数、参考图和费用后确认或取消。申请本身不发送。
- 加 `--allow-image-once=novelai:20:job-001` 后，huige_generate_image 只接收 expectedVersion。该示例允许对已配置的 NovelAI 服务立即发出一张图，按本地配置预留最多 20 积分。请自行替换预算及非敏感授权编号。示例参数如下。

```toml
args = ["--cli", "mcp", "--allow-prompt-read", "--allow-studio-read", "--allow-image-once=novelai:20:job-001"]
```

内置助手可用 `Vellum.exe --allow-image-once=novelai:20:job-002` 启动。在对应服务绑定的项目里输入「/生图」即可使用已保存的提示词，或让已配置的对话模型发起生图。无匹配授权时进入工作台审核。手动生图设置独立。

直出只发送保存的提示词，不附参考图或角色。novelai 使用 4.5 Full、832×1216、23 步，含负面词。gpt_image 使用 gpt-image-2.6-flare、1024×1024，gemini 使用 gemini-3.1-flash-image、1:1，后两者上限单位为百万分之一美元。上限约束本地配置的单次预留额，总预算仍生效，实际收费由服务商决定。只授权可信客户端，允许它发出付费请求。若同时开放提示词写入，它可以先改提示词再生图。

同一数据目录内每个授权编号对应一个任务，跨重启复用。结果不明时先查调用中心，不要换编号重试。新任务需用新编号启动。变更数据目录或服务配置前请先停止已授权进程。

生成记录的 source 由宿主写入，仅接受 gui、assistant、mcp。历史记录可以没有该字段。来源用于审计，授权仍由宿主独立检查。
