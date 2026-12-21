# 绘格多端 UI（Apple Liquid Glass）与 NovelAI 三家接口兼容规范

本规范与同目录交互式多端原型 [huige-multidevice-ui.html](huige-multidevice-ui.html) 同步定稿，服务于 `apps/workbench`（Longbridge NSH TSX/Signals）与 `crates/huige-core`（Rust 核心规则层）。

## 1. 仅兼容三家 NovelAI 生图接口

| 接口方 | 基础地址 | 鉴权前缀 | 生图端点 | 询价端点（0 扣费） | 核心限制与映射规则 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **NovelAI 官方** | `https://image.novelai.net` | `pst-...` | `POST /ai/generate-image` | 本地估算 Anlas | 全模型 V5 / V4.5；V5 Full 支持官方 Effort（Medium 固定 14 步）；支持精准参考、Vibe、Director 工具、1–4 张 |
| **Langbai 中转** | `https://nai.langbai.cc` | `lb_nai_...` | `POST /ai/generate-image` | `POST /ai/generate-image/request-price` | 原生透传；单次仅 `n_samples = 1`（并发 1 / 排队 3）；V5 Medium 映射为独立模型 `nai-diffusion-5-full-medium`（固定 14 步，20 点，无精准参考/Vibe）；V5 Full/Curated 支持精准参考（+60 点/张）但不支持 Vibe；V4.5 支持精准参考（+8 点/张）与 Vibe（+10 点/张，`/ai/encode-vibe` 0 点可缓存） |
| **YesNovelAI** | `https://nai.rinko.ai` | `ynai-...` | `POST /native/ai/generate-image` | `POST /ai/generate-image/quote` | `/native` 严格校验，拒绝未知与别名字段（`controlnet` / `vibes` / `vibe_images` / `cached_vibe_count` / `uncached_vibe_count`）；V5 目前仅开放免费标准文生图（单张、≤28 步、无图生图/重绘/精准参考/Vibe）；V4.5 全功能开放（1–8 张、1–50 步、最多 16 Vibe、Director 工具与 `annotate-image`） |

## 2. UI 与交互定稿要点

权重浮层打开期间，背景面板临时改用主题高不透明度底色，浮层使用纸张底色和轻阴影，关闭后恢复背景模糊。连续拖动与本地自动保存期间保留同一个滑块。若其他来源更改了正在调节的提示词文本，则关闭浮层，避免按旧位置写回。性能复核可在 Windows 开发宿主通过 `nsh test --target windows --headless --fps -v --filter "artist weight popover"` 观察绘制面积和耗时。

- **纯深通透液态玻璃 + 四套内置主题**：`57色 · 薰衣草`、`暗光 · 极简`、`暖纸 · 画室`、`冰灰 · 高密`，统一收拢在「主题 / 外观」设置中，不保留实体分层开关，桌面端移除伪红黄绿窗口圆点。
- **词条权重**。正向和负向提示词的画师与普通词条共用 48 px 高的胶囊滑块。桌面端默认范围为 0–2×，已有负值时下限扩至 −3×，超过 2× 时上限扩至 3×。滑块与两侧按钮按 0.01× 调节。拖动中同步显示数值、预设选中状态和语法预览，松手才更新提示词草稿，沿用原有版本检查和自动保存。
- 顶部权重值可直接输入 −3 到 3，最多两位小数，回车或失焦生效。非法输入恢复原值并提示。预设只在数值相等时高亮，恢复 1× 移除权重包装。保留 HTML 原型作为历史设计参考，桌面端以本节为准。
- **右侧四分页专业检查器**：拆分为「提示词 / 角色 / 参数 / 属性」（桌面与移动端同步自适应），创作助手同位切换，折叠低频高级采样参数，消除纵向过长滚动墙。
