# 绘格工程骨架

保留 GPUI 原型。Cargo workspace 包含应用与 huige-core，统一使用根目录锁文件。

- 四个工作空间：插画、漫画、风格实验室、资产中心。
- 本地数据，无账号、云同步、遥测。在线生图及 Agent API 仅发送必要数据。资产中心的图片原件、缩略图和元数据按条目本地存储，GUI 与 CLI 通过同一个 Core 图库接口读写。
- 模型注册按模型 ID 与后端区分：云 API、ComfyUI、Rust Native；目标模型包括 NovelAI、GPT Image、Banana、Seedream、Krea 2、Anima、NoobAI、MOSS。实际能力需验证。
- GUI 与 Agent 共享命令、事件、版本及撤销；内置四格的对白编辑与底层 Skills 现在共享本地 DialogueBook，按分镜版本校验写入；通用画布事务、持久化和跨进程事件订阅待实现。
- 本地 Danbooru SQLite/FTS5 已接入 GPUI、CLI 与类型化 Agent Tools。画师配方版本、实验矩阵、任务调度、可扩展 Skills 和模型推理适配器待实现；内置工具见 [Skills](agent/skills.md)。
- 推理进程隔离；原生后端框架和 GPU 调度需实测。
- 当前 core 是接口和基础逻辑，不包含真实推理或 API 调用。

测试：cargo test --locked -p huige-core
