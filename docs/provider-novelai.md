# NovelAI：本轮适配边界

核对日期：2026-12-21。以下是请求与回放契约，不是已成功出图的声明。本轮没有用真实令牌调用任何生成服务。

| 渠道 | 身份与请求 | 响应 | 本轮结论 |
|---|---|---|---|
| NovelAI 官方 | 独立 Persistent API Token，Bearer；固定 HTTPS 主机；单张文生图，`POST /ai/generate-image` | 默认 ZIP；本适配器明确指定 `Accept: application/json`，读取 `images[].image/index/seed` | 有请求构造及本地响应回放；模型可用性、真实返回与账户费用未验证 |
| Langbai | 仓库原有离线配置记录 `lb_nai_…` 和 `/ai/generate-image`，并对 Medium、Vibe 做了单独限制 | 本轮未取得可核实的渠道方响应契约 | 保留离线配置；不发请求、不借用其他渠道凭据、不承诺兼容 |
| YesNovelAI | [渠道方 API 文档](https://nai.rinko.ai/api-reference) 区分 `ynai-…` 令牌以及 `/native`、`/v1` 与 `/ai`。原生模式有独立限制。 | 原生非流接口返回 ZIP，流式为长度前缀 MessagePack，并非官方适配器选择的 JSON 响应 | 保留离线配置；没有把它当作官方 JSON 接口启用。额度与免费条件以真实渠道回执为准 |

## 官方依据与处理

- [Image Generation API](https://image.novelai.net/docs/index.html)：使用 Persistent Token；单次实际生成需有人的直接意图，不做后台定时、无人批量、遇错换渠道或不确定结果的自动重发。仅写提示词不能触发生图。
- [模型说明](https://docs.novelai.net/en/image/models/)与 [Effort](https://docs.novelai.net/en/image/effort/)：沿用 Core 中 V4.5 和 V5 的 Full/Curated 标识；本适配器不开放 V5 Medium、局部重绘、Vibe 或精确参考。禁止在这些配置下悄悄降级为高档纯文生图。
- [多角色提示](https://docs.novelai.net/en/image/multiplecharacters/)：正/负角色提示按同一顺序、同一中心保存。V4.5 上限 6 名并用 5×5 网格；V5 上限 22 名。没有自动添加画师或替换原文。
- `novelai_image.rs` 使用 Core 既有模型 ID 和尺寸、步数规则；输出一张图。绝不把 GPT/Gemini 参数或其他服务的输入图自动转给 NovelAI。传输层限制返回大小并关闭跳转，JSON 解析层不接受指向远程图像的 URL、ZIP 或缺失字段的“成功”回执。原图须经业务层解码后方可登记。
- 服务发送前，空 Seed 由原生宿主冻结为本次请求的确定整数。可恢复的是已发送参数，不是服务方对所有参数的复核；没有为不透明的上游行为补造元数据。
- 不依据本地公式将费用记为 0。没有得到上游正式回执时，不知道是否扣费；请先核对账户与历史，不能以“保存失败”为由再次发送收费请求。

本地协议回归：`cargo test --locked -p huige-provider novelai_image`。覆盖模型/参数/中文与权重原文本、角色坐标、显式零种子、无图、非法回执、单图约束；测试图是程序生成的 1×1 合成 PNG，并非线上生成结果。
