# GPT Image：官方渠道

绘格使用 OpenAI Images API。会话写词仍由文本 Provider 处理；写词、切换模型、恢复参数都不是生图指令。对话 Key 能用不等于开通了图片模型。图片请求只发往 `api.openai.com`，不使用任意兼容代理，也不把图片 Key 放进请求体。

| 用户选择 | 请求 | 图片输入 |
|---|---|---|
| 自然语言文生图 | `POST /v1/images/generations`，`n=1` | 无 |
| 图像修改／参考已有作品 | `POST /v1/images/edits`，`n=1` | 已选并获准上传的原始字节以 `images[].image_url` 内联，保留顺序；不拉取远程 URL，不复用上一次上传 |

可选模型是 2.6 Flare/Sunburst 和 2.5 Flare/Sunburst（含两款 2.5 的 2026-09-08 固定版本）；已有的 `gpt-image-2` 与 `gpt-image-2-2026-04-21` 为兼容项，官方已列为待停用。模型是否对具体 API 项目开放，需以该项目授权和实际调用为准。不能将展示名当模型 ID。

- 保留自然语言，不发送负向词、Seed、CFG、步数或 Gemini 的分辨率档位。大小可自动，也可显式给出合规像素尺寸。质量使用模型支持值，不把 2.5/2.6 的扩展选项传给旧模型。
- 适配器支持 PNG/JPEG/WebP，与现有图库静态图能力一致。官方可能另提供 GIF/SVG，但此实现不请求，并不把它们伪装成 PNG。
- 编辑只使用本次选择的图片，最多 16 张，逐图及整包检查体积。JSON 编辑显式传 `store:false`，不启用供应商的编辑续接存储；这不等于承诺服务方没有其他数据保留政策。
- 同步返回只接受单个内联 `data[].b64_json`，解码后检查实际类型。正式入库还须完整解码。空结果、URL、数量或格式异常不能当成功；不自动重发付费请求。请求标识取自公共传输层的响应头。没有实际费用时不估算为零。
- 离线契约回放不能证明账号可用、账单金额或外部服务联调完成。默认验证只在本地进行，不会主动读取真实作品或调用 OpenAI。

官方协议核对（2026-12-21）：[文生图 API](https://developers.openai.com/api/reference/resources/images/methods/generate)、[带图编辑 API](https://developers.openai.com/api/reference/resources/images/methods/edit)。
