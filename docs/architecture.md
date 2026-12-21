# 绘格工程骨架

桌面端已全线迁移至 Longbridge Native Shell 工作台（`apps/workbench`，底层由 NSH 的 GPUI 渲染），独立的根 `huige-gpui-poc` 已移除，参见 [迁移 ADR](adr/0005-native-shell-workbench.md) 与 [HUIGE32 执行表](huige32/EXECUTION.md)。根目录 `Cargo.toml` 为纯 Cargo virtual workspace，统一管理核心 Rust crate 与 CLI。

| 包 | 已实现的职责 |
| --- | --- |
| `apps/workbench` | Longbridge Native Shell（TSX/Signals + Rust `ext/huige-native` 原生模块）桌面工作台，调用同一份 Core 和 Agent |
| `apps/cli` / `huige-cli` | 无 GUI 的独立命令入口，复用 Core 的项目、素材、标签和审批逻辑；不依赖桌面框架或 API Provider |
| `huige-core` | 项目状态、存储、分镜提案校验、应用与撤销；不依赖 HTTP 客户端 |
| `huige-agent` | 管理多轮对话上下文，按工作区限制工具，返回文字回复或待审批提案 |
| `huige-provider` | 兼容 Chat Completions 的文本传输和三家官方图像协议；NovelAI 复用 Core 的模型规则 |

依赖方向：NSH 桌面工作台（`apps/workbench/ext/huige-native`） → Core／Agent／Provider；CLI → Core；Agent → Core／Provider；Provider → Core（只复用模型规则）。CLI 不链接桌面框架。画布、渲染、存储 crate、通用 Agent Runtime、Skills 引擎及其他工作区仍未独立，不建空壳占位。

- 四个工作空间：插画、漫画、风格实验室、资产中心。
- 本地数据，无账号、云同步、遥测。在线生图及 Agent API 仅发送必要数据。资产中心的图片原件、缩略图和元数据按条目本地存储，GUI 与 CLI 通过同一个 Core 图库接口读写。
- 模型注册按模型 ID 与后端区分：云 API、ComfyUI、Rust Native；本轮生图只开放 NovelAI、GPT Image、Gemini 图像系列的官方路径；ComfyUI 与 Rust Native 保留原状态，不新增入口。
- [本地协同 ADR](adr/0003-studio-sync.md) 记录 SQLite 事务、单调版本、增量订阅及撤销。已接入插画正负提示词、示例四格、自建分镜和选择。通用画布命令、多项目切换和历史压缩待实现。
- NSH 的标签检索、CLI 与类型化 Agent Tools 复用 Core 本地 Danbooru/SQLite 词库。扩展 Skills 与本地推理待实现；内置工具见 [Skills](agent/skills.md)。
- 推理进程隔离；原生后端框架和 GPU 调度需实测。
- Core 不调用 API；创作 Agent 单幕规划使用 Provider 的文本 API。官方图像任务由受信任的桌面入口确认，Core 原子登记后由同一 Provider 传输，回执、原图及费用依据分开保存。参见[图像协议与回执 ADR](adr/0006-image-dispatch-and-receipts.md)。

测试：`cargo test --locked -p huige-core -p huige-agent -p huige-provider -p huige-cli`。Windows CI 另从 Actions 下载便携产物，运行两个 EXE 的 `--data-dir` 及独立 CLI 的 `agent snapshot` 验证包内数据目录；这不等于 GUI 实机验收。
