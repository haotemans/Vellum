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

默认不读取项目。如明确需要外部助手读取已保存的正负提示词及版本，在参数数组末尾追加 "--allow-prompt-read" 并重启服务，才会出现 huige_saved_prompt。外部客户端可能将工具返回值发给其模型提供商。移除该参数并重启即可撤销。没有写入、生图、任意路径读取或聊天记录访问工具。

按 [MCP 标准输入输出](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports)逐行传输 JSON-RPC，单条请求含换行最多 128 KiB。仅实现初始化、ping、工具列表与调用。客户端配置示例不代表所有版本均已实测。
