# ADR 0013 绘格 Agent Runtime

已实现插画提示词范围的本地协作。平台测试以对应提交的构建和验收记录为准。

Core 的 agent_tools::runtime 管理公共查询与宿主授权，命令落到同一个 Store。内置模型只能检索、解析、读取绑定的上下文及提出建议。每轮最多增加两次公共工具查询。宿主在确认时才授予该提案提交权限，未绑定项目不暴露项目能力。可见的恢复内容来自目标事件的历史记录，撤销不接受模型自行指定的替换文本。

MCP 默认无项目权限，只读模式不升级数据库。写模式由宿主启动参数限定，第一次读取后绑定本地工作室，工具参数不能指定路径、权限或来源。版本和撤销目标由同一个写事务验证。来源分别为 gui、agent、mcp 或 cli。旧程序不能反序列化 mcp 来源，参与协作的程序须一并升级。授权边界是受信任的本地宿主进程，不能用于隔离有本机文件权限的任意程序。

本地工作室的插画提示词为单一文档，事件以全局版本去重，包含来源、正负词和撤销目标。GUI 和 MCP 使用同一增量查询，按 nextVersion 恢复，断档按快照重置。写入失败或无变化不产生事件。未保存输入仍由窗口处理合并冲突。当前不提供跨设备同步、推送订阅、漫画写工具、远程执行或付费生图。

### Studio read slice

The project-bound assistant and opt-in MCP share Core projections for the selected saved panel and gallery metadata. The host supplies the root; model arguments cannot supply a path. Detached chats are not granted access. Studio writes and generation are not covered by this read slice.

The separate comic-write grant allows only the selected-panel note after a matching observation in the same MCP session. The comic transaction checks the version and stable panel ID again at commit. Asset mutations and image execution are separate from this grant.

A project-bound assistant can return a generation review proposal carrying only the observed prompt revision. The workbench rechecks that context, freezes its own settings, and always asks before dispatch. External MCP cannot dispatch generation directly.

MCP can submit an inert, version-bound review request to a separate local ledger. The workbench must inspect and confirm it before the normal generation dispatcher can run. Cancellation and duplicate claims cannot issue provider calls.

Both hosts use the published-artwork mark transaction. The assistant proposes a mark for user approval. External MCP writes require a separate launch grant and the exact asset mark revision.
