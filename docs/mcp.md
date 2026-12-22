# 从外部助手调用绘格

使用稳定位置的单文件 Huige.exe。在相应客户端合并以下配置，替换示例绝对路径，保留其他服务。客户端通过标准输入输出启动子进程，无需先启动工作台。不需要 API Key 或监听端口。

## Codex

在 [Codex MCP 配置](https://developers.openai.com/codex/mcp/)中加入以下 TOML。

```toml
[mcp_servers.huige]
command = "D:/Apps/Huige.exe"
args = ["--cli", "mcp"]
```

## Antigravity 和 Gemini CLI

在 [Antigravity](https://antigravity.google/docs/mcp/?tab=ide) 的 MCP 配置文件或 [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/) 的 settings.json 中合并以下 JSON。其他 Gemini 桌面产品需要独立确认是否支持本地 stdio。

```json
{
  "mcpServers": {
    "huige": {
      "command": "D:/Apps/Huige.exe",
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

写入授权对该进程持续有效。外部助手可以直接修改项目提示词，绘格窗口不再逐次确认。没有付费调用、文件浏览、漫画修改或聊天记录访问工具。切换数据目录后重启连接。请让共享同一数据目录的客户端使用新版程序，旧版无法识别来源为 mcp 的事件。

### 双向协作流程

1. 在上述配置中将 args 改为 `["--cli","mcp","--allow-prompt-write"]`。先用 huige_saved_prompt 读取 version。所有版本均为十进制字符串。
2. huige_patch_prompt 接受 `{"expectedVersion":"7","positive":"night sky"}`。示例中的版本请换成实读值。省略字段保留，空字符串清空。每个字段最多 6000 个字符且不超过 16 KiB。保存结果给出新版本和 undoVersion。
3. 用 huige_prompt_changes 读取 `{"after":"7"}`。按 nextVersion 续读，hasMore 为真时继续，以版本去重。reset 为真时丢弃旧游标和历史缓存，以 snapshot 恢复。界面仅同步已提交内容，未保存输入及临时模型草稿不会被外部读取。
4. huige_undo_prompt 接受 `{"expectedVersion":"8","targetVersion":"8"}`。分别来自刚读取的 version 和 undoVersion，二者不一定相同。只允许撤销栈顶提示词，不能跳过分镜操作。遇到版本冲突先重新读取和核对，禁止自动覆盖。

内置助手可查询同一组画风、解析提示词和提出修改或撤销建议。用户在窗口确认后才提交。两边共用版本与撤销历史，不共享对话内容。详见[运行时设计](adr/0013-agent-runtime.md)。

按 [MCP 标准输入输出](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)逐行传输 JSON-RPC，单条请求含换行最多 128 KiB。仅实现初始化、ping、工具列表与调用。客户端配置示例不代表所有版本均已实测。
