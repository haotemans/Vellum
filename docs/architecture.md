# 绘格工程骨架

保留现有 GPUI 原型和锁文件；第一步新增独立、无第三方依赖的 huige-core crate，后续接入 GUI 并迁移至 Cargo workspace。

- 四个工作空间：插画、漫画、风格实验室、资产中心。
- 本地数据，无账号、云同步、遥测。在线生图及 Agent API 仅发送必要数据。
- 模型注册按模型 ID 与后端区分：云 API、ComfyUI、Rust Native；目标模型包括 NovelAI、GPT Image、Banana、Seedream、Krea 2、Anima、NoobAI、MOSS。实际能力需验证。
- GUI 与 Agent 共享命令、事件、版本及撤销；当前仅工作空间状态，画布事务、持久化、事件订阅待实现。
- 本地 Danbooru SQLite/FTS5、画师串版本、实验矩阵、任务调度、Skills、模型适配器均待实现。
- 推理进程隔离；原生后端框架和 GPU 调度需实测。
- 当前 core 是接口和基础逻辑，不包含真实推理或 API 调用。

测试：cargo test --manifest-path crates/huige-core/Cargo.toml
