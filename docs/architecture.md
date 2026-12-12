# 绘格工程骨架

保留 GPUI 原型。Cargo workspace 统一用根目录锁文件。当前不是全量拆分，已落地的边界是：

| 包 | 已实现的职责 |
| --- | --- |
| 根目录 `huige-gpui-poc` | 桌面 UI/CLI 入口、交互与界面组装，调用 Core 和 Agent |
| `huige-core` | 项目状态、存储、分镜提案校验、应用与撤销；不依赖 HTTP 客户端 |
| `huige-agent` | 读取单幕快照，按工作区限制工具，运行可停止的模型-工具循环，输出待审批提案 |
| `huige-provider` | 不依赖其他绘格 crate；兼容 Chat Completions 的 HTTPS 传输、鉴权、超时和响应校验 |

依赖方向：应用 → Core／Agent；Agent → Core／Provider。画布、渲染、存储 crate、通用 Agent Runtime、Skills 引擎及其他工作区仍未独立，不建空壳占位。

- 四个工作空间：插画、漫画、风格实验室、资产中心。
- 本地数据，无账号、云同步、遥测。在线生图及 Agent API 仅发送必要数据。资产中心的图片原件、缩略图和元数据按条目本地存储，GUI 与 CLI 通过同一个 Core 图库接口读写。
- 模型注册按模型 ID 与后端区分：云 API、ComfyUI、Rust Native；目标模型包括 NovelAI、GPT Image、Banana、Seedream、Krea 2、Anima、NoobAI、MOSS。实际能力需验证。
- [本地协同 ADR](adr/0003-studio-sync.md) 记录 SQLite 事务、单调版本、增量订阅及撤销。已接入插画正负提示词、示例四格、自建分镜和选择。通用画布命令、多项目切换和历史压缩待实现。
- 本地 Danbooru SQLite/FTS5 已接入 GPUI、CLI 与类型化 Agent Tools。画师配方版本、实验矩阵、任务调度、可扩展 Skills 和模型推理适配器待实现；内置工具见 [Skills](agent/skills.md)。
- 推理进程隔离；原生后端框架和 GPU 调度需实测。
- Core 不调用 API；创作 Agent 单幕规划使用 Provider 的文本 API。生图与本地推理适配未接入。

测试：`cargo test --locked -p huige-core -p huige-agent -p huige-provider`。Windows CI 另从 Actions 下载便携产物，运行 `--data-dir` 验证包内数据目录；这不等于 GUI 实机验收。
