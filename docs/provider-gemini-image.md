# Google 原生生图（Nano Banana）

本适配器使用 Google 官方 HTTPS `generateContent`，不是 OpenAI 兼容接口，也不经过中转。这里列的是**请求/响应契约**；离线成功不表示账号可用或已完成付费联调。

|选择的模型 ID|用户可选内联参考图|请求选项|
|---|---:|---|
|`gemini-nano-banana-3`|0–14|宽高比；1K / 2K / 4K|
|`gemini-3.1-flash-image`|0–14|宽高比；1K / 2K / 4K|
|`gemini-2.5-flash-image`|0–3|宽高比；不发送分辨率参数|

- 没有输入图时是文生图；选定一张或多张图片才构造编辑请求。请求内只有当前提示词和本次明确选择的有序图片。将前一次结果选为输入是在新请求中做编辑，不是自动重传历史。
- 支持的共同宽高比：1:1、2:3、3:2、3:4、4:3、4:5、5:4、9:16、16:9、21:9。前两个模型另支持 1:4、4:1、1:8、8:1。不发送 Seed、CFG、负面词、任意像素宽高或 GPT quality。服务有而当前应用尚未提供的 8K、分层、遮罩及高级任务不自动启用。
- 凭据仅由后端经 `x-goog-api-key` 发给固定官方域名。无文件 URI 获取、无自动模型回退、无 Google Files/Interactions 上传或服务端会话操作。本协议不等同于对服务方数据保留政策的承诺。
- 返回的可见图片按位置解析；混排文字和思考阶段的中间图片不进入图库。纯文字、无图、安全拦截、格式错误、截断回复及超限各自报告。多图响应不能只取第一张。图片摘要、实际解码、持久化与原会话归属是上层产物流程的职责，不能用协议回放冒充真实验收。
- 请求采用本地 20 MB（含 base64 与文本的保守预算）上限；返回 JSON 不超过 48 MiB，图片总计不超过 32 MiB，最多接收 16 个图片 part。不主动拆成多次计费请求。额度、价格及调用耗费未知时不估造收费。
- 当前**不支持**将 Google 原生历史回合中的 opaque `thoughtSignature` 回传。原生多轮会话需保留同模型、同会话内真实返回的签名与原始 part 顺序；不可用图片 ID 或拼造历史替代，亦不应发布隐藏的思考图片。当前支持的是用户重新指定输入作品的连续创作。

**官方资料（2026-12-21 核对）**：[原生图像生成](https://aistudio.google.com/docs/image-generation)、[Nano Banana 3 模型及 generateContent 可用性](https://aistudio.google.com/docs/models/gemini-nano-banana-3)、[Gemini 3.1 Flash Image](https://aistudio.google.com/docs/models/gemini-3.1-flash-image)、[Gemini 2.5 Flash Image](https://aistudio.google.com/docs/models/gemini-2.5-flash-image)、[generateContent REST](https://ai.google.dev/api/generate-content)、[思考签名](https://ai.google.dev/gemini-api/docs/thought-signatures)。

离线回归：`cargo test --locked -p huige-provider gemini_image`。测试使用本地生成的 PNG 和合成 JSON，既不需要密钥，也不是线上出图证据。

跨服务本地保存回归：`cargo test --locked -p huige-provider three_wire_dialects`。三种真实协议解析器消费三种**合成回包**，把四个不同的完整 PNG 写入临时 SQLite 和实际图库；重新打开两次后逐字节核对文件、图片归属及未知费用状态。此项不操作真实用户作品，不产生真实服务请求，不代表图像服务已联调。
