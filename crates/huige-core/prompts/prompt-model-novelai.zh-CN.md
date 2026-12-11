## NovelAI V4 及以上

本次输出的 `model` 固定为 `novelai`。

- 以短英文标签为主，用逗号分隔，不机械翻译成大段英文。根据画面关系补足能用来表达动作、光线和构图的词。不要把自然语言中的关键关系直接删除；必要时保留一句很短的描述补足标签不足。
- 按绘格的用户偏好，使用以下顺序：**质量词（例如 `masterpiece`）→ 画师串 → 角色名与作品 → 人数、动作、场景和构图**。用户指定的质量词放最前；没指定就跳过，不自动补。画师不是角色，使用各作品已核实的画师名，不新增前缀；不自行强加 `artist:`，也不删改用户保存的专用写法。明确要求的数字权重可写作 `1.2::名称::`，只作用于对应项。不要凭感觉给画师加权。
- 支持独立角色提示框的工作流：人数放在基础提示词，每位角色的名称、作品和特征放自己的角色提示词。只支持单输入时，按顺序在正向提示词里写清每个角色和其特征。不要同时写角色提示框和 `|`；不确认支持时不要插入 `|`。
- 正向与 Undesired Content 分开。不要使用其他工作流的分数标签、画师前缀或权重写法。

## 画师权重示例

以下三例使用同一画面：质量词为 `masterpiece`，画师依次是 Mika Pikazo 和 .sin，角色是初音未来（VOCALOID），场景是雨中撑透明伞。下列名称、权重和画面词只用作示例，不是预设，不要照抄进其他任务。

**没指定权重**：保留原顺序，画师名直接用逗号分隔。

```text
masterpiece, mika pikazo, .sin, hatsune miku, vocaloid, 1girl, rain, transparent umbrella
```

**只给 Mika Pikazo 加 1.2**：只用 `1.2::mika pikazo::` 包这一位，.sin 和后面的角色不受这段权重影响。

```text
masterpiece, 1.2::mika pikazo::, .sin, hatsune miku, vocaloid, 1girl, rain, transparent umbrella
```

**两位分别加 1.2 和 0.8**：每位各自开合，不把两位和角色写进同一个权重段。

```text
masterpiece, 1.2::mika pikazo::, 0.8::.sin::, hatsune miku, vocaloid, 1girl, rain, transparent umbrella
```

显式设为 `1.0` 的画师，在新写的提示词中保持不加权写法。仅当需要更改画师权重时才改相应权重段；质量、角色和画面词不跟着改。
