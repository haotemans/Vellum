# 绘格离线标签词库

右侧「生成」面板可按画师、角色或通用分类搜索原名和别名。选择正向或负向后，点击结果标签即可追加。结果默认显示模型用词，悬停可查看中文释义。点分类栏的「中文」可切换显示语言，重启后恢复默认。点击时仅写入目标模型的标签。在搜索框按 Enter 可追加首条结果。提示词可在原输入框继续编辑。

## 内置中文词库

未安装数据库也可离线搜索、解析、翻译和格式化。输入「镜头」可找到「鱼眼镜头」。精确解析区分「仰拍」对应的相机位置 `from_below` 和「向上看」对应的视线 `looking_up`。

| 分类 | 标签数 | 有中文显示名 |
| --- | ---: | ---: |
| 通用 | 30,949 | 30,651 |
| 角色 | 35,712 | 34,633 |
| 画师 | 24,919 | 3 |

画师仅对少量确认过的名字显示中文，其他笔名保留原文，上游别名仍可搜索。以上为内置快照统计，非逐条人工审校。通用词、角色名和别名仍可能有歧义，使用前可悬停核对。

数据源为 [amenorira/danbooru-tags-data-zh](https://github.com/amenorira/danbooru-tags-data-zh/tree/0f871f5dfb03ee1585cb733f011041fb3bfea77d)。[MIT 许可](../crates/huige-core/data/LICENSE-danbooru-tags-data-zh)也可通过 `huige-cli tag license` 查看。维护者运行 `python3 scripts/build_zh_tags.py` 可从固定版本重新生成 TSV。仅保留计数大于零的条目，按绘画语境校对常用术语和检索别名。编译时嵌入数据，运行时无需联网。

## 安装和更新扩展词库（可选）

从 [Tag library 工作流](https://github.com/haotemans/huige/actions/workflows/tag-library.yml) 的成功运行下载 `huige-tag-library`，解压得到 `tags.sqlite`。应用、CLI 与 Agent Tools 可以离线查询同一个数据库。

```powershell
.\huige-cli.exe tag install .\tags.sqlite
.\huige-cli.exe tag search "初音未来" character
.\huige-cli.exe tag resolve "ask (askzy)" artist
.\huige-cli.exe tag translate "初音未来" character
.\huige-cli.exe tag validate "hatsune_miku" character
.\huige-cli.exe tag related "hatsune_miku" character
.\huige-cli.exe tag format "ask_(askzy)" artist novelai 1.2
```

默认位置为 Windows 的 `%LOCALAPPDATA%\Huige\databases\tags.sqlite`、macOS 的 `~/Library/Application Support/Huige/databases/tags.sqlite` 或 Linux 的 `$XDG_DATA_HOME/Huige/databases/tags.sqlite`（默认 `~/.local/share`）。`HUIGE_TAG_DB` 可指定其他路径。更新使用同一个安装命令，校验完成后才替换原库。旧版无索引版本号的数据库可通过重新生成更新。

命令输出 JSON。搜索优先返回原名、继而精确匹配别名和全文联想。解析、译名或校验采用精确匹配。关联查询需要安装扩展词库，使用原名，返回源表中的父标签、基础角色和衍生标签。别名可能指向多个标签。同分类同原名的匹配结果合并，优先采用内置中文显示名，保留扩展库命中的别名和统计字段。

## 标签格式与数量

- 保留 Danbooru 原名。NovelAI 默认插入下划线转空格后的人名候选，保留括号。V4 及以上可使用 `1.2::ask (askzy)::` 格式。当前界面只接收正数权重。候选未逐条通过模型试跑。 [NovelAI 权重文档](https://docs.novelai.net/en/image/strengthening-weakening/)
- NoobAI、Anima 与其余模型目前插入原名。模型版本适配、画师配方权重、收藏与历史仍待实现。
- 数量来自源快照。当前快照没有逐画师排除动图与视频后的统计，静态计数保持为空。
- 标签优先覆盖画师、角色和通用词。作品不作为独立分类。

## 构建与测试

使用 Python 3.11 及以上版本运行 `python3 scripts/build_tag_library.py`。脚本从固定版本的 StoryAura Danbooru 数据集读取三份 CSV，产出 `tag-output/` 下的原始 CSV、SQLite 和 SHA-256 清单。可用 `--source-dir` 从本地读取同名 CSV。工作流支持手动触发与相关文件提交触发。

`cargo test --locked -p huige-core` 检查检索、别名、关联、格式化和更新回滚。`python3 scripts/check_tag_library.py tag-output/tags.sqlite` 检查真实快照。Windows GUI 的窗口截图、DPI 和输入法待实机验收。

## 旧 GPUI 的画师串操作（历史参考）

以下粘贴及快捷控件是旧原型的操作记录；NativeShell 不以此处作为验收结果。CLI 示例仍走独立程序。

### 粘贴 NovelAI 画师串

选择 NovelAI 后，粘贴到正向或负向提示词。组外的逗号、中文逗号和换行统一为逗号加空格。数字权重和括号权重的范围会保留。在正向提示词末尾粘贴时，识别到的纯画师串会放在开头。可用 `artist:` 前缀明确标识画师，也可用已安装词库识别画师原名或别名。从词库添加的 NovelAI 画师标签也放在正向提示词开头。将光标移到中间或选中文字，可指定粘贴位置。其他末尾粘贴会自动补上分隔符。检测到未闭合的权重时，保留粘贴原文并显示字符位置。

CLI 可运行 `huige-cli tag normalize-novelai "1.2::ask (askzy)::，{{mika pikazo}}"` 来执行同一检查。该命令可以在未安装词库时运行。

### 快速调节已选画师的权重

在桌面工作台点正向或负向提示词中的独立画师标签或普通词条。拖动时看顶部数值和底部语法预览，松手后写回该词。滑块默认范围为 0–2×，滑块与「−」「+」每步 0.01×。也可以点击顶部数值输入 −3 到 3 之间的数，最多两位小数，按回车或移开焦点确认。已有负值或超过 2× 时滑块会扩展范围。点「1×」还原无权重写法。多标签共用的权重组请在提示词框中编辑。

## NovelAI 内置画师串

在「生成」中选 NovelAI，点击「标签词库」旁的「画师串 5」或「画师串 4.5」。版本只筛选画师串，不切换生成后端。按画师名搜索，悬停看完整组合，点击加入正向提示词开头，再点当前版本返回标签搜索。无须安装 tags.sqlite。

```powershell
.\huige-cli.exe tag artist-presets 5
.\huige-cli.exe tag artist-presets 4.5 "ciloranko"
```

GPUI 和 CLI 通过 AgentTools::artist_presets 查询 Core 编译内置的 artist_presets.json，返回版本、提示词和来源 ID。不会自动改动项目。

来源为 [QuickTagCloud 法典图鉴](https://novelai.quicktagcloud.com/) 的 [2026-12-11 数据清单](https://assets.quicktagcloud.com/data/releases/r-5ec77ac4c086c4a7b78f/manifest.json)。采用两版画师词典和社区精选图包（artist_nai5_personal、artist_nai45_personal、nai5_community_pack、nai45_community_pack）。保留原条目 ID，未打包图片或角色、场景、负向提示词。未确认上游再分发许可。

221 个出处中提取能逐项核对的连续 artist 标签，统一大小写、空格和下划线。同版本按画师名及数值权重的集合去重，未标权重按 1 比较，保留首组顺序，合并出处。NAI 5 共 129 组，4.5 共 35 组。顺序可能影响生成结果。这些组合未经出图验证，多数仅截取了原配方的画师部分。
