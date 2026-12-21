# 图像服务：官方直连与本地保存（HUIGE-BACKEND-01）

本轮沿用 Native Shell 0.10.1；不会改动 ComfyUI 或 Anima 的载入和启动行为。三个服务共用一套下发、验证和保存流程。新出图路径不回退为离线色卡，样例工作区则不能访问真实服务。

## 结构
- `apps/workbench/src/liveGeneration.ts`：收集当前模型能力对应的表单，建立用户可检查的冻结请求。
- `apps/workbench/ext/huige-native/src/live_image.rs`：用户确认入口、读取该服务的本地凭据及费用配置、检查提示词修订及已确认参考图摘要；不在等待网络时持有 GUI 共享工作区锁。
- `crates/huige-provider/src/{image,novelai_image,gpt_image,gemini_image}.rs`：官方 HTTPS 传输及三套不同的请求/解析规则；默认无转发、无跳转、无自动重试。
- `crates/huige-core/src/sync/generation/` + `gallery.rs`：沿用同一队列、预算、SQLite 和资产存储，关联冻结参数、来源、服务请求标识及按序号保存的原图。未知费用保留预留，不按零结算。
- `apps/cli`：`huige-cli agent generation-status <操作ID>` 从同一库只读任务状态；它不是自动生图入口。

## 桌面设置页与环境变量回退
点击顶栏「设置」进入独立整页「配置设置」（与「主题」弹窗彻底分开）。在桌面端可直接填写各官方服务的 API Key、单次费用上限与总预算（NovelAI 另需填写非密钥的本地账户代号）：
- Windows 端使用 DPAPI 加密写入 `<数据根>/config/secrets/<slot>.dpapi`，非秘密配置写入 `<数据根>/config/api_settings.json`；非 Windows 端密钥仅暂存当前会话内存。保存后即时生效、无需重启，前端输入框立即清空且永不回显原始密钥。
- 若未在设置页保存某字段，仍按以下环境变量作为回退。联调时不要把密钥写到仓库、截图、命令历史、应用配置或项目文件。每个渠道使用独立密钥。

| 服务 | 环境变量前缀 | 本地预算单位 |
|---|---|---|
| NovelAI 官方 | `HUIGE_NOVELAI_IMAGE` | 账户积分，另外用 `_ACCOUNT` 指定非密钥、稳定的本地账户代号 |
| GPT Image 官方 | `HUIGE_GPT_IMAGE` | 美元百万分之一 |
| Gemini 官方 | `HUIGE_GEMINI_IMAGE` | 美元百万分之一 |

为相应前缀注入 `_KEY`、`_MAX_COST`（人工核实的单次费用上限）及 `_BUDGET`（该本地账本累计总额），两项金额为正整数。程序只以持有人核实后配置的上限做本地预留，不把它写成服务商报价、不替代远端账户费控，也不会在未知结果时重试。没有足够预算或没有配置，即不会派发。GPT 和 Gemini 的美元预算共用本地美元账本。

1. 在插画工作区选对应官方模型，写词并保存。单纯写词不调用生图。
2. 如需使用现有作品，先选择受管参考图。在提交前检查目标服务和输入。确认后如文件发生变化则拒绝发送。
3. 点击生成、核对冻结请求及预算上限后确认。默认单张请求；Gemini 多图回复按原始输出顺序分别保存。迟到成功只在当前编辑上下文仍匹配时显示在当前画布。
4. 结果保存后在资产中心查看。保存失败先试本地恢复；不以再调用服务替代恢复。已提交但不能确知服务结论的请求保留为待核对。

仅切换模型会缓存已保存的项目提示词，不会因此触发退出提醒。未载入项目的临时编辑仍需在关闭前确认。

## 能力与证据
- [NovelAI](provider-novelai.md)：官方文生图；Langbai/YesNovelAI 不共用官方凭据、未作为正式适配支持。
- [GPT Image](provider-gpt-image.md)：官方 Images API 的独立文生图和图片编辑。
- [Nano Banana](provider-gemini-image.md)：官方 Gemini 原生图文请求、多张参考图和资产继续编辑；不宣称已实现服务端多轮签名重放。
- 三家真实调用、计费与生产端的实际成功必须用用户授权后的原始回执记录。离线请求/响应测试不是正式服务调用。无窗口 UI 测试不是 Windows 设备、DPI 或微软拼音实测。
