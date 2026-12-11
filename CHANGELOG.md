# Changelog
## Unreleased
- NovelAI 生成面板新增同排的 CFG 与采样器，以及三种画幅图形选项。
- NovelAI 正向提示词的已选画师标签可展开独立的权重滑块。
- NovelAI 正向提示词默认前置识别到的画师串。
- NovelAI 提示词粘贴时整理标签分隔符，保留权重并提示不完整的权重语法。
- 生成模型改用下拉选择器，收起时仅显示当前模型。
- 整理生成面板的标签词库，增加正负向目标切换、独立滚动的标签胶囊及键盘添加。
- 修复 Danbooru 画师和角色源 CSV 的列映射。生成带别名检索、关联索引和校验清单的离线词库。
- 接通 GPUI 提示词、无头 CLI、类型化 Agent 标签查询。支持按分类搜索、解析、译名、校验与关联查询，以及 NovelAI 数字权重格式。
- 应用与 Core 共用 Cargo workspace 锁文件。
- 初始 Core、模型接口、画师配方、目录初始化及 Agent Tools。
- 新增云团本地提示策略骨架与设计文档；暂停桌宠界面开发。
- 新增强制文档维护规范。
- GPUI 深色三栏工作空间、四个可切换入口，保留漫画原型；其他工作空间为空状态。
- GPUI/Core 集成、真实推理及 Windows 实机验证仍待完成。

- GPUI 默认浅色主题、生成/属性/Agent 面板切换、模型选择与提示词输入、任务队列空状态；未连接生成后端。

- Windows release EXE CI and local dist download script.

- 修复 GPUI 工作空间切换时 Stateful<Div> 与 Div 类型不一致的 Windows 编译错误，统一为 AnyElement；等待 CI 验证。

- 采用 57 号色环品牌图标，替换界面旧标志；Windows CI 生成 ICO 并链接资源，待构建验证。

- 去除重复导航、标题及分镜选择入口，简化空状态；同步 UI 信息架构规范，待编译及实机验收。
