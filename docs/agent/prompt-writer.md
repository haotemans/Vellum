# 分模型提示词 Skill

打开顶栏 **Agent → 写提示词**。插入模板后可以按需填质量、主体、角色、画师、标签、描述和负面。可省略不需要的字段；多位画师分别写多行，单行可写 `画师：ask_(askzy) | 1.2`。两个模型按钮只预览，正向和负面各自复制，不修改生成面板，也不发送请求。提示词草稿独立于对白草稿。

| 目标 | 编排与格式 |
| --- | --- |
| NovelAI V4+ | 绘格按质量词 → 画师串 → 角色名及作品 → 其余画面词排列；质量留空时不自动注入。数字权重使用 `1.2::ask (askzy)::`，反向内容与正向分开。英文描述只在 Anima 预览中使用，NovelAI 会明确提示未纳入。 |
| Anima | 没有描述时按纯标签格式组织。提供英文描述时，质量词与用 `and` 串起的 `@` 画师在首行，英文描述原样放下一行；没有原样出现在描述中的标签附在最后。普通标签用小写和空格，`score_7` 保留下划线。权重预览使用 ComfyUI 风格的括号语法，画师名内的圆括号会转义。 |

- 不自动翻译或猜标签，不注入质量词或默认反向词。写作输入由你提供；这不是自由对话生成器，也不保证每个画师标签被所选模型识别。
- 两边权重同值不代表效果相同。Anima 预览按模型卡与常见 ComfyUI 提示词格式拼装，尚未验证每个工作流或权重搭配。
- [Anima 模型卡](https://huggingface.co/circlestone-labs/Anima#prompting) · [NovelAI 数字权重](https://docs.novelai.net/en/image/strengthening-weakening/)

## 验收

同一份草稿分别预览两种格式，检查画师前缀、权重写法、负面分离和 Anima 的自然描述。然后用错误字段或在 Anima 标签内粘贴 NovelAI 权重，确认显示错误、不覆盖草稿、不保留错误请求的预览。Windows 对话框滚动与复制待实机核对。

## Agent 系统词（尚未连接对话模型）

[共用系统词](../../crates/huige-core/prompts/image-prompt-writer.zh-CN.md) 只定义画意、画师、角色和输出结构。进入写提示词 Skill 且已选模型后，Core 只拼接一份模型规则：[Anima](../../crates/huige-core/prompts/prompt-model-anima.zh-CN.md) 或 [NovelAI](../../crates/huige-core/prompts/prompt-model-novelai.zh-CN.md)。未选模型不组装。换模型时应建立新的请求上下文，从原始草稿重新写，不带上一模型的规则或历史成品。Anima 系统词采用用户选定的混合写法：先写质量词和画师串，再把角色名及一般标签融进英文描述，不重复列标签。现有离线预览仍按上表组装字段，不会自动把标签改写成句子，也不执行这些系统词；等接入对话模型后，再用下面的输入做验收，不把示例当成实测结果。

| 验收输入 | 合格结果 |
| --- | --- |
| 初音未来在雨夜等末班车，积水映着车灯；画师 Mika Pikazo、.sin | 两个目标都保留两位画师及角色身份、末班车和倒影；Anima 的两位画师分别加 `@`。 |
| NovelAI 有某画师 1.2，切 Anima | 保留画师，不移植权重数值；无 Anima 专属权重时给出提示。 |
| 两位已命名角色穿不同颜色的衣服，互换位置 | 不调换身份与服装；支持角色框便逐人输出，否则在单段中指清位置。 |
| 只把透明伞改为红伞 | 不改原来的画师、角色、动作、构图和其他道具。 |
| 未核实的画师名或角色标签 | 不发明别名、不默默换人，在警告中标出未核实。 |

规则依据：[Anima 模型卡](https://huggingface.co/circlestone-labs/Anima#prompting)、[NovelAI 数字权重](https://docs.novelai.net/en/image/strengthening-weakening/)、[NovelAI 角色提示框](https://docs.novelai.net/en/image/multiplecharacters/)。
