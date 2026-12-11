# 绘格离线标签词库

右侧「生成」面板可按画师、角色或通用分类搜索原名和别名。选择正向或负向后，点击结果标签即可追加。结果标签显示当前模型采用的写法。在搜索框按 Enter 可追加首条结果。提示词可在原输入框继续编辑。

## 安装和更新

从 [Tag library 工作流](https://github.com/haotemans/huige/actions/workflows/tag-library.yml) 的成功运行下载 `huige-tag-library`，解压得到 `tags.sqlite`。应用、CLI 与 Agent Tools 可以离线查询同一个数据库。

```powershell
.\huige.exe tag install .\tags.sqlite
.\huige.exe tag search "初音未来" character
.\huige.exe tag resolve "ask (askzy)" artist
.\huige.exe tag translate "初音未来" character
.\huige.exe tag validate "hatsune_miku" character
.\huige.exe tag related "hatsune_miku" character
.\huige.exe tag format "ask_(askzy)" artist novelai 1.2
```

默认位置为 Windows 的 `%LOCALAPPDATA%\Huige\databases\tags.sqlite`、macOS 的 `~/Library/Application Support/Huige/databases/tags.sqlite` 或 Linux 的 `$XDG_DATA_HOME/Huige/databases/tags.sqlite`（默认 `~/.local/share`）。`HUIGE_TAG_DB` 可指定其他路径。更新使用同一个安装命令，校验完成后才替换原库。旧版无索引版本号的数据库可通过重新生成更新。

命令输出 JSON。搜索优先返回原名、继而精确匹配别名和全文联想。解析、译名或校验采用精确匹配。关联查询使用原名，返回源表中的父标签、基础角色和衍生标签。别名可能指向多个标签。译名和分类信息取自源表，缺失值为空。

## 标签格式与数量

- 保留 Danbooru 原名。NovelAI 默认插入下划线转空格后的人名候选，保留括号。V4 及以上可使用 `1.2::ask (askzy)::` 格式。当前界面只接收正数权重。候选未逐条通过模型试跑。 [NovelAI 权重文档](https://docs.novelai.net/en/image/strengthening-weakening/)
- NoobAI、Anima 与其余模型目前插入原名。模型版本适配、画师配方权重、收藏与历史仍待实现。
- 数量来自源快照。当前快照没有逐画师排除动图与视频后的统计，静态计数保持为空。
- 标签优先覆盖画师、角色和通用词。作品不作为独立分类。

## 构建与测试

使用 Python 3.11 及以上版本运行 `python3 scripts/build_tag_library.py`。脚本从固定版本的 StoryAura Danbooru 数据集读取三份 CSV，产出 `tag-output/` 下的原始 CSV、SQLite 和 SHA-256 清单。可用 `--source-dir` 从本地读取同名 CSV。工作流支持手动触发与相关文件提交触发。

`cargo test --locked -p huige-core` 检查检索、别名、关联、格式化和更新回滚。`python3 scripts/check_tag_library.py tag-output/tags.sqlite` 检查真实快照。Windows GUI 的窗口截图、DPI 和输入法待实机验收。

## 粘贴 NovelAI 画师串

选择 NovelAI 后，粘贴到正向或负向提示词。组外的逗号、中文逗号和换行统一为逗号加空格。数字权重和括号权重的范围会保留。在正向提示词末尾粘贴时，识别到的纯画师串会放在开头。可用 `artist:` 前缀明确标识画师，也可用已安装词库识别画师原名或别名。从词库添加的 NovelAI 画师标签也放在正向提示词开头。将光标移到中间或选中文字，可指定粘贴位置。其他末尾粘贴会自动补上分隔符。检测到未闭合的权重时，保留粘贴原文并显示字符位置。

CLI 可运行 `huige tag normalize-novelai "1.2::ask (askzy)::，{{mika pikazo}}"` 来执行同一检查。该命令可以在未安装词库时运行。

## 快速调节已选画师的权重

在正向提示词下方点画师标签，拖动滑块并松手即可更新该画师。滑块默认范围 0–2，步长 0.05，已有权重超出时会扩展范围。可点「重置」恢复 1.00。此操作只适用于独立的画师标签。多标签共用的权重组可在提示词框中编辑。
