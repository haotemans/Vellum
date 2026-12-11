# ADR 0002 · 本地 SQLite 标签词库

## 决策

用单个 SQLite 文件分发 Danbooru 标签与 FTS5 索引。标签表保留原名和计数，别名表存储源表提供的其他写法，父标签与基础角色用于关联查询。词表构建由脚本和 GitHub Actions 执行。Core 通过只读连接查询词库，GUI、CLI 和 Agent Tools 共享同一个类型化接口。安装在同目录暂存并校验后替换数据库。

## 影响

`PRAGMA user_version` 标记应用可读取的模式版本。模式变化需要同时更新构建器、Core 和测试。应用运行期间无需调用 Danbooru。作品维度、模型命中验证与收藏可按各自需求独立演进。
