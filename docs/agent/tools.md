# Agent Tools：本地工具边界

绘格提供三个类型化工具，统一经 Rust Core 分派。目前没有连对话 API，也没有 MCP、跨进程 GUI 通道、Shell 或出图权限。

| 工具 | 行为 |
| --- | --- |
| `lookup_tag` | 支持 `artist`、`character`，从本地词库只读搜索，最多 12 条。不查询网络。 |
| `read_selected_panel` | 读取宿主选中的漫画分镜、对白与版本。模型不传分镜 ID，也不能改变选择。顶栏 Agent 的「读取对白」使用这个入口。独立 CLI 不连接正在运行的 GUI，因此直接报告没有选中分镜。 |
| `submit_prompt_draft` | 返回待用户确认的草稿；不修改画布、模型设置或提示词，不出图。正向必填，`negative` 省略时保留原负面；显式空串代表确认时可清空。 |

本地「写提示词」预览使用同一草稿校验。点击「应用」之前不会改变生成面板，模型要一致，草稿与当前提示词也必须与预览时一致，否则要求重新预览。应用不会发送出图任务。

CLI 是给开发者与本地 Agent 使用的工具入口，你日常仍使用 GUI：

```powershell
.\huige.exe agent tools
.\huige.exe agent tool-call '{"name":"lookup_tag","arguments":{"category":"character","query":"初音未来"}}'
.\huige.exe agent tool-call '{"name":"submit_prompt_draft","arguments":{"model":"anima","positive":"masterpiece, a rainy street"}}'
```

第二条依赖已安装的离线词库。第三条只输出 `needs_user_approval`，不会在另一个窗口中创建草稿或改变状态。这批工具尚未注册到聊天模型；等接入模型后，由宿主把当前工作区、词库、输出预览和审批路径接给它。
